//! The real-inputs check (`harness inputs check`; docs/SCHEMAS.md
//! "`<ledger>/inputs-check.json`", docs/topics/judge.md "Many real
//! inputs"): the all-C program and the program as it stands — the Rust of
//! every piece in Rust, the C of the rest — built once each, then run on
//! many inputs in every way the program is run, through the scenario runner
//! ([`Confinement::run_scenario`]: a fresh folder per run, the input copied
//! in, the scenario sandbox), and compared as a scenario is
//! ([`ScenarioRun::same_result`]). For the first difference, each piece's C
//! is put back in turn to name the piece behind it.
//!
//! Once the piece holding `main` is accepted, the program as it stands is
//! the one cargo builds from its crate ([`crate::program`]), and the report
//! lists that piece too; the piece behind a difference is then looked for
//! on the program with the C `main` first, and not at all when a piece did
//! not build as a library of its own ([`Report::no_library`]).
//!
//! Which inputs, which ways, the report and its words are harness-core's
//! ([`harness_core::inputs_check`]); this module builds and runs. It
//! changes no piece's status and no verdict: the caller writes the report.

use crate::confine::{shown_offset, Confinement, Given, Left, ScenarioEnd, ScenarioRun};
use crate::exec::Runner;
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::scrub::Scrubber;
use crate::{
    deps, extra_link_args, first_diff, irregular_c_file, link_program, program_c_files_in,
    sandbox_mode, whole_program_args, Base, REQUIRED_TOOLS,
};
use harness_core::build_to::Pieces;
use harness_core::config::TargetContext;
use harness_core::deps::DependencyKind;
use harness_core::error::Error;
use harness_core::features::{self, FeatureSnapshot};
use harness_core::inputs_check::{
    self as ic, Counts, Difference, FoundInput, Named, Part, Piece, Programs, Report, Shape, Skip,
    Tried,
};
use harness_core::program::MAX_REAL_INPUTS;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The check's build folder under the ledger's `build/`: a dotted name, so
/// no unit id can be it (as the features map's `.features`).
pub const INPUTS_CHECK_BUILD_DIR: &str = ".inputs-check";

/// How often progress is reported while the runs go.
const PROGRESS_EVERY: Duration = Duration::from_secs(2);

/// What [`inputs_check`] reports while it works.
pub trait InputsProgress {
    /// A line in words ("Building the C program…").
    fn message(&mut self, text: &str);
    /// `done` of `of` runs finished (called at the start, every few
    /// seconds, and at the end).
    fn runs(&mut self, done: u64, of: u64);
}

/// What the check came to.
#[derive(Debug)]
pub enum InputsCheck {
    /// It did not run; the sentence says why and the way out.
    Refused(String),
    /// It ran (or found the program as it stands does not link): the report,
    /// and the files it ran on.
    Done(Box<Report>, RanOn),
}

/// The files a comparison ran on, as it found them: what [`crate::watched`]
/// makes some of its runs again on. Never listed a second time, for a file
/// may come or change while the comparison runs.
#[derive(Debug, Clone)]
pub struct RanOn {
    /// The first of its files, in their order: at most [`MAX_REAL_INPUTS`],
    /// the choice the check of the program's start makes.
    pub(crate) inputs: Vec<FoundInput>,
    /// They are the first so many that [`ic::gather`] lists. Where the
    /// comparison left no file out, one more file is one it would run.
    pub(crate) at_most: usize,
    /// Their [`harness_core::watched::files_digest`] before the first run.
    pub(crate) digest: String,
}

impl RanOn {
    /// Of `gathered`, which the comparison is about to run on.
    fn new(gathered: &ic::Gathered) -> RanOn {
        let n = gathered.inputs.len().min(MAX_REAL_INPUTS);
        let inputs = gathered.inputs[..n].to_vec();
        RanOn {
            digest: harness_core::watched::files_digest(&inputs),
            at_most: match gathered.left_out {
                0 => MAX_REAL_INPUTS,
                _ => n,
            },
            inputs,
        }
    }
}

/// Run the real-inputs check on `target`, at most `max_inputs` inputs (at
/// most [`ic::MAX_INPUTS`]). Refused, before anything is built, when the
/// whole-program check is off or no piece is in Rust. Every error and
/// every word of the report that came from a tool is scrubbed of this
/// machine's paths.
pub fn inputs_check(
    target: &TargetContext,
    max_inputs: usize,
    progress: &mut dyn InputsProgress,
) -> Result<InputsCheck, Error> {
    let scrubber = Scrubber::from_env(&target.root);
    check_inner(target, max_inputs, progress, &scrubber).map_err(|e| scrubber.scrub_error(e))
}

/// The refusal when the whole-program check is off: the `[SKIP]
/// whole-program` line's words, with the way to turn it on.
pub(crate) fn not_configured(target: &TargetContext) -> String {
    format!(
        "not run: the whole-program check is {} ({})",
        crate::WHOLE_PROGRAM_NOT_CONFIGURED,
        harness_core::program::whole_program_way_out_in(target)
    )
}

/// The refusal when no piece is in Rust.
pub const NO_PIECE_IN_RUST: &str = "no piece is in Rust yet: the two programs would be the same \
                                    — accept a piece's Rust first, then run this again";

/// The refusal when every accepted piece's Rust fails to build now.
const NO_RUST_BUILDS: &str = "no piece's Rust builds now, so the two programs would be the same — \
                              verify the pieces to see why";

