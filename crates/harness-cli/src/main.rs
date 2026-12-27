//! The `harness` binary (docs/SCHEMAS.md "CLI contract").
//!
//! Exit codes: 0 ok/green · 1 harness error (including stale refusals) ·
//! 2 usage error (clap's own) · 10 oracle red.

#![forbid(unsafe_code)]

mod allow;
mod behind;
mod bench;
mod build;
mod demo;
mod demo_program;
mod doctor;
mod drop_try;
mod export;
mod features;
mod gen_driver;
mod hand_edit;
mod inputs;
mod missed;
mod own_tests;
mod perf;
mod project;
mod project_accept;
mod project_ask;
mod promote;
mod reply_size;
mod report;
mod revise;
mod run;
mod speed;
mod varies;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use harness_core::adopt;
use harness_core::attempts;
use harness_core::ledger::Ledger;
use harness_core::ledger::WriterLock;
use harness_core::traits::OracleStrategy;
use harness_core::{hash, plan, planner, Error, Facts, Plan, TargetContext, UnitStatus};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Exit code for a red oracle verdict (distinct from clap's usage code 2).
pub(crate) const EXIT_ORACLE_RED: u8 = harness_core::error::EXIT_RED;

#[derive(Parser)]
#[command(
    name = "harness",
    version,
    about = "Move a C program to Rust piece by piece, each piece checked against the C",
    after_help = AFTER_HELP
)]
struct Cli {
    /// Machine-readable events on stdout, one JSON object a line
    #[arg(long, global = true)]
    json: bool,
    /// Trust the results already in this folder (made on another computer, or downloaded)
    #[arg(long, global = true)]
    adopt: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

/// `--json`'s long help, on every command's `--help` (see [`cli_command`]).
const JSON_LONG_HELP: &str = "\
Machine-readable events on stdout, one JSON object a line; the words for people go to stderr

Machine-readable events on stdout (newline-delimited JSON, `ruharness-events`); human logs stay on \
stderr";

/// `--adopt`'s long help, on every command's `--help` (see [`cli_command`]).
const ADOPT_LONG_HELP: &str = "\
Trust the migration results already in this folder (made on another computer, or downloaded)

Trust the migration results already in this folder (made on another computer, or shipped in a \
download) from now on, on this computer: the harness will build and run the code they hold — \
drivers, Rust crates, features and workloads — in the sandbox. Deletes their build folders (the \
project's and each tool's), writes a fresh token and records the time; `state status` and the \
cockpit mark each verdict that came with them \"made elsewhere\" until `harness verify` runs it \
here. Needed once per checkout (a copy or another worktree of the project is asked again)";

/// The command line as `main` reads it: [`Cli`]'s, with the long help of
/// `--json` and `--adopt` on every command but the top one. An option with a
/// long help turns clap's `--help` into its long layout, an option a page;
/// so `harness --help` stays one line an entry, and `harness <command>
/// --help` still says it all (a command's own copy of a global option is
/// kept: clap does not propagate over it).
fn cli_command() -> clap::Command {
    let top = <Cli as clap::CommandFactory>::command();
    let long = |id: &str, text: &'static str| {
        top.get_arguments()
            .find(|a| a.get_id() == id)
            .expect("a global option of Cli")
            .clone()
            .long_help(text)
    };
    let (json, adopt) = (long("json", JSON_LONG_HELP), long("adopt", ADOPT_LONG_HELP));
    top.mut_subcommands(|sc| sc.arg(json.clone()).arg(adopt.clone()))
}

/// `--target` and `--tool`, on every subcommand that opens a target
/// (docs/PROJECT-MAP-DESIGN.md §3.7 "Finding a target").
#[derive(clap::Args, Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetArg {
    /// Target repository root: a folder with a harness.toml, or a project
    /// whose mapped tools live under migration/tools/
    #[arg(long, default_value = ".")]
    pub(crate) target: PathBuf,
    /// The mapped tool to open (its id, as `harness project map` prints it):
    /// loads migration/tools/<ID>/harness.toml, never the root's. Without
    /// it: the root's harness.toml, else the project's only tool
    #[arg(long, value_name = "ID", value_parser = parse_tool)]
    pub(crate) tool: Option<String>,
}

/// `--tool`'s value: a tool id, else the one-sentence refusal (exit 2).
fn parse_tool(id: &str) -> std::result::Result<String, String> {
    harness_core::config::check_tool_id(id).map(|()| id.to_string())
}

impl TargetArg {
    /// Load the target by the lookup order.
    pub(crate) fn load(&self) -> Result<TargetContext> {
        let tool = self.tool.as_deref();
        Ok(TargetContext::open(&self.target, tool).map_err(|e| e.opening(&self.target, tool))?)
    }

    /// The flags that name this target again in a resume command line,
    /// each value shell-quoted and attached.
    pub(crate) fn resume_args(&self) -> String {
        let q = report::shell_quote;
        let mut args = format!(" --target={}", q(&self.target.to_string_lossy()));
        if let Some(tool) = &self.tool {
            args.push_str(&format!(" --tool={}", q(tool)));
        }
        args
    }
}

impl Cmd {
    /// The folder whose ledger(s) this command opens, and how it is adopted
    /// (docs/PROJECT-MAP-DESIGN.md §3.7): a target is one project; a bench
    /// suite is one root covering every case under it.
    fn ledger_root(&self) -> Option<(PathBuf, adopt::Scope)> {
        let project = |t: &PathBuf| Some((t.clone(), adopt::Scope::Project));
        match self {
            Cmd::Scan { target }
            | Cmd::Plan { target, .. }
            | Cmd::Verify { target, .. }
            | Cmd::State {
                cmd: StateCmd::Status { target },
            }
            | Cmd::Detect { target }
            | Cmd::Observe { target }
            | Cmd::Review { target, .. }
            | Cmd::Migrate { target, .. }
            | Cmd::Override { target, .. }
            | Cmd::Promote { target, .. }
            | Cmd::GenDriver { target, .. }
            | Cmd::Run { target, .. }
            | Cmd::DropTry { target, .. }
            | Cmd::Allow { target, .. }
            | Cmd::SyncRuntime { target, .. } => project(&target.target),
            Cmd::Features { cmd } => match cmd {
                FeaturesCmd::Init { target }
                | FeaturesCmd::Save { target, .. }
                | FeaturesCmd::Map { target, .. } => project(&target.target),
            },
            Cmd::Inputs {
                cmd: InputsCmd::Check { target, .. },
            } => project(&target.target),
            Cmd::OwnTests {
                cmd: OwnTestsCmd::Init { target } | OwnTestsCmd::Run { target, .. },
            } => project(&target.target),
            Cmd::Export { target, .. } => project(&target.target),
            Cmd::Build { target, .. } => project(&target.target),
            Cmd::Project {
                cmd:
                    ProjectCmd::Map { target, .. }
                    | ProjectCmd::Accept { target, .. }
                    | ProjectCmd::Ask { target, .. },
            } => project(target),
            Cmd::Perf { cmd } => match cmd {
                PerfCmd::Run { target, .. }
                | PerfCmd::Init { target }
                | PerfCmd::Save { target, .. }
                | PerfCmd::Show { target, .. }
                | PerfCmd::Budget { target, .. }
                | PerfCmd::Accept { target, .. } => project(&target.target),
            },
            Cmd::Bench { cmd } => bench::suite_root(cmd).map(|s| (s, adopt::Scope::Suite)),
            // The check-up reads no project; the demo makes its own.
            Cmd::Doctor | Cmd::Demo { .. } => None,
        }
    }

    /// The mapped tool this command opens (`--tool`), for the commands its
    /// adoption lines name.
    fn tool(&self) -> Option<&str> {
        let target = match self {
            Cmd::Scan { target }
            | Cmd::Plan { target, .. }
            | Cmd::Verify { target, .. }
            | Cmd::State {
                cmd: StateCmd::Status { target },
            }
            | Cmd::Detect { target }
            | Cmd::Observe { target }
            | Cmd::Review { target, .. }
            | Cmd::Migrate { target, .. }
            | Cmd::Override { target, .. }
            | Cmd::Promote { target, .. }
            | Cmd::GenDriver { target, .. }
            | Cmd::Run { target, .. }
            | Cmd::DropTry { target, .. }
            | Cmd::Allow { target, .. }
            | Cmd::SyncRuntime { target, .. } => target,
            Cmd::Features { cmd } => match cmd {
                FeaturesCmd::Init { target }
                | FeaturesCmd::Save { target, .. }
                | FeaturesCmd::Map { target, .. } => target,
            },
            Cmd::Inputs {
                cmd: InputsCmd::Check { target, .. },
            } => target,
            Cmd::OwnTests {
                cmd: OwnTestsCmd::Init { target } | OwnTestsCmd::Run { target, .. },
            } => target,
            Cmd::Export { target, .. } => target,
            Cmd::Build { target, .. } => target,
            Cmd::Perf { cmd } => match cmd {
                PerfCmd::Run { target, .. }
                | PerfCmd::Init { target }
                | PerfCmd::Save { target, .. }
                | PerfCmd::Show { target, .. }
                | PerfCmd::Budget { target, .. }
                | PerfCmd::Accept { target, .. } => target,
            },
            Cmd::Project { .. } | Cmd::Bench { .. } | Cmd::Doctor | Cmd::Demo { .. } => {
                return None
            }
        };
        target.tool.as_deref()
    }
}

/// Before a command opens its ledger: adopt it when `--adopt` was given
/// (and say what that did), refuse a bench suite made elsewhere up front
/// (a target is refused by `TargetContext::load`), and note a folder that
/// holds no ledger yet — what this command writes there is its own. `true`
/// when the folder held no ledger.
fn open_ledger(
    root: &Path,
    scope: adopt::Scope,
    adopt_it: bool,
    tool: Option<&str>,
) -> Result<bool> {
    if !root.is_dir() {
        // The command says what is wrong with its folder.
        return Ok(false);
    }
    // A `migration/` holding only hand-written tool files holds no results:
    // what this command writes there is made here.
    let had = match scope {
        adopt::Scope::Project => adopt::holds_results(root),
        adopt::Scope::Suite => adopt::suite_has_ledger(root),
    };
    if adopt_it {
        let done = match scope {
            adopt::Scope::Project => adopt::adopt(root)?,
            adopt::Scope::Suite => adopt::adopt_suite(root)?,
        };
        for line in done.describe(tool) {
            out(line);
        }
    } else if scope == adopt::Scope::Suite {
        adopt::check_suite(root)?;
    }
    if !had {
        adopt::note_created_here(root);
    }
    Ok(!had)
}

