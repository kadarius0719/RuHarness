//! `project accept`'s trial of how a program is run (docs/SCHEMAS.md
//! "`harness project accept`", "The trial"): the all-C program built as the
//! whole-program check builds it, run on the check's own three samples with
//! the flags to try, each run confined exactly as the check's C side is
//! ([`crate::confine::Confinement::run`]). Nothing here decides anything:
//! [`Trial::shows_how_it_is_run`] is the rule, [`super::accept::settle`]
//! the decision.
//!
//! What is kept of each run is how it ended, how many bytes it printed on
//! stdout and the first line it printed on stderr — machine paths scrubbed,
//! the sample's path as its name, made safe for a terminal and cut — and,
//! of all of them together, whether they printed the same
//! ([`Trial::same_output`]). What the program printed is never shown whole.

use crate::confine::Confinement;
use crate::exec::{RunFailure, Runner};
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::scrub::Scrubber;
use crate::{
    extra_link_args, irregular_c_file, path_str, program_c_files_in, sandbox_mode, write_samples,
    Base,
};
use harness_core::config::{self as hconfig, TargetConfig, TargetContext};
use harness_core::error::Error;
use harness_core::text::safe_line;
use std::path::Path;

/// The trial's scratch folder under the tool's ledger `build/`: a dotted
/// name, so no unit id can be it (as `.export` and `.features`). Removed
/// once the trial is over.
pub const TRIAL_BUILD_DIR: &str = ".accept-trial";

/// The longest first stderr line kept, in characters (then `…`).
pub const MAX_STDERR_LINE: usize = 120;

/// The longest reason a trial could not be made, in characters (then `…`).
pub const MAX_WHY: usize = 240;

/// How one sample's run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// Exit 0.
    Well,
    /// A non-zero exit code.
    Error(i32),
    /// A signal ended it (a crash).
    Crashed,
    /// It ran past the time limit and was stopped.
    TimedOut {
        /// The limit, in seconds.
        secs: u64,
    },
    /// It could not be run, or printed more than the harness reads.
    NotRun,
}

impl Ending {
    /// The ending as the `--json` event names it: `well`, `error`, `crash`,
    /// `timeout` or `not-run`.
    pub fn word(&self) -> &'static str {
        match self {
            Ending::Well => "well",
            Ending::Error(_) => "error",
            Ending::Crashed => "crash",
            Ending::TimedOut { .. } => "timeout",
            Ending::NotRun => "not-run",
        }
    }
}

/// One sample's run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleRun {
    /// The sample's file name (`sample_text.txt`, `sample_rand.bin`,
    /// `sample_empty`).
    pub sample: String,
    /// How it ended.
    pub ending: Ending,
    /// How many bytes it printed on stdout.
    pub stdout_bytes: u64,
    /// The first line it printed on stderr, made safe to show and cut;
    /// `None` when it printed nothing there.
    pub stderr_line: Option<String>,
}

/// What the trial came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The program was built and run: one entry per sample run, in the
    /// check's order (the runs after a timed-out one are not made).
    Ran(Vec<SampleRun>),
    /// The program could not be tried — it did not build, or the trial
    /// could not be set up (a setting of the file it refuses): why, in one
    /// short line.
    NotTried(String),
}

/// A trial: the flags tried and what came of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trial {
    /// The flags (the sample's path was added after them).
    pub flags: Vec<String>,
    /// What came of it.
    pub outcome: Outcome,
    /// Every run ended well and printed, byte for byte, the same on stdout
    /// (one byte or more) and the same on stderr: the three different files
    /// made no difference to it, so the runs do not show that the program
    /// reads its file. It may have printed its help.
    pub same_output: bool,
}

impl Trial {
    /// The whole-program check would have something to compare with these
    /// flags: every sample run ended well (a C side that ends badly fails
    /// the check on every verify) and at least one printed something on
    /// stdout (the check compares what the program prints).
    pub fn says_something(&self) -> bool {
        match &self.outcome {
            Outcome::Ran(runs) => {
                !runs.is_empty()
                    && runs.iter().all(|r| r.ending == Ending::Well)
                    && runs.iter().any(|r| r.stdout_bytes > 0)
            }
            Outcome::NotTried(_) => false,
        }
    }