/// The all-C program and the program as it stands, built ([`build_two`]):
/// what the real-inputs check runs, and what `harness build --to` hands
/// over (the same builds, so the two can never differ).
pub(crate) struct Two {
    /// The target's resolution.
    pub base: Base,
    /// The build folder under the ledger's `build/` (canonical).
    pub build: PathBuf,
    /// The host folders, when the sandbox is `sandbox-exec`.
    pub host: Option<HostDirs>,
    /// Runs the builds (the tool profile).
    pub runner: Runner,
    /// `[oracle] extra_link_args`.
    pub link_args: Vec<String>,
    /// `[oracle.whole_program] args`.
    pub wp_args: Vec<String>,
    /// The program's C files.
    pub c_files: Vec<PathBuf>,
    /// Every accepted piece but the one holding `main`, each built apart as
    /// a library: its staticlib, or its C when that build came to nothing,
    /// in the plan's execution order. While `main` is C the program as it
    /// stands links these; the one cargo builds uses none of them, so of
    /// that program they say nothing ([`Two::pieces`] does).
    pub inputs: Vec<deps::Input>,
    /// Every piece the program as it stands holds, in the plan's order,
    /// the piece holding `main` included once it is accepted, each with
    /// what is in that program: all Rust in the one cargo built.
    pub pieces: Vec<Piece>,
    /// The accepted piece holding `main`, when the program as it stands is
    /// the one cargo built from its crate.
    pub main: Option<String>,
    /// The program's name ([`features::program_name`]): both programs are
    /// `<build>/c/<name>` and `<build>/m/<name>`.
    pub name: String,
    /// The all-C program.
    pub c_bin: PathBuf,
    /// Its digest, taken right after the build.
    pub c_digest: String,
    /// The program as it stands.
    pub m_bin: PathBuf,
    /// `Err(words)` when the program as it stands did not build or link,
    /// in the linker's (or cargo's) words; `m_bin` is then not there.
    pub mixed: Result<(), String>,
}

impl Two {
    /// The Rust pieces' static libraries in the order the program as it
    /// stands links them (callers before their callees, as
    /// [`deps::as_it_stands`] orders them), each with its unit id.
    pub(crate) fn libraries(&self) -> Vec<(String, PathBuf)> {
        let order = deps::as_it_stands(&[], &self.inputs).1;
        order
            .into_iter()
            .filter_map(|lib| {
                self.inputs
                    .iter()
                    .find(|i| i.dependency.kind == DependencyKind::Rust && i.link.contains(&lib))
                    .map(|i| (i.dependency.unit.clone(), lib))
            })
            .collect()
    }

    /// The pieces of the program as it stands, for the words that say how much
    /// of it is Rust. Nothing that decides asks this: it asks [`Two::pieces`].
    pub(crate) fn counted(&self, target: &TargetContext) -> Pieces {
        counted(&self.pieces, ic::plan_pieces(target))
    }
}

/// `pieces` counted: those in Rust as they say it, whether or not the plan can
/// be read; how many the program has, and how many more stay C, as `harness
/// state status` counts them (`plan`). Without a plan that can be read, the
/// program has as many as `pieces`.
fn counted(pieces: &[Piece], plan: Option<ic::PlanPieces>) -> Pieces {
    Pieces {
        in_rust: pieces.iter().filter(|p| p.in_use == "rust").count(),
        of: plan.map_or(pieces.len(), |p| p.of),
        stay_c: plan.map_or(0, |p| p.stay_c),
    }
}

/// What [`build_two`] came to.
pub(crate) enum TwoBuilt {
    /// Not built; the sentence says why and the way out.
    Refused(String),
    /// Both built (or the second does not link: [`Two::mixed`]).
    Built(Box<Two>),
}