#[derive(Subcommand)]
enum Cmd {
    /// Check that this computer has what a migration needs
    Doctor,
    /// See the judge at work in a minute: no model, no project of yours
    ///
    /// Writes a small made-up C program (four pieces) into a new folder
    /// (--to, default ./harness-demo) and moves it to Rust with the tool's
    /// own steps: scan, plan, the first piece's test program and Rust, `run`
    /// for the others, the check on many real inputs, and the export, which
    /// writes the Rust program into the same folder's name with `-rust`
    /// (./harness-demo-rust). No model is asked and nothing is downloaded:
    /// the test programs and the Rust were written beforehand, and the
    /// records say so (provider `demo`, model `written-beforehand`). The
    /// first Rust of the first piece is wrong on purpose, so the judge's
    /// "no" and the repair after it are seen. Refused when either folder
    /// is there already: the demo never writes into, or deletes, a folder
    /// that exists. It says what happens in a screenful of its own lines;
    /// the steps' own lines are shown with --all (or, for a step that
    /// fails, then)
    Demo {
        /// The new folder to write the made-up program into (it must not
        /// exist); the Rust program goes beside it, its name ending `-rust`
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
        /// Show every line the steps print, as they come, not only the
        /// demo's own and each piece's result
        #[arg(long)]
        all: bool,
    },
    /// Read a whole C project: find its programs and the files of each
    ///
    /// Which files make up each program: docs/PROJECT-MAP-DESIGN.md
    #[command(after_help = PROJECT_ORDER)]
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// Read a program's C: its files, its functions, and what calls what
    ///
    /// Scan the target and regenerate migration/facts.jsonl
    Scan {
        #[command(flatten)]
        target: TargetArg,
    },
    /// Cut the C into pieces and put them in a safe order to move
    ///
    /// Reconcile migration/plan.toml against the facts. A C file too large for
    /// one question ([plan] cut_files_above_bytes in harness.toml) is cut into
    /// parts first, and the cut is checked by building and running the program
    Plan {
        #[command(flatten)]
        target: TargetArg,
        /// Cut FILE again as it is now, though work exists on its parts (the
        /// pieces whose C changes are then out of date)
        #[arg(long, value_name = "FILE")]
        cut_again: Option<String>,
    },
    /// Move every piece that can move, one after another: the whole plan in one command
    ///
    /// For each piece the plan can move now, in turn: its test program when
    /// it needs one (`gen-driver`), then its Rust (`migrate`, which judges it and accepts it when green). A piece the
    /// judge says no to is not moved and the run goes on; it stops when a
    /// step waits for a hand-off answer, the project is locked or out of
    /// date, the model provider fails, or three pieces in a row are not
    /// moved. Once every piece is in Rust: the check on many real inputs,
    /// then the program written when a folder is given (`--to`) or an
    /// earlier export is on record. It is not written while that check finds
    /// a difference or could compare no run, or while the project's own
    /// tests have a finding on record: `harness export` is then the way to
    /// write it all the same. Run it again to go on from where it stopped
    Run {
        #[command(flatten)]
        target: TargetArg,
        /// Provider profile override, given to each step
        #[arg(long)]
        provider: Option<String>,
        /// Model override, given to each step
        #[arg(long)]
        model: Option<String>,
        /// Run target/model-derived code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
        /// Say which pieces it would move, in order, and which it leaves
        /// out and why; run nothing
        #[arg(long)]
        list: bool,
        /// Once every piece is in Rust and no check holds the program back,
        /// write it into this folder (as `harness export --to`); without it,
        /// the folder of an earlier export, if any
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
        /// The program's name for that (as `harness export --name`)
        #[arg(long)]
        name: Option<String>,
    },
    /// One piece: ask a model for its test program, checked against the C
    ///
    /// Generate a unit's differential driver through the configured LLM
    /// provider and self-validate it against the original C
    GenDriver {
        /// Unit id from plan.toml
        unit: String,
        #[command(flatten)]
        target: TargetArg,
        /// Provider profile override (built-in or user-level profile name)
        #[arg(long)]
        provider: Option<String>,
        /// Model override
        #[arg(long)]
        model: Option<String>,
        /// Replace the unit's existing GENERATED driver with a new green one
        #[arg(long)]
        promote: bool,
        /// Run target/model-derived code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
        /// Record a NEW sample when this live attempt already finished
        #[arg(long)]
        retry: bool,
        /// Pin the recorded attempt a `--provider replay` run verifies
        #[arg(long)]
        attempt: Option<String>,
        /// Who asked for the attempt, when not the pipeline: `chat` (the
        /// cockpit's chat). Recorded, mixed into the attempt id; its
        /// hand-offs live in the unit's `driver-traces/chat/`
        #[arg(long, value_parser = ["chat"])]
        requester: Option<String>,
        /// A file (or `-`: stdin) holding the answer to the pending hand-off
        /// named by --answer-key (`external`, --requester=chat only): filed
        /// as its response when the resumed attempt asks for exactly that
        /// request
        #[arg(long, requires_all = ["answer_key", "requester"])]
        answer: Option<PathBuf>,
        /// The trace key (8 hex) of the hand-off --answer answers
        #[arg(long, requires = "answer")]
        answer_key: Option<String>,
        /// The answer's length in bytes (required with --answer=-): a read
        /// cut short — its writer gone midway — is refused, never filed
        #[arg(long, requires = "answer")]
        answer_bytes: Option<u64>,
        /// Check the piece's promoted test program once more under today's
        /// rules and record it when it passes; no model is asked (a record
        /// measured before planted bugs were drawn on and planted in #if
        /// code stays good until this is run)
        #[arg(long, conflicts_with_all = [
            "provider", "model", "promote", "retry", "attempt", "requester", "answer"
        ])]
        measure_again: bool,
        /// Show every planted bug the piece's test program missed, each with
        /// its key, what it changed and its line of C, then the ones you
        /// ruled out; runs nothing and asks no model
        #[arg(long, conflicts_with_all = [
            "provider", "model", "promote", "retry", "attempt", "requester", "answer",
            "measure_again"
        ])]
        missed: bool,
        /// Rule out a missed planted bug that changes nothing any test could
        /// see (its key, as --missed prints it): it is no longer counted.
        /// Needs --because; then measures again
        #[arg(long, value_name = "KEY", group = "ruling", conflicts_with_all = [
            "provider", "model", "promote", "retry", "attempt", "requester", "answer",
            "measure_again", "missed"
        ])]
        rule_out: Option<String>,
        /// Undo a --rule-out (the bug's key); then measures again
        #[arg(long, value_name = "KEY", group = "ruling", conflicts_with_all = [
            "provider", "model", "promote", "retry", "attempt", "requester", "answer",
            "measure_again", "missed"
        ])]
        take_back: Option<String>,
        /// Why no test could see the bug, in one line, kept with the
        /// decision (--take-back takes one too, if you like)
        #[arg(long, value_name = "REASON", requires = "ruling")]
        because: Option<String>,
    },
    /// One piece: ask a model for its Rust; the judge checks it against the C
    ///
    /// Translate a unit through the configured LLM provider and verify it
    Migrate {
        /// Unit id from plan.toml
        unit: String,
        #[command(flatten)]
        target: TargetArg,
        /// Provider profile override (built-in or user-level profile name)
        #[arg(long)]
        provider: Option<String>,
        /// Model override
        #[arg(long)]
        model: Option<String>,
        /// Promote a green candidate even when the unit is already verified
        #[arg(long, conflicts_with = "no_promote")]
        promote: bool,
        /// Record a green attempt without promoting it (`harness promote`
        /// does that later, explicitly)
        #[arg(long)]
        no_promote: bool,
        /// Run target/model-derived code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
        /// Record a NEW sample when this live attempt already finished
        #[arg(long)]
        retry: bool,
        /// Pin the recorded attempt a `--provider replay` run verifies
        #[arg(long)]
        attempt: Option<String>,
        /// Pose a STEER attempt: the reviewer's note over the finished
        /// attempt named by --from (both are required together)
        #[arg(long)]
        steer: Option<String>,
        /// The finished attempt a --steer attempt is seeded from
        #[arg(long)]
        from: Option<String>,
        /// Make the piece faster: a steer attempt over the try its Rust in
        /// use came from (found by the harness; --from may name it or a try
        /// sharing its Rust), with a note the harness writes from the
        /// stored Speed measurement. A waiting one resumes with its stored
        /// note
        #[arg(long, conflicts_with = "steer")]
        steer_speed: bool,
        /// Ask for a revision of what is worth knowing: a steer attempt
        /// over the try its Rust in use came from (found as for
        /// --steer-speed; --from may name it or a try sharing its Rust),
        /// with a note the harness writes from what the judge cannot see in
        /// that Rust (memory never given back, state kept per thread). A
        /// waiting one resumes with its stored note
        #[arg(long, conflicts_with_all = ["steer", "steer_speed"])]
        steer_worth_knowing: bool,
        /// Who asked for the attempt, when not the pipeline: `chat` (a chat
        /// agent). Recorded, mixed into the attempt id; its hand-offs live
        /// in the unit's `traces/chat/`; never scored as pipeline output
        #[arg(long, value_parser = ["chat"])]
        requester: Option<String>,
        /// A file (or `-`: stdin) holding the answer to the pending hand-off
        /// named by --answer-key (`external`, --requester=chat only): filed
        /// as its response when the resumed attempt asks for exactly that
        /// request
        #[arg(long, requires_all = ["answer_key", "requester"])]
        answer: Option<PathBuf>,
        /// The trace key (8 hex) of the hand-off --answer answers
        #[arg(long, requires = "answer")]
        answer_key: Option<String>,
        /// The answer's length in bytes (required with --answer=-): a read
        /// cut short — its writer gone midway — is refused, never filed
        #[arg(long, requires = "answer")]
        answer_bytes: Option<u64>,
    },
    /// Accept a try that passed: put its Rust in place and check it there
    ///
    /// Promote a recorded green migrate attempt into the unit's crate and
    /// verify it in place (the explicit act a review's Accept is)
    Promote {
        /// Unit id from plan.toml
        unit: String,
        /// The attempt id (`a-…`, or `a-….r2` for a later sample)
        attempt: String,
        #[command(flatten)]
        target: TargetArg,
        /// Replace the crate of an already verified unit, or re-promote an
        /// attempt that is already promoted
        #[arg(long)]
        replace: bool,
        /// Run target/model-derived code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Check a piece again: the judge runs and its answer is recorded
    ///
    /// Run a unit's oracle and record the verdict
    Verify {
        /// Unit id from plan.toml (or --behind, for every piece not yet
        /// checked on the program as it stands, or --made-elsewhere, for
        /// every piece last checked elsewhere, not in this folder on this
        /// computer)
        unit: Option<String>,
        /// Verify, in plan order, every piece in Rust whose check is not
        /// yet made on the program as it stands (your features not yet
        /// checked on it, or its test program, its C, how it is built or a
        /// piece it is checked with changed since); stop at the first that
        /// is not green
        #[arg(long)]
        behind: bool,
        /// Verify, in plan order, every piece last checked elsewhere, not in
        /// this folder on this computer (the check came with the folder,
        /// before you adopted it); a piece that fails does not stop the others
        #[arg(long)]
        made_elsewhere: bool,
        #[command(flatten)]
        target: TargetArg,
        /// Run target/model-derived code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Run the C program and the program as it stands on many real inputs and compare
    ///
    /// Many real inputs: the C program and the program with its Rust pieces
    /// run on the project's own files in every way it is run, and compared
    /// (docs/topics/judge.md "Many real inputs")
    Inputs {
        #[command(subcommand)]
        cmd: InputsCmd,
    },
    /// Run your project's own tests on the C program and on the program as it stands
    ///
    /// The project's own tests: the command you write in a small file, run
    /// with the program all in C, with a stand-in that only fails and with
    /// the program as it stands, each time in a fresh copy of the project
    /// (docs/topics/own-tests.md)
    OwnTests {
        #[command(subcommand)]
        cmd: OwnTestsCmd,
    },
    /// Write the finished Rust program into a folder of its own
    ///
    /// Once every piece and the program's start are in Rust: write the
    /// program as a cargo workspace of its own into a folder outside the
    /// project (its pieces, a README, the project's licence files), after
    /// building it there and comparing it with the C program on the judge's
    /// samples (docs/SCHEMAS.md "harness export")
    Export {
        /// The folder to write: new, empty, or holding an earlier export;
        /// without it, the folder of the last export
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
        /// The program's name (a cargo package and binary name); without
        /// it, the last export's name, else the name of the file that holds
        /// main, unless that is main.c
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        target: TargetArg,
        /// Build and run target-derived code even though no sandbox is
        /// available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Build the all-C program and the one with your Rust in it, for your own tests
    ///
    /// Build two programs into a folder of yours, so you can run your
    /// project's own tests on the Rust: the all-C program (c/<name>) and the
    /// program as it stands (as-it-stands/<name>: C where pieces are still C,
    /// Rust where they have moved), with each Rust piece as a static library
    /// in as-it-stands/lib/, in the order to link them
    /// (docs/topics/own-tests.md). It compiles and links only: it runs
    /// nothing. The second program holds Rust a model wrote and the judge
    /// checked
    Build {
        /// The folder to write: new, empty, or written by an earlier
        /// `harness build` (what that wrote is replaced, nothing else);
        /// outside the project
        #[arg(long, value_name = "DIR")]
        to: PathBuf,
        #[command(flatten)]
        target: TargetArg,
        /// Build target- and model-derived code even though no sandbox is
        /// available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Where the project stands: what is done and what is out of date
    ///
    /// Ledger state queries
    State {
        #[command(subcommand)]
        cmd: StateCmd,
    },
    /// Name the runs of your program that must keep working; every check runs them
    ///
    /// The person's features: scenarios checked on every verify, and the map
    /// of which functions each runs (docs/FEATURES-DESIGN.md)
    Features {
        #[command(subcommand)]
        cmd: FeaturesCmd,
    },
    /// Time the Rust against the C on your own workloads (information only)
    ///
    /// The C against the Rust in use, on the person's workloads: CPU time,
    /// instructions, memory (docs/PERF-DESIGN.md) — information only
    Perf {
        #[command(subcommand)]
        cmd: PerfCmd,
    },
    /// Hand in Rust you wrote or edited yourself; the judge checks it like a model's
    ///
    /// Record a hand edit (exactly src/logic.rs and src/ffi.rs of DIR) as a
    /// labelled human attempt, judged by the oracle like a model reply; never
    /// promotes (`harness promote` does, explicitly)
    Override {
        /// Unit id from plan.toml
        unit: String,
        /// The directory holding src/logic.rs and src/ffi.rs
        dir: PathBuf,
        /// A short note recorded with the attempt
        #[arg(long)]
        note: Option<String>,
        #[command(flatten)]
        target: TargetArg,
        /// Run target/model-derived code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Say yes to something a piece's Rust may do only with your word
    ///
    /// A few things a piece's C does, its Rust may do only once you allow
    /// it, one piece at a time, because the checks see only part of it: to
    /// read the program's environment, or to handle signals (Ctrl-C is one).
    /// Without a unit, lists the pieces that need your yes. With one, shows
    /// what the yes means and what the checks see of it; nothing is recorded
    /// until --yes
    Allow {
        /// Unit id from plan.toml; without one, every piece that needs a yes
        unit: Option<String>,
        /// What to allow: environment or signals
        what: Option<String>,
        /// Record your yes in the plan
        #[arg(long, conflicts_with = "take_back")]
        yes: bool,
        /// Take an earlier yes back
        #[arg(long)]
        take_back: bool,
        #[command(flatten)]
        target: TargetArg,
    },
    /// Set aside a try that waits for an answer nobody will write
    ///
    /// Set aside a unit's tries waiting on a hand-off nobody answers (both
    /// stages): each record and its unanswered request move to
    /// migration/units/<UNIT>/dropped/, nothing is deleted, and the piece no
    /// longer waits. Of a try answered by hand-off (provider `external`), a
    /// new try of the same question, asked the same way, replays the answered
    /// turns for free; with a model connected directly, asked again, every
    /// turn is a new call
    DropTry {
        /// Unit id from plan.toml
        unit: String,
        /// Only this try (`a-…`, or `d-…` for a test program's)
        #[arg(long)]
        attempt: Option<String>,
        #[command(flatten)]
        target: TargetArg,
    },
    /// Find risky C patterns: macros, function pointers, unions and the like
    ///
    /// Run the hazard detectors and regenerate observer findings
    Detect {
        #[command(flatten)]
        target: TargetArg,
    },
    /// Ask a model to sort those findings, piece by piece
    ///
    /// Triage findings (LLM pass) and render observations.md
    Observe {
        #[command(flatten)]
        target: TargetArg,
    },
    /// Record your own decision on a sorted finding
    ///
    /// Record a human review of a triaged finding
    Review {
        /// Finding id (f-...)
        finding: String,
        /// Uphold the model's dismissal
        #[arg(long, conflicts_with = "reinstate")]
        uphold_dismiss: bool,
        /// Reinstate a dismissed finding
        #[arg(long)]
        reinstate: bool,
        /// Optional note
        #[arg(long, default_value = "")]
        note: String,
        #[command(flatten)]
        target: TargetArg,
    },
    /// The benchmark of the harness itself (for its developers)
    ///
    /// Benchmark suites: vendor, verify, score, regression-check
    Bench {
        #[command(subcommand)]
        cmd: bench::BenchCmd,
    },
    /// Refresh the generated block of the project's AGENTS.md
    ///
    /// Refresh the generated runtime view (AGENTS.md managed block)
    SyncRuntime {
        #[command(flatten)]
        target: TargetArg,
        /// Exit 1 if regeneration would change the block (CI mode)
        #[arg(long)]
        check: bool,
    },
}

#[derive(Subcommand)]
enum FeaturesCmd {
    /// Write a starter migration/features/features.toml (never over one)
    Init {
        #[command(flatten)]
        target: TargetArg,
    },
    /// Save a new features.toml read from stdin, when it validates and the
    /// file is still the one --expect names
    Save {
        /// The blake3 of the file's current bytes, or `none` when there is none
        #[arg(long)]
        expect: String,
        /// The new file's length in bytes (a read cut short is refused)
        #[arg(long)]
        bytes: u64,
        #[command(flatten)]
        target: TargetArg,
    },
    /// Run every scenario on a probed copy of the C and record which
    /// functions each ran (migration/features/map.json)
    Map {
        #[command(flatten)]
        target: TargetArg,
        /// Run target code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
}

#[derive(Subcommand)]
enum InputsCmd {
    /// Build the all-C program and the program as it stands, run both on
    /// the built-in samples, your own files and every project file up to
    /// 1 MiB (at most 2,000), in every way the program is run, and compare
    /// them (writes inputs-check.json beside the plan; changes no piece and
    /// no verdict). Then watch which of the C's functions run in some of the
    /// same runs, on at most 200 of the files (writes
    /// features/real-inputs.json). Your own files go in the inputs/ folder
    /// beside the plan:
    /// migration/inputs/, or migration/tools/<name>/inputs/ for one program
    /// of a mapped project; the run says which folder it looked in
    Check {
        #[command(flatten)]
        target: TargetArg,
        /// Run target code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
        /// A test hook: at most this many inputs
        #[arg(long, hide = true)]
        max_inputs: Option<usize>,
    },
}

#[derive(Subcommand)]
enum OwnTestsCmd {
    /// Write a starter own-tests/suites.toml beside the plan (never over one):
    /// name there the command that runs your project's tests
    Init {
        #[command(flatten)]
        target: TargetArg,
    },
    /// Run each test command of own-tests/suites.toml with the program all in
    /// C, then with a stand-in that only fails (do the tests notice what they
    /// are given?), then with the program as it stands, your Rust in it. Each
    /// run is made in a fresh copy of the project, with no network and no
    /// terminal; it can read nothing else of your home folder and write only
    /// in its own folders, and in files named /tmp/diff.XXXXXXXX (macOS's
    /// `diff` needs one). Nothing of your project changes outside the tool's
    /// own folder (migration/); there it writes own-tests/report.json,
    /// own-tests/logs/ and build files. The report keeps each suite's last
    /// result, but a run without --suite takes out that of a suite that is no
    /// longer in suites.toml, and says what it was: a suite you take out for a
    /// while has no result when it comes back. Its logs stay, in
    /// own-tests/logs/<suite>/. It asks no model. Exit
    /// status: 0 when every suite passes with both programs and not with the
    /// stand-in, 10 when one passes with the C and not with the Rust, 1 when
    /// one could not say
    Run {
        #[command(flatten)]
        target: TargetArg,
        /// Only this suite
        #[arg(long, value_name = "NAME")]
        suite: Option<String>,
    },
}

/// The paragraph under the command list of `harness --help`: the order, where
/// to read more, and the exit statuses (README "Something went wrong").
const AFTER_HELP: &str = "\
A migration goes in the order above, from doctor to export. \"harness <command> --help\" says more
about each. Exit status: 0 done, 10 the judge said no, 1 stopped or refused (the message says why),
2 typed wrong.";

/// The order of the project commands, shown under `harness project --help`
/// (README "Start from your own C project" says the same at length).
const PROJECT_ORDER: &str = "\
The order, from a C project with no harness.toml:
  1. harness project map             see the programs, what they share and what is held
  2. state the configuration         write migration/map/config.toml (three lines: name,
                                     from, flags; see docs/SCHEMAS.md), or let a model
                                     propose one: harness project ask --build
  3. harness project map             map again, under the stated configuration
  4. harness project ask             optional: a model's advice on the held choices
  5. harness project accept <ID>     make a program a tool (--keep d1=d1.2 for each held
                                     choice); writes migration/tools/<ID>/harness.toml
  6. harness scan --tool <ID>        then plan, gen-driver, migrate and verify, each
                                     with --tool <ID>";

#[derive(Subcommand)]
enum ProjectCmd {
    /// Map the whole project: its programs, the files each needs, what
    /// they share and what links (writes migration/map/project-map.json)
    Map {
        /// The project folder (all of it is mapped)
        #[arg(long, default_value = ".")]
        target: PathBuf,
        /// Compile the project's code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
        /// Map under this configuration of migration/map/config.toml
        /// (needed when it holds several)
        #[arg(long, value_name = "NAME")]
        configuration: Option<String>,
        /// State how the project is built, then map, in one run: writes
        /// migration/map/config.toml with these compiler flags as one
        /// value, split on blanks (--flags "-DNAME -Iinclude"; --flags ""
        /// when the build passes none). A file written this way is replaced;
        /// one that states more than its flags is refused, nothing written
        #[arg(
            long,
            value_name = "FLAGS",
            allow_hyphen_values = true,
            conflicts_with = "configuration"
        )]
        flags: Option<String>,
        /// Print every program and file: the programs in the project's
        /// test, example and benchmark folders too (by default each of
        /// those groups is one line; --json and the map file hold all)
        #[arg(long)]
        all: bool,
    },
    /// Accept a mapped program or library as a tool: checks the map still
    /// describes the project, links the program again and writes
    /// migration/tools/<ID>/harness.toml (an accepted tool's ledger is kept)
    Accept {
        /// The program's or library's id, as `harness project map` prints it
        #[arg(value_parser = parse_tool)]
        id: String,
        /// The project folder
        #[arg(long, default_value = ".")]
        target: PathBuf,
        /// Your pick for a held duplicate set: d1=d1.2 (a definer's index)
        /// or d1=<path> (its file); repeat for each set
        #[arg(long = "keep", value_name = "SET=DEFINER")]
        keeps: Vec<String>,
        /// The file name features run the program as (default: the
        /// program file's name without .c)
        #[arg(long, value_name = "NAME")]
        run_name: Option<String>,
        /// How the program is run on a file, for its whole-program check:
        /// its flags as one value, the file's path is added after them
        /// (--run-with=-9, --run-with="-c -9", --run-with="" for none).
        /// Without it, a program with no such setting yet is tried with no
        /// flags, and the check is turned on when that run prints something
        #[arg(long, value_name = "FLAGS", allow_hyphen_values = true)]
        run_with: Option<String>,
        /// Compile the project's code even though no sandbox is available
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Ask a model about the map's open questions — the held duplicate
    /// sets, or programs by id — or, with --build, to propose the
    /// configuration from the build files; its answers are advice only
    /// (writes migration/map/project-map.reply.json or config.proposed.toml)
    Ask {
        /// The mapped project folder
        #[arg(long, default_value = ".")]
        target: PathBuf,
        /// Send the build files and ask for one configuration (written to
        /// migration/map/config.proposed.toml); allowed at any time
        #[arg(long, conflicts_with = "programs")]
        build: bool,
        /// Also ask the kind, name and purpose of these programs (ids joined
        /// by commas, like t-main,t-demo)
        #[arg(long, value_name = "IDS", value_parser = project_ask::parse_programs)]
        programs: Option<String>,
        /// Provider profile (default: external, the hand-off)
        #[arg(long)]
        provider: Option<String>,
        /// Model (default: claude-sonnet-5)
        #[arg(long)]
        model: Option<String>,
        /// Ask even though the map's configuration is a guess
        #[arg(long)]
        allow_guessed: bool,
    },
}

#[derive(Subcommand)]
enum PerfCmd {
    /// Measure: the C alone, the program as it stands and every measurable
    /// unit on each workload (writes migration/perf/)
    Run {
        #[command(flatten)]
        target: TargetArg,
        /// Only this unit (repeatable)
        #[arg(long = "unit")]
        units: Vec<String>,
        /// Only this workload (repeatable)
        #[arg(long = "workload")]
        workloads: Vec<String>,
        /// Runs a side, 5 to 31 (over each workload's own)
        #[arg(long, value_parser = clap::value_parser!(u32).range(5..=31))]
        runs: Option<u32>,
        /// Only the program as it stands
        #[arg(long)]
        as_it_stands_only: bool,
        /// Only the C alone (no crate is built; every other row is kept)
        #[arg(long)]
        c_only: bool,
        /// Accepted for symmetry; perf always runs the program in its own
        /// sandbox (macOS)
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// Write a starter migration/perf/workloads.toml (never over one)
    Init {
        #[command(flatten)]
        target: TargetArg,
    },
    /// Save a new workloads.toml read from stdin, when it validates and the
    /// file is still the one --expect names
    Save {
        /// The blake3 of the file's current bytes, or `none` when there is none
        #[arg(long)]
        expect: String,
        /// The new file's length in bytes (a read cut short is refused)
        #[arg(long)]
        bytes: u64,
        #[command(flatten)]
        target: TargetArg,
    },
    /// Show every stored row's words and whether it is current
    Show {
        #[command(flatten)]
        target: TargetArg,
        /// Skip checking the computer and the compilers
        #[arg(long)]
        no_check: bool,
        /// Where no sandbox is available, still check the compilers
        /// (`cc --version` and `rustc -V` run as tool runs; on macOS they
        /// always run in the tool sandbox)
        #[arg(long)]
        allow_unsandboxed: bool,
    },
    /// The speed budget: how much slower than the C the Rust may be. Without
    /// a value, show it and how the program reads against it; with a whole
    /// percent (2 to 1000), set it; with `none`, remove it (the accepted
    /// pieces stay)
    Budget {
        /// The budget in percent, or `none`
        #[arg(value_name = "PERCENT|none")]
        value: Option<String>,
        #[command(flatten)]
        target: TargetArg,
    },
    /// Accept a piece as it is, with today's figures: it is not raised again
    /// unless its Rust changes or it measures clearly worse
    Accept {
        /// The piece's id from plan.toml
        unit: String,
        /// Remove the acceptance instead
        #[arg(long)]
        undo: bool,
        #[command(flatten)]
        target: TargetArg,
    },
}

#[derive(Subcommand)]
enum StateCmd {
    /// Staleness report: facts vs tree, plan vs tree, verdicts vs tree
    Status {
        #[command(flatten)]
        target: TargetArg,
    },
}

/// Print a line to stdout (or, under `--json`, a `message` event), ignoring
/// EPIPE (`harness ... | head` must exit with a documented code, not a
/// broken-pipe panic).
pub(crate) fn out(line: String) {
    report::line(line);
}

/// Take the ledger's writer lock for a writing command
/// (docs/CLI-HARDENING.md §1); another holder is a `locked` error.
pub(crate) fn lock_ledger(ledger: &Ledger, command: &str) -> Result<WriterLock> {
    Ok(WriterLock::acquire(ledger, command)?)
}

/// On SIGINT/SIGTERM/SIGHUP: kill every live sandboxed process group, emit
/// the events-mode `result`, then die BY the signal (a normal exit 130
/// would make an interactive shell continue a loop over units). A failure
/// to install the handler leaves today's behaviour (the harness dies, the
/// children run to their own timeout) and is reported on stderr.
fn install_signal_handler() {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::io::IsTerminal;
    // SIGHUP only for the case it is registered for — a terminal (or tmux
    // pane) still attached to our output. `nohup` sets SIGHUP to SIG_IGN and
    // redirects stdout/stderr away from the terminal, and installing a
    // handler would silently override that inherited disposition (std cannot
    // read it without `unsafe`); a detached run keeps its own.
    let mut sigs = vec![SIGINT, SIGTERM];
    if std::io::stdout().is_terminal() || std::io::stderr().is_terminal() {
        sigs.push(SIGHUP);
    }
    let mut signals = match signal_hook::iterator::Signals::new(&sigs) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(
                std::io::stderr(),
                "harness: cannot install the signal handler: {e}"
            );
            return;
        }
    };
    std::thread::spawn(move || {
        if let Some(sig) = signals.forever().next() {
            let name = match sig {
                SIGINT => "SIGINT",
                SIGTERM => "SIGTERM",
                _ => "SIGHUP",
            };
            let killed = harness_oracle::kill_live_process_groups(|| {
                // From a thread of its own: nothing waits for a stderr that
                // takes no more.
                let _ =
                    std::thread::Builder::new().spawn(|| say_still_ending(&mut std::io::stderr()));
            });
            // A features map's random folder: its drop never runs when the
            // process dies by the signal.
            harness_oracle::remove_live_scratch_dirs();
            // Courtesy output only (docs/CLI-HARDENING.md §3 "best-effort"):
            // the main thread may be parked in a write on a full stdout pipe
            // holding the stdout mutex, and a closed stderr would make
            // `eprintln!` panic — neither may delay or prevent dying BY the
            // signal. Write from a helper, wait a bounded time, re-raise.
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            let helper = std::thread::Builder::new().spawn(move || {
                let _ = writeln!(
                    std::io::stderr(),
                    "harness: {name} — killed {killed} live process group(s); terminating"
                );
                tell_not_removed();
                report::result(128 + sig, Some(name));
                let _ = tx.send(());
            });
            if helper.is_ok() {
                let _ = rx.recv_timeout(std::time::Duration::from_millis(250));
            }
            let _ = signal_hook::low_level::emulate_default_handler(sig);
            std::process::exit(128 + sig);
        }
    });
}

/// Said once at a stop signal, when what was running takes a while to end.
/// (Several test programs may run at once. No bound is promised: the wait has one,
/// and the folders are removed after it.)
const STILL_ENDING: &str = "harness: stopping: what was running is being ended, with everything \
                            it started. This may take a minute.";

/// A stderr that is closed is no reason to fail.
fn say_still_ending(to: &mut dyn std::io::Write) {
    let _ = writeln!(to, "{STILL_ENDING}");
}

fn main() -> ExitCode {
    let matches = cli_command().get_matches();
    let cli =
        <Cli as clap::FromArgMatches>::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    if let Some(why) = verify_usage(&cli.cmd) {
        // A usage error, as clap's own are: said, exit 2, nothing run.
        <Cli as clap::CommandFactory>::command()
            .error(clap::error::ErrorKind::ArgumentConflict, why)
            .exit();
    }
    install_signal_handler();
    // `--adopt` is the person's word for this run only: never carried into
    // a resume command.
    report::set_args(
        std::env::args()
            .skip(1)
            .filter(|a| a != "--json" && a != "--adopt")
            .collect(),
    );
    if cli.json {
        report::init(report::Mode::Json);
        let _ = harness_llm::progress::install(Box::new(report::Progress));
        let argv: Vec<String> = report::args().to_vec();
        let command = argv.first().cloned().unwrap_or_default();
        report::header(&command, argv.get(1..).unwrap_or(&[]));
    }
    let opened = cli.cmd.ledger_root();
    if let Some((root, adopt::Scope::Project)) = &opened {
        // Every hint this run prints carries `--target` when the person
        // stands somewhere else.
        harness_core::runtime_view::set_hint_target(root);
    }
    let fresh = match &opened {
        Some((root, scope)) => open_ledger(root, *scope, cli.adopt, cli.cmd.tool()),
        None => Ok(false),
    };
    let (result, fresh) = match fresh {
        Err(e) => (Err(e), false),
        Ok(fresh) => (run(cli.cmd), fresh),
    };
    // The first command that made this folder's ledger records it as made
    // on this computer.
    if let (true, Some((root, scope))) = (fresh, &opened) {
        record_created(root, *scope);
    }
    let code = match result {
        Ok(code) => code,
        Err(e) => {
            // A closed stderr must not turn exit 1 into a panic (101).
            let _ = writeln!(
                std::io::stderr(),
                "error: {}",
                report::terminal_safe(&format!("{e:#}"))
            );
            report::error(&e);
            1
        }
    };
    tell_not_removed();
    report::result(i32::from(code), None);
    ExitCode::from(code)
}

/// Say on stderr which folders of its own the harness did not remove, a line
/// for those it left on purpose and one for those it could not remove; no exit
/// code hangs on it.
fn tell_not_removed() {
    for words in harness_oracle::not_removed() {
        let _ = writeln!(
            std::io::stderr(),
            "harness: {}",
            report::terminal_safe(&words)
        );
    }
}

/// The first command that made `root`'s ledger records it as made on this
/// computer, and writes the ledger's `.gitignore`; a failure is said on
/// stderr, never fatal.
fn record_created(root: &Path, scope: adopt::Scope) {
    if let Err(e) = adopt::record_created(root, scope) {
        let _ = writeln!(
            std::io::stderr(),
            "harness: could not record {} as made on this computer ({}); the next command will \
             ask for `--adopt`",
            root.display(),
            report::terminal_safe(&e.to_string())
        );
    }
    // The token and the locks are the harness's scratch: the ledger's
    // first command writes the same `.gitignore` the map writes, so they
    // never show up in `git status` (never over one already there).
    if scope == adopt::Scope::Project && root.join(harness_core::ledger::MIGRATION_DIR).is_dir() {
        if let Err(e) = harness_oracle::projectmap::mapfile::write_gitignore(root) {
            let _ = writeln!(
                std::io::stderr(),
                "harness: could not write {}/.gitignore ({}); git will list the harness's \
                 scratch files until you add one",
                root.join(harness_core::ledger::MIGRATION_DIR).display(),
                report::terminal_safe(&e.to_string())
            );
        }
    }
}

/// [`record_created`] for the project `harness demo` made.
pub(crate) fn record_made_here(root: &Path) {
    record_created(root, adopt::Scope::Project);
}

/// Run one command.
fn run(cmd: Cmd) -> Result<u8> {
    match cmd {
        Cmd::Doctor => doctor::cmd_doctor(),
        Cmd::Demo { to, all } => demo::cmd_demo(to, all),
        Cmd::Scan { target } => cmd_scan(target),
        Cmd::Plan { target, cut_again } => cmd_plan(target, cut_again.as_deref()),
        Cmd::Verify {
            unit: Some(unit),
            behind: false,
            made_elsewhere: false,
            target,
            allow_unsandboxed,
        } => cmd_verify(unit, target, allow_unsandboxed),
        Cmd::Verify {
            unit: None,
            behind: true,
            made_elsewhere: false,
            target,
            allow_unsandboxed,
        } => behind::cmd_verify_behind(target, allow_unsandboxed),
        Cmd::Verify {
            unit: None,
            behind: false,
            made_elsewhere: true,
            target,
            allow_unsandboxed,
        } => cmd_verify_made_elsewhere(target, allow_unsandboxed),
        // Refused in `main` before anything runs (`verify_usage`).
        Cmd::Verify { .. } => bail!("say which piece to verify, or --behind, or --made-elsewhere"),
        Cmd::State {
            cmd: StateCmd::Status { target },
        } => cmd_status(target),
        Cmd::Features { cmd } => match cmd {
            FeaturesCmd::Init { target } => features::cmd_init(target),
            FeaturesCmd::Save {
                expect,
                bytes,
                target,
            } => features::cmd_save(target, expect, bytes),
            FeaturesCmd::Map {
                target,
                allow_unsandboxed,
            } => features::cmd_map(target, allow_unsandboxed),
        },
        Cmd::Inputs {
            cmd:
                InputsCmd::Check {
                    target,
                    allow_unsandboxed,
                    max_inputs,
                },
        } => inputs::cmd_check(target, allow_unsandboxed, max_inputs),
        Cmd::OwnTests { cmd } => match cmd {
            OwnTestsCmd::Init { target } => own_tests::cmd_init(target),
            OwnTestsCmd::Run { target, suite } => own_tests::cmd_run(target, suite.as_deref()),
        },
        Cmd::Export {
            to,
            name,
            target,
            allow_unsandboxed,
        } => export::cmd_export(target, to.as_deref(), name.as_deref(), allow_unsandboxed),
        Cmd::Build {
            to,
            target,
            allow_unsandboxed,
        } => build::cmd_build(target, &to, allow_unsandboxed),
        Cmd::Project {
            cmd:
                ProjectCmd::Map {
                    target,
                    allow_unsandboxed,
                    configuration,
                    flags,
                    all,
                },
        } => project::cmd_map(target, allow_unsandboxed, configuration, flags, all),
        Cmd::Project {
            cmd:
                ProjectCmd::Accept {
                    id,
                    target,
                    keeps,
                    run_name,
                    run_with,
                    allow_unsandboxed,
                },
        } => project_accept::cmd_accept(id, target, keeps, run_name, run_with, allow_unsandboxed),
        Cmd::Project {
            cmd:
                ProjectCmd::Ask {
                    target,
                    build,
                    programs,
                    provider,
                    model,
                    allow_guessed,
                },
        } => project_ask::cmd_ask(project_ask::AskArgs {
            target,
            build,
            programs,
            provider,
            model,
            allow_guessed,
        }),
        Cmd::Perf { cmd } => match cmd {
            PerfCmd::Run {
                target,
                units,
                workloads,
                runs,
                as_it_stands_only,
                c_only,
                allow_unsandboxed: _,
            } => perf::cmd_run(target, units, workloads, runs, as_it_stands_only, c_only),
            PerfCmd::Init { target } => perf::cmd_init(target),
            PerfCmd::Save {
                expect,
                bytes,
                target,
            } => perf::cmd_save(target, expect, bytes),
            PerfCmd::Show {
                target,
                no_check,
                allow_unsandboxed,
            } => perf::cmd_show(target, no_check, allow_unsandboxed),
            PerfCmd::Budget { value, target } => perf::cmd_budget(target, value),
            PerfCmd::Accept { unit, undo, target } => perf::cmd_accept(target, unit, undo),
        },
        Cmd::Detect { target } => cmd_detect(target),
        Cmd::Observe { target } => cmd_observe(target),
        Cmd::Review {
            finding,
            uphold_dismiss,
            reinstate,
            note,
            target,
        } => cmd_review(finding, uphold_dismiss, reinstate, note, target),
        Cmd::Migrate {
            unit,
            target,
            provider,
            model,
            promote,
            no_promote,
            allow_unsandboxed,
            retry,
            attempt,
            steer,
            from,
            steer_speed,
            steer_worth_knowing,
            requester,
            answer,
            answer_key,
            answer_bytes,
        } => cmd_migrate(MigrateArgs {
            unit,
            target,
            provider,
            model,
            promote,
            no_promote,
            allow_unsandboxed,
            retry,
            attempt,
            steer,
            from,
            steer_speed,
            steer_worth_knowing,
            requester,
            answer,
            answer_key,
            answer_bytes,
        }),
        Cmd::Override {
            unit,
            dir,
            note,
            target,
            allow_unsandboxed,
        } => hand_edit::cmd_override(unit, dir, note, target, allow_unsandboxed),
        Cmd::Promote {
            unit,
            attempt,
            target,
            replace,
            allow_unsandboxed,
        } => promote::cmd_promote(unit, attempt, target, replace, allow_unsandboxed),
        Cmd::SyncRuntime { target, check } => cmd_sync_runtime(target, check),
        Cmd::Allow {
            unit,
            what,
            yes,
            take_back,
            target,
        } => allow::cmd_allow(unit, what, yes, take_back, target),
        Cmd::DropTry {
            unit,
            attempt,
            target,
        } => drop_try::cmd_drop_try(unit, attempt, target),
        Cmd::Bench { cmd } => bench::run(cmd),
        Cmd::Run {
            target,
            provider,
            model,
            allow_unsandboxed,
            list,
            to,
            name,
        } => run::cmd_run(run::RunArgs {
            target,
            provider,
            model,
            allow_unsandboxed,
            list,
            to,
            name,
            then_finish: true,
        }),
        Cmd::GenDriver {
            unit,
            target,
            allow_unsandboxed,
            measure_again: true,
            ..
        } => gen_driver::cmd_measure_again(&unit, &target, allow_unsandboxed),
        Cmd::GenDriver {
            unit,
            target,
            missed: true,
            ..
        } => missed::cmd_missed(&unit, &target),
        Cmd::GenDriver {
            unit,
            target,
            allow_unsandboxed,
            rule_out: Some(key),
            because,
            ..
        } => missed::cmd_rule_out(&unit, &key, because.as_deref(), &target, allow_unsandboxed),
        Cmd::GenDriver {
            unit,
            target,
            allow_unsandboxed,
            take_back: Some(key),
            because,
            ..
        } => missed::cmd_take_back(&unit, &key, because.as_deref(), &target, allow_unsandboxed),
        Cmd::GenDriver {
            unit,
            target,
            provider,
            model,
            promote,
            allow_unsandboxed,
            retry,
            attempt,
            requester,
            answer,
            answer_key,
            answer_bytes,
            measure_again: false,
            missed: false,
            rule_out: None,
            take_back: None,
            because: _,
        } => gen_driver::cmd_gen_driver(gen_driver::GenDriverArgs {
            unit,
            target,
            provider,
            model,
            promote,
            allow_unsandboxed,
            retry,
            attempt,
            requester,
            answer,
            answer_key,
            answer_bytes,
        }),
    }
}

fn cmd_scan(target: TargetArg) -> Result<u8> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "scan")?;
    let facts = scan_target(&ctx)?;
    out(format!(
        "scan: {} files, {} symbols, {} refs -> {}",
        facts.files.len(),
        facts.symbols.len(),
        facts.refs.len(),
        ledger.facts_path().display()
    ));
    scan_against_map(&ctx, &facts);
    if !demo::running() {
        out(format!(
            "scan: next, cut the code into units: `{}`",
            hint(&ctx, "plan")
        ));
    }
    Ok(0)
}

/// The scan checked against the compiler: for each scanned file the project
/// map holds (compiled, unchanged since), the external functions its object
/// defines that the scan did not find, one bounded line per file (and a
/// `scan-missed` event). No map, or one that cannot be read: nothing said
/// (`plan` says the map's trouble).
fn scan_against_map(ctx: &TargetContext, facts: &Facts) {
    let Ok(Some(built)) = planner::built_symbols_in(ctx) else {
        return;
    };
    // A function a header defines and the build compiles into one C file
    // is that file's (planner::header_functions).
    let placed = planner::header_functions(facts, &built.functions);
    for file in &facts.files {
        let Some(made) = built.functions.get(&file.path) else {
            continue;
        };
        let scanned: Vec<String> = facts
            .symbols
            .iter()
            .filter(|s| s.kind == "function" && s.file == file.path && s.visibility == "public")
            .map(|s| s.name.clone())
            .chain(
                placed
                    .iter()
                    .filter(|p| p.file == file.path)
                    .map(|p| p.name.clone()),
            )
            .collect();
        let missing = planner::not_scanned(&scanned, made);
        if missing.is_empty() {
            continue;
        }
        out(format!(
            "scan: {}",
            harness_core::program::scan_missed_words(&file.path, &missing)
        ));
        #[derive(serde::Serialize)]
        struct MissedEvent<'a> {
            k: &'static str,
            file: &'a str,
            functions: &'a [String],
        }
        report::event(&MissedEvent {
            k: "scan-missed",
            file: &file.path,
            functions: &missing,
        });
    }
}

