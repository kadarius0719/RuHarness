//! The judge of the piece that holds `main` (`[unit.oracle] kind =
//! "program-differential"`; DECISIONS 2026-12-13, "The program's start in
//! Rust: the design"). No test program can call `main`, so the whole
//! program is its judge: cargo builds the program crate
//! ([`harness_core::program`]: a binary that depends on every other
//! accepted piece's crate by path, with no C compiler), and it is compared
//! with the all-C program on the three samples (`whole-program:<sample>`),
//! on every scenario of the person's features (the scenario step, with the
//! cargo-built program where the mixed one stands) and on real inputs
//! (`real-inputs`: the real-inputs runs on at most
//! [`harness_core::program::MAX_REAL_INPUTS`] inputs, in every way).
//!
//! Refused before anything is built: the whole-program check off, another
//! piece still C, the crate or its two model-written files missing. Before
//! every cargo run the harness writes its two files fresh and checks the
//! crate ([`crate::unit_crate::check_program_crate`]) and every piece's
//! crate ([`crate::unit_crate::check_unit_crate`]): cargo compiles them all.
//!
//! The capabilities check a piece gets is not applied: it reads the
//! undefined names of the candidate's own members in a staticlib, and a
//! linked program has none to read (DECISIONS: what this does not prove).

use crate::confine::Confinement;
use crate::exec::Runner;
use crate::features::{feature_step, place, FeatureStepCtx};
use crate::inputs_check::{fresh_dir_for, run_all, tally, Runs};
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::scrub::Scrubber;
use crate::{
    build_whole_c, cargo_build_argv, compute_inputs, inside, load_facts, prepare_target_dir,
    program_c_files, replace_paths, sample_checks, sandbox_mode, tool_first_line,
    whole_program_args, Prepared, WholePrograms, CFLAGS_TOOLCHAIN_ENTRY,
    OBSERVABLE_TOOLCHAIN_ENTRY,
};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::facts::Facts;
use harness_core::features::FeatureSnapshot;
use harness_core::inputs_check::{self as ic, Counts, Difference, Programs, Report};
use harness_core::ledger::Ledger;
use harness_core::program::{self as core_program, PROGRAM_DIFFERENTIAL_KIND};
use harness_core::timings::{RunTimes, Stopwatch};
use harness_core::traits::OracleStrategy;
use harness_core::verdict::{Check, VerdictInputs};
use harness_core::{Plan, Unit, Verdict};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The tools the program's judge runs by name: the C compiler for the
/// all-C program, cargo and rustc for the program crate.
const PROGRAM_TOOLS: [&str; 3] = ["cc", "cargo", "rustc"];

/// The check name of the real-inputs runs in a verdict.
pub const REAL_INPUTS_CHECK: &str = "real-inputs";

/// Most differences a `real-inputs` detail lists after its summary line.
const DETAIL_DIFFERENCES: usize = 3;

/// Longest `real-inputs` detail, in bytes (as a tool's stderr excerpt is).
const MAX_DETAIL_BYTES: usize = crate::exec::STDERR_EXCERPT;

/// The program's judge.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProgramDifferential;

