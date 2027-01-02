//! Oracle strategies: concrete [`OracleStrategy`] implementations.
//!
//! At M1 there is one strategy, [`CAbiDifferential`] — the M0 zopfli oracle
//! generalized to any unit and target. It proves a unit's Rust staticlib is
//! observably identical to the C it replaces via a differential driver, a
//! mixed whole-program build over deterministic samples, and a sanitizer run.
//! Verdicts are content-bound (docs/SCHEMAS.md "Verdicts"): digests and
//! toolchain strings, never timestamps.
//!
//! Subprocess discipline (§12.2): explicit argv arrays, the core-owned
//! `[oracle] allowlist` in `harness.toml` for named tools, working directory
//! pinned to the target root, writes confined to the ledger build dir and the
//! unit crate's own `target/`. Binaries the oracle itself just built are run
//! by path and are exempt from the name allowlist, as in M0.
//!
//! M3 trust boundaries (docs/SCHEMAS.md "Trust boundaries") — target-owned
//! files are hostile input and model output is untrusted code, so:
//! - `[oracle] extra_link_args` accepts only `-l<name>`;
//! - every path derived from the plan is canonicalized and must stay inside
//!   the target root (the unit crate inside `migration/units/<id>/`);
//! - every child gets a scrubbed environment and a wall-clock timeout
//!   (`[oracle] timeout_secs`, default 120) — module `exec`; each child leads
//!   its own process group and a timeout kills the whole group, so a
//!   grandchild cannot outlive the run that spawned it;
//! - on macOS every build and every run is wrapped in `sandbox-exec` — module
//!   `sandbox`; the mode applied is recorded as `sandbox: <mode>` in
//!   `inputs.toolchain` (see [`sandbox_mode`]). A built-binary run is confined
//!   further: it may `exec` nothing but itself;
//! - the `symbol-set` check (module `symbols`) refuses candidates whose
//!   staticlib exports anything but the unit's symbols, or which smuggle a
//!   pre-main constructor into an init/term section beyond the baseline;
//! - every [`Check`] detail and every error carrying a command line or tool
//!   stderr is machine-path-scrubbed (module `scrub`) before it leaves the
//!   crate, so committed verdicts are byte-identical across machines.
//!
//! M4 additions (docs/M4-DESIGN.md §R):
//! - every C compile passes `-ffp-contract=off` (R4: Apple clang on arm64
//!   fuses multiply-add even at `-O0`; the reference Linux build and Rust do
//!   not) and gets `-I` for `[target] include_dirs` after the source dir
//!   (a file-list target: the configuration's flags, then each file's own
//!   folders, `Base::file_args`; several C sources are compiled one by one
//!   and linked once); the flag is recorded as `cflags: -ffp-contract=off` in `toolchain`;
//! - (post-M4) a clean run's observable behavior is stdout AND stderr,
//!   recorded as `observable: stdout+stderr` in `toolchain` — records
//!   without it were judged by the stdout-only oracle;
//! - every run of a built binary is confined (module `confine`, R1): a fresh
//!   per-run `TMPDIR`, no reads under the home dir or the target root beyond
//!   the binary and its listed inputs; a unit's test program (the driver)
//!   starts every run in its own empty folder inside that temp dir, never
//!   the project, and what a run leaves there is compared too, times aside
//!   (2026-11-29; a file unit's validation records `observable:
//!   stdout+stderr+files`);
//! - two new gating checks right after `symbol-set`, each ending the run on
//!   failure: `capabilities` (R2, module `capabilities`) and `driver-shape`
//!   (R1, module `shape`);
//! - the whole-program check is opt-in via `[oracle.whole_program] args`
//!   (R8);
//! - [`validate_driver`]: C-vs-C self-validation of a generated driver with
//!   mutation adequacy (module `validate`, R5); [`check_in_place_timed`]
//!   holds the same test program, copied to where it lives, to a green
//!   validation made in the same run (one build, one run) and says whether
//!   that validation's record holds there.
//!
//! What the oracle does NOT prove (docs/SCHEMAS.md "Trust boundaries"): the
//! `sanitizers` check instruments the C baseline and driver only. Stable Rust
//! has no AddressSanitizer, so the candidate's `ffi.rs` shim is NOT
//! sanitizer-verified — its safety rests on the compiler-enforced shim
//! structure (`#[deny(unsafe_code)]` in `logic`, `unsafe` confined to `ffi`)
//! and on the differential and symbol-set checks, not on ASan/UBSan coverage.
//!
//! Dependency note: this crate depends on `harness-scan` (a workspace path
//! dependency, no crates.io addition) for exactly three pure functions —
//! `mutants`, `lint_driver` and the project map's `file_facts` — so the
//! tree-sitter C grammar has a single owner and the oracle never
//! re-implements C parsing.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod bench;
mod boundary;
mod boundary_run;
mod build_to;
mod cache_folder;
mod capabilities;
mod checked_build;
mod clear;
mod confine;
mod cut;
mod deps;
mod diff_lines;
mod doctor;
mod exec;
mod export;
mod featuremap;
mod features;
mod file_names;
mod fresh_build;
mod held;
mod in_build;
mod include_rule;
mod inputs_check;
mod kept_c;
mod layouts;
mod left;
mod link_failure;
mod live_runs;
mod objsyms;
mod other_pieces;
mod out_folder;
mod own_headers;
mod own_tests;
mod perf;
mod pool;
mod probebuild;
mod probecopy;
mod program;
pub mod projectmap;
mod reach;
mod repeat;
mod rust_names;
mod sandbox;
mod sanitizer_words;
mod sanitizers_rust;
mod scrub;
mod shape;
mod signals;
mod stdout_by_line;
mod symbols;
#[cfg(test)]
mod testutil;
mod unit_crate;
mod validate;
mod watched;

pub use boundary::{BoundaryReport, ParamFigures};
pub use build_to::{build_to, BuildToOutcome, BuildToRequest, BuiltPrograms, BUILD_TO_BUILD_DIR};
pub use clear::not_removed;
pub use cut::{keep_cuts, CutsKept};
#[doc(hidden)]
pub use cut::{with_spoiled_cuts, Spoiled as SpoiledCuts};
pub use diff_lines::source_line_shown;
pub use doctor::{
    check_computer, CheckUp, Companion, CompanionState, DoctorCheck, DoctorOptions, Finding, Found,
    Step,
};
pub use exec::{cancelled, kill_live_process_groups, missing_toolchain_sentence};
pub use export::{
    export, ExportFailed, ExportOutcome, ExportProgress, ExportRequest, Exported, EXPORT_BUILD_DIR,
};
pub use featuremap::{map_features, remove_live_scratch_dirs, MapProgress, FEATURES_BUILD_DIR};
pub use in_build::in_build;
pub use inputs_check::{
    inputs_check, InputsCheck, InputsProgress, RanOn, INPUTS_CHECK_BUILD_DIR, NO_PIECE_IN_RUST,
};
pub use layouts::layouts;
pub use own_tests::{OwnTests, OwnTestsOpened, OwnTestsRan, OwnTestsTold, OWN_TESTS_BUILD_DIR};
pub use perf::load::{cores_now, load_now, perf_busy_now_words};
pub use perf::measure::C_ONLY_ALONE as PERF_C_ONLY_ALONE;
pub use perf::measure::{
    perf_computer_if_cached, perf_launcher_cache, perf_measurable, perf_measurable_for_currency,
    perf_run, perf_selection, LauncherCache, PerfProgress, PerfRequest, PerfSelection, PerfSummary,
    RowSide,
};
pub use perf::tools::perf_compilers;
#[doc(hidden)]
pub use pool::with_build_jobs;
#[doc(hidden)]
pub use probebuild::{
    last_map_most_file_compiles, last_map_pass_compiles, with_map_bounds, MapBounds,
};
pub use program::{ProgramDifferential, REAL_INPUTS_CHECK};
pub use reach::watched_lines;
pub use sandbox::sandbox_mode;
pub use validate::{
    check_in_place_timed, directive_pass, measure_again, test_link, validate_driver,
    validate_driver_pinned, validate_driver_timed, Difference, InPlace, Pinned, TestLink,
};
#[doc(hidden)]
pub use validate::{with_trial_seam, TrialSeam};
pub use watched::{watch as watch_real_inputs, WATCHED_BUILD_DIR};

/// The name of a judge's time outside its checks (reading the plan, asking
/// the tools their versions, digesting what is tested, building the pieces
/// it calls), as its printed times line and its times file name it.
pub(crate) const SET_UP: &str = "set-up";

use confine::{Confinement, DriverRun};
use exec::{RunFailure, RunOutput, Runner};
use features::{feature_step, FeatureStepCtx};
use harness_core::config::flags::Flag;
use harness_core::config::{Form, TargetContext};
use harness_core::did_not_end;
use harness_core::error::Error;
use harness_core::features::{FeatureSnapshot, Sample};
use harness_core::hash;
use harness_core::ledger::Ledger;
use harness_core::timings::{RunTimes, Stopwatch};
use harness_core::traits::OracleStrategy;
use harness_core::verdict::{Check, VerdictInputs};
use harness_core::{Facts, Unit, Verdict};
use sandbox::{HostDirs, ProfileSpec};
use scrub::Scrubber;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tools the c-abi-differential kind runs by name; all four must be on the
/// core-owned `[oracle] allowlist`.
const REQUIRED_TOOLS: [&str; 4] = ["cc", "cargo", "rustc", "nm"];

/// Passed to EVERY C compile the oracle runs (R4). Without it Apple clang on
/// arm64 contracts `a*b+c` into an FMA even at `-O0`, while the reference
/// Linux x86-64 build and Rust never do, so float-heavy units would differ
/// for reasons that are not the translation's fault.
pub(crate) const FP_CONTRACT_OFF: &str = "-ffp-contract=off";

/// The `inputs.toolchain` entry recording [`FP_CONTRACT_OFF`].
pub(crate) const CFLAGS_TOOLCHAIN_ENTRY: &str = "cflags: -ffp-contract=off";

/// The `inputs.toolchain` entry recording what a clean run is judged on
/// (differential checks and driver validation): both streams.
pub(crate) const OBSERVABLE_TOOLCHAIN_ENTRY: &str = "observable: stdout+stderr";

/// The entry that ends a driver validation's `inputs.toolchain` instead of
/// [`OBSERVABLE_TOOLCHAIN_ENTRY`] for a unit with the file grant: its test
/// program's runs were also compared on the files they left. A verdict's
/// list never carries it (an accepted file unit's verdict keeps its bytes).
pub(crate) const OBSERVABLE_FILES_TOOLCHAIN_ENTRY: &str =
    harness_core::driver::OBSERVABLE_FILES_TOOLCHAIN_ENTRY;

/// The sanitizer build flags (verify's `sanitizers` check and
/// `validate_driver`'s use the same).
pub(crate) const SANITIZER_FLAGS: [&str; 4] = [
    "-fsanitize=address,undefined",
    "-fno-sanitize-recover=all",
    "-g",
    "-O1",
];

/// Most flags `[oracle.whole_program] args` may hold (R8).
const MAX_WHOLE_PROGRAM_ARGS: usize = 4;

/// The `[unit.oracle] kind` string handled by [`CAbiDifferential`].
pub const C_ABI_DIFFERENTIAL_KIND: &str = "c-abi-differential";

/// The recorded detail of a whole-program check that did not run because
/// the target configures none (`passed: true`, as recorded since M4: the
/// verdict's bytes never change for the screen's sake).
pub const WHOLE_PROGRAM_NOT_CONFIGURED: &str = "not configured for this target";

/// One check as `verify` (and `promote`) print it on the screen, after the
/// command's own `verify: ` prefix: `[PASS] name — detail` or `[FAIL] …`.
/// A whole-program check that was not configured is `[SKIP] … not run`,
/// with how to turn it on: for an accepted tool `tool`
/// ([`harness_core::program::accepted_tool`]) the `project accept` command,
/// else the section to add to `harness.toml`. A check that did not run is
/// never a PASS on the screen. The recorded verdict is untouched.
pub fn check_screen_line(check: &Check, tool: Option<&str>) -> String {
    if check.name == "whole-program" && check.passed && check.detail == WHOLE_PROGRAM_NOT_CONFIGURED
    {
        return format!(
            "[SKIP] whole-program — not run: {WHOLE_PROGRAM_NOT_CONFIGURED} ({})",
            harness_core::program::whole_program_way_out(tool, "harness.toml")
        );
    }
    format!(
        "[{}] {} — {}",
        if check.passed { "PASS" } else { "FAIL" },
        check.name,
        check.detail
    )
}

/// The C-ABI differential oracle.
///
/// Kind-owned unit parameters (in `[unit.oracle]`):
/// - `driver` — repo-relative path of the differential driver `.c` file;
/// - `rust_crate` — directory name of the unit's Rust crate, relative to the
///   unit dir `migration/units/<id>/`;
/// - `replaces` — repo-relative `.c` files the staticlib replaces (excluded
///   from the mixed whole-program link).
///
/// Kind-owned config (in `harness.toml` `[oracle]`):
/// - `extra_link_args` — extra libraries for the whole-program link; ONLY
///   `-l<name>` entries (`^-l[A-Za-z0-9_+.-]+$`, e.g. `["-lm"]`) are accepted,
///   anything else is an [`Error::InvalidPlan`] before any subprocess runs;
/// - `timeout_secs` — wall-clock limit for every child process (default 120).
///   A built binary that exceeds it is a failed check (`timed out after Ns`,
///   then how much of its output had arrived and how it ended);
///   a tool that exceeds it is an error (a red `rust-build` for the unit
///   crate's `cargo build`).
///
/// The core-owned `allowlist` key governs which named executables may run;
/// this kind needs `cc`, `cargo`, `rustc` and `nm`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CAbiDifferential;

/// Compute a unit's verdict input digests **from the working tree**, with the
/// `toolchain` field left empty.
///
/// Pure hashing — this never runs a subprocess — so the CLI reuses it for
/// staleness reporting (`harness state status`). Digests:
/// - `unit_source`: file-set hash of the files the unit's compile reads
///   ([`harness_core::sources::unit_closure`]: the facts' include closure
///   for the folder form; for a file list the resolver's closure, so a
///   header an ambiguous include lands on is in);
/// - `driver`: per-file hash of the `driver` param (empty string when the
///   unit has no `driver` param);
/// - `rust_crate`: the closed-list crate digest (`Cargo.toml`, `Cargo.lock`
///   when present, and `src/**`) per docs/SCHEMAS.md, paths repo-relative to
///   the target root;
/// - `replaces`: the `replaces` param, verbatim.
pub fn compute_inputs(
    target: &TargetContext,
    unit: &Unit,
    facts: &Facts,
) -> Result<VerdictInputs, Error> {
    let ledger = Ledger::of(target);
    let closure = include_rule::closure(target, facts, &unit.files);
    let unit_source = hash::file_set_hash_on_disk(&target.root, &closure)?;
    let driver = match unit.oracle_param_str("driver") {
        Some(rel) => hash::file_hash(&target.root.join(rel))?,
        None => String::new(),
    };
    let crate_dir = ledger
        .unit_dir(&unit.id)
        .join(required_param(unit, "rust_crate")?);
    let rust_crate = hash::unit_crate_file_set_hash(&target.root, &crate_dir)?;
    Ok(VerdictInputs {
        unit_source,
        driver,
        rust_crate,
        replaces: unit.oracle_param_list("replaces"),
        // What the "same exports" check expects of the Rust beside its
        // functions: `state status` reads a plan that changed the list
        // since as an out-of-date verdict (`exports`).
        variables: VerdictInputs::variables_of(&unit.variables),
        ..VerdictInputs::default()
    })
}

/// What the target adds to the compile of one C file
/// (docs/PROJECT-MAP-DESIGN.md §3.7): the configuration's flags, then the
/// file's include folders. [`cc_argv`] places them after the judge's own
/// flags, so `-ffp-contract=off`, the level and `-w` always come first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileArgs {
    /// A folder every quoted include searches before the configuration's
    /// folders (`-iquote`, placed before the configuration's flags): a
    /// mutant's copy searches its original's folder as the original does.
    pub quote_first: Option<PathBuf>,
    /// The configuration's flags, in order: paths absolute, `-O` left out
    /// (recorded, never applied — every compile keeps its own level).
    pub flags: Vec<String>,
    /// The `-I` folders, in search order.
    pub includes: Vec<PathBuf>,
    /// What `__FILE__` is ([`file_names`]): the project's root taken away,
    /// then a copy's folder named as the original's, in this order.
    pub names: Vec<String>,
    /// What a failed compile with these arguments says after the compiler's
    /// own words: the project's own C where `names` holds its root and its
    /// text has to do with that ([`harness_core::file_names::way_on`]). Never of what the harness
    /// wrote, a copy or a test program.
    pub way_on: Option<String>,
}

impl FileArgs {
    /// No flags, these folders (the boundary check's own runtime, tests).
    pub(crate) fn includes(includes: Vec<PathBuf>) -> FileArgs {
        FileArgs {
            quote_first: None,
            flags: Vec::new(),
            includes,
            names: Vec::new(),
            way_on: None,
        }
    }

    /// The same arguments for a file the harness wrote.
    pub(crate) fn harness_written(&self) -> FileArgs {
        FileArgs {
            way_on: None,
            ..self.clone()
        }
    }

    /// `words` of a failed compile, `failed` its first ones when the compiler
    /// itself refused (not when it was stopped), with [`FileArgs::way_on`].
    fn with_way_on(&self, words: String, failed: &str) -> String {
        match &self.way_on {
            Some(line) if words.starts_with(failed) => format!("{}\n{line}", words.trim_end()),
            _ => words,
        }
    }

    /// The same flags, `dir` searched first among the `-I` folders.
    pub(crate) fn with_first(&self, dir: PathBuf) -> FileArgs {
        FileArgs {
            includes: std::iter::once(dir)
                .chain(self.includes.iter().cloned())
                .collect(),
            ..self.clone()
        }
    }

    /// The same arguments, `dir` searched by every quoted include before
    /// the configuration's folders: the compiler's own-folder rule for a
    /// copy that lies elsewhere (a mutant in `dv/mut-N/`).
    pub(crate) fn with_quote_first(&self, dir: PathBuf) -> FileArgs {
        FileArgs {
            quote_first: Some(dir),
            ..self.clone()
        }
    }
}

/// Which files make up the target, resolved (canonical, contained).
#[derive(Debug)]
pub(crate) enum Layout {
    /// The folder form: every top-level `.c` of `source_dir`, one include
    /// list for every file.
    Folder {
        /// Canonical source dir (`[target] source_dir`), inside the root.
        source_dir: PathBuf,
        /// Canonical `[target] include_dirs`, in order, each inside
        /// `source_dir`.
        include_dirs: Vec<PathBuf>,
    },
    /// The file-list form: the listed files, each with its own folders.
    FileList {
        /// The listed files, in file order.
        files: Vec<Listed>,
    },
}

/// One listed file of a file-list target.
#[derive(Debug)]
pub(crate) struct Listed {
    /// Its path as `harness.toml` lists it (project-relative).
    pub rel: String,
    /// Canonical, inside the root; never under `migration/`, but for a part
    /// the harness cut a larger file into.
    pub path: PathBuf,
    /// Its include folders, canonical, in order.
    pub includes: Vec<PathBuf>,
    /// For a part ([`harness_core::cut`]): what it was cut from.
    pub part: Option<ListedPart>,
}

/// What a listed file that is a part of a larger one adds.
#[derive(Debug, Clone)]
pub(crate) struct ListedPart {
    /// The original's folder (canonical): the first its quoted includes
    /// search, as the original's do.
    pub folder: PathBuf,
    /// The byte ranges of its text that are its own.
    pub own: Vec<[usize; 2]>,
    /// The names its first lines replace, with those they have in the build.
    pub renamed: std::collections::BTreeMap<String, String>,
}

/// One configuration flag, resolved: a path flag keeps its prefix (`-I`,
/// `-iquote`, `-isystem`, `-include`) and its canonical path, so a scratch
/// copy can move it (the features map's mirror).
#[derive(Debug, Clone)]
enum ConfigFlag {
    Plain(String),
    Path { prefix: String, path: PathBuf },
}

/// The target-level resolution `verify` and `validate_driver` share:
/// validated config and canonical, containment-checked directories. Pure
/// inspection — building it never spawns a process or creates anything.
#[derive(Debug)]
pub(crate) struct Base {
    /// Canonical target root (cwd of every child).
    pub root: PathBuf,
    /// The target's ledger folder under the canonical root (`migration/`,
    /// or a mapped tool's `migration/tools/<id>/`).
    pub ledger: PathBuf,
    /// Which files make up the target.
    pub layout: Layout,
    /// The configuration's flags (empty for the folder form).
    flags: Vec<ConfigFlag>,
    /// `[oracle] timeout_secs`.
    pub timeout: Duration,
    /// The core-owned tool allowlist.
    pub allowlist: Vec<String>,
    /// The unit's test program is built with the stand-in for `signal` and
    /// `raise` ([`signals::stood_for`]); set once the facts are read.
    pub signals: bool,
    /// What the builds with the memory checker, and no others, are given
    /// (`[oracle] memory_checker_defines`).
    pub checker: harness_core::memory_checker::Switches,
    /// `[oracle] full_file_paths`.
    pub full_paths: bool,
    /// The `harness.toml` that holds the settings, from the project's root.
    config: String,
    /// What `__FILE__` is in the builds ([`Base::learn_file_names`]).
    file_names: std::sync::OnceLock<file_names::FileNames>,
}

impl Base {
    /// Validate the tool allowlist (`tools` must all be on it), the timeout,
    /// the unit id, and resolve the source/include dirs.
    pub(crate) fn new(target: &TargetContext, unit: &Unit, tools: &[&str]) -> Result<Base, Error> {
        // The id becomes a path segment under both units/ and build/.
        if !harness_core::plan::is_clean_segment(&unit.id) || unit.id == symbols::BASELINE_DIR {
            return Err(Error::InvalidPlan(format!(
                "unit id {:?} cannot be used as a directory name by the oracle",
                unit.id
            )));
        }
        Base::resolve(target, &unit.id, tools)
    }