/// Say, once, that no piece holds the program's start when the harness
/// knows the target is a program (`harness_core::program::start_gap`):
/// `prefix` the command's (`plan`, `status`), and a `no-program-start`
/// event. A warning only: nothing is refused.
fn say_start_gap(ctx: &TargetContext, facts: &Facts, plan_doc: &Plan, prefix: &str) {
    let mains = harness_core::program::mains_in_map(&ctx.root, facts);
    let none = harness_core::program::no_pieces(&Ledger::of(ctx), plan_doc);
    let tool = ctx.tool.as_deref();
    let Some(gap) = harness_core::program::start_gap(plan_doc, tool, mains.as_deref(), &none)
    else {
        return;
    };
    out(format!("{prefix}: {}", gap.words));
    #[derive(serde::Serialize)]
    struct GapEvent<'a> {
        k: &'static str,
        files: &'a [String],
        words: &'a str,
    }
    report::event(&GapEvent {
        k: "no-program-start",
        files: &gap.files,
        words: &gap.words,
    });
}

/// Scan `ctx` and write `facts.jsonl` (the body of `harness scan`).
pub(crate) fn scan_target(ctx: &TargetContext) -> Result<Facts> {
    let ledger = Ledger::of(ctx);
    let (facts, notes) = harness_scan::CFrontend.scan_reporting(ctx)?;
    for (path, why) in &notes.skipped {
        // Never read (a FIFO or a device would block the scan forever), or
        // could not be: a note of that path, never a stop.
        out(format!(
            "scan: skipped {}: {}",
            harness_core::text::safe_line(
                &path
                    .strip_prefix(&ctx.root)
                    .unwrap_or(path)
                    .to_string_lossy()
            ),
            harness_core::text::safe_line(why)
        ));
    }
    for path in &notes.too_large {
        out(format!(
            "scan: {} is over 8 MiB: recorded, not parsed",
            harness_core::text::safe_line(path)
        ));
    }
    for path in &notes.not_utf8 {
        out(format!(
            "scan: {} is not UTF-8: parsed from its bytes",
            harness_core::text::safe_line(path)
        ));
    }
    for line in notes.ambiguous_lines() {
        // A header whose include lands differently under two listed files:
        // recorded with no edge, said here, settled by the configuration.
        out(format!("scan: {}", harness_core::text::safe_line(&line)));
    }
    std::fs::create_dir_all(ledger.dir()).context("creating migration dir")?;
    facts.store(&ledger.facts_path())?;
    Ok(facts)
}

/// Refuse stale facts (`error.kind = "stale"`) with the scan to run
/// ([`harness_core::features::SinceScan::refusal`]).
pub(crate) fn facts_are_current(ctx: &TargetContext, facts: &Facts) -> Result<()> {
    match harness_core::features::since_scan(ctx, facts).refusal(ctx.tool.as_deref()) {
        Some(stale) => Err(stale.into()),
        None => Ok(()),
    }
}

/// Why a `save` stopped: `file` is not the one its `--expect` names. `now`
/// is what `--expect` is to be for the file as it is (`none` when there is
/// none): nothing else on the command line tells a person.
pub(crate) fn changed_since(file: &str, now: &str) -> String {
    let next = match now {
        "none" => "There is no such file now: to write a new one, give `--expect none`".to_string(),
        now => format!(
            "Its fingerprint now is {now}: when the file on disk is the one to replace, give \
             `--expect {now}`"
        ),
    };
    format!("{file} changed since the edit started; nothing was saved. {next}")
}

/// `harness <cmd>` as a next-step hint spells it for `ctx`'s target: with
/// `--tool <id>` when a mapped tool is open, so the hint run as written
/// opens the same tool (docs/PROJECT-MAP-DESIGN.md §3.7).
pub(crate) fn hint(ctx: &TargetContext, cmd: &str) -> String {
    harness_core::runtime_view::command_line(cmd, ctx.tool.as_deref())
}

pub(crate) use harness_core::runtime_view::MODEL_FLAGS;

/// [`hint`] for a command that asks a model (`gen-driver`, `migrate`): with
/// [`MODEL_FLAGS`] after it.
pub(crate) fn model_hint(ctx: &TargetContext, cmd: &str) -> String {
    format!("{} {MODEL_FLAGS}", hint(ctx, cmd))
}

/// The two lines after a try that ended `blocked` (`migrate` and
/// `gen-driver`): the model's own reason, as its reply gives it
/// ([`harness_core::status::attempt_blocked_reason`]), and what to do next.
/// Nothing for any other outcome.
pub(crate) fn blocked_lines(
    ctx: &TargetContext,
    ledger: &harness_core::ledger::Ledger,
    record: &harness_core::attempts::AttemptRecord,
    unit_id: &str,
    test_program: bool,
) -> Vec<String> {
    if record.outcome != "blocked" {
        return Vec::new();
    }
    let (stage, answered) = if test_program {
        (
            "gen-driver",
            "the model answered that no test program can check this piece",
        )
    } else {
        (
            "migrate",
            "the model answered that it cannot translate this piece",
        )
    };
    let said = match harness_core::status::attempt_blocked_reason(ledger, record) {
        Some(words) => format!(": \u{201c}{words}\u{201d}"),
        None => ", and gave no reason".to_string(),
    };
    let next = if test_program {
        format!(
            "{stage}: next: the piece can stay C, which changes nothing else; to ask again: `{}`",
            model_hint(ctx, &format!("gen-driver {unit_id} --retry"))
        )
    } else {
        format!(
            "{stage}: next: write its Rust by hand and record it with `{}`, or ask again: `{}`",
            hint(ctx, &format!("override {unit_id} <folder>")),
            model_hint(ctx, &format!("migrate {unit_id} --retry"))
        )
    };
    vec![format!("{stage}: {answered}{said}"), next]
}

/// The awaiting line of an `external` hand-off (`gen-driver`, `migrate`,
/// `observe`): where the reply goes, the envelope it is written in
/// (docs/SCHEMAS.md "Global rules") and the command to run again. With
/// `model` (the commands that take `--model`), it also says whose answer is
/// recorded and how to name another: the model is part of the request's
/// key, so `--model` is given before the reply is written, never after.
pub(crate) fn handoff_line(
    cmd: &str,
    traces: &std::path::Path,
    resume: &str,
    model: Option<&str>,
) -> String {
    let who = match model {
        Some(m) => format!(
            " (the answer is recorded as `{}`'s; if another model or a person answers, first \
             run it with --model naming who answers: that writes the request to answer)",
            harness_core::text::safe_line(m)
        ),
        None => String::new(),
    };
    format!(
        "{cmd}: external provider mode — write the reply beside its request under {} as the \
         envelope {} (the model's reply as its \"text\"; {}), then re-run: {resume}{who}",
        traces.display(),
        harness_llm::adapters::ENVELOPE,
        harness_llm::adapters::NO_LIMIT_HERE
    )
}

/// What a facts load says when it fails: the scan to run.
pub(crate) fn loading_facts(ctx: &TargetContext) -> String {
    format!("loading facts (run `{}` first)", hint(ctx, "scan"))
}

/// The target's facts; none yet is one plain sentence naming the scan to
/// run (never the file system's error twice over).
pub(crate) fn load_facts(ctx: &TargetContext, ledger: &Ledger) -> Result<Facts> {
    match Facts::load(&ledger.facts_path()) {
        Ok(facts) => Ok(facts),
        Err(e) if e.is_not_found() => {
            bail!("there are no facts yet: run `{}` first", hint(ctx, "scan"))
        }
        Err(e) => Err(anyhow::Error::new(e).context(loading_facts(ctx))),
    }
}

/// Refuse to go on with parts of a cut file that may no longer be the same
/// program as the file: before anything is asked or built, with the sentence
/// that says what to do ([`harness_core::cut::out_of_date`]).
pub(crate) fn parts_are_current(ctx: &TargetContext) -> Result<()> {
    match harness_core::cut::out_of_date(ctx)? {
        Some(why) => bail!(why),
        None => Ok(()),
    }
}

/// How many files a scan would record otherwise than the facts do: the
/// core's one rule ([`harness_core::features::since_scan`]), counted.
pub(crate) fn stale_fact_files(ctx: &TargetContext, facts: &Facts) -> usize {
    harness_core::features::since_scan(ctx, facts).count()
}

/// Progress of the check of a cut: a line per step.
struct CutProgress;

impl harness_oracle::InputsProgress for CutProgress {
    fn message(&mut self, text: &str) {
        out(format!("plan: {text}"));
    }

    fn runs(&mut self, _: u64, _: u64) {}
}

/// Bring the target's cut files up to date ([`harness_oracle::keep_cuts`]),
/// and scan again when they changed: what the plan is then made from. The
/// lines say what was done and what was not.
fn cut_files(
    target: &TargetArg,
    again: Option<&str>,
) -> Result<(TargetContext, harness_oracle::CutsKept)> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    // Facts that are out of date are the plan's to refuse, before any new
    // file is cut on their word.
    let facts = Facts::load(&ledger.facts_path())
        .ok()
        .filter(|facts| stale_fact_files(&ctx, facts) == 0);
    let plan_doc = match ledger.plan_path().exists() {
        true => Some(Plan::load(&ledger.plan_path())?),
        false => None,
    };
    let kept = harness_oracle::keep_cuts(
        &ctx,
        facts.as_ref(),
        plan_doc.as_ref(),
        again,
        &mut CutProgress,
    )?;
    if !kept.changed {
        return Ok((ctx, kept));
    }
    let ctx = target.load()?;
    scan_target(&ctx)?;
    Ok((ctx, kept))
}

fn cmd_plan(target: TargetArg, cut_again: Option<&str>) -> Result<u8> {
    let _lock = lock_ledger(&Ledger::of(&target.load()?), "plan")?;
    let (ctx, cuts) = cut_files(&target, cut_again)?;
    // Before the plan is made: it may stop at a scan that is out of date,
    // and what became of the cut files says why and what to do.
    for note in &cuts.notes {
        out(format!("plan: {note}"));
    }
    let (mut changes, order_line, units) = plan_target(&ctx)?;
    changes.splice(0..0, cuts.changes);
    if changes.is_empty() {
        out(format!("plan: no changes ({units} units)"));
    } else {
        for c in &changes {
            out(format!("plan: {c}"));
        }
    }
    out(format!("plan: execution order: {order_line}"));
    let ledger = Ledger::of(&ctx);
    let plan_doc = Plan::load(&ledger.plan_path())?;
    // The plan was just made from these facts: they load.
    if let Ok(facts) = Facts::load(&ledger.facts_path()) {
        say_start_gap(&ctx, &facts, &plan_doc, "plan");
        say_memory_checker_note(&ctx, &facts, &plan_doc);
        for line in allow::waiting_lines(&ctx, &plan_doc, &facts) {
            out(format!("plan: {line}"));
        }
        if let Some(next) = plan_next_step(&ctx, &plan_doc, &facts).filter(|_| !demo::running()) {
            out(format!("plan: next, {next}"));
        }
    }
    Ok(0)
}