/// Build the two programs of `target` into the ledger's build folder
/// `dir_name`: the all-C program (its not building is an error), and the
/// program as it stands — the Rust of every accepted piece whose crate
/// builds, in release mode, the C of the rest; once the piece holding
/// `main` is accepted, the program cargo builds from its crate. Refused
/// before anything is built when the whole-program check is off, and, with
/// `need_rust`, when no piece is in Rust or none of their Rust builds now.
/// A piece whose crate does not build is said through `progress` and
/// linked as its C; in the program cargo built it is Rust all the same, and
/// what is said is that it did not build as a library of its own.
pub(crate) fn build_two(
    target: &TargetContext,
    dir_name: &str,
    need_rust: bool,
    progress: &mut dyn InputsProgress,
) -> Result<TwoBuilt, Error> {
    // 1. Preconditions, before anything is built.
    let Some(wp_args) = whole_program_args(target)? else {
        return Ok(TwoBuilt::Refused(not_configured(target)));
    };
    if need_rust && features::accepted_rust(target).is_empty() {
        return Ok(TwoBuilt::Refused(NO_PIECE_IN_RUST.to_string()));
    }
    let facts = crate::load_facts(target)?;
    let link_args = extra_link_args(target)?;
    let base = Base::resolve(target, dir_name, &REQUIRED_TOOLS)?;
    let root = base.root.clone();
    let (build_root, build) = base.build_dirs(dir_name)?;
    let plan = deps::accepted_except(target, &root, &facts, dir_name, None)?;
    // The piece holding `main`, once accepted: the program as it stands is
    // then the one cargo builds from its crate (its files written and the
    // crates checked here, before anything is built).
    let program = match accepted_main(target, &root)? {
        Some((plan_doc, main)) => Some((
            crate::program::prepare_crate(target, &root, &facts, &plan_doc, &main, false)?,
            main,
        )),
        None => None,
    };

    // 2. The sandbox: tools write the build folder and the pieces' crates'
    // `target/` and `Cargo.lock` (the program crate's too); every run is a
    // scenario run.
    let host = match sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let tool_profile = match &host {
        Some(host) => {
            let (dirs, mut files) = plan.writes();
            let mut write_dirs = vec![build.clone()];
            write_dirs.extend(dirs);
            if let Some((program, _)) = &program {
                let (dir, lock) = program.writes();
                write_dirs.push(dir);
                files.push(lock);
            }
            Some(sandbox::render_profile(&ProfileSpec {
                host,
                target_root: &root,
                toolchain: true,
                write_dirs: &write_dirs,
                write_files: &files,
            })?)
        }
        None => None,
    };
    let runner = Runner::new(&root, base.allowlist.clone(), base.timeout, tool_profile)?;
    base.learn_file_names(&runner)?;

    // 3. The two programs. The all-C one not building is the set-up's
    // problem: an error. Each program sits in its own folder under one
    // name, so a program that prints its own path prints `$PROGDIR/<name>`
    // on both sides.
    let c_files = program_c_files_in(&base, dir_name)?;
    if let Some(odd) = irregular_c_file(&c_files) {
        return Err(Error::Invariant(format!(
            "{} is not a regular file, so the C program cannot be built from it",
            odd.strip_prefix(&root).unwrap_or(odd).display()
        )));
    }
    let name = features::program_name(&target.config);
    progress.message("building the C program…");
    let c_bin = fresh_dir_for(&build, "c", dir_name)?.join(&name);
    // The kept C program's objects when they are current (`kept_c`): only
    // the link runs.
    let all = crate::kept_c::AllC {
        base: &base,
        link_args: &link_args,
        runner: &runner,
        build_root: &build_root,
        c_files: &c_files,
        keep: host.is_some(),
    };
    crate::kept_c::link_c(&all, &c_bin)
        .map_err(|e| Error::Invariant(format!("the C program does not build: {e}")))?;
    let c_digest = harness_core::hash::file_hash(&c_bin)?;
    progress.message("building the Rust of every piece in Rust…");
    let inputs = deps::inputs(target, &runner, &plan)?;
    // The program crate is built before the digests are taken (a freshly
    // made Cargo.lock is part of its digest too).
    let program_built = match &program {
        Some((program, main)) => {
            progress.message(&format!("building the program with cargo ({})…", main.id));
            match crate::program::build_program(&runner, program) {
                Ok(bin) => Some(Ok(bin)),
                Err(Error::Interrupted) => return Err(Error::Interrupted),
                Err(e) => Some(Err(e.to_string())),
            }
        }
        None => None,
    };
    // The digests as `state` will read them, taken after the builds (a
    // freshly made Cargo.lock is part of a crate's digest).
    let now = ic::pieces_now(target);
    let digests: BTreeMap<String, String> = now.iter().cloned().collect();
    // The program cargo built holds every piece's Rust: it took nothing of
    // `inputs`, so what came of a piece built apart says nothing of it.
    let by_cargo = program_built.as_ref().map(|built| built.is_ok());
    let mut pieces: Vec<Piece> = inputs
        .iter()
        .map(|i| Piece {
            unit: i.dependency.unit.clone(),
            rust: digests.get(&i.dependency.unit).cloned().unwrap_or_default(),
            in_use: match i.dependency.kind {
                DependencyKind::C if by_cargo != Some(true) => "c".to_string(),
                _ => "rust".to_string(),
            },
        })
        .collect();
    if let Some((_, main)) = &program {
        // In the plan's order, as `pieces_now` lists it: the other pieces
        // are the same list without it.
        let at = now
            .iter()
            .position(|(id, _)| *id == main.id)
            .map_or(pieces.len(), |p| p.min(pieces.len()));
        pieces.insert(
            at,
            Piece {
                unit: main.id.clone(),
                rust: digests.get(&main.id).cloned().unwrap_or_default(),
                in_use: "rust".to_string(),
            },
        );
    }
    let no_library = inputs
        .iter()
        .filter(|i| i.dependency.kind == DependencyKind::C);
    for unit in no_library.map(|i| &i.dependency.unit) {
        progress.message(&match by_cargo {
            Some(true) => format!(
                "{unit}'s Rust did not build as a library of its own this time; its Rust is in \
                 the program cargo built"
            ),
            // No program was made: nothing is used in it.
            Some(false) => format!("{unit}'s Rust does not build now (verify it to see why)"),
            None => {
                format!("{unit}'s Rust does not build now: its C is used (verify it to see why)")
            }
        });
    }
    if need_rust && pieces.iter().all(|p| p.in_use == "c") {
        return Ok(TwoBuilt::Refused(NO_RUST_BUILDS.to_string()));
    }
    progress.message("building the program as it stands…");
    let m_bin = fresh_dir_for(&build, "m", dir_name)?.join(&name);
    let mixed = match &program_built {
        // The program crate cargo built, placed under the program's name.
        Some(Ok(bin)) => crate::features::place(bin, &m_bin).map(Ok)?,
        Some(Err(words)) => Err(words.clone()),
        None => as_it_stands(&base, &link_args, &runner, &c_files, &inputs, None, &m_bin)?,
    };
    Ok(TwoBuilt::Built(Box::new(Two {
        base,
        build,
        host,
        runner,
        link_args,
        wp_args,
        c_files,
        inputs,
        pieces,
        main: program.map(|(_, main)| main.id),
        name,
        c_bin,
        c_digest,
        m_bin,
        mixed,
    })))
}