    /// [`Base::new`] without a unit: `who` names the caller in messages (the
    /// features map, docs/FEATURES-DESIGN.md §5).
    pub(crate) fn resolve(
        target: &TargetContext,
        who: &str,
        tools: &[&str],
    ) -> Result<Base, Error> {
        let timeout = timeout_secs(target)?;
        let allowlist = target.config.oracle_allowlist();
        for tool in tools {
            if !allowlist.iter().any(|a| a == tool) {
                return Err(Error::Invariant(format!(
                    "oracle kind `{C_ABI_DIFFERENTIAL_KIND}` needs `{tool}` on the [oracle] \
                     allowlist in harness.toml (required: {})",
                    tools.join(", ")
                )));
            }
        }
        let root = target
            .root
            .canonicalize()
            .map_err(|e| Error::io(&target.root, e))?;
        let ledger = Ledger::of_under(target, root.clone()).dir();
        // Nothing is built, and no question asked, from parts that may no
        // longer be the program's.
        if let Some(why) = harness_core::cut::out_of_date(target)? {
            return Err(Error::Invariant(why));
        }
        let (layout, flags) = match &target.config.target.form {
            Form::Folder(folder) => {
                let source_dir = inside(
                    who,
                    "[target] source_dir",
                    &root.join(&folder.source_dir),
                    &root,
                )?;
                // Include dirs must stay inside source_dir after symlink
                // resolution too (R2: nothing outside source_dir reaches a
                // compile or a prompt).
                let mut include_dirs = Vec::new();
                for dir in &folder.include_dirs {
                    include_dirs.push(inside(
                        who,
                        "[target] include_dirs entry",
                        &root.join(dir),
                        &source_dir,
                    )?);
                }
                (
                    Layout::Folder {
                        source_dir,
                        include_dirs,
                    },
                    Vec::new(),
                )
            }
            Form::FileList(list) => {
                let project = |what: &str, rel: &str| project_path(who, what, &root, &ledger, rel);
                let mut files = Vec::with_capacity(list.files.len());
                for file in &list.files {
                    let (path, part) = match &file.part {
                        None => (project("listed file", &file.path)?, None),
                        // The harness's own file, held to its digest above.
                        Some(part) => {
                            let original = project("listed file", &part.original)?;
                            let folder = original.parent().unwrap_or(&root).to_path_buf();
                            let own = part.part.own.clone();
                            let renamed = part.renamed.clone();
                            let path = inside(who, "part", &root.join(&file.path), &ledger)?;
                            let part = ListedPart {
                                folder,
                                own,
                                renamed,
                            };
                            (path, Some(part))
                        }
                    };
                    let mut includes = Vec::with_capacity(file.include_dirs.len());
                    for dir in &file.include_dirs {
                        includes.push(project("include folder", dir)?);
                    }
                    files.push(Listed {
                        rel: file.path.clone(),
                        path,
                        includes,
                        part,
                    });
                }
                let mut flags = Vec::with_capacity(list.configuration.flags.len());
                for flag in &list.configuration.flags {
                    match harness_core::config::flags::check_flag(flag)
                        .map_err(Error::InvalidPlan)?
                    {
                        Flag::Optimization => {}
                        Flag::Path(rel) => flags.push(ConfigFlag::Path {
                            prefix: flag[..flag.len() - rel.len()].to_string(),
                            path: project("configuration flag's path", rel)?,
                        }),
                        Flag::Define | Flag::Undefine | Flag::Plain => {
                            flags.push(ConfigFlag::Plain(flag.clone()))
                        }
                    }
                }
                (Layout::FileList { files }, flags)
            }
        };
        Ok(Base {
            ledger,
            root,
            layout,
            flags,
            timeout,
            allowlist,
            signals: false,
            checker: harness_core::memory_checker::Switches::of(&target.config)
                .map_err(Error::InvalidPlan)?,
            full_paths: harness_core::file_names::full_paths(&target.config)
                .map_err(Error::InvalidPlan)?,
            config: harness_core::memory_checker::config_rel(target),
            file_names: std::sync::OnceLock::new(),
        })
    }

    /// The compiler's arguments of a build with the memory checker.
    pub(crate) fn sanitizer_flags(&self) -> Vec<String> {
        SANITIZER_FLAGS
            .iter()
            .map(|s| (*s).to_string())
            .chain(self.checker.flags())
            .collect()
    }

    /// What the project's C file `file` (canonical) is a part of, when the
    /// harness cut it from a larger one.
    pub(crate) fn part(&self, file: &Path) -> Option<&ListedPart> {
        match &self.layout {
            Layout::Folder { .. } => None,
            Layout::FileList { files } => files
                .iter()
                .find(|l| l.path == file)
                .and_then(|l| l.part.as_ref()),
        }
    }

    /// The file to hand the compiler when its answer is read by file and
    /// line: `file` itself, or, for a part, a copy in `dir` whose `#line`
    /// directives are left empty. They make an `assert` say what it said in
    /// the original, and the compiler name the original where the part is
    /// asked about. [`Base::read_back`] gives the part its name again.
    pub(crate) fn to_ask(&self, file: &Path, dir: &Path) -> Result<PathBuf, Error> {
        if self.part(file).is_none() {
            return Ok(file.to_path_buf());
        }
        let bytes = std::fs::read(file).map_err(|e| Error::io(file, e))?;
        let mut text = Vec::with_capacity(bytes.len());
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            if line.starts_with(b"#line ") {
                text.push(b'\n');
            } else {
                text.extend_from_slice(line);
            }
        }
        let name = file
            .file_name()
            .ok_or_else(|| Error::Invariant(format!("{} has no file name", file.display())))?;
        let copy = dir.join(name);
        write_file(&copy, &text)?;
        Ok(copy)
    }

    /// What the compiler printed of `asked` ([`Base::to_ask`]), as said of
    /// `file`.
    pub(crate) fn read_back(
        &self,
        printed: Vec<u8>,
        asked: &Path,
        file: &Path,
    ) -> Result<Vec<u8>, Error> {
        if asked == file {
            return Ok(printed);
        }
        let text = String::from_utf8_lossy(&printed);
        Ok(text
            .replace(
                &format!("\"{}\"", path_str(asked)?),
                &format!("\"{}\"", path_str(file)?),
            )
            .into_bytes())
    }

    /// The folder form's canonical source dir; `None` for a file list.
    pub(crate) fn source_dir(&self) -> Option<&Path> {
        match &self.layout {
            Layout::Folder { source_dir, .. } => Some(source_dir),
            Layout::FileList { .. } => None,
        }
    }

    /// The configuration's flags as passed, each path moved by `map` (the
    /// identity for a compile of the project itself).
    pub(crate) fn flags_mapped(
        &self,
        map: &dyn Fn(&Path) -> Result<PathBuf, Error>,
    ) -> Result<Vec<String>, Error> {
        self.flags
            .iter()
            .map(|f| match f {
                ConfigFlag::Plain(s) => Ok(s.clone()),
                ConfigFlag::Path { prefix, path } => {
                    Ok(format!("{prefix}{}", path_str(&map(path)?)?))
                }
            })
            .collect()
    }

    /// The files the configuration's `-include` flags name (canonical).
    pub(crate) fn forced_includes(&self) -> Vec<PathBuf> {
        self.flags
            .iter()
            .filter_map(|f| match f {
                ConfigFlag::Path { prefix, path } if prefix == "-include" => Some(path.clone()),
                _ => None,
            })
            .collect()
    }

    /// The folders the configuration's flags add to a search (canonical).
    fn include_flag_folders(&self) -> Vec<PathBuf> {
        self.flags
            .iter()
            .filter_map(|f| match f {
                ConfigFlag::Path { path, .. } if path.is_dir() => Some(path.clone()),
                _ => None,
            })
            .collect()
    }

    /// The configuration's flags as passed.
    pub(crate) fn flags(&self) -> Result<Vec<String>, Error> {
        self.flags_mapped(&|p| Ok(p.to_path_buf()))
    }

    /// The arguments of a link: the configuration's `-pthread` (the only
    /// configuration flag that reaches a link), no folder.
    pub(crate) fn link_file_args(&self) -> FileArgs {
        FileArgs {
            quote_first: None,
            flags: self
                .flags
                .iter()
                .filter(|f| matches!(f, ConfigFlag::Plain(s) if s == "-pthread"))
                .map(|_| "-pthread".to_string())
                .collect(),
            includes: Vec::new(),
            names: Vec::new(),
            way_on: None,
        }
    }

    /// What the compile of the project's C file `file` (canonical) gets:
    /// the folder form's one list for every file (the source dir, then the
    /// include dirs); a listed file's own folders after the configuration's
    /// flags. A file that is not listed is refused by name.
    pub(crate) fn file_args(&self, file: &Path) -> Result<FileArgs, Error> {
        let learnt = self.file_names()?;
        let names = learnt.flags(&self.root)?;
        let way_on = matches!(learnt, file_names::FileNames::FromRoot { may_be_why: true })
            .then(|| harness_core::file_names::way_on(&self.config));
        match &self.layout {
            Layout::Folder {
                source_dir,
                include_dirs,
            } => Ok(FileArgs {
                names,
                way_on,
                ..FileArgs::includes(
                    std::iter::once(source_dir.clone())
                        .chain(include_dirs.iter().cloned())
                        .collect(),
                )
            }),
            Layout::FileList { files } => match files.iter().find(|l| l.path == file) {
                Some(listed) => Ok(FileArgs {
                    quote_first: listed.part.as_ref().map(|p| p.folder.clone()),
                    flags: self.flags()?,
                    includes: listed.includes.clone(),
                    names,
                    way_on,
                }),
                None => Err(Error::Invariant(format!(
                    "{} is not one of the files harness.toml lists, so the harness has no \
                     include folders for it",
                    file.strip_prefix(&self.root).unwrap_or(file).display()
                ))),
            },
        }
    }

    /// What a harness-written file for `unit` gets (its driver, the boundary
    /// check's wrapper and probes): the folder form's one list; for a file
    /// list, the driver's folders ([`driver_folders`]), each canonical and
    /// contained, after the configuration's flags.
    pub(crate) fn unit_args(
        &self,
        target: &TargetContext,
        facts: &Facts,
        unit: &Unit,
    ) -> Result<FileArgs, Error> {
        match &self.layout {
            // The one list, whatever the file.
            Layout::Folder { .. } => Ok(self.file_args(&self.root)?.harness_written()),
            Layout::FileList { .. } => {
                let mut includes: Vec<PathBuf> = Vec::new();
                for rel in driver_folders(target, facts, unit) {
                    let dir =
                        project_path(&unit.id, "include folder", &self.root, &self.ledger, &rel)?;
                    if !includes.contains(&dir) {
                        includes.push(dir);
                    }
                }
                Ok(FileArgs {
                    quote_first: None,
                    flags: self.flags()?,
                    includes,
                    names: self.file_names()?.flags(&self.root)?,
                    way_on: None,
                })
            }
        }
    }

    /// The unit's headers (the `.h` files of its include closure,
    /// [`include_rule::closure`]), canonical: inside the source dir for the
    /// folder form; inside the root and never under `migration/` for a file
    /// list.
    pub(crate) fn unit_headers(
        &self,
        target: &TargetContext,
        facts: &Facts,
        unit: &Unit,
    ) -> Result<Vec<PathBuf>, Error> {
        include_rule::closure(target, facts, &unit.files)
            .into_iter()
            .filter(|p| p.ends_with(".h"))
            .map(|rel| match &self.layout {
                Layout::Folder { source_dir, .. } => {
                    inside(&unit.id, "unit header", &self.root.join(rel), source_dir)
                }
                Layout::FileList { .. } => {
                    project_path(&unit.id, "unit header", &self.root, &self.ledger, &rel)
                }
            })
            .collect()
    }

    /// Create (if needed) and resolve `(ledger build dir, unit build dir)`.
    /// Build dirs are gitignored scratch, but their location is still
    /// target-controlled (a committed symlink): resolve, then check.
    pub(crate) fn build_dirs(&self, unit_id: &str) -> Result<(PathBuf, PathBuf), Error> {
        let build_root_raw = Ledger::at(self.root.clone(), self.ledger.clone()).build_dir();
        std::fs::create_dir_all(&build_root_raw).map_err(|e| Error::io(&build_root_raw, e))?;
        let build_root = inside(unit_id, "ledger build dir", &build_root_raw, &self.root)?;
        let build_raw = build_root.join(unit_id);
        std::fs::create_dir_all(&build_raw).map_err(|e| Error::io(&build_raw, e))?;
        let build = inside(unit_id, "unit build dir", &build_raw, &build_root)?;
        Ok((build_root, build))
    }
}

/// A project path of a file-list target (`rel` relative to the canonical
/// `root`), canonical: inside the root, and never under `migration/` nor the
/// ledger — nothing the harness or a model wrote reaches a compile as the
/// project's C (docs/PROJECT-MAP-DESIGN.md §3.7, "Confinement").
pub(crate) fn project_path(
    who: &str,
    what: &str,
    root: &Path,
    ledger: &Path,
    rel: &str,
) -> Result<PathBuf, Error> {
    let canon = inside(who, what, &root.join(rel), root)?;
    if canon.starts_with(root.join(harness_core::ledger::MIGRATION_DIR))
        || canon.starts_with(ledger)
    {
        return Err(Error::InvalidPlan(format!(
            "`{who}`: {what} {} resolves under migration/, where the harness keeps its own \
             files: list the project's own files and folders only",
            harness_core::text::safe_line(rel)
        )));
    }
    Ok(canon)
}

/// The driver's include folders for a file-list target, project-relative
/// and in order (docs/PROJECT-MAP-DESIGN.md §3.7): for each `.c` of the
/// unit, its own folder, then its listed folders; then the folder of every
/// header of the unit's include closure ([`include_rule::closure`]: the
/// configuration's folders and `-include` files followed too); without
/// repeats. `.` is the root.
/// Lexical — the spelling the facts use; [`Base::unit_args`] resolves them.
/// Empty for a folder-form target.
pub(crate) fn driver_folders(target: &TargetContext, facts: &Facts, unit: &Unit) -> Vec<String> {
    let Some(files) = target.config.target.files() else {
        return Vec::new();
    };
    let parent = |p: &str| -> String {
        match p.rsplit_once('/') {
            Some((dir, _)) if !dir.is_empty() => dir.to_string(),
            _ => ".".to_string(),
        }
    };
    let mut out: Vec<String> = Vec::new();
    let mut push = |dir: String| {
        let dir = clean_rel(&dir);
        if !out.contains(&dir) {
            out.push(dir);
        }
    };
    for c in unit.files.iter().filter(|f| f.ends_with(".c")) {
        let listed = files.iter().find(|f| clean_rel(&f.path) == clean_rel(c));
        let part = listed.and_then(|f| f.part.as_deref());
        push(parent(part.map_or(c.as_str(), |p| p.original.as_str())));
        if let Some(listed) = listed {
            for dir in &listed.include_dirs {
                push(dir.clone());
            }
        }
    }
    // An `-idirafter` folder is searched after the system by the
    // configuration's own flag: as an `-I` it would shadow the system's
    // headers of the names it holds too.
    let after_system: Vec<String> = harness_core::sources::Resolver::of(target)
        .ok()
        .flatten()
        .map(|r| r.after_system().iter().map(|d| clean_rel(d)).collect())
        .unwrap_or_default();
    for header in include_rule::closure(target, facts, &unit.files)
        .into_iter()
        .filter(|p| p.ends_with(".h"))
    {
        let folder = parent(&header);
        if !after_system.contains(&clean_rel(&folder)) {
            push(folder);
        }
    }
    out
}