/// What `plan` says of C that names the memory checker, and of the switches
/// its builds are given ([`harness_core::memory_checker`]); nothing for a
/// program that does neither.
fn say_memory_checker_note(ctx: &TargetContext, facts: &Facts, plan_doc: &Plan) {
    use harness_core::memory_checker::{
        config_rel, defined_by_the_project, notice, Switches, SETTING,
    };
    let Ok(switches) = Switches::of(&ctx.config) else {
        return;
    };
    let mut lines = match notice(ctx, facts, plan_doc) {
        Some(notice) => notice.lines(ctx, &switches),
        None if switches.is_empty() => Vec::new(),
        None => vec![format!(
            "the builds with the memory checker, and no others, are given {} ({SETTING} in {}), \
             though no C of the program names the checker",
            switches.words(),
            config_rel(ctx)
        )],
    };
    lines.extend(defined_by_the_project(ctx, facts, plan_doc, &switches));
    for line in lines {
        out(format!("plan: {line}"));
    }
}

/// The next step after `plan`, by the plan run's one rule
/// ([`harness_core::plan_run`]): `harness run` for every piece a run takes,
/// then the first of them alone, with the step it needs — never a piece a
/// run leaves out (set aside, staying C, a green try waiting); when it
/// takes none, the first piece left out and why. `None` when every piece
/// is in Rust.
fn plan_next_step(ctx: &TargetContext, plan_doc: &Plan, facts: &Facts) -> Option<String> {
    use harness_core::plan_run::{self, Step};
    let pieces = plan_run::pieces_now(ctx, &Ledger::of(ctx), plan_doc, facts).ok()?;
    let asks = plan_run::Asks::resolve(&ctx.config.llm, None, None);
    let run = plan_run::plan_run(&pieces, Some(&asks));
    let Some(first) = run.taken.first() else {
        // Nothing can move: the first piece left out, and why.
        let left = run.left_out.first()?;
        return Some(format!(
            "no piece can move now — {}: {}",
            left.id,
            left.why.words(&left.id, ctx.tool.as_deref())
        ));
    };
    let id = &first.id;
    let all = model_hint(ctx, "run");
    let alone = run::one_piece(ctx, id, &first.step);
    Some(match (run.taken.len(), first.step) {
        // The piece holding the program's start has no test program to
        // write: it is judged as the whole program (`gen-driver` refuses it).
        (1, Step::Start { .. }) => format!(
            "move the last piece, which holds the program's start (it is judged as the whole \
             program, so it needs no test program): `{all}`, or alone: `{alone}`"
        ),
        (1, _) => format!("move {id}: `{all}`, or alone: `{alone}`"),
        (n, step) => format!(
            "move the {n} pieces that can move, one after another: `{all}`; or one at a time, \
             starting with {id}'s {}: `{alone}`",
            step.words().trim_start_matches("its ")
        ),
    })
}

/// Reconcile and write `plan.toml` (the body of `harness plan`): returns the
/// change lines, the execution-order line and the unit count.
pub(crate) fn plan_target(ctx: &TargetContext) -> Result<(Vec<String>, String, usize)> {
    let ledger = Ledger::of(ctx);
    let facts = crate::load_facts(ctx, &ledger)?;
    // Planning from stale facts would write stale hashes and strand verify
    // in a refusal loop — refuse up front instead.
    facts_are_current(ctx, &facts)?;
    let mut planned = planner::plan_in_memory(ctx, &facts)?;
    // Never an accepted piece set aside for a map that says nothing of it.
    harness_core::program::map_holds_the_plan_back(ctx, &facts, &planned)?;
    if let planner::MapRead::Unread(why) = &planned.map {
        let _ = writeln!(
            std::io::stderr(),
            "harness: the project map ({}) could not be read ({}): run `{}` again; planning from \
             the scan alone",
            harness_core::ledger::PROJECT_MAP_FILE,
            report::terminal_safe(why),
            harness_core::runtime_view::command_line("project map", None)
        );
    }
    let mut changes = std::mem::take(&mut planned.changes);
    say_why_set_aside(ctx, &facts, &planned, &mut changes);
    let planner::Planned {
        before,
        plan: reconciled,
        content,
        yeses_gone,
        units,
        ..
    } = planned;
    let plan_path = ledger.plan_path();
    // Validated in memory, and only then written (a corrupt plan must never
    // reach disk).
    let order = reconciled
        .execution_order()
        .context("reconciled plan failed validation; plan.toml was NOT modified")?;
    let order_line = order
        .iter()
        .map(|u| u.id.as_str())
        .collect::<Vec<_>>()
        .join(" -> ");
    harness_core::ledger::write_atomic(&plan_path, content.as_bytes())?;
    // Out of this computer's record too, after the plan: a yes left there
    // alone gives nothing. With them the yeses of a piece that was cut apart,
    // which went with it.
    for gone in yeses_gone {
        harness_core::adopt::say_yes(&plan_path, &gone.unit, gone.permission, false)?;
    }
    for unit in before.iter().flat_map(|plan| &plan.units) {
        if reconciled.units.iter().all(|u| u.id != unit.id) {
            for permission in &unit.said_here {
                harness_core::adopt::say_yes(&plan_path, &unit.id, *permission, false)?;
            }
        }
    }
    Ok((changes, order_line, units))
}

/// Put after the change line of each unit this plan set aside why no piece is
/// made of its files and what a person can do about it: the words `harness
/// state status` has from then on, but where the project map does not speak
/// of its C as it is. A unit whose C other pieces hold has them in its line
/// already.
fn say_why_set_aside(
    ctx: &TargetContext,
    facts: &Facts,
    planned: &planner::Planned,
    changes: &mut Vec<String>,
) {
    use harness_core::program::{map_behind, no_piece, stands_still, way_back, NoPiece};
    let (before, now) = (&planned.before, &planned.plan);
    let was_aside = |id: &str| {
        before.as_ref().is_some_and(|plan| {
            (plan.units.iter()).any(|u| u.id == id && u.status == harness_core::UnitStatus::Blocked)
        })
    };
    for unit in (now.units.iter()).filter(|u| u.blocked_by_plan && !was_aside(&u.id)) {
        let why = match (
            no_piece(Some(facts), now, unit),
            stands_still(facts, now, unit),
        ) {
            (Some(none @ NoPiece::Left(_)), _) => format!(
                "{}, {}; {}",
                none.words(),
                harness_core::status::NO_PIECE_WORDS,
                way_back(ctx, unit, &none)
            ),
            (None, Some(still)) => {
                match map_behind(ctx, facts, planned, std::iter::once(unit.id.as_str())) {
                    Some(behind) => format!(
                        "{}: {}; run {} and plan again",
                        harness_core::ledger::PROJECT_MAP_FILE,
                        behind.words(),
                        behind.commands(ctx)
                    ),
                    None => format!("{}; {}", still.words(), still.way_on(now, ctx)),
                }
            }
            _ => continue,
        };
        let line = plan::set_aside_line(&unit.id);
        match changes.iter_mut().find(|c| **c == line) {
            Some(change) => change.push_str(&format!(": {why}")),
            None => changes.push(format!("unit {}: {why}", unit.id)),
        }
    }
}

/// Every command that builds or runs target- or model-derived code refuses
/// on platforms without a sandbox unless the user explicitly accepts the risk
/// (docs/SCHEMAS.md "Trust boundaries") — regardless of provider: an
/// `external` candidate and the target's own driver.c run just the same.
pub(crate) fn require_sandbox(allow_unsandboxed: bool, what: &str) -> Result<()> {
    if harness_oracle::sandbox_mode() == "none" && !allow_unsandboxed {
        bail!(
            "no sandbox is available on this platform; `{what}` builds and runs target- and \
             model-derived code unconfined — pass --allow-unsandboxed to accept that"
        );
    }
    Ok(())
}

/// [`safe_ledger_dir`] for a run that must create nothing: every component
/// must already be a real directory (never a symlink).
fn existing_ledger_dir(ctx: &TargetContext, components: &[&str]) -> Result<PathBuf> {
    let mut cur = ctx.root.clone();
    for comp in ledger_components(ctx, components) {
        cur = cur.join(comp);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_dir() => {}
            _ => bail!("{} is not a real directory", cur.display()),
        }
    }
    Ok(cur)
}

/// The parts from the target root down to `components` inside its ledger:
/// the ledger's own (`migration`, or `migration/tools/<id>`), then them.
pub(crate) fn ledger_components(ctx: &TargetContext, components: &[&str]) -> Vec<String> {
    let mut parts = ctx.ledger_parts();
    parts.extend(components.iter().map(|c| c.to_string()));
    parts
}

/// A directory inside the target's ledger (`components` below the ledger
/// folder) that is guaranteed not to be (or pass through) a symlink: created
/// level by level under the canonical target root, refusing any component
/// that is not a real directory. Target-owned trees are hostile — a
/// committed `traces -> /elsewhere` must not redirect harness writes.
pub(crate) fn safe_ledger_dir(ctx: &TargetContext, components: &[&str]) -> Result<PathBuf> {
    let mut cur = ctx.root.clone();
    for comp in ledger_components(ctx, components) {
        cur = cur.join(comp);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!(
                    "{} is not a real directory; refusing to write through it",
                    cur.display()
                )
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&cur).with_context(|| format!("creating {}", cur.display()))?;
            }
            Err(e) => return Err(e).with_context(|| format!("inspecting {}", cur.display())),
        }
    }
    Ok(cur)
}

/// `verify` takes a piece, `--behind` or `--made-elsewhere`, exactly one:
/// the refusal's words when it was given two of them, or none.
fn verify_usage(cmd: &Cmd) -> Option<&'static str> {
    match cmd {
        Cmd::Verify {
            behind: true,
            made_elsewhere: true,
            ..
        } => Some(
            "--behind and --made-elsewhere pick different pieces: give one of them (harness \
             verify --behind, or harness verify --made-elsewhere), not both",
        ),
        Cmd::Verify {
            unit: Some(_),
            made_elsewhere: true,
            ..
        } => Some(
            "give one piece to verify, or --made-elsewhere for every piece last checked \
             elsewhere, not in this folder on this computer — not both",
        ),
        Cmd::Verify {
            unit: Some(_),
            behind: true,
            ..
        } => Some(
            "give one piece to verify, or --behind for every piece not yet checked on the \
             program as it stands — not both",
        ),
        Cmd::Verify {
            unit: None,
            behind: false,
            made_elsewhere: false,
            ..
        } => Some(
            "say which piece to verify (harness verify <UNIT>), or --behind for every piece \
             not yet checked on the program as it stands, or --made-elsewhere for every piece \
             last checked elsewhere, not in this folder on this computer",
        ),
        _ => None,
    }
}

/// "1 piece", "3 pieces".
fn pieces(n: usize) -> String {
    format!("{n} piece{}", if n == 1 { "" } else { "s" })
}

/// The pieces `pick` takes, in plan order, read as `state status` reads
/// them ([`harness_core::status::unit_report`]), with the target they were
/// read in: what `verify --behind` and `verify --made-elsewhere` share.
fn pieces_where(
    target: &TargetArg,
    pick: impl Fn(&Ledger, &harness_core::plan::Unit, &harness_core::status::UnitReport) -> bool,
) -> Result<(TargetContext, Vec<String>)> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let plan_doc = Plan::load(&ledger.plan_path())?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid; fix it before verifying")?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    let now = harness_core::features::FeaturesNow::compute(
        &ctx,
        &facts,
        &harness_core::features::FeatureSnapshot::load(&ctx),
    );
    let mut picked = Vec::new();
    let lookup = harness_core::deps::Lookup::new(&plan_doc);
    for unit in &plan_doc.units {
        let r = harness_core::status::unit_report_in(
            &ctx,
            &ledger,
            &facts,
            &lookup,
            unit,
            now.as_ref(),
        )?;
        if pick(&ledger, unit, &r) {
            picked.push(unit.id.clone());
        }
    }
    Ok((ctx, picked))
}

/// The line before each piece of a many-pieces verify: `verify: u-a (1 of
/// 3)`.
fn piece_of(unit: &str, i: usize, n: usize) -> String {
    format!("verify: {unit} ({} of {n})", i + 1)
}

/// The one line `verify --made-elsewhere` says when no check came with the
/// folder.
const NOTHING_MADE_ELSEWHERE: &str =
    "verify: every check here was made in this folder on this computer: there is nothing to re-check";

/// `harness verify --made-elsewhere`: [`cmd_verify`] on every piece whose
/// last check was made elsewhere, before the person adopted
/// this folder (`made-elsewhere` in `state status`), in plan order, each
/// preceded by its "(1 of 3)" line. Unlike `--behind`, a piece that fails
/// (red, or a verify that cannot run) does not stop the others: each is a
/// claim of its own, to be made here. It ends with one summary line, and
/// exits 0 only when every piece ended green; otherwise with the first
/// failing piece's own exit (1 for a verify that could not run).
fn cmd_verify_made_elsewhere(target: TargetArg, allow_unsandboxed: bool) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness verify")?;
    let linked = std::cell::RefCell::new(Vec::new());
    let (ctx, picked) = pieces_where(&target, |_, _, r| {
        linked.borrow_mut().extend(r.linked_words());
        r.made_elsewhere
    })?;
    let n = picked.len();
    if n == 0 {
        out(NOTHING_MADE_ELSEWHERE.to_string());
        return Ok(0);
    }
    let mut failed: Vec<String> = Vec::new();
    let mut not_judged: Vec<&str> = Vec::new();
    let mut found: Vec<String> = Vec::new();
    let mut exit = 0;
    for (i, unit) in picked.iter().enumerate() {
        out(piece_of(unit, i, n));
        let ended = verify_after(unit.clone(), target.clone(), allow_unsandboxed, &mut found);
        let code = match ended {
            Ok(code) => code,
            // Neither green nor red: named apart.
            Err(e) if behind::say_no_verdict(&e) => {
                not_judged.push(unit);
                exit = if exit == 0 { 1 } else { exit };
                continue;
            }
            Err(e) => {
                out(format!("verify: {unit} could not be checked: {e:#}"));
                1
            }
        };
        if code != 0 {
            failed.push(unit.clone());
            if exit == 0 {
                exit = code;
            }
        }
    }
    if n > not_judged.len() {
        out(made_elsewhere_summary(&ctx, n - not_judged.len(), &failed));
    }
    for words in linked.into_inner() {
        out(format!("verify: {words}"));
    }
    behind::say_not_judged(&ctx, &not_judged);
    Ok(exit)
}

/// The last line of `verify --made-elsewhere`, in the cockpit's words:
/// `verify: 18 pieces checked on this computer`, or `verify: 17 of 18
/// pieces checked on this computer; u-x failed: `harness verify u-x` shows
/// why` (several failed: each named, and the command for each).
fn made_elsewhere_summary(ctx: &TargetContext, n: usize, failed: &[String]) -> String {
    let (names, command) = match failed {
        [] => return format!("verify: {} checked on this computer", pieces(n)),
        [one] => (
            one.clone(),
            format!("`{}` shows why", hint(ctx, &format!("verify {one}"))),
        ),
        [rest @ .., last] => (
            format!("{} and {last}", rest.join(", ")),
            format!("`{}` on each shows why", hint(ctx, "verify <unit>")),
        ),
    };
    format!(
        "verify: {} of {} checked on this computer; {names} failed: {command}",
        n - failed.len(),
        pieces(n)
    )
}

fn cmd_verify(unit_id: String, target: TargetArg, allow_unsandboxed: bool) -> Result<u8> {
    verify_after(unit_id, target, allow_unsandboxed, &mut Vec::new())
}

/// [`cmd_verify`], in a command that checks one piece after another.
/// `found`: the pieces whose Rust was found, earlier in this command, to
/// stand in the way of another's check; those found now are added. When the
/// same is seen here, they are tried first.
fn verify_after(
    unit_id: String,
    target: TargetArg,
    allow_unsandboxed: bool,
    found: &mut Vec<String>,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness verify")?;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, &format!("verify {unit_id}"))?;
    let plan_path = ledger.plan_path();
    let plan_doc = Plan::load(&plan_path)?;
    // Structural validation on every load (docs/SCHEMAS.md): never run the
    // oracle against a plan with duplicate ids, missing deps, or cycles.
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid; fix it before verifying")?;
    let unit = plan_doc.unit(&unit_id)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    // Before the recovery, which can end in `verified`.
    may_be_accepted_first(&ctx, &facts, &plan_doc, unit)?;
    promote::recover_promotion(&ctx, &ledger, unit)?;

    // Stale-plan refusal (docs/SCHEMAS.md): the tree must match what was planned.
    parts_are_current(&ctx)?;
    let closure = facts.include_closure(&unit.files);
    let current = hash::file_set_hash_on_disk(&ctx.root, &closure)?;
    if current != unit.source_hash {
        return Err(Error::Stale {
            subject: format!("unit `{unit_id}`"),
            hint: format!(
                "source changed since planning (plan {} vs tree {current}); run `{}`, then \
                 `{}`, review the diff, then re-verify",
                unit.source_hash,
                hint(&ctx, "scan"),
                hint(&ctx, "plan")
            ),
        }
        .into());
    }

    if let Some(stops) = allow::stops_a_check(&ctx, &ledger, &facts, unit) {
        bail!(stops.why);
    }

    // The person's features, loaded once for this run (docs/FEATURES-DESIGN.md
    // §2.2): a file with an error is said and never blocks the verify.
    let features = harness_core::features::FeatureSnapshot::load(&ctx);
    announce_features(&features);
    // Each kind on its own kind of piece: the program's judge for the piece
    // holding `main`, a test program for every other.
    harness_core::program::check_kind(unit)?;
    let (verdict, times) = match unit.oracle_kind() {
        Some("c-abi-differential") => {
            let judged =
                harness_oracle::CAbiDifferential.verify_after(&ctx, unit, &features, found);
            match judged {
                Err(Error::NotJudged {
                    unit: id,
                    words,
                    pieces,
                }) => {
                    let new = pieces.iter().filter(|p| !found.contains(p));
                    found.extend(new.cloned().collect::<Vec<_>>());
                    return Err(not_judged(&ctx, &ledger, unit, id, words, pieces)?.into());
                }
                judged => judged?,
            }
        }
        Some(harness_core::program::PROGRAM_DIFFERENTIAL_KIND) => {
            harness_oracle::ProgramDifferential.verify_all(&ctx, unit, &features)?
        }
        Some(kind) => bail!("unknown oracle kind `{kind}` for unit `{unit_id}`"),
        // The piece holding the start gets its judge on its first migrate.
        None if unit.holds_main() => bail!(
            "piece `{unit_id}` holds the program's start, so it is judged as the whole program \
             and needs no test program; nothing can check it before it is translated: run `{}`",
            model_hint(&ctx, &format!("migrate {unit_id}"))
        ),
        None => bail!(
            "piece `{unit_id}` has no test program yet, so nothing can check it; make one: `{}`",
            model_hint(&ctx, &format!("gen-driver {unit_id}"))
        ),
    };
    if let Some(none) = harness_core::did_not_end::no_verdict(ctx.tool.as_deref(), &verdict) {
        return Err(cut_off(&ctx, &ledger, &facts, unit, &verdict, none)?.into());
    }
    announce_skips(&verdict, &features);
    // Where the check's time went: beside the verdict, never in it, and
    // said last, after the lines a verify has always printed (at a terminal
    // only: the JSON a program reads is unchanged).
    harness_core::timings::write(&ledger.build_dir(), &unit_id, "verify", &times);
    let exit = verify_outcome(&ctx, &ledger, &plan_path, unit, &facts, &verdict)?;
    report::human_line(harness_core::timings::line("verify", &times));
    Ok(exit)
}

/// A check of `unit` ended with no verdict: when its Rust is in use, that is
/// stored, beside its last verdict, which stands
/// ([`harness_core::not_judged::Recheck`]). The error to end with.
fn not_judged(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &harness_core::Unit,
    id: String,
    words: String,
    pieces: Vec<String>,
) -> Result<Error> {
    let words = if harness_core::deps::accepted_crate(ledger, unit).is_some() {
        let switches =
            harness_core::memory_checker::Switches::of(&ctx.config).map_err(Error::InvalidPlan)?;
        harness_core::not_judged::Recheck::keep(ledger, &id, &switches, &pieces, &words)?;
        stays_in_use(ctx, &id, &words)
    } else {
        words
    };
    Ok(Error::NotJudged {
        unit: id,
        words,
        pieces,
    })
}