/// The body of [`inputs_check`].
fn check_inner(
    target: &TargetContext,
    max_inputs: usize,
    progress: &mut dyn InputsProgress,
    scrubber: &Scrubber,
) -> Result<InputsCheck, Error> {
    let two = match build_two(target, INPUTS_CHECK_BUILD_DIR, true, progress)? {
        TwoBuilt::Refused(why) => return Ok(InputsCheck::Refused(why)),
        TwoBuilt::Built(two) => two,
    };
    let Two {
        base,
        build,
        host,
        runner,
        link_args,
        wp_args,
        c_files,
        inputs,
        pieces,
        main,
        name,
        c_bin,
        c_digest,
        m_bin,
        mixed,
    } = *two;
    let root = base.root.clone();
    let run_runner = Runner {
        timeout: Duration::from_secs(ic::RUN_TIMEOUT_SECS),
        ..runner.clone()
    };
    let confined = Confinement {
        runner: &run_runner,
        host: host.as_ref(),
        target_root: &root,
    };
    let gathered = ic::gather(&root, &base.ledger, max_inputs);
    let ran_on = RanOn::new(&gathered);
    let snapshot = FeatureSnapshot::load(target);
    let scenarios = match &snapshot {
        FeatureSnapshot::Valid { features, .. } => features.scenarios.as_slice(),
        _ => &[],
    };
    let (shapes, shapes_left_out) = ic::shapes(&wp_args, scenarios);
    let plan = ic::plan_pieces(target);
    let mut report = Report {
        schema: ic::SCHEMA_NAME.to_string(),
        schema_version: ic::SCHEMA_VERSION,
        ran_at: harness_core::ledger::now_utc(),
        programs: Programs {
            c: c_digest.clone(),
            mixed: None,
        },
        pieces,
        mixed_link: None,
        run_timeout_secs: ic::RUN_TIMEOUT_SECS,
        shapes,
        shapes_left_out,
        counts: Counts {
            inputs_found: gathered.found,
            inputs_run: gathered.inputs.len(),
            inputs_left_out: gathered.left_out,
            inputs_too_large: gathered.too_large,
            inputs_count_stopped: gathered.count_stopped,
            ..Counts::default()
        },
        differences: Vec::new(),
        named: None,
        no_library: Vec::new(),
        plan_pieces: plan.map(|p| p.of),
        stay_c: plan.map_or(0, |p| p.stay_c),
    };
    match mixed {
        Ok(()) => report.programs.mixed = Some(harness_core::hash::file_hash(&m_bin)?),
        Err(words) => {
            // The result: red, in the linker's words, nothing run.
            report.mixed_link = Some(scrubber.apply(&words));
            report.counts.inputs_run = 0;
            return Ok(InputsCheck::Done(Box::new(report), ran_on));
        }
    }

    // 4. The runs.
    let jobs = report.shapes.len() * gathered.inputs.len();
    report.counts.runs = jobs as u64;
    progress.message(&ic::own_words(&root, &base.ledger, gathered.own));
    progress.message(&format!(
        "running {} in {}{} ({} runs, {} at a time)…",
        plural(gathered.inputs.len(), "input", "inputs"),
        plural(report.shapes.len(), "way", "ways"),
        ic::not_run_words(&report),
        ic::thousands(jobs as u64),
        ic::WORKERS
    ));
    let runs = Runs {
        confined: &confined,
        c_bin: &c_bin,
        m_bin: &m_bin,
        shapes: &report.shapes,
        inputs: &gathered.inputs,
    };
    let mut kept: BTreeMap<usize, Difference> = BTreeMap::new();
    let mut ways = Ways::new(report.shapes.len(), gathered.inputs.len());
    run_all(&runs, jobs, progress, |i, outcome| {
        tally(&mut report.counts, &mut kept, &mut ways, i, outcome)
    })?;
    ways.mark(&mut report.shapes);
    // Without the sandbox a run could have rewritten the C program; its
    // results would then mean nothing.
    if harness_core::hash::file_hash(&c_bin)? != c_digest {
        return Err(Error::Invariant(crate::C_PROGRAM_CHANGED.to_string()));
    }

    // 5. The piece behind the first difference. In the program cargo built
    // every piece is Rust, and the programs tried here hold the C of a piece
    // that has no library: a difference of that piece's would go away with
    // the C of any other, the start's first. No piece is named then.
    let no_library: Vec<String> = inputs
        .iter()
        .filter(|i| main.is_some() && i.dependency.kind == DependencyKind::C)
        .map(|i| i.dependency.unit.clone())
        .collect();
    if !kept.is_empty() && !no_library.is_empty() {
        report.no_library = no_library;
    } else if let Some((&first, _)) = kept.first_key_value() {
        let shape = &report.shapes[first / gathered.inputs.len()];
        let input = &gathered.inputs[first % gathered.inputs.len()];
        progress.message(
            "putting each piece's C back in turn, to name the piece behind the first difference…",
        );
        report.named = Some(name_piece(
            &NameCtx {
                base: &base,
                link_args: &link_args,
                runner: &runner,
                confined: &confined,
                c_files: &c_files,
                inputs: &inputs,
                c_bin: &c_bin,
                swap_bin: &fresh_dir(&build, "s")?.join(&name),
                main: main.as_deref(),
            },
            shape,
            input,
            progress,
        )?);
    }
    report.differences = kept.into_values().collect();
    Ok(InputsCheck::Done(Box::new(report), ran_on))
}

/// The plan and its piece holding `main` when that piece is accepted
/// (verified or merged, its crate present) and judged as the program
/// ([`harness_core::program::is_program_unit`]); `None` otherwise, or when
/// the plan cannot be read (the program as it stands is then the mixed
/// one, as [`deps::accepted_except`] reads it).
fn accepted_main(
    target: &TargetContext,
    root: &Path,
) -> Result<Option<(harness_core::Plan, harness_core::Unit)>, Error> {
    let ledger = harness_core::ledger::Ledger::of_under(target, root.to_path_buf());
    let Ok(plan) = harness_core::Plan::load(&ledger.plan_path()) else {
        return Ok(None);
    };
    let main = plan
        .units
        .iter()
        .find(|u| {
            harness_core::program::is_program_unit(u)
                && harness_core::deps::accepted_crate(&ledger, u).is_some()
        })
        .cloned();
    Ok(main.map(|main| (plan, main)))
}

/// `n` and its noun.
fn plural(n: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        ic::thousands(n as u64),
        if n == 1 { one } else { many }
    )
}

/// Count job `i`'s `outcome` in `counts` and under its way in `ways`, and
/// keep a difference in `kept` (the first [`ic::KEPT_DIFFERENCES`] by job
/// number).
pub(crate) fn tally(
    counts: &mut Counts,
    kept: &mut BTreeMap<usize, Difference>,
    ways: &mut Ways,
    i: usize,
    outcome: Outcome,
) {
    ways.count(i, &outcome);
    match outcome {
        Outcome::Identical { both_error, .. } => {
            counts.identical += 1;
            if both_error {
                counts.identical_both_error += 1;
            }
        }
        Outcome::Skipped(skip) => {
            *counts.skipped.entry(skip.token().to_string()).or_default() += 1;
        }
        Outcome::Different(d, _) => {
            counts.different += 1;
            kept.insert(i, *d);
            if kept.len() > ic::KEPT_DIFFERENCES {
                kept.pop_last();
            }
        }
    }
}

/// `<build>/<name>/`, emptied: each program is built into a folder of its
/// own.
fn fresh_dir(build: &Path, name: &str) -> Result<PathBuf, Error> {
    fresh_dir_for(build, name, INPUTS_CHECK_BUILD_DIR)
}

/// [`fresh_dir`] for `who` (named in a refusal): the program's own judge
/// places its two programs the same way.
pub(crate) fn fresh_dir_for(build: &Path, name: &str, who: &str) -> Result<PathBuf, Error> {
    let dir = build.join(name);
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.file_type().is_dir() => {
            std::fs::remove_dir_all(&dir).map_err(|e| Error::io(&dir, e))?
        }
        Ok(_) => std::fs::remove_file(&dir).map_err(|e| Error::io(&dir, e))?,
        Err(_) => {}
    }
    std::fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?;
    crate::inside(who, "build folder", &dir, build)
}