impl OracleStrategy for ProgramDifferential {
    fn kind(&self) -> &'static str {
        PROGRAM_DIFFERENTIAL_KIND
    }

    /// Judge the piece holding `main` as the program; see the module.
    /// Writes nothing but the program crate's harness-owned files, its
    /// `target/` and `Cargo.lock`, and the unit's build folder.
    fn verify_with(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<Verdict, Error> {
        self.verify_timed(target, unit, features).map(|(v, _)| v)
    }

    /// The program judged, each check timed by wall clock with its
    /// stretches; the times stay beside the verdict, never in it. One in
    /// which only runs of the C program were cut off is none.
    fn verify_timed(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<(Verdict, RunTimes), Error> {
        crate::a_verdict(target, self.verify_all(target, unit, features)?)
    }
}

impl ProgramDifferential {
    /// [`OracleStrategy::verify_timed`] whose caller asks whether it is a
    /// verdict at all ([`harness_core::did_not_end::no_verdict`]).
    pub fn verify_all(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<(Verdict, RunTimes), Error> {
        let scrubber = Scrubber::from_env(&target.root);
        let mut watch = Stopwatch::start();
        let verdict = run_verify(target, unit, features, &scrubber, &mut watch)
            .map_err(|e| scrubber.scrub_error(e))?;
        Ok((verdict, watch.finish()))
    }
}

/// The program crate, ready for cargo.
#[derive(Debug, Clone)]
pub(crate) struct ProgramCrate {
    /// Canonical crate folder, inside the unit's folder.
    pub crate_dir: PathBuf,
    /// Its `target/`, made by the harness (canonical).
    pub target_dir: PathBuf,
    /// The binary's name ([`harness_core::features::program_name`]).
    pub name: String,
    /// What its Rust does that needs a yes and that its C does not do, in a
    /// sentence ([`harness_core::allowed::beyond_its_c`]): the judge's red.
    pub beyond_its_c: Option<String>,
}

impl ProgramCrate {
    /// What cargo may write: the crate's `target/` and its `Cargo.lock`.
    pub(crate) fn writes(&self) -> (PathBuf, PathBuf) {
        (self.target_dir.clone(), self.crate_dir.join("Cargo.lock"))
    }
}

/// A refusal of the program crate in plain words.
fn refused(words: String) -> Error {
    Error::Invariant(words)
}

/// Make the program crate of `unit` (the piece holding `main`) ready for
/// cargo, under the canonical `root`: refused while the scan or the plan is out of
/// date ([`core_program::is_todays`]), another piece is
/// still C ([`core_program::still_c`]) or while the crate folder or its two
/// model-written files are missing; every piece's crate checked
/// ([`crate::unit_crate::check_unit_crate`]); the harness's files written
/// fresh for where the crate stands; the crate checked
/// ([`crate::unit_crate::check_program_crate`]). Runs nothing.
///
/// `judging`: for the judge, which does not build an accepted crate whose
/// Rust does what its C never does ([`ProgramCrate::beyond_its_c`]), so
/// nothing of that crate is written either.
pub(crate) fn prepare_crate(
    target: &TargetContext,
    root: &Path,
    facts: &Facts,
    plan: &Plan,
    unit: &Unit,
    judging: bool,
) -> Result<ProgramCrate, Error> {
    let ledger = Ledger::of_under(target, root.to_path_buf());
    // Which units are its pieces is read from the facts and the plan.
    core_program::is_todays(target, facts)?;
    let still = core_program::still_c(&ledger, plan, unit)?;
    if !still.is_empty() {
        return Err(refused(format!(
            "{}{}",
            core_program::still_c_refusal(&unit.id, &still),
            core_program::standing_still(target, &ledger, plan, &still)
        )));
    }
    let crate_name = unit.oracle_param_str("rust_crate").ok_or_else(|| {
        Error::InvalidPlan(format!(
            "unit `{}`: [unit.oracle] kind `{PROGRAM_DIFFERENTIAL_KIND}` requires the \
             `rust_crate` key",
            unit.id
        ))
    })?;
    let unit_dir = ledger.unit_dir(&unit.id);
    let raw = unit_dir.join(crate_name);
    let shown = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
    let place_them = format!(
        "place {} and {} there by hand (the harness writes {} and {} itself)",
        core_program::LOGIC_PATH,
        core_program::FFI_PATH,
        core_program::MANIFEST_PATH,
        core_program::ROOT_PATH
    );
    if !raw.is_dir() {
        return Err(refused(format!(
            "{}'s program crate is not there: {} is missing — {place_them}",
            unit.id,
            shown(&raw)
        )));
    }
    let unit_dir = unit_dir
        .canonicalize()
        .map_err(|e| Error::io(&unit_dir, e))?;
    let crate_dir = inside(&unit.id, "rust_crate", &raw, &unit_dir)?;
    for rel in [core_program::LOGIC_PATH, core_program::FFI_PATH] {
        let file = crate_dir.join(rel);
        let present = std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_file());
        if !present {
            return Err(refused(format!(
                "{}'s program crate is not complete: {} is missing — {place_them}",
                unit.id,
                shown(&raw.join(rel))
            )));
        }
    }
    // The module over C's library (`src/sys.rs`), where the person allowed
    // the piece something of it. An accepted crate that holds it keeps it,
    // as the export does: its Rust is in use whatever is allowed today, and
    // nothing of it is written again for lack of a yes. Any other crate that
    // holds it without one is refused here, before anything is written.
    let allowed = !harness_core::grants::program_library_calls(facts, unit).is_empty();
    let holds = core_program::has_sys_module(&crate_dir);
    let accepted = harness_core::deps::accepted_crate(&ledger, unit)
        .and_then(|dir| dir.canonicalize().ok())
        .is_some_and(|dir| dir == crate_dir && !in_a_try(crate_name));
    if holds && !allowed && !accepted {
        return Err(refused(without_the_yes(target, facts, unit)));
    }
    // The module holds every function whichever of them was allowed, so what
    // is asked is what this Rust calls, one permission at a time: a yes to
    // one is none to the other.
    if !accepted {
        let command = |c: &str| harness_core::runtime_view::command_line(c, target.tool.as_deref());
        if let Some(why) =
            harness_core::allowed::does_without_a_yes(facts, unit, &crate_dir, command)
        {
            return Err(refused(format!(
                "{}'s program was not built: {why}",
                unit.id
            )));
        }
    }
    // The accepted crate is asked this too: a hand edit can bring in what
    // its C never does.
    let beyond_its_c = harness_core::allowed::beyond_its_c(facts, unit, &crate_dir);
    let sys = allowed || holds;
    // Every piece's crate is compiled by this cargo run: each is held to
    // the rule every piece's crate is held to before any cargo run.
    let mut pieces = core_program::pieces(&ledger, plan, unit)?;
    for piece in &mut pieces {
        let piece_unit_dir = ledger.unit_dir(&piece.unit);
        let piece_unit_dir = piece_unit_dir
            .canonicalize()
            .map_err(|e| Error::io(&piece_unit_dir, e))?;
        let dir = inside(
            &unit.id,
            &format!("crate of a piece ({})", piece.unit),
            &piece.crate_dir,
            &piece_unit_dir,
        )?;
        crate::unit_crate::check_unit_crate(&piece.unit, &dir)?;
        piece.crate_dir = dir;
    }
    let tables = carried_tables_rs(root, facts, unit)?;
    let name = harness_core::features::program_name(&target.config);
    // The package is named by the plan's own `rust_crate`: a try's
    // candidate (`rust_crate` pointed at `attempts/<id>/candidate` for its
    // judge) gets the accepted crate's name, so the lock cargo writes is
    // the same in both places and the try's digest still matches once it
    // is accepted.
    let package = plan
        .units
        .iter()
        .find(|u| u.id == unit.id)
        .and_then(|u| u.oracle_param_str("rust_crate"))
        .filter(|planned| Path::new(planned).components().count() == 1)
        .unwrap_or(crate_name);
    let manifest = core_program::manifest_text(&crate_dir, package, &name, &pieces)?;
    let root_rs = core_program::root_text(&pieces, holds, tables.is_some())?;
    if !(judging && accepted && beyond_its_c.is_some()) {
        core_program::write_harness_files(
            &unit.id,
            &crate_dir,
            &manifest,
            &root_rs,
            tables.as_deref(),
        )?;
    }
    crate::unit_crate::check_program_crate(&unit.id, &crate_dir, sys, tables.is_some())?;
    let target_dir = prepare_target_dir(&crate_dir)?;
    Ok(ProgramCrate {
        crate_dir,
        target_dir,
        name,
        beyond_its_c,
    })
}

/// Whether the plan's or a judge's `rust_crate` names a try's candidate
/// (`attempts/<id>/candidate`), not the piece's own crate.
fn in_a_try(rust_crate: &str) -> bool {
    Path::new(rust_crate).components().count() != 1
}

/// The refusal of a program crate that holds the harness's module over C's
/// library with no yes for it: what it waits for, and the command.
fn without_the_yes(target: &TargetContext, facts: &Facts, unit: &Unit) -> String {
    use harness_core::allowed::{self, Standing};
    let id = &unit.id;
    let sys = core_program::SYS_PATH;
    match allowed::waiting(facts, unit).first() {
        Some((p, names)) => {
            let why = match allowed::standing(unit, *p) {
                Standing::SaidElsewhere => allowed::elsewhere_words(unit, *p),
                _ => "you have not allowed it",
            };
            format!(
                "{id}'s program was not built: its Rust may do what its C does ({}: it {}) \
                 through {sys}, and {why}. `{}` shows what that means",
                names.join(", "),
                p.does(),
                harness_core::runtime_view::command_line(
                    &format!("allow {id} {}", p.word()),
                    target.tool.as_deref()
                )
            )
        }
        None => format!(
            "{id}'s program was not built: its crate holds {sys}, the harness's functions for \
             what you allow a piece, and its C does nothing now that needs them. Take that file \
             out of the crate"
        ),
    }
}

/// The harness's `src/tables.rs` for `unit`, or `None`: the tables the
/// harness carries out of the C its request shows (the unit's files and
/// their include closure, [`harness_scan::carried_tables`]), as a piece's
/// crate gets them.
fn carried_tables_rs(root: &Path, facts: &Facts, unit: &Unit) -> Result<Option<String>, Error> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for rel in facts.include_closure(&unit.files) {
        let path = inside(&unit.id, "source file", &root.join(&rel), root)?;
        let bytes =
            harness_core::ledger::read_regular(&path, harness_core::sources::MAX_SOURCE_BYTES)?;
        files.push((rel, bytes));
    }
    let shown: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(rel, bytes)| (rel.as_str(), bytes.as_slice()))
        .collect();
    let tables = harness_scan::carried_tables(&shown);
    Ok((!tables.is_empty()).then(|| harness_scan::tables_rs(&tables)))
}