/// [`not_judged`] of the check of `unit`, `verdict`, that ended as `none`
/// since runs of the C were cut off. The second time in a row, or once its
/// test program ended with nothing but C, it says what the first could not.
fn cut_off(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &harness_core::Unit,
    verdict: &harness_core::Verdict,
    none: Error,
) -> Result<Error> {
    let Error::NotJudged {
        unit: id,
        words,
        pieces,
    } = none
    else {
        return Ok(none);
    };
    if harness_core::deps::accepted_crate(ledger, unit).is_none() {
        return Ok(Error::NotJudged {
            unit: id,
            words,
            pieces,
        });
    }
    let switches =
        harness_core::memory_checker::Switches::of(&ctx.config).map_err(Error::InvalidPlan)?;
    let limit = ctx.config.run_limit_secs();
    let kept =
        harness_core::not_judged::Recheck::keep_cut_off(ledger, &switches, &words, verdict, limit)?;
    let words = match kept.more_than_a_busy_machine() {
        None => words,
        Some(seen) => {
            let on_the_list = kept.cut_off.as_ref().is_some_and(|c| c.on_the_list);
            let next = match on_the_list {
                true => format!(
                    "the test program is what must be mended, not the Rust: {}{}",
                    varies::how_to_mend(ctx, ledger, facts, unit, "varied")?,
                    varies::or_give_longer(ctx, ledger, facts, unit)?
                ),
                false => kept.to_do(ctx.tool.as_deref()),
            };
            let said = words.split_once("The judge said: ").map_or("", |(_, s)| s);
            format!(
                "the Rust of `{id}` could not be judged: {seen}. What to do: {next}. The judge \
                 said: {said}"
            )
        }
    };
    Ok(Error::NotJudged {
        words: stays_in_use(ctx, &id, &words),
        unit: id,
        pieces,
    })
}

/// `words` of a check of `id` that ended without a verdict, and what that
/// makes of its Rust, which is in use.
fn stays_in_use(ctx: &TargetContext, id: &str, words: &str) -> String {
    format!(
        "{words}\n{id}'s Rust stays in use, and its last verdict stays on record. But it does not \
         count as checked, and every output of the harness says so, until a check of it ends with \
         a verdict: once that is done, `{}` makes one.",
        hint(ctx, &format!("verify {id}"))
    )
}

/// What was once found of `unit`'s test program that `verdict`, which
/// passed, is held to: only where the judge ran it on nothing but C, as the
/// check that found it did
/// ([`harness_core::found_to_vary::as_the_test_program_is_checked`]).
fn known_of_the_test(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &harness_core::Unit,
    verdict: &harness_core::Verdict,
) -> Result<Option<harness_core::found_to_vary::Finding>> {
    if !harness_core::found_to_vary::as_the_test_program_is_checked(verdict) {
        return Ok(None);
    }
    varies::known_of_the_test(ctx, ledger, facts, unit)
}

/// What `verify` stores and says of `verdict`, and its exit code.
fn verify_outcome(
    ctx: &TargetContext,
    ledger: &Ledger,
    plan_path: &Path,
    unit: &harness_core::Unit,
    facts: &Facts,
    verdict: &harness_core::Verdict,
) -> Result<u8> {
    let unit_id = &unit.id;
    // A result seen to vary is not taken back by a check that did not see
    // it: the same files stay red until one of them changes.
    let earlier = harness_core::Verdict::load(&ledger.verdict_latest_path(unit_id)).ok();
    let mut now = verdict.clone();
    if let Some(krate) = unit.oracle_param_str("rust_crate") {
        let dir = ledger.unit_dir(unit_id).join(krate);
        let made_by = (!now.green)
            .then(|| harness_core::attempts::made_what_is_in_place(ledger, unit))
            .flatten();
        let held = harness_core::rust_varied::held_to_what_varied(
            ledger,
            unit_id,
            &dir,
            made_by.as_deref(),
            ctx.config.run_limit_secs(),
            now,
        )?;
        if let Some(words) = &held.not_asked {
            out(format!("verify: {words}"));
        }
        now = held.verdict;
    }
    if let Some(earlier) = earlier.as_ref().filter(|_| now.green) {
        now = now.keeping_what_varied(earlier);
    }
    if verdict.green && !now.green {
        // Runs that were only cut off say nothing where they are given longer.
        let longer = (now.what_varies())
            .is_some_and(|c| harness_core::verdict::says_rust_only_cut_off(&c.detail));
        out(format!(
            "verify: this time every run gave the same result, but an earlier check of these \
             same files found a result that is not the same on every run. One steady check does \
             not take that back: {unit_id} stays red until its Rust or its test program changes{}",
            if longer {
                ", or a run is given longer (`timeout_secs` under [oracle])"
            } else {
                ""
            }
        ));
    }
    // What was found of the test program is held against it the same way,
    // whatever verdict came in between. The list is told what the judge saw
    // this time, not what an earlier check is quoted for above.
    let has_a_test_program = !harness_core::program::is_program_unit(unit);
    if has_a_test_program {
        harness_core::found_to_vary::add_judged(ledger, unit_id, verdict, earlier.as_ref())?;
        if now.green {
            if let Some(found) = known_of_the_test(ctx, ledger, facts, unit, verdict)? {
                now = now.held_to(&found);
                out(format!(
                    "verify: this time every run gave the same result, but {unit_id}'s test \
                     program was found once not to print the same on every run with the C itself, \
                     on these same files. One steady check does not take that back: {unit_id} \
                     stays red until its test program changes{}",
                    match found.ends_with_a_longer_limit() {
                        true => ", or a run is given longer (`timeout_secs` under [oracle])",
                        false => "",
                    }
                ));
            }
        }
    }
    let verdict = &now;
    harness_core::not_judged::store_verdict(ledger, unit_id, verdict)?;
    harness_core::ledger::write_atomic(
        &ledger.verdict_md_path(unit_id),
        verdict.render_md().as_bytes(),
    )?;
    report::verdict(unit_id, verdict, &ledger.verdict_latest_path(unit_id));
    for c in &verdict.checks {
        out(format!(
            "verify: {}",
            harness_oracle::check_screen_line(c, harness_core::program::accepted_tool(ctx))
        ));
    }
    if verdict.green {
        verdict.store(&ledger.verdict_last_green_path(unit_id))?;
        plan::set_status(plan_path, unit_id, UnitStatus::Verified)?;
        out(format!("verify: {unit_id} GREEN — status set to verified"));
        say_worth_knowing(
            "verify",
            &harness_core::worth_knowing::notes_of_unit(ledger, unit),
            harness_core::worth_knowing::memory_granted(facts, unit),
            Some(&revise::command(ctx, unit_id)),
            &harness_core::writer_notes::of_unit(ledger, unit),
        );
        Ok(0)
    } else {
        match unit.status {
            UnitStatus::Verified => {
                plan::set_status(plan_path, unit_id, UnitStatus::InProgress)?;
                out(format!(
                    "verify: {unit_id} RED — status demoted verified -> in-progress"
                ));
            }
            UnitStatus::Merged => {
                // Never auto-demote a merged unit; surface loudly instead.
                out(format!(
                    "verify: {unit_id} RED — unit is `merged` but its latest \
                     evidence is now red; investigate (status left untouched)"
                ));
            }
            _ => out(format!("verify: {unit_id} RED")),
        }
        if let Some(line) = varies::next_step(ctx, ledger, facts, unit, verdict)? {
            out(line);
        }
        Ok(EXIT_ORACLE_RED)
    }
}

/// Say what a green piece's Rust holds that its passed checks do not say
/// (`harness_core::worth_knowing`), after its green line: one line per
/// note, its long form, then the closing sentence, then — with `ask`, the
/// command that asks for a revision of the Rust in use — the line that
/// names it, when a note can be asked for at all; nothing without notes.
/// `memory_grant`: the piece has the memory grant
/// (`harness_core::worth_knowing::memory_granted`), so the memory its Rust
/// keeps can be asked about too. The piece stays green: nothing is stored
/// and no status changes.
pub(crate) fn say_worth_knowing(
    command: &str,
    notes: &[harness_core::worth_knowing::Note],
    memory_grant: bool,
    ask: Option<&str>,
    said: &[harness_core::writer_notes::Said],
) {
    for line in harness_core::worth_knowing::long_lines(notes, memory_grant)
        .into_iter()
        .chain(harness_core::writer_notes::lines(said))
    {
        out(format!("{command}: worth knowing: {line}"));
    }
    if let Some(line) =
        ask.and_then(|ask| harness_core::worth_knowing::ask_line(notes, memory_grant, ask))
    {
        out(format!("{command}: worth knowing: {line}"));
    }
}

/// Say, before the oracle runs, what the person's features will do
/// (docs/FEATURES-DESIGN.md §5.5).
pub(crate) fn announce_features(features: &harness_core::features::FeatureSnapshot) {
    use harness_core::features::FeatureSnapshot;
    match features {
        FeatureSnapshot::None => {}
        FeatureSnapshot::Invalid(why) => out(format!(
            "verify: your features file has an error — no feature scenario runs ({})",
            harness_core::features::one_line(why)
        )),
        FeatureSnapshot::Valid { features, .. } if !features.scenarios.is_empty() => {
            let n = features.scenarios.len();
            out(format!(
                "verify: running your {n} feature scenario{} after the other checks",
                if n == 1 { "" } else { "s" }
            ));
        }
        FeatureSnapshot::Valid { .. } => {}
    }
}

/// Say which feature scenarios a verdict could not run, and why, in words
/// (docs/FEATURES-DESIGN.md §6.1).
fn announce_skips(verdict: &harness_core::Verdict, ran: &harness_core::features::FeatureSnapshot) {
    for line in skip_lines(verdict, ran) {
        out(line);
    }
}

/// The lines of [`announce_skips`]. `ran` are the features the verdict was
/// judged with: they know which file it was that could not be used.
fn skip_lines(
    verdict: &harness_core::Verdict,
    ran: &harness_core::features::FeatureSnapshot,
) -> Vec<String> {
    use harness_core::features::{parse_skip, FeatureSnapshot, SkipReason};
    let which = |feature: &str, scenario: &str| match ran {
        FeatureSnapshot::Valid { features, .. } => features
            .scenarios
            .iter()
            .find(|s| s.feature == feature && s.id == scenario)
            .and_then(|s| features.unusable(s)),
        _ => None,
    };
    let line = |(feature, scenario, reason): (String, String, SkipReason)| {
        let file = which(&feature, &scenario).filter(|_| reason == SkipReason::FileUnusable);
        let why = match file {
            Some(unusable) => unusable.words(),
            None => format!("{} — {}", reason.words(), reason.what_to_do()),
        };
        format!("verify: skipped {feature}/{scenario}: {why}")
    };
    let skipped = verdict.inputs.features_skipped.iter();
    skipped.filter_map(|e| parse_skip(e)).map(line).collect()
}

fn cmd_status(target: TargetArg) -> Result<u8> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    // No --tool, and the project's only mapped tool was opened: say which.
    if let (None, Some(id)) = (&target.tool, &ctx.tool) {
        out(format!(
            "status: reading tool {id}, the project's only mapped tool (its ledger is {})",
            ctx.ledger_rel()
        ));
    }
    // A mapped tool's "project changed" notice: a notice, not staleness.
    if let Some(says) = harness_core::ledger::project_changed_notice(&ctx) {
        out(format!("status: {says}"));
        #[derive(serde::Serialize)]
        struct NoticeEvent<'a> {
            k: &'static str,
            says: &'a str,
        }
        report::event(&NoticeEvent {
            k: "project-notice",
            says: &says,
        });
    }

    let facts = match Facts::load(&ledger.facts_path()) {
        Ok(f) => f,
        Err(e) if e.is_not_found() => {
            out(format!("status: no facts — run `{}`", hint(&ctx, "scan")));
            return Ok(0);
        }
        // Parse errors and newer-schema refusals must surface, not read as
        // "no facts" (docs/SCHEMAS.md versioning rules).
        Err(e) => return Err(e.into()),
    };
    let stale_files = stale_fact_files(&ctx, &facts);
    out(format!(
        "status: facts {} ({} files, {} stale vs tree)",
        if stale_files == 0 {
            "fresh".to_string()
        } else {
            format!("STALE — run `{}`", hint(&ctx, "scan"))
        },
        facts.files.len(),
        stale_files
    ));
    #[derive(serde::Serialize)]
    struct FactsEvent {
        k: &'static str,
        files: usize,
        stale: usize,
    }
    report::event(&FactsEvent {
        k: "facts",
        files: facts.files.len(),
        stale: stale_files,
    });

    let plan_path = ledger.plan_path();
    if !plan_path.exists() {
        out(format!("status: no plan — run `{}`", hint(&ctx, "plan")));
        return Ok(0);
    }
    let plan_doc = Plan::load(&plan_path)?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid")?;
    // Which files the harness cut into parts, and whether the parts are
    // still the program's.
    for line in harness_core::cut::status_lines(&ctx, &plan_doc) {
        out(format!("status: {line}"));
    }
    if let Some(why) = harness_core::cut::out_of_date(&ctx)? {
        out(format!("status: {}", harness_core::text::safe_line(&why)));
    }
    #[derive(serde::Serialize)]
    struct UnitEvent<'a> {
        k: &'static str,
        #[serde(flatten)]
        report: &'a harness_core::status::UnitReport,
    }
    // Today's feature digests, once for every unit (docs/FEATURES-DESIGN.md
    // §2.4); nothing is hashed without a features file.
    let features_now = harness_core::features::FeaturesNow::compute(
        &ctx,
        &facts,
        &harness_core::features::FeatureSnapshot::load(&ctx),
    );
    let mut elsewhere: Vec<String> = Vec::new();
    let mut linked: Vec<String> = Vec::new();
    let mut no_test: Vec<String> = Vec::new();
    let mut one_run: Vec<String> = Vec::new();
    let mut switches_changed: Vec<String> = Vec::new();
    let mut paths_changed: Vec<String> = Vec::new();
    // One look-up of the plan for every piece (each digest hashed once).
    let lookup = harness_core::deps::Lookup::new(&plan_doc);
    for unit in &plan_doc.units {
        // One computation renders both surfaces (docs/CLI-HARDENING.md §4).
        let r = harness_core::status::unit_report_in(
            &ctx,
            &ledger,
            &facts,
            &lookup,
            unit,
            features_now.as_ref(),
        )?;
        out(r.render_line(ctx.tool.as_deref()));
        if let Some(line) = r.render_way_on() {
            out(line);
        }
        if let Some(line) = r.render_attempts_line() {
            out(line);
        }
        for line in r.render_kept_lines() {
            out(line);
        }
        for line in &r.permissions {
            out(format!("status:   {line}"));
        }
        match r.linked_words() {
            Some(words) => linked.push(format!("status: {words}")),
            None if r.made_elsewhere => elsewhere.push(r.id.clone()),
            None => {}
        }
        if r.no_test_possible {
            no_test.push(r.id.clone());
        }
        if (r.verdict.stale.iter()).any(|s| s == harness_core::status::ONE_RUN) {
            one_run.push(r.id.clone());
        }
        if (r.verdict.stale.iter()).any(|s| s == harness_core::status::MEMORY_CHECKER) {
            switches_changed.push(r.id.clone());
        }
        if (r.verdict.stale.iter()).any(|s| s == harness_core::status::FILE_PATHS) {
            paths_changed.push(r.id.clone());
        }
        report::event(&UnitEvent {
            k: "unit",
            report: &r,
        });
    }
    if let Some(line) = made_elsewhere_line(&ctx, &elsewhere) {
        out(line);
    }
    for line in linked {
        out(line);
    }
    if let Some(line) = one_run_line(&ctx, &one_run) {
        out(line);
    }
    if let Some(line) = switches_changed_line(&ctx, &switches_changed) {
        out(line);
    }
    if let Some(line) = paths_changed_line(&ctx, &paths_changed) {
        out(line);
    }
    // How much of the program as it stands is Rust, which piece holds main
    // (the live proof's third gap) and which stay C for lack of a test
    // program.
    out(format!(
        "status: {}",
        harness_core::status::program_line(&ledger, &plan_doc, &no_test)
    ));
    // A program whose start the scan could not read: no piece will ever
    // hold it, said where the person reads where the program stands.
    say_start_gap(&ctx, &facts, &plan_doc, "status");
    // What the two checks of the whole program last found, each only when it
    // left a report: read from the reports, nothing started.
    for line in harness_core::status::whole_check_lines(&ctx, &lookup) {
        out(format!("status: {line}"));
    }
    // Where the program was exported, and whether it still stands as
    // written: only when an export left its record.
    if let Some(line) = harness_core::status::export_line_now(&ctx) {
        out(format!("status: {line}"));
    }
    // The speed budget, when a budget is set or a piece is raised or
    // accepted: read from the stored results, nothing started.
    if let Some(line) = perf::status_line(&ctx) {
        out(format!("status: {line}"));
    }
    Ok(0)
}

/// The line under the units when some verdicts were made elsewhere (written
/// before the person adopted the folder): which, and the one command that
/// makes them here — the piece's own `verify` for one, `verify
/// --made-elsewhere` for several.
fn made_elsewhere_line(ctx: &TargetContext, units: &[String]) -> Option<String> {
    let first = units.first()?;
    let (n, s, were, verify, them) = match units.len() {
        1 => (1, "", "was", format!("verify {first}"), "it"),
        n => (
            n,
            "s",
            "were",
            "verify --made-elsewhere".to_string(),
            "them",
        ),
    };
    Some(format!(
        "status: {n} verdict{s} ({}) {were} made elsewhere, before you adopted this folder; run \
         `{}` to make {them} here",
        units.join(", "),
        hint(ctx, &verify),
    ))
}

/// The line under the units when some pieces were accepted on single runs
/// of a test program that runs threads ([`harness_core::status::ONE_RUN`]):
/// which, why it matters, and the one command that checks them again.
fn one_run_line(ctx: &TargetContext, units: &[String]) -> Option<String> {
    let first = units.first()?;
    let (what, verify, them) = match units.len() {
        1 => (format!("{first} was"), format!("verify {first}"), "it"),
        n => (
            format!("{n} pieces ({}) were", units.join(", ")),
            "verify --behind".to_string(),
            "them",
        ),
    };
    Some(format!(
        "status: {what} accepted on a single run of a test program that runs threads, whose \
         result can change from run to run; run `{}` to check {them} again with many runs (no \
         model is asked)",
        hint(ctx, &verify),
    ))
}

/// The line under the units when the switches of the memory checker's builds
/// changed since some pieces were checked
/// ([`harness_core::status::MEMORY_CHECKER`]): which, what they are now, and
/// the one command that checks them again.
fn switches_changed_line(ctx: &TargetContext, units: &[String]) -> Option<String> {
    use harness_core::memory_checker::{config_rel, Switches, SETTING};
    let (what, verify, them) = checked_before(units)?;
    let now = Switches::of(&ctx.config).ok()?;
    let now = if now.is_empty() {
        "gives none now".to_string()
    } else {
        format!("gives {} now", now.words())
    };
    Some(format!(
        "status: {what} checked when the builds with the memory checker were given other \
         switches: {SETTING} in {} {now}; run `{}` to check {them} again (no model is asked)",
        config_rel(ctx),
        hint(ctx, &verify),
    ))
}

/// The same when `full_file_paths` changed since
/// ([`harness_core::status::FILE_PATHS`]).
fn paths_changed_line(ctx: &TargetContext, units: &[String]) -> Option<String> {
    let (what, verify, them) = checked_before(units)?;
    let full = harness_core::file_names::full_paths(&ctx.config).ok()?;
    Some(format!(
        "status: {what} checked when __FILE__ was given to the C another way: {} in {} is {} now; \
         run `{}` to check {them} again (no model is asked)",
        harness_core::file_names::SETTING,
        harness_core::memory_checker::config_rel(ctx),
        if full { "on" } else { "off" },
        hint(ctx, &verify),
    ))
}

/// `u-a was` or `3 pieces (u-a, …) were`, the check that brings them up to
/// date, and `it` or `them`.
fn checked_before(units: &[String]) -> Option<(String, String, &'static str)> {
    let first = units.first()?;
    Some(match units.len() {
        1 => (format!("{first} was"), format!("verify {first}"), "it"),
        n => (
            format!(
                "{n} pieces ({}) were",
                harness_core::memory_checker::some_of(units, 5)
            ),
            "verify --behind".to_string(),
            "them",
        ),
    })
}

// ---------- M2: observer commands ----------

fn facts_records_hash(facts: &Facts) -> String {
    let pairs: Vec<(String, String)> = facts
        .files
        .iter()
        .map(|f| (f.path.clone(), f.hash.clone()))
        .collect();
    hash::file_set_hash(&pairs)
}

fn cmd_detect(target: TargetArg) -> Result<u8> {
    use harness_core::observer::{FindingsFile, ObserverPaths};
    use harness_core::traits::Detector;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "detect")?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    facts_are_current(&ctx, &facts)?;
    let suite = harness_detect::CTreeSitterSuite;
    let (findings, skipped) = suite.detect_reporting(&ctx, &facts)?;
    for (path, why) in &skipped {
        // A file the detectors could not read: the scan's own note, never a
        // stop.
        out(format!(
            "detect: skipped {}: {}",
            harness_core::text::safe_line(
                &path
                    .strip_prefix(&ctx.root)
                    .unwrap_or(path)
                    .to_string_lossy()
            ),
            harness_core::text::safe_line(why)
        ));
    }
    let file = FindingsFile {
        detector_suite: suite.name().to_string(),
        facts_hash: facts_records_hash(&facts),
        findings,
    };
    let path = ObserverPaths::findings(&ledger);
    file.store(&path)?;
    let mut by_category: std::collections::BTreeMap<&str, usize> = Default::default();
    for f in &file.findings {
        *by_category.entry(f.category.as_str()).or_insert(0) += 1;
    }
    out(format!(
        "detect: {} finding(s) -> {}",
        file.findings.len(),
        path.display()
    ));
    for (cat, n) in by_category {
        out(format!("detect:   {cat}: {n}"));
    }
    Ok(0)
}

/// Everything `observe` needs, loaded and freshness-checked.
type ObserverInputs = (
    Facts,
    Plan,
    harness_core::observer::FindingsFile,
    Vec<harness_core::observer::Finding>,
    harness_core::observer::TriageFile,
    Vec<harness_core::observer::Review>,
);

