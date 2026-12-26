//! R1 run confinement (docs/M4-DESIGN.md §R1): how every binary the oracle
//! built — differential drivers, whole programs, sanitizer builds, mutants —
//! is run.
//!
//! Each run gets a FRESH temp dir, created here, passed as `TMPDIR`, the only
//! place where the run may write files, and removed afterwards (beside it a run
//! writes to `/dev/null` and, by its names in `/dev`, to its own output). Under
//! the sandbox the run may read nothing under the user's home or the target root
//! except the binary itself and the explicitly listed input files (a
//! whole-program sample), and may `exec` nothing but itself
//! ([`crate::sandbox::render_run_profile`]).
//! A unit's test program ([`Confinement::run_driver`]) starts in an empty
//! folder of that temp dir, never the project, and what it leaves there is
//! looked at before the dir is removed.
//!
//! This closes a real hole: before M4 a run could read the target root, so a
//! Rust candidate could open the previous turn's `migration/build/<unit>/
//! drv_c.out` and print it back. Nothing a C-side run writes survives it
//! either — its temp dir is gone before the candidate side starts.

use crate::exec::{ChildEnd, ChildStdin, Ends, RunFailure, RunOutput, Runner};
use crate::held::Fence;
pub(crate) use crate::left::Left;
use crate::sandbox::{self, HostDirs, RunSpec};
use harness_core::beside::Beside;
use harness_core::error::Error;
use harness_core::features::Scenario;
pub(crate) use harness_core::features::{Stdin, Stdout};
use harness_core::inputs_check::Shape;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Per-process counter making run temp dir names unique.
static RUN_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Everything a confined run needs from the verification in progress.
#[derive(Clone, Copy)]
pub(crate) struct Confinement<'a> {
    /// Spawns the child (timeout, output cap, scrubbed environment).
    pub runner: &'a Runner,
    /// Host dirs for the run profile; `None` = no sandbox on this platform
    /// (the fresh `TMPDIR` is still applied).
    pub host: Option<&'a HostDirs>,
    /// Canonical target root (denied to the run).
    pub target_root: &'a Path,
}

/// What the run's own temp dir path is replaced with in its output.
pub(crate) const TMPDIR_TOKEN: &[u8] = b"$TMPDIR";

impl Confinement<'_> {
    /// Run the built binary `bin` (canonical) with `args`, allowed to read the
    /// canonical `inputs` besides itself. How the RUN ended is the inner
    /// result: a crash, non-zero exit or timeout is a [`RunFailure`], i.e. a
    /// failed check (evidence). A confinement that cannot be SET UP — its
    /// temp dir cannot be created, its sandbox profile cannot be rendered —
    /// is the outer [`Error`]: a harness fault, never evidence fed to a model
    /// (briefing §16.2: sandbox misconfiguration is a harness bug).
    ///
    /// Every occurrence of the run's fresh temp dir path in stdout and stderr
    /// reads [`TMPDIR_TOKEN`]: the path is harness-injected per-run state, not
    /// behavior, and each compared run (C side, Rust side, the three
    /// determinism runs) gets a different one.
    pub(crate) fn run(
        &self,
        bin: &Path,
        args: &[&str],
        inputs: &[PathBuf],
    ) -> Result<Result<RunOutput, RunFailure>, Error> {
        Ok(self.run_with(bin, args, inputs, &Extras::default())?.0)
    }

    /// [`Confinement::run`] plus `extras` (design B, docs/ORACLE-HARDENING.md
    /// §B.3/§B.5): harness-set environment variables on top of `TMPDIR`, and
    /// one file the run may leave in its temp dir, read back — strictly —
    /// after the child is gone and before the dir is removed. The collected
    /// file is `None` when none was asked for.
    pub(crate) fn run_with(
        &self,
        bin: &Path,
        args: &[&str],
        inputs: &[PathBuf],
        extras: &Extras<'_>,
    ) -> Result<(Result<RunOutput, RunFailure>, Option<Collected>), Error> {
        let (tmp, run, collected, _) = self.run_raw_with(bin, args, inputs, extras, false)?;
        Ok((run.map(|out| tokenized(&tmp, out)), collected))
    }

    /// Run a built test program (the unit's driver, a build of it, a
    /// mutant's program) with no arguments: [`Confinement::run_driver_with`]
    /// without extras.
    pub(crate) fn run_driver(&self, bin: &Path) -> Result<Result<DriverRun, RunFailure>, Error> {
        Ok(self.run_driver_with(bin, &[], &Extras::default())?.0)
    }

    /// Run a built test program as [`Confinement::run_with`] does — the
    /// same temp dir as `TMPDIR`, the same profile, the same `$TMPDIR`
    /// rewriting of both streams — but with its working directory a fresh,
    /// empty folder ([`SCENARIO_CWD`]) inside that temp dir, never the
    /// project: every run starts empty and sees no other run's files. What
    /// it left in that folder is looked at once the child is gone, before
    /// the temp dir is removed ([`DriverRun::left`]).
    pub(crate) fn run_driver_with(
        &self,
        bin: &Path,
        inputs: &[PathBuf],
        extras: &Extras<'_>,
    ) -> Result<(Result<DriverRun, RunFailure>, Option<Collected>), Error> {
        let (tmp, run, collected, left) = self.run_raw_with(bin, &[], inputs, extras, true)?;
        let left = left.unwrap_or(Left::TooMuch);
        Ok((
            run.map(|out| DriverRun {
                out: tokenized(&tmp, out),
                left,
            })
            // Every build of a test program writes its stdout line by line
            // (`crate::build_driver`, the mutants', the boundary's).
            .map_err(RunFailure::of_test_program),
            collected,
        ))
    }

    /// [`Confinement::run`] without the temp dir replacement; also returns
    /// the (already removed) temp dir path.
    #[cfg(test)]
    fn run_raw(
        &self,
        bin: &Path,
        args: &[&str],
        inputs: &[PathBuf],
    ) -> Result<Result<(PathBuf, RunOutput), RunFailure>, Error> {
        let (tmp, run, _, _) = self.run_raw_with(bin, args, inputs, &Extras::default(), false)?;
        Ok(run.map(|out| (tmp, out)))
    }

    /// The run itself: `(removed temp dir path, how it ended, collected
    /// file, what it left)`. With `in_folder` its working directory is a
    /// fresh, empty [`SCENARIO_CWD`] inside its temp dir, looked at after
    /// the run (the last field); without, the runner's own `cwd` and `None`.
    fn run_raw_with(
        &self,
        bin: &Path,
        args: &[&str],
        inputs: &[PathBuf],
        extras: &Extras<'_>,
        in_folder: bool,
    ) -> Result<RawRun, Error> {
        for (name, _) in extras.env {
            let sanitizer = crate::sanitizers_rust::ENV.iter().any(|(n, _)| n == name);
            if matches!(*name, "TMPDIR" | "PATH") || !(name.starts_with("RUHARNESS_") || sanitizer)
            {
                return Err(Error::Invariant(format!(
                    "internal: a confined run may only be given RUHARNESS_* variables and the \
                     sanitizers' options, not {name}"
                )));
            }
        }
        if let Some((name, _)) = extras.collect {
            if name.is_empty() || name.contains('/') || name.starts_with('.') {
                return Err(Error::Invariant(format!(
                    "internal: collected file name {name:?} must be a plain file name"
                )));
            }
        }
        let tmp = RunTmp::create()?;
        let folder = if in_folder {
            let cwd = tmp.path().join(SCENARIO_CWD);
            std::fs::create_dir(&cwd).map_err(|e| Error::io(&cwd, e))?;
            Some(cwd)
        } else {
            None
        };
        let profile = match self.host {
            Some(host) => Some(sandbox::render_run_profile(&RunSpec {
                host,
                target_root: self.target_root,
                bin,
                read_files: inputs,
                tmpdir: tmp.path(),
            })?),
            None => None,
        };
        let fence = match (profile, self.host) {
            (Some(profile), Some(host)) => Some(Fence::new(profile, host, tmp.path())?),
            _ => None,
        };
        let mut env: Vec<(&str, &std::ffi::OsStr)> = vec![("TMPDIR", tmp.path().as_os_str())];
        env.extend(extras.env.iter().copied());
        let cwd = folder.as_deref().unwrap_or(&self.runner.cwd);
        let out = self.runner.built_in(bin, args, fence.as_ref(), &env, cwd)?;
        // Here no process of the run is alive: the harness reads what it left.
        let collected = extras
            .collect
            .map(|(name, cap)| collect(&tmp.path().join(name), cap));
        // What it left in its folder, the child gone.
        let left = folder.as_deref().map(crate::left::look);
        Ok((tmp.path().to_path_buf(), out, collected, left))
        // `tmp` is dropped (removed) here, after the child is gone.
    }
}

/// `out` with every occurrence of the run's temp dir `tmp` in both streams
/// written [`TMPDIR_TOKEN`].
fn tokenized(tmp: &Path, out: RunOutput) -> RunOutput {
    let path = tmp.as_os_str().as_encoded_bytes();
    RunOutput {
        stdout: replace_bytes(&out.stdout, path, TMPDIR_TOKEN),
        stderr: replace_bytes(&out.stderr, path, TMPDIR_TOKEN),
    }
}

/// A clean run of a built test program
/// ([`Confinement::run_driver_with`]): both streams, rewritten as
/// [`Confinement::run`] rewrites them, and what it left in its own folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DriverRun {
    /// Both streams.
    pub out: RunOutput,
    /// What it left in its folder (empty for a test program that makes no
    /// file).
    pub left: Left,
}

/// How a scenario run ended (docs/FEATURES-DESIGN.md §4.1 step 6) — data,
/// never a failure of the harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScenarioEnd {
    /// It exited with this code.
    Exited(i32),
    /// A signal ended it.
    Signaled(i32),
    /// It passed the timeout and was killed.
    TimedOut,
    /// It printed more than the output cap and was killed.
    Overflow,
    /// It could not be started (under the sandbox: `sandbox-exec` refused
    /// the profile or the exec).
    ExecFailed,
}

/// The features map's notes file in a scenario run's temp dir
/// (docs/FEATURES-PROBE-REDESIGN.md §3.6).
pub(crate) const NOTES_FILE: &str = ".ruharness-notes";

/// A notes file for a scenario run: created with `len` zero bytes before
/// the run; read back after it when `read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotesFile {
    /// Its size in bytes (the watched pairs, plus the attach byte).
    pub len: u64,
    /// Read it back after the run (the probed run).
    pub read: bool,
}