    /// The trial shows how the program is run: it says something
    /// ([`Trial::says_something`]), and not the same thing whatever the file
    /// ([`Trial::same_output`]). Only then does accept turn the check on by
    /// itself.
    pub fn shows_how_it_is_run(&self) -> bool {
        self.says_something() && !self.same_output
    }
}

/// Every one of `outputs`, a run's stdout and stderr each, is the same as
/// the first, and that one's stdout holds a byte. One output alone is
/// compared with nothing: `false`.
fn all_the_same(outputs: &[(Vec<u8>, Vec<u8>)]) -> bool {
    match outputs {
        [first, rest @ ..] => {
            !first.0.is_empty() && !rest.is_empty() && rest.iter().all(|o| o == first)
        }
        [] => false,
    }
}

/// Try the program of tool `id` under `root` (canonical), whose
/// `harness.toml` would be `config_text`, with `flags`. A build that fails,
/// or a trial that cannot be set up, is [`Outcome::NotTried`] with why; a
/// run that fails or times out is evidence in its [`SampleRun`]. `Err` only
/// for [`Error::Interrupted`]: nothing else of the trial fails the accept.
pub fn try_program(
    root: &Path,
    id: &str,
    config_text: &str,
    flags: &[String],
) -> Result<Trial, Error> {
    let scrubber = Scrubber::from_env(root);
    let (outcome, same_output) = match set_up_and_run(root, id, config_text, flags, &scrubber) {
        Ok(ran) => ran,
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(e) => not_tried(cut_line(&scrubber.apply(&e.to_string()), MAX_WHY)),
    };
    Ok(Trial {
        flags: flags.to_vec(),
        outcome,
        same_output,
    })
}

/// A trial that was not made: why, and no output to compare.
fn not_tried(why: String) -> (Outcome, bool) {
    (Outcome::NotTried(why), false)
}

/// The body of [`try_program`]: the target the file describes, its
/// scratch folder, the trial in it.
fn set_up_and_run(
    root: &Path,
    id: &str,
    config_text: &str,
    flags: &[String],
    scrubber: &Scrubber,
) -> Result<(Outcome, bool), Error> {
    let table: toml::Table = config_text
        .parse()
        .map_err(|e: toml::de::Error| Error::Invariant(e.message().to_string()))?;
    let config = TargetConfig::from_table(table).map_err(Error::Invariant)?;
    let target = TargetContext {
        root: root.to_path_buf(),
        ledger: hconfig::tool_dir(root, id),
        tool: Some(id.to_string()),
        config,
    };
    let base = Base::resolve(&target, TRIAL_BUILD_DIR, &["cc"])?;
    let (build_root, build) = base.build_dirs(TRIAL_BUILD_DIR)?;
    let outcome = run_trial(&target, &base, &build, flags, scrubber);
    // The scratch folder goes on every way out (its programs and samples
    // are of no use once the trial is said), and the ledger's `build/`
    // with it when nothing else is there (a first accept made it).
    crate::clear::remove_or_note(&build);
    let _ = std::fs::remove_dir(&build_root);
    outcome
}

