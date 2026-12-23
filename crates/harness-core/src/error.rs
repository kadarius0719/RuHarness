//! Typed errors for the core crate (§10.2: thiserror at crate boundaries).

use std::path::{Path, PathBuf};

/// The exit status of a command whose judge said no (a red verdict):
/// harness-cli exits with it, the cockpit reads it as "red".
pub const EXIT_RED: u8 = 10;

/// The `kind` of an `error` event for [`Error::Locked`] (another command
/// holds the ledger): harness-cli writes it, the cockpit reads it.
pub const ERROR_KIND_LOCKED: &str = "locked";

/// The `kind` of an `error` event for [`Error::Interrupted`] (stopped by a
/// signal): harness-cli writes it, the cockpit reads it.
pub const ERROR_KIND_INTERRUPTED: &str = "interrupted";

/// Errors produced by harness-core operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Filesystem I/O failure, with the path involved.
    #[error("io error at {path}: {source}")]
    Io {
        /// Path being read or written.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A ledger file failed to parse.
    #[error("parse error in {path}: {message}")]
    Parse {
        /// File that failed to parse.
        path: PathBuf,
        /// Human-readable description.
        message: String,
    },
    /// A ledger file carries a schema version newer than this harness supports.
    #[error("{path} has schema_version {found}, but this harness supports up to {supported}; upgrade the harness")]
    SchemaTooNew {
        /// File with the newer schema.
        path: PathBuf,
        /// Version found in the file.
        found: u64,
        /// Maximum version this build understands.
        supported: u64,
    },
    /// The plan violates a structural invariant (missing unit, cycle, …).
    #[error("invalid plan: {0}")]
    InvalidPlan(String),
    /// A perf results file (`migration/perf/program.json` or a unit's file
    /// under `migration/perf/units/`) could not be read or broke a rule:
    /// the message starts with the file's path.
    #[error("results file: {0}")]
    ResultsFile(String),
    /// A referenced unit does not exist in the plan.
    #[error("unknown unit `{0}`")]
    UnknownUnit(String),
    /// The check that measures a piece's test program cannot be made on its
    /// C as it is: no bug could be planted in it. A fault of the harness,
    /// about this piece alone, and no verdict on the test program; the words
    /// say what follows.
    #[error("{0}")]
    CannotMeasure(String),
    /// Any other invariant violation, described in prose.
    #[error("{0}")]
    Invariant(String),
    /// A recorded attempt, re-judged by HEAD on its RECORDED replies, did not
    /// reproduce its record (docs/REPLAY-DESIGN.md): a finding about the
    /// harness or the judge — its evidence is intact (an integrity failure
    /// is an [`Error::Invariant`] instead).
    #[error(
        "attempt {attempt} does not reproduce from its traces — the recorded evidence was left \
         untouched; {} difference(s): {}",
        .differences.len(),
        .differences.join("; ")
    )]
    Diverged {
        /// The attempt id.
        attempt: String,
        /// The strict-tier differences, in order.
        differences: Vec<String>,
        /// The outcome the re-judged trajectory reached (a supersession of a
        /// green record needs `loosening` unless this is not green).
        replayed_outcome: String,
    },
    /// A recorded attempt's last files, judged again, do not give the same
    /// result on every run: its record is what the judge saw then, and the
    /// judge would not say it now. Not an [`Error::Diverged`]: nothing is
    /// wrong with the record or its traces, and the way on is a repair told
    /// what varied, not a new sample.
    #[error(
        "attempt {attempt} was recorded green, but its result is not the same on every run (the \
         record itself is intact, and was left untouched): {words}"
    )]
    Varies {
        /// The attempt id.
        attempt: String,
        /// The failed check's name and detail.
        words: String,
    },
    /// A recorded test program, judged again, prints something else when the
    /// C is built with the memory checker: it was accepted before that was
    /// asked. As with [`Error::Varies`], the record is intact, and the way
    /// on is a repair told what differed.
    #[error(
        "attempt {attempt} was recorded green, but what its test program prints is not the same \
         with the memory checker on, which was not asked when it was recorded (the record itself \
         is intact, and was left untouched): {words}"
    )]
    CheckedDiffers {
        /// The attempt id.
        attempt: String,
        /// The failed check's name and detail.
        words: String,
    },
    /// The judge could say nothing of a piece's Rust, for a reason that is
    /// not the Rust's: its builds with the memory checker, linked with the
    /// C and without this Rust, do something else than the program
    /// ([`crate::memory_checker`]). No verdict: the Rust is neither green nor
    /// red, and what has to change first is in the words, with the way out.
    #[error("{words}")]
    NotJudged {
        /// The piece.
        unit: String,
        /// What was seen, and what to do.
        words: String,
        /// The pieces whose Rust it was found to be about; empty when it is
        /// about none, or not known.
        pieces: Vec<String>,
    },
    /// Another harness command holds the ledger's writer lock
    /// (docs/CLI-HARDENING.md §1). `holder` is the record it wrote — `None`
    /// when it had not written one yet.
    #[error(
        "ledger is locked by another harness command ({}); {}",
        crate::ledger::describe_holder(.holder),
        if .holder.is_some() { "wait for it or stop it" } else { "retry" }
    )]
    Locked {
        /// The holder's record, when readable.
        holder: Option<crate::ledger::Holder>,
    },
    /// A ledger input is stale against the tree: the command refuses rather
    /// than act on evidence that no longer describes the sources.
    #[error("{subject} is stale: {hint}")]
    Stale {
        /// What is stale (`facts.jsonl`, `unit \`u\``, `finding f-…`).
        subject: String,
        /// What changed and what to run.
        hint: String,
    },
    /// The `external` hand-off wrote a request and waits for its response
    /// file (docs/SCHEMAS.md "Provider profiles"). `attempt` is the attempt
    /// being resumed, when one exists (the trajectory fills it in).
    #[error("awaiting response: {}", .path.display())]
    Awaiting {
        /// The response file the next run will pick up.
        path: PathBuf,
        /// The attempt id, when the hand-off happened inside a trajectory.
        attempt: Option<String>,
        /// One line for the person, where the question that waits needs one:
        /// why it is still the one, after what the judge said this time.
        said: Option<String>,
    },
    /// The harness was cancelled (SIGINT/SIGTERM/SIGHUP) while a child was
    /// running: the child was killed and its end is NOT evidence
    /// (docs/CLI-HARDENING.md §3).
    #[error("interrupted: the harness was cancelled while a child process was running")]
    Interrupted,
    /// `harness migrate --answer` was refused before anything was written:
    /// the attempt it would resume does not wait on that request
    /// (docs/CHAT-PANE-DESIGN.md §4.3).
    #[error("--answer refused: {why}")]
    AnswerRefused {
        /// Why.
        why: String,
    },
    /// `harness migrate --answer` ran, but the attempt never asked for the
    /// answered hand-off: it asked for another request first, or finished
    /// (docs/CHAT-PANE-DESIGN.md §4.3). Nothing was written with the answer.
    #[error("answer unused: the run never asked for hand-off {key} ({why})")]
    AnswerUnused {
        /// The `--answer-key`.
        key: String,
        /// What the run did instead.
        why: String,
    },
    /// The ledger at `root` was made elsewhere: its root is not listed in
    /// this computer's adoption file, or its token is missing or different
    /// (docs/PROJECT-MAP-DESIGN.md §3.7). Nothing was read beyond the plan's
    /// unit count. Its words are the command line's
    /// ([`crate::adopt::Way::Command`]); the cockpit and harness-mcp say
    /// their own ([`Error::words_for`]).
    #[error(
        "{}",
        crate::adopt::refusal(.root, *.units, *.verified, crate::adopt::Way::Command)
    )]
    NotAdopted {
        /// The canonical root refused.
        root: PathBuf,
        /// Units its plan claims.
        units: usize,
        /// Of which verified or merged.
        verified: usize,
    },
    /// `--adopt` was refused: the root's `migration/` is not the harness's
    /// (it holds none of its files, or something outside the ledger's fixed
    /// names), so it is the project's own.
    #[error(
        "{}/migration is the project's own folder, and the harness needs that name for its \
         ledger: rename the folder, or run the harness on a copy of the project with it renamed",
        root.display()
    )]
    ForeignMigration {
        /// The project root.
        root: PathBuf,
    },
    /// `--target`/`--tool` name no target: a bad tool id, a tool the project
    /// does not have, or several tools and no `--tool`
    /// (docs/PROJECT-MAP-DESIGN.md §3.7). `why` is the one sentence.
    #[error("{why}")]
    NoTarget {
        /// What is wrong and what to do.
        why: String,
    },
}