/// A scenario run: how it ended, and both streams (rewritten, §4.1 step 3)
/// for a run that exited or was signalled. Compare runs with
/// [`ScenarioRun::same_result`].
#[derive(Debug, Clone)]
pub(crate) struct ScenarioRun {
    /// How it ended.
    pub end: ScenarioEnd,
    /// Its stdout.
    pub stdout: Vec<u8>,
    /// Its stderr.
    pub stderr: Vec<u8>,
    /// What the run left for [`Extras::collect`], when asked.
    pub collected: Option<Collected>,
    /// The program's folder before the run (the input and the scenario's
    /// `files`, or nothing).
    pub before: Left,
    /// The program's folder after the run, the child gone.
    pub after: Left,
    /// The names the scenario's `files` have in the folder; none without the
    /// key.
    pub beside: Vec<String>,
}

impl ScenarioRun {
    /// Whether two runs ended the same way with the same (rewritten)
    /// streams and left the same files in their folders, modification times
    /// aside — what "the same result" means for a scenario. What a run left
    /// for [`Extras::collect`] is not part of it.
    pub(crate) fn same_result(&self, other: &ScenarioRun) -> bool {
        self.end == other.end
            && self.stdout == other.stdout
            && self.stderr == other.stderr
            && self.after.same_but_time(&other.after)
    }

    /// `looks` at the folders of runs like this one, as they are told to a
    /// person. A run with files beside its input left only what it made or
    /// changed; without them the input always counted, touched or not, and
    /// does ([`crate::left::touched`]).
    pub(crate) fn told<const N: usize>(&self, looks: [&Left; N]) -> [Left; N] {
        match self.beside.is_empty() {
            true => looks.map(Left::clone),
            false => crate::left::touched(&self.before, looks),
        }
    }
}

/// A scenario run's input, and how its program gets it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunInput<'a> {
    /// The file name it has in the program's folder. With `stdin` it is not
    /// there, and the program does not learn its name.
    pub name: &'a str,
    /// Its bytes.
    pub bytes: &'a [u8],
    /// How the program gets it on its standard input (the scenario's
    /// `stdin`); `None` for a file in its folder.
    pub stdin: Option<Stdin>,
}

/// What a scenario's run is given to read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Given<'a> {
    /// Its input, when it has one.
    pub input: Option<RunInput<'a>>,
    /// The files that stand beside it in the program's folder
    /// ([`harness_core::beside`]: the rule), each of which can be used.
    pub files: &'a [Beside],
}

impl<'a> Given<'a> {
    /// What `scenario`'s runs are given, `bytes` being what was read of its
    /// input.
    pub(crate) fn of(scenario: &'a Scenario, bytes: Option<&'a [u8]>) -> Given<'a> {
        let input = scenario.input.as_ref().zip(bytes);
        Given {
            input: input.map(|(input, bytes)| RunInput {
                name: input.file_name(),
                bytes,
                stdin: scenario.stdin,
            }),
            files: &scenario.files,
        }
    }

    /// `bytes` under the name `name` as the runs of the command's form `form`
    /// give an input ([`Shape::run_name`]).
    pub(crate) fn in_form(form: &'a Shape, name: &'a str, bytes: &'a [u8]) -> Given<'a> {
        Given {
            input: Some(RunInput {
                name,
                bytes,
                stdin: form.stdin,
            }),
            files: &form.files,
        }
    }
}

#[cfg(test)]
impl<'a> From<Option<RunInput<'a>>> for Given<'a> {
    fn from(input: Option<RunInput<'a>>) -> Given<'a> {
        Given { input, files: &[] }
    }
}

/// Refuse a name that is none of a file directly in the program's folder.
fn plain_name(name: &str) -> Result<(), Error> {
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return Err(Error::Invariant(format!(
            "internal: a scenario input name {name:?} must be a plain file name"
        )));
    }
    Ok(())
}

/// The scenario's input file when it is the program's standard input
/// (`stdin = "file"`): in the run's temp dir, outside the program's folder.
const STDIN_FILE_NAME: &str = ".ruharness-stdin";

/// Write a scenario's input, or a file beside it, at `path`, where nothing is
/// yet, with the time every input has.
fn write_input(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    use std::io::Write;
    let mut file = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| Error::io(path, e))?;
    file.write_all(bytes).map_err(|e| Error::io(path, e))?;
    file.set_modified(SCENARIO_INPUT_MTIME)
        .map_err(|e| Error::io(path, e))
}

/// The scenario's stdout file when it asks for one (`stdout = "file"`): in
/// the run's temp dir, beside the notes file, outside the program's folder.
pub(crate) const STDOUT_FILE_NAME: &str = ".ruharness-stdout";

/// The bytes of `file` from its start, `None` past `cap` bytes.
fn read_capped(file: std::fs::File, cap: usize, path: &Path) -> Result<Option<Vec<u8>>, Error> {
    use std::io::{Read, Seek};
    let mut file = file;
    file.seek(std::io::SeekFrom::Start(0))
        .map_err(|e| Error::io(path, e))?;
    let mut bytes = Vec::new();
    file.take(cap as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io(path, e))?;
    Ok((bytes.len() <= cap).then_some(bytes))
}

/// How many bytes a person reads for the first `upto` bytes of a rewritten
/// stream (§4.1 step 3): the program's output with its temp dir and program
/// dir written as `$TMPDIR` and `$PROGDIR`, and no `$$` escape. The same on
/// every machine; for a program that prints no path, its own byte count. A
/// `$$` or a token that `upto` cuts counts as not reached, so an offset is
/// where the first differing byte, or the token holding it, starts.
pub(crate) fn shown_offset(rewritten: &[u8], upto: usize) -> usize {
    let upto = upto.min(rewritten.len());
    let (mut shown, mut i) = (0, 0);
    while i < upto {
        let rest = &rewritten[i..];
        // Left to right, `$$` first: every literal `$` was doubled before a
        // path became a token, so a lone `$` starts a token.
        let (len, reads_as) = if rest.starts_with(b"$$") {
            (2, 1)
        } else if rest.starts_with(TMPDIR_TOKEN) {
            (TMPDIR_TOKEN.len(), TMPDIR_TOKEN.len())
        } else if rest.starts_with(PROGDIR_TOKEN) {
            (PROGDIR_TOKEN.len(), PROGDIR_TOKEN.len())
        } else {
            (1, 1)
        };
        if i + len > upto {
            break;
        }
        shown += reads_as;
        i += len;
    }
    shown
}

/// [`shown_offset`] of a whole stream: its length as a person reads it.
pub(crate) fn shown_len(rewritten: &[u8]) -> usize {
    shown_offset(rewritten, rewritten.len())
}

impl Confinement<'_> {
    /// Run a scenario (docs/FEATURES-DESIGN.md §4.1): the binary at `bin` —
    /// the one path every run of a scenario uses, `<build>/f/<name>` — with
    /// `args` (`{input}` already the bare file name), its cwd a folder
    /// ([`SCENARIO_CWD`]) of a fresh temp dir (its `TMPDIR`) that holds only
    /// the input (`given`: its file name and bytes, written with a fixed
    /// modification time), or no input when that is its standard input
    /// ([`RunInput::stdin`]: a file outside its folder, opened for reading
    /// only, or a pipe closed after the last byte; every other run has an
    /// empty one), and the scenario's `files` ([`Given::files`]: their names
    /// and bytes, with the same time); under the scenario profile; its
    /// process group killed when it exits. Both streams are rewritten
    /// one-to-one: `$` → `$$`, then the temp dir → `$TMPDIR`, then `bin`'s
    /// directory → `$PROGDIR`.
    ///
    /// The program's folder is looked at after the input is written and
    /// before the run, and again once the child is gone
    /// ([`ScenarioRun::before`], [`ScenarioRun::after`]). With
    /// [`Stdout::File`] the program's stdout is a regular file
    /// ([`STDOUT_FILE_NAME`] in the temp dir, outside its folder), read back
    /// as its stdout — at most the runner's output cap, past it
    /// [`ScenarioEnd::Overflow`] — and rewritten as a pipe's is.
    pub(crate) fn run_scenario<'g>(
        &self,
        bin: &Path,
        args: &[&str],
        given: impl Into<Given<'g>>,
        notes: Option<NotesFile>,
        stdout: Stdout,
        variables: &[(&str, &str)],
    ) -> Result<ScenarioRun, Error> {
        let tmp = RunTmp::create()?;
        // The program's own folder, inside the run's temp dir: `$TMPDIR`
        // (where the map's notes go) is not its cwd, so a program that lists
        // its folder sees only its input and the files beside it (review M8).
        let Given { input, files } = given.into();
        let cwd = tmp.path().join(SCENARIO_CWD);
        std::fs::create_dir(&cwd).map_err(|e| Error::io(&cwd, e))?;
        let stdin = match input {
            None => ChildStdin::Nothing,
            Some(RunInput {
                name,
                bytes,
                stdin: None,
            }) => {
                plain_name(name)?;
                write_input(&cwd.join(name), bytes)?;
                ChildStdin::Nothing
            }
            Some(RunInput {
                bytes,
                stdin: Some(Stdin::File),
                ..
            }) => {
                let path = tmp.path().join(STDIN_FILE_NAME);
                write_input(&path, bytes)?;
                ChildStdin::File(std::fs::File::open(&path).map_err(|e| Error::io(&path, e))?)
            }
            Some(RunInput {
                bytes,
                stdin: Some(Stdin::Pipe),
                ..
            }) => ChildStdin::Pipe(bytes.to_vec()),
        };
        for file in files {
            plain_name(file.name())?;
            // Whoever runs a scenario passes over one with a file that cannot
            // be used.
            let bytes = file.bytes().map_err(|why| {
                Error::Invariant(format!(
                    "internal: the bytes of a file are not here: {why:?}"
                ))
            })?;
            write_input(&cwd.join(file.name()), bytes)?;
        }
        let beside: Vec<String> = files.iter().map(|f| f.name().to_string()).collect();
        // The features map's notes file, before every run of a scenario —
        // plain and probed alike, so the three runs' temp dirs hold the same
        // entries (docs/FEATURES-PROBE-REDESIGN.md §3.6).
        let notes_path = tmp.path().join(NOTES_FILE);
        if let Some(notes) = notes {
            let file = std::fs::File::create(&notes_path).map_err(|e| Error::io(&notes_path, e))?;
            file.set_len(notes.len)
                .map_err(|e| Error::io(&notes_path, e))?;
        }
        // What the program's folder holds before it runs: the input, unless
        // that is its standard input, and the scenario's files.
        let before = crate::left::look(&cwd);
        // A scenario's stdout as a regular file (`stdout = "file"`): made
        // here, outside the program's folder, and read back through the
        // harness's own handle (a program that renames or replaces the entry
        // changes nothing read).
        let stdout_file = match stdout {
            Stdout::Pipe => None,
            Stdout::File => {
                let path = tmp.path().join(STDOUT_FILE_NAME);
                let file = std::fs::File::options()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .map_err(|e| Error::io(&path, e))?;
                let ours = file.try_clone().map_err(|e| Error::io(&path, e))?;
                Some((path, file, ours))
            }
        };
        let profile = match self.host {
            Some(host) => Some(sandbox::render_scenario_profile(&RunSpec {
                host,
                target_root: self.target_root,
                bin,
                read_files: &[],
                tmpdir: tmp.path(),
            })?),
            None => None,
        };
        // The scenario's own variables, then the harness's: a run has PATH,
        // its TMPDIR and nothing else of this process's environment.
        let env: Vec<(&str, &std::ffi::OsStr)> = variables
            .iter()
            .map(|(name, value)| (*name, std::ffi::OsStr::new(*value)))
            .chain(std::iter::once(("TMPDIR", tmp.path().as_os_str())))
            .collect();
        let (stdout_path, child_stdout, ours) = match stdout_file {
            Some((path, child, ours)) => (Some(path), Some(child), Some(ours)),
            None => (None, None, None),
        };
        let ends = Ends {
            stdin,
            stdout_file: child_stdout,
        };
        let out = match self
            .runner
            .scenario(bin, args, profile.as_deref(), &env, &cwd, ends)
        {
            Ok(out) => out,
            Err(Error::Interrupted) => return Err(Error::Interrupted),
            // It could not be started at all (unsandboxed: a missing or
            // non-executable binary): data, like sandbox-exec's refusal.
            Err(_) => {
                return Ok(ScenarioRun {
                    end: ScenarioEnd::ExecFailed,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                    collected: None,
                    after: crate::left::look(&cwd),
                    before,
                    beside,
                })
            }
        };
        // What it left, once it (and its process group) is gone.
        let after = crate::left::look(&cwd);
        // The file's bytes, as a pipe's would be: at most the output cap.
        let filed = match (ours, &stdout_path) {
            (Some(file), Some(path)) => Some(read_capped(file, self.runner.max_output, path)?),
            _ => None,
        };
        let collected = notes
            .filter(|n| n.read)
            .map(|n| collect(&notes_path, n.len));
        let rewrite = |raw: &[u8]| {
            let escaped = replace_bytes(raw, b"$", b"$$");
            let tmp_done = replace_bytes(
                &escaped,
                tmp.path().as_os_str().as_encoded_bytes(),
                TMPDIR_TOKEN,
            );
            match bin.parent() {
                Some(dir) => {
                    replace_bytes(&tmp_done, dir.as_os_str().as_encoded_bytes(), PROGDIR_TOKEN)
                }
                None => tmp_done,
            }
        };
        let sandboxed = profile.is_some();
        let end = match out.end {
            ChildEnd::Exited(status) => match (status.code(), exit_signal(&status)) {
                (Some(code), _)
                    if sandboxed
                        && (code == SANDBOX_PROFILE_ERROR || code == SANDBOX_EXEC_FAILED)
                        && out.stderr.starts_with(b"sandbox-exec: ") =>
                {
                    ScenarioEnd::ExecFailed
                }
                (Some(code), _) => ScenarioEnd::Exited(code),
                (None, Some(signal)) => ScenarioEnd::Signaled(signal),
                (None, None) => ScenarioEnd::Signaled(0),
            },
            ChildEnd::TimedOut => ScenarioEnd::TimedOut,
            ChildEnd::OutputOverflow => ScenarioEnd::Overflow,
        };
        // A stdout file past the cap is too much output, as a pipe's is.
        let (end, raw_stdout) = match filed {
            None => (end, out.stdout),
            Some(None) if matches!(end, ScenarioEnd::Exited(_) | ScenarioEnd::Signaled(_)) => {
                (ScenarioEnd::Overflow, Vec::new())
            }
            Some(bytes) => (end, bytes.unwrap_or_default()),
        };
        let keep = matches!(end, ScenarioEnd::Exited(_) | ScenarioEnd::Signaled(_));
        Ok(ScenarioRun {
            stdout: if keep {
                rewrite(&raw_stdout)
            } else {
                Vec::new()
            },
            stderr: if keep {
                rewrite(&out.stderr)
            } else {
                Vec::new()
            },
            end,
            collected,
            before,
            after,
            beside,
        })
        // `tmp` is dropped (removed) here, after the child is gone.
    }
}