/// The body of [`try_program`], in the scratch folder `build`: what came of
/// it, and whether every run printed the same ([`Trial::same_output`]).
fn run_trial(
    target: &TargetContext,
    base: &Base,
    build: &Path,
    flags: &[String],
    scrubber: &Scrubber,
) -> Result<(Outcome, bool), Error> {
    let root = &base.root;
    let link_args = extra_link_args(target)?;
    let host = match sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let tool_profile = match &host {
        Some(host) => Some(sandbox::render_profile(&ProfileSpec {
            host,
            target_root: root,
            write_dirs: &[build.to_path_buf()],
            write_files: &[],
        })?),
        None => None,
    };
    let runner = Runner::new(root, base.allowlist.clone(), base.timeout, tool_profile)?;
    base.learn_file_names(&runner)?;
    let confined = Confinement {
        runner: &runner,
        host: host.as_ref(),
        target_root: root,
    };
    let c_files = program_c_files_in(base, TRIAL_BUILD_DIR)?;
    if let Some(odd) = irregular_c_file(&c_files) {
        return Ok(not_tried(format!(
            "it did not build: {} is not a regular file",
            safe_line(&odd.strip_prefix(root).unwrap_or(odd).display().to_string())
        )));
    }
    // Built as the whole-program check builds its all-C program.
    let c = build.join("whole_c");
    match crate::perf::build::whole_cc_into(base, &link_args, &runner, &c, &c_files) {
        Ok(()) => {}
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(e) => {
            let words = e.to_string();
            let why = cut_line(error_line(&scrubber.apply(&words)), MAX_WHY);
            return Ok(not_tried(format!(
                "it did not build: {}",
                harness_core::file_names::kept_on_the_line(why, &words)
            )));
        }
    }
    let mut runs = Vec::new();
    // What each run that ended well printed: compared whole, then dropped.
    let mut outputs = Vec::new();
    for sample in write_samples(build)? {
        let name = sample
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("sample")
            .to_string();
        let sample_str = path_str(&sample)?.to_string();
        let mut argv: Vec<&str> = flags.iter().map(String::as_str).collect();
        argv.push(&sample_str);
        let first_line = |stderr: &[u8]| {
            let text = String::from_utf8_lossy(stderr);
            let line = text.lines().next().unwrap_or("").trim_end();
            let line = scrubber.apply(&line.replace(&sample_str, &name));
            (!line.trim().is_empty()).then(|| short(&line))
        };
        let run = match confined.run(&c, &argv, std::slice::from_ref(&sample))? {
            Ok(out) => {
                let run = SampleRun {
                    sample: name.clone(),
                    ending: Ending::Well,
                    stdout_bytes: out.stdout.len() as u64,
                    stderr_line: first_line(&out.stderr),
                };
                outputs.push((out.stdout, out.stderr));
                run
            }
            Err(RunFailure::Exited {
                code,
                stdout_len,
                stderr,
                ..
            }) => SampleRun {
                sample: name.clone(),
                ending: code.map_or(Ending::Crashed, Ending::Error),
                stdout_bytes: stdout_len as u64,
                stderr_line: first_line(&stderr),
            },
            Err(RunFailure::TimedOut { secs, .. }) => SampleRun {
                sample: name.clone(),
                ending: Ending::TimedOut { secs },
                stdout_bytes: 0,
                stderr_line: None,
            },
            Err(RunFailure::NotStarted(_) | RunFailure::Failed(_)) => SampleRun {
                sample: name.clone(),
                ending: Ending::NotRun,
                stdout_bytes: 0,
                stderr_line: None,
            },
        };
        let stop = matches!(run.ending, Ending::TimedOut { .. });
        runs.push(run);
        // One run past the limit says enough: the others would each wait
        // as long.
        if stop {
            break;
        }
    }
    // A run that did not end well is in `runs` alone.
    let same_output = outputs.len() == runs.len() && all_the_same(&outputs);
    Ok((Outcome::Ran(runs), same_output))
}

/// The line of a build's words that says what went wrong: the first that
/// holds `error`, else the first.
fn error_line(text: &str) -> &str {
    text.lines()
        .find(|l| l.contains("error"))
        .or_else(|| text.lines().next())
        .unwrap_or("")
}

/// `text`'s first line, made safe to show and cut at
/// [`MAX_STDERR_LINE`] characters.
fn short(text: &str) -> String {
    cut_line(text, MAX_STDERR_LINE)
}