impl Error {
    /// Convenience constructor for [`Error::Io`].
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    /// True when this is an I/O error for a file that does not exist —
    /// callers use it to distinguish "not created yet" from real failures
    /// that must propagate (e.g. [`Error::SchemaTooNew`]).
    pub fn is_not_found(&self) -> bool {
        matches!(
            self,
            Error::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound
        )
    }

    /// Convenience constructor for [`Error::Parse`].
    pub fn parse(path: impl Into<PathBuf>, message: impl Into<String>) -> Self {
        Error::Parse {
            path: path.into(),
            message: message.into(),
        }
    }

    /// This error in the words `way`'s reader needs: a not-adopted refusal
    /// tells each reader only its own way to adopt; any other error reads
    /// as it is.
    pub fn words_for(&self, way: crate::adopt::Way) -> String {
        match self {
            Error::NotAdopted {
                root,
                units,
                verified,
            } => crate::adopt::refusal(root, *units, *verified, way),
            other => other.to_string(),
        }
    }

    /// `--target <root>` names no target: the one sentence the command
    /// line, the cockpit and harness-mcp all say.
    pub fn no_target_here(root: &Path) -> Error {
        Error::NoTarget {
            why: format!(
                "{} is not a harness target (no harness.toml, and no mapped tool under \
                 migration/tools/); point --target at a folder that holds a harness.toml",
                root.display()
            ),
        }
    }