/// Build the program as it stands at `out`: the program's C without the
/// C of every piece linked as Rust, and those pieces' staticlibs — all but
/// `except`, whose C stays ([`deps::as_it_stands`], [`link_program`]).
/// `Ok(Err(words))` when it does not link.
fn as_it_stands(
    base: &Base,
    link_args: &[String],
    runner: &Runner,
    c_files: &[PathBuf],
    inputs: &[deps::Input],
    except: Option<&str>,
    out: &Path,
) -> Result<Result<(), String>, Error> {
    let others: Vec<deps::Input> = inputs
        .iter()
        .filter(|i| Some(i.dependency.unit.as_str()) != except)
        .cloned()
        .collect();
    let (kept, libs) = deps::as_it_stands(c_files, &others);
    let files: Vec<PathBuf> = kept.into_iter().chain(libs).collect();
    Ok(link_program(base, link_args, runner, out, files)?.map(|_| ()))
}

/// What one (way, input) run came to.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// The same result on both programs.
    Identical {
        /// Both ended with a non-zero exit.
        both_error: bool,
        /// What the C run gave ([`c_result`]).
        c_result: u64,
    },
    /// Not compared, and why.
    Skipped(Skip),
    /// Different results, the C side stable; what the C run gave
    /// ([`c_result`]).
    Different(Box<Difference>, u64),
}

/// A fingerprint of everything a C run gave: how it ended (its exit code),
/// its stdout, its stderr and what it left in its folder beyond the input it
/// was handed (names and bytes), and which of the files that stood beside it
/// are gone. A program that writes its answer to a file
/// prints the same on every input: its stdout alone would say it reads
/// nothing. Only compared within one check.
fn c_result(c: &ScenarioRun) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", c.end).hash(&mut h);
    c.stdout.hash(&mut h);
    c.stderr.hash(&mut h);
    c.after.hash_changes(&c.before, &c.beside, &mut h);
    h.finish()
}

/// What each way's runs came to ([`ic::Shape::counts`]), and whether every
/// input gave the C program one result ([`ic::Shape::one_result`]): seen run
/// by run, in any order.
pub(crate) struct Ways {
    /// Inputs per way: job `i` is way `i / inputs`.
    inputs: usize,
    /// Every way.
    ways: Vec<Way>,
}

/// One way of [`Ways`].
#[derive(Clone, Default)]
struct Way {
    /// The first result the C program gave, once a run was compared.
    first: Option<u64>,
    /// A later one was another.
    another: bool,
    /// Its runs.
    counts: ic::WayCounts,
}

impl Ways {
    /// For `ways` ways of `inputs` inputs each.
    pub(crate) fn new(ways: usize, inputs: usize) -> Ways {
        Ways {
            inputs: inputs.max(1),
            ways: vec![Way::default(); ways],
        }
    }

    /// Job `i` came to `outcome`.
    fn count(&mut self, i: usize, outcome: &Outcome) {
        let Some(way) = self.ways.get_mut(i / self.inputs) else {
            return;
        };
        way.counts.runs += 1;
        let c_result = match outcome {
            Outcome::Identical {
                both_error,
                c_result,
            } => {
                way.counts.identical += 1;
                way.counts.identical_both_error += u64::from(*both_error);
                *c_result
            }
            Outcome::Skipped(_) => {
                way.counts.skipped += 1;
                return;
            }
            Outcome::Different(_, c_result) => {
                way.counts.different += 1;
                *c_result
            }
        };
        way.another |= *way.first.get_or_insert(c_result) != c_result;
    }

    /// Each way's [`ic::Shape::counts`] and [`ic::Shape::one_result`]: the
    /// second true only when there was more than one input, every one of
    /// them was compared (a skipped run says nothing of what its input
    /// gives) and all gave the same.
    pub(crate) fn mark(&self, shapes: &mut [ic::Shape]) {
        for (shape, way) in shapes.iter_mut().zip(&self.ways) {
            shape.counts = Some(way.counts);
            shape.one_result = Some(
                !way.another
                    && self.inputs > 1
                    && way.counts.runs == self.inputs as u64
                    && way.counts.skipped == 0,
            );
        }
    }
}

/// What every run shares.
pub(crate) struct Runs<'a> {
    /// How the programs run.
    pub confined: &'a Confinement<'a>,
    /// The all-C program.
    pub c_bin: &'a Path,
    /// The program as it stands.
    pub m_bin: &'a Path,
    /// The ways.
    pub shapes: &'a [Shape],
    /// The inputs.
    pub inputs: &'a [FoundInput],
}

impl Runs<'_> {
    /// Run job `i`: way `i / inputs`, input `i % inputs`.
    pub(crate) fn one(&self, i: usize) -> Result<Outcome, Error> {
        let shape_index = i / self.inputs.len();
        let shape = &self.shapes[shape_index];
        let input = &self.inputs[i % self.inputs.len()];
        if !can_run(shape) {
            return Ok(Outcome::Skipped(Skip::FileUnusable));
        }
        let Ok(bytes) = input.bytes() else {
            return Ok(Outcome::Skipped(Skip::InputUnreadable));
        };
        let run = |bin: &Path| run_on(self.confined, bin, shape, input, &bytes);
        let c = run(self.c_bin)?;
        if let Some(skip) = c_unusable(&c) {
            return Ok(Outcome::Skipped(skip));
        }
        let mixed = run(self.m_bin)?;
        if c.same_result(&mixed) {
            return Ok(Outcome::Identical {
                both_error: matches!(c.end, ScenarioEnd::Exited(code) if code != 0),
                c_result: c_result(&c),
            });
        }
        // A difference counts only when the C program agrees with itself.
        let again = run(self.c_bin)?;
        if !c.same_result(&again) {
            return Ok(Outcome::Skipped(Skip::CUnstable));
        }
        Ok(Outcome::Different(
            Box::new(Difference {
                shape: shape_index,
                args: shape.args.clone(),
                input: input.shown.clone(),
                parts: parts(&c, &mixed),
            }),
            c_result(&c),
        ))
    }
}

/// Whether every file that stands beside the inputs in `shape` can be used: a
/// run without one of them would not be that way.
pub(crate) fn can_run(shape: &Shape) -> bool {
    shape.files.iter().all(|f| f.unusable().is_none())
}

/// One scenario run of `bin` in `shape` on `input` (its `bytes`).
fn run_on(
    confined: &Confinement<'_>,
    bin: &Path,
    shape: &Shape,
    input: &FoundInput,
    bytes: &[u8],
) -> Result<ScenarioRun, Error> {
    let name = shape.run_name(&input.run_name);
    let argv = shape.argv(&name);
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    confined.run_scenario(
        bin,
        &args,
        Given::in_form(shape, &name, bytes),
        None,
        shape.stdout(),
        &shape.variables(),
    )
}