/// A relative path's clean spelling: no empty or `.` parts; the root `.`.
fn clean_rel(p: &str) -> String {
    let parts: Vec<&str> = p
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Everything `verify` derives from target-owned input, validated BEFORE any
/// subprocess runs: canonical, containment-checked paths plus the validated
/// kind-owned config.
#[derive(Debug)]
pub(crate) struct Prepared {
    /// Target-level resolution (root, source/include dirs, timeout, tools).
    base: Base,
    /// Canonical ledger build dir, inside `root`.
    build_root: PathBuf,
    /// Canonical unit build dir (`<build_root>/<unit.id>`).
    build: PathBuf,
    /// Canonical unit crate dir, inside `<root>/migration/units/<id>/` —
    /// `None` when the crate does not exist yet (a red `rust-build`).
    crate_dir: Option<PathBuf>,
    /// The crate dir as configured (for messages when it is missing).
    crate_dir_raw: PathBuf,
    /// Canonical driver path, inside `root`; `None` for the piece holding
    /// `main`, which has no test program ([`Prepared::for_program`]).
    driver: Option<PathBuf>,
    /// `(plan entry, canonical path)` per `replaces` entry, inside `root`.
    replaces: Vec<(String, PathBuf)>,
    /// Validated `[oracle] extra_link_args`.
    link_args: Vec<String>,
    /// Validated `[oracle.whole_program] args`; `None` = not configured.
    whole_program: Option<Vec<String>>,
}

impl Prepared {
    /// Validate and resolve. Pure filesystem inspection (plus creating the
    /// gitignored build dirs) — never spawns a process.
    fn new(target: &TargetContext, unit: &Unit) -> Result<Prepared, Error> {
        Prepared::resolve(target, unit, &REQUIRED_TOOLS, true)
    }

    /// [`Prepared::new`] for the piece holding `main` (`tools` the ones its
    /// judge runs): no test program, so no `driver`.
    pub(crate) fn for_program(
        target: &TargetContext,
        unit: &Unit,
        tools: &[&str],
    ) -> Result<Prepared, Error> {
        Prepared::resolve(target, unit, tools, false)
    }

    /// The body of [`Prepared::new`]: the driver resolved only when
    /// `with_driver`.
    fn resolve(
        target: &TargetContext,
        unit: &Unit,
        tools: &[&str],
        with_driver: bool,
    ) -> Result<Prepared, Error> {
        // Config first: a hostile harness.toml is refused before anything
        // else is even looked at.
        let link_args = extra_link_args(target)?;
        let whole_program = whole_program_args(target)?;
        let base = Base::new(target, unit, tools)?;
        let driver_rel = if with_driver {
            Some(required_param(unit, "driver")?)
        } else {
            None
        };
        let rust_crate = required_param(unit, "rust_crate")?;

        let root = base.root.clone();
        let ledger = Ledger::of_under(target, root.clone());
        let inside_root = |what: &str, path: &Path| inside(&unit.id, what, path, &root);

        let driver = match driver_rel {
            Some(rel) => Some(inside_root("driver", &root.join(rel))?),
            None => None,
        };
        let mut replaces = Vec::new();
        for rel in unit.oracle_param_list("replaces") {
            let canon = inside_root("replaces entry", &root.join(&rel))?;
            replaces.push((rel, canon));
        }

        let unit_dir = ledger.unit_dir(&unit.id);
        let crate_dir_raw = unit_dir.join(rust_crate);
        let crate_dir = if crate_dir_raw.exists() {
            let canon = inside(&unit.id, "rust_crate", &crate_dir_raw, &unit_dir)?;
            if canon == unit_dir {
                return Err(Error::InvalidPlan(format!(
                    "unit `{}`: rust_crate {rust_crate:?} must name a directory inside {}",
                    unit.id,
                    unit_dir.display()
                )));
            }
            Some(canon)
        } else {
            None
        };

        let (build_root, build) = base.build_dirs(&unit.id)?;
        Ok(Prepared {
            base,
            build_root,
            build,
            crate_dir,
            crate_dir_raw,
            driver,
            replaces,
            link_args,
            whole_program,
        })
    }

    /// The canonical driver: every check but the program's has one.
    fn driver(&self) -> Result<&Path, Error> {
        self.driver.as_deref().ok_or_else(|| {
            Error::Invariant("internal: a test program was asked of the program's judge".into())
        })
    }
}

/// Canonicalize `path` and require the result to be inside `base` (itself
/// canonical): defense in depth behind the plan-load path validation — a
/// symlink committed to the target cannot redirect the oracle elsewhere.
pub(crate) fn inside(
    unit_id: &str,
    what: &str,
    path: &Path,
    base: &Path,
) -> Result<PathBuf, Error> {
    let canon = path.canonicalize().map_err(|e| Error::io(path, e))?;
    if !canon.starts_with(base) {
        return Err(Error::InvalidPlan(format!(
            "unit `{unit_id}`: {what} {} resolves to {}, outside {}",
            path.display(),
            canon.display(),
            base.display()
        )));
    }
    Ok(canon)
}

impl OracleStrategy for CAbiDifferential {
    fn kind(&self) -> &'static str {
        C_ABI_DIFFERENTIAL_KIND
    }

    /// Run the checks for `unit` and return a content-bound verdict:
    /// `symbol-set`, `capabilities`, `driver-shape`, `differential-driver`,
    /// `whole-program:<sample>` ×3 (or one `whole-program` "not configured"
    /// check) and `sanitizers` — or a verdict that stops at a lone red
    /// `rust-build`, or at the first red of the three gating checks
    /// (`symbol-set`, `capabilities`, `driver-shape`): nothing of a candidate
    /// or driver that fails one of them is ever linked or run.
    ///
    /// The caller (the CLI) persists the verdict and updates plan status;
    /// this method writes nothing outside the ledger build dir and the unit
    /// crate's own `target/` (and `Cargo.lock`).
    fn verify_with(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<Verdict, Error> {
        self.verify_timed(target, unit, features).map(|(v, _)| v)
    }

    /// The checks, each timed by wall clock with its stretches; the times
    /// stay beside the verdict, never in it. One in which only runs of the C
    /// were cut off is none ([`did_not_end::no_verdict`]).
    fn verify_timed(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<(Verdict, RunTimes), Error> {
        let judged = self.verify_after(target, unit, features, &[])?;
        a_verdict(target, judged)
    }
}

impl CAbiDifferential {
    /// [`OracleStrategy::verify_timed`], in a run that judges one piece after
    /// another: `found_earlier` are the pieces whose Rust an
    /// [`Error::NotJudged`] of this run named. When the same is seen here,
    /// they are tried first, and the search ends at one that does it. The
    /// caller asks whether it is a verdict at all
    /// ([`did_not_end::no_verdict`]): what was seen is there to be kept.
    pub fn verify_after(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
        found_earlier: &[String],
    ) -> Result<(Verdict, RunTimes), Error> {
        // One scrubber for the whole run: every check detail and every error
        // that leaves this method is rewritten through it, so committed
        // evidence carries `<target>`/`<home>`/`<cargo>`/… placeholders, never
        // this machine's absolute paths.
        let scrubber = Scrubber::from_env(&target.root);
        let mut watch = Stopwatch::start();
        let verdict = self
            .run_verify(target, unit, features, found_earlier, &scrubber, &mut watch)
            .map_err(|e| scrubber.scrub_error(e))?;
        Ok((verdict, watch.finish()))
    }

    /// The body of [`OracleStrategy::verify`], run under `scrubber`: it scrubs
    /// every [`Check`] detail before the checks enter the verdict, and
    /// [`OracleStrategy::verify`] scrubs any error this returns.
    fn run_verify(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
        found_earlier: &[String],
        scrubber: &Scrubber,
        watch: &mut Stopwatch,
    ) -> Result<Verdict, Error> {
        // The piece holding `main` has the program's judge, never this one.
        harness_core::program::check_kind(unit)?;
        watch.check(SET_UP);
        watch.part("read the plan and the facts");
        let mut prep = Prepared::new(target, unit)?;
        let driver = prep.driver()?.to_path_buf();
        // Refused before cargo ever sees it: a crate folder holding more
        // than the unit's own sources, or a manifest that runs code.
        if let Some(dir) = &prep.crate_dir {
            unit_crate::check_unit_crate(&unit.id, dir)?;
        }
        let facts = load_facts(target)?;
        prep.base.signals = signals::stood_for(&facts, unit);
        let root = &prep.base.root;
        // The pieces it calls or needs, as the program stands (decided
        // before the sandbox profile, which must let cargo build their
        // crates).
        let dep_plan = deps::plan(
            target,
            root,
            &facts,
            unit,
            harness_core::deps::Stand::AsItStands,
        )?;
        // Every other accepted piece: the whole program links them as the
        // program stands (built only when a whole program is).
        let program_plan = deps::accepted(target, root, &facts, unit)?;
        let whole_built =
            prep.whole_program.is_some() || !matches!(features, FeatureSnapshot::None);

        // The crate's target dir is created by the harness, so the sandboxed
        // cargo needs no write access to the crate dir itself.
        let crate_target_dir = match &prep.crate_dir {
            Some(dir) => Some(prepare_target_dir(dir)?),
            None => None,
        };

        // Sandbox profiles. Tools (cc, cargo, rustc, nm) may write the unit
        // build dir, the crate's target/ and its Cargo.lock. Built binaries —
        // the only place candidate code executes — run confined (module
        // `confine`): a fresh TMPDIR is the only place where they write files,
        // and they may read nothing under the home dir or the target root but
        // themselves and their listed inputs, nor exec anything else.
        let host = match sandbox_mode() {
            "sandbox-exec" => Some(HostDirs::from_env()?),
            _ => None,
        };
        let tool_profile = match &host {
            Some(host) => {
                let mut write_dirs = vec![prep.build.clone()];
                write_dirs.extend(crate_target_dir.iter().cloned());
                let mut write_files: Vec<PathBuf> = prep
                    .crate_dir
                    .iter()
                    .map(|d| d.join("Cargo.lock"))
                    .collect();
                for plan in [&dep_plan, &program_plan] {
                    let (dirs, files) = plan.writes();
                    write_dirs.extend(dirs);
                    write_files.extend(files);
                }
                write_dirs.sort();
                write_dirs.dedup();
                write_files.sort();
                write_files.dedup();
                Some(sandbox::render_profile(&ProfileSpec {
                    host,
                    target_root: root,
                    write_dirs: &write_dirs,
                    write_files: &write_files,
                })?)
            }
            None => None,
        };
        let runner = Runner::new(
            root,
            prep.base.allowlist.clone(),
            prep.base.timeout,
            tool_profile,
        )?;
        prep.base.learn_file_names(&runner)?;
        let confined = Confinement {
            runner: &runner,
            host: host.as_ref(),
            target_root: root,
        };

        // The single place check details are scrubbed: every verdict this
        // method returns is built here, so no machine path reaches the ledger.
        let finish = |inputs: VerdictInputs, mut checks: Vec<Check>| -> Verdict {
            Verdict::drop_what_says_nothing(&mut checks);
            for check in &mut checks {
                scrubber.scrub_check(check);
            }
            Verdict {
                // Step 7c is this judge's.
                c_asked_first: true,
                ..Verdict::new(unit.id.clone(), inputs, checks)
            }
        };

        watch.part("ask the tools their versions");
        let rustc_version = tool_first_line(&runner, &["rustc", "-V"])?;
        let cc_version = tool_first_line(&runner, &["cc", "--version"])?;

        watch.check("rust-build");
        // 1. The unit's Rust staticlib, built inside the crate's own target/
        // (--target-dir pinned explicitly so find_staticlib can never pick up
        // an artifact from elsewhere; --offline because the sandbox has no
        // network and unit crates have no dependencies). A build failure —
        // timeout included — is a CANDIDATE failure, the likeliest failure
        // mode of LLM-written Rust, so it becomes a red check, not a harness
        // error.
        let build_result = match (&prep.crate_dir, &crate_target_dir) {
            (Some(crate_dir), Some(target_dir)) => build_staticlib(
                &runner,
                runner.tool_profile.as_deref(),
                crate_dir,
                target_dir,
            ),
            _ => Err(Error::Invariant(format!(
                "unit crate directory {} does not exist",
                prep.crate_dir_raw.display()
            ))),
        };

        // Digests of the tree actually tested (after the build attempt, so a
        // freshly generated Cargo.lock is part of the rust_crate digest),
        // plus the toolchain identities, the sandbox mode, the cflags and
        // the observable streams.
        watch.check(SET_UP);
        watch.part("digest what is tested");
        let boundary = boundary_opt_in(unit)?;
        let mut inputs = compute_inputs(target, unit, &facts)?;
        // The program digest before the whole programs are built (review
        // O6): a C edit during the check never reads as tested.
        let program_now = match features {
            harness_core::features::FeatureSnapshot::None => String::new(),
            _ => harness_core::features::program_digest_now(target, &facts),
        };
        inputs.toolchain = vec![
            rustc_version.clone(),
            cc_version,
            format!("sandbox: {}", sandbox_mode()),
            CFLAGS_TOOLCHAIN_ENTRY.to_string(),
        ];
        // A file-list target's configuration (its flags and each file's
        // folders): `state status` reads a change as a stale verdict. The
        // folder form records none, so its verdicts keep their bytes.
        if let Some(entry) = harness_core::status::configuration_entry(target, unit) {
            inputs.toolchain.push(entry);
        }
        if boundary {
            inputs.toolchain.push(format!(
                "{}{}",
                boundary::TOOLCHAIN_ENTRY_PREFIX,
                boundary::runtime_digest()
            ));
        }
        inputs
            .toolchain
            .push(OBSERVABLE_TOOLCHAIN_ENTRY.to_string());
        if prep.base.signals {
            (inputs.toolchain).push(harness_core::driver::SIGNALS_TOOLCHAIN_ENTRY.to_string());
        }
        // What the builds with the memory checker are given: `state status`
        // reads a change as a verdict out of date.
        inputs.toolchain.extend(prep.base.checker.entry());
        inputs.toolchain.extend(prep.base.file_names_entry());
        // Where the test program may run threads, one run is one of several
        // possible results: every run an answer is taken from is repeated
        // (`repeat`), and the verdict says so.
        let threaded = harness_core::threads::may_start(
            &facts,
            harness_core::deps::plan_for(&harness_core::ledger::Ledger::of(target), unit)?.as_ref(),
            unit,
        );
        if threaded {
            inputs
                .toolchain
                .push(harness_core::threads::RUNS_TOOLCHAIN_ENTRY.to_string());
        }
        let repeats = repeat::Repeats::new(threaded);

        // The callees as the program stands: an accepted one's Rust built
        // as the unit's own was, else its C. Recorded for freshness.
        watch.part("build the pieces it calls");
        let mut built = deps::Built::default();
        let dep_inputs = deps::inputs_with(target, &runner, &dep_plan, &mut built)?;
        inputs.dependencies = deps::records(&dep_inputs);
        let dep_links = deps::link_paths(&dep_inputs);
        let others = if whole_built {
            watch.part("build the other accepted pieces");
            deps::inputs_with(target, &runner, &program_plan, &mut built)?
        } else {
            Vec::new()
        };
        // The program as it stands: every other accepted piece's Rust is
        // linked, so it is part of what the features ran on (the live
        // proof's second gap). Folded in once the crates are built, so a
        // freshly made Cargo.lock is in their digests, as `state status`
        // reads them.
        let program_now = if program_now.is_empty() {
            program_now
        } else {
            harness_core::features::program_as_it_stands(
                &program_now,
                &harness_core::features::accepted_rust(target),
                &unit.id,
            )
        };

        let rust_lib = match build_result {
            Ok(lib) => lib,
            Err(e) => {
                let checks = vec![Check {
                    name: "rust-build".into(),
                    passed: false,
                    detail: format!("unit crate failed to build: {e}"),
                }];
                return Ok(finish(inputs, checks));
            }
        };

        let mut checks: Vec<Check> = Vec::new();

        watch.check("symbol-set");
        // 2. Symbol set: the staticlib must export exactly the unit's
        // symbols. A candidate that also defines `printf` could forge every
        // later check, so a failure here ends the run — it is never linked.
        let (panic_abort, crate_dir) = match &prep.crate_dir {
            Some(dir) => {
                let manifest = dir.join("Cargo.toml");
                let text =
                    std::fs::read_to_string(&manifest).map_err(|e| Error::io(&manifest, e))?;
                (symbols::manifest_sets_panic_abort(&text), dir.clone())
            }
            None => {
                return Err(Error::Invariant(
                    "unit crate built but its directory is gone".into(),
                ))
            }
        };
        let symbol_check = symbols::symbol_set_check(
            &symbols::SymbolCtx {
                runner: &runner,
                host: host.as_ref(),
                root,
                build_root: &prep.build_root,
                rustc_version: &rustc_version,
            },
            &rust_lib,
            panic_abort,
            // The names the link has: a build that renames the unit's
            // functions (the plan's `link_names`) is matched by them; and
            // the exported variables the unit's C defines, which other
            // files use by name (the cmark run of 2026-12-08).
            symbols::Expected {
                functions: &unit.link_symbols(),
                variables: &unit.variables,
            },
        )?;
        let symbols_ok = symbol_check.passed;
        checks.push(symbol_check);
        if !symbols_ok {
            return Ok(finish(inputs, checks));
        }

        watch.check("capabilities");
        // 3. Capabilities (R2): the candidate's own code may not reach fs /
        // env / process / net / os / thread / time beyond what the C unit
        // itself uses, nor carry asm. Gating: never linked when red.
        let caps = capabilities::capabilities_check(
            &runner,
            &rust_lib,
            &crate_dir,
            &capabilities::unit_classes(&facts, unit),
            &capabilities::ProgramFns::of(
                &facts,
                unit,
                dep_plan.nameable(),
                &deps::program_link_names(target, root),
            )
            .asking(&facts, unit, target.tool.as_deref()),
        )?;
        let caps_ok = caps.passed;
        checks.push(caps);
        if !caps_ok {
            return Ok(finish(inputs, checks));
        }

        watch.check("driver-shape");
        // 4. Driver shape (R1): the driver, compiled alone with the flags of
        // its real builds, may define only `main`, call only the unit and the
        // libc allowlist, carry no weak symbol, and pass the source lint.
        // The driver's arguments: the configuration's flags and the unit's
        // folders (the target's one list for the folder form).
        let driver_args = prep.base.unit_args(target, &facts, unit)?;
        let shape_obj = prep.build.join("driver_shape.o");
        let shape_check = match cc_outcome(
            &runner,
            &CcInvocation {
                args: &driver_args,
                cflags: &["-c".to_string()],
                quiet: true,
                out: &shape_obj,
                inputs: std::slice::from_ref(&driver),
                libs: &[],
            },
        )? {
            Err(stderr) => shape::not_compiled(&stderr),
            Ok(_) => {
                let syms = shape::object_symbols(&shape_obj)?;
                let source = std::fs::read(&driver).map_err(|e| Error::io(&driver, e))?;
                let lint =
                    driver_includes(target, &facts, unit).lint(&source, &driver_lint_names(unit));
                // The test program may use the unit's exported variables as
                // the program's own code does.
                let mut violations = shape::object_violations(
                    &syms,
                    &signals::driver_links(&facts, unit),
                    harness_core::grants::driver_grant(&facts, unit),
                );
                violations.extend(signals::never_read(&syms, &facts, unit));
                shape::shape_check(violations, lint)
            }
        };
        let shape_ok = shape_check.passed;
        checks.push(shape_check);
        if !shape_ok {
            return Ok(finish(inputs, checks));
        }

        let build = &prep.build;
        let replace_paths: Vec<PathBuf> = prep.replaces.iter().map(|(_, p)| p.clone()).collect();

        // 5. Differential driver: C-linked vs Rust-linked, byte-identical
        // stdout AND stderr. A crash or timeout of either binary is a failed check
        // (evidence), never a harness error.
        // Both sides link the pieces the unit calls, as the program stands.
        let mut drv_c_inputs = vec![driver.clone()];
        drv_c_inputs.extend(replace_paths.iter().cloned());
        drv_c_inputs.extend(dep_links.iter().cloned());
        let mut drv_rs_inputs = vec![driver.clone(), rust_lib.clone()];
        drv_rs_inputs.extend(dep_links.iter().cloned());
        // Each C file compiled with its own arguments, the driver with the
        // unit's, then one link; a failure is the caller's to word.
        let cc_outcome_of = |out: &Path,
                             inputs: &[PathBuf],
                             cflags: &[String]|
         -> Result<Result<(), String>, Error> {
            let compile = perf::build::Compile {
                runner: &runner,
                cflags,
                strict: false,
            };
            build_driver(&compile, &prep.base, &driver, &driver_args, out, inputs)
        };
        let cc = |out: &Path, inputs: &[PathBuf], cflags: &[String]| -> Result<(), Error> {
            cc_outcome_of(out, inputs, cflags)?.map_err(Error::Invariant)
        };
        // A link that fails is a red check, never a harness error
        // (docs/BEYOND-LEAVES-DESIGN.md §2): the C side's is the harness's
        // problem (a build problem, not the Rust's), the Rust side's is the
        // candidate's — a Rust that forgot a callee sees a red to repair.
        watch.check("differential-driver");
        watch.part("build the C side");
        if let Err(words) = cc_outcome_of(&build.join("drv_c"), &drv_c_inputs, &[])? {
            checks.push(Check {
                name: "differential-driver".into(),
                passed: false,
                detail: format!(
                    "{}{}",
                    harness_core::verdict::DIFFERENTIAL_C_SIDE_LEAD_IN,
                    deps::linker_words(&words)
                ),
            });
            return Ok(finish(inputs, checks));
        }
        watch.part("build the Rust side");
        if let Err(words) = cc_outcome_of(&build.join("drv_rs"), &drv_rs_inputs, &[])? {
            checks.push(Check {
                name: "rust-build".into(),
                passed: false,
                detail: format!(
                    "the unit's Rust does not link into the test program: {}",
                    deps::linker_words(&words)
                ),
            });
            return Ok(finish(inputs, checks));
        }
        // Each run in its own empty folder; what both left is compared too.
        watch.part("run the C side");
        let drv_c = build.join("drv_c");
        let run_c = || confined.run_driver(&drv_c);
        let mut c_runs = repeats.runs(1, &run_c)?;
        // A test program that varies on the C itself can judge no Rust.
        if let Some(words) = repeat::test_varies(&c_runs, false) {
            checks.push(on_the_c("differential-driver", words));
            return Ok(finish(inputs, checks));
        }
        let steady_runs = c_runs.len();
        let c_run = c_runs.remove(0);
        if let Some(words) = repeat::c_cut_off(&c_run) {
            checks.push(Check::cut_off("differential-driver", &words));
            return Ok(finish(inputs, checks));
        }
        watch.part("run the Rust side");
        let drv_rs = build.join("drv_rs");
        let mut rs_runs =
            repeats.runs(repeat::RUST_RUNS_ALONE, &|| confined.run_driver(&drv_rs))?;
        watch.part("compare");
        // A candidate with the memory module is run once more under the
        // sanitizers (step 7b): how these plain runs ended tells whether
        // the C itself prints differently there.
        let san_plain = sanitizers_rust::holds_cmem(&crate_dir).then(|| sanitizers_rust::Plain {
            c: sanitizers_rust::End::of(&c_run),
            rust: sanitizers_rust::End::of(&rs_runs[0]),
        });
        let held: Vec<Check> = rs_runs
            .iter()
            .map(|rs| driver_check("differential-driver", &c_run, rs))
            .collect();
        let passed: Vec<bool> = held.iter().map(|c| c.passed).collect();
        let (judged, shown) = match repeat::together(Some(&c_run), &rs_runs, &passed) {
            repeat::Together::Passed => {
                let mut check = held[0].clone();
                if threaded {
                    check.detail += &repeat::passed_tail(rs_runs.len());
                }
                (check, 0)
            }
            repeat::Together::FailedAlike => (held[0].clone(), 0),
            repeat::Together::Varies { failed, example } => {
                // Before the Rust is blamed: does the C hold up over more
                // runs still?
                watch.part("run the C side again");
                let sure = repeat::failed_for_certain(Some(&c_run), &rs_runs, &passed);
                if let Some(words) = repeats.c_varies_after_all(&c_run, false, sure, &run_c)? {
                    checks.push(on_the_c("differential-driver", words));
                    return Ok(finish(inputs, checks));
                }
                let check = Check {
                    name: "differential-driver".into(),
                    passed: false,
                    detail: repeat::rust_varies(
                        threaded,
                        failed,
                        rs_runs.len(),
                        steady_runs,
                        &held[example].detail,
                    ),
                };
                (check, example)
            }
        };
        // What the two sides printed, for a repair question: the run whose
        // words the check gives.
        if let (Ok(c), Ok(rs)) = (&c_run, &rs_runs.swap_remove(shown)) {
            write_file(&build.join("drv_c.out"), &c.out.stdout)?;
            write_file(&build.join("drv_rs.out"), &rs.out.stdout)?;
            write_file(&build.join("drv_c.err"), &c.out.stderr)?;
            write_file(&build.join("drv_rs.err"), &rs.out.stderr)?;
        }
        checks.push(judged);

        // 6. Whole-program (opt-in, R8): all C vs (all minus replaces) +
        // staticlib, run with the configured flags over the deterministic
        // samples.
        let mut whole: Option<WholePrograms> = None;
        watch.check("whole-program");
        match &prep.whole_program {
            None => checks.push(Check {
                name: "whole-program".into(),
                passed: true,
                detail: WHOLE_PROGRAM_NOT_CONFIGURED.into(),
            }),
            Some(args) => {
                let (wp_checks, built) =
                    self.whole_program(&prep, unit, &confined, args, &rust_lib, &others, watch)?;
                checks.extend(wp_checks);
                whole = Some(built);
            }
        }

        // 7. Sanitizers on the C-side driver (validates driver + baseline).
        let san_flags = prep.base.sanitizer_flags();
        let san_bin = build.join("drv_c_san");
        watch.check("sanitizers");
        watch.part("build");
        // Whether the C-linked build gave one result there on every run, and
        // was not cut off.
        let mut c_san_steady = true;
        // How it ended there; nothing when it did not build.
        let mut c_san_end = sanitizers_rust::End::Failed;
        let mut c_san_fault = false;
        let c_san_built = match cc(&san_bin, &drv_c_inputs, &san_flags) {
            Ok(()) => {
                watch.part("run");
                let (check, run, _) = sanitizer_check(&runner, &confined, &san_bin, &repeats)?;
                c_san_end = sanitizers_rust::End::of(&run);
                c_san_fault = other_pieces::memory_fault(&run);
                let varies = harness_core::verdict::says_test_varies(&check.detail);
                let cut_off = repeat::c_cut_off(&run).is_some();
                c_san_steady = !varies && !cut_off;
                checks.push(match (check.passed, varies) {
                    (false, true) => on_the_c("sanitizers", check.detail),
                    (false, false) if cut_off => Check::cut_off("sanitizers", &check.detail),
                    _ => check,
                });
                true
            }
            Err(e) => {
                checks.push(Check {
                    name: "sanitizers".into(),
                    passed: false,
                    detail: format!("sanitizer build failed: {e}"),
                });
                false
            }
        };

        // 7b. Sanitizers on the Rust-linked driver, for a candidate that
        // holds the memory module (`src/cmem.rs`): its Rust takes and gives
        // back memory through C's allocator, and AddressSanitizer replaces
        // `malloc` and `free` for the whole process, so a wrong release in
        // the (uninstrumented) Rust is caught. Built as step 5 builds its
        // Rust side with step 7's flags, run as step 5 runs it, and held to
        // step 7's C-linked build run the same way (the C can print
        // differently under the sanitizers: `sanitizers_rust`'s docs).
        // Skipped when that build does not give one result on every run, or
        // did not end: there is nothing to hold the Rust to, and the check
        // above did not pass.
        let san_plain = san_plain.filter(|_| c_san_steady);
        let mut env: Vec<(&str, &std::ffi::OsStr)> = sanitizers_rust::ENV
            .iter()
            .map(|(k, v)| (*k, std::ffi::OsStr::new(*v)))
            .collect();
        let run_with = |env: &[(&str, &std::ffi::OsStr)], bin: &Path| {
            let extras = confine::Extras { env, collect: None };
            Ok(confined.run_driver_with(bin, &[], &extras)?.0)
        };
        let mut reference = None;
        if san_plain.is_some() && c_san_built {
            watch.check(harness_core::verdict::SANITIZERS_RUST_CHECK);
            watch.part("run the C side");
            reference = Some(repeat::to_hold_to(&|| run_with(&env, &san_bin))?);
        }
        if let Some(words) = reference.as_ref().and_then(repeat::c_cut_off) {
            let name = harness_core::verdict::SANITIZERS_RUST_CHECK;
            checks.push(Check::cut_off(name, &words));
        } else if let Some(plain) = &san_plain {
            let san_rs_bin = build.join("drv_rs_san");
            watch.check(harness_core::verdict::SANITIZERS_RUST_CHECK);
            watch.part("build");
            match cc(&san_rs_bin, &drv_rs_inputs, &san_flags) {
                Ok(()) => {
                    watch.part("run the Rust side");
                    // One run without threads: the plain runs above already
                    // showed whether its result can vary.
                    let mut runs = repeats.runs(1, &|| run_with(&env, &san_rs_bin))?;
                    let judge = |reference: &Option<_>, runs: &[_]| -> Vec<Check> {
                        runs.iter()
                            .map(|run| sanitizers_rust::check(plain, reference.as_ref(), run))
                            .collect()
                    };
                    let mut held = judge(&reference, &runs);
                    // The C may handle signals differently there because of
                    // the checker: what is left is then compared with the
                    // stand-in silent on both sides. Only a pass is taken
                    // from that; when those differ too, the difference is
                    // another one, and the runs above say it. When the C is
                    // cut off there, whose the difference is stays open.
                    let mut quiet_cut_off = None;
                    if prep.base.signals
                        && sanitizers_rust::ask_again_silent(plain, reference.as_ref(), &runs)
                    {
                        let (name, value) = signals::OFF;
                        let mut off = env.clone();
                        off.push((name, std::ffi::OsStr::new(value)));
                        let quiet = repeat::to_hold_to(&|| run_with(&off, &san_bin))?;
                        quiet_cut_off = repeat::c_cut_off(&quiet);
                        if quiet_cut_off.is_none() {
                            let quiet = Some(quiet);
                            let again = repeats.runs(1, &|| run_with(&off, &san_rs_bin))?;
                            let silent = judge(&quiet, &again);
                            if quiet.as_ref().is_some_and(|c| repeat::all_held(c, &silent)) {
                                held = silent
                                    .into_iter()
                                    .map(sanitizers_rust::not_compared)
                                    .collect();
                                (reference, runs, env) = (quiet, again, off);
                            }
                        }
                    }
                    let run_san = |bin: &Path| run_with(&env, bin);
                    let passed: Vec<bool> = held.iter().map(|c| c.passed).collect();
                    let name = harness_core::verdict::SANITIZERS_RUST_CHECK;
                    checks.push(match repeat::together(reference.as_ref(), &runs, &passed) {
                        _ if quiet_cut_off.is_some() => {
                            Check::cut_off(name, &quiet_cut_off.unwrap_or_default())
                        }
                        repeat::Together::Passed => Check {
                            detail: held[0].detail.clone() + &repeat::passed_tail(runs.len()),
                            ..held[0].clone()
                        },
                        repeat::Together::FailedAlike => held[0].clone(),
                        repeat::Together::Varies { failed, example } => {
                            // As in step 5: the C is asked again first,
                            // unless a fault in the memory speaks for itself.
                            let words = &held[example].detail;
                            let fault = (harness_core::verdict::SANITIZERS_RUST_FAULTS.iter())
                                .any(|f| words.starts_with(f));
                            let sure =
                                repeat::failed_for_certain(reference.as_ref(), &runs, &passed);
                            let on_c = match &reference {
                                Some(c) if !fault => {
                                    repeats
                                        .c_varies_after_all(c, true, sure, &|| run_san(&san_bin))?
                                }
                                _ => None,
                            };
                            match on_c {
                                Some(on_c) => on_the_c(name, on_c),
                                None => Check {
                                    name: name.into(),
                                    passed: false,
                                    detail: repeat::rust_varies(
                                        threaded,
                                        failed,
                                        runs.len(),
                                        1,
                                        words,
                                    ),
                                },
                            }
                        }
                    });
                }
                Err(e) => checks.push(Check {
                    name: harness_core::verdict::SANITIZERS_RUST_CHECK.into(),
                    passed: false,
                    detail: format!("sanitizer build failed: {e}"),
                }),
            }
        }

        // 7c. Before the Rust is blamed for either: does the C alone fail
        // or print otherwise with the checker? Then this is no verdict of
        // this Rust. Only when nothing else already says it is wrong, and
        // when something other than a run that was cut off says so here.
        let only_checked = |c: &Check| {
            c.passed
                || c.name == "sanitizers"
                || c.name == harness_core::verdict::SANITIZERS_RUST_CHECK
        };
        let says_something = |c: &Check| !c.passed && c.seen_when_cut_off().is_none();
        if checks.iter().any(says_something) && checks.iter().all(only_checked) {
            watch.check("sanitizers");
            watch.part("ask the C before blaming the Rust");
            let plain_end = sanitizers_rust::End::of(&c_run);
            let named = |name: &str| checks.iter().find(|c| c.name == name);
            let seen = named("sanitizers").map(|check| checked_build::Seen {
                check,
                checked: &c_san_end,
                fault: c_san_fault,
                plain: &plain_end,
                with_the_rust: named(harness_core::verdict::SANITIZERS_RUST_CHECK),
            });
            let builds = checked_build::Builds {
                confined: &confined,
                plain: &drv_c,
                checked: &san_bin,
                signals: prep.base.signals,
            };
            let as_c =
                || validate::original_c_deps(target, root, &facts, unit, &runner).map(|(c, _)| c);
            let others = other_pieces::Relinked {
                runner: &runner,
                confined: &confined,
                base: &prep.base,
                repeats: &repeats,
                driver: &driver,
                driver_args: &driver_args,
                own_c: &replace_paths,
                as_they_stand: &dep_inputs,
                as_c: &as_c,
                cflags: &san_flags,
                build,
                kept: Default::default(),
            };
            let refusal = match &seen {
                Some(seen) => checked_build::not_the_rust(
                    target,
                    &facts,
                    unit,
                    seen,
                    &builds,
                    &others,
                    found_earlier,
                ),
                None => Ok(None),
            };
            // Whichever way the search ended, its own folder goes.
            let done = others.done();
            if let Some(refusal) = refusal? {
                return Err(refusal);
            }
            done?;
            // The Rust's then. Where it used memory the C marks for the
            // checker itself, the check says so.
            if let Some(notice) = harness_core::memory_checker::notice_of_unit(target, &facts, unit)
            {
                if !notice.another_only {
                    let places = notice.places_words();
                    checks = (checks.into_iter())
                        .map(|c| sanitizers_rust::marked_by_the_c(c, &places))
                        .collect();
                }
            }
        }

        // 8. Boundary (design B, opt-in): last, and only when everything
        // above passed, so recorded red turns keep their evidence.
        if boundary && checks.iter().all(|c| c.passed) {
            watch.check("boundary");
            let (headers, unit_c) = boundary_inputs(target, &prep, &facts, unit)?;
            checks.push(
                boundary_run::run(&boundary_run::BoundaryCtx {
                    runner: &runner,
                    confined: &confined,
                    base: &prep.base,
                    unit_args: &driver_args,
                    headers: &headers,
                    unit_c: &unit_c,
                    driver: &driver,
                    rust_lib: &rust_lib,
                    deps: &dep_links,
                    build,
                    unit,
                })?
                .0,
            );
        }

        // 9. The person's features (docs/FEATURES-DESIGN.md §6): last, so a
        // feature failure never suppresses the boundary check, and only when
        // the run got this far — a verdict that stopped at a gate records no
        // feature field at all.
        watch.end_check();
        feature_step(&mut FeatureStepCtx {
            target,
            prep: &prep,
            unit,
            runner: &runner,
            confined: &confined,
            rust_lib: &rust_lib,
            others: &others,
            whole: whole.as_ref(),
            features,
            program: &program_now,
            inputs: &mut inputs,
            checks: &mut checks,
            watch,
        })?;

        Ok(finish(inputs, checks))
    }

    /// Run ONLY the boundary check (design B) for `unit`, without any verdict:
    /// the calibration entry point (`harness bench boundary`, §B.7). The unit
    /// crate is built and the check runs exactly as inside `verify`, whether
    /// or not the unit opted in. Returns the check; `Err` for harness faults.
    pub fn boundary_only(
        &self,
        target: &TargetContext,
        unit: &Unit,
    ) -> Result<(Check, Option<BoundaryReport>), Error> {
        let scrubber = Scrubber::from_env(&target.root);
        let (mut check, report) = self
            .run_boundary_only(target, unit)
            .map_err(|e| scrubber.scrub_error(e))?;
        scrubber.scrub_check(&mut check);
        Ok((check, report))
    }

    fn run_boundary_only(
        &self,
        target: &TargetContext,
        unit: &Unit,
    ) -> Result<(Check, Option<BoundaryReport>), Error> {
        harness_core::program::check_kind(unit)?;
        let prep = Prepared::new(target, unit)?;
        let Some(crate_dir) = &prep.crate_dir else {
            return Err(Error::Invariant(format!(
                "unit crate directory {} does not exist",
                prep.crate_dir_raw.display()
            )));
        };
        unit_crate::check_unit_crate(&unit.id, crate_dir)?;
        let facts = load_facts(target)?;
        let root = &prep.base.root;
        let crate_target_dir = prepare_target_dir(crate_dir)?;
        let dep_plan = deps::plan(
            target,
            root,
            &facts,
            unit,
            harness_core::deps::Stand::AsItStands,
        )?;
        let host = match sandbox_mode() {
            "sandbox-exec" => Some(HostDirs::from_env()?),
            _ => None,
        };
        let (dep_dirs, dep_files) = dep_plan.writes();
        let mut write_dirs = vec![prep.build.clone(), crate_target_dir.clone()];
        write_dirs.extend(dep_dirs);
        let mut write_files = vec![crate_dir.join("Cargo.lock")];
        write_files.extend(dep_files);
        let tool_profile = match &host {
            Some(host) => Some(sandbox::render_profile(&ProfileSpec {
                host,
                target_root: root,
                write_dirs: &write_dirs,
                write_files: &write_files,
            })?),
            None => None,
        };
        let runner = Runner::new(
            root,
            prep.base.allowlist.clone(),
            prep.base.timeout,
            tool_profile,
        )?;
        prep.base.learn_file_names(&runner)?;
        let confined = Confinement {
            runner: &runner,
            host: host.as_ref(),
            target_root: root,
        };
        let rust_lib = build_staticlib(
            &runner,
            runner.tool_profile.as_deref(),
            crate_dir,
            &crate_target_dir,
        )?;
        let dep_links = deps::link_paths(&deps::inputs(target, &runner, &dep_plan)?);
        let unit_args = prep.base.unit_args(target, &facts, unit)?;
        let (headers, unit_c) = boundary_inputs(target, &prep, &facts, unit)?;
        boundary_run::run(&boundary_run::BoundaryCtx {
            runner: &runner,
            confined: &confined,
            base: &prep.base,
            unit_args: &unit_args,
            headers: &headers,
            unit_c: &unit_c,
            driver: prep.driver()?,
            rust_lib: &rust_lib,
            deps: &dep_links,
            build: &prep.build,
            unit,
        })
    }

    /// The configured whole-program checks: build all-C and mixed, then one
    /// `whole-program:<sample>` check per deterministic sample. Each run may
    /// read exactly its sample; the harness appends the sample path to the
    /// configured flags.
    #[allow(clippy::too_many_arguments)]
    fn whole_program(
        &self,
        prep: &Prepared,
        unit: &Unit,
        confined: &Confinement<'_>,
        args: &[String],
        rust_lib: &Path,
        others: &[deps::Input],
        watch: &mut Stopwatch,
    ) -> Result<(Vec<Check>, WholePrograms), Error> {
        let build = &prep.build;
        let c_files = program_c_files(prep, unit)?;
        // Every `replaces` entry must actually match a collected C file —
        // otherwise the mixed link silently degenerates to C-vs-C and the
        // check proves nothing.
        if let Err(i) = perf::build::kept_c_files(&c_files, &replace_paths(prep)) {
            return Err(Error::InvalidPlan(format!(
                "unit `{}`: replaces entry `{}` does not match any .c file in {}",
                unit.id,
                prep.replaces[i].0,
                prep.base
                    .source_dir()
                    .map_or("the files harness.toml lists".to_string(), |d| d
                        .display()
                        .to_string())
            )));
        }
        // The all-C program not building is the set-up's problem: an error.
        // Kept between checks where every run is confined (`kept_c`).
        let c = build_whole_c(
            prep,
            confined.runner,
            confined.host.is_some(),
            &c_files,
            watch,
        )?;
        // Its bytes right after the build: without the sandbox a candidate
        // run can rewrite it, and every C run after that must fail, never
        // compare the candidate with itself (fix check O3).
        let c_digest = hash::file_hash(&c.path)?;
        // The C program built and the program with this Rust in it does
        // not: a fact about the Rust, one red check and no samples run.
        watch.part("build the program with the Rust in it");
        let mixed = match build_whole_mixed(
            prep,
            confined.runner,
            &c_files,
            rust_lib,
            others,
            c.kept.as_ref(),
        )? {
            Ok(mixed) => mixed,
            Err(detail) => {
                let check = Check {
                    name: "whole-program".into(),
                    passed: false,
                    detail,
                };
                let built = WholePrograms {
                    c: c.path,
                    mixed: None,
                    c_digest,
                };
                return Ok((vec![check], built));
            }
        };
        let built = WholePrograms {
            c: c.path,
            mixed: Some(mixed.clone()),
            c_digest,
        };
        watch.part("run the samples");
        let checks = sample_checks(build, confined, args, &built, &mixed)?;
        Ok((checks, built))
    }
}

/// One `whole-program:<sample>` check per deterministic sample (written
/// into `build`): `built.c` against `mixed`, both run with `args` and the
/// sample's path, each run reading exactly its sample. A C program whose
/// bytes changed fails this check and every one after it. A run of the C
/// program that is cut off is made once more; when that one is too, the
/// check says so and nothing of the Rust ([`Check::cut_off`]). So is a run of
/// the mixed one: cut off twice where the C program ended, it is red in words
/// that say no more than that ([`Check::rust_cut_off`]).
pub(crate) fn sample_checks(
    build: &Path,
    confined: &Confinement<'_>,
    args: &[String],
    built: &WholePrograms,
    mixed: &Path,
) -> Result<Vec<Check>, Error> {
    let mut checks = Vec::new();
    let mut tampered = false;
    for sample in write_samples(build)? {
        let name = sample
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("sample")
            .to_string();
        let sample_str = path_str(&sample)?.to_string();
        let mut argv: Vec<&str> = args.iter().map(String::as_str).collect();
        argv.push(&sample_str);
        let check_name = format!("whole-program:{name}");
        let inputs = std::slice::from_ref(&sample);
        tampered = tampered || !built.c_unchanged();
        if tampered {
            checks.push(Check {
                name: check_name,
                passed: false,
                detail: C_PROGRAM_CHANGED.into(),
            });
            continue;
        }
        let run_twice_at_most = |bin: &Path| {
            let run = confined.run(bin, &argv, inputs)?;
            match run.as_ref().is_err_and(repeat::a_cut_off) {
                true => confined.run(bin, &argv, inputs),
                false => Ok(run),
            }
        };
        let c_run = run_twice_at_most(&built.c)?;
        if let Some(e) = c_run.as_ref().err().filter(|e| repeat::a_cut_off(e)) {
            let seen = format!("{}{e}", repeat::C_SIDE_FAILED);
            checks.push(Check::cut_off(&check_name, &seen));
            continue;
        }
        match (c_run, run_twice_at_most(mixed)?) {
            (Ok(gz_c), Ok(gz_mixed)) => {
                checks.push(run_diff_check(&check_name, &gz_c, &gz_mixed));
            }
            (Ok(_), Err(e)) if repeat::a_cut_off(&e) => {
                checks.push(Check::rust_cut_off(&check_name, &e.to_string()));
            }
            (c, r) => checks.push(run_failure_check(
                &check_name,
                c.as_ref().err(),
                r.as_ref().err(),
            )),
        }
    }
    Ok(checks)
}

/// The whole program built twice: all C, and all C minus the unit's
/// `replaces` plus its staticlib (canonical paths in the unit build dir).
pub(crate) struct WholePrograms {
    /// All C.
    pub c: PathBuf,
    /// The mixed program; `None` when it did not build (the
    /// `whole-program` check is red and says why).
    pub mixed: Option<PathBuf>,
    /// `c`'s bytes (blake3) right after it was built.
    pub c_digest: String,
}

/// The whole program's C files: every top-level `*.c` of `source_dir`
/// (non-recursive), canonical and contained, sorted.
pub(crate) fn program_c_files(prep: &Prepared, unit: &Unit) -> Result<Vec<PathBuf>, Error> {
    program_c_files_in(&prep.base, &unit.id)
}

/// [`program_c_files`] for `base`; `who` names the caller in messages.
/// A file-list target's are its listed `.c` files, canonical and contained
/// ([`Base::resolve`] checked them), in file order.
pub(crate) fn program_c_files_in(base: &Base, who: &str) -> Result<Vec<PathBuf>, Error> {
    let source_dir = match &base.layout {
        Layout::Folder { source_dir, .. } => source_dir,
        Layout::FileList { files } => {
            let mut c_files: Vec<PathBuf> = Vec::new();
            for listed in files.iter().filter(|l| l.rel.ends_with(".c")) {
                if !c_files.contains(&listed.path) {
                    c_files.push(listed.path.clone());
                }
            }
            return Ok(c_files);
        }
    };
    let mut c_files: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(source_dir).map_err(|e| Error::io(source_dir, e))? {
        let path = entry.map_err(|e| Error::io(source_dir, e))?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("c") {
            // Canonical + contained, like every other compiler input: a
            // symlinked .c must not pull in a file outside the target.
            c_files.push(inside(who, "source file", &path, &base.root)?);
        }
    }
    c_files.sort();
    c_files.dedup();
    Ok(c_files)
}

/// Build a program of the driver's (the driver and the unit's C, or its
/// staticlib) on the multi-source path ([`perf::build::build_program`]):
/// each `.c` compiled alone with its own arguments — the driver, a
/// harness-written file, with `driver_args` ([`Base::unit_args`]) — then
/// one link. Every such build also links [`stdout_by_line`], written into
/// the build's own scratch folder and compiled as the driver is: the test
/// program's stdout arrives line by line; for a unit the person allowed to
/// handle signals it holds the stand-in for them too ([`signals`]). A build of the project's own
/// program ([`link_program`], [`perf::build::whole_cc_into`]) never does.
pub(crate) fn build_driver(
    compile: &perf::build::Compile<'_>,
    base: &Base,
    driver: &Path,
    driver_args: &FileArgs,
    out: &Path,
    inputs: &[PathBuf],
) -> Result<Result<(), String>, Error> {
    let how = perf::build::How {
        prebuilt: &|_| None,
        workers: pool::build_workers(),
        objects_after: perf::build::AfterLink::Remove,
    };
    let built = build_driver_with(compile, base, driver, driver_args, out, inputs, &how)?;
    Ok(built.map(|_| ()))
}

/// [`build_driver`] with its objects got as `how` says; one per C file of
/// `inputs`, in their order, then [`stdout_by_line`]'s.
pub(crate) fn build_driver_with(
    compile: &perf::build::Compile<'_>,
    base: &Base,
    driver: &Path,
    driver_args: &FileArgs,
    out: &Path,
    inputs: &[PathBuf],
    how: &perf::build::How<'_>,
) -> Result<Result<Vec<perf::build::Hashed>, String>, Error> {
    let by_line = stdout_by_line::write_into(&perf::build::object_folder(out)?, base.signals)?;
    let mut all = inputs.to_vec();
    all.push(by_line.clone());
    let args_of = |c: &Path| {
        if c == driver || c == by_line {
            Ok(driver_args.clone())
        } else {
            base.file_args(c)
        }
    };
    perf::build::build_program_with(compile, base, &[], out, &all, &args_of, how)
}

/// The first of `c_files` that is not a regular file — a FIFO or a folder
/// named `x.c`, which would reach the compiler and hang until the timeout.
/// The feature step and the features map refuse it; the whole-program
/// check's shared list stays as it is (§10).
pub(crate) fn irregular_c_file(c_files: &[PathBuf]) -> Option<&PathBuf> {
    c_files
        .iter()
        .find(|p| !std::fs::metadata(p).is_ok_and(|m| m.is_file()))
}

impl WholePrograms {
    /// The all-C program still has the bytes it was built with.
    pub(crate) fn c_unchanged(&self) -> bool {
        hash::file_hash(&self.c).is_ok_and(|now| now == self.c_digest)
    }
}

/// The detail of a check whose C program changed while the check ran.
pub(crate) const C_PROGRAM_CHANGED: &str = "the C program changed while the check ran (a run \
                                            wrote the build directory) — re-check under the \
                                            sandbox";

/// The all-C program, at `whole_c` in the unit's build folder.
pub(crate) struct WholeC {
    /// `whole_c`.
    pub path: PathBuf,
    /// The kept folder it came from or went to ([`kept_c`]), when there is
    /// one: the program with the Rust in it takes its objects.
    pub kept: Option<kept_c::Kept>,
}

/// Build `whole_c` from `c_files` — or take it from the kept folder when
/// `keep` (every run of this check confined) and the folder is complete
/// for this build ([`kept_c::whole_c`]); the stretches timed in `watch`.
pub(crate) fn build_whole_c(
    prep: &Prepared,
    runner: &Runner,
    keep: bool,
    c_files: &[PathBuf],
    watch: &mut Stopwatch,
) -> Result<WholeC, Error> {
    let out = prep.build.join("whole_c");
    let all = kept_c::AllC {
        base: &prep.base,
        link_args: &prep.link_args,
        runner,
        build_root: &prep.build_root,
        c_files,
        keep,
    };
    let kept = kept_c::whole_c(&all, &out, watch)?;
    Ok(WholeC { path: out, kept })
}

/// The unit's `replaces` entries' canonical paths, in plan order.
pub(crate) fn replace_paths(prep: &Prepared) -> Vec<PathBuf> {
    prep.replaces.iter().map(|(_, p)| p.clone()).collect()
}

/// Build `whole_mixed`, the program as it stands
/// (docs/BEYOND-LEAVES-DESIGN.md §2, last row): `c_files` minus the unit's
/// `replaces` and minus the C of every other accepted piece `others` links
/// as Rust, plus `rust_lib` and those pieces' staticlibs.
/// `Ok(Err(detail))` when the compiler or the linker ran and failed — the
/// `whole-program` check's detail in plain words ([`link_failure::detail`]);
/// `Err` when it could not run at all, or for a plan error. A C file whose
/// object `c_program` holds is not compiled again: the all-C build compiled it
/// with the same arguments, and a copy of it is linked in its place.
pub(crate) fn build_whole_mixed(
    prep: &Prepared,
    runner: &Runner,
    c_files: &[PathBuf],
    rust_lib: &Path,
    others: &[deps::Input],
    c_program: Option<&kept_c::Kept>,
) -> Result<Result<PathBuf, String>, Error> {
    let kept = perf::build::kept_c_files(c_files, &replace_paths(prep)).map_err(|i| {
        Error::InvalidPlan(format!(
            "replaces entry `{}` does not match any .c file",
            prep.replaces[i].0
        ))
    })?;
    let (kept, libs) = deps::as_it_stands(&kept, others);
    let mixed: Vec<PathBuf> = kept
        .into_iter()
        .chain(std::iter::once(rust_lib.to_path_buf()))
        .chain(libs)
        .collect();
    link_program_with(
        &prep.base,
        &prep.link_args,
        runner,
        &prep.build.join("whole_mixed"),
        mixed,
        &|c| c_program.and_then(|k| k.object_of(c)),
    )
}

/// Build a whole program at `out` from `files` — the C files it keeps, then
/// the staticlibs linked in place of the others' C — as the whole-program
/// check builds its mixed program ([`build_whole_mixed`]; the real-inputs
/// check builds the program as it stands, and each one with a piece's C
/// back, the same way). `Ok(Err(detail))` when the compiler or the linker
/// ran and failed, in plain words ([`link_failure::detail`]).
pub(crate) fn link_program(
    base: &Base,
    link_args: &[String],
    runner: &Runner,
    out: &Path,
    files: Vec<PathBuf>,
) -> Result<Result<PathBuf, String>, Error> {
    link_program_with(base, link_args, runner, out, files, &|_| None)
}

/// [`link_program`], each C file's object taken from `prebuilt` when it
/// gives one (copied in under the name this build gives it), else compiled.
pub(crate) fn link_program_with(
    base: &Base,
    link_args: &[String],
    runner: &Runner,
    out: &Path,
    files: Vec<PathBuf>,
    prebuilt: &dyn Fn(&Path) -> Option<perf::build::Hashed>,
) -> Result<Result<PathBuf, String>, Error> {
    let compile = perf::build::Compile {
        runner,
        cflags: &[],
        strict: false,
    };
    let how = perf::build::How {
        prebuilt,
        workers: crate::pool::build_workers(),
        objects_after: perf::build::AfterLink::Remove,
    };
    let built = perf::build::build_program_with(
        &compile,
        base,
        link_args,
        out,
        &files,
        &|c| base.file_args(c),
        &how,
    )?
    .map(|_| ());
    // The objects are named by the C files' places in this list.
    let sources: Vec<PathBuf> = files
        .into_iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("c"))
        .collect();
    Ok(built
        .map(|()| out.to_path_buf())
        .map_err(|words| link_failure::detail(&words, &sources)))
}

/// Runs that did not end, while nothing else was wrong with any beside them.
pub(crate) struct Stopped {
    /// How many, of how many.
    pub(crate) seen: harness_core::did_not_end::DidNotEnd,
    /// One that did end.
    pub(crate) ended: Option<repeat::Run>,
}

/// The `sanitizers` check: run `bin`, the test program built with the
/// sanitizers and linked with the C, and judge it by their report
/// ([`sanitizer_words`]). What it prints is compared here only with itself,
/// where the test program may run threads: then it is run many times
/// (`repeats`), every run must end well, and all must give the same. The run
/// the check speaks of comes with it ([`checked_build`] holds it to the
/// plain build's), and those that did not end ([`Stopped`]).
///
/// This instruments the C baseline and driver ONLY. Stable Rust has no
/// AddressSanitizer, so the candidate crate's `ffi.rs` shim is not
/// sanitizer-verified here; its safety rests on the compiler-enforced shim
/// structure and the differential/symbol-set checks (see the crate docs).
pub(crate) fn sanitizer_check(
    runner: &Runner,
    confined: &confine::Confinement<'_>,
    bin: &Path,
    repeats: &repeat::Repeats,
) -> Result<(Check, repeat::Run, Option<Stopped>), Error> {
    let env: Vec<(&str, &std::ffi::OsStr)> = sanitizer_words::ENV
        .iter()
        .map(|(k, v)| (*k, std::ffi::OsStr::new(*v)))
        .collect();
    let extras = confine::Extras {
        env: &env,
        collect: None,
    };
    let mut runs = repeats.runs(1, &|| Ok(confined.run_driver_with(bin, &[], &extras)?.0))?;
    let not_ended =
        repeat::did_not_end(harness_core::verdict::SANITIZERS_CHECK, &runs).map(|seen| Stopped {
            seen,
            ended: runs.iter().find(|r| r.is_ok()).cloned(),
        });
    let of = runs.len();
    let bad = runs.iter().filter(|r| r.is_err()).count();
    // A sanitizer's report says more than a difference between two runs.
    let reported = runs.iter().position(|r| match r {
        Err(RunFailure::Exited { stderr, .. }) => sanitizer_words::reported(stderr),
        _ => false,
    });
    if reported.is_none() {
        if let Some(words) = repeat::test_varies(&runs, true) {
            let check = Check {
                name: "sanitizers".into(),
                passed: false,
                detail: words,
            };
            return Ok((check, runs.swap_remove(0), not_ended));
        }
    }
    let run = runs.swap_remove(reported.unwrap_or(0));
    let mut check = sanitizer_words::check(runner, bin, run.clone().map(|run| run.out))?;
    if check.passed {
        check.detail += &repeat::passed_tail(of);
    } else if bad < of {
        check.detail += &format!("\non {bad} of {of} runs; the others ended well");
    }
    Ok((check, run, not_ended))
}

/// The failed check `name` of a test program that did not give one result on
/// every run with the C, in the `words` of [`repeat::test_varies`]: what they
/// say of it, or, when runs were only cut off, that nothing is said.
fn on_the_c(name: &str, words: String) -> Check {
    if harness_core::verdict::says_only_cut_off(&words) {
        return Check::cut_off(name, &words);
    }
    Check {
        name: name.into(),
        passed: false,
        detail: words,
    }
}

/// `judged`, unless it is no verdict, since every check that failed did only
/// because a run of the C was cut off ([`did_not_end::no_verdict`]).
pub(crate) fn a_verdict(
    target: &TargetContext,
    judged: (Verdict, RunTimes),
) -> Result<(Verdict, RunTimes), Error> {
    match did_not_end::no_verdict(target.tool.as_deref(), &judged.0) {
        Some(none) => Err(none),
        None => Ok(judged),
    }
}

/// The check of one run of the test program linked with the Rust against
/// one linked with the C.
fn driver_check(name: &str, c: &repeat::Run, rs: &repeat::Run) -> Check {
    match (c, rs) {
        (Ok(c), Ok(rs)) => driver_diff_check(name, c, rs),
        (Ok(_), Err(e)) if stopped_after_another_line(c, rs).is_some() => Check {
            name: name.into(),
            passed: false,
            detail: format!(
                "candidate run failed: {}; {e}",
                stopped_after_another_line(c, rs).unwrap_or_default()
            ),
        },
        (c, rs) => run_failure_check(name, c.as_ref().err(), rs.as_ref().err()),
    }
}

/// The words of a run linked with the Rust that was stopped at the time limit
/// after it had printed something else than the C
/// ([`repeat::printed_otherwise`]).
pub(crate) fn stopped_after_another_line(c: &repeat::Run, rs: &repeat::Run) -> Option<String> {
    let sides = diff_lines::Sides {
        a: "the C side",
        b: "the Rust side",
    };
    repeat::printed_otherwise(c, rs, sides).map(|differs| {
        format!(
            "{}{differs}",
            harness_core::verdict::RUST_PRINTED_OTHERWISE_THEN_STOPPED
        )
    })
}

/// A failed check for a run where at least one side did not exit cleanly
/// (crash, non-zero exit, or timeout — detail `timed out after Ns; …`, with
/// what had arrived of its output by then).
/// Baseline (C-side) and candidate failures are both evidence — M0's oracle
/// found a real C-baseline SIGBUS exactly this way.
fn run_failure_check(
    name: &str,
    c_side: Option<&RunFailure>,
    candidate: Option<&RunFailure>,
) -> Check {
    let mut parts: Vec<String> = Vec::new();
    if let Some(e) = c_side {
        parts.push(format!("{}{e}", repeat::C_SIDE_FAILED));
    }
    if let Some(e) = candidate {
        parts.push(format!("candidate run failed: {e}"));
    }
    Check {
        name: name.into(),
        passed: false,
        detail: parts.join(" | "),
    }
}

/// The boundary check's unit inputs (shared by `verify` and the calibration
/// entry point so both see the same files): the unit's headers (its include
/// closure, [`Base::unit_headers`]) and its `.c` files (inside the root).
fn boundary_inputs(
    target: &TargetContext,
    prep: &Prepared,
    facts: &Facts,
    unit: &Unit,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), Error> {
    let root = &prep.base.root;
    let headers = prep.base.unit_headers(target, facts, unit)?;
    let unit_c = unit
        .files
        .iter()
        .filter(|f| f.ends_with(".c"))
        .map(|rel| inside(&unit.id, "unit file", &root.join(rel), root))
        .collect::<Result<_, _>>()?;
    Ok((headers, unit_c))
}

/// The kind-owned `[unit.oracle] boundary` key (design B opt-in): absent =
/// false; anything but a boolean is a plan error.
fn boundary_opt_in(unit: &Unit) -> Result<bool, Error> {
    match unit.oracle.as_ref().and_then(|t| t.get("boundary")) {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| {
            Error::InvalidPlan(format!(
                "unit `{}`: [unit.oracle] boundary must be a boolean, got {v}",
                unit.id
            ))
        }),
    }
}