/// The scenario's working directory, inside its run's temp dir.
pub(crate) const SCENARIO_CWD: &str = "run";

/// What a scenario run's program directory is replaced with in its output.
pub(crate) const PROGDIR_TOKEN: &[u8] = b"$PROGDIR";

/// `sandbox-exec`'s exit when its profile does not parse.
const SANDBOX_PROFILE_ERROR: i32 = 65;
/// `sandbox-exec`'s exit when it may not exec the program.
const SANDBOX_EXEC_FAILED: i32 = 71;

/// The modification time of every scenario input: fixed, so a program that
/// prints its input's time prints the same on every run.
const SCENARIO_INPUT_MTIME: std::time::SystemTime = std::time::UNIX_EPOCH;

#[cfg(unix)]
fn exit_signal(status: &std::process::ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

#[cfg(not(unix))]
fn exit_signal(_: &std::process::ExitStatus) -> Option<i32> {
    None
}

/// A raw run's outcome: the (removed) temp dir, how the run ended, the
/// collected file, what it left in its folder (when it had one).
type RawRun = (
    PathBuf,
    Result<RunOutput, RunFailure>,
    Option<Collected>,
    Option<Left>,
);

/// What a run receives and leaves beyond [`Confinement::run`].
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Extras<'a> {
    /// `RUHARNESS_*` environment variables (never `TMPDIR` or `PATH`), or
    /// the sanitizers' options the `sanitizers-rust` run sets
    /// ([`crate::sanitizers_rust::ENV`]).
    pub env: &'a [(&'a str, &'a std::ffi::OsStr)],
    /// `(file name, byte cap)` of one file to read back from the run's temp
    /// dir.
    pub collect: Option<(&'a str, u64)>,
}

/// A file a confined run left in its temp dir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Collected {
    /// It does not exist, or the run's folder is none any more.
    Missing,
    /// It exists but is not a regular file (a symlink included), changed
    /// while being opened, or is larger than the cap.
    Invalid,
    /// Its bytes.
    Bytes(Vec<u8>),
}

/// Read `path`, what a run left in its temporary folder, as a [`Collected`]: a
/// regular file only — the entry is `lstat`ed first, and the opened file must be
/// that same inode (a swap to a symlink between the two is refused, and a named
/// pipe is not waited for: [`crate::left::open_seen`]) — and at most `cap` bytes. Where the run put a link in the place of the folder itself,
/// it left no such file: what lies behind the link is not looked at.
pub(crate) fn collect(path: &Path, cap: u64) -> Collected {
    if !path.parent().is_some_and(crate::left::is_real_folder) {
        return Collected::Missing;
    }
    let before = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Collected::Missing,
        Err(_) => return Collected::Invalid,
    };
    read_seen(path, &before, cap)
}

/// [`collect`] of what stands at `path`, `before` being its `lstat`.
pub(crate) fn read_seen(path: &Path, before: &std::fs::Metadata, cap: u64) -> Collected {
    use std::io::Read;
    if !before.file_type().is_file() || before.len() > cap {
        return Collected::Invalid;
    }
    let Some(file) = crate::left::open_seen(path, before) else {
        return Collected::Invalid;
    };
    let mut bytes = Vec::new();
    if file
        .take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > cap
    {
        return Collected::Invalid;
    }
    Collected::Bytes(bytes)
}