/// `text`'s first line, made safe to show and cut at `max` characters
/// (then `…`).
fn cut_line(text: &str, max: usize) -> String {
    let line = safe_line(text.lines().next().unwrap_or("").trim());
    if line.chars().count() <= max {
        return line;
    }
    let mut cut: String = line.chars().take(max).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ending: Ending, bytes: u64) -> SampleRun {
        SampleRun {
            sample: "s".into(),
            ending,
            stdout_bytes: bytes,
            stderr_line: None,
        }
    }

    #[test]
    fn a_trial_says_something_when_every_run_ends_well_and_one_prints() {
        let t = |runs: Vec<SampleRun>| Trial {
            flags: vec![],
            outcome: Outcome::Ran(runs),
            same_output: false,
        };
        assert!(t(vec![run(Ending::Well, 3), run(Ending::Well, 0)]).says_something());
        assert!(!t(vec![run(Ending::Well, 0), run(Ending::Well, 0)]).says_something());
        assert!(!t(vec![run(Ending::Well, 3), run(Ending::Error(1), 0)]).says_something());
        assert!(!t(vec![
            run(Ending::Well, 3),
            run(Ending::TimedOut { secs: 2 }, 0)
        ])
        .says_something());
        assert!(!t(vec![]).says_something());
        assert!(!Trial {
            flags: vec![],
            outcome: Outcome::NotTried("x".into()),
            same_output: false,
        }
        .says_something());
    }

    /// The same on both outputs, one byte or more on stdout, for every run:
    /// only that is "the same".
    #[test]
    fn the_same_output_is_the_same_on_both() {
        let o = |out: &str, err: &str| (out.as_bytes().to_vec(), err.as_bytes().to_vec());
        assert!(all_the_same(&[o("a", ""), o("a", ""), o("a", "")]));
        assert!(all_the_same(&[o("a", "e"), o("a", "e"), o("a", "e")]));
        // As long, not the same.
        assert!(!all_the_same(&[o("30014", ""), o("16384", "")]));
        // The last one alone differs, on either output.
        assert!(!all_the_same(&[o("a", ""), o("a", ""), o("b", "")]));
        assert!(!all_the_same(&[o("a", ""), o("a", ""), o("a", "empty")]));
        // Nothing on stdout is "printed nothing", and one run is compared
        // with none.
        assert!(!all_the_same(&[o("", "e"), o("", "e"), o("", "e")]));
        assert!(!all_the_same(&[o("a", "")]));
        assert!(!all_the_same(&[]));
    }

    /// A tool `t-x` over `files` (path, text) under a fresh root.
    fn tool(files: &[(&str, &str)]) -> (crate::testutil::TempDir, std::path::PathBuf, String) {
        let tmp = crate::testutil::TempDir::new("trial");
        let root = tmp.path().canonicalize().unwrap();
        let mut listed = Vec::new();
        for (path, text) in files {
            std::fs::write(root.join(path), text).unwrap();
            listed.push(format!("{{ path = \"{path}\", include_dirs = [] }}"));
        }
        let config = format!(
            "schema_version = 2\n[target]\nname = \"x\"\nfiles = [{}]\n\
             configuration = {{ name = \"plain\", from = \"stated\", flags = [] }}\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\ntimeout_secs = 20\n",
            listed.join(", ")
        );
        (tmp, root, config)
    }

    /// The all-C program built and run on the three samples with the
    /// flags, each run's ending, bytes and first stderr line kept; the
    /// scratch folder gone after.
    #[test]
    fn the_program_is_run_on_the_three_samples() {
        let (_tmp, root, config) = tool(&[(
            "m.c",
            "#include <stdio.h>\n#include <string.h>\n\
             int main(int argc, char **argv) {\n\
             FILE *f = fopen(argv[argc - 1], \"rb\"); int c, n = 0;\n\
             if (argc != 3 || strcmp(argv[1], \"-q\")) { fprintf(stderr, \"no -q: %s\\n\", argv[argc - 1]); return 3; }\n\
             while ((c = fgetc(f)) != EOF) n++;\n\
             if (n == 0) { fprintf(stderr, \"empty\\n\"); return 0; }\n\
             printf(\"%d\\n\", n); return 0; }\n",
        )]);
        let t = try_program(&root, "t-x", &config, &["-q".to_string()]).unwrap();
        let Outcome::Ran(runs) = &t.outcome else {
            panic!("{t:?}")
        };
        let seen: Vec<(&str, &Ending, u64, Option<&str>)> = runs
            .iter()
            .map(|r| {
                (
                    r.sample.as_str(),
                    &r.ending,
                    r.stdout_bytes,
                    r.stderr_line.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("sample_text.txt", &Ending::Well, 6, None),
                ("sample_rand.bin", &Ending::Well, 6, None),
                ("sample_empty", &Ending::Well, 0, Some("empty")),
            ]
        );
        assert!(t.says_something());
        // Without the flag: an error each time, the sample named by its
        // file name only.
        let t = try_program(&root, "t-x", &config, &[]).unwrap();
        let Outcome::Ran(runs) = &t.outcome else {
            panic!("{t:?}")
        };
        assert!(
            runs.iter().all(|r| r.ending == Ending::Error(3)),
            "{runs:?}"
        );
        assert_eq!(
            runs[0].stderr_line.as_deref(),
            Some("no -q: sample_text.txt")
        );
        assert!(!t.says_something());
        assert!(!root.join("migration/tools/t-x/build").exists());
    }

    /// Runs that print the same for each of the three files say something,
    /// and do not show how the program is run; one that says something
    /// else about one file, on stdout or on stderr, does; and so does one
    /// whose outputs are as long as each other and not the same. A run that
    /// ends badly leaves nothing "the same".
    #[test]
    fn the_same_output_for_every_file_does_not_show_how_it_is_run() {
        // `(the body of main after n, the file's length, is known; the same
        // output; shows how it is run)`.
        let cases = [
            ("puts(\"Usage: x [-q] file\");", true, false),
            (
                "puts(\"x\"); if (n == 0) fprintf(stderr, \"empty\\n\");",
                false,
                true,
            ),
            ("printf(\"%05d\\n\", n);", false, true),
            ("puts(\"x\"); if (n == 0) return 1;", false, false),
        ];
        for (body, same, shows) in cases {
            let (_tmp, root, config) = tool(&[(
                "m.c",
                &format!(
                    "#include <stdio.h>\n\
                     int main(int argc, char **argv) {{\n\
                     FILE *f = fopen(argv[argc - 1], \"rb\"); int n = 0;\n\
                     if (!f) return 2;\n\
                     while (fgetc(f) != EOF) n++;\n\
                     {body} return 0; }}\n"
                ),
            )]);
            let t = try_program(&root, "t-x", &config, &[]).unwrap();
            assert_eq!(t.same_output, same, "{body}: {t:?}");
            assert_eq!(t.shows_how_it_is_run(), shows, "{body}: {t:?}");
        }
    }

    /// A program that does not build is not tried, and says why.
    #[test]
    fn a_program_that_does_not_build_is_not_tried() {
        let (_tmp, root, config) = tool(&[("m.c", "int main(void) { return }\n")]);
        let t = try_program(&root, "t-x", &config, &[]).unwrap();
        match &t.outcome {
            Outcome::NotTried(why) => {
                assert!(why.starts_with("it did not build: "), "{why}");
                assert!(why.contains("error"), "{why}");
                assert!(!why.contains(root.to_str().unwrap()), "{why}");
            }
            other => panic!("{other:?}"),
        }
        assert!(!t.says_something() && !t.same_output);
    }

    #[test]
    fn a_line_is_made_safe_and_cut() {
        assert_eq!(short("Usage: lzg\x1b[31m x\nmore"), "Usage: lzg?[31m x");
        let long = "a".repeat(200);
        let cut = short(&long);
        assert_eq!(cut.chars().count(), MAX_STDERR_LINE + 1);
        assert!(cut.ends_with('…'));
    }
}