fn observer_inputs(ctx: &TargetContext, ledger: &Ledger) -> Result<ObserverInputs> {
    use harness_core::observer::{self, ObserverPaths};
    let facts = crate::load_facts(ctx, ledger)?;
    let plan_doc = Plan::load(&ledger.plan_path())?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid")?;
    let findings = harness_core::observer::FindingsFile::load(&ObserverPaths::findings(ledger))
        .with_context(|| format!("loading findings (run `{}` first)", hint(ctx, "detect")))?;
    if findings.facts_hash != facts_records_hash(&facts) {
        return Err(Error::Stale {
            subject: "findings.jsonl".into(),
            hint: format!(
                "it is bound to different facts; run `{}`",
                hint(ctx, "detect")
            ),
        }
        .into());
    }
    for f in &findings.findings {
        let now = hash::file_hash(&ctx.root.join(&f.file))
            .with_context(|| format!("hashing {}", f.file))?;
        if now != f.file_hash {
            return Err(Error::Stale {
                subject: format!("finding {}", f.id),
                hint: format!(
                    "{} changed since detect; run `{}`",
                    f.file,
                    hint(ctx, "detect")
                ),
            }
            .into());
        }
    }
    let annotations = observer::load_annotations(&ObserverPaths::annotations(ledger))?;
    let triage = harness_core::observer::TriageFile::load(&ObserverPaths::triage(ledger))?;
    let reviews = observer::load_reviews(&ObserverPaths::reviews(ledger))?;
    Ok((facts, plan_doc, findings, annotations, triage, reviews))
}

/// `observe`'s `awaiting` hint: the target attached (a relative target
/// named `-x` must not become a flag), and its tool.
fn observe_resume(target: &TargetArg) -> String {
    format!("harness observe{}", target.resume_args())
}

fn cmd_observe(target: TargetArg) -> Result<u8> {
    use harness_core::observer::{self, ObserverPaths};
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "observe")?;
    let (facts, plan_doc, findings, annotations, _, reviews) = observer_inputs(&ctx, &ledger)?;

    let traces = safe_ledger_dir(&ctx, &["observer", "traces"])?;
    let llm = &ctx.config.llm;
    let resolved = harness_llm::providers::resolve(&llm.provider, &traces)?;
    let outcome = match harness_llm::run_triage(
        &resolved,
        &llm.model,
        llm.max_tokens,
        &ctx,
        &facts,
        &plan_doc,
        &findings,
        &traces,
    ) {
        Ok(o) => o,
        Err(e @ Error::Awaiting { .. }) => {
            eprintln!("{e:#}");
            eprintln!(
                "{}",
                handoff_line("observe", &traces, &observe_resume(&target), None)
            );
            if let Error::Awaiting { path, .. } = &e {
                report::event(&report::Awaiting {
                    k: "awaiting",
                    attempt: None,
                    path: path.display().to_string(),
                    resume: observe_resume(&target),
                    args: report::args_without_answer(),
                    request_key: report::request_key_of(path),
                });
            }
            return Err(e.into());
        }
        Err(e) => return Err(e.into()),
    };
    outcome.triage.store(&ObserverPaths::triage(&ledger))?;

    let mut all_findings: Vec<harness_core::observer::Finding> = findings.findings.clone();
    all_findings.extend(annotations.iter().cloned());
    let risk = harness_core::risk::score_units(
        &facts,
        &plan_doc,
        &all_findings,
        &outcome.triage,
        &reviews,
    );
    let rendered = observer::render_observations(&observer::ObservationsInput {
        findings: &findings,
        annotations: &annotations,
        triage: &outcome.triage,
        reviews: &reviews,
        plan: &plan_doc,
        facts: &facts,
        risk: &risk,
        tool: ctx.tool.as_deref(),
    })?;
    harness_core::ledger::write_atomic(&ObserverPaths::observations(&ledger), rendered.as_bytes())?;
    let usage_in: u64 = outcome.usage.iter().map(|(_, i, _)| i).sum();
    let usage_out: u64 = outcome.usage.iter().map(|(_, _, o)| o).sum();
    out(format!(
        "observe: {} verdict(s) via `{}` -> {} (tokens in/out: {}/{})",
        outcome.triage.verdicts.len(),
        resolved.adapter.name(),
        ObserverPaths::observations(&ledger).display(),
        usage_in,
        usage_out
    ));
    for r in risk.iter().take(5) {
        out(format!("observe: risk {} {}", r.score, r.unit));
    }
    Ok(0)
}

fn cmd_review(
    finding: String,
    uphold_dismiss: bool,
    reinstate: bool,
    note: String,
    target: TargetArg,
) -> Result<u8> {
    use harness_core::observer::{self, ObserverPaths};
    if uphold_dismiss == reinstate {
        bail!("pass exactly one of --uphold-dismiss or --reinstate");
    }
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, &format!("review {finding}"))?;
    let findings = harness_core::observer::FindingsFile::load(&ObserverPaths::findings(&ledger))
        .with_context(|| format!("loading findings (run `{}` first)", hint(&ctx, "detect")))?;
    let annotations = observer::load_annotations(&ObserverPaths::annotations(&ledger))?;
    if !findings.findings.iter().any(|f| f.id == finding)
        && !annotations.iter().any(|f| f.id == finding)
    {
        bail!("unknown finding `{finding}`");
    }
    let action = if uphold_dismiss {
        "uphold-dismiss"
    } else {
        "reinstate"
    };
    observer::append_review(
        &ObserverPaths::reviews(&ledger),
        &observer::Review {
            finding: finding.clone(),
            action: action.into(),
            note,
        },
    )?;
    out(format!(
        "review: {finding} {action} recorded — re-run `{}` to re-render",
        hint(&ctx, "observe")
    ));
    Ok(0)
}

fn cmd_sync_runtime(target: TargetArg, check: bool) -> Result<u8> {
    use harness_core::observer::{self, ObserverPaths};
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    // The project lock first (the root AGENTS.md and CLAUDE.md are shared
    // by every tool of the project), then the target's own.
    let _locks = if check {
        None
    } else {
        Some((
            WriterLock::acquire_project(&ctx.root, "sync-runtime")?,
            lock_ledger(&ledger, "sync-runtime")?,
        ))
    };
    let facts = crate::load_facts(&ctx, &ledger)?;
    let plan_doc = Plan::load(&ledger.plan_path())?;
    // Risk from whatever observer state exists: a MISSING file is fine
    // (empty), but parse errors and newer-schema refusals must propagate —
    // the agent-facing view must never be built from silently-dropped data.
    let findings =
        match harness_core::observer::FindingsFile::load(&ObserverPaths::findings(&ledger)) {
            Ok(f) => f,
            Err(e) if e.is_not_found() => Default::default(),
            Err(e) => return Err(e.into()),
        };
    let annotations = observer::load_annotations(&ObserverPaths::annotations(&ledger))?;
    let triage = harness_core::observer::TriageFile::load(&ObserverPaths::triage(&ledger))?;
    let reviews = observer::load_reviews(&ObserverPaths::reviews(&ledger))?;
    let mut all_findings = findings.findings.clone();
    all_findings.extend(annotations);
    let risk = harness_core::risk::score_units(&facts, &plan_doc, &all_findings, &triage, &reviews);

    // One block per target: a folder-form target's, and each mapped tool's
    // marked with its id; the other tools' blocks are kept as they are
    // (under the project lock, so two tools never race on the shared file).
    let ledger_rel = ctx.ledger_rel();
    let at = harness_core::runtime_view::BlockTarget {
        tool: ctx.tool.as_deref(),
        ledger: &ledger_rel,
    };
    let body = harness_core::runtime_view::render_block_body(
        &ctx.config.target.name,
        at,
        &plan_doc,
        &harness_core::program::no_pieces(&ledger, &plan_doc),
        &risk,
    );
    let block = harness_core::runtime_view::wrap_block(&body, at);
    let agents_path = ctx.root.join("AGENTS.md");
    let existing = std::fs::read_to_string(&agents_path).ok();
    let updated = harness_core::runtime_view::apply(existing.as_deref(), at, &block)?;
    if check {
        if existing.as_deref() == Some(updated.as_str()) {
            out("sync-runtime: up to date".into());
            return Ok(0);
        }
        let run = hint(&ctx, "sync-runtime");
        eprintln!("sync-runtime: AGENTS.md managed block is out of date; run `{run}`");
        return Ok(1);
    }
    // Written only when it changes: "updated" is said only when it was.
    let changed = existing.as_deref() != Some(updated.as_str());
    if changed {
        harness_core::ledger::write_atomic(&agents_path, updated.as_bytes())?;
    }
    // Claude Code bridge: CLAUDE.md imports AGENTS.md (per §14.3 spike evidence).
    let claude_path = ctx.root.join("CLAUDE.md");
    let claude = std::fs::read_to_string(&claude_path).unwrap_or_default();
    if !claude.contains("@AGENTS.md") {
        let mut updated_claude = claude;
        if !updated_claude.is_empty() && !updated_claude.ends_with('\n') {
            updated_claude.push('\n');
        }
        updated_claude.push_str("@AGENTS.md\n");
        harness_core::ledger::write_atomic(&claude_path, updated_claude.as_bytes())?;
    }
    out(if changed {
        format!("sync-runtime: {} updated", agents_path.display())
    } else {
        format!(
            "sync-runtime: {} was already up to date; nothing written",
            agents_path.display()
        )
    });
    Ok(0)
}

// ---------- M3: executor command ----------

/// The unit's confirmed hazards as `harness migrate` puts them in the
/// translate prompt (annotations are implicitly confirmed). Shared with
/// `bench check --replay`, which must pose the byte-identical prompt.
pub(crate) fn confirmed_hazards(
    ledger: &Ledger,
    plan_doc: &Plan,
    facts: &Facts,
    unit_id: &str,
) -> Result<Vec<harness_core::observer::Finding>> {
    use harness_core::observer::{self, FindingState, ObserverPaths};
    let mut hazards = Vec::new();
    let findings = match observer::FindingsFile::load(&ObserverPaths::findings(ledger)) {
        Ok(f) => f.findings,
        Err(e) if e.is_not_found() => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let annotations = observer::load_annotations(&ObserverPaths::annotations(ledger))?;
    let triage = observer::TriageFile::load(&ObserverPaths::triage(ledger))?;
    let reviews = observer::load_reviews(&ObserverPaths::reviews(ledger))?;
    for f in findings.iter().chain(annotations.iter()) {
        let affects = observer::affected_units(&f.file, plan_doc, facts).contains(&unit_id);
        let state = observer::finding_state(f, &triage, &reviews);
        if affects && matches!(state, FindingState::Confirmed | FindingState::Reinstated) {
            hazards.push(f.clone());
        }
    }
    Ok(hazards)
}

/// Arguments of `harness migrate`.
struct MigrateArgs {
    unit: String,
    target: TargetArg,
    provider: Option<String>,
    model: Option<String>,
    promote: bool,
    no_promote: bool,
    allow_unsandboxed: bool,
    retry: bool,
    attempt: Option<String>,
    steer: Option<String>,
    from: Option<String>,
    steer_speed: bool,
    steer_worth_knowing: bool,
    requester: Option<String>,
    answer: Option<PathBuf>,
    answer_key: Option<String>,
    answer_bytes: Option<u64>,
}

impl MigrateArgs {
    /// `harness run` over the same project, with the same model: what goes on
    /// with this try too, when the run takes the piece for it
    /// ([`run::judges_the_kept_answer`]).
    fn run_command(&self) -> String {
        let mut cmd = format!("harness run{}", self.target.resume_args());
        for (flag, value) in [("provider", &self.provider), ("model", &self.model)] {
            if let Some(v) = value {
                cmd.push_str(&format!(" --{flag}={}", report::shell_quote(v)));
            }
        }
        if self.allow_unsandboxed {
            cmd.push_str(" --allow-unsandboxed");
        }
        cmd
    }

    /// The command line that resumes this run, as a human would type it:
    /// every value shell-quoted and ATTACHED (`--steer='- keep it'`: clap
    /// reads a separate word that starts with `-` as a flag, so a note like
    /// `- use iter()` would not survive the round trip), the promotion and
    /// steer flags kept (the `awaiting` hint and event carry it), the
    /// requester too — never `--answer`/`--answer-key` (an answer is filed
    /// once). Global flags (`--json`) are not repeated; a client re-runs its
    /// own argv (the event's `args`).
    fn resume_command(&self) -> String {
        let q = report::shell_quote;
        let mut cmd = format!("harness migrate {}", q(&self.unit));
        cmd.push_str(&self.target.resume_args());
        if let Some(p) = &self.provider {
            cmd.push_str(&format!(" --provider={}", q(p)));
        }
        if let Some(m) = &self.model {
            cmd.push_str(&format!(" --model={}", q(m)));
        }
        if self.promote {
            cmd.push_str(" --promote");
        }
        if self.no_promote {
            cmd.push_str(" --no-promote");
        }
        if self.allow_unsandboxed {
            cmd.push_str(" --allow-unsandboxed");
        }
        if self.retry {
            cmd.push_str(" --retry");
        }
        if let Some(a) = &self.attempt {
            cmd.push_str(&format!(" --attempt={}", q(a)));
        }
        if let Some(from) = &self.from {
            cmd.push_str(&format!(" --from={}", q(from)));
        }
        if let Some(note) = &self.steer {
            cmd.push_str(&format!(" --steer={}", q(note)));
        }
        // The flag, never the note: the waiting try keeps its note.
        if self.steer_speed {
            cmd.push_str(" --steer-speed");
        }
        if self.steer_worth_knowing {
            cmd.push_str(" --steer-worth-knowing");
        }
        if let Some(requester) = &self.requester {
            cmd.push_str(&format!(" --requester={}", q(requester)));
        }
        cmd
    }
}

// Largest `--answer` file: the core's one bound, harness-mcp's and the chat's too.
use harness_core::traces::MAX_ANSWER_BYTES;

/// `--answer FILE --answer-key KEY [--answer-bytes N]`, checked: KEY 8
/// lowercase hex; FILE (or `-`: stdin, as harness-mcp passes it — the answer
/// never lands in a file — never a terminal, and framed by N, so a writer
/// killed midway leaves a short read that is refused, §R5 F2) a regular file
/// of ≤ [`MAX_ANSWER_BYTES`], read through a checked handle; exactly N bytes
/// when N is given; UTF-8, not blank. Every refusal is typed
/// `answer-refused`.
fn read_answer(file: &Path, key: &str, expected: Option<u64>) -> Result<(String, String)> {
    use std::io::{IsTerminal, Read};
    let refuse = |why: String| {
        anyhow::Error::new(Error::AnswerRefused {
            why: format!("{}: {why}", file.display()),
        })
    };
    if !harness_core::traces::is_trace_key(key) {
        return Err(Error::AnswerRefused {
            why: format!(
                "--answer-key {:?} is not a trace key (8 lowercase hex digits)",
                key.chars().take(16).collect::<String>()
            ),
        }
        .into());
    }
    let bytes = if file == Path::new("-") {
        if std::io::stdin().is_terminal() {
            return Err(refuse(
                "stdin is a terminal: pipe the answer in, or pass a file".into(),
            ));
        }
        if expected.is_none() {
            return Err(refuse(
                "--answer=- needs --answer-bytes (the answer's length: a read cut short is \
                 refused)"
                    .into(),
            ));
        }
        let mut bytes = Vec::new();
        std::io::stdin()
            .lock()
            .take(MAX_ANSWER_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| refuse(e.to_string()))?;
        if bytes.len() > MAX_ANSWER_BYTES {
            return Err(refuse(format!("longer than {MAX_ANSWER_BYTES} bytes")));
        }
        bytes
    } else {
        // Looked at once (never through a symlink), opened without
        // blocking, the handle checked to be that file, read bounded (§R
        // CS-6, CR-11).
        harness_core::ledger::read_regular(file, MAX_ANSWER_BYTES as u64).map_err(|e| {
            anyhow::Error::new(Error::AnswerRefused {
                why: format!("--answer {e}"),
            })
        })?
    };
    if let Some(expected) = expected.filter(|&n| n != bytes.len() as u64) {
        return Err(refuse(format!(
            "{} bytes, not the {expected} --answer-bytes names: cut short or changed, not filed",
            bytes.len()
        )));
    }
    let text = String::from_utf8(bytes).map_err(|_| refuse("it must be UTF-8".into()))?;
    if text.trim().is_empty() {
        return Err(refuse("the answer is empty".into()));
    }
    Ok((key.to_string(), text))
}

/// Refuse, before anything is written or asked, a unit whose build (or a
/// callee's) has names the plan step could not match to the source's
/// ([`harness_core::deps::unfollowed_names`]): the sentence alone, without
/// "invalid plan:" (the plan is right; the harness cannot follow the build).
/// `migrate` and `gen-driver` both ask; harness-llm refuses the same again
/// for every other caller.
pub(crate) fn unfollowed_names_first(plan: &Plan, unit: &harness_core::Unit) -> Result<()> {
    if let Some(blocked_by) = harness_core::deps::unfollowed_names(plan, unit)? {
        let refusal = harness_core::deps::unfollowed_names_refusal(unit, blocked_by);
        let words = match refusal {
            harness_core::Error::InvalidPlan(m) => m,
            other => other.to_string(),
        };
        bail!(words);
    }
    Ok(())
}

/// Refuse a unit that is no piece of the program any more
/// ([`harness_core::program::no_piece`]), with what helps: a model asked
/// about it, or a green check of it, would put into the program what is no
/// part of it, or is in it already as another piece; a person's yes for it
/// would count for nothing.
pub(crate) fn no_piece_first(
    ctx: &TargetContext,
    facts: &harness_core::Facts,
    plan: &Plan,
    unit: &harness_core::Unit,
) -> Result<()> {
    if let Some(why) = harness_core::program::no_piece_refusal(ctx, facts, plan, unit) {
        bail!(why);
    }
    Ok(())
}

/// What every command asks first that can make `unit` `verified` (`verify`,
/// `migrate`, `promote`, `override`): that it is a piece of the program
/// ([`no_piece_first`]). The one that holds the program's start finishes the
/// program, and the facts say which units are pieces of it: refused while they
/// or the plan are out of date ([`harness_core::program::is_todays`]).
pub(crate) fn may_be_accepted_first(
    ctx: &TargetContext,
    facts: &harness_core::Facts,
    plan: &Plan,
    unit: &harness_core::Unit,
) -> Result<()> {
    no_piece_first(ctx, facts, plan, unit)?;
    if unit.holds_main() {
        harness_core::program::is_todays(ctx, facts)?;
    }
    Ok(())
}

/// Refuse, before any request is written, a unit that is no piece any more
/// ([`no_piece_first`]), or one whose C uses what the rules
/// cannot grant (starting programs, the network, changing the environment,
/// loading code, raw system calls) or what waits for the person's yes: the one plain line of
/// [`harness_core::grants::cannot_move_refusal`], which says the way out.
/// `migrate` and `gen-driver` both ask; harness-llm refuses the same again
/// for every other caller.
pub(crate) fn cannot_move_first(
    ctx: &TargetContext,
    facts: &harness_core::Facts,
    plan: &Plan,
    unit: &harness_core::Unit,
) -> Result<()> {
    no_piece_first(ctx, facts, plan, unit)?;
    if let Some(why) =
        harness_core::grants::cannot_move_refusal_in(facts, unit, ctx.tool.as_deref())
    {
        bail!(why);
    }
    Ok(())
}

/// Refuse, first of all, the piece holding `main` while it cannot move: the
/// whole-program check is off (its only judge), or another piece is still C
/// (it moves last). Each refusal is one sentence that says the way out;
/// every other piece passes untouched.
pub(crate) fn program_first(
    ctx: &TargetContext,
    ledger: &Ledger,
    plan: &Plan,
    unit: &harness_core::Unit,
) -> Result<()> {
    if !unit.holds_main() {
        return Ok(());
    }
    if let Some(why) = harness_core::program::whole_program_off_refusal(ctx, &unit.id) {
        bail!(why);
    }
    let still = harness_core::program::still_c(ledger, plan, unit)?;
    if !still.is_empty() {
        let why = harness_core::program::standing_still(ctx, ledger, plan, &still);
        bail!(
            "{}{why}",
            harness_core::program::still_c_refusal(&unit.id, &still)
        );
    }
    Ok(())
}

/// The plan with the piece holding `main` given its judge: when it has no
/// `[unit.oracle]` yet, the program kind is written into the plan
/// ([`harness_core::program::oracle_entries`]) and the plan read again —
/// never by a replay, which writes nothing. A plan that gives it a test
/// program or the pieces' kind is refused in the words of
/// [`harness_core::program::kind_refusal`]. Every other piece's plan is
/// handed back as it was.
fn program_oracle(
    ledger: &Ledger,
    plan: Plan,
    unit_id: &str,
    provider: Option<&str>,
) -> Result<Plan> {
    let unit = plan.unit(unit_id)?;
    if !unit.holds_main() {
        return Ok(plan);
    }
    let plan = if unit.oracle.is_none() && provider != Some("replay") {
        let entries = harness_core::program::oracle_entries(unit_id, &unit.files);
        harness_core::plan::set_oracle_table_if_absent(&ledger.plan_path(), unit_id, &entries)?;
        Plan::load(&ledger.plan_path())?
    } else {
        plan
    };
    if let Some(words) = harness_core::program::kind_refusal(plan.unit(unit_id)?) {
        bail!(words);
    }
    Ok(plan)
}

/// The judge of `unit`: the whole program for the piece holding `main`
/// ([`harness_core::program::is_program_unit`]), else a piece's test
/// program, and then what it finds of that goes on the piece's list.
pub(crate) fn oracle_for<'a>(
    unit: &harness_core::Unit,
    ledger: &'a Ledger,
) -> Box<dyn OracleStrategy + 'a> {
    if harness_core::program::is_program_unit(unit) {
        Box::new(harness_oracle::ProgramDifferential)
    } else {
        Box::new(TellsTheList(ledger))
    }
}