/// Build the program crate with cargo under `runner`'s tool profile,
/// exactly as a piece's crate is built ([`cargo_build_argv`], through
/// [`crate::fresh_build::cargo_build`]: the program crate and every piece
/// built into its target folder are cleaned first when their bytes differ
/// from the stamp's, whatever the files' dates); the binary
/// `target/release/<name>`.
pub(crate) fn build_program(runner: &Runner, program: &ProgramCrate) -> Result<PathBuf, Error> {
    crate::fresh_build::cargo_build(
        runner,
        runner.tool_profile.as_deref(),
        &program.crate_dir,
        &program.target_dir,
        &cargo_build_argv(&program.crate_dir, &program.target_dir)?,
    )?;
    let bin = program.target_dir.join("release").join(&program.name);
    let built = std::fs::symlink_metadata(&bin).is_ok_and(|m| m.file_type().is_file());
    if !built {
        return Err(Error::Invariant(format!(
            "cargo built no program named `{}` in {}",
            program.name,
            bin.parent().unwrap_or(&bin).display()
        )));
    }
    Ok(bin)
}

/// The body of [`ProgramDifferential::verify_with`]; every check detail is
/// scrubbed by `scrubber`.
fn run_verify(
    target: &TargetContext,
    unit: &Unit,
    features: &FeatureSnapshot,
    scrubber: &Scrubber,
    watch: &mut Stopwatch,
) -> Result<Verdict, Error> {
    watch.check(crate::SET_UP);
    watch.part("read the plan and the facts");
    core_program::check_kind(unit)?;
    if !core_program::is_program_unit(unit) {
        return Err(Error::InvalidPlan(format!(
            "unit `{}` is not judged as the program (its [unit.oracle] kind is not \
             \"{PROGRAM_DIFFERENTIAL_KIND}\")",
            unit.id
        )));
    }
    // 1. Refusals, before anything is built.
    let Some(args) = whole_program_args(target)? else {
        return Err(refused(format!(
            "{} cannot be judged: {}",
            unit.id,
            crate::inputs_check::not_configured(target)
        )));
    };
    let prep = Prepared::for_program(target, unit, &PROGRAM_TOOLS)?;
    let facts = load_facts(target)?;
    let root = prep.base.root.clone();
    let plan = Plan::load(&Ledger::of_under(target, root.clone()).plan_path())?;
    let program = prepare_crate(target, &root, &facts, &plan, unit, true)?;

    // 2. The sandbox: tools write the unit's build folder and the program
    // crate's `target/` and `Cargo.lock`; they read the pieces' crates.
    let host = match sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let (target_dir, lock) = program.writes();
    let tool_profile = match &host {
        Some(host) => Some(sandbox::render_profile(&ProfileSpec {
            host,
            target_root: &root,
            toolchain: true,
            write_dirs: &[prep.build.clone(), target_dir],
            write_files: &[lock],
        })?),
        None => None,
    };
    let runner = Runner::new(
        &root,
        prep.base.allowlist.clone(),
        prep.base.timeout,
        tool_profile,
    )?;
    prep.base.learn_file_names(&runner)?;
    let confined = Confinement {
        runner: &runner,
        host: host.as_ref(),
        target_root: &root,
    };
    let finish = |inputs: VerdictInputs, mut checks: Vec<Check>| -> Verdict {
        for check in &mut checks {
            scrubber.scrub_check(check);
        }
        Verdict::drop_what_says_nothing(&mut checks);
        Verdict::new(unit.id.clone(), inputs, checks)
    };
    watch.part("ask the tools their versions");
    let rustc_version = tool_first_line(&runner, &["rustc", "-V"])?;
    let cc_version = tool_first_line(&runner, &["cc", "--version"])?;
    let program_now = match features {
        FeatureSnapshot::None => String::new(),
        _ => harness_core::features::program_digest_now(target, &facts),
    };

    // 3. The program, by cargo alone.
    watch.check("rust-build");
    // One whose Rust does what its C never does is red without being built.
    let built = match &program.beyond_its_c {
        None => build_program(&runner, &program).map(Ok),
        Some(why) => Ok(Err(why)),
    };
    watch.check(crate::SET_UP);
    watch.part("digest what is tested");
    // Digests of the tree tested, after the build (a fresh Cargo.lock is in
    // the crate's digest); every piece's Rust it was built from, so a
    // changed piece puts this verdict behind.
    let mut inputs = compute_inputs(target, unit, &facts)?;
    inputs.toolchain = vec![
        rustc_version,
        cc_version,
        format!("sandbox: {}", sandbox_mode()),
        CFLAGS_TOOLCHAIN_ENTRY.to_string(),
    ];
    if let Some(entry) = harness_core::status::configuration_entry(target, unit) {
        inputs.toolchain.push(entry);
    }
    inputs.toolchain.extend(prep.base.file_names_entry());
    inputs
        .toolchain
        .push(OBSERVABLE_TOOLCHAIN_ENTRY.to_string());
    inputs.dependencies = harness_core::deps::now(
        target,
        &facts,
        &plan,
        unit,
        harness_core::deps::Stand::AsItStands,
    )?;
    let program_now = if program_now.is_empty() {
        program_now
    } else {
        harness_core::features::program_as_it_stands(
            &program_now,
            &harness_core::features::accepted_rust(target),
            &unit.id,
        )
    };
    let bin = match built {
        Ok(Ok(bin)) => bin,
        Ok(Err(why)) => {
            let checks = vec![Check {
                name: "capabilities".into(),
                passed: false,
                detail: why.clone(),
            }];
            return Ok(finish(inputs, checks));
        }
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(e) => {
            let checks = vec![Check {
                name: "rust-build".into(),
                passed: false,
                detail: format!("the program crate failed to build: {e}"),
            }];
            return Ok(finish(inputs, checks));
        }
    };

    // 4. The all-C program; the cargo-built one placed beside it, as the
    // whole-program check places its mixed program.
    watch.check("whole-program");
    let c_files = program_c_files(&prep, unit)?;
    if let Err(i) = crate::perf::build::kept_c_files(&c_files, &replace_paths(&prep)) {
        return Err(Error::InvalidPlan(format!(
            "unit `{}`: replaces entry `{}` does not match any .c file of the program",
            unit.id,
            unit.oracle_param_list("replaces")
                .get(i)
                .cloned()
                .unwrap_or_default()
        )));
    }
    // Kept between checks where every run is confined (`kept_c`).
    let c = build_whole_c(&prep, &runner, confined.host.is_some(), &c_files, watch)?.path;
    let c_digest = harness_core::hash::file_hash(&c)?;
    let mixed = prep.build.join("whole_mixed");
    place(&bin, &mixed)?;
    let whole = WholePrograms {
        c,
        mixed: Some(mixed.clone()),
        c_digest,
    };

    // 5. The checks: the samples, the scenarios, the real inputs.
    watch.part("run the samples");
    let mut checks = sample_checks(&prep.build, &confined, &args, &whole, &mixed)?;
    watch.end_check();
    feature_step(&mut FeatureStepCtx {
        target,
        prep: &prep,
        unit,
        runner: &runner,
        confined: &confined,
        // Not built from: the step takes both programs from `whole`.
        rust_lib: &mixed,
        others: &[],
        whole: Some(&whole),
        features,
        program: &program_now,
        inputs: &mut inputs,
        checks: &mut checks,
        watch,
    })?;
    watch.check(REAL_INPUTS_CHECK);
    checks.push(real_inputs(&RealInputs {
        root: &root,
        ledger_dir: &prep.base.ledger,
        build: &prep.build,
        who: &unit.id,
        runner: &runner,
        host: host.as_ref(),
        args: &args,
        features,
        whole: &whole,
        name: &program.name,
    })?);
    Ok(finish(inputs, checks))
}