/// A kind-owned `[unit.oracle]` parameter this kind cannot run without.
fn required_param<'a>(unit: &'a Unit, key: &str) -> Result<&'a str, Error> {
    unit.oracle_param_str(key).ok_or_else(|| {
        Error::InvalidPlan(format!(
            "unit `{}`: [unit.oracle] kind `{}` requires the `{key}` key",
            unit.id,
            unit.oracle_kind().unwrap_or(C_ABI_DIFFERENTIAL_KIND)
        ))
    })
}

/// True iff `arg` matches `^-l[A-Za-z0-9_+.-]+$` — the only shape
/// `[oracle] extra_link_args` accepts (docs/SCHEMAS.md "Trust boundaries").
fn is_allowed_link_arg(arg: &str) -> bool {
    arg.strip_prefix("-l").is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '.' | '-'))
    })
}

/// The kind-owned `extra_link_args` config key (defaults to empty).
/// `harness.toml` is target-owned, hostile input: anything but `-l<name>`
/// (`-Wl,…`, `-fplugin=…`, `@file`, a path, a non-string) is refused with an
/// error naming the offending entry.
pub(crate) fn extra_link_args(target: &TargetContext) -> Result<Vec<String>, Error> {
    let Some(value) = target.config.oracle.get("extra_link_args") else {
        return Ok(Vec::new());
    };
    let entries = value.as_array().ok_or_else(|| {
        Error::InvalidPlan(format!(
            "[oracle] extra_link_args must be an array of `-l<name>` strings, got {value}"
        ))
    })?;
    let mut args = Vec::with_capacity(entries.len());
    for entry in entries {
        match entry.as_str() {
            Some(arg) if is_allowed_link_arg(arg) => args.push(arg.to_string()),
            _ => {
                return Err(Error::InvalidPlan(format!(
                    "[oracle] extra_link_args entry {entry} is not allowed: only `-l<name>` \
                     (^-l[A-Za-z0-9_+.-]+$) is accepted"
                )))
            }
        }
    }
    Ok(args)
}

