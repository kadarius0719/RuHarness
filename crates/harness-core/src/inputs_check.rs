//! The real-inputs check (`harness inputs check`, docs/SCHEMAS.md
//! "`<ledger>/inputs-check.json`"): the all-C program and the program as it
//! stands run on many inputs, in every way the program is run, and compared.
//!
//! This module holds what needs no build and no run: which inputs are
//! taken and in what order ([`gather`]), the ways the program is run
//! ([`shapes`]), the report's schema ([`Report`]), whether a report still
//! describes the program ([`state`]), and the report's words for people
//! ([`summary_line`]). The builds and the runs are the oracle's.

use crate::beside::{self, Beside};
use crate::build_to::{as_it_stands_words, Pieces};
use crate::error::Error;
use crate::features::{Sample, Scenario, Stdin, Stdout, INPUT_ARG};
use crate::ledger::Ledger;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `schema` of the report.
pub const SCHEMA_NAME: &str = "ruharness-inputs-check";
/// The report's schema version.
pub const SCHEMA_VERSION: u64 = 1;
/// The report's file name, in the ledger folder.
pub const REPORT_FILE: &str = "inputs-check.json";
/// The person's own inputs: a folder of the ledger, never created by the
/// harness.
pub const INPUTS_DIR: &str = "inputs";
/// Most inputs one check runs.
pub const MAX_INPUTS: usize = 2_000;
/// Most ways the program is run: the whole-program check's, and one for each
/// scenario a features file may hold.
pub const MAX_SHAPES: usize = crate::features::MAX_SCENARIOS + 1;
/// Largest file taken from `<ledger>/inputs/`.
pub const MAX_LEDGER_INPUT_BYTES: u64 = 8 * 1024 * 1024;
/// Largest file taken from the project.
pub const MAX_PROJECT_INPUT_BYTES: u64 = 1024 * 1024;
/// The time limit of one run, in seconds.
pub const RUN_TIMEOUT_SECS: u64 = 10;
/// How many runs go at once.
pub const WORKERS: usize = 4;
/// How many differences the report keeps in detail.
pub const KEPT_DIFFERENCES: usize = 20;
/// Most pieces tried when naming the piece behind the first difference.
pub const MAX_NAMED_PIECES: usize = 40;
/// The `from` of the shape made of the whole-program flags.
pub const WHOLE_PROGRAM_FROM: &str = "whole-program";
/// Most files one walk looks at before it stops counting.
const WALK_MAX_FILES: usize = 100_000;
/// Largest report [`load`] reads.
const MAX_REPORT_BYTES: u64 = 16 * 1024 * 1024;
/// Most bytes of a stream shown before the first difference.
const EXCERPT_BEFORE: usize = 24;
/// Most bytes of a stream shown from the first difference on.
const EXCERPT_AFTER: usize = 40;
/// Longest input file name passed to the program as it is.
const MAX_RUN_NAME_BYTES: usize = 128;

/// Where an input comes from, and how its bytes are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A built-in sample: its bytes are generated.
    Sample(Sample),
    /// A file: read bounded, never through a link, at most `cap` bytes.
    File {
        /// Its path (under the walked folder, as given).
        path: PathBuf,
        /// Its source's size cap.
        cap: u64,
    },
}

/// One input the check runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundInput {
    /// How a person recognises it: `sample:text`, or its path under the
    /// project root (`test/spec.txt`, `migration/inputs/a.md`).
    pub shown: String,
    /// Where its bytes come from.
    pub source: Source,
    /// The file name it is copied in under, and passed to the program as.
    pub run_name: String,
}

impl FoundInput {
    /// Its bytes now, or why they cannot be read (bounded; a file is never
    /// read through a link).
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        match &self.source {
            Source::Sample(sample) => Ok(sample.bytes()),
            Source::File { path, cap } => {
                crate::ledger::read_regular(path, *cap).map_err(|e| e.to_string())
            }
        }
    }
}

/// What [`gather`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gathered {
    /// The inputs to run, in order, at most the cap.
    pub inputs: Vec<FoundInput>,
    /// How many of `inputs` are the person's own files, taken from the
    /// inputs folder beside the plan ([`own_folder`]).
    pub own: usize,
    /// Every input found that is not too large (samples included).
    pub found: usize,
    /// Found but past the cap: not run.
    pub left_out: usize,
    /// Files skipped for their size.
    pub too_large: usize,
    /// A walk stopped counting (more files than it looks at): `found` and
    /// `left_out` are then lower bounds.
    pub count_stopped: bool,
}

/// The inputs, in order, at most `cap` (itself at most [`MAX_INPUTS`]): the
/// three built-in samples; every regular file under `<ledger_dir>/inputs/`
/// (at most [`MAX_LEDGER_INPUT_BYTES`] each); every regular file under
/// `root` (at most [`MAX_PROJECT_INPUT_BYTES`] each), sorted by path, the
/// folders whose name starts with `.` and `<root>/migration/` left out.
/// Links are never followed and nothing is created; a missing inputs
/// folder holds none. Reads metadata only.
pub fn gather(root: &Path, ledger_dir: &Path, cap: usize) -> Gathered {
    let cap = cap.min(MAX_INPUTS);
    let mut all: Vec<FoundInput> = Sample::ALL
        .iter()
        .map(|s| FoundInput {
            shown: s.token().to_string(),
            source: Source::Sample(*s),
            run_name: s.file_name().to_string(),
        })
        .collect();
    let mut out = Gathered::default();
    let limits = crate::walk::Limits {
        max_files: Some(WALK_MAX_FILES),
        max_depth: None,
    };
    let inputs_dir = ledger_dir.join(INPUTS_DIR);
    let is_real_dir = std::fs::symlink_metadata(&inputs_dir).is_ok_and(|m| m.file_type().is_dir());
    if is_real_dir {
        let walk = crate::walk::confined(&inputs_dir, crate::walk::ALL_FILES, limits);
        out.count_stopped |= walk.truncated;
        let before = all.len();
        take(
            root,
            walk.files,
            MAX_LEDGER_INPUT_BYTES,
            &mut all,
            &mut out.too_large,
        );
        out.own = all.len() - before;
    }
    let walk = crate::walk::confined_except(
        root,
        crate::walk::ALL_FILES,
        limits,
        &[root.join(crate::ledger::MIGRATION_DIR)],
    );
    out.count_stopped |= walk.truncated;
    take(
        root,
        walk.files,
        MAX_PROJECT_INPUT_BYTES,
        &mut all,
        &mut out.too_large,
    );
    out.found = all.len();
    out.left_out = all.len().saturating_sub(cap);
    all.truncate(cap);
    // The person's own files come right after the samples: a cap that cuts
    // into them cuts the count too.
    out.own = out.own.min(all.len().saturating_sub(Sample::ALL.len()));
    out.inputs = all;
    out
}

/// The folder a person puts their own inputs in, as shown to them: the
/// inputs folder beside the plan, from the project's top, with a closing
/// `/` (`migration/inputs/`; for one program of a mapped project
/// `migration/tools/<name>/inputs/`).
pub fn own_folder(root: &Path, ledger_dir: &Path) -> String {
    let dir = ledger_dir.join(INPUTS_DIR);
    format!("{}/", dir.strip_prefix(root).unwrap_or(&dir).display())
}

/// The line that says where the person's own files were looked for and how
/// many were taken (zstd, 2026-12-19: 38 files put in `migration/inputs/`
/// of a mapped project were never run, and nothing said so).
pub fn own_words(root: &Path, ledger_dir: &Path, own: usize) -> String {
    let folder = own_folder(root, ledger_dir);
    match own {
        0 => format!("no file of your own (put some in {folder} to run them too)"),
        1 => format!("1 file of your own, from {folder}"),
        n => format!("{} files of your own, from {folder}", thousands(n as u64)),
    }
}

/// Push each of `files` (a walk's, in its order) at most `cap` bytes long
/// onto `all`; count the larger ones in `too_large`. A file whose metadata
/// cannot be read now, or that is no longer a regular file, is left out.
fn take(
    root: &Path,
    files: Vec<PathBuf>,
    cap: u64,
    all: &mut Vec<FoundInput>,
    too_large: &mut usize,
) {
    for path in files {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        if meta.len() > cap {
            *too_large += 1;
            continue;
        }
        let shown = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        let run_name = run_name(path.file_name().unwrap_or_default());
        all.push(FoundInput {
            shown,
            source: Source::File { path, cap },
            run_name,
        });
    }
}

/// The file name an input is copied in under: its own base name when that
/// is a plain name (UTF-8, not starting with `.`, no `/`, no control
/// character, at most [`MAX_RUN_NAME_BYTES`] bytes); else the name with
/// every other character as `_`, a leading `.` or `-` prefixed with `f`,
/// cut to that length.
pub fn run_name(base: &std::ffi::OsStr) -> String {
    if let Some(name) = base.to_str() {
        let plain = !name.is_empty()
            && !name.starts_with('.')
            && !name.starts_with('-')
            && name.len() <= MAX_RUN_NAME_BYTES
            && !name.chars().any(|c| c == '/' || c.is_control());
        if plain {
            return name.to_string();
        }
    }
    let lossy = base.to_string_lossy();
    let mut name: String = lossy
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
        name.insert(0, 'f');
    }
    name.truncate(MAX_RUN_NAME_BYTES);
    name
}

/// One way the program is run: its arguments, [`INPUT_ARG`] standing for
/// the input's file name (nowhere among them when the input is the program's
/// standard input: [`Shape::stdin`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    /// The arguments, with `{input}`.
    pub args: Vec<String>,
    /// What its stdout is: `pipe`, or `file` (a scenario's `stdout =
    /// "file"`).
    pub stdout: String,
    /// How the program gets each input on its standard input, `file` or
    /// `pipe` (a scenario's `stdin`); omitted when the input is a file in the
    /// run's folder, as it is without the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<Stdin>,
    /// The files that stand beside each input in the run's folder (a
    /// scenario's `files`), each as the features file writes it and with the
    /// digest of the bytes the runs were given, in the order of their names;
    /// omitted when there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Beside>,
    /// The environment variables a scenario sets for it
    /// ([`crate::features::Scenario::env`]); omitted when it sets none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Where it comes from: [`WHOLE_PROGRAM_FROM`], or `feature/scenario`
    /// for each scenario that runs it so.
    pub from: Vec<String>,
    /// Every input run this way gave the C program the same result: exit
    /// code, stdout, stderr and the files the run left beyond its input
    /// (names and bytes). `Some(true)` only when there was more than one
    /// input, every one of them was compared and all gave the same,
    /// `Some(false)` otherwise; `None` when not known (nothing run, or a
    /// report of an older harness). Never read as "all the same" unless it
    /// says so.
    ///
    /// Until 2026-12-23 a mark named `one_output` was made from stdout and
    /// the exit code alone, and was true of a program that writes its answer
    /// to a file. The new mark has a name of its own, so the old one is not
    /// read: an older report says nothing here until the check runs again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one_result: Option<bool>,
    /// What this way's own runs came to; the same counts over every way are
    /// [`Counts`]. `None` in a report made before 2026-12-23.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<WayCounts>,
}