/// The judge of a piece whose verdict is not stored by the piece's name
/// (`migrate`, `promote`, `override`): that its test program varies would be
/// known to nobody, and the same Rust could be accepted on a lucky run
/// ([`harness_core::found_to_vary::add_judged`]).
struct TellsTheList<'a>(&'a Ledger);

impl OracleStrategy for TellsTheList<'_> {
    fn kind(&self) -> &'static str {
        harness_oracle::CAbiDifferential.kind()
    }

    fn verify_with(
        &self,
        target: &TargetContext,
        unit: &harness_core::Unit,
        features: &harness_core::features::FeatureSnapshot,
    ) -> Result<harness_core::Verdict, Error> {
        self.verify_timed(target, unit, features).map(|(v, _)| v)
    }

    fn verify_timed(
        &self,
        target: &TargetContext,
        unit: &harness_core::Unit,
        features: &harness_core::features::FeatureSnapshot,
    ) -> Result<(harness_core::Verdict, harness_core::timings::RunTimes), Error> {
        let judged = harness_oracle::CAbiDifferential.verify_after(target, unit, features, &[])?;
        let tool = target.tool.as_deref();
        if let Some(none) = harness_core::not_judged::no_verdict(self.0, tool, &judged.0) {
            return Err(none);
        }
        harness_core::found_to_vary::add_judged(self.0, &unit.id, &judged.0, None)?;
        Ok(judged)
    }
}

/// Before a try goes on: a question for a repair of the Rust that waits,
/// asked by an earlier harness after a failure the C shares, is taken back,
/// and said ([`harness_core::not_judged::withdraw`]).
fn take_back_wrong_questions(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &harness_core::Facts,
    unit: &harness_core::Unit,
) -> Result<()> {
    let taken = harness_core::not_judged::withdraw(ledger, &unit.id)?;
    if taken.is_empty() {
        return Ok(());
    }
    let (c_now, driver_now) = attempts::current_binding(ctx, facts, unit)?;
    for mut taken in taken {
        let of = &mut taken.waited;
        of.beyond = harness_core::waiting::beyond(&of.record, &driver_now);
        // An answer to other C is judged by nothing: the next try asks anew.
        let then = if of.record.unit_source == c_now {
            format!(
                "the answer {} holds is kept: once the piece can be judged, {}",
                taken.attempt,
                of.kept_way(ctx.tool.as_deref(), "")
            )
        } else {
            format!(
                "the answer {} holds is not judged again, since the piece's C changed after it \
                 was asked for",
                taken.attempt
            )
        };
        out(format!(
            "migrate: {} waits for a repair of the Rust that should not have been asked for: with \
             the memory checker on, the C alone already failed or printed something else. The \
             question is taken back (it is now {}), and {then}. The judge had said: {}",
            taken.attempt,
            taken
                .to
                .strip_prefix(ledger.root())
                .unwrap_or(&taken.to)
                .display(),
            taken.said
        ));
    }
    Ok(())
}