/// What the `real-inputs` check needs.
struct RealInputs<'a> {
    /// Canonical target root.
    root: &'a Path,
    /// The ledger folder (its `inputs/` is read).
    ledger_dir: &'a Path,
    /// The unit's build folder.
    build: &'a Path,
    /// Who is checked (named in a refusal).
    who: &'a str,
    /// The tools' runner (its profile and allowlist).
    runner: &'a Runner,
    /// The host folders for the run profile.
    host: Option<&'a HostDirs>,
    /// `[oracle.whole_program] args`.
    args: &'a [String],
    /// The person's features: their ways of running the program.
    features: &'a FeatureSnapshot,
    /// The all-C program and the cargo-built one.
    whole: &'a WholePrograms,
    /// The program's name: both programs run under it.
    name: &'a str,
}

/// Progress nobody reads: a verify prints its checks at the end.
struct Quiet;

impl crate::inputs_check::InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}

    fn runs(&mut self, _: u64, _: u64) {}
}

/// The `real-inputs` check: the real-inputs runs ([`ic::gather`] at most
/// [`core_program::MAX_REAL_INPUTS`] inputs, [`ic::shapes`], the scenario
/// runner, the same skip rules) of the all-C program against the
/// cargo-built one, each under the program's name in a folder of its own.
/// Passed when no run differs; its detail the summary line and the first
/// differences, at most [`MAX_DETAIL_BYTES`].
fn real_inputs(ctx: &RealInputs<'_>) -> Result<Check, Error> {
    let failed = |detail: String| Check {
        name: REAL_INPUTS_CHECK.into(),
        passed: false,
        detail,
    };
    if !ctx.whole.c_unchanged() {
        return Ok(failed(crate::C_PROGRAM_CHANGED.into()));
    }
    let Some(mixed) = &ctx.whole.mixed else {
        return Err(Error::Invariant(
            "internal: the real inputs were asked without the program".into(),
        ));
    };
    let dir = ctx.build.join("real-inputs");
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let dir = inside(ctx.who, "build folder", &dir, ctx.build)?;
    let c_bin = fresh_dir_for(&dir, "c", ctx.who)?.join(ctx.name);
    let m_bin = fresh_dir_for(&dir, "m", ctx.who)?.join(ctx.name);
    place(&ctx.whole.c, &c_bin)?;
    place(mixed, &m_bin)?;
    let c_digest = harness_core::hash::file_hash(&c_bin)?;
    let gathered = ic::gather(ctx.root, ctx.ledger_dir, core_program::MAX_REAL_INPUTS);
    let scenarios = match ctx.features {
        FeatureSnapshot::Valid { features, .. } => features.scenarios.as_slice(),
        _ => &[],
    };
    let (shapes, shapes_left_out) = ic::shapes(ctx.args, scenarios);
    let run_runner = Runner {
        timeout: Duration::from_secs(ic::RUN_TIMEOUT_SECS),
        ..ctx.runner.clone()
    };
    let confined = Confinement {
        runner: &run_runner,
        host: ctx.host,
        target_root: ctx.root,
    };
    let jobs = shapes.len() * gathered.inputs.len();
    let mut counts = Counts {
        inputs_found: gathered.found,
        inputs_run: gathered.inputs.len(),
        inputs_left_out: gathered.left_out,
        inputs_too_large: gathered.too_large,
        inputs_count_stopped: gathered.count_stopped,
        runs: jobs as u64,
        ..Counts::default()
    };
    let mut kept: BTreeMap<usize, Difference> = BTreeMap::new();
    let mut ways = crate::inputs_check::Ways::new(shapes.len(), gathered.inputs.len());
    let runs = Runs {
        confined: &confined,
        c_bin: &c_bin,
        m_bin: &m_bin,
        shapes: &shapes,
        inputs: &gathered.inputs,
    };
    run_all(&runs, jobs, &mut Quiet, |i, outcome| {
        tally(&mut counts, &mut kept, &mut ways, i, outcome)
    })?;
    let mut shapes = shapes;
    ways.mark(&mut shapes);
    // Without the sandbox a run could have rewritten the C program.
    if harness_core::hash::file_hash(&c_bin)? != c_digest {
        return Ok(failed(crate::C_PROGRAM_CHANGED.into()));
    }
    let report = Report {
        schema: ic::SCHEMA_NAME.to_string(),
        schema_version: ic::SCHEMA_VERSION,
        ran_at: String::new(),
        programs: Programs {
            c: c_digest,
            mixed: Some(harness_core::hash::file_hash(&m_bin)?),
        },
        pieces: Vec::new(),
        mixed_link: None,
        run_timeout_secs: ic::RUN_TIMEOUT_SECS,
        shapes,
        shapes_left_out,
        counts,
        differences: kept.into_values().collect(),
        named: None,
        no_library: Vec::new(),
        plan_pieces: None,
        stay_c: 0,
    };
    Ok(Check {
        name: REAL_INPUTS_CHECK.into(),
        passed: report.agrees(),
        detail: real_inputs_detail(&report),
    })
}