/// What the runs of one way came to: `runs` is the sum of `identical`,
/// `skipped` and `different`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayCounts {
    /// Its runs, one an input.
    pub runs: u64,
    /// Same result on both programs.
    pub identical: u64,
    /// Of those, both ended with a non-zero exit.
    pub identical_both_error: u64,
    /// Not compared, whatever the reason.
    pub skipped: u64,
    /// Different results.
    pub different: u64,
}

impl Shape {
    /// The way `scenario` runs the program, whatever its input.
    pub fn of(scenario: &Scenario) -> Shape {
        Shape {
            args: scenario.args.clone(),
            stdout: match scenario.stdout {
                Stdout::Pipe => "pipe",
                Stdout::File => crate::features::STDOUT_FILE,
            }
            .to_string(),
            stdin: scenario.stdin,
            files: scenario.files.clone(),
            env: scenario.env.clone(),
            from: vec![format!("{}/{}", scenario.feature, scenario.id)],
            one_result: None,
            counts: None,
        }
    }

    /// Whether a check that lists it ran it: a way with a file that could not
    /// be used, which so has no digest, is listed for its skipped runs alone.
    pub fn was_run(&self) -> bool {
        self.files.iter().all(|f| f.hash.is_some())
    }

    /// Whether both are the same way of running the program: all that a run
    /// is given but its input. Where they come from and what their runs came
    /// to is no part of it. The files beside the input are the same only when
    /// they are written alike and hold the same bytes: a report names each
    /// file its runs were given, so that a change of any is seen ([`state`]).
    pub fn same_way(&self, other: &Shape) -> bool {
        self.same_but_files(other) && self.files == other.files
    }

    /// [`Shape::same_way`], whatever the files beside the input.
    fn same_but_files(&self, other: &Shape) -> bool {
        self.args == other.args
            && self.stdout == other.stdout
            && self.stdin == other.stdin
            && self.env == other.env
    }

    /// Whether both are one way but for what the files beside the input hold
    /// and where they lie: the files have the same names.
    pub fn same_but_bytes(&self, other: &Shape) -> bool {
        let names =
            |s: &Shape| -> Vec<String> { s.files.iter().map(|f| f.name().to_string()).collect() };
        self.same_but_files(other) && names(self) == names(other)
    }

    /// The name an input has in this way's runs, `run_name` being its own
    /// ([`FoundInput::run_name`]): that, with `f` in front, again until none
    /// of the files beside it has the name.
    pub fn run_name(&self, run_name: &str) -> String {
        let mut name = run_name.to_string();
        while (self.files.iter()).any(|f| beside::one_name(f.name(), &name)) {
            name.insert(0, 'f');
        }
        name
    }

    /// The arguments for an input copied in as `run_name`.
    pub fn argv(&self, run_name: &str) -> Vec<String> {
        self.args
            .iter()
            .map(|a| {
                if a == INPUT_ARG {
                    run_name.to_string()
                } else {
                    a.clone()
                }
            })
            .collect()
    }

    /// Its stdout as the scenario runner takes it.
    pub fn stdout(&self) -> Stdout {
        if self.stdout == crate::features::STDOUT_FILE {
            Stdout::File
        } else {
            Stdout::Pipe
        }
    }

    /// Its environment variables as a run takes them.
    pub fn variables(&self) -> Vec<(&str, &str)> {
        self.env
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    }

    /// The arguments as a person reads them: the variables it sets, as a
    /// shell writes them (`LEVEL=3`), and the flags without `{input}`, or
    /// `no flags`; then how the input is given, when that is on standard
    /// input ([`Stdin::words`]), and which files stand beside it
    /// ([`beside::words`]).
    pub fn words(&self) -> String {
        let flags: Vec<String> = self
            .env
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .chain(self.args.iter().filter(|a| *a != INPUT_ARG).cloned())
            .collect();
        let flags = if flags.is_empty() {
            "no flags".to_string()
        } else {
            flags.join(" ")
        };
        let stdin = self.stdin.map_or("", Stdin::words);
        let files = beside::words(&self.files, crate::text::safe_line);
        format!("{flags}{}", beside::aside([stdin.to_string(), files]))
    }
}

/// The ways the program is run, at most [`MAX_SHAPES`], and how many were
/// left out past that: the whole-program flags followed by `{input}`
/// first, then every scenario with an input (`{input}` in its `args`, or its
/// `stdin`), in file order; those that run the program the same way
/// ([`Shape::same_way`]) are one shape (each scenario named in its `from`).
pub fn shapes(whole_program: &[String], scenarios: &[Scenario]) -> (Vec<Shape>, usize) {
    let mut out: Vec<Shape> = Vec::new();
    let mut left_out = 0;
    let first = Shape {
        args: whole_program
            .iter()
            .cloned()
            .chain(std::iter::once(INPUT_ARG.to_string()))
            .collect(),
        stdout: "pipe".to_string(),
        stdin: None,
        files: Vec::new(),
        env: BTreeMap::new(),
        from: vec![WHOLE_PROGRAM_FROM.to_string()],
        one_result: None,
        counts: None,
    };
    out.push(first);
    for s in scenarios
        .iter()
        .filter(|s| s.stdin.is_some() || s.args.iter().any(|a| a == INPUT_ARG))
    {
        let way = Shape::of(s);
        if let Some(same) = out.iter_mut().find(|shape| shape.same_way(&way)) {
            same.from.extend(way.from);
            continue;
        }
        if out.len() >= MAX_SHAPES {
            left_out += 1;
            continue;
        }
        out.push(way);
    }
    (out, left_out)
}

/// Why a run was skipped: the C side, or the input, decides — never the
/// Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skip {
    /// The C program did not finish in time.
    CTimedOut,
    /// A signal ended the C program.
    CCrashed,
    /// The C program printed (or left) more than the cap.
    COverflow,
    /// The C program could not be started.
    CExecFailed,
    /// Two runs of the C program on the same input gave different results.
    CUnstable,
    /// The input could not be read when its run came.
    InputUnreadable,
    /// A file that stands beside the input in this way could not be used: no
    /// input is run in it.
    FileUnusable,
}

impl Skip {
    /// Every reason, in the order the words list them.
    pub const ALL: [Skip; 7] = [
        Skip::CTimedOut,
        Skip::CCrashed,
        Skip::COverflow,
        Skip::CExecFailed,
        Skip::CUnstable,
        Skip::InputUnreadable,
        Skip::FileUnusable,
    ];

    /// Its token in the report's counts.
    pub fn token(self) -> &'static str {
        match self {
            Skip::CTimedOut => "c-timed-out",
            Skip::CCrashed => "c-crashed",
            Skip::COverflow => "c-overflow",
            Skip::CExecFailed => "c-exec-failed",
            Skip::CUnstable => "c-unstable",
            Skip::InputUnreadable => "input-unreadable",
            Skip::FileUnusable => "file-unusable",
        }
    }

    /// The reason in words.
    pub fn words(self) -> String {
        self.words_of_runs_given(RUN_TIMEOUT_SECS)
    }

    /// The reason in words, of runs that were each given `secs` seconds.
    pub fn words_of_runs_given(self, secs: u64) -> String {
        match self {
            Skip::CTimedOut => format!("the C program did not finish in {secs} s"),
            Skip::CCrashed => "the C program crashed".into(),
            Skip::COverflow => "the C program printed or left more than the cap".into(),
            Skip::CExecFailed => "the C program could not be started".into(),
            Skip::CUnstable => "the C program gives different results on the same input".into(),
            Skip::InputUnreadable => "the input could not be read".into(),
            Skip::FileUnusable => "a file to stand beside the input could not be used".into(),
        }
    }
}

/// The two programs' digests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Programs {
    /// The all-C program's bytes (blake3).
    pub c: String,
    /// The program as it stands; `None` when it did not link.
    pub mixed: Option<String>,
}

/// A piece in Rust when the check ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    /// Its unit id.
    pub unit: String,
    /// Its crate's digest ([`crate::deps::rust_digest`]).
    pub rust: String,
    /// What the program as it stands holds of it: `rust`, or `c` when its
    /// crate did not build and its C was linked. In the program cargo builds
    /// (the piece holding `main` accepted) every piece is `rust`; `c` stands
    /// there only where cargo did not build it ([`Report::mixed_link`]), and
    /// in an older report (this was mended on 2026-12-24), where it says no
    /// more than that the piece did not build as a library of its own.
    pub in_use: String,
}

/// The counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    /// Inputs found, not too large (samples included).
    pub inputs_found: usize,
    /// Inputs run.
    pub inputs_run: usize,
    /// Inputs found past the cap: not run.
    pub inputs_left_out: usize,
    /// Files skipped for their size.
    pub inputs_too_large: usize,
    /// A walk stopped counting: the two counts above it are lower bounds.
    pub inputs_count_stopped: bool,
    /// Runs: (way, input) pairs, each run once on each program.
    pub runs: u64,
    /// Same result on both programs.
    pub identical: u64,
    /// Of those, both ended with a non-zero exit.
    pub identical_both_error: u64,
    /// Skipped, by reason ([`Skip::token`]).
    pub skipped: BTreeMap<String, u64>,
    /// Different results.
    pub different: u64,
}

impl Counts {
    /// Every skipped run.
    pub fn skipped_total(&self) -> u64 {
        self.skipped.values().sum()
    }
}

/// One part of a difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// What differs: `end` (how the run ended), `stdout`, `stderr` or
    /// `files` (the files it left).
    pub what: String,
    /// For a stream: the first differing byte, as a person counts the
    /// output.
    pub offset: Option<u64>,
    /// The C program's side, in words or a short printable excerpt.
    pub c: String,
    /// The Rust program's side, likewise.
    pub rust: String,
}

/// One difference kept in detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    /// The way it was run (an index into [`Report::shapes`]).
    pub shape: usize,
    /// Its arguments, with `{input}`.
    pub args: Vec<String>,
    /// The input, as a person recognises it ([`FoundInput::shown`]).
    pub input: String,
    /// What differed.
    pub parts: Vec<Part>,
}

/// How one piece's swap went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    /// The piece.
    pub unit: String,
    /// `goes-away` (with its C the result is the C program's), `stays`, or
    /// `does-not-link`.
    pub outcome: String,
}

/// The pieces behind the first difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    /// Each piece tried, in the plan's order.
    pub tried: Vec<Tried>,
    /// The pieces whose C makes the difference go away.
    pub goes_away_with: Vec<String>,
    /// Pieces in Rust not tried (past [`MAX_NAMED_PIECES`]).
    pub not_tried: usize,
}