fn cmd_migrate(args: MigrateArgs) -> Result<u8> {
    let resume = args.resume_command();
    let run_command = args.run_command();
    let MigrateArgs {
        unit: unit_id,
        target,
        provider: provider_flag,
        model: model_flag,
        promote: promote_flag,
        no_promote,
        allow_unsandboxed,
        retry,
        attempt,
        steer,
        from,
        steer_speed,
        steer_worth_knowing,
        requester,
        answer,
        answer_key,
        answer_bytes,
    } = args;
    require_sandbox(allow_unsandboxed, "harness migrate")?;
    // `--answer`'s own checks, before the lock and anything written
    // (docs/CHAT-PANE-DESIGN.md §4.3); the attempt's are the executor's.
    let answer = match (&answer, &answer_key) {
        (Some(file), Some(key)) => Some(read_answer(file, key, answer_bytes)?),
        _ => None,
    };
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, &format!("migrate {unit_id}"))?;
    let plan_path = ledger.plan_path();
    let plan_doc = Plan::load(&plan_path)?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid; fix it before migrating")?;
    let unit = plan_doc.unit(&unit_id)?;
    // The piece holding `main` moves last, judged as the whole program:
    // refused first while it cannot (DECISIONS 2026-12-13).
    program_first(&ctx, &ledger, &plan_doc, unit)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    // Before the recovery, which can end in `verified`.
    may_be_accepted_first(&ctx, &facts, &plan_doc, unit)?;
    unfollowed_names_first(&plan_doc, unit)?;
    promote::recover_promotion(&ctx, &ledger, unit)?;
    cannot_move_first(&ctx, &facts, &plan_doc, unit)?;
    if provider_flag.as_deref() != Some("replay") {
        take_back_wrong_questions(&ctx, &ledger, &facts, unit)?;
    }
    // A test program seen to vary judges no Rust: said before the plain
    // "its test program's check is `failed`".
    varies::test_program_first(&ctx, &ledger, &facts, unit)?;
    // The plan's staleness rule and R6 (a generated driver must carry a
    // FRESH green validation) — shared with `harness promote`.
    promote::migrate_preconditions(&ctx, &ledger, &facts, unit, "migrate")?;
    // Its judge, written into the plan the first time (as gen-driver
    // writes a piece's when it accepts its test program); a plan that gives
    // it a test program or the pieces' kind is refused in plain words.
    let plan_doc = program_oracle(&ledger, plan_doc, &unit_id, provider_flag.as_deref())?;
    let unit = plan_doc.unit(&unit_id)?;
    // A steer attempt names its seed explicitly: the ledger defines no order
    // over a unit's attempts, so there is no "latest" to default to. A
    // speed steer and a revision of what is worth knowing find their seed
    // themselves: the try the Rust in use came from.
    if !steer_speed && !steer_worth_knowing && steer.is_some() != from.is_some() {
        let (unit_source, driver) = harness_core::attempts::current_binding(&ctx, &facts, unit)?;
        let mut finished: Vec<String> =
            harness_core::attempts::load_unit_attempts(&ledger, &unit_id)?
                .into_iter()
                .filter(|r| {
                    r.outcome != "in-progress" && r.unit_source == unit_source && r.driver == driver
                })
                .map(|r| r.id)
                .collect();
        finished.sort();
        bail!(
            "--steer and --from go together: pass --from <ATTEMPT> with --steer <NOTE>; finished \
             attempts of `{unit_id}` bound to the current inputs: {}",
            if finished.is_empty() {
                "none".to_string()
            } else {
                finished.join(", ")
            }
        );
    }

    // Stage routing (§13.2): flag > [llm.migrate] > [llm].
    let llm = &ctx.config.llm;
    let stage = llm.migrate.as_ref();
    let provider_name = provider_flag
        .or_else(|| stage.and_then(|m| m.provider.clone()))
        .unwrap_or_else(|| llm.provider.clone());
    // The person's own `--model`, repeated in a command the refusal
    // suggests (fix pass, item 9).
    let model_given = model_flag.clone();
    let model = model_flag
        .or_else(|| stage.and_then(|m| m.model.clone()))
        .unwrap_or_else(|| llm.model.clone());
    let max_tokens = stage.and_then(|m| m.max_tokens).unwrap_or(llm.max_tokens);
    let max_repairs = stage.and_then(|m| m.max_repairs).unwrap_or(3);
    let promote_on_green = stage.and_then(|m| m.promote_on_green).unwrap_or(true);

    let asker = speed::Asker {
        provider: &provider_name,
        model: &model,
        requester: requester.as_deref(),
    };
    // Make it faster (docs/SPEED-BUDGET-DESIGN.md §4): the seed is the try
    // the Rust in use came from, the note the harness's, written from the
    // stored rows — or the one a waiting speed try already holds.
    let (from, steer, note_by) = if steer_speed {
        if provider_name == "replay" {
            bail!(
                "--steer-speed poses a new try; replay only verifies a recorded one — pass \
                 --attempt <try> without --steer-speed"
            );
        }
        let posed = speed::seed_and_note(&ctx, &ledger, &facts, unit, from.as_deref(), asker)?;
        out(posed.said);
        (
            Some(posed.from),
            Some(posed.note),
            Some(attempts::NOTE_BY_SPEED),
        )
    } else if steer_worth_knowing {
        // A revision of what the judge cannot see: the same seed, the note
        // written from what is worth knowing of the Rust in use — or the
        // one a waiting revision already holds.
        if provider_name == "replay" {
            bail!(
                "--steer-worth-knowing poses a new try; replay only verifies a recorded one — \
                 pass --attempt <try> without --steer-worth-knowing"
            );
        }
        let posed = revise::seed_and_note(&ctx, &ledger, &facts, unit, from.as_deref(), asker)?;
        out(posed.said);
        (
            Some(posed.from),
            Some(posed.note),
            Some(attempts::NOTE_BY_WORTH_KNOWING),
        )
    } else {
        // A hand-given note the harness wrote (a retry of a speed try or a
        // revision in its own run shape) stays marked as the harness's.
        let note_by = match (&from, &steer) {
            (Some(f), Some(n)) => speed::wrote_it(&ledger, &unit_id, f, n)?,
            _ => None,
        };
        // The Rust in place was accepted and its result varies since: the
        // repair is asked for by itself, told what varied (never over what
        // the person asked for by name).
        let mut posed = None;
        if from.is_none() && attempt.is_none() && provider_name != "replay" {
            posed = varies::due(&ctx, &ledger, &facts, unit, varies::Of::Rust, &asker, retry)?;
        }
        match posed {
            Some(posed) => {
                out(posed.said);
                (
                    Some(posed.from),
                    Some(posed.note),
                    Some(attempts::NOTE_BY_VARIES),
                )
            }
            None => (from, steer, note_by),
        }
    };
    // An answer that is kept is judged before anything is asked: whatever a
    // new reply's size would be, this command asks for none yet.
    let mut kept = None;
    if provider_name != "replay" && answer.is_none() {
        let (c_now, driver_now) = attempts::current_binding(&ctx, &facts, unit)?;
        let asker = harness_core::waiting::Asker {
            provider: &provider_name,
            model: &model,
            requester: requester.as_deref(),
            from: from.as_deref().zip(steer.as_deref()),
        };
        kept = harness_core::waiting::kept_for(&ledger, &unit_id, (&c_now, &driver_now), &asker)?;
    }
    // A steer reply carries the piece's two Rust files whole: through a
    // direct model connection, a reply cut at `max_tokens` is lost.
    if let Some((kept, _)) = &kept {
        out(format!(
            "migrate: the answer of {} is kept, and is judged now: this {}",
            kept.id,
            harness_core::waiting::KEPT_ASKS_ONLY
        ));
    } else if let Some(seed) = &from {
        speed::answer_fits(
            &ctx,
            &ledger,
            &unit_id,
            seed,
            &provider_name,
            max_tokens,
            stage,
        )?;
    } else if answer.is_none() {
        // A first translation's reply carries the piece's Rust whole: through
        // a direct model connection, one that cannot fit `max_tokens` is
        // refused before anything is sent; one that may not is said.
        reply_size::check_first_reply(&ctx, unit, &provider_name, max_tokens, stage)?;
    }

    // A chat-requested attempt's hand-offs live apart from the blind
    // protocol's: files keyed by the request alone would be shared with a
    // blind attempt of the same model (docs/CHAT-PANE-DESIGN.md §4.1). An
    // answer or a replay creates no directory: the hand-off was posed there,
    // or there is nothing to replay (§R4 CS-12).
    let mut components = vec!["units", unit_id.as_str(), "traces"];
    if requester.is_some() {
        components.push(attempts::CHAT_TRACES);
    }
    // The folders this run makes for the traces, deepest last: a question
    // refused as too large to read removes them again (left empty).
    let made_here: Vec<std::path::PathBuf> = ledger_components(&ctx, &components)
        .iter()
        .scan(ctx.root.clone(), |dir, part| {
            dir.push(part);
            Some(dir.clone())
        })
        .filter(|dir| std::fs::symlink_metadata(dir).is_err())
        .collect();
    let traces = if answer.is_some() || provider_name == "replay" {
        existing_ledger_dir(&ctx, &components).map_err(|e| {
            if answer.is_some() {
                anyhow::Error::new(Error::AnswerRefused {
                    why: format!("no hand-off was posed there: {e}"),
                })
            } else {
                e.context(format!(
                    "unit `{unit_id}` has no recorded attempt to replay: replay verifies \
                     RECORDED attempts from their traces; it never starts a new attempt"
                ))
            }
        })?
    } else {
        safe_ledger_dir(&ctx, &components)?
    };
    let mut resolved = demo::resolve(&provider_name, &traces, &unit_id, demo::Asks::Rust)?;
    let slot = match answer {
        Some((key, text)) => {
            if resolved.kind != attempts::EXTERNAL_KIND {
                return Err(Error::AnswerRefused {
                    why: format!(
                        "provider `{provider_name}` is of kind `{}`; only an `external` run \
                         files an answer",
                        resolved.kind
                    ),
                }
                .into());
            }
            let slot = std::sync::Arc::new(harness_llm::adapters::AnswerSlot::new(key, text));
            resolved.adapter = Box::new(harness_llm::adapters::TraceAdapter::with_answer(
                &traces,
                slot.clone(),
            ));
            Some(slot)
        }
        None => None,
    };

    let hazards = confirmed_hazards(&ledger, &plan_doc, &facts, &unit_id)?;

    let oracle = oracle_for(unit, &ledger);
    // Asked only when the question would be too large to show whole: the
    // piece's C files as this build reads them, from the compiler.
    let as_built = || harness_oracle::directive_pass(&ctx, unit);
    // The sizes and field offsets of the types its C uses, from the same
    // compiler with the same flags.
    let layouts = || {
        let found = harness_oracle::layouts(&ctx, unit)?;
        if found.is_none() {
            eprintln!(
                "migrate: the C compiler refused this piece's C when asked for the sizes of its \
                 types, so the question goes without them"
            );
        }
        Ok(found)
    };
    // What its C is in this build, from the same compiler: the question says
    // what this build's C does, not what every branch of its source would.
    let in_build = || {
        let found = harness_oracle::in_build(&ctx, unit)?;
        if found.is_none() {
            eprintln!(
                "migrate: the C compiler refused this piece's C when asked what of it this build \
                 has, so the question's lists come from the source, every #if branch of it, and \
                 the question says so"
            );
        }
        Ok(found)
    };
    let repairs: [std::cell::OnceCell<speed::Posed>; varies::MOST_REPAIRS] = Default::default();
    let mut params = harness_llm::migrate::MigrateParams {
        as_built: Some(harness_llm::DirectivePass(&as_built)),
        layouts: Some(harness_llm::CompilerProbe {
            layouts: &layouts,
            in_build: Some(&in_build),
        }),
        requester: requester.as_deref(),
        answer_key: slot.as_ref().map(|s| s.key.as_str()),
        provider: &resolved,
        model: &model,
        max_tokens,
        max_repairs,
        traces_dir: &traces,
        retry,
        attempt: attempt.as_deref(),
        steer: match (&from, &steer) {
            (Some(from), Some(note)) => Some(harness_llm::SteerArgs {
                from,
                note,
                note_by,
            }),
            _ => None,
        },
    };
    // What is worth knowing of a green try is said by this grant.
    let memory_grant = harness_core::worth_knowing::memory_granted(&facts, unit);
    let mut run = harness_llm::migrate::run_migration(
        &params, &*oracle, &ctx, &facts, &plan_doc, unit, &hazards,
    );
    // The finished try this command re-verified gives a result that varies:
    // its repair is what the command asks for now, told what varied.
    // That repair may be finished and vary too: then its own is.
    for place in &repairs {
        let found = varies::of_a_finished_try(&run).filter(|_| resolved.kind != "replay");
        let Some((attempt, words)) = found else {
            break;
        };
        let repair = varies::after(&ledger, unit, varies::Of::Rust, &attempt, &words, &asker)?;
        let repair = place.get_or_init(|| repair);
        out(repair.said.clone());
        speed::answer_fits(
            &ctx,
            &ledger,
            &unit_id,
            &repair.from,
            &provider_name,
            max_tokens,
            stage,
        )?;
        params.attempt = None;
        params.steer = Some(repair.steer());
        run = harness_llm::migrate::run_migration(
            &params, &*oracle, &ctx, &facts, &plan_doc, unit, &hazards,
        );
    }
    // The judge found that the test program varies: what comes next, for this
    // target and tool.
    let run = match run {
        Err(Error::InvalidPlan(m)) => {
            let to_mend = harness_core::found_to_vary::to_mend(&unit_id);
            Err(Error::InvalidPlan(match m.contains(&to_mend) {
                true => m.replace(
                    &to_mend,
                    &varies::to_mend(&ctx, &ledger, &facts, &plan_doc, unit)?,
                ),
                false => m,
            }))
        }
        run => run,
    };
    let run = run
        // The refusal names `harness gen-driver <unit>`: spelled for this
        // target and tool, so the command it gives runs as typed.
        .map_err(|e| match e {
            Error::InvalidPlan(m) => {
                let mut cmd = hint(&ctx, &format!("gen-driver {unit_id}"));
                if let Some(m) = &model_given {
                    cmd.push_str(&format!(" --model {}", report::shell_quote(m)));
                }
                Error::InvalidPlan(
                    m.replace(
                        &format!("`harness gen-driver {unit_id}`"),
                        &format!("`{cmd}`"),
                    )
                    .replace(
                        &format!("`harness gen-driver {unit_id} --promote`"),
                        &format!("`{cmd} --promote`"),
                    ),
                )
            }
            e => e,
        });
    if matches!(&run, Err(e) if harness_llm::is_too_large(e)) {
        // Refused before anything was asked: nothing of this run stays.
        for dir in made_here.iter().rev() {
            let _ = std::fs::remove_dir(dir);
        }
    }
    // An answer the run never asked for is refused after the fact — the
    // one refusal that cannot come first — and only when the run ended
    // awaiting another request or finished; any other error keeps its own
    // kind (§R4 CE-1). Awaiting: the request it waits on now is reported
    // first, so a client tracks the hand-off it can answer next; finished:
    // the outcome is reported in full first (§R4 CE-4).
    let mut unused = slot.as_ref().filter(|s| !s.used()).and_then(|slot| {
        let why = match &run {
            Ok(o) => format!(
                "the attempt finished ({}) without asking for it",
                o.record.outcome
            ),
            Err(Error::Awaiting { path, .. }) => format!(
                "the attempt asked for another request first ({})",
                report::request_key_of(path).unwrap_or_else(|| path.display().to_string())
            ),
            Err(_) => return None,
        };
        Some(Error::AnswerUnused {
            key: slot.key.clone(),
            why,
        })
    });
    if let Err(Error::Awaiting { path, attempt, .. }) = &run {
        if let Some(unused) = unused.take() {
            report::event(&report::Awaiting {
                k: "awaiting",
                attempt: attempt.as_deref(),
                path: path.display().to_string(),
                resume: resume.clone(),
                args: report::args_without_answer(),
                request_key: report::request_key_of(path),
            });
            return Err(unused.into());
        }
    }
    let outcome = match run {
        Ok(o) => o,
        Err(e @ Error::Awaiting { .. }) => {
            if let Error::Awaiting {
                said: Some(said), ..
            } = &e
            {
                out(format!("migrate: {said}"));
            }
            eprintln!("{e:#}");
            eprintln!(
                "{}",
                handoff_line("migrate", &traces, &resume, Some(&model))
            );
            if let Error::Awaiting { path, attempt, .. } = &e {
                report::event(&report::Awaiting {
                    k: "awaiting",
                    attempt: attempt.as_deref(),
                    path: path.display().to_string(),
                    resume: resume.clone(),
                    args: report::args_without_answer(),
                    request_key: report::request_key_of(path),
                });
            }
            return Err(e.into());
        }
        // A unit's missing stage is no fault of the plan: its sentence
        // alone, without "invalid plan:" (fix pass, item 9).
        Err(Error::InvalidPlan(m))
            if m.starts_with(&format!("{unit_id} ")) || m.starts_with(&format!("{unit_id}'s ")) =>
        {
            return Err(anyhow::anyhow!(m))
        }
        Err(Error::NotJudged {
            unit,
            words,
            pieces,
        }) => {
            let alone = format!(
                "`{}` when its test program must be measured again first, then `{resume}`",
                hint(&ctx, &format!("gen-driver {unit_id} --measure-again"))
            );
            // A run goes on with its own tries, never with one of the chat's,
            // and leaves out a piece whose last check said no.
            let asks = harness_core::plan_run::Asks {
                provider: provider_name.clone(),
                model: model.clone(),
            };
            let own = requester.is_none()
                && params.steer.as_ref().is_none_or(|s| {
                    (s.note_by).is_some_and(|by| attempts::NOTE_BY_REPAIR.contains(&by))
                });
            let by_a_run = own && run::judges_the_kept_answer(&target, &unit_id, &asks);
            let cut_off = harness_core::did_not_end::says_so(&words);
            let next = match by_a_run {
                true if cut_off => format!("`{run_command}` judges it again, and so does `{resume}`"),
                false if cut_off => format!("`{resume}` judges it again"),
                true => format!(
                    "`{run_command}` does the rest: it measures the test program again where that is due, \
                     then judges this Rust. For this piece alone: {alone}"
                ),
                false => format!("judge it with {alone}"),
            };
            let words = format!(
                "{words}\nThis Rust is kept as it was answered: it does not count as a failed turn, \
                 and no model was asked to repair it. {}{next}. That {}.",
                if cut_off { "" } else { "Once that is done, " },
                harness_core::waiting::KEPT_ASKS_ONLY
            );
            return Err(Error::NotJudged {
                unit,
                words,
                pieces,
            }
            .into());
        }
        Err(e) => return Err(e.into()),
    };
    let finish = || -> Result<u8> {
        let record = &outcome.record;
        for (i, t) in record.turns.iter().enumerate() {
            out(format!(
                "migrate: turn {} {} -> {} (tokens in/out: {}/{})",
                i + 1,
                t.kind,
                t.result,
                t.input_tokens
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "?".into()),
                t.output_tokens
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "?".into()),
            ));
            // Where this turn's check spent its time (a turn judged in this
            // run), at a terminal only: never part of the attempt.
            for (_, times) in outcome.check_times.iter().filter(|(n, _)| *n == i + 1) {
                report::human_line(harness_core::timings::line("migrate", times));
            }
        }
        out(format!(
            "migrate: {} attempt {} via `{}` ({}) model `{}` -> {}",
            unit_id,
            record.id,
            record.provider,
            record.provider_kind,
            record.model,
            record.outcome.to_uppercase()
        ));
        for line in blocked_lines(&ctx, &ledger, record, &unit_id, false) {
            out(line);
        }
        // A reply cut short: what to do about it (never on a replay,
        // which only re-judges what was recorded).
        if record.outcome == "truncated" && resolved.kind != "replay" {
            out(reply_size::cut_short_line(
                "migrate",
                max_tokens,
                &reply_size::setting(&ctx, "migrate", stage),
                &ledger,
                record,
                &reply_size::with_retry(&resume, retry),
            ));
        }
        if let Some(drifted) = &outcome.drifted {
            out(format!(
                "migrate: verified from its recorded evidence; prompt: {}",
                harness_llm::conformance(drifted)
            ));
        }
        if outcome.held && resolved.kind != "replay" {
            // The files it handed back are its seed's: then it has none.
            let files = outcome.attempt_dir.join("candidate").exists();
            let seed = record.seeded_from.as_ref().filter(|_| !files);
            let ask = format!(
                "migrate {unit_id} --from={} --steer=\"what to change\"",
                seed.unwrap_or(&record.id)
            );
            let way = format!("Ask for a change with `{}`", model_hint(&ctx, &ask));
            out(varies::held_line(varies::Of::Rust, &way));
        }
        // docs/CLI-HARDENING.md §4: migrate's final verdict — one `check` per
        // check and the `verdict` line — when the last turn was judged by the
        // oracle in this run (a format/truncated/blocked/deny-scan tail stored
        // none; a verification stores nothing).
        if let Some(v) = &outcome.verdict {
            report::verdict(
                &unit_id,
                v,
                &outcome.attempt_dir.join("attempt-verdict.json"),
            );
        }
        let attempt_event = |promoted: bool, promotion: &str| {
            report::event(&report::AttemptEvent {
                k: "attempt",
                unit: &unit_id,
                id: &record.id,
                outcome: &record.outcome,
                provider: &record.provider,
                model: &record.model,
                promoted,
                promotion,
            });
        };
        if record.outcome != "green" {
            attempt_event(record.promoted, "not promoted: not green");
            return Ok(EXIT_ORACLE_RED);
        }
        // A revision of what is worth knowing: what it changed (after any
        // other steer try, only when it no longer keeps memory).
        if let Some(candidate) = &outcome.candidate_dir {
            revise::say_what_changed(&ledger, &unit_id, memory_grant, record, candidate);
        }
        // The way to ask for a revision closes the notes of the Rust in use,
        // never after a revision itself.
        let ask =
            (!attempts::worth_knowing_note_by(record)).then(|| revise::command(&ctx, &unit_id));

        // Promotion (docs/SCHEMAS.md; docs/CLI-HARDENING.md §2). Precedence:
        // --promote > --no-promote > [llm.migrate] promote_on_green > default;
        // never from a replay run (which writes nothing to the ledger).
        let already_done = matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged);
        let (do_promote, reason) = if resolved.kind == "replay" {
            (false, "replay run".to_string())
        } else if promote_flag {
            (true, "--promote".to_string())
        } else if no_promote {
            (false, "--no-promote".to_string())
        } else if already_done {
            (
                false,
                "unit already verified — pass --promote to replace".to_string(),
            )
        } else if !promote_on_green {
            (
                false,
                format!("promote_on_green = false — run `{}`", hint(&ctx, "promote")),
            )
        } else {
            (true, "default".to_string())
        };
        let (Some(candidate), true) = (outcome.candidate_dir.as_ref(), do_promote) else {
            out(format!(
                "migrate: green attempt recorded; not promoted ({reason})"
            ));
            if let Some(candidate) = &outcome.candidate_dir {
                // Not in use: no revision of it can be asked for this way.
                say_worth_knowing(
                    "migrate",
                    &harness_core::worth_knowing::notes_of_try(candidate, unit),
                    memory_grant,
                    None,
                    &harness_core::writer_notes::of_try_beside_its_test(&ledger, unit, record),
                );
            }
            attempt_event(record.promoted, &format!("not promoted: {reason}"));
            return Ok(0);
        };
        match promote::promote_attempt(
            "migrate",
            &ctx,
            &ledger,
            &facts,
            &*oracle,
            unit,
            record,
            candidate,
            &outcome.features,
        )? {
            promote::Promotion::Verified => {
                out(format!(
                    "migrate: {unit_id} promoted and verified — status set to verified"
                ));
                // Before the notes about the Rust, which close what is said.
                promote::remove_try_builds(&ctx, &ledger, unit, "migrate");
                say_worth_knowing(
                    "migrate",
                    &harness_core::worth_knowing::notes_of_try(candidate, unit),
                    memory_grant,
                    ask.as_deref(),
                    &harness_core::writer_notes::of_try_beside_its_test(&ledger, unit, record),
                );
                attempt_event(true, &format!("promoted: {reason}"));
                Ok(0)
            }
            promote::Promotion::RolledBack(again) => {
                out("migrate: promoted candidate did not verify in place — rolled back".into());
                if let Some(words) = again {
                    out(format!("migrate: {words}"));
                }
                attempt_event(false, "not promoted: red in place — rolled back");
                Ok(EXIT_ORACLE_RED)
            }
        }
    };
    let code = finish()?;
    match unused {
        Some(unused) => Err(unused.into()),
        None => Ok(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words at a stop that takes a while, one line of them. (When they are
    /// said, and that it is once, is `harness-oracle`'s test,
    /// `a_wait_is_told_once_and_only_when_it_is_long`.)
    #[test]
    fn a_stop_that_takes_a_while_says_one_line() {
        let mut said = Vec::new();
        say_still_ending(&mut said);
        assert_eq!(
            String::from_utf8(said).expect("text"),
            "harness: stopping: what was running is being ended, with everything it started. \
             This may take a minute.\n"
        );
    }

    /// A scenario that was not run says why, and which file it was when that
    /// was one of those beside its input.
    #[test]
    fn a_scenario_not_run_names_the_file_beside_its_input() {
        use harness_core::features::{parse, FeatureSnapshot};
        let features = parse(
            "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
             [[scenario]]\nfeature = \"f\"\nid = \"a\"\nfiles = [\"d/x\"]\n\
             [[scenario]]\nfeature = \"f\"\nid = \"b\"\nargs = [\"{input}\"]\ninput = \"d/y\"\n",
            std::path::Path::new("features.toml"),
            "migration",
        );
        let ran = FeatureSnapshot::Valid {
            features: features.expect("valid"),
            digest: "blake3:d".into(),
        };
        let inputs = harness_core::verdict::VerdictInputs {
            features_skipped: ["f/a: file-unusable", "f/b: input-unusable"]
                .map(String::from)
                .into(),
            ..Default::default()
        };
        let verdict = harness_core::Verdict::new("u", inputs, Vec::new());
        assert_eq!(
            skip_lines(&verdict, &ran),
            [
                "verify: skipped f/a: its file d/x is not here — put the file back or change the \
                 scenario",
                "verify: skipped f/b: its input file cannot be used — put the file back or change \
                 the scenario",
            ]
        );
        assert_eq!(
            skip_lines(&verdict, &FeatureSnapshot::None)[0],
            "verify: skipped f/a: a file it puts in the program's folder cannot be used — put the \
             file back or change the scenario"
        );
    }

    /// The words `sh` makes of `line` (quote removal included).
    fn sh_words(line: &str) -> Vec<String> {
        let out = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "set -- {line}; for a; do printf '%s\\0' \"$a\"; done"
            ))
            .output()
            .expect("run /bin/sh");
        String::from_utf8(out.stdout)
            .expect("utf-8 words")
            .split_terminator('\0')
            .map(str::to_string)
            .collect()
    }

    /// `verify --made-elsewhere`'s last line: all checked; one failed and
    /// its own command; several failed, each named, and the command for
    /// each — spelled for the open tool. The status line under the pieces
    /// names the piece's own command for one, the one command for several.
    #[test]
    fn the_made_elsewhere_lines() {
        let ctx = TargetContext {
            root: PathBuf::from("/p"),
            ledger: PathBuf::from("/p/migration/tools/t-y"),
            tool: Some("t-y".into()),
            config: serde_json::from_str(
                r#"{"schema_version": 1, "target": {"name": "t", "source_dir": "src"}}"#,
            )
            .expect("config"),
        };
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            made_elsewhere_summary(&ctx, 18, &[]),
            "verify: 18 pieces checked on this computer"
        );
        assert_eq!(
            made_elsewhere_summary(&ctx, 1, &[]),
            "verify: 1 piece checked on this computer"
        );
        assert_eq!(
            made_elsewhere_summary(&ctx, 18, &ids(&["u-x"])),
            "verify: 17 of 18 pieces checked on this computer; u-x failed: `harness verify u-x \
             --tool t-y` shows why"
        );
        assert_eq!(
            made_elsewhere_summary(&ctx, 18, &ids(&["u-x", "u-y", "u-z"])),
            "verify: 15 of 18 pieces checked on this computer; u-x, u-y and u-z failed: `harness \
             verify <unit> --tool t-y` on each shows why"
        );
        assert_eq!(made_elsewhere_line(&ctx, &[]), None);
        assert_eq!(
            made_elsewhere_line(&ctx, &ids(&["u-a"])).as_deref(),
            Some(
                "status: 1 verdict (u-a) was made elsewhere, before you adopted this folder; run \
                 `harness verify u-a --tool t-y` to make it here"
            )
        );
        assert_eq!(
            made_elsewhere_line(&ctx, &ids(&["u-a", "u-b"])).as_deref(),
            Some(
                "status: 2 verdicts (u-a, u-b) were made elsewhere, before you adopted this \
                 folder; run `harness verify --made-elsewhere --tool t-y` to make them here"
            )
        );
    }

    /// The status line of the pieces accepted on single runs: none, one by
    /// its own command, several by `--behind`.
    #[test]
    fn the_single_run_line_names_the_command() {
        let ctx = TargetContext {
            root: PathBuf::from("/p"),
            ledger: PathBuf::from("/p/migration/tools/t-y"),
            tool: Some("t-y".into()),
            config: serde_json::from_str(
                r#"{"schema_version": 1, "target": {"name": "t", "source_dir": "src"}}"#,
            )
            .expect("config"),
        };
        assert_eq!(one_run_line(&ctx, &[]), None);
        assert_eq!(
            one_run_line(&ctx, &["u-a".into()]).as_deref(),
            Some(
                "status: u-a was accepted on a single run of a test program that runs threads, \
                 whose result can change from run to run; run `harness verify u-a --tool t-y` to \
                 check it again with many runs (no model is asked)"
            )
        );
        let two = one_run_line(&ctx, &["u-a".into(), "u-b".into()]).expect("a line");
        assert!(
            two.starts_with("status: 2 pieces (u-a, u-b) were accepted on a single run")
                && two.contains("run `harness verify --behind --tool t-y` to check them again"),
            "{two}"
        );
    }

    /// docs/TUI-DESIGN.md §R2 5: the `awaiting` hint, run through a shell,
    /// parses back to the same steer attempt — whatever the note starts
    /// with (a separate `-…` word would be read as a flag, or print help).
    #[test]
    fn the_resume_hint_round_trips_any_note() {
        for note in [
            "- prefer iter() over indexing",
            "-h: keep the wrapping add",
            "--json",
            "Don't index twice; use \"iter()\" & keep $x.",
        ] {
            let args = MigrateArgs {
                requester: None,
                answer: None,
                answer_key: None,
                answer_bytes: None,
                unit: "u-lib".into(),
                target: TargetArg {
                    target: PathBuf::from("/tmp/a target"),
                    tool: Some("t-lz4".into()),
                },
                provider: Some("external".into()),
                model: Some("-m".into()),
                promote: false,
                no_promote: true,
                allow_unsandboxed: false,
                retry: false,
                attempt: None,
                steer: Some(note.into()),
                from: Some("a-0123456789ab".into()),
                steer_speed: false,
                steer_worth_knowing: false,
            };
            let hint = args.resume_command();
            let cli =
                Cli::try_parse_from(sh_words(&hint)).unwrap_or_else(|e| panic!("{hint}\n{e}"));
            let Cmd::Migrate {
                unit,
                target,
                model,
                no_promote,
                steer,
                from,
                ..
            } = cli.cmd
            else {
                panic!("{hint}: not a migrate command");
            };
            assert_eq!(unit, "u-lib");
            assert_eq!(target.target, PathBuf::from("/tmp/a target"));
            assert_eq!(target.tool.as_deref(), Some("t-lz4"), "{hint}");
            assert_eq!(model.as_deref(), Some("-m"));
            assert!(no_promote, "{hint}");
            assert_eq!(steer.as_deref(), Some(note), "{hint}");
            assert_eq!(from.as_deref(), Some("a-0123456789ab"), "{hint}");
            assert!(!cli.json);
        }
    }

    /// Every command the cockpit and `status` can name to go on with a try, or
    /// to ask its question again, is one this program has: of each stage, by
    /// whoever wrote its note, from the chat or not, first sample or later.
    #[test]
    fn the_command_named_for_any_try_is_one_this_program_accepts() {
        use harness_core::attempts::{self, AttemptRecord};
        use harness_core::traits::CompletionRequest;
        let asked = |user: &str| CompletionRequest {
            model: "m".into(),
            system: "rules".into(),
            user: user.into(),
            max_tokens: 9,
        };
        let (plain, stronger) = (
            asked("[C UNIT]\n"),
            asked(&format!(
                "[C UNIT]\n{}x",
                harness_core::waiting::DRIVER_IN_USE_HEADER
            )),
        );
        let mut record: AttemptRecord = serde_json::from_value(serde_json::json!({
            "schema": attempts::ATTEMPT_SCHEMA_NAME, "schema_version": 1, "prompt_digest": "", "id": "a-0123456789ab", "unit": "u-lib", "provider": "external",
            "provider_kind": "external", "model": "m", "unit_source": "s", "driver": "d",
            "turns": [], "outcome": "truncated", "max_repairs": 3, "toolchain": [], "candidate_digest": "", "promoted": false,
        }))
        .unwrap();
        let hand = Some("it's -- \"short\"".to_string());
        let mut spelled = std::collections::BTreeSet::new();
        for driver in [false, true] {
            let notes = std::iter::once(None).chain(attempts::NOTE_BY.iter().copied().map(Some));
            for (note_by, seeded, chat, retry) in notes
                .flat_map(|n| (0..8).map(move |bits| (n, bits & 1 > 0, bits & 2 > 0, bits & 4 > 0)))
            {
                record.stage = driver.then(|| attempts::DRIVER_STAGE.to_string());
                record.note_by = note_by.filter(|_| seeded).map(str::to_string);
                record.seeded_from = seeded.then(|| "a-ba9876543210".into());
                record.steer_note = hand.clone().filter(|_| seeded);
                record.requester = chat.then(|| "chat".into());
                for request in [None, Some(&plain), Some(&stronger)] {
                    let line = harness_core::waiting::ask_again(&record, request, Some("t-x"));
                    let line = match retry {
                        true => line,
                        false => line.replace(" --retry", ""),
                    };
                    let cli = Cli::try_parse_from(sh_words(&line))
                        .unwrap_or_else(|e| panic!("{line}\n{e}"));
                    match cli.cmd {
                        Cmd::GenDriver { promote, .. } if driver => assert_eq!(
                            promote,
                            seeded || request.is_some_and(|r| r.user == stronger.user),
                            "{line}"
                        ),
                        Cmd::Migrate {
                            steer,
                            steer_speed,
                            steer_worth_knowing,
                            ..
                        } if !driver => {
                            let by = record.note_by.as_deref();
                            assert_eq!(steer, hand.clone().filter(|_| seeded && by.is_none()));
                            assert_eq!(steer_speed, by == Some(attempts::NOTE_BY_SPEED));
                            assert_eq!(
                                steer_worth_knowing,
                                by == Some(attempts::NOTE_BY_WORTH_KNOWING)
                            );
                        }
                        _ => panic!("{line}: another command"),
                    }
                    spelled.insert(line);
                }
            }
        }
        // Two ways for a test program, four for the Rust, each from the chat
        // or not, again or not.
        assert_eq!(spelled.len(), (2 + 4) * 4, "{spelled:#?}");
    }

    /// The other `awaiting` hints (observe, gen-driver) round-trip the same
    /// way, every run flag kept (§R2 5, fix-pass review).
    #[test]
    fn the_observe_and_gen_driver_hints_round_trip() {
        let hint = observe_resume(&TargetArg {
            target: PathBuf::from("-scratch dir"),
            tool: None,
        });
        let cli = Cli::try_parse_from(sh_words(&hint)).unwrap_or_else(|e| panic!("{hint}\n{e}"));
        let Cmd::Observe { target } = cli.cmd else {
            panic!("{hint}: not observe");
        };
        assert_eq!(target.target, PathBuf::from("-scratch dir"));
        assert_eq!(target.tool, None);
        let args = gen_driver::GenDriverArgs {
            unit: "u-lib".into(),
            target: TargetArg {
                target: PathBuf::from("-t"),
                tool: Some("l-x".into()),
            },
            provider: Some("external".into()),
            model: Some("-m".into()),
            promote: true,
            allow_unsandboxed: true,
            retry: true,
            attempt: Some("d-0123456789ab".into()),
            requester: Some("chat".into()),
            answer: Some(PathBuf::from("-")),
            answer_key: Some("0123abcd".into()),
            answer_bytes: Some(3),
        };
        let hint = args.resume_command();
        let cli = Cli::try_parse_from(sh_words(&hint)).unwrap_or_else(|e| panic!("{hint}\n{e}"));
        let Cmd::GenDriver {
            unit,
            target,
            provider,
            model,
            promote,
            allow_unsandboxed,
            retry,
            attempt,
            requester,
            answer,
            answer_key,
            answer_bytes,
            measure_again,
            missed,
            rule_out,
            take_back,
            because,
        } = cli.cmd
        else {
            panic!("{hint}: not gen-driver");
        };
        // The requester is kept; an answer is filed once, never resumed.
        assert_eq!(requester.as_deref(), Some("chat"), "{hint}");
        assert_eq!((answer, answer_key, answer_bytes), (None, None, None));
        assert_eq!(
            (
                unit.as_str(),
                target.target,
                provider.as_deref(),
                model.as_deref()
            ),
            ("u-lib", PathBuf::from("-t"), Some("external"), Some("-m"))
        );
        assert_eq!(target.tool.as_deref(), Some("l-x"), "{hint}");
        assert!(promote && allow_unsandboxed && retry, "{hint}");
        assert!(!measure_again && !missed, "{hint}");
        assert_eq!((rule_out, take_back, because), (None, None, None), "{hint}");
        assert_eq!(attempt.as_deref(), Some("d-0123456789ab"));
    }

    /// `--measure-again` takes the piece and where it lives, never a model
    /// or an attempt's flags.
    #[test]
    fn measure_again_asks_no_model() {
        let cli = Cli::try_parse_from([
            "harness",
            "gen-driver",
            "u-lib",
            "--target",
            "t",
            "--tool",
            "l-x",
            "--measure-again",
        ])
        .unwrap();
        let Cmd::GenDriver {
            unit,
            measure_again,
            target,
            ..
        } = cli.cmd
        else {
            panic!("not gen-driver");
        };
        assert!(measure_again);
        assert_eq!(unit, "u-lib");
        assert_eq!(target.tool.as_deref(), Some("l-x"));
        for flag in [
            "--provider=external",
            "--model=m",
            "--promote",
            "--retry",
            "--attempt=d-0123456789ab",
        ] {
            assert!(
                Cli::try_parse_from(["harness", "gen-driver", "u-lib", "--measure-again", flag])
                    .is_err(),
                "{flag}"
            );
        }
    }

    /// The commands on missed planted bugs ask no model either, go one at a
    /// time, and a reason goes with a decision only.
    #[test]
    fn the_commands_on_missed_bugs_go_one_at_a_time() {
        let parses = |flags: &[&str]| {
            let mut args = vec!["harness", "gen-driver", "u-lib"];
            args.extend(flags);
            Cli::try_parse_from(args).is_ok()
        };
        for good in [
            &["--missed"][..],
            &["--rule-out", "0123abcd", "--because", "why"],
            // The missing reason is refused in our own words, with the way out.
            &["--rule-out", "0123abcd"],
            &["--take-back", "0123abcd"],
            &["--take-back", "0123abcd", "--because", "why"],
        ] {
            assert!(parses(good), "{good:?}");
            for flag in [
                "--provider=external",
                "--model=m",
                "--promote",
                "--retry",
                "--attempt=d-0123456789ab",
                "--measure-again",
            ] {
                let mut with = good.to_vec();
                with.push(flag);
                assert!(!parses(&with), "{with:?}");
            }
        }
        assert!(!parses(&["--missed", "--rule-out", "0123abcd"]));
        assert!(!parses(&["--missed", "--take-back", "0123abcd"]));
        assert!(!parses(&[
            "--rule-out",
            "0123abcd",
            "--take-back",
            "0123abcd"
        ]));
        assert!(!parses(&["--because", "why"]));
        assert!(!parses(&["--missed", "--because", "why"]));
    }
}