#[cfg(unix)]
pub(crate) fn same_inode(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
pub(crate) fn same_inode(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    a.len() == b.len()
}

/// `hay` with every non-overlapping occurrence of `needle` (non-empty)
/// replaced by `with`, left to right.
pub(crate) fn replace_bytes(hay: &[u8], needle: &[u8], with: &[u8]) -> Vec<u8> {
    if needle.is_empty() {
        return hay.to_vec();
    }
    let mut out = Vec::with_capacity(hay.len());
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].starts_with(needle) {
            out.extend_from_slice(with);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// A fresh, canonical, per-run temp dir under the system temp dir, removed
/// on drop.
struct RunTmp(PathBuf);

impl RunTmp {
    /// Registered for the signal's cleanup, as a map's random folder is.
    fn create() -> Result<RunTmp, Error> {
        let base_raw = std::env::temp_dir();
        let base = base_raw
            .canonicalize()
            .map_err(|e| Error::io(&base_raw, e))?;
        crate::featuremap::make_live_dir(|| {
            for _ in 0..1000 {
                // Fixed width (review O9): a run's temp dir has the same
                // length as every other's, so a program that prints its cwd's
                // length (or pads to it) does not change between the C runs.
                let dir = base.join(format!(
                    "ruharness-run-{:010}-{:010}",
                    std::process::id(),
                    RUN_COUNTER.fetch_add(1, Ordering::SeqCst)
                ));
                match std::fs::create_dir(&dir) {
                    Ok(()) => return Ok(dir),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(Error::io(&dir, e)),
                }
            }
            Err(Error::Invariant(format!(
                "could not create a fresh run temp dir under {}",
                base.display()
            )))
        })
        .map(RunTmp)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for RunTmp {
    fn drop(&mut self) {
        crate::featuremap::drop_live_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::DEFAULT_MAX_OUTPUT;
    use crate::testutil::TempDir;
    use std::process::Command;

    /// Fix pass 2's check: a run's temp folder is registered for the
    /// signal's cleanup while it lives, and forgotten when it goes.
    #[test]
    fn a_runs_temp_folder_is_registered_while_it_lives() {
        let tmp = RunTmp::create().expect("made");
        let path = tmp.path().to_path_buf();
        assert!(crate::featuremap::is_live_dir(&path));
        drop(tmp);
        assert!(!crate::featuremap::is_live_dir(&path));
        assert!(!path.exists());
    }
    use std::time::Duration;

    /// A probe that reports what it could do, one line per argument:
    /// `r:<path>` read, `w:<path>` create, `t` write into `$TMPDIR` (and print
    /// it), `x` exec `/usr/bin/true`.
    const PROBE: &str = r#"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
  for (int i = 1; i < argc; i++) {
    const char *a = argv[i];
    if (a[0] == 'r') {
      FILE *f = fopen(a + 2, "rb");
      printf("read %s\n", f ? "ALLOWED" : "denied");
      if (f) fclose(f);
    } else if (a[0] == 'w') {
      FILE *f = fopen(a + 2, "wb");
      printf("write %s\n", f ? "ALLOWED" : "denied");
      if (f) fclose(f);
    } else if (a[0] == 't') {
      const char *t = getenv("TMPDIR");
      char p[4096];
      snprintf(p, sizeof p, "%s/probe.tmp", t ? t : "/nonexistent");
      FILE *f = fopen(p, "wb");
      printf("tmp %s %s\n", t ? t : "(unset)", f ? "writable" : "denied");
      if (f) fclose(f);
    } else if (a[0] == 'e') {
      const char *v = getenv("RUHARNESS_PROBE");
      printf("env %s\n", v ? v : "(unset)");
    } else if (a[0] == 'c') {
      const char *t = getenv("TMPDIR");
      char p[4096], q[4096];
      snprintf(p, sizeof p, "%s/out.txt", t ? t : "/nonexistent");
      if (a[2] == 'f') { FILE *f = fopen(p, "wb"); if (f) { fputs("hello\n", f); fclose(f); } }
      if (a[2] == 'b') { FILE *f = fopen(p, "wb"); if (f) { for (int k = 0; k < 100; k++) fputc('x', f); fclose(f); } }
      if (a[2] == 'l') { snprintf(q, sizeof q, "%s/real.txt", t); FILE *f = fopen(q, "wb"); if (f) { fputs("x\n", f); fclose(f); } symlink(q, p); }
      if (a[2] == 'd') { mkdir(p, 0700); }
      printf("collect %c\n", a[2]);
    } else if (a[0] == 'x') {
      pid_t pid = fork();
      if (pid == 0) { execl("/usr/bin/true", "true", (char *)0); _exit(127); }
      int st = 0;
      if (pid > 0) waitpid(pid, &st, 0);
      printf("exec %s\n", (pid > 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0) ? "ALLOWED" : "denied");
    }
  }
  return 0;
}
"#;

    fn build_probe(dir: &Path) -> PathBuf {
        let src = dir.join("probe.c");
        std::fs::write(
            &src,
            format!("#include <sys/wait.h>\n#include <sys/stat.h>\n{PROBE}"),
        )
        .expect("probe source");
        let bin = dir.join("probe");
        let status = Command::new("cc")
            .arg("-o")
            .arg(&bin)
            .arg(&src)
            .status()
            .expect("cc runs");
        assert!(status.success(), "probe compiles");
        bin.canonicalize().expect("canonical probe")
    }

    fn runner(root: &Path) -> Runner {
        Runner {
            cwd: root.to_path_buf(),
            work: crate::exec::work_dir().expect("work folder"),
            root: root.to_path_buf(),
            allowlist: Vec::new(),
            timeout: Duration::from_secs(30),
            max_output: DEFAULT_MAX_OUTPUT,
            tool_profile: None,
            tool_tmpdir: None,
        }
    }

    /// Regression for the M3 hole R1 closes: a built binary could read the
    /// build dir's `drv_c.out` (inside the target root) and replay it. Under
    /// the run profile it cannot — while its listed input, its own temp dir
    /// and nothing else stay usable. Every denial is paired with the same
    /// action succeeding unconfined, so the test can never pass vacuously.
    #[test]
    fn a_built_binary_cannot_read_the_target_root() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = TempDir::new("confine");
        let root = tmp.path();
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(&build).expect("build dir");
        let secret = build.join("drv_c.out");
        std::fs::write(&secret, "pinned C output\n").expect("drv_c.out");
        let config = root.join("harness.toml");
        std::fs::write(&config, "schema_version = 1\n").expect("harness.toml");
        let sample = build.join("sample_text.txt");
        std::fs::write(&sample, "sample\n").expect("sample");
        let stray = build.join("stray.out");
        let bin = build_probe(&build);

        let args_owned = [
            format!("r:{}", secret.display()),
            format!("r:{}", config.display()),
            format!("r:{}", sample.display()),
            format!("w:{}", stray.display()),
            "t".to_string(),
            "x".to_string(),
        ];
        let args: Vec<&str> = args_owned.iter().map(String::as_str).collect();

        // Unconfined, everything works (so the denials below are real).
        let r = runner(root);
        let open = r
            .built_in(&bin, &args, None, &[], &r.cwd)
            .expect("not interrupted")
            .expect("unconfined probe runs");
        let open = String::from_utf8_lossy(&open.stdout);
        assert!(
            open.starts_with("read ALLOWED\nread ALLOWED\nread ALLOWED\nwrite ALLOWED\n"),
            "{open}"
        );
        assert!(open.ends_with("exec ALLOWED\n"), "{open}");
        std::fs::remove_file(&stray).expect("stray created unconfined");

        let host = HostDirs::from_env().expect("HOME set");
        let confined = Confinement {
            runner: &r,
            host: Some(&host),
            target_root: root,
        };
        let (_, out) = confined
            .run_raw(&bin, &args, std::slice::from_ref(&sample))
            .expect("confinement set up")
            .expect("confined probe runs");
        let out = String::from_utf8_lossy(&out.stdout).into_owned();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 6, "{out}");
        assert_eq!(lines[0], "read denied", "drv_c.out must be unreadable");
        assert_eq!(
            lines[1], "read denied",
            "the target root must be unreadable"
        );
        assert_eq!(lines[2], "read ALLOWED", "a listed input stays readable");
        assert_eq!(lines[3], "write denied");
        assert!(!stray.exists(), "a confined run wrote into the build dir");
        assert_eq!(lines[5], "exec denied");

        // TMPDIR is a fresh dir of this run, writable during it, gone after.
        let tmp_line: Vec<&str> = lines[4].split(' ').collect();
        assert_eq!(tmp_line.len(), 3, "{out}");
        assert_eq!(tmp_line[2], "writable", "{out}");
        let run_tmp = PathBuf::from(tmp_line[1]);
        assert!(
            run_tmp
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("ruharness-run-")),
            "{out}"
        );
        assert!(!run_tmp.exists(), "the run temp dir must be removed");

        // Two runs never share a temp dir.
        let (_, again) = confined
            .run_raw(&bin, &["t"], &[])
            .expect("confinement set up")
            .expect("second run");
        let again = String::from_utf8_lossy(&again.stdout).into_owned();
        assert!(!again.contains(tmp_line[1]), "{again} vs {out}");
    }

    /// Without a sandbox the fresh TMPDIR is still applied (and removed).
    #[test]
    fn the_fresh_tmpdir_applies_without_a_sandbox_too() {
        let tmp = TempDir::new("confine-nosbx");
        let bin = build_probe(tmp.path());
        let r = runner(tmp.path());
        let confined = Confinement {
            runner: &r,
            host: None,
            target_root: tmp.path(),
        };
        let (tmp_dir, out) = confined
            .run_raw(&bin, &["t"], &[])
            .expect("confinement set up")
            .expect("runs");
        let out = String::from_utf8_lossy(&out.stdout).into_owned();
        let fields: Vec<&str> = out.trim().split(' ').collect();
        assert_eq!(fields.len(), 3, "{out}");
        assert_eq!(fields[2], "writable", "{out}");
        assert_eq!(Path::new(fields[1]), tmp_dir, "{out}");
        assert!(!Path::new(fields[1]).exists(), "{out}");
    }

    /// Two runs of the same binary print their (different) temp dirs; what
    /// the oracle compares is identical (review finding: a unit reporting a
    /// temp file path on stderr would otherwise be a false stderr diff).
    #[test]
    fn the_run_tmpdir_is_replaced_in_compared_output() {
        let tmp = TempDir::new("confine-token");
        let bin = build_probe(tmp.path());
        let r = runner(tmp.path());
        let confined = Confinement {
            runner: &r,
            host: None,
            target_root: tmp.path(),
        };
        let one = confined
            .run(&bin, &["t"], &[])
            .expect("set up")
            .expect("runs");
        let two = confined
            .run(&bin, &["t"], &[])
            .expect("set up")
            .expect("runs");
        assert_eq!(one, two);
        assert_eq!(one.stdout, b"tmp $TMPDIR writable\n");
    }

    /// M4 review carry-forward: a confinement that cannot be SET UP (here:
    /// a profile that cannot be rendered) is a harness error — before, it
    /// was a failed check whose text reached the model as repair evidence.
    #[test]
    fn a_confinement_that_cannot_be_set_up_is_a_harness_error() {
        let tmp = TempDir::new("confine-setup");
        let r = runner(tmp.path());
        let host = HostDirs::from_env().expect("HOME set");
        let confined = Confinement {
            runner: &r,
            host: Some(&host),
            target_root: tmp.path(),
        };
        let err = confined
            .run(Path::new("relative/bin"), &[], &[])
            .expect_err("the profile cannot be rendered");
        assert!(err.to_string().contains("must be absolute"), "{err}");
    }

    /// Design B §B.5: a run gets the harness's `RUHARNESS_*` variables, and
    /// one file it leaves in its temp dir is read back strictly — a regular
    /// file within the cap only; a symlink, a directory or an oversized file
    /// is `Invalid`, an absent one `Missing` — before the dir is removed.
    #[test]
    fn a_run_gets_its_variables_and_its_file_is_collected_strictly() {
        let tmp = TempDir::new("confine-extras");
        let bin = build_probe(tmp.path());
        let r = runner(tmp.path());
        let host = HostDirs::from_env().expect("HOME set");
        let sandboxed = sandbox::sandbox_mode() == "sandbox-exec";
        let confined = Confinement {
            runner: &r,
            host: sandboxed.then_some(&host),
            target_root: tmp.path(),
        };
        let value = std::ffi::OsStr::new("probe-value");
        let env = [("RUHARNESS_PROBE", value)];
        let cases: [(&str, Collected); 5] = [
            ("c:f", Collected::Bytes(b"hello\n".to_vec())),
            ("c:n", Collected::Missing),
            ("c:b", Collected::Invalid),
            ("c:l", Collected::Invalid),
            ("c:d", Collected::Invalid),
        ];
        for (arg, want) in cases {
            let (run, got) = confined
                .run_with(
                    &bin,
                    &["e", arg],
                    &[],
                    &Extras {
                        env: &env,
                        collect: Some(("out.txt", 64)),
                    },
                )
                .expect("set up");
            let out = run.expect("runs");
            assert!(
                String::from_utf8_lossy(&out.stdout).starts_with("env probe-value\n"),
                "{arg}"
            );
            assert_eq!(got, Some(want), "{arg}");
        }
        // Nothing is collected unless asked, and the harness may not pass
        // anything but RUHARNESS_* variables.
        let (_, none) = confined
            .run_with(&bin, &["c:f"], &[], &Extras::default())
            .expect("set up");
        assert_eq!(none, None);
        for bad in ["TMPDIR", "PATH", "HOME", "DYLD_INSERT_LIBRARIES"] {
            let env = [(bad, value)];
            let err = confined
                .run_with(
                    &bin,
                    &["e"],
                    &[],
                    &Extras {
                        env: &env,
                        collect: None,
                    },
                )
                .expect_err("refused");
            assert!(err.to_string().contains("RUHARNESS_"), "{err}");
        }
    }

    /// A test program's run starts in its own empty folder inside its temp
    /// dir — not the project folder, not the folder of any other run — and
    /// what it leaves there is looked at; its stdout names the folder as
    /// `$TMPDIR/run`, the same on every run.
    #[test]
    fn a_test_program_starts_in_its_own_empty_folder() {
        const FOLDER_PROBE: &str = r#"
#include <dirent.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
int main(void) {
  char cwd[4096];
  printf("cwd %s\n", getcwd(cwd, sizeof cwd) ? cwd : "?");
  int n = 0;
  DIR *d = opendir(".");
  struct dirent *e;
  while (d && (e = readdir(d))) if (strcmp(e->d_name, ".") && strcmp(e->d_name, "..")) n++;
  if (d) closedir(d);
  printf("entries %d\n", n);
  FILE *f = fopen("mark", "wb");
  if (f) { fputs("left\n", f); fclose(f); }
  return 0;
}
"#;
        let tmp = TempDir::new("confine-folder");
        let root = tmp.path().canonicalize().expect("root");
        // Something in the project folder the run must not see.
        std::fs::write(root.join("project-file"), "x").expect("project file");
        let src = root.join("folder.c");
        std::fs::write(&src, FOLDER_PROBE).expect("source");
        let bin = root.join("folder");
        let status = Command::new("cc")
            .arg("-o")
            .arg(&bin)
            .arg(&src)
            .status()
            .expect("cc runs");
        assert!(status.success());
        let r = runner(&root);
        assert_eq!(r.cwd, root, "the runner's own folder is the project");
        let host = (sandbox::sandbox_mode() == "sandbox-exec")
            .then(|| HostDirs::from_env().expect("host dirs"));
        let c = Confinement {
            runner: &r,
            host: host.as_ref(),
            target_root: &root,
        };
        let first = c.run_driver(&bin).expect("set up").expect("runs");
        let second = c.run_driver(&bin).expect("set up").expect("runs");
        assert_eq!(
            text(&first.out.stdout),
            "cwd $TMPDIR/run\nentries 0\n",
            "an empty folder of its own, not the project"
        );
        assert_eq!(
            first.out, second.out,
            "the second run sees no file of the first"
        );
        let names = |left: &Left| match left {
            Left::Entries(e) => e.iter().map(|e| text(&e.path)).collect::<Vec<_>>(),
            Left::TooMuch => vec!["too much".into()],
        };
        assert_eq!(names(&first.left), ["mark"]);
        assert!(first.left.same_but_time(&second.left));
        assert!(
            !root.join("mark").exists(),
            "nothing written in the project"
        );
        // The plain run keeps the runner's folder (whole programs), which in a
        // confinement it can neither list nor write.
        let plain = c.run(&bin, &[], &[]).expect("set up");
        if host.is_none() {
            let out = text(&plain.expect("runs").stdout);
            assert!(out.contains(&format!("cwd {}\n", root.display())), "{out}");
            std::fs::remove_file(root.join("mark")).expect("written unsandboxed");
        } else {
            let out = text(&plain.expect("runs").stdout);
            assert!(out.ends_with("\nentries 0\n"), "{out}");
            assert!(!root.join("mark").exists(), "written in the project");
        }
    }

    #[test]
    fn replace_bytes_rules() {
        assert_eq!(replace_bytes(b"a/t/b/t", b"/t", b"$T"), b"a$T/b$T");
        assert_eq!(replace_bytes(b"aaa", b"aa", b"x"), b"xa");
        assert_eq!(replace_bytes(b"abc", b"", b"x"), b"abc");
        assert_eq!(replace_bytes(b"", b"a", b"x"), b"");
    }

    /// What a scenario run sees and prints: argv[0], its cwd, its input's
    /// size and time, a literal token, and — on request — a fork, a signal to
    /// its parent, an abort, a sleep, a late write by a forked child.
    const SCENARIO_PROBE: &str = r#"
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
int main(int argc, char **argv) {
  char cwd[4096];
  printf("argv0 %s\n", argv[0]);
  printf("cwd %s\n", getcwd(cwd, sizeof cwd) ? cwd : "?");
  printf("token $TMPDIR $PROGDIR\n");
  for (int i = 1; i < argc; i++) {
    const char *a = argv[i];
    if (strncmp(a, "in:", 3) == 0) {
      struct stat st;
      if (stat(a + 3, &st) == 0) printf("input %lld bytes mtime %lld\n", (long long)st.st_size, (long long)st.st_mtime);
      else printf("input missing\n");
    } else if (strcmp(a, "fork") == 0) {
      pid_t p = fork();
      if (p == 0) _exit(0);
      printf("fork %s\n", p > 0 ? "ALLOWED" : "denied");
    } else if (strcmp(a, "signal") == 0) {
      printf("signal %s\n", kill(getppid(), SIGCONT) == 0 ? "ALLOWED" : "denied");
    } else if (strcmp(a, "abort") == 0) {
      fflush(stdout);
      abort();
    } else if (strcmp(a, "sleep") == 0) {
      sleep(30);
    } else if (strncmp(a, "late:", 5) == 0) {
      if (fork() == 0) { sleep(2); FILE *f = fopen(a + 5, "wb"); if (f) fclose(f); _exit(0); }
    } else if (strncmp(a, "exit:", 5) == 0) {
      fflush(stdout);
      return atoi(a + 5);
    }
  }
  fprintf(stderr, "done\n");
  return 0;
}
"#;

    /// The probe compiled at `<dir>/f/zopfli`, the one path every run of a
    /// scenario uses.
    fn build_scenario_probe(dir: &Path) -> PathBuf {
        let src = dir.join("sprobe.c");
        std::fs::write(&src, SCENARIO_PROBE).expect("probe source");
        let f = dir.join("f");
        std::fs::create_dir_all(&f).expect("f/");
        let bin = f.join("zopfli");
        let status = Command::new("cc")
            .arg("-o")
            .arg(&bin)
            .arg(&src)
            .status()
            .expect("cc runs");
        assert!(status.success(), "probe compiles");
        bin.canonicalize().expect("canonical probe")
    }

    fn scenario_confinement<'a>(
        runner: &'a Runner,
        host: Option<&'a HostDirs>,
        root: &'a Path,
    ) -> Confinement<'a> {
        Confinement {
            runner,
            host,
            target_root: root,
        }
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// Review O9: every run's temp dir has the same length, across a
    /// counter's digit boundary too.
    #[test]
    fn run_dirs_have_one_length() {
        RUN_COUNTER.store(9, Ordering::SeqCst);
        let a = RunTmp::create().expect("a");
        let b = RunTmp::create().expect("b");
        assert_eq!(
            a.path().as_os_str().len(),
            b.path().as_os_str().len(),
            "{} {}",
            a.path().display(),
            b.path().display()
        );
    }

    #[test]
    fn a_shown_offset_undoes_the_escape_and_keeps_the_tokens() {
        // The program printed "a$b<temp dir>c<program dir>".
        let s = b"a$$b$TMPDIRc$PROGDIR";
        assert_eq!(shown_offset(s, 0), 0);
        assert_eq!(shown_offset(s, 1), 1);
        assert_eq!(shown_offset(s, 2), 1, "a cut `$$` is not reached");
        assert_eq!(shown_offset(s, 3), 2);
        assert_eq!(shown_offset(s, 4), 3);
        assert_eq!(shown_offset(s, 10), 3, "a cut token is not reached");
        assert_eq!(shown_offset(s, 11), 10);
        assert_eq!(shown_offset(s, 12), 11);
        assert_eq!(shown_len(s), 19, "\"a$b$TMPDIRc$PROGDIR\"");
        assert_eq!(shown_offset(s, 999), 19, "clamped");
        assert_eq!(shown_len(b"$$TMPDIR"), 7, "a printed \"$TMPDIR\"");
        assert_eq!(shown_len(b"$$$TMPDIR"), 8, "a `$`, then the temp dir");
        assert_eq!(shown_len(b"plain"), 5);
    }

    #[test]
    fn two_runs_are_the_same_on_their_end_and_streams() {
        let run = ScenarioRun {
            end: ScenarioEnd::Exited(0),
            stdout: b"out".to_vec(),
            stderr: b"err".to_vec(),
            collected: None,
            before: Left::empty(),
            after: Left::empty(),
            beside: Vec::new(),
        };
        let mut collected = run.clone();
        collected.collected = Some(Collected::Missing);
        assert!(
            run.same_result(&collected),
            "what the notes file holds is not its result"
        );
        let mut other = run.clone();
        other.stdout.push(b'x');
        assert!(!run.same_result(&other));
        let mut ended = run.clone();
        ended.end = ScenarioEnd::Exited(1);
        assert!(!run.same_result(&ended));
        // The files it left are (their times aside).
        let file = |secs: u64| crate::left::Entry {
            path: b"out".to_vec(),
            kind: crate::left::Kind::File,
            mode: 0o644,
            size: 1,
            content: Some("blake3:x".into()),
            target: None,
            mtime: Some(std::time::UNIX_EPOCH + Duration::from_secs(secs)),
        };
        let mut wrote = run.clone();
        wrote.after = Left::Entries(vec![file(1)]);
        assert!(!run.same_result(&wrote));
        let mut later = wrote.clone();
        later.after = Left::Entries(vec![file(2)]);
        assert!(wrote.same_result(&later), "a time is not the result");
        let mut too_much = run.clone();
        too_much.after = Left::TooMuch;
        assert!(!run.same_result(&too_much));
    }

    /// An input the program finds in its folder.
    fn in_folder<'a>(name: &'a str, bytes: &'a [u8]) -> Option<RunInput<'a>> {
        Some(RunInput {
            name,
            bytes,
            stdin: None,
        })
    }

    /// A scenario's run looks at its folder before and after; with
    /// `stdout = "file"` its stdout is a regular file (outside that folder),
    /// read back and rewritten as a pipe's, past the cap too much output.
    #[test]
    fn a_scenario_run_sees_its_files_and_may_print_to_a_file() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new("scenario-files");
        let root = tmp.path().canonicalize().expect("root");
        let f = root.join("f");
        std::fs::create_dir_all(&f).expect("f/");
        let bin = f.join("tool");
        std::fs::write(
            &bin,
            "#!/bin/sh\nif test -f /dev/fd/1; then echo file; else echo pipe; fi\n\
             pwd\nls -a\n\
             if [ \"$1\" = write ]; then printf made > out.txt; fi\n\
             if [ \"$1\" = big ]; then head -c 5000 /dev/zero; fi\n",
        )
        .expect("script");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let mut r = runner(&root);
        r.max_output = 4096;
        // Unsandboxed: the shell's own exec is denied under the profile.
        let c = scenario_confinement(&r, None, &root);
        let input = in_folder("in.txt", b"abc");
        let piped = c
            .run_scenario(&bin, &["write"], input, None, Stdout::Pipe, &[])
            .expect("runs");
        assert_eq!(piped.end, ScenarioEnd::Exited(0));
        let out = text(&piped.stdout);
        assert!(out.starts_with("pipe\n$TMPDIR/run\n"), "{out}");
        assert!(!out.contains(".ruharness-stdout"), "{out}");
        let names = |left: &Left| match left {
            Left::Entries(e) => e.iter().map(|e| text(&e.path)).collect::<Vec<_>>(),
            Left::TooMuch => vec!["too much".into()],
        };
        assert_eq!(names(&piped.before), ["in.txt"]);
        assert_eq!(names(&piped.after), ["in.txt", "out.txt"]);
        let filed = c
            .run_scenario(&bin, &["write"], input, None, Stdout::File, &[])
            .expect("runs");
        assert_eq!(filed.end, ScenarioEnd::Exited(0));
        let out = text(&filed.stdout);
        assert!(out.starts_with("file\n$TMPDIR/run\n"), "{out}");
        assert_eq!(
            out.lines().skip(2).collect::<Vec<_>>(),
            [".", "..", "in.txt"],
            "the stdout file is not in the program's folder"
        );
        assert!(piped.same_result(&piped.clone()));
        assert!(!piped.same_result(&filed));
        let big = c
            .run_scenario(&bin, &["big"], None, None, Stdout::File, &[])
            .expect("runs");
        assert_eq!(big.end, ScenarioEnd::Overflow);
        assert!(big.stdout.is_empty());
    }

    /// Live (macOS, sandboxed): a program that puts a link in the place of its
    /// folder, or of the temporary folder above it, does not have the harness
    /// read what lies behind, which it may not read itself. The link is what it
    /// left, and a run that left its folder as it was differs from it.
    #[test]
    fn a_link_in_the_place_of_a_run_s_folder_is_not_followed() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = TempDir::new("scenario-link");
        let root = tmp.path().canonicalize().expect("root");
        // The folder the links lead to: this test's own, with a file in it that
        // no run may read.
        let elsewhere = root.join("elsewhere");
        let closed = elsewhere.join(SCENARIO_CWD).join("closed.txt");
        std::fs::create_dir_all(elsewhere.join(SCENARIO_CWD)).expect("elsewhere");
        std::fs::write(&closed, "closed\n").expect("closed");
        // Beside it, what the harness reads back after a run, by its own names.
        const GUARD: &str = crate::boundary::OUT_FILE;
        for name in [GUARD, NOTES_FILE] {
            std::fs::write(elsewhere.join(name), "not this run's\n").expect("record");
        }
        let src = root.join("moves.c");
        std::fs::write(
            &src,
            "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\
             #include <unistd.h>\n\
             int main(int argc, char **argv) {\n\
             char own[4096], to[4096];\n\
             const char *tmp = getenv(\"TMPDIR\"), *dir = getenv(\"RUHARNESS_ELSEWHERE\");\n\
             if (argc > 2) dir = argv[2];\n\
             if (dir == NULL || getcwd(own, sizeof own) == NULL) { puts(\"stays\"); return 0; }\n\
             int above = argc > 1 ? strcmp(argv[1], \"above\") == 0\n\
             : getenv(\"RUHARNESS_ABOVE\") != NULL;\n\
             snprintf(to, sizeof to, \"%s/.ruharness-notes\", tmp);\n\
             if (above) unlink(to);\n\
             snprintf(to, sizeof to, above ? \"%s\" : \"%s/run\", dir);\n\
             if (rmdir(own) || (above && rmdir(tmp)) || symlink(to, above ? tmp : own)) {\n\
             perror(\"moves\"); return 1; }\n\
             strcat(own, \"/closed.txt\");\n\
             printf(\"moved; behind it: %s\\n\", fopen(own, \"rb\") ? \"read\" : \"not read\");\n\
             return 0; }\n",
        )
        .expect("source");
        let bin = root.join("moves");
        let cc = Command::new("cc").arg("-o").args([&bin, &src]).status();
        assert!(cc.expect("cc runs").success());
        let host = HostDirs::from_env().expect("host");
        let r = runner(&root);
        let c = scenario_confinement(&r, Some(&host), &root);
        let dir = elsewhere.to_str().expect("utf-8");
        let run = |args: &[&str]| {
            let ran = c.run_scenario(&bin, args, None, None, Stdout::Pipe, &[]);
            let ran = ran.expect("set up");
            assert_eq!(ran.end, ScenarioEnd::Exited(0), "{}", text(&ran.stderr));
            (text(&ran.stdout), ran.after)
        };
        let (said, stays) = run(&[]);
        assert_eq!((said.as_str(), &stays), ("stays\n", &Left::empty()));
        // What a look at a link to `to` holds, the time aside.
        let link = |left: &Left, path: &[u8], to: &Path| {
            let Left::Entries(e) = left else {
                panic!("too much")
            };
            assert_eq!(e.len(), 1, "{e:?}");
            assert_eq!((e[0].path.as_slice(), &e[0].content), (path, &None));
            let to = to.as_os_str().as_encoded_bytes();
            assert_eq!(e[0].target.as_deref(), Some(to));
        };
        for (which, path, to) in [
            ("own", &b""[..], elsewhere.join(SCENARIO_CWD)),
            ("above", b"..", elsewhere.clone()),
        ] {
            let (said, moved) = run(&[which, dir]);
            assert_eq!(said, "moved; behind it: not read\n", "{which}");
            link(&moved, path, &to);
            assert_eq!(
                crate::left::differences(&stays, &stays, &moved),
                ["files left differ (0 vs 1)"],
                "{which}"
            );
            // What is told of it is no name and no path of what lies behind; and
            // the run's folder, removed at its end, was the link and no more.
            assert_eq!(std::fs::read(&closed).expect("still there"), b"closed\n");
        }
        // A piece's test program is looked at in the same way.
        let extras = Extras {
            env: &[("RUHARNESS_ELSEWHERE", elsewhere.as_os_str())],
            collect: None,
        };
        let (moved, _) = c.run_driver_with(&bin, &[], &extras).expect("set up");
        link(
            &moved.expect("runs").left,
            b"",
            &elsewhere.join(SCENARIO_CWD),
        );
        let stays = c.run_driver(&bin).expect("set up").expect("runs").left;
        assert_eq!(stays, Left::empty());
        assert_eq!(std::fs::read(&closed).expect("still there"), b"closed\n");
        // Nor is a run's record read behind such a link, though a file of that
        // very name is there: the run left none.
        let notes = NotesFile {
            len: 64,
            read: true,
        };
        let run = |args: &[&str]| {
            let ran = c.run_scenario(&bin, args, None, Some(notes), Stdout::Pipe, &[]);
            ran.expect("set up")
        };
        assert_eq!(run(&[]).collected, Some(Collected::Bytes(vec![0; 64])));
        let moved = run(&["above", dir]);
        assert_eq!(moved.end, ScenarioEnd::Exited(0), "{}", text(&moved.stderr));
        assert_eq!(moved.collected, Some(Collected::Missing));
        let extras = Extras {
            env: &[
                ("RUHARNESS_ELSEWHERE", elsewhere.as_os_str()),
                ("RUHARNESS_ABOVE", std::ffi::OsStr::new("1")),
            ],
            collect: Some((GUARD, 64)),
        };
        let (moved, record) = c.run_driver_with(&bin, &[], &extras).expect("set up");
        link(&moved.expect("runs").left, b"..", &elsewhere);
        assert_eq!(record, Some(Collected::Missing));
        for name in [GUARD, NOTES_FILE] {
            let there = std::fs::read(elsewhere.join(name)).expect("still there");
            assert_eq!(there, b"not this run's\n");
        }
    }

    /// Live (macOS, sandboxed): a program that leaves a file and then shuts its
    /// folder, or the temporary folder above it, does not pass for one that left
    /// nothing.
    #[test]
    fn a_run_that_shuts_its_folder_does_not_hide_what_it_left() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = TempDir::new("scenario-shut");
        let root = tmp.path().canonicalize().expect("root");
        let src = root.join("shuts.c");
        std::fs::write(
            &src,
            "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\
             #include <sys/stat.h>\n\
             int main(int argc, char **argv) {\n\
             if (argc < 2) return 0;\n\
             FILE *f = fopen(\"left.txt\", \"w\");\n\
             if (f == NULL || fputs(\"left\", f) < 0 || fclose(f)) return 1;\n\
             if (strcmp(argv[1], \"open\") == 0) return 0;\n\
             const char *which = strcmp(argv[1], \"own\") ? getenv(\"TMPDIR\") : \".\";\n\
             return chmod(which, 0) == 0 ? 0 : 2; }\n",
        )
        .expect("source");
        let bin = root.join("shuts");
        let cc = Command::new("cc").arg("-o").args([&bin, &src]).status();
        assert!(cc.expect("cc runs").success());
        let host = HostDirs::from_env().expect("host");
        let r = runner(&root);
        let c = scenario_confinement(&r, Some(&host), &root);
        let run = |args: &[&str]| {
            let ran = c.run_scenario(&bin, args, None, None, Stdout::Pipe, &[]);
            let ran = ran.expect("set up");
            assert_eq!(ran.end, ScenarioEnd::Exited(0), "{}", text(&ran.stderr));
            let Left::Entries(e) = &ran.after else {
                panic!("too much")
            };
            let e: Vec<_> = e.iter().map(|e| (text(&e.path), e.mode)).collect();
            (e, ran.after)
        };
        let (_, nothing) = run(&[]);
        assert_eq!(nothing, Left::empty());
        assert_eq!(run(&["open"]).0[0].0, "left.txt");
        for (which, path) in [("own", ""), ("above", "..")] {
            let (e, shut) = run(&[which]);
            assert_eq!(e, [(path.to_string(), 0)], "{which}");
            assert_eq!(
                crate::left::differences(&nothing, &nothing, &shut),
                ["files left differ (0 vs 1)"],
                "{which}"
            );
        }
    }

    /// The files of a scenario stand in its folder with their names and bytes
    /// and the time an input has, with an input there, on standard input, or
    /// with none; two of one name are no run at all.
    #[test]
    fn a_scenario_run_starts_with_the_files_beside_its_input() {
        use harness_core::features::{Input, Sample};
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new("scenario-beside");
        let root = tmp.path().canonicalize().expect("root");
        let f = root.join("f");
        std::fs::create_dir_all(&f).expect("f/");
        let bin = f.join("tool");
        std::fs::write(
            &bin,
            "#!/bin/sh\nls -A\ncat x.dict\nif [ in.txt -nt x.dict ]; then echo newer; fi\n\
             if [ \"$1\" = write ]; then printf made > x.dict; fi\n",
        )
        .expect("script");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let r = runner(&root);
        let c = scenario_confinement(&r, None, &root);
        let files = [
            Beside::new(Input::Sample(Sample::Empty)),
            Beside::of(Input::File("d/x.dict".into()), &Ok(b"words\n".to_vec())),
        ];
        let given = |input| Given {
            input,
            files: &files,
        };
        let run = |args: &[&str], given: Given<'_>| {
            c.run_scenario(&bin, args, given, None, Stdout::Pipe, &[])
        };
        let folder = run(&[], given(in_folder("in.txt", b"abc"))).expect("runs");
        assert_eq!(
            text(&folder.stdout),
            "in.txt\nsample_empty\nx.dict\nwords\n"
        );
        let entries = |left: &Left| match left {
            Left::Entries(e) => e.clone(),
            Left::TooMuch => panic!("too much"),
        };
        let before = entries(&folder.before);
        assert_eq!(before.len(), 3);
        assert!(before.iter().all(|e| e.mtime == before[0].mtime));
        assert_eq!(before[0].mtime, Some(std::time::UNIX_EPOCH));
        assert_eq!(folder.after, folder.before);
        assert_eq!(folder.beside, ["sample_empty", "x.dict"]);
        for input in [
            None,
            on_stdin(b"abc", Stdin::File),
            on_stdin(b"abc", Stdin::Pipe),
        ] {
            let ran = run(&[], given(input)).expect("runs");
            assert_eq!(text(&ran.stdout), "sample_empty\nx.dict\nwords\n");
        }
        // The next run finds them as they were, whatever this one did.
        let wrote = run(&["write"], given(None)).expect("runs");
        assert_ne!(wrote.after, wrote.before);
        let [told] = wrote.told([&wrote.after]);
        assert_eq!(entries(&told).len(), 1);
        assert_eq!(run(&[], given(None)).expect("runs").before, wrote.before);
        let taken = run(&[], given(in_folder("x.dict", b"abc")));
        assert!(taken.is_err(), "{taken:?}");
    }

    /// A file beside an input that one run puts something else in the place
    /// of, or gives other permissions, is told of; the input, which no run
    /// touched, is not counted.
    #[test]
    fn what_a_run_makes_of_a_file_beside_its_input_is_told() {
        use harness_core::features::Input;
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new("scenario-beside-told");
        let root = tmp.path().canonicalize().expect("root");
        let f = root.join("f");
        std::fs::create_dir_all(&f).expect("f/");
        let bin = f.join("tool");
        std::fs::write(
            &bin,
            "#!/bin/sh\ncase \"$1\" in\n\
             folder) rm x.dict; mkdir x.dict;;\n\
             full) rm x.dict; mkdir x.dict; echo a > x.dict/a;;\n\
             link) rm x.dict; ln -s in.txt x.dict;;\n\
             mode) chmod 600 x.dict;;\nesac\n",
        )
        .expect("script");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let r = runner(&root);
        let c = scenario_confinement(&r, None, &root);
        let files = [Beside::of(
            Input::File("d/x.dict".into()),
            &Ok(b"words\n".to_vec()),
        )];
        let run = |arg: &str| {
            let given = Given {
                input: in_folder("in.txt", b"abc"),
                files: &files,
            };
            c.run_scenario(&bin, &[arg], given, None, Stdout::Pipe, &[])
                .expect("runs")
        };
        let plain = run("nothing");
        let mode = |run: &ScenarioRun| match &run.before {
            Left::Entries(e) => e[1].mode,
            Left::TooMuch => panic!("too much"),
        };
        let was = mode(&plain);
        assert_ne!(was, 0o600);
        for (does, words) in [
            ("nothing", String::new()),
            ("folder", "file 1 of 1 differs: kind".into()),
            ("full", "files left differ (1 vs 2)".into()),
            ("link", "file 1 of 1 differs: kind".into()),
            (
                "mode",
                format!("file 1 of 1 differs: permissions ({was:o} vs 600)"),
            ),
        ] {
            let other = run(does);
            // As two programs on one input are compared, and as the judge
            // holds the Rust to two runs of the C.
            let [one, two] = plain.told([&plain.after, &other.after]);
            assert_eq!(
                crate::left::two_run_differences(&one, &two).join("; "),
                words,
                "{does}"
            );
            let [c1, c2, rust] = plain.told([&plain.after, &plain.after, &other.after]);
            let judged = crate::left::differences(&c1, &c2, &rust).join("; ");
            assert!(judged.starts_with(&words), "{does}: {judged}");
            assert_eq!(judged.is_empty(), words.is_empty(), "{does}: {judged}");
        }
    }

    #[test]
    fn a_scenario_prints_the_same_bytes_wherever_it_runs() {
        let tmp = TempDir::new("scenario-same");
        let root = tmp.path().canonicalize().expect("root");
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(&build).expect("build dir");
        let bin = build_scenario_probe(&build);
        let r = runner(&root);
        let host = (sandbox::sandbox_mode() == "sandbox-exec")
            .then(|| HostDirs::from_env().expect("host dirs"));
        let c = scenario_confinement(&r, host.as_ref(), &root);
        let input = in_folder("sample_text.txt", b"twelve bytes");
        let first = c
            .run_scenario(
                &bin,
                &["in:sample_text.txt"],
                input,
                None,
                Stdout::Pipe,
                &[],
            )
            .expect("runs");
        let second = c
            .run_scenario(
                &bin,
                &["in:sample_text.txt"],
                input,
                None,
                Stdout::Pipe,
                &[],
            )
            .expect("runs");
        assert_eq!(first.end, ScenarioEnd::Exited(0));
        assert!(
            first.same_result(&second),
            "two runs, two temp dirs, the same bytes"
        );
        assert_eq!(shown_len(&first.stderr), 5);
        let out = text(&first.stdout);
        assert!(out.contains("argv0 $PROGDIR/zopfli\n"), "{out}");
        assert!(out.contains("cwd $TMPDIR/run\n"), "{out}");
        assert!(out.contains("input 12 bytes mtime 0\n"), "{out}");
        assert!(
            out.contains("token $$TMPDIR $$PROGDIR\n"),
            "a literal token cannot pass for a real path: {out}"
        );
        assert_eq!(text(&first.stderr), "done\n");
    }

    #[test]
    fn a_scenario_run_ends_as_data() {
        let tmp = TempDir::new("scenario-ends");
        let root = tmp.path().canonicalize().expect("root");
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(&build).expect("build dir");
        let bin = build_scenario_probe(&build);
        let host = (sandbox::sandbox_mode() == "sandbox-exec")
            .then(|| HostDirs::from_env().expect("host dirs"));
        // The first sandboxed exec of a freshly built binary can take
        // seconds under load: warm it with the default timeout, and keep the
        // 2 s runner for the run that must time out (check 7: this test's
        // flake).
        let patient = runner(&root);
        let warm = scenario_confinement(&patient, host.as_ref(), &root);
        let first = warm
            .run_scenario(&bin, &["exit:3"], None, None, Stdout::Pipe, &[])
            .expect("runs");
        assert_eq!(first.end, ScenarioEnd::Exited(3));
        let mut r = runner(&root);
        r.timeout = Duration::from_secs(2);
        let c = scenario_confinement(&r, host.as_ref(), &root);
        let exit3 = c
            .run_scenario(&bin, &["exit:3"], None, None, Stdout::Pipe, &[])
            .expect("runs");
        assert_eq!(exit3.end, ScenarioEnd::Exited(3));
        // sandbox-exec's own codes, from the program: its exit, not a
        // refused exec — only sandbox-exec's words make that (§4.1 step 6).
        for code in [65, 71] {
            let run = c
                .run_scenario(
                    &bin,
                    &[&format!("exit:{code}")],
                    None,
                    None,
                    Stdout::Pipe,
                    &[],
                )
                .expect("runs");
            assert_eq!(run.end, ScenarioEnd::Exited(code));
        }
        assert!(
            text(&exit3.stdout).contains("argv0"),
            "streams kept on a non-zero exit"
        );
        let aborted = c
            .run_scenario(&bin, &["abort"], None, None, Stdout::Pipe, &[])
            .expect("runs");
        assert_eq!(
            aborted.end,
            ScenarioEnd::Signaled(6),
            "abort works under the profile"
        );
        assert!(text(&aborted.stdout).contains("argv0"));
        let slow = c
            .run_scenario(&bin, &["sleep"], None, None, Stdout::Pipe, &[])
            .expect("runs");
        assert_eq!(slow.end, ScenarioEnd::TimedOut);
        assert!(slow.stdout.is_empty());
        let missing = build.join("f/missing");
        let gone = c
            .run_scenario(&missing, &[], None, None, Stdout::Pipe, &[])
            .expect("data");
        assert_eq!(gone.end, ScenarioEnd::ExecFailed);
    }

    #[test]
    fn a_denied_exec_under_the_sandbox_is_exec_failed_not_an_exit() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = TempDir::new("scenario-execfail");
        let root = tmp.path().canonicalize().expect("root");
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(&build).expect("build dir");
        let bin = build_scenario_probe(&build);
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        let r = runner(&root);
        let host = HostDirs::from_env().expect("host dirs");
        let c = scenario_confinement(&r, Some(&host), &root);
        let run = c
            .run_scenario(&bin, &[], None, None, Stdout::Pipe, &[])
            .expect("data");
        assert_eq!(
            run.end,
            ScenarioEnd::ExecFailed,
            "sandbox-exec's 71 is not the program's exit"
        );
    }

    #[test]
    fn a_scenario_run_cannot_fork_or_signal_another_process() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = TempDir::new("scenario-deny");
        let root = tmp.path().canonicalize().expect("root");
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(&build).expect("build dir");
        let bin = build_scenario_probe(&build);
        let r = runner(&root);
        // Unconfined, both work — so the denials below are real.
        let open = scenario_confinement(&r, None, &root)
            .run_scenario(&bin, &["fork", "signal"], None, None, Stdout::Pipe, &[])
            .expect("runs");
        let open = text(&open.stdout);
        assert!(
            open.contains("fork ALLOWED") && open.contains("signal ALLOWED"),
            "{open}"
        );
        let host = HostDirs::from_env().expect("host dirs");
        let run = scenario_confinement(&r, Some(&host), &root)
            .run_scenario(&bin, &["fork", "signal"], None, None, Stdout::Pipe, &[])
            .expect("runs");
        let out = text(&run.stdout);
        assert!(out.contains("fork denied"), "{out}");
        assert!(out.contains("signal denied"), "{out}");
    }

    #[test]
    fn nothing_a_scenario_forked_outlives_it() {
        let tmp = TempDir::new("scenario-group");
        let root = tmp.path().canonicalize().expect("root");
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(&build).expect("build dir");
        let bin = build_scenario_probe(&build);
        let marker = root.join("late-marker");
        let r = runner(&root);
        // Unsandboxed (the sandbox denies the fork outright): the group kill
        // is the guard.
        let arg = format!("late:{}", marker.display());
        let run = scenario_confinement(&r, None, &root)
            .run_scenario(&bin, &[arg.as_str()], None, None, Stdout::Pipe, &[])
            .expect("runs");
        assert_eq!(run.end, ScenarioEnd::Exited(0));
        std::thread::sleep(Duration::from_secs(3));
        assert!(
            !marker.exists(),
            "the forked child was killed with the group"
        );
    }

    /// Reads its stdin in the way its first argument says, and tells what it
    /// is (`fstat`).
    const STDIN_PROBE: &str = r#"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