/// `<ledger>/inputs-check.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// [`SCHEMA_NAME`].
    pub schema: String,
    /// [`SCHEMA_VERSION`].
    pub schema_version: u64,
    /// When it ran (`YYYY-MM-DDTHH:MM:SSZ`).
    pub ran_at: String,
    /// The two programs.
    pub programs: Programs,
    /// The pieces in Rust, in the plan's order.
    pub pieces: Vec<Piece>,
    /// The linker's words when the program as it stands does not link.
    pub mixed_link: Option<String>,
    /// The time limit of one run.
    pub run_timeout_secs: u64,
    /// The ways the program was run.
    pub shapes: Vec<Shape>,
    /// Ways left out past [`MAX_SHAPES`].
    pub shapes_left_out: usize,
    /// The counts.
    pub counts: Counts,
    /// The first [`KEPT_DIFFERENCES`] differences, in (way, input) order.
    pub differences: Vec<Difference>,
    /// The pieces behind the first difference; `None` when nothing differed,
    /// or when it was not looked for ([`Report::no_library`]).
    pub named: Option<Named>,
    /// Why no piece is named for a difference in the program cargo built:
    /// the pieces whose Rust did not build as a library of its own, in the
    /// plan's order. Each program tried to find the piece holds such a
    /// piece's C, so it could not tell that piece from another. Empty, and
    /// absent on disk, whenever the piece was looked for or nothing differed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_library: Vec<String>,
    /// How many pieces the plan holds when it ran ([`plan_pieces`]); absent
    /// in a report written before it was recorded (2026-12-19).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_pieces: Option<usize>,
    /// How many more stayed C, outside that count ([`PlanPieces::stay_c`]);
    /// absent when none, and in a report written before it was recorded
    /// (2026-12-25).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stay_c: usize,
}

/// Whether a count is left out of the report.
fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Report {
    /// Its bytes on disk: pretty JSON, one newline at the end.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Error::Invariant(format!("cannot serialize the inputs check: {e}")))?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// The pieces of the program as it stood, counted; `None` in a report
    /// that does not say how many the plan held.
    pub fn counted(&self) -> Option<Pieces> {
        self.plan_pieces.map(|of| Pieces {
            in_rust: self.pieces.iter().filter(|p| p.in_use == "rust").count(),
            of,
            stay_c: self.stay_c,
        })
    }

    /// Every run agreed (or was skipped), and the program as it stands
    /// linked.
    pub fn agrees(&self) -> bool {
        self.mixed_link.is_none() && self.counts.different == 0
    }
}

/// The report's path for `ledger`.
pub fn report_path(ledger: &Ledger) -> PathBuf {
    ledger.dir().join(REPORT_FILE)
}

/// The report on disk, when there is one this harness reads (bounded, never
/// through a link); `None` otherwise.
pub fn load(ledger: &Ledger) -> Option<Report> {
    load_at(&report_path(ledger))
}

/// [`load`], of the report at `path`.
pub(crate) fn load_at(path: &Path) -> Option<Report> {
    let bytes = crate::ledger::read_regular(path, MAX_REPORT_BYTES).ok()?;
    let report: Report = serde_json::from_slice(&bytes).ok()?;
    (report.schema == SCHEMA_NAME && report.schema_version <= SCHEMA_VERSION).then_some(report)
}

/// Whether a report still describes the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The pieces in Rust, and their Rust, are those it ran, and the files it
    /// put beside the inputs are as they were.
    Fresh,
    /// A piece's Rust changed, or a piece came into or left Rust, since.
    OutOfDate,
    /// Not so, and a file that some of its ways put beside the inputs
    /// ([`Shape::files`]) is not as it was ([`FilesSince`]).
    OtherFiles,
    /// There is no report.
    None,
}

/// The pieces in Rust now, as a report lists them: every accepted piece
/// (verified or merged, its crate present — [`crate::deps::accepted_crate`],
/// the piece holding `main` included: once it is accepted the program as
/// it stands is the one cargo builds) with its crate's digest, in the
/// plan's execution order. Empty when the plan cannot be read or ordered.
pub fn pieces_now(ctx: &crate::config::TargetContext) -> Vec<(String, String)> {
    match crate::Plan::load(&Ledger::of(ctx).plan_path()) {
        Ok(plan) => pieces_now_in(ctx, &crate::deps::Lookup::new(&plan)),
        Err(_) => Vec::new(),
    }
}

/// [`pieces_now`] through the look-ups of a reading of every piece: a crate
/// that reading hashed already is not hashed again.
pub fn pieces_now_in(
    ctx: &crate::config::TargetContext,
    lookup: &crate::deps::Lookup<'_>,
) -> Vec<(String, String)> {
    let ledger = Ledger::of(ctx);
    let order = lookup.execution_order().unwrap_or_default();
    order
        .into_iter()
        .filter_map(|u| {
            crate::deps::accepted_crate(&ledger, u)
                .map(|dir| (u.id.clone(), lookup.rust_digest(ctx, &dir)))
        })
        .collect()
}

/// What became, since a check of the whole program, of the pieces in Rust it
/// ran with. It sees the pieces' Rust and nothing else: not their C, nor
/// anything else of the project.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Since {
    /// Pieces in Rust then and now whose Rust is another now.
    pub changed: usize,
    /// Pieces that came into Rust since.
    pub came: usize,
    /// Pieces in Rust then and not now.
    pub left: usize,
    /// None of these, and the plan has them in another order.
    pub only_order: bool,
}

impl Since {
    /// The same pieces, each with the same Rust, in the same order.
    pub fn is_same(&self) -> bool {
        *self == Since::default()
    }
}

/// The pieces in Rust a report lists (`then`) held to those of today (`now`,
/// as [`pieces_now`] gives them): the one comparison of both checks of the
/// whole program, this one and the project's own tests.
pub fn since(then: &[Piece], now: &[(String, String)]) -> Since {
    let same = then.len() == now.len()
        && (then.iter().zip(now)).all(|(p, (unit, rust))| p.unit == *unit && p.rust == *rust);
    if same {
        return Since::default();
    }
    let (mut changed, mut came) = (0, 0);
    for (unit, rust) in now {
        match then.iter().find(|p| p.unit == *unit) {
            Some(p) if p.rust == *rust => {}
            Some(_) => changed += 1,
            None => came += 1,
        }
    }
    let gone = |p: &&Piece| !now.iter().any(|(unit, _)| *unit == p.unit);
    let left = then.iter().filter(gone).count();
    Since {
        changed,
        came,
        left,
        only_order: changed + came + left == 0,
    }
}

/// The pieces the plan holds, counted ([`plan_pieces`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanPieces {
    /// How many there are ([`crate::status::counted_pieces`]).
    pub of: usize,
    /// How many more stay C, outside that count
    /// ([`crate::status::more_stay_c`]).
    pub stay_c: usize,
}

/// How many pieces the plan holds, counted as `harness state status` counts
/// them in "the program as it stands: N of M pieces in Rust"
/// ([`crate::status::counted_pieces`]: not the blocked ones, nor those that
/// stay C for lack of a test program), so the two lines say the same
/// number, and how many of those left out are still pieces of the program;
/// `None` when the plan cannot be read. `harness build --to` and `harness
/// own-tests` count with this too.
pub fn plan_pieces(ctx: &crate::config::TargetContext) -> Option<PlanPieces> {
    let ledger = Ledger::of(ctx);
    let plan = crate::Plan::load(&ledger.plan_path()).ok()?;
    let facts = crate::Facts::load(&ledger.facts_path()).ok();
    let facts = facts.as_ref();
    Some(PlanPieces {
        of: crate::status::counted_pieces(ctx, &ledger, &plan, facts),
        stay_c: crate::status::more_stay_c(ctx, &ledger, &plan, facts),
    })
}

/// The report's state against the pieces in Rust now (`pieces_now`:
/// unit id and crate digest, in the plan's order, as [`pieces_now`] gives
/// them) and the files under `root` that its runs put beside the inputs: each
/// is read again. A report of no such run is held to the pieces alone.
pub fn state(root: &Path, report: Option<&Report>, pieces_now: &[(String, String)]) -> State {
    let Some(report) = report else {
        return State::None;
    };
    let since = since(&report.pieces, pieces_now);
    state_of(&since, || files_since(root, report))
}

/// The state that what became of the pieces, and of the files, comes to: the
/// files are asked for only where the pieces are the same.
fn state_of(since: &Since, files: impl FnOnce() -> FilesSince) -> State {
    if !since.is_same() {
        return State::OutOfDate;
    }
    match files().is_same() {
        true => State::Fresh,
        false => State::OtherFiles,
    }
}

/// What became, since a check, of the files its ways put beside the inputs
/// ([`Shape::files`]): each file that is not as it was is in one of these.
/// The report says of a file that could not be used then no more than that.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilesSince {
    /// They hold other bytes.
    pub changed: usize,
    /// They are not there any more.
    pub gone: usize,
    /// They are there, and cannot be used any more: a link, a folder, too
    /// large, not to be read.
    pub unusable: usize,
    /// They could not be used then, and can be now.
    pub usable: usize,
}

impl FilesSince {
    /// Every file is as it was.
    pub fn is_same(&self) -> bool {
        *self == FilesSince::default()
    }
}

/// [`FilesSince`] of `report`, each of its files read once under `root`.
pub(crate) fn files_since(root: &Path, report: &Report) -> FilesSince {
    let mut since = FilesSince::default();
    let mut seen: Vec<&Beside> = Vec::new();
    let files = || report.shapes.iter().flat_map(|s| &s.files);
    for file in files() {
        if seen.iter().any(|f| f.file == file.file) {
            continue;
        }
        seen.push(file);
        let now = file.now(root);
        let other = |f: &&Beside| f.file == now.file && f.hash != now.hash;
        let Some(then) = files().find(other) else {
            continue;
        };
        *match (&then.hash, now.bytes()) {
            (None, _) => &mut since.usable,
            (Some(_), Ok(_)) => &mut since.changed,
            (Some(_), Err(crate::features::InputUnusable::Missing)) => &mut since.gone,
            (Some(_), Err(_)) => &mut since.unusable,
        } += 1;
    }
    since
}

/// What the report on disk is worth today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Today {
    /// There is no report.
    None,
    /// There is one, and this harness cannot read it: damaged, of a newer
    /// version, a link.
    Unreadable,
    /// It was read.
    Read(Box<ReportToday>),
}

/// A report that was read, and what became of what it ran since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportToday {
    /// The report.
    pub report: Report,
    /// Its state ([`state`]).
    pub state: State,
    /// What became of the pieces in Rust since.
    pub since: Since,
    /// What became of the files to stand beside the inputs: told whatever
    /// became of the pieces, as [`State`] does not.
    pub files: FilesSince,
    /// Where it was made.
    pub made: crate::adopt::Made,
}