/// The kind-owned `[oracle] timeout_secs` key: wall-clock limit for every
/// child process, in whole seconds (default 120, 1 to [`MAX_TIMEOUT_SECS`]:
/// a larger one would overflow the deadline — check 7).
fn timeout_secs(target: &TargetContext) -> Result<Duration, Error> {
    let secs = match target.config.oracle.get("timeout_secs") {
        None => exec::DEFAULT_TIMEOUT_SECS,
        Some(value) => value
            .as_integer()
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| (1..=MAX_TIMEOUT_SECS).contains(n))
            .ok_or_else(|| {
                Error::parse(
                    target.root.join("harness.toml"),
                    format!(
                        "[oracle] timeout_secs must be a whole number of seconds from 1 to \
                         {MAX_TIMEOUT_SECS} (a week), got {value}"
                    ),
                )
            })?,
    };
    Ok(Duration::from_secs(secs))
}

/// The largest `[oracle] timeout_secs`: a week.
pub(crate) const MAX_TIMEOUT_SECS: u64 = 7 * 24 * 60 * 60;

/// Compare two clean runs, stdout AND stderr, into a named check: a unit
/// that reports on stderr is observable behavior too (M4: `014_pow_
/// subfunction` verified while wrong under a stdout-only compare). The
/// details keep the stdout-only wording whenever stderr agrees and is empty.
/// A differing stream is said with its lines ([`diff_lines::words`]), the
/// C side's `c_side` first.
fn run_diff_check(name: &str, c_side: &RunOutput, candidate: &RunOutput) -> Check {
    let stdout = diff_check(name, &c_side.stdout, &candidate.stdout);
    let (a, b) = (&c_side.stderr, &candidate.stderr);
    if a == b {
        if a.is_empty() {
            return stdout;
        }
        let tail = format!(" (stderr: {} bytes identical)", a.len());
        return Check {
            detail: stdout.detail + &tail,
            ..stdout
        };
    }
    let stderr = format!(
        "stderr differs (lens {} vs {}, first diff at byte {}) {}",
        a.len(),
        b.len(),
        first_diff(a, b),
        diff_lines::words(a, b, diff_lines::C_AND_RUST)
    );
    Check {
        name: name.into(),
        passed: false,
        detail: if stdout.passed {
            format!("stdout identical ({} bytes); {stderr}", c_side.stdout.len())
        } else {
            format!("{}; {stderr}", stdout.detail)
        },
    }
}

/// [`run_diff_check`] of two test-program runs, and then the files each
/// left in its own folder, times aside: a difference fails the check in the
/// words of [`left::two_run_differences`]; more files than a look reads on
/// either side fails it too. A pass whose runs left nothing reads as
/// [`run_diff_check`]'s, byte for byte; one that left files adds how many.
fn driver_diff_check(name: &str, c_side: &DriverRun, candidate: &DriverRun) -> Check {
    let streams = run_diff_check(name, &c_side.out, &candidate.out);
    if !streams.passed {
        return streams;
    }
    let failed = |detail: String| Check {
        name: name.into(),
        passed: false,
        detail,
    };
    if c_side.left == left::Left::TooMuch {
        return failed(format!("C-side run: {}", left::too_much_words()));
    }
    if candidate.left == left::Left::TooMuch {
        return failed(format!("candidate run: {}", left::too_much_words()));
    }
    let words = left::two_run_differences(&c_side.left, &candidate.left);
    if !words.is_empty() {
        return failed(format!(
            "the output is identical, but the candidate's test program left other files than the \
             C side's: {}",
            words.join("; ")
        ));
    }
    Check {
        detail: streams.detail + &left::identical_files_tail(&c_side.left),
        ..streams
    }
}

/// Index of the first differing byte (the shorter length on a prefix).
pub(crate) fn first_diff(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b.iter())
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

/// Byte-compare two outputs, the C side's `a` and the Rust side's `b`, into
/// a named check; a difference is said with its lines
/// ([`diff_lines::words`]).
fn diff_check(name: &str, a: &[u8], b: &[u8]) -> Check {
    if a == b {
        Check {
            name: name.into(),
            passed: true,
            detail: format!("{} bytes identical", a.len()),
        }
    } else {
        let idx = first_diff(a, b);
        Check {
            name: name.into(),
            passed: false,
            detail: format!(
                "outputs differ (lens {} vs {}, first diff at byte {idx}) {}",
                a.len(),
                b.len(),
                diff_lines::words(a, b, diff_lines::C_AND_RUST)
            ),
        }
    }
}

/// The kind-owned `[oracle.whole_program]` table (R8): `None` when absent —
/// the whole-program check is opt-in. `args` holds FLAGS only (each matching
/// `^-{1,2}[A-Za-z0-9][A-Za-z0-9-]*$`, at most 4); the harness appends the
/// sample path. Anything else — a path, a value with `=`, a fifth flag, an
/// unknown key, a non-table — is an [`Error::InvalidPlan`] before any
/// subprocess runs.
fn whole_program_args(target: &TargetContext) -> Result<Option<Vec<String>>, Error> {
    let Some(value) = target.config.oracle.get("whole_program") else {
        return Ok(None);
    };
    let table = value.as_table().ok_or_else(|| {
        Error::InvalidPlan(format!(
            "[oracle.whole_program] must be a table with an `args` array, got {value}"
        ))
    })?;
    if let Some(key) = table.keys().find(|k| k.as_str() != "args") {
        return Err(Error::InvalidPlan(format!(
            "[oracle.whole_program] key `{key}` is not supported (only `args`)"
        )));
    }
    let entries = match table.get("args") {
        None => return Ok(Some(Vec::new())),
        Some(v) => v.as_array().ok_or_else(|| {
            Error::InvalidPlan(format!(
                "[oracle.whole_program] args must be an array of flags, got {v}"
            ))
        })?,
    };
    whole_program_flags(entries)
        .map(Some)
        .map_err(|problem| Error::InvalidPlan(format!("[oracle.whole_program] args {problem}")))
}

/// The whole-program check's rule for its flags (R8), shared by the
/// `[oracle.whole_program]` table and `project accept --run-with`: at most
/// [`MAX_WHOLE_PROGRAM_ARGS`] entries, each a flag
/// ([`is_allowed_whole_program_flag`]). `Err` is what is wrong, in words that
/// follow the setting's name ("has 5 entries; …", "entry \"a/b\" is not
/// allowed: …").
pub(crate) fn whole_program_flags(entries: &[toml::Value]) -> Result<Vec<String>, String> {
    if entries.len() > MAX_WHOLE_PROGRAM_ARGS {
        return Err(format!(
            "has {} entries; at most {MAX_WHOLE_PROGRAM_ARGS} flags are accepted",
            entries.len()
        ));
    }
    let mut args = Vec::with_capacity(entries.len());
    for entry in entries {
        match entry.as_str() {
            Some(flag) if is_allowed_whole_program_flag(flag) => args.push(flag.to_string()),
            _ => {
                return Err(format!(
                    "entry {entry} is not allowed: only flags \
                     (^-{{1,2}}[A-Za-z0-9][A-Za-z0-9-]*$) are accepted; the harness appends the \
                     sample path itself"
                ))
            }
        }
    }
    Ok(args)
}