static char buf[8 << 20];
static size_t fill(size_t want) {
    size_t have = 0;
    while (have < want) {
        ssize_t n = read(0, buf + have, want - have);
        if (n <= 0) break;
        have += (size_t)n;
    }
    return have;
}
static void put(const char *p, size_t n) {
    while (n > 0) {
        ssize_t w = write(1, p, n);
        if (w <= 0) exit(9);
        p += w;
        n -= (size_t)w;
    }
}
int main(int argc, char **argv) {
    const char *how = argv[1];
    if (strcmp(how, "tell") == 0) {
        struct stat st;
        if (fstat(0, &st) != 0) return 8;
        if (S_ISREG(st.st_mode)) {
            printf("a file of %lld bytes, time %lld\n", (long long)st.st_size,
                   (long long)st.st_mtime);
            printf("its end is at %lld\n", (long long)lseek(0, 0, SEEK_END));
            lseek(0, 0, SEEK_SET);
        } else {
            printf("%s\n", S_ISFIFO(st.st_mode) ? "a pipe" : "neither");
            printf("seek: %s\n", lseek(0, 0, SEEK_END) < 0 ? strerror(errno) : "it can");
        }
        errno = 0;
        ssize_t w = write(0, "x", 1);
        printf("write: %s\n", w < 0 ? strerror(errno) : "it can");
        size_t n = fill(sizeof buf);
        printf("read %zu: %.*s\n", n, (int)n, buf);
        fflush(stdout);
        return 0;
    }
    if (strcmp(how, "never") == 0) { puts("not read"); return 3; }
    if (strcmp(how, "half") == 0) {
        size_t n = fill(4 << 20);
        close(0);
        put(buf, n);
        return 0;
    }
    if (strcmp(how, "all-first") == 0) { put(buf, fill(sizeof buf)); return 0; }
    if (strcmp(how, "as-it-reads") == 0) {
        for (;;) {
            ssize_t n = read(0, buf, 65536);
            if (n < 0) return 7;
            if (n == 0) return 0;
            put(buf, (size_t)n);
        }
    }
    if (strcmp(how, "no-wait") == 0) {
        return fcntl(0, F_SETFL, fcntl(0, F_GETFL) | O_NONBLOCK) == 0 ? 0 : 6;
    }
    if (strcmp(how, "hold") == 0) {
        /* A child in a session of its own keeps stdin open, unread, until
           the file argv[2] is gone (or it has waited long enough). */
        int ready[2];
        if (pipe(ready) != 0) return 5;
        if (fork() != 0) {
            close(ready[1]);
            return read(ready[0], buf, 1) == 1 ? 0 : 4;
        }
        setsid();
        write(ready[1], "r", 1);
        close(1);
        close(2);
        for (int i = 0; i < 6000 && access(argv[2], F_OK) == 0; i++) usleep(10000);
        fclose(fopen(argv[3], "w"));
        return 0;
    }
    for (;;) pause();
}
"#;

    /// [`STDIN_PROBE`] built in `f/` of a fresh folder.
    fn stdin_probe(tag: &str) -> (TempDir, PathBuf, PathBuf) {
        let tmp = TempDir::new(tag);
        let root = tmp.path().canonicalize().expect("root");
        let build = root.join("migration/build/u1");
        std::fs::create_dir_all(build.join("f")).expect("build dir");
        let (src, bin) = (build.join("probe.c"), build.join("f/reads"));
        std::fs::write(&src, STDIN_PROBE).expect("probe source");
        let built = Command::new("cc").arg("-o").arg(&bin).arg(&src).status();
        assert!(built.expect("cc runs").success(), "probe compiles");
        (tmp, root, bin)
    }

    /// `bytes` as the program's standard input.
    fn on_stdin(bytes: &[u8], stdin: Stdin) -> Option<RunInput<'_>> {
        Some(RunInput {
            name: "in.txt",
            bytes,
            stdin: Some(stdin),
        })
    }

    /// 8 MiB that are not the same from one part to the next.
    fn eight_mib() -> Vec<u8> {
        (0..8usize << 20)
            .map(|i| (i.wrapping_mul(31) >> 7) as u8)
            .collect()
    }

    /// The scenario's input is the program's standard input: a file that it
    /// may measure and seek in and not write to, or a pipe; the bytes are the
    /// input's, and its folder is empty. Without, there is nothing to read.
    #[test]
    fn a_scenario_may_give_its_input_on_standard_input() {
        let (_tmp, root, bin) = stdin_probe("stdin-kinds");
        let r = runner(&root);
        let host = (sandbox::sandbox_mode() == "sandbox-exec")
            .then(|| HostDirs::from_env().expect("host dirs"));
        let c = scenario_confinement(&r, host.as_ref(), &root);
        let run = |input| {
            c.run_scenario(&bin, &["tell"], input, None, Stdout::Pipe, &[])
                .expect("runs")
        };
        let file = run(on_stdin(b"a line", Stdin::File));
        assert_eq!(file.end, ScenarioEnd::Exited(0));
        assert_eq!(
            text(&file.stdout),
            "a file of 6 bytes, time 0\nits end is at 6\nwrite: Bad file descriptor\n\
             read 6: a line\n"
        );
        assert_eq!(file.before, Left::empty(), "its folder is empty");
        assert_eq!(file.after, Left::empty());
        let pipe = run(on_stdin(b"a line", Stdin::Pipe));
        assert_eq!(pipe.end, ScenarioEnd::Exited(0));
        assert_eq!(
            text(&pipe.stdout),
            "a pipe\nseek: Illegal seek\nwrite: Bad file descriptor\nread 6: a line\n"
        );
        assert_eq!(pipe.before, Left::empty());
        // An empty input is read as one.
        let none = text(&run(on_stdin(b"", Stdin::Pipe)).stdout);
        assert!(none.ends_with("read 0: \n"), "{none}");
        // Every other run: nothing there, as before the key existed.
        for input in [None, in_folder("in.txt", b"a line")] {
            let other = text(&run(input).stdout);
            assert!(other.starts_with("neither\n"), "{other}");
            assert!(other.ends_with("read 0: \n"), "{other}");
        }
    }

    /// A program reads its pipe as it likes, or not at all: each ends as it
    /// would from a shell.
    #[test]
    fn a_pipe_is_fed_whatever_the_program_reads_of_it() {
        let (_tmp, root, bin) = stdin_probe("stdin-pipes");
        let mut r = runner(&root);
        let bytes = eight_mib();
        let run = |r: &Runner, how: &str, args: &[&str]| {
            let args: Vec<&str> = std::iter::once(how).chain(args.iter().copied()).collect();
            // Unsandboxed: one of them starts a process.
            scenario_confinement(r, None, &root)
                .run_scenario(
                    &bin,
                    &args,
                    on_stdin(&bytes, Stdin::Pipe),
                    None,
                    Stdout::Pipe,
                    &[],
                )
                .expect("runs")
        };
        let never = run(&r, "never", &[]);
        assert_eq!(never.end, ScenarioEnd::Exited(3));
        assert_eq!(text(&never.stdout), "not read\n");
        // Compared as printed, but for a `$` that is written twice.
        let shown = |b: &[u8]| replace_bytes(b, b"$", b"$$");
        for (how, len) in [
            ("half", 4 << 20),
            ("all-first", 8 << 20),
            ("as-it-reads", 8 << 20),
        ] {
            let ran = run(&r, how, &[]);
            assert_eq!(ran.end, ScenarioEnd::Exited(0), "{how}");
            assert!(ran.stdout == shown(&bytes[..len]), "{how}");
        }
        // The end the harness keeps is then one that does not wait either.
        assert_eq!(run(&r, "no-wait", &[]).end, ScenarioEnd::Exited(0));
        // A process that outlives the program, the pipe still open in it.
        let (stay, gone) = (root.join("stay"), root.join("gone"));
        std::fs::write(&stay, "").expect("stay");
        let held = run(
            &r,
            "hold",
            &[&stay.to_string_lossy(), &gone.to_string_lossy()],
        );
        assert_eq!(held.end, ScenarioEnd::Exited(0));
        assert!(!gone.exists(), "the run did not wait for that process");
        std::fs::remove_file(&stay).expect("let it go");
        // One that reads nothing and does not end is stopped in time.
        r.timeout = Duration::from_secs(1);
        assert_eq!(run(&r, "for-ever", &[]).end, ScenarioEnd::TimedOut);
    }

    /// A program stopped for printing too much leaves most of its pipe
    /// unread: the run ends as that, and returns.
    #[test]
    fn a_piped_run_that_prints_too_much_is_stopped() {
        let (_tmp, root, bin) = stdin_probe("stdin-too-much");
        let mut r = runner(&root);
        r.max_output = 4096;
        let bytes = eight_mib();
        let started = std::time::Instant::now();
        let ran = scenario_confinement(&r, None, &root)
            .run_scenario(
                &bin,
                &["as-it-reads"],
                on_stdin(&bytes, Stdin::Pipe),
                None,
                Stdout::Pipe,
                &[],
            )
            .expect("runs");
        assert_eq!(ran.end, ScenarioEnd::Overflow);
        assert!(started.elapsed() < r.timeout, "stopped at once");
    }

    /// The runs leave no descriptor open, the feeding thread's among them (it
    /// holds one as long as it lives). Counted in a process of its own: the
    /// tests beside this one open files too.
    #[test]
    fn a_run_leaves_no_descriptor_open() {
        const ALONE: &str = "RUHARNESS_TEST_ALONE";
        if std::env::var_os(ALONE).is_none() {
            let name = "confine::tests::a_run_leaves_no_descriptor_open";
            let out = Command::new(std::env::current_exe().expect("this test program"))
                .args(["--exact", name, "--test-threads=1"])
                .env(ALONE, "1")
                .output()
                .expect("starts");
            assert!(
                out.status.success() && text(&out.stdout).contains("1 passed"),
                "{}{}",
                text(&out.stdout),
                text(&out.stderr)
            );
            return;
        }
        let (_tmp, root, bin) = stdin_probe("stdin-left");
        let r = runner(&root);
        let c = scenario_confinement(&r, None, &root);
        let bytes = eight_mib();
        let open = || std::fs::read_dir("/dev/fd").expect("/dev/fd").count();
        let run = |how: &str, bin: &Path| {
            for stdin in [Stdin::File, Stdin::Pipe] {
                let input = on_stdin(&bytes, stdin);
                c.run_scenario(bin, &[how], input, None, Stdout::Pipe, &[])
                    .expect("runs");
            }
        };
        run("never", &bin);
        let before = open();
        for how in ["never", "half", "no-wait", "as-it-reads"] {
            run(how, &bin);
        }
        run("never", &root.join("no-such-program"));
        assert_eq!(open(), before);
    }
}