/// A `real-inputs` detail: the report's summary line (without the
/// command's own `inputs check: `), then the first
/// [`DETAIL_DIFFERENCES`] differences, each with every part that differed,
/// cut at [`MAX_DETAIL_BYTES`] on a character's edge.
fn real_inputs_detail(report: &Report) -> String {
    let summary = ic::summary_line(report);
    let mut detail = summary
        .strip_prefix("inputs check: ")
        .unwrap_or(&summary)
        .to_string();
    for d in report.differences.iter().take(DETAIL_DIFFERENCES) {
        let parts: Vec<String> = d.parts.iter().map(part_detail).collect();
        detail.push_str(&format!(
            " | {}: {}",
            ic::difference_words(report, d),
            parts.join("; ")
        ));
    }
    if detail.len() > MAX_DETAIL_BYTES {
        let mut end = MAX_DETAIL_BYTES;
        while !detail.is_char_boundary(end) {
            end -= 1;
        }
        detail.truncate(end);
        detail.push('…');
    }
    detail
}

/// One part of a difference with both sides (excerpts already printable,
/// [`ic::excerpt`]): `stdout differs at byte 3: C "12 7\n" / Rust "12 8\n"`.
fn part_detail(part: &ic::Part) -> String {
    match part.what.as_str() {
        "end" | "files" => ic::part_words(part),
        _ => format!(
            "{}: C \"{}\" / Rust \"{}\"",
            ic::part_words(part),
            part.c,
            part.rust
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(different: u64, differences: Vec<Difference>) -> Report {
        Report {
            schema: ic::SCHEMA_NAME.into(),
            schema_version: ic::SCHEMA_VERSION,
            ran_at: String::new(),
            programs: Programs {
                c: "blake3:c".into(),
                mixed: Some("blake3:m".into()),
            },
            pieces: Vec::new(),
            mixed_link: None,
            run_timeout_secs: ic::RUN_TIMEOUT_SECS,
            shapes: vec![ic::Shape {
                args: vec!["-c".into(), "{input}".into()],
                stdout: "pipe".into(),
                stdin: None,
                files: Vec::new(),
                from: vec![ic::WHOLE_PROGRAM_FROM.into()],
                env: Default::default(),
                one_result: None,
                counts: None,
            }],
            shapes_left_out: 0,
            counts: Counts {
                inputs_run: 4,
                runs: 4,
                identical: 4 - different,
                different,
                ..Counts::default()
            },
            differences,
            named: None,
            no_library: Vec::new(),
            plan_pieces: None,
            stay_c: 0,
        }
    }

    fn difference(input: &str) -> Difference {
        Difference {
            shape: 0,
            args: vec!["-c".into(), "{input}".into()],
            input: input.into(),
            parts: vec![ic::Part {
                what: "stdout".into(),
                offset: Some(3),
                c: "12 7\\n".into(),
                rust: "12 8\\n".into(),
            }],
        }
    }

    #[test]
    fn the_detail_says_the_summary_then_what_differed_bounded() {
        let green = real_inputs_detail(&report(0, Vec::new()));
        assert_eq!(
            green,
            "4 runs (4 inputs, 1 way): the Rust program and the C program agree on every one"
        );
        let red = real_inputs_detail(&report(2, vec![difference("a.txt"), difference("b.txt")]));
        assert!(red.starts_with("2 of 4 runs differ."), "{red}");
        assert!(
            red.contains(
                " | -c on a.txt (stdout differs at byte 3): stdout differs at byte 3: C \
                 \"12 7\\n\" / Rust \"12 8\\n\""
            ),
            "{red}"
        );
        let many: Vec<Difference> = (0..20)
            .map(|i| {
                let mut d = difference(&format!("{i}-{}", "x".repeat(4000)));
                d.parts[0].c = "y".repeat(4000);
                d
            })
            .collect();
        let long = real_inputs_detail(&report(4, many));
        assert!(
            long.len() <= MAX_DETAIL_BYTES + '…'.len_utf8(),
            "{}",
            long.len()
        );
        assert!(long.ends_with('…'));
    }

    #[test]
    fn the_program_is_built_by_cargo_alone() {
        let argv = cargo_build_argv(Path::new("/p/u_main_rs"), Path::new("/p/u_main_rs/target"))
            .expect("argv");
        assert_eq!(
            argv,
            [
                "cargo",
                "build",
                "--release",
                "--offline",
                "--manifest-path",
                "/p/u_main_rs/Cargo.toml",
                "--target-dir",
                "/p/u_main_rs/target"
            ]
        );
    }
}