    /// `--tool` on a project that has no mapped tools.
    pub fn no_tools_to_pick(root: &Path) -> Error {
        Error::NoTarget {
            why: format!(
                "{}: this project has no mapped tools; drop --tool (its harness.toml is the \
                 target)",
                root.display()
            ),
        }
    }

    /// An error from finding or opening `--target <root> [--tool <tool>]`
    /// put in the one sentence every reader says for it: no target here,
    /// or `--tool` on a project without tools. Any other error is kept.
    pub fn opening(self, root: &Path, tool: Option<&str>) -> Error {
        let no_tools = crate::config::mapped_tools(root).is_empty();
        let has_config = std::fs::symlink_metadata(root.join(crate::config::CONFIG_FILE)).is_ok();
        match (&self, tool) {
            (Error::NoTarget { .. }, Some(_)) if no_tools && has_config => {
                Error::no_tools_to_pick(root)
            }
            (Error::NoTarget { .. }, Some(_)) if no_tools => Error::no_target_here(root),
            (_, None) if no_tools && !has_config && self.is_not_found() => {
                Error::no_target_here(root)
            }
            _ => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_target_reads_one_way() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-error-no-target-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let missing = Error::io(
            root.join("harness.toml"),
            std::io::Error::from(std::io::ErrorKind::NotFound),
        );
        assert_eq!(
            missing.opening(&root, None).to_string(),
            Error::no_target_here(&root).to_string()
        );
        std::fs::write(root.join("harness.toml"), "").unwrap();
        let no_tool = Error::NoTarget {
            why: "has no mapped tool t-x (it has none)".into(),
        };
        assert_eq!(
            no_tool.opening(&root, Some("t-x")).to_string(),
            format!(
                "{}: this project has no mapped tools; drop --tool (its harness.toml is the \
                 target)",
                root.display()
            )
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