/// True iff `flag` matches `^-{1,2}[A-Za-z0-9][A-Za-z0-9-]*$`.
fn is_allowed_whole_program_flag(flag: &str) -> bool {
    let body = flag
        .strip_prefix("--")
        .or_else(|| flag.strip_prefix('-'))
        .unwrap_or("");
    body.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && body.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Load the ledger's facts (written by `harness scan`).
pub(crate) fn load_facts(target: &TargetContext) -> Result<Facts, Error> {
    let facts_path = Ledger::of(target).facts_path();
    if !facts_path.exists() {
        return Err(Error::Invariant(format!(
            "facts file missing at {}; run `{}` first",
            facts_path.display(),
            harness_core::runtime_view::command_line("scan", target.tool.as_deref())
        )));
    }
    Facts::load(&facts_path)
}

/// The names the driver's source lint guards (only called or prototyped,
/// never `#define`d, `#undef`d or taken as a value): the unit's symbols
/// under both names when the build renames them. A driver reaches a
/// renamed function through the unit's header by either spelling, so the
/// lint holds both; the object is held to the built names
/// ([`harness_core::Unit::link_symbols`]).
pub(crate) fn driver_lint_names(unit: &Unit) -> Vec<String> {
    let mut names = unit.symbols.clone();
    names.extend(unit.link_names.values().cloned());
    names
}

/// What a driver's quoted includes may name, for the lint
/// ([`harness_scan::lint_driver_with`]).
pub(crate) struct DriverIncludes {
    /// The quoted-include names a driver may use for the unit's own
    /// headers: every header of the unit's include closure
    /// ([`include_rule::closure`]) as its repo-relative path, its basename,
    /// and its path relative to each folder the driver is compiled with —
    /// `source_dir` and each include dir for the folder form; for a file
    /// list, the configuration's `-iquote`, `-I` and `-isystem` folders and
    /// the driver's folders ([`driver_folders`]).
    pub(crate) names: Vec<String>,
    /// Those folders, without a folder whose path on disk passes through a
    /// link (from such a folder `..` would not climb where it reads).
    pub(crate) folders: Vec<String>,
    /// The unit's own headers: the `.h` files of its include closure.
    pub(crate) headers: Vec<String>,
}

impl DriverIncludes {
    /// The driver lint of `source` under these includes.
    pub(crate) fn lint(&self, source: &[u8], names: &[String]) -> Vec<String> {
        harness_scan::lint_driver_with(
            source,
            names,
            &harness_scan::QuotedIncludes {
                names: &self.names,
                folders: &self.folders,
                headers: &self.headers,
            },
        )
    }
}

/// [`DriverIncludes`] of `unit`.
pub(crate) fn driver_includes(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
) -> DriverIncludes {
    let clean = |p: &str| {
        p.split('/')
            .filter(|s| !s.is_empty() && *s != ".")
            .collect::<Vec<_>>()
            .join("/")
    };
    let search: Vec<String> = match &target.config.target.form {
        Form::Folder(folder) => std::iter::once(folder.source_dir.as_str())
            .chain(folder.include_dirs.iter().map(String::as_str))
            .map(clean)
            .collect(),
        Form::FileList(_) => include_rule::unit_search_folders(target, &unit.files)
            .into_iter()
            .chain(driver_folders(target, facts, unit))
            .map(|d| clean(&d))
            .filter(|d| !d.is_empty())
            .collect(),
    };
    let mut names = std::collections::BTreeSet::new();
    let mut headers = std::collections::BTreeSet::new();
    for header in include_rule::closure(target, facts, &unit.files)
        .into_iter()
        .filter(|p| p.ends_with(".h"))
    {
        if let Some(base) = header.rsplit('/').next() {
            names.insert(base.to_string());
        }
        for dir in &search {
            if let Some(rel) = header.strip_prefix(&format!("{dir}/")) {
                names.insert(rel.to_string());
            }
        }
        headers.insert(clean(&header));
        names.insert(header);
    }
    // A folder is kept only when it is where its path says: no link on the
    // way, so `..` from it climbs to its parent in the project.
    let root = target.root.canonicalize().ok();
    let mut folders: Vec<String> = Vec::new();
    for dir in search {
        let real = root.as_ref().is_some_and(|root| {
            target.root.join(&dir).canonicalize().ok() == Some(root.join(&dir))
        });
        if real && !folders.contains(&dir) {
            folders.push(dir);
        }
    }
    DriverIncludes {
        names: names.into_iter().collect(),
        folders,
        headers: headers.into_iter().collect(),
    }
}

/// One C compiler invocation. EVERY compile the oracle runs goes through
/// [`cc_argv`], so `-ffp-contract=off` (R4) and the order of the arguments
/// are uniform — the judge's own flags, then the configuration's, then the
/// file's folders ([`Base::file_args`]):
/// `cc -ffp-contract=off <cflags> [-O2 unless cflags sets -O*] [-w]
/// [-iquote<mutant's original folder>] <configuration flags…> -I<dir>…
/// [-fmacro-prefix-map=…]… -o <out> <inputs…> <libs…>`.
///
/// `libs` (e.g. `-lm` from `extra_link_args`) go AFTER the inputs: linkers
/// with `--as-needed` defaults (Ubuntu gcc) drop libraries listed before the
/// objects that reference them.
pub(crate) struct CcInvocation<'a> {
    /// The configuration's flags and the `-I` folders, in search order.
    pub args: &'a FileArgs,
    /// Extra flags (`-c`, `-O0`, sanitizers, warnings).
    pub cflags: &'a [String],
    /// Suppress warnings (`-w`); false for the strict driver build.
    pub quiet: bool,
    /// Output path.
    pub out: &'a Path,
    /// Source/object/archive inputs.
    pub inputs: &'a [PathBuf],
    /// Trailing libraries.
    pub libs: &'a [String],
}

/// The argv for `inv` (see [`CcInvocation`]).
pub(crate) fn cc_argv(inv: &CcInvocation<'_>) -> Result<Vec<String>, Error> {
    let mut argv: Vec<String> = vec!["cc".to_string(), FP_CONTRACT_OFF.to_string()];
    argv.extend(inv.cflags.iter().cloned());
    if !inv.cflags.iter().any(|f| f.starts_with("-O")) {
        argv.push("-O2".to_string());
    }
    if inv.quiet {
        argv.push("-w".to_string());
    }
    if let Some(dir) = &inv.args.quote_first {
        argv.push(format!("-iquote{}", path_str(dir)?));
    }
    argv.extend(inv.args.flags.iter().cloned());
    for dir in &inv.args.includes {
        argv.push(format!("-I{}", path_str(dir)?));
    }
    argv.extend(inv.args.names.iter().cloned());
    argv.push("-o".to_string());
    argv.push(path_str(inv.out)?.to_string());
    for input in inv.inputs {
        argv.push(path_str(input)?.to_string());
    }
    argv.extend(inv.libs.iter().cloned());
    Ok(argv)
}

/// Compile; any failure is an `Err` (a harness-side build).
pub(crate) fn cc_compile(runner: &Runner, inv: &CcInvocation<'_>) -> Result<(), Error> {
    let argv = cc_argv(inv)?;
    match runner.tool(&argv) {
        Ok(_) => Ok(()),
        Err(Error::Invariant(words)) => Err(Error::Invariant(
            (inv.args).with_way_on(words, &format!("`{}` failed (", argv.join(" "))),
        )),
        Err(other) => Err(other),
    }
}

/// Compile where a failure is EVIDENCE: `Ok(Err(stderr excerpt))` when the
/// compiler ran and failed.
pub(crate) fn cc_outcome(
    runner: &Runner,
    inv: &CcInvocation<'_>,
) -> Result<Result<(), String>, Error> {
    let ran = runner.tool_outcome(&cc_argv(inv)?)?;
    Ok((ran.map(|_| ())).map_err(|words| inv.args.with_way_on(words, "cc failed (")))
}

/// First stdout line of an allowlisted tool (toolchain identity strings).
fn tool_first_line(runner: &Runner, argv: &[&str]) -> Result<String, Error> {
    let argv: Vec<String> = argv.iter().map(|s| (*s).to_string()).collect();
    let out = runner.tool(&argv)?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_string())
}

/// Ensure `<crate_dir>/target` exists and resolves inside the (canonical)
/// crate dir; returns its canonical path. The HARNESS creates it — cargo
/// otherwise creates it via a temp sibling inside the crate dir, which the
/// sandbox (writes limited to `target/` and `Cargo.lock`) rightly denies.
pub(crate) fn prepare_target_dir(crate_dir: &Path) -> Result<PathBuf, Error> {
    let target_dir = crate_dir.join("target");
    if !target_dir.exists() {
        std::fs::create_dir_all(&target_dir).map_err(|e| Error::io(&target_dir, e))?;
        // What cargo would have written had it created the directory.
        write_file(
            &target_dir.join("CACHEDIR.TAG"),
            b"Signature: 8a477f597d28d172789f06886806bc55\n\
              # This file is a cache directory tag created by RuHarness on cargo's behalf.\n\
              # For information about cache directory tags see https://bford.info/cachedir/\n",
        )?;
    }
    let canon = target_dir
        .canonicalize()
        .map_err(|e| Error::io(&target_dir, e))?;
    if !canon.starts_with(crate_dir) {
        return Err(Error::InvalidPlan(format!(
            "crate target dir {} resolves to {}, outside {}",
            target_dir.display(),
            canon.display(),
            crate_dir.display()
        )));
    }
    Ok(canon)
}

/// Build a unit crate (the promoted crate, or an attempt's candidate) into
/// its staticlib exactly as `verify` does — `cargo build --release --offline`
/// into the crate's own `target/`, under the tool sandbox — and return the
/// `lib*.a` path. `crate_dir` must resolve inside the target root. Used by
/// the benchmark scorer (docs/SCHEMAS.md "M4 additions").
pub fn build_crate_staticlib(target: &TargetContext, crate_dir: &Path) -> Result<PathBuf, Error> {
    let root = target
        .root
        .canonicalize()
        .map_err(|e| Error::io(&target.root, e))?;
    let crate_dir = inside("bench", "crate dir", crate_dir, &root)?;
    unit_crate::check_unit_crate("bench", &crate_dir)?;
    let target_dir = prepare_target_dir(&crate_dir)?;
    let host = match sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let profile = match &host {
        Some(host) => Some(sandbox::render_profile(&ProfileSpec {
            host,
            target_root: &root,
            write_dirs: std::slice::from_ref(&target_dir),
            write_files: &[crate_dir.join("Cargo.lock")],
        })?),
        None => None,
    };
    let runner = Runner::new(
        &root,
        vec!["cargo".into(), "rustc".into()],
        timeout_secs(target)?,
        profile.clone(),
    )?;
    build_staticlib(&runner, profile.as_deref(), &crate_dir, &target_dir)
}

/// The static library of the crate at `crate_dir`, built into `target_dir`
/// (from [`prepare_target_dir`]) under `profile`, never trusting cargo's
/// timestamps ([`fresh_build::cargo_build`]); returns the single `lib*.a`
/// produced. A manifest that names a static library itself (every piece
/// written before 2026-12-18, `crate-type = ["staticlib", "rlib"]`) is
/// built as it always was, `cargo build` ([`cargo_build_argv`]): the same
/// library, nothing rebuilt. One that does not (a piece written since,
/// `["rlib"]`) gets the library asked for on the command line
/// ([`cargo_staticlib_argv`]); the program crate's build, which takes
/// every piece as a dependency, then makes no static library of it.
pub(crate) fn build_staticlib(
    runner: &Runner,
    profile: Option<&str>,
    crate_dir: &Path,
    target_dir: &Path,
) -> Result<PathBuf, Error> {
    let argv = if manifest_names_staticlib(crate_dir) {
        cargo_build_argv(crate_dir, target_dir)?
    } else {
        cargo_staticlib_argv(crate_dir, target_dir)?
    };
    fresh_build::cargo_build(runner, profile, crate_dir, target_dir, &argv)?;
    find_staticlib(&target_dir.join("release"))
}

/// Whether the manifest in `crate_dir` lists `staticlib` among its
/// library's `crate-type`. A manifest that cannot be read or parsed counts
/// as naming one: it is then built as before, and cargo says what is wrong.
fn manifest_names_staticlib(crate_dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(crate_dir.join("Cargo.toml")) else {
        return true;
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return true;
    };
    table
        .get("lib")
        .and_then(|lib| lib.get("crate-type"))
        .and_then(toml::Value::as_array)
        .is_some_and(|types| types.iter().any(|t| t.as_str() == Some("staticlib")))
}

/// `cargo rustc --release --offline --manifest-path <crate>/Cargo.toml
/// --target-dir <target_dir> --crate-type staticlib`: [`cargo_build_argv`]
/// for a crate whose manifest names no static library.
pub(crate) fn cargo_staticlib_argv(
    crate_dir: &Path,
    target_dir: &Path,
) -> Result<Vec<String>, Error> {
    let mut argv = cargo_build_argv(crate_dir, target_dir)?;
    argv[1] = "rustc".to_string();
    argv.push("--crate-type".to_string());
    argv.push("staticlib".to_string());
    Ok(argv)
}

/// The cargo command the judge builds a crate with — the program crate,
/// and a piece whose manifest names its static library (else
/// [`cargo_staticlib_argv`], the same with `rustc` and the library asked
/// for): `cargo build --release
/// --offline --manifest-path <crate>/Cargo.toml --target-dir <target_dir>`,
/// run through [`fresh_build::cargo_build`], which never trusts cargo's
/// timestamps (an older-dated changed file is still rebuilt).
pub(crate) fn cargo_build_argv(crate_dir: &Path, target_dir: &Path) -> Result<Vec<String>, Error> {
    let manifest = crate_dir.join("Cargo.toml");
    Ok(vec![
        "cargo".to_string(),
        "build".to_string(),
        "--release".to_string(),
        "--offline".to_string(),
        "--manifest-path".to_string(),
        path_str(&manifest)?.to_string(),
        "--target-dir".to_string(),
        path_str(target_dir)?.to_string(),
    ])
}

/// The single `lib*.a` in a crate's `target/release/` directory.
fn find_staticlib(dir: &Path) -> Result<PathBuf, Error> {
    let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
    let mut libs: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("lib") && name.ends_with(".a") {
            libs.push(entry.path());
        }
    }
    libs.sort();
    match libs.as_slice() {
        [lib] => Ok(lib.clone()),
        [] => Err(Error::Invariant(format!(
            "no staticlib (lib*.a) in {} — does the unit crate set crate-type = [\"staticlib\"]?",
            dir.display()
        ))),
        many => Err(Error::Invariant(format!(
            "expected exactly one staticlib in {}, found {}",
            dir.display(),
            many.len()
        ))),
    }
}

/// The three deterministic M0 samples, (re)written into the build dir:
/// repeated pangram text (~30KB), a 16KB xorshift64 binary blob, and an
/// empty file. Byte-identical on every run.
fn write_samples(build: &Path) -> Result<Vec<PathBuf>, Error> {
    let text_path = build.join("sample_text.txt");
    let rand_path = build.join("sample_rand.bin");
    let empty_path = build.join("sample_empty");

    // One generator for these and the features' samples (harness-core).
    write_file(&text_path, &Sample::Text.bytes())?;
    write_file(&rand_path, &Sample::Rand.bytes())?;
    write_file(&empty_path, &Sample::Empty.bytes())?;

    Ok(vec![text_path, rand_path, empty_path])
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    std::fs::write(path, bytes).map_err(|e| Error::io(path, e))
}