/// What `ctx`'s report is worth today, `pieces_now` being the pieces in Rust
/// now. It reads, and writes nothing; whatever is on disk, it never fails.
pub fn today(ctx: &crate::config::TargetContext, pieces_now: &[(String, String)]) -> Today {
    let ledger = Ledger::of(ctx);
    let path = report_path(&ledger);
    let Some(report) = load(&ledger) else {
        return match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Today::None,
            _ => Today::Unreadable,
        };
    };
    let since = since(&report.pieces, pieces_now);
    let files = files_since(&ctx.root, &report);
    Today::Read(Box::new(ReportToday {
        state: state_of(&since, || files),
        since,
        files,
        made: crate::adopt::report_made(&ctx.root, &path).at(&report.ran_at),
        report,
    }))
}

/// A short, printable excerpt of `bytes` around byte `at`: at most
/// [`EXCERPT_BEFORE`] bytes before and [`EXCERPT_AFTER`] from it, `…` where
/// it is cut; a printable ASCII byte as itself (`\` as `\\`), a newline as
/// `\n`, a tab as `\t`, any other byte as `\xNN`. `(empty)` for nothing.
pub fn excerpt(bytes: &[u8], at: usize) -> String {
    if bytes.is_empty() {
        return "(empty)".to_string();
    }
    let at = at.min(bytes.len());
    let start = at.saturating_sub(EXCERPT_BEFORE);
    let end = (at + EXCERPT_AFTER).min(bytes.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    for &b in &bytes[start..end] {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    if end < bytes.len() {
        out.push('…');
    }
    out
}

/// A whole number with commas between thousands: `17,825`.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `n` and the noun, plural past one: `1 input`, `2 inputs`.
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// The files a check ran, the judge's own samples among them said to be so:
/// `723 files, 3 of them the judge's own samples`. [`gather`] puts the samples
/// first, so a check of fewer files than there are samples ran only those.
pub fn files_words(counts: &Counts) -> String {
    let all = counts.inputs_run;
    let samples = Sample::ALL.len();
    let files = count(all as u64, "file", "files");
    match all {
        0 => files,
        1 => format!("{files}, one of the judge's own samples"),
        _ if all <= samples => format!("{files}, all of them the judge's own samples"),
        _ => format!("{files}, {samples} of them the judge's own samples"),
    }
}

/// The skips in words: `3 skipped: the C program did not finish in 10 s`,
/// several reasons each with its count; empty when none.
pub fn skipped_words(counts: &Counts) -> String {
    let total = counts.skipped_total();
    if total == 0 {
        return String::new();
    }
    let reasons: Vec<(u64, String)> = Skip::ALL
        .iter()
        .filter_map(|s| {
            counts
                .skipped
                .get(s.token())
                .filter(|n| **n > 0)
                .map(|n| (*n, s.words()))
        })
        .collect();
    match reasons.as_slice() {
        [(_, words)] => format!("{} skipped: {words}", thousands(total)),
        _ => format!(
            "{} skipped: {}",
            thousands(total),
            reasons
                .iter()
                .map(|(n, w)| format!("{} {w}", thousands(*n)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// What differed first, in words: `stdout differs at byte 1,204`.
pub fn part_words(part: &Part) -> String {
    match (part.what.as_str(), part.offset) {
        ("end", _) => format!("it ended with {} in C, {} in Rust", part.c, part.rust),
        ("files", _) => format!("the files it left differ: {}", part.c),
        (stream, Some(at)) => format!("{stream} differs at byte {}", thousands(at)),
        (stream, None) => format!("{stream} differs"),
    }
}

/// The first difference in words: `-t xml on test/spec.txt (stdout
/// differs at byte 1,204)`.
pub fn difference_words(report: &Report, d: &Difference) -> String {
    let way = report
        .shapes
        .get(d.shape)
        .map(Shape::words)
        .unwrap_or_else(|| "the program".to_string());
    let what = d
        .parts
        .first()
        .map(part_words)
        .unwrap_or_else(|| "its result differs".to_string());
    format!("{way} on {} ({what})", d.input)
}

/// The pieces named for the first difference, in words.
pub fn named_words(named: &Named) -> String {
    let list = |units: &[String]| -> String {
        match units {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
        }
    };
    if !named.goes_away_with.is_empty() {
        return format!(
            "It goes away when {} is C again.",
            list(&named.goes_away_with)
        );
    }
    let mut words = "It stays whichever one piece is C again".to_string();
    if named.not_tried > 0 {
        words.push_str(&format!(
            " (of the first {MAX_NAMED_PIECES}; {} not tried)",
            count(named.not_tried as u64, "piece", "pieces")
        ));
    }
    words.push('.');
    words
}

/// Most pieces [`unnamed_words`] names; the report lists every one.
const MAX_NO_LIBRARY_NAMED: usize = 5;

/// Why no piece is named for the first difference, and what to do, in words;
/// `None` when that is not why ([`Report::no_library`]).
pub fn unnamed_words(report: &Report) -> Option<String> {
    let (why, whose, them) = match report.no_library.as_slice() {
        [] => return None,
        [one] => (
            format!("{one}'s Rust did not build as a library of its own"),
            format!("{one}'s"),
            one.clone(),
        ),
        several => {
            let shown = several.len().min(MAX_NO_LIBRARY_NAMED);
            let pieces = match several.len() - shown {
                0 => format!(
                    "{} and {}",
                    several[..shown - 1].join(", "),
                    several[shown - 1]
                ),
                more => format!("{} and {more} more", several[..shown].join(", ")),
            };
            (
                format!("the Rust of {pieces} did not build as libraries of their own"),
                "their".to_string(),
                "them".to_string(),
            )
        }
    };
    Some(format!(
        "Which piece is behind the first difference could not be found: {why}, so the trial \
         programs that look for it would hold {whose} C. Verify {them}, or run the check again."
    ))
}

/// Whether the piece `report` names for its first difference may be the wrong
/// one. An older version of the tool (this was mended on 2026-12-24) named
/// `start`, the plan's piece holding `main`, when the program with its C back
/// agreed with the C program, though that program held the C of another piece
/// too: one with no library of its own, which it recorded as `c`. The fault
/// may be that piece's as well as the start's. So: a program was compared, it
/// was the one cargo built (`start` is among its pieces), another of its
/// pieces is recorded as `c`, and `start` is what is named.
pub fn name_may_be_wrong(report: &Report, start: &str) -> bool {
    let another_is_c = |p: &Piece| p.unit != start && p.in_use == "c";
    report.mixed_link.is_none()
        && report.pieces.iter().any(|p| p.unit == start)
        && report.pieces.iter().any(another_is_c)
        && (report.named.as_ref()).is_some_and(|n| n.goes_away_with.iter().any(|u| u == start))
}

/// The ways of `report` that were run ([`Shape::was_run`]).
pub fn ways_run(report: &Report) -> Vec<&Shape> {
    report.shapes.iter().filter(|s| s.was_run()).collect()
}

/// What follows a count of every way of `report`: `, 1 of them not run`, or
/// nothing when each was run.
pub fn not_run_words(report: &Report) -> String {
    match report.shapes.len() - ways_run(report).len() {
        0 => String::new(),
        n => format!(", {} of them not run", thousands(n as u64)),
    }
}

/// Said of a report whose runs compared nothing: none ended in a way that
/// could be compared, or none was made. It holds no difference, and no run
/// that agrees either. `None` for any other, one that did not link too.
pub fn nothing_compared(report: &Report) -> Option<&'static str> {
    let c = &report.counts;
    match report.mixed_link.is_none() && c.identical == 0 && c.different == 0 {
        true if c.runs == 0 => Some("no run was made"),
        true => Some("no run could be compared"),
        false => None,
    }
}

/// The remark said right after the agree line when the C program gave
/// the same result on every input of a way ([`Shape::one_result`]): the
/// program does not seem to read its input, so the runs show fewer
/// behaviours than their number says. `None` when no way is known to be
/// so, or when the runs did not all agree.
pub fn one_result_remark(report: &Report) -> Option<String> {
    if !report.agrees() || report.counts.identical == 0 {
        return None;
    }
    let same: Vec<&Shape> = report
        .shapes
        .iter()
        .filter(|s| s.one_result == Some(true))
        .collect();
    if same.is_empty() {
        return None;
    }
    let runs = thousands(report.counts.runs);
    if same.len() == report.shapes.len() {
        return Some(if same.len() == 1 {
            format!(
                "every input gave the same output: this program does not seem to read its \
                 input, so these runs show one behaviour, not {runs}"
            )
        } else {
            format!(
                "in each way it was run, every input gave the same output: this program does \
                 not seem to read its input, so these runs show {} behaviours, not {runs}",
                thousands(same.len() as u64)
            )
        });
    }
    let ways: Vec<String> = same.iter().map(|s| s.words()).collect();
    Some(format!(
        "run with {}, every input gave the same output: the program does not seem to read its \
         input that way",
        ways.join(" or with ")
    ))
}

/// The program compared, in words, when a piece of it stayed C: "the program
/// as it stands (N of M pieces in Rust)", those outside the count named beside
/// it ("(30 of 30 pieces in Rust; 1 more stays C)"), as [`as_it_stands_words`]
/// has it. `None` for a finished program. A report that does not say how many
/// pieces the plan holds counts none; `None` too, unless one of its own pieces
/// was C.
fn partly_rust(report: &Report) -> Option<String> {
    let Some(pieces) = report.counted() else {
        let c = report.pieces.iter().any(|p| p.in_use != "rust");
        return c.then(|| "the program as it stands".to_string());
    };
    (pieces.in_rust < pieces.of || pieces.stay_c > 0).then(|| as_it_stands_words(pieces))
}

/// The two programs a report compared, in words: "the Rust program and the C
/// program" only when no piece of the program stayed C, else "the program as
/// it stands (30 of 30 pieces in Rust; 1 more stays C) and the all-C program".
/// Every sentence that names the two is made with this.
pub fn compared_words(report: &Report) -> String {
    match partly_rust(report) {
        Some(partly) => format!("{partly} and the all-C program"),
        None => "the Rust program and the C program".to_string(),
    }
}

/// The one summary line, last of the command's output.
pub fn summary_line(report: &Report) -> String {
    if let Some(words) = &report.mixed_link {
        let first = words.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return format!(
            "inputs check: the program with its Rust pieces does not link, so nothing was run: \
             {}",
            first.trim()
        );
    }
    let c = &report.counts;
    let runs = format!(
        "{} ({}, {}{})",
        count(c.runs, "run", "runs"),
        count(c.inputs_run as u64, "input", "inputs"),
        count(report.shapes.len() as u64, "way", "ways"),
        not_run_words(report)
    );
    if c.different == 0 {
        let mut notes: Vec<String> = Vec::new();
        if c.identical_both_error > 0 {
            notes.push(format!(
                "{} ended with an error on both sides",
                thousands(c.identical_both_error)
            ));
        }
        let skipped = skipped_words(c);
        if !skipped.is_empty() {
            notes.push(skipped);
        }
        let tail = if notes.is_empty() {
            String::new()
        } else {
            format!(" ({})", notes.join("; "))
        };
        let verb = match nothing_compared(report) {
            Some(nothing) => nothing.to_string(),
            None => format!(
                "{} agree on every one{}",
                compared_words(report),
                // One that was skipped says nothing of the two.
                match c.skipped_total() {
                    0 => "",
                    _ => " that could be compared",
                }
            ),
        };
        return format!("inputs check: {runs}: {verb}{tail}");
    }
    let mut line = format!(
        "inputs check: {} of {} differ{}.",
        thousands(c.different),
        count(c.runs, "run", "runs"),
        partly_rust(report)
            .map(|partly| format!(" between {partly} and the all-C program"))
            .unwrap_or_default()
    );
    if let Some(first) = report.differences.first() {
        line.push_str(&format!(" First: {}.", difference_words(report, first)));
    }
    if let Some(named) = &report.named {
        line.push(' ');
        line.push_str(&named_words(named));
    } else if let Some(why) = unnamed_words(report) {
        line.push(' ');
        line.push_str(&why);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A scratch folder, removed on drop.
    struct Tmp(PathBuf);

    impl Tmp {
        /// A fresh folder named by `tag`.
        fn new(tag: &str) -> Tmp {
            let dir = std::env::temp_dir()
                .join(format!("harness-core-inputs-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Tmp(dir.canonicalize().unwrap())
        }

        /// Write `len` bytes at `rel`.
        fn file(&self, rel: &str, len: usize) -> PathBuf {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![b'a'; len]).unwrap();
            path
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A report of `inputs` inputs run in `ways` ways, every run agreeing,
    /// each way's `one_result` as given.
    fn agreeing(inputs: usize, one_result: &[Option<bool>]) -> Report {
        let runs = (inputs * one_result.len()) as u64;
        Report {
            schema: SCHEMA_NAME.into(),
            schema_version: SCHEMA_VERSION,
            ran_at: "2026-12-14T00:00:00Z".into(),
            programs: Programs {
                c: "blake3:c".into(),
                mixed: Some("blake3:m".into()),
            },
            pieces: Vec::new(),
            mixed_link: None,
            run_timeout_secs: RUN_TIMEOUT_SECS,
            shapes: one_result
                .iter()
                .enumerate()
                .map(|(i, o)| Shape {
                    args: if i == 0 {
                        vec![INPUT_ARG.into()]
                    } else {
                        vec![format!("-{i}"), INPUT_ARG.into()]
                    },
                    stdout: "pipe".into(),
                    stdin: None,
                    files: Vec::new(),
                    from: vec![],
                    env: Default::default(),
                    one_result: *o,
                    counts: None,
                })
                .collect(),
            shapes_left_out: 0,
            counts: Counts {
                inputs_found: inputs,
                inputs_run: inputs,
                runs,
                identical: runs,
                ..Counts::default()
            },
            differences: Vec::new(),
            named: None,
            no_library: Vec::new(),
            plan_pieces: None,
            stay_c: 0,
        }
    }

    #[test]
    fn a_program_that_gives_one_result_whatever_its_input_is_said_so() {
        // All the same, one way.
        assert_eq!(
            one_result_remark(&agreeing(229, &[Some(true)])).as_deref(),
            Some(
                "every input gave the same output: this program does not seem to read its \
                 input, so these runs show one behaviour, not 229"
            )
        );
        // All the same, in each of two ways.
        assert_eq!(
            one_result_remark(&agreeing(1000, &[Some(true), Some(true)])).as_deref(),
            Some(
                "in each way it was run, every input gave the same output: this program does \
                 not seem to read its input, so these runs show 2 behaviours, not 2,000"
            )
        );
        // One way of two.
        assert_eq!(
            one_result_remark(&agreeing(10, &[Some(false), Some(true)])).as_deref(),
            Some(
                "run with -1, every input gave the same output: the program does not seem to \
                 read its input that way"
            )
        );
        // All different: nothing.
        assert_eq!(one_result_remark(&agreeing(229, &[Some(false)])), None);
        // One input only: the check says false, so nothing.
        assert_eq!(one_result_remark(&agreeing(1, &[Some(false)])), None);
        // Runs that differ: the differences are the news, not this.
        let mut differ = agreeing(229, &[Some(true)]);
        differ.counts.different = 1;
        differ.counts.identical = 228;
        assert_eq!(one_result_remark(&differ), None);
    }

    #[test]
    fn an_old_report_without_the_field_reads_as_not_known() {
        let report = agreeing(229, &[Some(true)]);
        let bytes = report.to_bytes().unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("\"one_result\": true"), "{text}");
        // Written before the field: it reads, as not known, and says nothing.
        let old = text.replace(",\n      \"one_result\": true", "");
        assert!(!old.contains("one_result"), "{old}");
        let read: Report = serde_json::from_str(&old).unwrap();
        assert_eq!(read.shapes[0].one_result, None);
        assert_eq!(one_result_remark(&read), None);
        // Written with the mark that was made from stdout and the exit code
        // alone: it reads, and that mark is not believed.
        let old = text.replace("\"one_result\"", "\"one_output\"");
        let read: Report = serde_json::from_str(&old).unwrap();
        assert_eq!(read.counts.runs, 229);
        assert_eq!(read.shapes[0].one_result, None);
        assert_eq!(one_result_remark(&read), None);
        // Not known is never written.
        let unknown = agreeing(3, &[None]);
        let text = String::from_utf8(unknown.to_bytes().unwrap()).unwrap();
        assert!(!text.contains("one_result"), "{text}");
    }

    fn shown(g: &Gathered) -> Vec<&str> {
        g.inputs.iter().map(|i| i.shown.as_str()).collect()
    }

    #[test]
    fn inputs_come_in_order_samples_then_the_persons_then_the_project() {
        let t = Tmp::new("order");
        let root = &t.0;
        t.file("b.txt", 3);
        t.file("a/z.txt", 3);
        t.file("a/b.txt", 3);
        t.file("migration/inputs/mine.md", 3);
        t.file("migration/plan.toml", 3);
        t.file(".git/objects/x", 3);
        t.file("sub/.hidden/y", 3);
        t.file(".dotfile", 3);
        let g = gather(root, &root.join("migration"), MAX_INPUTS);
        assert_eq!(
            shown(&g),
            [
                "sample:text",
                "sample:rand",
                "sample:empty",
                "migration/inputs/mine.md",
                ".dotfile",
                "a/b.txt",
                "a/z.txt",
                "b.txt",
            ]
        );
        assert_eq!((g.found, g.left_out, g.too_large), (8, 0, 0));
        // One of them is the person's own, and the words name its folder.
        assert_eq!(g.own, 1);
        assert_eq!(
            own_words(root, &root.join("migration"), g.own),
            "1 file of your own, from migration/inputs/"
        );
        // A dotted file's run name is made plain; the others keep theirs.
        let names: Vec<&str> = g.inputs.iter().map(|i| i.run_name.as_str()).collect();
        assert_eq!(names[4], "f.dotfile");
        assert_eq!(names[7], "b.txt");
        assert_eq!(g.inputs[7].bytes().unwrap(), b"aaa");
    }

    #[test]
    fn a_tools_ledger_inputs_come_from_its_own_folder_and_nothing_is_created() {
        let t = Tmp::new("tool");
        let root = &t.0;
        let ledger = root.join("migration/tools/t-x");
        t.file("migration/tools/t-x/inputs/deep/er/one", 1);
        // A file in the project-wide folder is not this program's: the
        // words name the folder that is (zstd, 2026-12-19).
        t.file("migration/inputs/elsewhere", 1);
        let g = gather(root, &ledger, MAX_INPUTS);
        assert_eq!(shown(&g)[3], "migration/tools/t-x/inputs/deep/er/one");
        assert_eq!(g.own, 1);
        assert_eq!(
            own_words(root, &ledger, 0),
            "no file of your own (put some in migration/tools/t-x/inputs/ to run them too)"
        );
        assert_eq!(
            own_words(root, &ledger, 1_200),
            "1,200 files of your own, from migration/tools/t-x/inputs/"
        );
        // A cap that cuts into the person's files cuts the count too.
        assert_eq!(gather(root, &ledger, 3).own, 0);
        assert_eq!(g.inputs.len(), 4);
        // No inputs folder: none, and none is made.
        let t2 = Tmp::new("none");
        let g = gather(&t2.0, &t2.0.join("migration"), MAX_INPUTS);
        assert_eq!(g.inputs.len(), 3);
        assert!(!t2.0.join("migration/inputs").exists());
    }

    #[test]
    fn the_caps_leave_out_the_last_and_count_the_too_large() {
        let t = Tmp::new("caps");
        let root = &t.0;
        t.file("big", (MAX_PROJECT_INPUT_BYTES + 1) as usize);
        t.file("edge", MAX_PROJECT_INPUT_BYTES as usize);
        // Over the project's cap, under the person's: taken from inputs/.
        t.file(
            "migration/inputs/big",
            (MAX_PROJECT_INPUT_BYTES + 1) as usize,
        );
        for i in 0..5 {
            t.file(&format!("f{i}"), 1);
        }
        let g = gather(root, &root.join("migration"), 6);
        assert_eq!(g.too_large, 1);
        assert_eq!(g.found, 3 + 1 + 1 + 5);
        assert_eq!(g.left_out, 4);
        assert_eq!(
            shown(&g),
            [
                "sample:text",
                "sample:rand",
                "sample:empty",
                "migration/inputs/big",
                "edge",
                "f0"
            ]
        );
        // The cap never passes the most a check runs.
        assert_eq!(
            gather(root, &root.join("migration"), 1_000_000)
                .inputs
                .len(),
            10
        );
    }

    #[test]
    fn a_link_is_never_followed_nor_taken() {
        let t = Tmp::new("links");
        let root = &t.0;
        let outside = Tmp::new("links-outside");
        outside.file("secret", 3);
        outside.file("dir/inner", 3);
        t.file("real", 3);
        symlink(outside.0.join("secret"), root.join("to-secret")).unwrap();
        symlink(outside.0.join("dir"), root.join("to-dir")).unwrap();
        symlink(root.join("real"), root.join("to-real")).unwrap();
        std::fs::create_dir_all(root.join("migration")).unwrap();
        symlink(outside.0.join("dir"), root.join("migration/inputs")).unwrap();
        let g = gather(root, &root.join("migration"), MAX_INPUTS);
        assert_eq!(&shown(&g)[3..], ["real"]);
        // A file swapped for a link after the walk is refused at its read.
        std::fs::remove_file(root.join("real")).unwrap();
        symlink(outside.0.join("secret"), root.join("real")).unwrap();
        assert!(g.inputs[3].bytes().is_err());
    }

    #[test]
    fn run_names_are_plain() {
        use std::ffi::OsStr;
        assert_eq!(run_name(OsStr::new("spec.txt")), "spec.txt");
        assert_eq!(run_name(OsStr::new("my file.md")), "my file.md");
        assert_eq!(run_name(OsStr::new(".travis.yml")), "f.travis.yml");
        assert_eq!(run_name(OsStr::new("-rf")), "f-rf");
        assert_eq!(run_name(OsStr::new("a\u{1b}b")), "a_b");
        assert_eq!(
            run_name(OsStr::new(&"x".repeat(300))).len(),
            MAX_RUN_NAME_BYTES
        );
    }

    fn scenario(feature: &str, id: &str, args: &[&str], stdout: Stdout) -> Scenario {
        Scenario {
            feature: feature.into(),
            id: id.into(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
            input: None,
            stdin: None,
            files: Vec::new(),
            stdout,
            env: BTreeMap::new(),
        }
    }

    /// A scenario that sets a variable is a way of its own, said with it;
    /// the same arguments without one stay the whole program's way.
    #[test]
    fn a_scenarios_variables_make_a_way_of_their_own() {
        let mut leveled = scenario("level", "nine", &["-c", "{input}"], Stdout::Pipe);
        leveled.env.insert("LEVEL".into(), "9".into());
        let same = scenario("level", "none", &["-c", "{input}"], Stdout::Pipe);
        let (ways, left_out) = shapes(&["-c".to_string()], &[leveled, same]);
        assert_eq!((ways.len(), left_out), (2, 0));
        assert_eq!(ways[0].from, [WHOLE_PROGRAM_FROM, "level/none"]);
        assert_eq!(ways[1].words(), "LEVEL=9 -c");
        assert_eq!(ways[1].variables(), [("LEVEL", "9")]);
        // A report without the key reads, and writes, as it did.
        let json = serde_json::to_string(&ways[0]).expect("json");
        assert!(!json.contains("env"), "{json}");
        assert_eq!(serde_json::from_str::<Shape>(&json).expect("read"), ways[0]);
    }

    #[test]
    fn shapes_are_the_whole_program_flags_then_each_scenario_with_an_input_once() {
        let scenarios = vec![
            scenario("gzip", "text", &["-c", "{input}"], Stdout::Pipe),
            scenario("help", "h", &["-h"], Stdout::Pipe),
            scenario("zlib", "text", &["--zlib", "-c", "{input}"], Stdout::Pipe),
            scenario("zlib", "file", &["--zlib", "-c", "{input}"], Stdout::File),
            scenario("zlib", "again", &["--zlib", "-c", "{input}"], Stdout::Pipe),
        ];
        let (shapes, left_out) = shapes(&["-c".to_string()], &scenarios);
        assert_eq!(left_out, 0);
        let got: Vec<(Vec<String>, &str, Vec<String>)> = shapes
            .iter()
            .map(|s| (s.args.clone(), s.stdout.as_str(), s.from.clone()))
            .collect();
        let v = |xs: &[&str]| xs.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                (
                    v(&["-c", "{input}"]),
                    "pipe",
                    v(&["whole-program", "gzip/text"])
                ),
                (
                    v(&["--zlib", "-c", "{input}"]),
                    "pipe",
                    v(&["zlib/text", "zlib/again"])
                ),
                (v(&["--zlib", "-c", "{input}"]), "file", v(&["zlib/file"])),
            ]
        );
        assert_eq!(shapes[1].argv("spec.txt"), v(&["--zlib", "-c", "spec.txt"]));
        assert_eq!(shapes[1].words(), "--zlib -c");
        assert_eq!(shapes[2].stdout(), Stdout::File);
        // No flags at all: the input alone.
        let (bare, _) = super::shapes(&[], &[]);
        assert_eq!(bare[0].args, v(&["{input}"]));
        assert_eq!(bare[0].words(), "no flags");
    }

    #[test]
    fn shapes_stop_at_the_cap() {
        let scenarios: Vec<Scenario> = (0..55)
            .map(|i| {
                let flag = format!("--f{i}");
                scenario("f", &format!("s{i}"), &[&flag, "{input}"], Stdout::Pipe)
            })
            .collect();
        // The whole-program check's and 48 more; 7 did not fit.
        let (ways, left_out) = shapes(&[], &scenarios);
        assert_eq!((ways.len(), left_out), (49, 7));
        // As many as a features file may hold all fit.
        let (ways, left_out) = shapes(&[], &scenarios[..48]);
        assert_eq!((ways.len(), left_out), (49, 0));
    }

    fn report(pieces: &[(&str, &str)]) -> Report {
        Report {
            schema: SCHEMA_NAME.into(),
            schema_version: SCHEMA_VERSION,
            ran_at: "2026-12-13T00:00:00Z".into(),
            programs: Programs {
                c: "blake3:c".into(),
                mixed: Some("blake3:m".into()),
            },
            pieces: pieces
                .iter()
                .map(|(u, r)| Piece {
                    unit: (*u).into(),
                    rust: (*r).into(),
                    in_use: "rust".into(),
                })
                .collect(),
            mixed_link: None,
            run_timeout_secs: RUN_TIMEOUT_SECS,
            shapes: super::shapes(&["-c".into()], &[]).0,
            shapes_left_out: 0,
            counts: Counts::default(),
            differences: Vec::new(),
            named: None,
            no_library: Vec::new(),
            plan_pieces: None,
            stay_c: 0,
        }
    }

    #[test]
    fn a_report_is_out_of_date_once_a_pieces_rust_changes() {
        let now = |xs: &[(&str, &str)]| -> Vec<(String, String)> {
            xs.iter()
                .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                .collect()
        };
        let r = report(&[("u-a", "blake3:1"), ("u-b", "blake3:2")]);
        assert_eq!(
            state(Path::new("/nowhere"), None, &now(&[("u-a", "blake3:1")])),
            State::None
        );
        assert_eq!(
            state(
                Path::new("/nowhere"),
                Some(&r),
                &now(&[("u-a", "blake3:1"), ("u-b", "blake3:2")])
            ),
            State::Fresh
        );
        // A piece's Rust changed.
        assert_eq!(
            state(
                Path::new("/nowhere"),
                Some(&r),
                &now(&[("u-a", "blake3:1"), ("u-b", "blake3:3")])
            ),
            State::OutOfDate
        );
        // A piece came into Rust, or left it.
        assert_eq!(
            state(
                Path::new("/nowhere"),
                Some(&r),
                &now(&[
                    ("u-a", "blake3:1"),
                    ("u-b", "blake3:2"),
                    ("u-c", "blake3:4")
                ])
            ),
            State::OutOfDate
        );
        assert_eq!(
            state(
                Path::new("/nowhere"),
                Some(&r),
                &now(&[("u-a", "blake3:1")])
            ),
            State::OutOfDate
        );
    }

    #[test]
    fn a_report_round_trips_through_its_file() {
        let t = Tmp::new("load");
        std::fs::create_dir_all(t.0.join("migration")).unwrap();
        let ledger = Ledger::at(t.0.clone(), t.0.join("migration"));
        assert!(load(&ledger).is_none());
        let r = report(&[("u-a", "blake3:1")]);
        crate::ledger::write_atomic(&report_path(&ledger), &r.to_bytes().unwrap()).unwrap();
        assert_eq!(load(&ledger), Some(r.clone()));
        // A newer schema is not read.
        let newer = Report {
            schema_version: SCHEMA_VERSION + 1,
            ..r
        };
        crate::ledger::write_atomic(&report_path(&ledger), &newer.to_bytes().unwrap()).unwrap();
        assert!(load(&ledger).is_none());
    }

    #[test]
    fn an_excerpt_is_bounded_and_printable() {
        assert_eq!(excerpt(b"", 0), "(empty)");
        assert_eq!(
            excerpt(b"ab\ncd\t\\\x01\xff", 0),
            "ab\\ncd\\t\\\\\\x01\\xff"
        );
        let long: Vec<u8> = (0..200u8).map(|i| b'a' + i % 26).collect();
        let e = excerpt(&long, 100);
        assert!(e.starts_with('…') && e.ends_with('…'), "{e}");
        assert_eq!(e.chars().count(), EXCERPT_BEFORE + EXCERPT_AFTER + 2);
        // Past the end: the tail.
        let e = excerpt(b"hello", 99);
        assert_eq!(e, "hello");
        // Every byte value comes out printable.
        let all: Vec<u8> = (0..=255u8).collect();
        for at in [0, 100, 255] {
            assert!(excerpt(&all, at)
                .chars()
                .all(|c| c == '…' || (' '..='~').contains(&c)));
        }
    }

    #[test]
    fn the_summary_says_agreement_or_the_first_difference() {
        let mut r = report(&[("u-xml", "blake3:1")]);
        r.counts = Counts {
            inputs_run: 713,
            runs: 17_825,
            identical: 17_822,
            identical_both_error: 412,
            skipped: [("c-timed-out".to_string(), 3)].into_iter().collect(),
            ..Counts::default()
        };
        r.shapes = (0..25)
            .map(|i| Shape {
                args: vec![format!("-{i}"), "{input}".into()],
                stdout: "pipe".into(),
                stdin: None,
                files: Vec::new(),
                from: vec![],
                env: Default::default(),
                one_result: None,
                counts: None,
            })
            .collect();
        assert_eq!(
            summary_line(&r),
            "inputs check: 17,825 runs (713 inputs, 25 ways): the Rust program and the C program \
             agree on every one that could be compared (412 ended with an error on both sides; 3 \
             skipped: the C program did not finish in 10 s)"
        );
        let mut whole = r.clone();
        whole.counts.skipped.clear();
        assert_eq!(
            summary_line(&whole),
            "inputs check: 17,825 runs (713 inputs, 25 ways): the Rust program and the C program \
             agree on every one (412 ended with an error on both sides)"
        );
        r.counts.different = 3;
        r.shapes[0].args = vec!["-t".into(), "xml".into(), "{input}".into()];
        r.differences.push(Difference {
            shape: 0,
            args: r.shapes[0].args.clone(),
            input: "test/spec.txt".into(),
            parts: vec![Part {
                what: "stdout".into(),
                offset: Some(1204),
                c: "a".into(),
                rust: "b".into(),
            }],
        });
        r.named = Some(Named {
            tried: vec![],
            goes_away_with: vec!["u-xml".into()],
            not_tried: 0,
        });
        assert_eq!(
            summary_line(&r),
            "inputs check: 3 of 17,825 runs differ. First: -t xml on test/spec.txt (stdout \
             differs at byte 1,204). It goes away when u-xml is C again."
        );
        r.named = Some(Named {
            tried: vec![],
            goes_away_with: vec![],
            not_tried: 0,
        });
        assert!(summary_line(&r).ends_with("It stays whichever one piece is C again."));
        r.mixed_link = Some("\nUndefined symbols: _x\n".into());
        assert_eq!(
            summary_line(&r),
            "inputs check: the program with its Rust pieces does not link, so nothing was run: \
             Undefined symbols: _x"
        );
    }

    /// zstd (2026-12-19): with 3 of 30 pieces in Rust the check said "the
    /// Rust program and the C program agree", as for a finished program. When
    /// not every piece of the plan is in Rust it names what it compared, with
    /// the count; a finished program's words stay, and so do a report's that
    /// does not say how many pieces the plan holds.
    #[test]
    fn a_program_partly_in_rust_is_named_as_it_stands() {
        let mut r = report(&[("u-xml", "blake3:1"), ("u-io", "blake3:2")]);
        r.counts = Counts {
            inputs_run: 10,
            runs: 20,
            identical: 20,
            ..Counts::default()
        };
        r.shapes = vec![Shape {
            args: vec!["{input}".into()],
            stdout: "pipe".into(),
            stdin: None,
            files: Vec::new(),
            from: vec![],
            env: Default::default(),
            one_result: None,
            counts: None,
        }];
        let finished = "inputs check: 20 runs (10 inputs, 1 way): the Rust program and the C \
                        program agree on every one";
        assert_eq!(summary_line(&r), finished);
        r.plan_pieces = Some(2);
        assert_eq!(summary_line(&r), finished);
        // Every counted piece in Rust, and one outside the count that stays
        // C: no Rust program either.
        r.stay_c = 1;
        assert_eq!(
            summary_line(&r),
            "inputs check: 20 runs (10 inputs, 1 way): the program as it stands (2 of 2 pieces \
             in Rust; 1 more stays C) and the all-C program agree on every one"
        );
        r.counts.different = 2;
        assert_eq!(
            summary_line(&r),
            "inputs check: 2 of 20 runs differ between the program as it stands (2 of 2 pieces \
             in Rust; 1 more stays C) and the all-C program."
        );
        r.counts.different = 0;
        let text = String::from_utf8(r.to_bytes().unwrap()).unwrap();
        assert!(
            text.contains("\"plan_pieces\": 2,\n  \"stay_c\": 1\n"),
            "{text}"
        );
        r.stay_c = 0;
        let text = String::from_utf8(r.to_bytes().unwrap()).unwrap();
        assert!(!text.contains("stay_c"), "{text}");
        r.plan_pieces = Some(30);
        assert_eq!(
            summary_line(&r),
            "inputs check: 20 runs (10 inputs, 1 way): the program as it stands (2 of 30 pieces \
             in Rust) and the all-C program agree on every one"
        );
        r.counts.skipped.insert("c-crashed".into(), 1);
        assert!(
            summary_line(&r).contains(
                "(2 of 30 pieces in Rust) and the all-C program agree on every one that could be \
                 compared (1 skipped: "
            ),
            "{}",
            summary_line(&r)
        );
        r.counts.skipped.clear();
        // A piece whose Rust did not build is counted as C.
        r.pieces[1].in_use = "c".into();
        assert!(summary_line(&r).contains("(1 of 30 pieces in Rust)"));
        r.counts.different = 2;
        assert_eq!(
            summary_line(&r),
            "inputs check: 2 of 20 runs differ between the program as it stands (1 of 30 pieces \
             in Rust) and the all-C program."
        );
        // Recorded only when given.
        let text = String::from_utf8(r.to_bytes().unwrap()).unwrap();
        assert!(text.contains("\"plan_pieces\": 30"), "{text}");
        r.plan_pieces = None;
        let text = String::from_utf8(r.to_bytes().unwrap()).unwrap();
        assert!(!text.contains("plan_pieces"), "{text}");
        // Such a report counts no pieces, yet one of its own was C.
        r.counts.different = 0;
        assert!(
            summary_line(&r)
                .ends_with(": the program as it stands and the all-C program agree on every one"),
            "{}",
            summary_line(&r)
        );
        // Nothing compared is no agreement, whether runs were skipped or none
        // was made.
        r.counts = Counts {
            inputs_run: 1,
            runs: 2,
            skipped: [("c-crashed".to_string(), 2)].into(),
            ..Counts::default()
        };
        let line = summary_line(&r);
        assert!(
            line.contains(": no run could be compared (2 skipped"),
            "{line}"
        );
        r.counts = Counts::default();
        assert_eq!(
            summary_line(&r),
            "inputs check: 0 runs (0 inputs, 1 way): no run was made"
        );
    }

    #[test]
    fn why_no_piece_is_named_names_the_pieces_without_a_library() {
        let mut r = report(&[("u-a", "1")]);
        assert_eq!(unnamed_words(&r), None);
        assert!(!String::from_utf8(r.to_bytes().unwrap())
            .unwrap()
            .contains("no_library"));
        let ids = |n: usize| (1..=n).map(|i| format!("u-{i}")).collect::<Vec<_>>();
        r.no_library = ids(2);
        assert_eq!(
            unnamed_words(&r).unwrap(),
            "Which piece is behind the first difference could not be found: the Rust of u-1 and \
             u-2 did not build as libraries of their own, so the trial programs that look for it \
             would hold their C. Verify them, or run the check again."
        );
        r.no_library = ids(5);
        assert!(unnamed_words(&r)
            .unwrap()
            .contains("the Rust of u-1, u-2, u-3, u-4 and u-5 did"));
        r.no_library = ids(7);
        assert!(unnamed_words(&r)
            .unwrap()
            .contains("the Rust of u-1, u-2, u-3, u-4, u-5 and 2 more did"));
    }

    /// The name an older report gives may be wrong only when all four hold.
    #[test]
    fn a_name_may_be_wrong_when_the_start_is_named_and_another_piece_is_c() {
        let mut old = report(&[("u-a", "1"), ("u-b", "2"), ("u-main", "3")]);
        old.pieces[0].in_use = "c".into();
        old.counts.different = 1;
        old.named = Some(Named {
            tried: vec![],
            goes_away_with: vec!["u-main".into()],
            not_tried: 0,
        });
        assert!(name_may_be_wrong(&old, "u-main"));
        let without = |change: fn(&mut Report)| {
            let mut r = old.clone();
            change(&mut r);
            name_may_be_wrong(&r, "u-main")
        };
        // The program did not link.
        assert!(!without(|r| r.mixed_link = Some("ld: nope".into())));
        // The start is not among its pieces: it was C in the program.
        assert!(!without(|r| r.pieces.truncate(2)));
        // No other piece is C.
        assert!(!without(|r| r.pieces[0].in_use = "rust".into()));
        // Another piece is named, or none.
        assert!(!without(|r| {
            r.named.as_mut().unwrap().goes_away_with = vec!["u-b".into()]
        }));
        assert!(!without(|r| r.named = None));
    }

    #[test]
    fn several_skip_reasons_are_each_counted() {
        let counts = Counts {
            skipped: [("c-crashed".to_string(), 2), ("c-timed-out".to_string(), 1)]
                .into_iter()
                .collect(),
            ..Counts::default()
        };
        assert_eq!(
            skipped_words(&counts),
            "3 skipped: 1 the C program did not finish in 10 s, 2 the C program crashed"
        );
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }

    /// A report made of a features file without `stdin` holds, byte for byte,
    /// what it held before the key existed: written out here by hand.
    #[test]
    fn a_report_without_the_stdin_key_is_written_as_it_was() {
        let features = crate::features::parse(
            "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
             [[scenario]]\nfeature = \"f\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\n\
             input = \"sample:text\"\n\
             [[scenario]]\nfeature = \"f\"\nid = \"help\"\nargs = [\"-h\"]\n\
             [[scenario]]\nfeature = \"f\"\nid = \"nine\"\nargs = [\"-c\", \"{input}\"]\n\
             input = \"sample:rand\"\nstdout = \"file\"\nenv = { LEVEL = \"9\" }\n",
            Path::new("features.toml"),
            "migration",
        )
        .expect("a features file");
        let (ways, left_out) = shapes(&["-c".to_string()], &features.scenarios);
        let mut report = agreeing(2, &[None, None]);
        report.shapes = ways;
        report.shapes_left_out = left_out;
        report.shapes[1].one_result = Some(false);
        report.shapes[1].counts = Some(WayCounts {
            runs: 2,
            identical: 1,
            different: 1,
            ..WayCounts::default()
        });
        let text = r#"{
  "schema": "ruharness-inputs-check",
  "schema_version": 1,
  "ran_at": "2026-12-14T00:00:00Z",
  "programs": {
    "c": "blake3:c",
    "mixed": "blake3:m"
  },
  "pieces": [],
  "mixed_link": null,
  "run_timeout_secs": 10,
  "shapes": [
    {
      "args": [
        "-c",
        "{input}"
      ],
      "stdout": "pipe",
      "from": [
        "whole-program",
        "f/text"
      ]
    },
    {
      "args": [
        "-c",
        "{input}"
      ],
      "stdout": "file",
      "env": {
        "LEVEL": "9"
      },
      "from": [
        "f/nine"
      ],
      "one_result": false,
      "counts": {
        "runs": 2,
        "identical": 1,
        "identical_both_error": 0,
        "skipped": 0,
        "different": 1
      }
    }
  ],
  "shapes_left_out": 0,
  "counts": {
    "inputs_found": 2,
    "inputs_run": 2,
    "inputs_left_out": 0,
    "inputs_too_large": 0,
    "inputs_count_stopped": false,
    "runs": 4,
    "identical": 4,
    "identical_both_error": 0,
    "skipped": {},
    "different": 0
  },
  "differences": [],
  "named": null
}
"#;
        assert_eq!(
            String::from_utf8(report.to_bytes().expect("bytes")).expect("text"),
            text
        );
        assert_eq!(serde_json::from_str::<Report>(text).expect("reads"), report);
    }

    fn beside(files: &[&str]) -> Vec<Beside> {
        files
            .iter()
            .map(|f| Beside::new(crate::features::Input::from(f.to_string())))
            .collect()
    }

    /// Forms that differ only in the files beside the input, or only in what
    /// those hold, are forms of their own, and no two are shown alike.
    #[test]
    fn the_files_beside_an_input_make_a_way_of_their_own() {
        let with = |id: &str, files: &[&str]| Scenario {
            files: beside(files),
            ..scenario("zip", id, &["-c", "{input}"], Stdout::Pipe)
        };
        let piped = Scenario {
            stdin: Some(Stdin::Pipe),
            ..with("piped", &["a/x.dict"])
        };
        let scenarios = [
            with("one", &["a/x.dict"]),
            with("again", &["a/x.dict"]),
            with("two", &["a/x.dict", "sample:rand"]),
            piped,
            // It has no input to take many of.
            Scenario {
                args: vec!["--train".into()],
                ..with("train", &["a/x.dict"])
            },
        ];
        let (ways, _) = shapes(&["-c".to_string()], &scenarios);
        let from: Vec<String> = ways.iter().map(|w| w.from.join(" ")).collect();
        assert_eq!(
            from,
            ["whole-program", "zip/one zip/again", "zip/two", "zip/piped"]
        );
        assert_eq!(
            ways.iter().map(Shape::words).collect::<Vec<_>>(),
            [
                "-c",
                "-c (with a/x.dict in its folder)",
                "-c (with a/x.dict and the sample sample_rand.bin in its folder)",
                "-c (standard input from a pipe; with a/x.dict in its folder)",
            ]
        );
        for (i, a) in ways.iter().enumerate() {
            for (j, b) in ways.iter().enumerate() {
                assert_eq!(a.same_way(b), i == j);
            }
        }
        // As a report holds it: the digest of the bytes, and none of a file
        // that could not be read.
        let mut held = ways[2].clone();
        held.files[1] = Beside::of(held.files[1].file.clone(), &Ok(b"xyz".to_vec()));
        let json = serde_json::to_string(&held).expect("json");
        assert_eq!(
            json,
            format!(
                r#"{{"args":["-c","{{input}}"],"stdout":"pipe","files":[{{"file":"a/x.dict"}},{{"file":"sample:rand","hash":"{}"}}],"from":["zip/two"]}}"#,
                crate::hash::bytes_hash(b"xyz")
            )
        );
        assert_eq!(serde_json::from_str::<Shape>(&json).expect("read"), held);
        assert!(!held.same_way(&ways[2]), "other bytes");
        assert!(held.same_but_bytes(&ways[2]));
        assert!(!ways[1].same_but_bytes(&ways[2]), "other names");
    }

    /// A way with a file that could not be used is counted as one that was
    /// not run.
    #[test]
    fn a_way_without_its_file_is_not_counted_as_run() {
        let mut r = agreeing(2, &[None, None]);
        r.counts.runs = 4;
        r.counts.skipped.insert("file-unusable".into(), 2);
        r.shapes[1].files = beside(&["sample:rand"]);
        assert_eq!((ways_run(&r).len(), not_run_words(&r)), (2, String::new()));
        r.shapes[1].files.extend(beside(&["a/x.dict"]));
        assert_eq!(ways_run(&r), [&r.shapes[0]]);
        let line = summary_line(&r);
        assert!(
            line.starts_with("inputs check: 4 runs (2 inputs, 2 ways, 1 of them not run): "),
            "{line}"
        );
    }

    /// An input that has the name of a file beside it gets another, `f` in
    /// front, until it has one of its own.
    #[test]
    fn an_input_never_takes_the_name_of_a_file_beside_it() {
        let way = |files: &[&str]| Shape {
            files: beside(files),
            ..shapes(&[], &[]).0[0].clone()
        };
        assert_eq!(way(&[]).run_name("a.txt"), "a.txt");
        assert_eq!(way(&["d/b.txt"]).run_name("a.txt"), "a.txt");
        assert_eq!(way(&["d/a.txt"]).run_name("a.txt"), "fa.txt");
        assert_eq!(way(&["d/a.txt"]).argv("fa.txt"), ["fa.txt"]);
        assert_eq!(way(&["d/a.txt", "d/fa.txt"]).run_name("a.txt"), "ffa.txt");
        // A Mac's folder holds one of the two.
        assert_eq!(way(&["d/A.TXT"]).run_name("a.txt"), "fa.txt");
        assert_eq!(way(&["d/K"]).run_name("\u{212a}"), "f\u{212a}");
    }

    /// A report is of the files its runs put beside the inputs, too: once one
    /// holds other bytes, or cannot be read, it is out of date. One without
    /// such runs is held to the pieces alone.
    #[test]
    fn a_report_goes_out_of_date_with_a_file_beside_the_inputs() {
        let root = Tmp::new("beside-state");
        let file = root.0.join("x.dict");
        std::fs::write(&file, "one").unwrap();
        let mut r = report(&[("u-a", "blake3:1")]);
        let now = [("u-a".to_string(), "blake3:1".to_string())];
        let is = |r: &Report| state(&root.0, Some(r), &now);
        assert_eq!(is(&r), State::Fresh);
        let sample = beside(&["sample:rand"]).remove(0);
        r.shapes = vec![Shape {
            files: vec![sample, beside(&["x.dict"])[0].now(&root.0)],
            ..shapes(&[], &[]).0[0].clone()
        }];
        let r: Report = serde_json::from_slice(&r.to_bytes().unwrap()).unwrap();
        assert_eq!(is(&r), State::Fresh);
        std::fs::write(&file, "two").unwrap();
        assert_eq!(is(&r), State::OtherFiles);
        assert_eq!(
            state(&root.0, Some(&r), &[]),
            State::OutOfDate,
            "the pieces first"
        );
        // What became of them is told whatever became of the pieces.
        let same = FilesSince::default();
        let since = |r: &Report| files_since(&root.0, r);
        assert_eq!(since(&r), FilesSince { changed: 1, ..same });
        std::fs::write(&file, "one").unwrap();
        assert_eq!((is(&r), since(&r)), (State::Fresh, same));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(is(&r), State::OtherFiles);
        assert_eq!(since(&r), FilesSince { gone: 1, ..same });
        std::fs::create_dir(&file).unwrap();
        assert_eq!(is(&r), State::OtherFiles);
        assert_eq!(
            since(&r),
            FilesSince {
                unusable: 1,
                ..same
            }
        );
    }

    /// A file that could not be used when the check ran is as it was until it
    /// can be; one that several ways name is one file.
    #[test]
    fn a_file_that_could_not_be_used_then_and_can_be_now_is_another() {
        let root = Tmp::new("beside-came");
        let file = root.0.join("x.dict");
        let way = || Shape {
            files: vec![beside(&["x.dict"])[0].now(&root.0)],
            ..shapes(&[], &[]).0[0].clone()
        };
        let mut r = report(&[]);
        r.shapes = vec![way(), way()];
        let r: Report = serde_json::from_slice(&r.to_bytes().unwrap()).unwrap();
        assert!(!r.shapes[0].was_run());
        let is = || (state(&root.0, Some(&r), &[]), files_since(&root.0, &r));
        let same = FilesSince::default();
        assert_eq!(is(), (State::Fresh, same));
        std::fs::create_dir(&file).unwrap();
        assert_eq!(is(), (State::Fresh, same), "it cannot be used still");
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, "one").unwrap();
        assert_eq!(is(), (State::OtherFiles, FilesSince { usable: 1, ..same }));
    }

    /// Two files of one name and the same bytes in different folders make two
    /// ways: the report holds both, so that a change of either is seen.
    #[test]
    fn a_file_that_lies_elsewhere_makes_another_way() {
        let root = Tmp::new("beside-two-folders");
        for folder in ["a", "b"] {
            std::fs::create_dir(root.0.join(folder)).unwrap();
            std::fs::write(root.0.join(folder).join("x.dict"), "one").unwrap();
        }
        let with = |id: &str, file: &str| Scenario {
            files: vec![beside(&[file])[0].now(&root.0)],
            ..scenario("zip", id, &["-c", INPUT_ARG], Stdout::Pipe)
        };
        let (one, two) = (with("one", "a/x.dict"), with("two", "b/x.dict"));
        assert_eq!(one.files[0].hash, two.files[0].hash);
        let (ways, _) = shapes(&["-c".to_string()], &[one, two]);
        assert_eq!(
            ways.iter().map(Shape::words).collect::<Vec<_>>(),
            [
                "-c",
                "-c (with a/x.dict in its folder)",
                "-c (with b/x.dict in its folder)",
            ]
        );
        let mut r = report(&[]);
        r.shapes = ways;
        let r: Report = serde_json::from_slice(&r.to_bytes().unwrap()).unwrap();
        let is = || state(&root.0, Some(&r), &[]);
        assert_eq!(is(), State::Fresh);
        std::fs::write(root.0.join("b/x.dict"), "two").unwrap();
        assert_eq!(is(), State::OtherFiles);
    }

    /// Forms that differ only in how the input is given are forms of their
    /// own, and no two of them are shown alike.
    #[test]
    fn an_input_on_standard_input_makes_a_way_of_its_own() {
        let on = |id: &str, stdin: Stdin| Scenario {
            stdin: Some(stdin),
            ..scenario("cat", id, &["-c"], Stdout::Pipe)
        };
        let scenarios = [
            on("file", Stdin::File),
            on("pipe", Stdin::Pipe),
            on("again", Stdin::Pipe),
            // It has no input.
            scenario("help", "c", &["-c"], Stdout::Pipe),
        ];
        let (ways, left_out) = shapes(&["-c".to_string()], &scenarios);
        assert_eq!(left_out, 0);
        let from: Vec<&[String]> = ways.iter().map(|w| w.from.as_slice()).collect();
        assert_eq!(
            from,
            [
                &["whole-program".to_string()][..],
                &["cat/file".to_string()],
                &["cat/pipe".to_string(), "cat/again".to_string()],
            ]
        );
        assert_eq!(
            ways.iter().map(Shape::words).collect::<Vec<_>>(),
            [
                "-c",
                "-c (standard input from a file)",
                "-c (standard input from a pipe)"
            ]
        );
        assert_eq!(ways[2].argv("spec.txt"), ["-c"]);
        assert!(!ways[1].same_way(&ways[2]));
        let bare = Shape {
            args: Vec::new(),
            ..ways[2].clone()
        };
        assert_eq!(bare.words(), "no flags (standard input from a pipe)");
        // As a report holds it.
        let json = serde_json::to_string(&ways[1]).expect("json");
        assert_eq!(
            json,
            r#"{"args":["-c"],"stdout":"pipe","stdin":"file","from":["cat/file"]}"#
        );
        assert_eq!(serde_json::from_str::<Shape>(&json).expect("read"), ways[1]);
        // The sentences that name a way.
        let mut report = agreeing(5, &[Some(false), Some(false), Some(true)]);
        report.shapes[2] = Shape {
            one_result: Some(true),
            ..ways[2].clone()
        };
        assert_eq!(
            one_result_remark(&report).as_deref(),
            Some(
                "run with -c (standard input from a pipe), every input gave the same output: the \
                 program does not seem to read its input that way"
            )
        );
        let differs = Difference {
            shape: 2,
            args: vec!["-c".into()],
            input: "test/spec.txt".into(),
            parts: vec![Part {
                what: "stdout".into(),
                offset: Some(3),
                c: "a".into(),
                rust: "b".into(),
            }],
        };
        assert_eq!(
            difference_words(&report, &differs),
            "-c (standard input from a pipe) on test/spec.txt (stdout differs at byte 3)"
        );
    }
}