/// Every job, [`ic::WORKERS`] at a time; `take` sees each outcome on this
/// thread with its job number (in whatever order they finish: the caller
/// orders by the number). The first error stops the workers and is
/// returned (an interrupt before any other).
pub(crate) fn run_all(
    runs: &Runs<'_>,
    jobs: usize,
    progress: &mut dyn InputsProgress,
    mut take: impl FnMut(usize, Outcome),
) -> Result<(), Error> {
    run_until(runs, jobs, None, progress, |i, outcome| {
        // Without a time limit every job is run.
        if let Some(outcome) = outcome {
            take(i, outcome);
        }
    })
}

/// [`run_all`], no job started once `until` has passed: `take` gets `None`
/// for each of those. A job started before then goes on to its own end.
pub(crate) fn run_until(
    runs: &Runs<'_>,
    jobs: usize,
    until: Option<Instant>,
    progress: &mut dyn InputsProgress,
    mut take: impl FnMut(usize, Option<Outcome>),
) -> Result<(), Error> {
    let mut failed: Option<Error> = None;
    progress.runs(0, jobs as u64);
    let mut done = 0u64;
    let mut said = Instant::now();
    crate::pool::run(
        jobs,
        ic::WORKERS,
        &|i| match until {
            Some(until) if Instant::now() >= until => Ok(None),
            _ => runs.one(i).map(Some),
        },
        &|outcome| outcome.is_err(),
        crate::pool::StopAt::Taken,
        |i, outcome| {
            done += 1;
            match outcome {
                Ok(outcome) if failed.is_none() => take(i, outcome),
                Ok(_) => {}
                Err(e) => {
                    if failed.is_none() || matches!(e, Error::Interrupted) {
                        failed = Some(e);
                    }
                }
            }
            if failed.is_none() && (said.elapsed() >= PROGRESS_EVERY || done == jobs as u64) {
                progress.runs(done, jobs as u64);
                said = Instant::now();
            }
        },
    );
    match failed {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Why the C side of a run cannot be compared, or `None` when it exited.
pub(crate) fn c_unusable(c: &ScenarioRun) -> Option<Skip> {
    match c.end {
        ScenarioEnd::Exited(_) if c.after == Left::TooMuch => Some(Skip::COverflow),
        ScenarioEnd::Exited(_) => None,
        ScenarioEnd::Signaled(_) => Some(Skip::CCrashed),
        ScenarioEnd::TimedOut => Some(Skip::CTimedOut),
        ScenarioEnd::Overflow => Some(Skip::COverflow),
        ScenarioEnd::ExecFailed => Some(Skip::CExecFailed),
    }
}

/// Whether what differed is that the second program ended as `end` where the
/// C did not: a time-out or a failed start says little on a busy computer.
pub(crate) fn ended_as(d: &Difference, end: &ScenarioEnd) -> bool {
    d.parts
        .iter()
        .any(|p| p.what == "end" && p.rust == end_words(end))
}

/// How a run ended, in words that follow "it ended with".
fn end_words(end: &ScenarioEnd) -> String {
    match end {
        ScenarioEnd::Exited(code) => format!("exit {code}"),
        ScenarioEnd::Signaled(n) => format!("signal {n}"),
        ScenarioEnd::TimedOut => format!("a time-out after {} s", ic::RUN_TIMEOUT_SECS),
        ScenarioEnd::Overflow => "more output than the cap".into(),
        ScenarioEnd::ExecFailed => "a failed start".into(),
    }
}

/// What differs between the C run `c` and the Rust run `rust`, in order:
/// how they ended, stdout, stderr, the files they left. A stream's offset is
/// where a person counts its first differing byte; its excerpts are short
/// and printable ([`ic::excerpt`]).
fn parts(c: &ScenarioRun, rust: &ScenarioRun) -> Vec<Part> {
    let mut parts = Vec::new();
    if c.end != rust.end {
        parts.push(Part {
            what: "end".into(),
            offset: None,
            c: end_words(&c.end),
            rust: end_words(&rust.end),
        });
    }
    for (what, a, b) in [
        ("stdout", &c.stdout, &rust.stdout),
        ("stderr", &c.stderr, &rust.stderr),
    ] {
        if a != b {
            let at = first_diff(a, b);
            parts.push(Part {
                what: what.into(),
                offset: Some(shown_offset(a, at) as u64),
                c: ic::excerpt(a, at),
                rust: ic::excerpt(b, at),
            });
        }
    }
    if !c.after.same_but_time(&rust.after) {
        let [left, rust_left] = c.told([&c.after, &rust.after]);
        parts.push(Part {
            what: "files".into(),
            offset: None,
            c: crate::left::two_run_differences(&left, &rust_left).join("; "),
            rust: String::new(),
        });
    }
    parts
}

/// What naming the piece needs.
struct NameCtx<'a> {
    /// The target's resolution.
    base: &'a Base,
    /// `[oracle] extra_link_args`.
    link_args: &'a [String],
    /// Runs the builds.
    runner: &'a Runner,
    /// Runs the programs.
    confined: &'a Confinement<'a>,
    /// The program's C files.
    c_files: &'a [PathBuf],
    /// Every piece as the program stands links it.
    inputs: &'a [deps::Input],
    /// The all-C program.
    c_bin: &'a Path,
    /// Where each swapped program is built.
    swap_bin: &'a Path,
    /// The accepted piece holding `main`, when the program compared was the
    /// one cargo built: its C back is the program with the C `main` and
    /// every piece's Rust.
    main: Option<&'a str>,
}

/// For each piece in Rust, in the plan's order (at most
/// [`ic::MAX_NAMED_PIECES`]): the program built with that piece's C back,
/// run on the differing (`shape`, `input`), compared with the C program's
/// result. The pieces whose swap makes the difference go away are named.
/// When the program compared was the cargo-built one (`ctx.main`), the
/// piece holding `main` is tried first — the program with the C `main` and
/// every piece's Rust — and named alone when that agrees with the C; else
/// the swaps run as above, each with the C `main`.
fn name_piece(
    ctx: &NameCtx<'_>,
    shape: &Shape,
    input: &FoundInput,
    progress: &mut dyn InputsProgress,
) -> Result<Named, Error> {
    let rust: Vec<&str> = ctx
        .inputs
        .iter()
        .filter(|i| i.dependency.kind == DependencyKind::Rust)
        .map(|i| i.dependency.unit.as_str())
        .collect();
    let mut named = Named {
        tried: Vec::new(),
        goes_away_with: Vec::new(),
        not_tried: rust.len().saturating_sub(ic::MAX_NAMED_PIECES),
    };
    let bytes = input
        .bytes()
        .map_err(|why| Error::Invariant(format!("{} cannot be read again: {why}", input.shown)))?;
    let c = run_on(ctx.confined, ctx.c_bin, shape, input, &bytes)?;
    if let Some(main) = ctx.main {
        progress.message(&format!("{main} as C…"));
        let outcome = match as_it_stands(
            ctx.base,
            ctx.link_args,
            ctx.runner,
            ctx.c_files,
            ctx.inputs,
            None,
            ctx.swap_bin,
        )? {
            Err(_) => "does-not-link",
            Ok(()) => {
                let swapped = run_on(ctx.confined, ctx.swap_bin, shape, input, &bytes)?;
                if swapped.same_result(&c) {
                    "goes-away"
                } else {
                    "stays"
                }
            }
        };
        named.tried.push(Tried {
            unit: main.to_string(),
            outcome: outcome.to_string(),
        });
        if outcome == "goes-away" {
            named.goes_away_with.push(main.to_string());
            return Ok(named);
        }
    }
    for unit in rust.into_iter().take(ic::MAX_NAMED_PIECES) {
        progress.message(&format!("{unit} as C…"));
        let outcome = match as_it_stands(
            ctx.base,
            ctx.link_args,
            ctx.runner,
            ctx.c_files,
            ctx.inputs,
            Some(unit),
            ctx.swap_bin,
        )? {
            Err(_) => "does-not-link",
            Ok(()) => {
                let swapped = run_on(ctx.confined, ctx.swap_bin, shape, input, &bytes)?;
                if swapped.same_result(&c) {
                    named.goes_away_with.push(unit.to_string());
                    "goes-away"
                } else {
                    "stays"
                }
            }
        };
        named.tried.push(Tried {
            unit: unit.to_string(),
            outcome: outcome.to_string(),
        });
    }
    Ok(named)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run that exited with `code`, printed `stdout`, left nothing.
    fn exited(code: i32, stdout: &[u8]) -> ScenarioRun {
        ScenarioRun {
            end: ScenarioEnd::Exited(code),
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
            collected: None,
            before: Left::Entries(Vec::new()),
            after: Left::Entries(Vec::new()),
            beside: Vec::new(),
        }
    }

    /// How many are in Rust is what the pieces say, never what a second
    /// reading of the plan gives: no plan takes nothing from it.
    #[test]
    fn the_pieces_in_rust_are_counted_without_the_plan() {
        let piece = |unit: &str, in_use: &str| Piece {
            unit: unit.into(),
            rust: "blake3:1".into(),
            in_use: in_use.into(),
        };
        let pieces = [
            piece("u-a", "rust"),
            piece("u-b", "c"),
            piece("u-c", "rust"),
        ];
        let said = |in_rust, of, stay_c| Pieces {
            in_rust,
            of,
            stay_c,
        };
        assert_eq!(counted(&pieces, None), said(2, 3, 0));
        let plan = ic::PlanPieces { of: 30, stay_c: 1 };
        assert_eq!(counted(&pieces, Some(plan)), said(2, 30, 1));
    }

    #[test]
    fn each_way_says_whether_every_input_gave_the_c_program_one_result() {
        let mut shapes = ic::shapes(&["-a".into()], &[]).0;
        shapes.push(shapes[0].clone());
        shapes.push(shapes[0].clone());
        shapes.push(shapes[0].clone());
        // Four ways of three inputs, seen out of order: the first gave one
        // result on every input, the second two; of the third one input was
        // compared, of the fourth two, alike (the others skipped: nobody
        // knows what they give).
        let same = |c_result| Outcome::Identical {
            both_error: c_result == 1,
            c_result,
        };
        let not = || Outcome::Skipped(Skip::CTimedOut);
        let mut ways = Ways::new(4, 3);
        for (i, outcome) in [
            (2, same(7)),
            (0, same(7)),
            (1, same(7)),
            (3, same(1)),
            (5, same(2)),
            (4, same(1)),
            (6, same(9)),
            (7, not()),
            (8, not()),
            (9, same(4)),
            (10, not()),
            (11, same(4)),
        ] {
            ways.count(i, &outcome);
        }
        ways.mark(&mut shapes);
        let marks: Vec<Option<bool>> = shapes.iter().map(|s| s.one_result).collect();
        assert_eq!(marks, [Some(true), Some(false), Some(false), Some(false)]);
        // Each way's own counts.
        let counts: Vec<[u64; 5]> = shapes
            .iter()
            .filter_map(|s| s.counts)
            .map(|c| {
                [
                    c.runs,
                    c.identical,
                    c.identical_both_error,
                    c.skipped,
                    c.different,
                ]
            })
            .collect();
        assert_eq!(
            counts,
            [
                [3, 3, 0, 0, 0],
                [3, 3, 2, 0, 0],
                [3, 1, 0, 2, 0],
                [3, 2, 0, 1, 0]
            ]
        );
        // Identical and different runs both count, by their C result.
        let mut counts = Counts::default();
        let mut kept = BTreeMap::new();
        let mut ways = Ways::new(1, 2);
        tally(
            &mut counts,
            &mut kept,
            &mut ways,
            0,
            Outcome::Identical {
                both_error: false,
                c_result: 5,
            },
        );
        tally(
            &mut counts,
            &mut kept,
            &mut ways,
            1,
            Outcome::Different(
                Box::new(Difference {
                    shape: 0,
                    args: vec![],
                    input: "x".into(),
                    parts: vec![],
                }),
                5,
            ),
        );
        let mut shapes = ic::shapes(&[], &[]).0;
        ways.mark(&mut shapes);
        assert_eq!(shapes[0].one_result, Some(true));
        assert_eq!(
            shapes[0].counts.map(|c| (c.identical, c.different)),
            Some((1, 1))
        );
        assert_eq!((counts.identical, counts.different), (1, 1));
    }

    /// A look that holds `files`, each a name and its content's digest.
    fn holding(files: &[(&str, &str)]) -> Left {
        Left::Entries(
            files
                .iter()
                .map(|(name, content)| crate::left::Entry {
                    path: name.as_bytes().to_vec(),
                    kind: crate::left::Kind::File,
                    mode: 0o644,
                    size: 1,
                    content: Some((*content).to_string()),
                    target: None,
                    mtime: None,
                })
                .collect(),
        )
    }

    /// Of files beside the input, a difference tells of those a run made or
    /// changed; of an input alone it counts the input too, as it always has.
    #[test]
    fn a_difference_does_not_count_the_files_no_run_touched() {
        let left = |out: &str, beside: &[&str]| {
            let mut c = exited(0, b"");
            let there = [("in", "in"), ("x", "x")];
            c.before = holding(&there);
            c.after = holding(&[there[0], there[1], ("z", out)]);
            c.beside = beside.iter().map(|s| (*s).to_string()).collect();
            c
        };
        let words = |beside: &[&str]| {
            let parts = parts(&left("1", beside), &left("2", beside));
            assert_eq!((parts.len(), parts[0].what.as_str()), (1, "files"));
            parts[0].c.clone()
        };
        assert_eq!(
            words(&["x"]),
            "file 1 of 1 differs: contents (sizes 1 vs 1)"
        );
        assert_eq!(words(&[]), "file 3 of 3 differs: contents (sizes 1 vs 1)");
    }

    /// Two C runs gave the same only when all four agree: the exit code,
    /// stdout, stderr and the files left beyond the input itself.
    #[test]
    fn what_a_run_gave_is_its_end_both_streams_and_the_files_it_left() {
        let run = |input: &str| {
            let mut c = exited(0, b"");
            c.before = holding(&[(input, input)]);
            c.after = c.before.clone();
            c
        };
        // Two inputs of other names and bytes, nothing said, nothing left:
        // the same. The input itself is not something the run left.
        assert_eq!(c_result(&run("a.txt")), c_result(&run("b.txt")));
        // A file of one name and other bytes: not the same (`zstd -o out`).
        let leaves = |input: &str, name: &str, content: &str| {
            let mut c = run(input);
            c.after = holding(&[(input, input), (name, content)]);
            c
        };
        let a = leaves("a.txt", "out", "1");
        assert_eq!(c_result(&a), c_result(&leaves("b.txt", "out", "1")));
        assert_ne!(c_result(&a), c_result(&leaves("b.txt", "out", "2")));
        assert_ne!(c_result(&a), c_result(&leaves("b.txt", "other", "1")));
        assert_ne!(c_result(&a), c_result(&run("a.txt")));
        // Of the files that stood beside it, which one is gone.
        let without = |gone: &str| {
            let mut c = run("a.txt");
            let all = [("a.txt", "a.txt"), ("x", "x"), ("y", "y")];
            c.before = holding(&all);
            c.after = holding(&all.into_iter().filter(|f| f.0 != gone).collect::<Vec<_>>());
            c.beside = vec!["x".into(), "y".into()];
            c
        };
        assert_eq!(c_result(&without("x")), c_result(&without("x")));
        assert_ne!(c_result(&without("x")), c_result(&without("y")));
        assert_eq!(c_result(&without("")), c_result(&run("a.txt")));
        // The input taken away, or written over.
        let mut gone = run("a.txt");
        gone.after = Left::Entries(Vec::new());
        assert_ne!(c_result(&gone), c_result(&run("a.txt")));
        let mut over = run("a.txt");
        over.after = holding(&[("a.txt", "other bytes")]);
        assert_ne!(c_result(&over), c_result(&run("a.txt")));
        // The streams and the exit code.
        let mut said = run("a.txt");
        said.stderr = b"a warning".to_vec();
        assert_ne!(c_result(&said), c_result(&run("a.txt")));
        assert_ne!(c_result(&exited(0, b"x")), c_result(&exited(0, b"y")));
        assert_ne!(c_result(&exited(0, b"")), c_result(&exited(1, b"")));
    }

    #[test]
    fn a_difference_names_its_stream_offset_and_bounded_excerpts() {
        let mut c_out = b"line one\n".repeat(200);
        let mut rust_out = c_out.clone();
        rust_out[1204] = b'X';
        c_out.extend_from_slice(b"\x01\xff");
        let c = exited(0, &c_out);
        let rust = exited(0, &rust_out);
        let parts = parts(&c, &rust);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].what, "stdout");
        assert_eq!(parts[0].offset, Some(1204));
        for side in [&parts[0].c, &parts[0].rust] {
            // At most 64 bytes, each shown in at most four characters.
            assert!(side.chars().count() <= 2 + 64 * 4, "{side}");
            assert!(side
                .chars()
                .all(|ch| ch == '…' || (' '..='~').contains(&ch)));
        }
        assert!(parts[0].rust.contains('X'));
        // `$` is written `$$` in a rewritten stream: the offset counts it once.
        let c = exited(0, b"$$1 a");
        let rust = exited(0, b"$$1 b");
        assert_eq!(super::parts(&c, &rust)[0].offset, Some(3));
    }

    #[test]
    fn how_a_run_ended_and_the_files_it_left_are_parts_too() {
        let c = exited(0, b"same");
        let mut rust = exited(0, b"same");
        rust.end = ScenarioEnd::Signaled(11);
        rust.after = Left::TooMuch;
        let parts = parts(&c, &rust);
        let what: Vec<&str> = parts.iter().map(|p| p.what.as_str()).collect();
        assert_eq!(what, ["end", "files"]);
        assert_eq!(
            (parts[0].c.as_str(), parts[0].rust.as_str()),
            ("exit 0", "signal 11")
        );
    }

    #[test]
    fn an_unusable_c_run_is_a_skip_by_its_reason() {
        let mut c = exited(3, b"");
        assert_eq!(c_unusable(&c), None);
        c.after = Left::TooMuch;
        assert_eq!(c_unusable(&c), Some(Skip::COverflow));
        for (end, skip) in [
            (ScenarioEnd::TimedOut, Skip::CTimedOut),
            (ScenarioEnd::Signaled(9), Skip::CCrashed),
            (ScenarioEnd::Overflow, Skip::COverflow),
            (ScenarioEnd::ExecFailed, Skip::CExecFailed),
        ] {
            let mut c = exited(0, b"");
            c.end = end;
            assert_eq!(c_unusable(&c), Some(skip));
        }
    }
}