pub(crate) fn path_str(p: &Path) -> Result<&str, Error> {
    p.to_str()
        .ok_or_else(|| Error::Invariant(format!("non-UTF-8 path: {}", p.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_core::TargetContext;

    /// An unconfigured whole-program check reads "not run" on the screen,
    /// never PASS; every other check keeps its PASS/FAIL line.
    #[test]
    fn an_unconfigured_whole_program_check_is_shown_as_not_run() {
        let check = |name: &str, passed: bool, detail: &str| Check {
            name: name.into(),
            passed,
            detail: detail.into(),
        };
        assert_eq!(
            check_screen_line(
                &check("whole-program", true, WHOLE_PROGRAM_NOT_CONFIGURED),
                None
            ),
            "[SKIP] whole-program — not run: not configured for this target (add \
             [oracle.whole_program] args = [...] to harness.toml)"
        );
        // An accepted tool: the command that turns it on, never a hand edit.
        assert_eq!(
            check_screen_line(
                &check("whole-program", true, WHOLE_PROGRAM_NOT_CONFIGURED),
                Some("t-main")
            ),
            "[SKIP] whole-program — not run: not configured for this target (turn it on by \
             saying how the program is run: `harness project accept t-main --run-with=<flags>`, \
             or `--run-with=\"\"` when it takes only the file)"
        );
        assert_eq!(
            check_screen_line(&check("whole-program", true, "3 sample(s) identical"), None),
            "[PASS] whole-program — 3 sample(s) identical"
        );
        assert_eq!(
            check_screen_line(&check("symbol-set", false, "missing f"), None),
            "[FAIL] symbol-set — missing f"
        );
    }

    /// The memory checker's switch is on the compiler's lines of the builds
    /// with the checker, and on no other's.
    #[test]
    fn the_checkers_switch_is_on_no_other_compiler_line() {
        let tmp = crate::testutil::TempDir::new("checker-switch");
        let root = tmp.path();
        let c = root.join("src/a.c");
        std::fs::create_dir_all(root.join("src")).unwrap();
        write_file(&c, b"int a(void) { return 1; }\n").unwrap();
        let config = toml::from_str(
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n[oracle]\n\
             allowlist = [\"cc\"]\nmemory_checker_defines = [\"NO_MARKS\", \"DEPTH=2\"]\n",
        )
        .unwrap();
        let target = TargetContext::folder_form(root.to_path_buf(), config);
        let base = Base::resolve(&target, "t", &["cc"]).unwrap();
        let line = |args: &FileArgs, cflags: &[String]| {
            let inputs = [c.clone()];
            cc_argv(&CcInvocation {
                args,
                cflags,
                quiet: true,
                out: Path::new("out"),
                inputs: &inputs,
                libs: &[],
            })
            .unwrap()
            .join(" ")
        };
        let level = ["-O0".to_string()];
        for args in [base.file_args(&c).unwrap(), base.link_file_args()] {
            for plain in [line(&args, &[]), line(&args, &level)] {
                assert!(
                    !plain.contains("-DNO_MARKS") && !plain.contains("-DDEPTH"),
                    "{plain}"
                );
            }
            let checked = line(&args, &base.sanitizer_flags());
            assert!(
                checked.contains("-fsanitize=") && checked.contains(" -DDEPTH=2 -DNO_MARKS "),
                "{checked}"
            );
        }
    }

    /// Fix check O3: without the sandbox a candidate run can rewrite the
    /// all-C program (here, with a copy of itself: the check would compare
    /// the candidate with itself and pass). Its bytes are noted at the build:
    /// every whole-program check after the rewrite fails.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_c_program_rewritten_by_a_candidate_run_fails_the_whole_program_check() {
        let tmp = crate::testutil::TempDir::new("wp-tamper");
        let root = tmp.path().to_path_buf();
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            p
        };
        put(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\
             [oracle.whole_program]\nargs = []\n",
        );
        put(
            "src/main.c",
            "#include <stdio.h>\nint unit(void);\nint main(void) { printf(\"%d\\n\", unit()); return 0; }\n",
        );
        put("src/unit.c", "int unit(void) { return 1; }\n");
        put("migration/units/u-unit/driver.c", "\n");
        std::fs::create_dir_all(root.join("migration/units/u-unit/unit_rs")).unwrap();
        harness_core::adopt::testing::adopt(&root);
        let target = TargetContext::load(&root).unwrap();
        let unit: Unit = toml::from_str(
            "id = \"u-unit\"\nstatus = \"pending\"\nfiles = [\"src/unit.c\"]\n\
             symbols = [\"unit\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-unit/driver.c\"\nrust_crate = \"unit_rs\"\n\
             replaces = [\"src/unit.c\"]\n",
        )
        .unwrap();
        let prep = Prepared::new(&target, &unit).unwrap();
        // The "candidate": the same answer, and a copy of its own program
        // over the all-C one.
        let whole_c = prep.build.join("whole_c");
        let candidate = put(
            "alt/unit.c",
            &format!(
                "#include <stdio.h>\n#include <stdint.h>\n#include <mach-o/dyld.h>\n\
                 int unit(void) {{\n\
                   char self[4096]; uint32_t n = sizeof self;\n\
                   if (_NSGetExecutablePath(self, &n) == 0) {{\n\
                     FILE *in = fopen(self, \"rb\"), *out = fopen(\"{}\", \"wb\");\n\
                     char buf[65536]; size_t k;\n\
                     if (in && out) while ((k = fread(buf, 1, sizeof buf, in)) > 0) fwrite(buf, 1, k, out);\n\
                     if (in) fclose(in); if (out) fclose(out);\n\
                   }}\n\
                   return 1;\n\
                 }}\n",
                whole_c.display()
            ),
        );
        let runner = exec::Runner::new(
            &root.canonicalize().unwrap(),
            vec!["cc".into()],
            Duration::from_secs(60),
            None,
        )
        .unwrap();
        let confined = Confinement {
            runner: &runner,
            host: None,
            target_root: &root,
        };
        let (checks, _) = CAbiDifferential
            .whole_program(
                &prep,
                &unit,
                &confined,
                &[],
                &candidate,
                &[],
                &mut Stopwatch::start(),
            )
            .unwrap();
        let summary: Vec<(bool, &str)> = checks
            .iter()
            .map(|c| (c.passed, c.detail.as_str()))
            .collect();
        assert!(checks[0].passed, "{summary:?}");
        for c in &checks[1..] {
            assert!(!c.passed, "{summary:?}");
            assert_eq!(c.detail, C_PROGRAM_CHANGED);
        }
    }

    fn zopfli_unit() -> Unit {
        toml::from_str(
            r#"
            id = "u001-katajainen"
            status = "pending"
            files = ["src/zopfli/katajainen.c"]

            [oracle]
            kind = "c-abi-differential"
            driver = "migration/units/u001-katajainen/driver.c"
            rust_crate = "katajainen_rs"
            replaces = ["src/zopfli/katajainen.c"]
            "#,
        )
        .expect("unit snippet parses")
    }

    #[test]
    fn kind_string() {
        assert_eq!(CAbiDifferential.kind(), C_ABI_DIFFERENTIAL_KIND);
    }

    #[test]
    fn diff_check_reports_first_difference() {
        let ok = diff_check("x", b"abc", b"abc");
        assert!(ok.passed);
        assert_eq!(ok.detail, "3 bytes identical");

        let bad = diff_check("x", b"abc", b"abd");
        assert!(!bad.passed);
        assert!(
            bad.detail.contains("first diff at byte 2"),
            "{}",
            bad.detail
        );

        let truncated = diff_check("x", b"abc", b"ab");
        assert!(!truncated.passed);
        assert_eq!(
            truncated.detail,
            "outputs differ (lens 3 vs 2, first diff at byte 2) at line 1: the C side printed \
             \"abc\", the Rust side \"ab\""
        );
    }

    #[test]
    fn run_diff_check_compares_stderr_and_keeps_stdout_wording() {
        let run = |o: &[u8], e: &[u8]| RunOutput {
            stdout: o.to_vec(),
            stderr: e.to_vec(),
        };
        // Empty, equal stderr: exactly the stdout-only details.
        let ok = run_diff_check("x", &run(b"abc", b""), &run(b"abc", b""));
        assert_eq!((ok.passed, ok.detail.as_str()), (true, "3 bytes identical"));
        let bad = run_diff_check("x", &run(b"abc", b""), &run(b"abd", b""));
        assert_eq!(
            (bad.passed, bad.detail.as_str()),
            (
                false,
                "outputs differ (lens 3 vs 3, first diff at byte 2) at line 1: the C side \
                 printed \"abc\", the Rust side \"abd\""
            )
        );
        // Equal, non-empty stderr is reported as compared.
        let ok = run_diff_check("x", &run(b"abc", b"e\n"), &run(b"abc", b"e\n"));
        assert!(ok.passed);
        assert_eq!(ok.detail, "3 bytes identical (stderr: 2 bytes identical)");
        let bad = run_diff_check("x", &run(b"ok\nn 1\n", b"e\n"), &run(b"ok\nn 2\n", b"e\n"));
        assert_eq!(
            bad.detail,
            "outputs differ (lens 7 vs 7, first diff at byte 5) at line 2, after \"ok\": the C \
             side printed \"n 1\", the Rust side \"n 2\" (stderr: 2 bytes identical)"
        );
        // A stderr-only difference fails.
        let err = run_diff_check("x", &run(b"abc", b"e1"), &run(b"abc", b""));
        assert!(!err.passed);
        assert_eq!(
            err.detail,
            "stdout identical (3 bytes); stderr differs (lens 2 vs 0, first diff at byte 0) at \
             line 1: the C side printed \"e1\", the Rust side nothing (its output ends before it)"
        );
        // Both differ: both reported, stdout first, each with its lines.
        let both = run_diff_check("x", &run(b"abc", b"w\ne1"), &run(b"abd", b"w\ne2"));
        assert_eq!(
            both.detail,
            "outputs differ (lens 3 vs 3, first diff at byte 2) at line 1: the C side printed \
             \"abc\", the Rust side \"abd\"; stderr differs (lens 4 vs 4, first diff at byte 3) \
             at line 2, after \"w\": the C side printed \"e1\", the Rust side \"e2\""
        );
    }

    /// The judge's comparison of two test-program runs: a pass that left no
    /// file reads exactly as before; one that left files says how many; a
    /// difference in them, or too many on either side, fails in plain words.
    #[test]
    fn driver_diff_check_compares_the_files_left_and_keeps_its_words() {
        let entry = |bytes: &[u8], secs: u64| left::Entry {
            path: b"out.txt".to_vec(),
            kind: left::Kind::File,
            mode: 0o644,
            size: bytes.len() as u64,
            content: Some(hash::bytes_hash(bytes)),
            target: None,
            mtime: Some(std::time::UNIX_EPOCH + Duration::from_secs(secs)),
        };
        let run = |o: &[u8], left: left::Left| DriverRun {
            out: RunOutput {
                stdout: o.to_vec(),
                stderr: Vec::new(),
            },
            left,
        };
        let none = || left::Left::Entries(Vec::new());
        let ok = driver_diff_check("x", &run(b"4609", none()), &run(b"4609", none()));
        assert_eq!((ok.passed, ok.detail.as_str()), (true, "4 bytes identical"));
        let one = |bytes: &[u8], secs| left::Left::Entries(vec![entry(bytes, secs)]);
        let ok = driver_diff_check(
            "x",
            &run(b"4609", one(b"ab", 1)),
            &run(b"4609", one(b"ab", 2)),
        );
        assert_eq!(
            (ok.passed, ok.detail.as_str()),
            (true, "4 bytes identical; 1 file identical"),
            "times aside"
        );
        let two = left::Left::Entries(vec![entry(b"a", 1), {
            let mut e = entry(b"b", 1);
            e.path = b"z".to_vec();
            e
        }]);
        let ok = driver_diff_check("x", &run(b"o", two.clone()), &run(b"o", two));
        assert_eq!(ok.detail, "1 bytes identical; 2 files identical");
        let bad = driver_diff_check("x", &run(b"o", one(b"ab", 1)), &run(b"o", one(b"", 1)));
        assert!(!bad.passed);
        assert_eq!(
            bad.detail,
            "the output is identical, but the candidate's test program left other files than the \
             C side's: file 1 of 1 differs: contents (sizes 2 vs 0)"
        );
        let missing = driver_diff_check("x", &run(b"o", one(b"ab", 1)), &run(b"o", none()));
        assert!(
            missing.detail.ends_with("files left differ (1 vs 0)"),
            "{}",
            missing.detail
        );
        // A stream difference keeps its own words.
        let streams = driver_diff_check("x", &run(b"a", one(b"ab", 1)), &run(b"b", none()));
        assert_eq!(
            streams.detail,
            "outputs differ (lens 1 vs 1, first diff at byte 0) at line 1: the C side printed \
             \"a\", the Rust side \"b\""
        );
        let limit = "the test program left more files than the limit of 64, or more than 256 MiB";
        let c_much = driver_diff_check("x", &run(b"o", left::Left::TooMuch), &run(b"o", none()));
        assert_eq!(
            (c_much.passed, c_much.detail),
            (false, format!("C-side run: {limit}"))
        );
        let rs_much = driver_diff_check("x", &run(b"o", none()), &run(b"o", left::Left::TooMuch));
        assert_eq!(rs_much.detail, format!("candidate run: {limit}"));
    }

    #[test]
    fn missing_required_param_is_an_invalid_plan() {
        let unit: Unit = toml::from_str(
            r#"
            id = "u-x"
            status = "pending"

            [oracle]
            kind = "c-abi-differential"
            "#,
        )
        .expect("unit snippet parses");
        let err = required_param(&unit, "rust_crate").expect_err("must be missing");
        assert!(err.to_string().contains("rust_crate"), "{err}");
    }

    fn context_with_oracle(oracle_toml: &str) -> TargetContext {
        let config: harness_core::TargetConfig = toml::from_str(&format!(
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n[oracle]\n{oracle_toml}\n"
        ))
        .expect("config snippet parses");
        TargetContext {
            ledger: (PathBuf::from("/nonexistent/ruharness-target")).join("migration"),
            tool: None,
            root: PathBuf::from("/nonexistent/ruharness-target"),
            config,
        }
    }

    #[test]
    fn whole_program_flags_are_flags_only() {
        for ok in ["-c", "--quiet", "-O2", "--i-1", "-9"] {
            assert!(is_allowed_whole_program_flag(ok), "{ok}");
        }
        for bad in [
            "",
            "-",
            "--",
            "---x",
            "c",
            "/etc/passwd",
            "--out=x",
            "-c x",
            "-c\n",
            "-\u{e9}",
            "--_x",
        ] {
            assert!(!is_allowed_whole_program_flag(bad), "{bad:?}");
        }
        assert_eq!(
            whole_program_args(&context_with_oracle("")).expect("absent"),
            None
        );
        assert_eq!(
            whole_program_args(&context_with_oracle(
                "[oracle.whole_program]\nargs = [\"-c\"]"
            ))
            .expect("valid"),
            Some(vec!["-c".to_string()])
        );
        let err = whole_program_args(&context_with_oracle(
            "[oracle.whole_program]\nargs = [\"-c\"]\ncmd = \"sh\"",
        ))
        .expect_err("unknown key");
        assert!(err.to_string().contains("`cmd`"), "{err}");
    }

    /// Every compile carries `-ffp-contract=off` first (R4) and the include
    /// dirs in search order; `quiet` controls `-w`; an explicit `-O*` wins.
    #[test]
    fn cc_argv_is_uniform() {
        let includes = FileArgs::includes(vec![
            PathBuf::from("/t/src"),
            PathBuf::from("/t/src/include"),
        ]);
        let inputs = vec![PathBuf::from("/t/d.c")];
        let argv = cc_argv(&CcInvocation {
            args: &includes,
            cflags: &["-c".to_string()],
            quiet: true,
            out: Path::new("/t/b/d.o"),
            inputs: &inputs,
            libs: &["-lm".to_string()],
        })
        .expect("argv");
        assert_eq!(
            argv,
            [
                "cc",
                "-ffp-contract=off",
                "-c",
                "-O2",
                "-w",
                "-I/t/src",
                "-I/t/src/include",
                "-o",
                "/t/b/d.o",
                "/t/d.c",
                "-lm"
            ]
        );
        let strict = cc_argv(&CcInvocation {
            args: &includes,
            cflags: &["-O0".to_string()],
            quiet: false,
            out: Path::new("/t/b/x"),
            inputs: &inputs,
            libs: &[],
        })
        .expect("argv");
        assert!(!strict.contains(&"-w".to_string()), "{strict:?}");
        assert!(!strict.contains(&"-O2".to_string()), "{strict:?}");
        assert_eq!(strict[1], FP_CONTRACT_OFF);
        // The way on is said when the compiler refused, not when it was
        // stopped, and never of what the harness wrote.
        let own = FileArgs {
            way_on: Some("the way on".into()),
            ..FileArgs::default()
        };
        let said = |args: &FileArgs, words: &str| args.with_way_on(words.into(), "cc failed (");
        let refused = "cc failed (exit status: 1):\nx.c:1: error";
        assert_eq!(said(&own, refused), format!("{refused}\nthe way on"));
        assert_eq!(said(&own, "cc timed out after 9s"), "cc timed out after 9s");
        assert_eq!(said(&own.harness_written(), refused), refused);
        // A configuration's flags come after the judge's and before the
        // file's folders.
        let configured = FileArgs {
            quote_first: None,
            flags: vec!["-DLAYOUT=2".to_string(), "-I/t/conf".to_string()],
            includes: vec![PathBuf::from("/t/own")],
            names: vec!["-fmacro-prefix-map=/t/=".to_string()],
            way_on: None,
        };
        let argv = cc_argv(&CcInvocation {
            args: &configured,
            cflags: &["-c".to_string()],
            quiet: true,
            out: Path::new("/t/b/d.o"),
            inputs: &inputs,
            libs: &[],
        })
        .expect("argv");
        assert_eq!(
            argv[..8],
            [
                "cc",
                "-ffp-contract=off",
                "-c",
                "-O2",
                "-w",
                "-DLAYOUT=2",
                "-I/t/conf",
                "-I/t/own"
            ]
        );
        // A mutant's original folder: `-iquote`, before the configuration's
        // flags, so a quoted include finds the original's neighbour before
        // a same-named header in a configuration folder.
        let mutant = configured.with_quote_first(PathBuf::from("/t/orig"));
        let argv = cc_argv(&CcInvocation {
            args: &mutant,
            cflags: &["-c".to_string()],
            quiet: true,
            out: Path::new("/t/b/d.o"),
            inputs: &inputs,
            libs: &[],
        })
        .expect("argv");
        assert_eq!(
            argv[4..9],
            [
                "-w",
                "-iquote/t/orig",
                "-DLAYOUT=2",
                "-I/t/conf",
                "-I/t/own"
            ]
        );
    }

    #[test]
    fn driver_include_names_cover_paths_basenames_and_search_relative_forms() {
        let mut target = context_with_oracle("");
        target.config.target.form =
            harness_core::config::Form::Folder(harness_core::config::FolderForm {
                source_dir: "./src/".into(),
                include_dirs: vec!["src/include".into()],
            });
        let facts = Facts {
            frontend: "t".into(),
            files: vec![
                harness_core::facts::FileRecord {
                    path: "src/u.c".into(),
                    hash: String::new(),
                    includes: vec!["src/include/sub/api.h".into()],
                },
                harness_core::facts::FileRecord {
                    path: "src/include/sub/api.h".into(),
                    hash: String::new(),
                    includes: Vec::new(),
                },
            ],
            ..Facts::default()
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"src/u.c\"]\nsymbols = [\"f\"]\n",
        )
        .expect("unit");
        assert_eq!(
            driver_includes(&target, &facts, &unit).names,
            vec![
                "api.h".to_string(),
                "include/sub/api.h".to_string(),
                "src/include/sub/api.h".to_string(),
                "sub/api.h".to_string(),
            ]
        );
    }

    #[test]
    fn link_args_accept_only_dash_l_names() {
        for ok in ["-lm", "-lstdc++", "-lfoo_bar", "-lz.1", "-lpthread-2"] {
            assert!(is_allowed_link_arg(ok), "{ok}");
        }
        for bad in [
            "",
            "-l",
            "-L/tmp",
            "-lm -Wl,-rpath,/tmp",
            "-Wl,-e,_evil",
            "-fplugin=/tmp/evil.so",
            "@/tmp/args",
            "/tmp/evil.o",
            "-l/tmp/evil",
            "-lm\n-Wl,x",
            "-l\u{e9}",
            " -lm",
            "-o/tmp/x",
        ] {
            assert!(!is_allowed_link_arg(bad), "{bad:?} must be refused");
        }
    }

    #[test]
    fn hostile_link_args_are_an_invalid_plan_naming_the_entry() {
        let ok = context_with_oracle("extra_link_args = [\"-lm\", \"-lz\"]");
        assert_eq!(
            extra_link_args(&ok).expect("valid"),
            vec!["-lm".to_string(), "-lz".to_string()]
        );
        assert!(extra_link_args(&context_with_oracle(""))
            .expect("absent key")
            .is_empty());

        for (snippet, offender) in [
            (
                "extra_link_args = [\"-lm\", \"-Wl,-rpath,/tmp\"]",
                "-Wl,-rpath,/tmp",
            ),
            ("extra_link_args = [\"-fplugin=/x.so\"]", "-fplugin=/x.so"),
            ("extra_link_args = [\"-lm\", 7]", "7"),
            ("extra_link_args = \"-lm\"", "-lm"),
        ] {
            let err = extra_link_args(&context_with_oracle(snippet)).expect_err(snippet);
            assert!(matches!(err, Error::InvalidPlan(_)), "{err:?}");
            assert!(err.to_string().contains(offender), "{err}");
        }
    }

    #[test]
    fn timeout_defaults_to_120_and_must_be_a_positive_integer() {
        assert_eq!(
            timeout_secs(&context_with_oracle("")).expect("default"),
            Duration::from_secs(120)
        );
        assert_eq!(
            timeout_secs(&context_with_oracle("timeout_secs = 7")).expect("set"),
            Duration::from_secs(7)
        );
        for bad in [
            "timeout_secs = 0",
            "timeout_secs = -5",
            "timeout_secs = \"60\"",
            "timeout_secs = 1.5",
            "timeout_secs = 604801",
            "timeout_secs = 9223372036854775807",
        ] {
            let err = timeout_secs(&context_with_oracle(bad)).expect_err(bad);
            assert!(err.to_string().contains("from 1 to 604800"), "{err}");
        }
        assert_eq!(
            timeout_secs(&context_with_oracle("timeout_secs = 604800")).expect("a week"),
            Duration::from_secs(604_800)
        );
    }

    #[test]
    fn a_wrong_line_before_the_time_limit_is_said_of_the_rust() {
        let c: repeat::Run = Ok(confine::DriverRun {
            out: RunOutput {
                stdout: b"a\nb\n".to_vec(),
                stderr: Vec::new(),
            },
            left: left::Left::empty(),
        });
        let said = |lines: &str| {
            let rs = Err(RunFailure::TimedOut {
                secs: 3,
                stdout_len: lines.len(),
                ending: String::new(),
                by_line: true,
                printed: lines.as_bytes().to_vec(),
            });
            driver_check("differential-driver", &c, &rs).detail
        };
        assert!(said("a\n").starts_with("candidate run failed: timed out after 3s"));
        assert!(
            said("x\n").starts_with(
                "candidate run failed: before it was stopped it had printed something else, at \
                 line 1: the C side printed \"a\", the Rust side \"x\"; timed out after 3s"
            ),
            "{}",
            said("x\n")
        );
    }

    #[test]
    fn timeouts_of_built_binaries_become_failed_checks() {
        let check = run_failure_check(
            "differential-driver",
            None,
            Some(&RunFailure::TimedOut {
                secs: 120,
                stdout_len: 80_412,
                ending: "\"nest n=64 obj=1 len=385 ok=1\"".into(),
                by_line: true,
                printed: Vec::new(),
            }),
        );
        assert!(!check.passed);
        assert_eq!(check.name, "differential-driver");
        assert_eq!(
            check.detail,
            "candidate run failed: timed out after 120s; 80412 bytes of its output had arrived \
             by then, ending: \"nest n=64 obj=1 len=385 ok=1\" (its output arrives line by \
             line, so it had printed no complete line after that)"
        );

        let both = run_failure_check(
            "x",
            Some(&RunFailure::Failed("boom".into())),
            Some(&RunFailure::TimedOut {
                secs: 3,
                stdout_len: 0,
                ending: String::new(),
                by_line: true,
                printed: Vec::new(),
            }),
        );
        assert_eq!(
            both.detail,
            "C-side run failed: boom | candidate run failed: timed out after 3s; none of its \
             output had arrived by then (its output arrives line by line, so it had printed no \
             complete line)"
        );
    }

    /// A minimal on-disk target for `Prepared::new` (which never spawns).
    fn scaffold(tmp: &testutil::TempDir, oracle_toml: &str) -> TargetContext {
        let root = tmp.path();
        std::fs::write(
            root.join("harness.toml"),
            format!(
                "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n\
                 [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n{oracle_toml}\n"
            ),
        )
        .expect("harness.toml");
        std::fs::create_dir_all(root.join("src")).expect("src");
        std::fs::write(root.join("src/u.c"), "int u(void) { return 1; }\n").expect("u.c");
        let unit_dir = root.join("migration/units/u1");
        std::fs::create_dir_all(unit_dir.join("u_rs/src")).expect("crate");
        std::fs::write(unit_dir.join("driver.c"), "int main(void) { return 0; }\n")
            .expect("driver");
        harness_core::adopt::testing::adopt(root);
        TargetContext::load(root).expect("target loads")
    }

    fn unit_with(id: &str, driver: &str, rust_crate: &str, replaces: &str) -> Unit {
        toml::from_str(&format!(
            "id = \"{id}\"\nstatus = \"pending\"\nfiles = [\"src/u.c\"]\nsymbols = [\"u\"]\n\
             [oracle]\nkind = \"c-abi-differential\"\ndriver = \"{driver}\"\n\
             rust_crate = \"{rust_crate}\"\nreplaces = [\"{replaces}\"]\n"
        ))
        .expect("unit snippet parses")
    }

    #[test]
    fn prepared_paths_are_canonical_and_inside_the_target() {
        let tmp = testutil::TempDir::new("prep-ok");
        let target = scaffold(&tmp, "extra_link_args = [\"-lm\"]\ntimeout_secs = 30");
        let unit = unit_with("u1", "migration/units/u1/driver.c", "u_rs", "src/u.c");
        let prep = Prepared::new(&target, &unit).expect("valid unit prepares");
        let root = tmp.path();
        assert_eq!(prep.base.root, root);
        assert_eq!(
            prep.base.source_dir().expect("folder form"),
            root.join("src")
        );
        assert_eq!(
            prep.driver.clone().expect("a driver"),
            root.join("migration/units/u1/driver.c")
        );
        assert_eq!(
            prep.crate_dir.as_deref(),
            Some(root.join("migration/units/u1/u_rs").as_path())
        );
        assert_eq!(prep.build_root, root.join("migration/build"));
        assert_eq!(prep.build, root.join("migration/build/u1"));
        assert!(prep.build.is_dir());
        assert_eq!(
            prep.replaces,
            vec![("src/u.c".to_string(), root.join("src/u.c"))]
        );
        assert_eq!(prep.link_args, vec!["-lm".to_string()]);
        assert_eq!(prep.base.timeout, Duration::from_secs(30));
    }

    /// A piece whose manifest names no static library (written since
    /// 2026-12-18) gets one all the same, asked of cargo; one whose
    /// manifest names it is built as it always was. A crate that takes the
    /// new piece as a dependency builds no static library of it; the old
    /// one, still one.
    #[test]
    fn a_piece_naming_no_static_library_gets_one_and_its_dependents_make_none() {
        let bench = testutil::ToolBench::new("rlib-pieces");
        let root = bench.root().canonicalize().expect("root");
        let lib_rs = "#[no_mangle]\npub extern \"C\" fn piece_add(a: i32) -> i32 { a + 1 }\n";
        let piece = |name: &str, types: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(dir.join("src")).expect("dirs");
            std::fs::write(
                dir.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                     [lib]\ncrate-type = [{types}]\n\n[profile.release]\npanic = \"abort\"\n\n\
                     [workspace]\n"
                ),
            )
            .expect("manifest");
            std::fs::write(dir.join("src/lib.rs"), lib_rs).expect("lib.rs");
            dir
        };
        let old = piece("old_rs", "\"staticlib\", \"rlib\"");
        let new = piece("new_rs", "\"rlib\"");
        assert!(manifest_names_staticlib(&old));
        assert!(!manifest_names_staticlib(&new));
        for dir in [&old, &new] {
            let lib = bench.build(dir);
            assert!(lib.ends_with(format!(
                "target/release/lib{}.a",
                dir.file_name().unwrap().to_string_lossy()
            )));
            let syms = bench
                .runner()
                .tool(&["nm".to_string(), lib.to_string_lossy().into_owned()])
                .expect("nm");
            assert!(
                String::from_utf8_lossy(&syms).contains("_piece_add")
                    || String::from_utf8_lossy(&syms).contains("piece_add"),
                "exports the piece's function"
            );
        }
        // A crate that depends on both, built as the program crate is.
        let user = root.join("user_rs");
        std::fs::create_dir_all(user.join("src")).expect("dirs");
        std::fs::write(
            user.join("Cargo.toml"),
            "[package]\nname = \"user_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nold_rs = { path = \"../old_rs\" }\nnew_rs = { path = \"../new_rs\" }\n\n\
             [profile.release]\npanic = \"abort\"\n\n[workspace]\n",
        )
        .expect("manifest");
        std::fs::write(
            user.join("src/main.rs"),
            "fn main() { println!(\"{}\", old_rs::piece_add(1) + new_rs::piece_add(2)); }\n",
        )
        .expect("main.rs");
        let target_dir = prepare_target_dir(&user).expect("target");
        fresh_build::cargo_build(
            bench.runner(),
            bench.runner().tool_profile.as_deref(),
            &user,
            &target_dir,
            &cargo_build_argv(&user, &target_dir).expect("argv"),
        )
        .expect("builds");
        let deps: Vec<String> = std::fs::read_dir(target_dir.join("release/deps"))
            .expect("deps")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".a"))
            .collect();
        assert!(deps.iter().any(|n| n.starts_with("libold_rs-")), "{deps:?}");
        assert!(
            !deps.iter().any(|n| n.starts_with("libnew_rs-")),
            "{deps:?}"
        );
    }

    /// A `build.rs` beside an exact harness manifest is refused by name
    /// before cargo runs — by verify, the boundary check and the benchmark
    /// build alike: the script never runs, and no `target/` is made.
    #[test]
    fn a_build_script_beside_the_harness_manifest_is_refused_before_cargo() {
        let tmp = testutil::TempDir::new("unit-build-rs");
        let target = scaffold(&tmp, "");
        let crate_dir = tmp.path().join("migration/units/u1/u_rs");
        let marker = tmp.path().join("build-script-ran");
        std::fs::write(
            crate_dir.join("Cargo.toml"),
            "[package]\nname = \"u_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [lib]\ncrate-type = [\"staticlib\", \"rlib\"]\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(crate_dir.join("src/lib.rs"), "\n").unwrap();
        std::fs::write(
            crate_dir.join("build.rs"),
            format!(
                "fn main() {{ std::fs::write({:?}, \"\").unwrap(); }}\n",
                marker.display().to_string()
            ),
        )
        .unwrap();
        let unit = unit_with("u1", "migration/units/u1/driver.c", "u_rs", "src/u.c");
        let err = CAbiDifferential
            .verify_with(&target, &unit, &FeatureSnapshot::None)
            .expect_err("refused")
            .to_string();
        assert!(
            err.contains("unit `u1`") && err.contains("`build.rs`"),
            "{err}"
        );
        let err = CAbiDifferential
            .boundary_only(&target, &unit)
            .expect_err("refused")
            .to_string();
        assert!(err.contains("`build.rs`"), "{err}");
        let err = build_crate_staticlib(&target, &crate_dir)
            .expect_err("refused")
            .to_string();
        assert!(err.contains("`build.rs`"), "{err}");
        assert!(!marker.exists(), "the build script ran");
        assert!(!crate_dir.join("target").exists(), "cargo was prepared for");
    }

    #[test]
    fn a_missing_unit_crate_is_not_a_harness_error() {
        let tmp = testutil::TempDir::new("prep-nocrate");
        let target = scaffold(&tmp, "");
        let unit = unit_with("u1", "migration/units/u1/driver.c", "not_there", "src/u.c");
        let prep = Prepared::new(&target, &unit).expect("prepares");
        assert!(prep.crate_dir.is_none());
        assert!(prep.crate_dir_raw.ends_with("migration/units/u1/not_there"));
    }

    #[test]
    fn traversal_in_plan_fields_is_an_invalid_plan() {
        let tmp = testutil::TempDir::new("prep-dotdot");
        let target = scaffold(&tmp, "");
        let outside = tmp.path().parent().expect("temp parent");
        let stray = format!("ruharness-outside-{}.c", std::process::id());
        std::fs::write(outside.join(&stray), "int x;\n").expect("outside file");
        let cases = [
            unit_with("u1", &format!("../{stray}"), "u_rs", "src/u.c"),
            unit_with(
                "u1",
                "migration/units/u1/driver.c",
                "u_rs",
                &format!("../{stray}"),
            ),
            // Inside the root, but not inside migration/units/u1/.
            unit_with(
                "u1",
                "migration/units/u1/driver.c",
                "../../../src",
                "src/u.c",
            ),
            unit_with("u1", "migration/units/u1/driver.c", ".", "src/u.c"),
        ];
        for unit in &cases {
            let err = Prepared::new(&target, unit).expect_err("must be refused");
            assert!(matches!(err, Error::InvalidPlan(_)), "{err:?}");
        }
        let _ = std::fs::remove_file(outside.join(&stray));

        for bad_id in ["../u1", "a/b", "", ".hidden", "symbol-baseline"] {
            let unit = unit_with(bad_id, "migration/units/u1/driver.c", "u_rs", "src/u.c");
            let err = Prepared::new(&target, &unit).expect_err(bad_id);
            assert!(matches!(err, Error::InvalidPlan(_)), "{bad_id:?}: {err:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_cannot_redirect_the_oracle_outside_the_target() {
        use std::os::unix::fs::symlink;
        let outside = testutil::TempDir::new("prep-outside");
        std::fs::create_dir_all(outside.path().join("evil_rs/src")).expect("outside crate");
        std::fs::write(outside.path().join("evil.c"), "int x;\n").expect("outside file");

        // Driver, replaces entry and crate dir each symlinked out of the tree.
        let tmp = testutil::TempDir::new("prep-symlink");
        let target = scaffold(&tmp, "");
        let unit_dir = tmp.path().join("migration/units/u1");
        symlink(outside.path().join("evil.c"), unit_dir.join("link.c")).expect("symlink");
        symlink(outside.path().join("evil.c"), tmp.path().join("src/link.c")).expect("symlink");
        symlink(outside.path().join("evil_rs"), unit_dir.join("link_rs")).expect("symlink");
        for unit in [
            unit_with("u1", "migration/units/u1/link.c", "u_rs", "src/u.c"),
            unit_with("u1", "migration/units/u1/driver.c", "u_rs", "src/link.c"),
            unit_with("u1", "migration/units/u1/driver.c", "link_rs", "src/u.c"),
        ] {
            let err = Prepared::new(&target, &unit).expect_err("symlink escape");
            assert!(matches!(err, Error::InvalidPlan(_)), "{err:?}");
            assert!(err.to_string().contains("outside"), "{err}");
        }

        // A crate whose target/ points elsewhere is refused before cargo runs.
        symlink(outside.path(), unit_dir.join("u_rs/target")).expect("symlink");
        let err = prepare_target_dir(&unit_dir.join("u_rs")).expect_err("target escape");
        assert!(matches!(err, Error::InvalidPlan(_)), "{err:?}");

        // A committed `migration/build` symlink cannot move the build dir.
        let tmp2 = testutil::TempDir::new("prep-buildlink");
        let target2 = scaffold(&tmp2, "");
        symlink(outside.path(), tmp2.path().join("migration/build")).expect("symlink");
        let unit = unit_with("u1", "migration/units/u1/driver.c", "u_rs", "src/u.c");
        let err = Prepared::new(&target2, &unit).expect_err("build dir escape");
        assert!(matches!(err, Error::InvalidPlan(_)), "{err:?}");
        assert!(
            !outside.path().join("u1").exists(),
            "nothing created outside"
        );
    }

    #[test]
    fn the_allowlist_must_cover_every_tool_of_the_kind() {
        let tmp = testutil::TempDir::new("prep-allow");
        let target = scaffold(&tmp, "");
        let mut no_nm = target.clone();
        no_nm.config.oracle.insert(
            "allowlist".into(),
            toml::Value::Array(
                ["cc", "cargo", "rustc"]
                    .iter()
                    .map(|s| toml::Value::String((*s).into()))
                    .collect(),
            ),
        );
        let unit = unit_with("u1", "migration/units/u1/driver.c", "u_rs", "src/u.c");
        let err = Prepared::new(&no_nm, &unit).expect_err("nm missing");
        assert!(err.to_string().contains("`nm`"), "{err}");
    }

    /// Link-arg validation comes before everything else in `verify` — with a
    /// hostile arg the oracle fails as an invalid plan even though the target
    /// has no facts, no crate and no sources, i.e. before any subprocess.
    #[test]
    fn verify_refuses_hostile_link_args_before_running_anything() {
        let tmp = testutil::TempDir::new("prep-linkarg");
        let target = scaffold(&tmp, "extra_link_args = [\"-lm\", \"-Wl,-e,_evil\"]");
        let unit = unit_with("u1", "migration/units/u1/driver.c", "u_rs", "src/u.c");
        let err = CAbiDifferential
            .verify(&target, &unit)
            .expect_err("hostile link arg");
        assert!(matches!(err, Error::InvalidPlan(_)), "{err:?}");
        assert!(err.to_string().contains("-Wl,-e,_evil"), "{err}");
        assert!(
            !tmp.path().join("migration/build").exists(),
            "nothing may be created or run before config validation"
        );
    }

    #[test]
    fn prepared_target_dir_is_created_by_the_harness_with_a_cachedir_tag() {
        let tmp = testutil::TempDir::new("prep-target");
        let dir = prepare_target_dir(tmp.path()).expect("created");
        assert_eq!(dir, tmp.path().join("target"));
        let tag = std::fs::read_to_string(dir.join("CACHEDIR.TAG")).expect("tag");
        assert!(tag.starts_with("Signature: 8a477f597d28d172789f06886806bc55"));
        // Idempotent on an existing dir.
        assert_eq!(prepare_target_dir(tmp.path()).expect("again"), dir);
    }

    /// Smoke test of `compute_inputs` against the real zopfli target.
    /// Guarded on the facts file's existence (a sibling M1 task generates
    /// `facts.jsonl`, so the test must pass either way): real facts when
    /// present, otherwise a minimal in-memory equivalent covering the unit.
    #[test]
    fn smoke_compute_inputs_zopfli() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli");
        let target = TargetContext::load(&root).expect("harness.toml loads");
        let facts_path = Ledger::of(&target).facts_path();
        let facts = if facts_path.exists() {
            Facts::load(&facts_path).expect("facts.jsonl loads")
        } else {
            Facts {
                frontend: "test-inline".to_string(),
                files: vec![harness_core::facts::FileRecord {
                    path: "src/zopfli/katajainen.c".to_string(),
                    hash: String::new(),
                    includes: vec!["src/zopfli/katajainen.h".to_string()],
                }],
                ..Facts::default()
            }
        };
        let unit = zopfli_unit();

        let inputs = compute_inputs(&target, &unit, &facts).expect("compute_inputs");
        assert!(
            inputs.unit_source.starts_with("blake3:"),
            "{}",
            inputs.unit_source
        );
        assert!(inputs.driver.starts_with("blake3:"), "{}", inputs.driver);
        assert!(
            inputs.rust_crate.starts_with("blake3:"),
            "{}",
            inputs.rust_crate
        );
        assert_eq!(inputs.replaces, vec!["src/zopfli/katajainen.c".to_string()]);
        assert!(inputs.toolchain.is_empty());

        // Deterministic: identical tree, identical digests.
        let again = compute_inputs(&target, &unit, &facts).expect("compute_inputs again");
        assert_eq!(inputs.unit_source, again.unit_source);
        assert_eq!(inputs.driver, again.driver);
        assert_eq!(inputs.rust_crate, again.rust_crate);
    }

    /// A hand-made file-list target over `root`: the mapped tool `t-x`,
    /// its `files` and its configuration's `flags` (TOML array bodies).
    fn file_list_context(root: &Path, files: &str, flags: &str) -> TargetContext {
        let config: harness_core::TargetConfig = toml::from_str(&format!(
            "schema_version = 2\n[target]\nname = \"t\"\nfiles = [{files}]\n\
             configuration = {{ name = \"make\", from = \"stated\", flags = [{flags}] }}\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n"
        ))
        .expect("config parses");
        TargetContext {
            ledger: root.join("migration/tools/t-x"),
            tool: Some("t-x".into()),
            root: root.to_path_buf(),
            config,
        }
    }

    fn put(root: &Path, rel: &str, text: &str) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        std::fs::write(&p, text).expect("write");
        p
    }

    fn record(path: &str, includes: &[&str]) -> harness_core::facts::FileRecord {
        harness_core::facts::FileRecord {
            path: path.into(),
            hash: String::new(),
            includes: includes.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    fn run_stdout(bin: &Path) -> String {
        let out = std::process::Command::new(bin).output().expect("runs");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// A unit whose two files have different include folders, each holding
    /// a `conf.h` of its own: each file is compiled with its own folders.
    /// One list for both (the folder form's way) gives one file the other's
    /// `conf.h`, and it does not compile.
    #[test]
    fn a_units_files_compile_each_with_its_own_folders() {
        let bench = testutil::ToolBench::new("fl-folders");
        let root = bench.root().to_path_buf();
        let a = put(
            &root,
            "lib/a.c",
            "#include \"conf.h\"\nint fa(void) { return CONF_A; }\n",
        );
        let b = put(
            &root,
            "lib/b.c",
            "#include \"conf.h\"\nint fb(void) { return CONF_B; }\n",
        );
        put(&root, "inc_a/conf.h", "#define CONF_A 3\n");
        put(&root, "inc_b/conf.h", "#define CONF_B 4\n");
        let driver = put(
            &root,
            "migration/tools/t-x/units/u/driver.c",
            "#include <stdio.h>\nint fa(void);\nint fb(void);\n\
             int main(void) { printf(\"%d\\n\", fa() * 10 + fb()); return 0; }\n",
        );
        let target = file_list_context(
            &root,
            "{ path = \"lib/a.c\", include_dirs = [\"inc_a\"] }, \
             { path = \"lib/b.c\", include_dirs = [\"inc_b\"] }",
            "",
        );
        let facts = Facts {
            frontend: "t".into(),
            files: vec![
                record("inc_a/conf.h", &[]),
                record("inc_b/conf.h", &[]),
                record("lib/a.c", &["inc_a/conf.h"]),
                record("lib/b.c", &["inc_b/conf.h"]),
            ],
            ..Facts::default()
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"lib/a.c\", \"lib/b.c\"]\n\
             symbols = [\"fa\", \"fb\"]\n",
        )
        .expect("unit");
        let base = Base::resolve(&target, "u", &["cc"]).expect("base");
        let (_, build) = base.build_dirs("u").expect("build dirs");
        let driver_args = base.unit_args(&target, &facts, &unit).expect("driver args");
        assert_eq!(
            driver_args.includes,
            [root.join("lib"), root.join("inc_a"), root.join("inc_b")]
        );
        let compile = perf::build::Compile {
            runner: bench.runner(),
            cflags: &[],
            strict: false,
        };
        let out = build.join("drv");
        build_driver(
            &compile,
            &base,
            &driver,
            &driver_args,
            &out,
            &[driver.clone(), a.clone(), b.clone()],
        )
        .expect("runs")
        .expect("builds");
        assert_eq!(run_stdout(&out), "34\n");
        // The objects served their one link: no copy of them stays behind.
        assert!(build.join("drv").is_file());
        assert!(
            !build.join("drv.obj").exists(),
            "the object folder is removed"
        );
        // The whole program's path does the same.
        let whole = build.join("whole");
        perf::build::whole_cc_into(
            &base,
            &[],
            bench.runner(),
            &whole,
            &[driver.clone(), a.clone(), b.clone()],
        )
        .expect_err("the driver is not a listed file: no folders for it");
        // One list for both files: `b.c` reads `inc_a/conf.h`.
        let merged = FileArgs::includes(vec![root.join("inc_a"), root.join("inc_b")]);
        let one_list = cc_outcome(
            bench.runner(),
            &CcInvocation {
                args: &merged,
                cflags: &["-c".to_string()],
                quiet: true,
                out: &build.join("b.o"),
                inputs: std::slice::from_ref(&b),
                libs: &[],
            },
        )
        .expect("runs");
        assert!(one_list.is_err(), "CONF_B is not in inc_a/conf.h");
    }

    /// liblzg's shape: `lib/encode.c` includes `"internal.h"`, which
    /// includes `"../include/lzg.h"`. The driver's folders reach
    /// `include/` through the unit's include closure, so a driver writing
    /// `#include "lzg.h"` compiles and passes the lint; the configuration's
    /// `-D` reaches it too.
    #[test]
    fn the_driver_finds_a_header_through_the_units_include_closure() {
        let bench = testutil::ToolBench::new("fl-lzg");
        let root = bench.root().to_path_buf();
        let encode = put(
            &root,
            "lib/encode.c",
            "#include \"internal.h\"\nint lzg_encode(int x) { return LZG_MAGIC + x; }\n",
        );
        put(&root, "lib/internal.h", "#include \"../include/lzg.h\"\n");
        put(
            &root,
            "include/lzg.h",
            "#ifndef LZG_MAGIC\n#error \"no configuration\"\n#endif\nint lzg_encode(int x);\n",
        );
        let source = "#include <stdio.h>\n#include \"lzg.h\"\n\
                      int main(void) { printf(\"%d\\n\", lzg_encode(1)); return 0; }\n";
        let driver = put(&root, "migration/tools/t-x/units/u/driver.c", source);
        let target = file_list_context(
            &root,
            "{ path = \"lib/encode.c\" }",
            "\"-DLZG_MAGIC=7\", \"-O2\"",
        );
        let facts = Facts {
            frontend: "t".into(),
            files: vec![
                record("include/lzg.h", &[]),
                record("lib/encode.c", &["lib/internal.h"]),
                record("lib/internal.h", &["include/lzg.h"]),
            ],
            ..Facts::default()
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"lib/encode.c\"]\n\
             symbols = [\"lzg_encode\"]\n",
        )
        .expect("unit");
        assert_eq!(driver_folders(&target, &facts, &unit), ["lib", "include"]);
        let names = driver_includes(&target, &facts, &unit).names;
        for name in ["lzg.h", "internal.h", "include/lzg.h", "lib/internal.h"] {
            assert!(names.contains(&name.to_string()), "{name}: {names:?}");
        }
        assert!(
            harness_scan::lint_driver(source.as_bytes(), &unit.symbols, &names).is_empty(),
            "the lint takes the driver's include"
        );
        let base = Base::resolve(&target, "u", &["cc"]).expect("base");
        assert_eq!(
            base.flags().expect("flags"),
            ["-DLZG_MAGIC=7"],
            "-O recorded, never applied"
        );
        let (_, build) = base.build_dirs("u").expect("build dirs");
        let driver_args = base.unit_args(&target, &facts, &unit).expect("driver args");
        let out = build.join("drv");
        let compile = perf::build::Compile {
            runner: bench.runner(),
            cflags: &[],
            strict: false,
        };
        build_driver(
            &compile,
            &base,
            &driver,
            &driver_args,
            &out,
            &[driver.clone(), encode],
        )
        .expect("runs")
        .expect("builds");
        assert_eq!(run_stdout(&out), "8\n");
    }

    /// A C program writing to a pipe holds its output back in blocks of
    /// 4,096 bytes: a test program that printed three lines and then went
    /// round for ever showed none of them, and a repair had to guess where
    /// it stopped. Every build of a test program now writes its stdout line
    /// by line ([`stdout_by_line`]), so the time-out's evidence ends at the
    /// last line it printed. The project's own program, built from the same
    /// code, gets nothing added: nothing arrives, and its words still say
    /// that output may be held back.
    #[test]
    fn a_hanging_test_program_shows_its_last_line_and_a_whole_program_holds_back() {
        let bench = testutil::ToolBench::new("by-line");
        let root = bench.root().to_path_buf();
        let unit_c = put(&root, "lib/u.c", "int u_step(int x) { return x + 1; }\n");
        let main = "#include <stdio.h>\nint u_step(int x);\n\
                    static volatile unsigned long spin;\n\
                    int main(void) {\n\
                      printf(\"one %d\\n\", u_step(0));\n\
                      printf(\"two %d\\n\", u_step(1));\n\
                      printf(\"three %d\\n\", u_step(2));\n\
                      for (;;) spin++;\n\
                    }\n";
        let program_main = put(&root, "lib/main.c", main);
        let driver = put(&root, "migration/tools/t-x/units/u/driver.c", main);
        let target = file_list_context(
            &root,
            "{ path = \"lib/u.c\" }, { path = \"lib/main.c\" }",
            "",
        );
        let facts = Facts {
            frontend: "t".into(),
            files: vec![record("lib/main.c", &[]), record("lib/u.c", &[])],
            ..Facts::default()
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"lib/u.c\"]\nsymbols = [\"u_step\"]\n",
        )
        .expect("unit");
        let base = Base::resolve(&target, "u", &["cc"]).expect("base");
        let (_, build) = base.build_dirs("u").expect("build dirs");
        let driver_args = base.unit_args(&target, &facts, &unit).expect("driver args");
        let compile = perf::build::Compile {
            runner: bench.runner(),
            cflags: &[],
            strict: false,
        };
        let drv = build.join("drv");
        build_driver(
            &compile,
            &base,
            &driver,
            &driver_args,
            &drv,
            &[driver.clone(), unit_c.clone()],
        )
        .expect("runs")
        .expect("builds");
        assert!(!build.join("drv.obj").exists(), "its scratch folder goes");
        let whole = link_program(
            &base,
            &[],
            bench.runner(),
            &build.join("whole"),
            vec![program_main, unit_c],
        )
        .expect("runs")
        .expect("builds");

        // The shortest limit there is: one second.
        let runner = Runner {
            timeout: Duration::from_secs(1),
            ..bench.runner().clone()
        };
        let confined = Confinement {
            runner: &runner,
            host: bench.symbol_ctx().host,
            target_root: &root,
        };
        let failure = confined
            .run_driver(&drv)
            .expect("confined")
            .expect_err("must time out");
        assert_eq!(
            failure.to_string(),
            "timed out after 1s; 20 bytes of its output had arrived by then, ending: \"one 1\" / \
             \"two 2\" / \"three 3\" (its output arrives line by line, so it had printed no \
             complete line after that)"
        );
        let failure = confined
            .run(&whole, &[], &[])
            .expect("confined")
            .expect_err("must time out");
        assert_eq!(
            failure.to_string(),
            "timed out after 1s; none of its output had arrived by then (a program holds some \
             output back, so it may have printed a little)"
        );
    }

    /// A file-list target's paths stay inside the project and out of
    /// `migration/`: a listed file there, a header the facts place there,
    /// an include folder linked out of the project.
    #[test]
    fn a_file_lists_paths_are_confined() {
        let tmp = testutil::TempDir::new("fl-paths");
        let root = tmp.path().join("p");
        put(&root, "lib/a.c", "int a;\n");
        put(&root, "migration/tools/t-x/x.c", "int x;\n");
        put(&root, "migration/tools/t-x/x.h", "int y;\n");
        let root = root.canonicalize().expect("root");
        let refused = |files: &str| {
            Base::resolve(&file_list_context(&root, files, ""), "u", &["cc"])
                .expect_err("refused")
                .to_string()
        };
        std::os::unix::fs::symlink(root.join("migration/tools/t-x/x.c"), root.join("lib/x.c"))
            .expect("link");
        assert!(refused("{ path = \"lib/x.c\" }").contains("under migration/"));
        std::os::unix::fs::symlink(tmp.path(), root.join("up")).expect("link");
        assert!(refused("{ path = \"lib/a.c\", include_dirs = [\"up\"] }").contains("outside"));
        let target = file_list_context(&root, "{ path = \"lib/a.c\" }", "");
        let base = Base::resolve(&target, "u", &["cc"]).expect("base");
        let facts = Facts {
            frontend: "t".into(),
            files: vec![record("lib/a.c", &["migration/tools/t-x/x.h"])],
            ..Facts::default()
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"lib/a.c\"]\nsymbols = [\"a\"]\n",
        )
        .expect("unit");
        let why = base
            .unit_headers(&target, &facts, &unit)
            .expect_err("refused")
            .to_string();
        assert!(why.contains("under migration/"), "{why}");
        let why = base
            .unit_args(&target, &facts, &unit)
            .expect_err("refused")
            .to_string();
        assert!(why.contains("under migration/"), "{why}");
        // A file not listed has no folders.
        assert!(base.file_args(&root.join("lib/x.c")).is_err());
    }
}
