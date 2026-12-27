//! A project's own tests, run by the tool (`harness own-tests init | run`,
//! docs/topics/own-tests.md, docs/SCHEMAS.md "`<ledger>/own-tests/`").
//!
//! THE RULE. The tool runs the test command the person wrote, and nothing it
//! made up: first with the program all in C, then with a stand-in that does
//! nothing but fail, then with the program as it stands (the pieces accepted
//! in Rust, the rest C), each time in a fresh copy of the project and inside
//! the confinement: no network; nothing of the person's home can be read but
//! that copy and the program under test; nothing can be written but that copy
//! and a temporary folder of its own (one exception: files named
//! `/tmp/diff.XXXXXXXX`, for macOS's `diff` needs one when it is given another
//! command's output); no terminal and no control of another process, so
//! nothing can ask the person for anything; every process the command started
//! is gone when the run ends. It says "passes" of the program as it stands
//! only when, in the same call, the test command ended with 0 with the C,
//! ended by itself and not with 0 with the stand-in, and ended with 0 with the
//! program as it stands. It asks no model, and it changes nothing of the
//! project outside the tool's own folder (`migration/`); there it writes the
//! results, the logs and build files, as `harness inputs check` does: no
//! verdict, no record of a piece, no report of another command.
//!
//! This module holds what needs no build and no run: the person's file and
//! its strict reader ([`parse`]), what the runs come to ([`judge`]), the
//! report ([`Report`]) and every sentence said of them. The builds and the
//! runs are the oracle's (`harness_oracle::own_tests`).

use crate::adopt::{Made, ReportMade};
use crate::build_to::Pieces;
use crate::error::Error;
use crate::inputs_check::Piece;
use crate::ledger::Ledger;
use crate::perf::workloads::{integer, line_column, Spanned};
use crate::text::safe_line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The command's folder in the ledger: the person's file, the report, the
/// logs.
pub const DIR: &str = "own-tests";
/// The person's file, in [`DIR`].
pub const SUITES_FILE: &str = "suites.toml";
/// The report, in [`DIR`].
pub const REPORT_FILE: &str = "report.json";
/// The logs' folder, in [`DIR`]: `logs/<suite>/<run>.log`.
pub const LOGS_DIR: &str = "logs";
/// The logs keep themselves out of git: the text of `logs/.gitignore`.
pub const LOGS_GITIGNORE: &str = "*\n";

/// The version of the person's file this build reads.
pub const SUITES_SCHEMA_VERSION: i64 = 1;
/// The report's `schema`.
pub const SCHEMA_NAME: &str = "ruharness-own-tests";
/// The report's `schema_version`.
pub const SCHEMA_VERSION: u64 = 1;

/// Largest file read.
pub const MAX_SUITES_BYTES: u64 = 64 * 1024;
/// Largest report read back.
const MAX_REPORT_BYTES: u64 = 4 * 1024 * 1024;
/// Most suites.
pub const MAX_SUITES: usize = 8;
/// Most lines run before the test command.
pub const MAX_FIRST: usize = 8;
/// Most `env` entries.
pub const MAX_ENV: usize = 32;
/// Longest command line or `env` value, in bytes.
pub const MAX_LINE_BYTES: usize = 4096;
/// Longest suite name or `env` name, in bytes.
pub const MAX_NAME_BYTES: usize = 32;
/// Longest program name, in bytes.
pub const MAX_PROGRAM_BYTES: usize = 64;
/// The time one run may take, in minutes: least, most, and when not said.
pub const MINUTES: (u32, u32, u32) = (1, 240, 30);
/// What stands for the path of the program under test.
pub const PROGRAM: &str = "{program}";
/// Names `env` may not set: the tool gives each run its own.
pub const OWN_ENV: [&str; 2] = ["HOME", "TMPDIR"];
/// How many last lines of a log are shown.
pub const SHOWN_LINES: usize = 15;
/// Longest line of a log shown, in characters.
const SHOWN_CHARS: usize = 300;

/// One suite, as the person wrote it (what they left out filled in).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suite {
    /// Its name: letters, digits, `-` and `_`.
    pub name: String,
    /// The lines run before the test command, in order.
    pub first: Vec<String>,
    /// The test command, a line for `/bin/sh -c`.
    pub run: String,
    /// The file name the program under test gets, when the person said one.
    pub program: Option<String>,
    /// What is set on top of the tool's environment.
    pub env: BTreeMap<String, String>,
    /// How long one run may take, its `first` lines included.
    pub minutes: u32,
}

/// A refusal of the person's file: where, and what to write instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// 1-based line.
    pub line: usize,
    /// 1-based column, in characters.
    pub column: usize,
    /// The rule, naming the suite when there is one.
    pub message: String,
}

/// `<ledger>/own-tests/suites.toml` of the ledger folder `ledger_rel`
/// (`migration`, or `migration/tools/<id>`), as a sentence names it.
pub fn file_in(ledger_rel: &str) -> String {
    format!("{ledger_rel}/{DIR}/{SUITES_FILE}")
}

/// The suites of `ledger`, or why there are none to run, in words with the
/// way out. `Err(Error)` for a file that cannot be read.
pub fn load(ledger: &Ledger) -> Result<Result<Vec<Suite>, String>, Error> {
    let rel = crate::perf::workloads::ledger_rel(ledger);
    let file = file_in(&rel);
    let tool = crate::runtime_view::tool_of(&rel);
    let path = ledger.dir().join(DIR).join(SUITES_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Err(format!(
                "there is no {file} yet: `{}` writes a starter to fill in",
                crate::runtime_view::command_line("own-tests init", tool)
            )))
        }
        Err(e) => return Err(Error::io(&path, e)),
        Ok(_) => {}
    }
    let bytes = crate::ledger::read_regular(&path, MAX_SUITES_BYTES)?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(Err(format!(
            "{file} is not UTF-8 text: save it as plain text"
        )));
    };
    Ok(match parse(text) {
        Ok(suites) if suites.is_empty() => Err(format!(
            "{file} holds no suite yet: add a [[suite]] with a name and the command that runs \
             your tests (the file's own comments show one)"
        )),
        Ok(suites) => Ok(suites),
        Err(r) => Err(format!(
            "{file} line {}, column {}: {}",
            r.line, r.column, r.message
        )),
    })
}

fn at(text: &str, span: Range<usize>, message: String) -> Refusal {
    let (line, column) = line_column(text, span.start);
    Refusal {
        line,
        column,
        message,
    }
}

/// Read and validate the person's file. A file with no `[[suite]]` (the
/// starter) is an empty list.
pub fn parse(text: &str) -> Result<Vec<Suite>, Refusal> {
    let doc = toml::de::DeTable::parse(text).map_err(|e| {
        at(
            text,
            e.span().unwrap_or(0..0),
            format!("not valid TOML: {}", crate::features::one_line(e.message())),
        )
    })?;
    let mut list: Option<&Spanned> = None;
    let mut unknown: Option<(&str, Range<usize>)> = None;
    for (key, value) in doc.get_ref().iter() {
        match key.get_ref().as_ref() {
            "schema_version" => match integer(value.get_ref()) {
                Some(SUITES_SCHEMA_VERSION) => {}
                // Said before any key this build does not know: a newer
                // version is what adds one.
                Some(n) if n > SUITES_SCHEMA_VERSION => {
                    return Err(at(
                        text,
                        value.span(),
                        format!(
                            "this file is of version {n}, and this harness reads version \
                             {SUITES_SCHEMA_VERSION}: use a newer harness"
                        ),
                    ))
                }
                _ => {
                    return Err(at(
                        text,
                        value.span(),
                        "write `schema_version = 1`, or leave the line out".into(),
                    ))
                }
            },
            "suite" => list = Some(value),
            other => {
                if unknown.is_none() {
                    unknown = Some((other, key.span()));
                }
            }
        }
    }
    if let Some((other, span)) = unknown {
        return Err(at(
            text,
            span,
            format!("unknown key {other:?}: everything goes inside a [[suite]]"),
        ));
    }
    let items: Vec<&Spanned> = match list {
        None => Vec::new(),
        Some(v) => match v.get_ref().as_array() {
            Some(items) => items.iter().collect(),
            None => {
                return Err(at(
                    text,
                    v.span(),
                    "write each suite under a line [[suite]], with two brackets on each side"
                        .into(),
                ))
            }
        },
    };
    if items.len() > MAX_SUITES {
        return Err(at(
            text,
            items[MAX_SUITES].span(),
            format!(
                "{} suites, and one file may hold {MAX_SUITES}: put two commands into one with \
                 `&&`, or leave one out",
                items.len()
            ),
        ));
    }
    let mut suites: Vec<Suite> = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        let Some(table) = item.get_ref().as_table() else {
            return Err(at(
                text,
                item.span(),
                "write each suite under a line [[suite]], with two brackets on each side".into(),
            ));
        };
        let suite = parse_suite(text, item.span(), table, i, &suites)?;
        suites.push(suite);
    }
    Ok(suites)
}

/// Whether `name` may name a suite: it names a folder of logs too.
fn is_suite_name(name: &str) -> bool {
    name.len() <= MAX_NAME_BYTES
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether the program under test may be called `name`.
fn is_program_name(name: &str) -> bool {
    name.len() <= MAX_PROGRAM_BYTES
        && name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && !name.ends_with(' ')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._+-".contains(&b))
}

fn is_env_name(name: &str) -> bool {
    name.len() <= MAX_NAME_BYTES
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Why `line` cannot be a command line, with what to write instead.
fn line_problem(line: &str) -> Option<String> {
    if line.trim().is_empty() {
        return Some("is empty: write the command as you type it in the project".into());
    }
    if line.len() > MAX_LINE_BYTES {
        return Some(format!(
            "is over {MAX_LINE_BYTES} bytes: put it in a script of your project and name the \
             script here"
        ));
    }
    if line.chars().any(|c| c.is_control() && c != '\t') {
        return Some(
            "holds a line break or a control character: write one line (`&&` between two \
             commands), or put it in a script of your project and name the script here"
                .into(),
        );
    }
    None
}

fn parse_suite(
    text: &str,
    span: Range<usize>,
    table: &toml::de::DeTable<'_>,
    i: usize,
    earlier: &[Suite],
) -> Result<Suite, Refusal> {
    let field = |key: &str| {
        table
            .iter()
            .find(|(k, _)| k.get_ref().as_ref() == key)
            .map(|(_, v)| v)
    };
    let nth = format!("suite number {}", i + 1);
    let what = field("name")
        .and_then(|v| v.get_ref().as_str())
        .filter(|s| is_suite_name(s))
        .map_or_else(|| nth.clone(), |s| format!("suite \"{s}\""));
    let refuse = |span: Range<usize>, words: String| at(text, span, format!("{what}: {words}"));

    for (key, _) in table.iter() {
        let key_text = key.get_ref().as_ref();
        if !["name", "first", "run", "program", "env", "minutes"].contains(&key_text) {
            return Err(refuse(
                key.span(),
                format!(
                    "unknown key {key_text:?}: a suite has name, first, run, program, env and \
                     minutes"
                ),
            ));
        }
    }

    // The name.
    const NAME_RULE: &str = "letters, digits, - and _, at most 32, beginning with a letter or a \
                             digit";
    let Some(name_value) = field("name") else {
        return Err(refuse(
            span,
            format!("it has no name: write name = \"...\" ({NAME_RULE})"),
        ));
    };
    let Some(name) = name_value
        .get_ref()
        .as_str()
        .filter(|name| is_suite_name(name))
    else {
        return Err(refuse(
            name_value.span(),
            format!("its name must be a plain one in quotes: {NAME_RULE}"),
        ));
    };
    if let Some(same) = earlier.iter().find(|s| s.name.eq_ignore_ascii_case(name)) {
        return Err(refuse(
            name_value.span(),
            format!(
                "another suite is already called \"{}\": give each a name of its own (small and \
                 large letters count as the same)",
                same.name
            ),
        ));
    }

    // The command, and the lines before it.
    let Some(run_value) = field("run") else {
        return Err(refuse(
            span,
            "it has no command: write run = \"...\", the line that runs your tests".into(),
        ));
    };
    let Some(run) = run_value.get_ref().as_str() else {
        return Err(refuse(
            run_value.span(),
            "`run` must be one line in quotes".into(),
        ));
    };
    if let Some(why) = line_problem(run) {
        return Err(refuse(run_value.span(), format!("`run` {why}")));
    }
    let mut first = Vec::new();
    if let Some(value) = field("first") {
        const SHAPE: &str = "`first` must be a list of lines in quotes: first = [\"...\"]";
        let Some(items) = value.get_ref().as_array() else {
            return Err(refuse(value.span(), SHAPE.into()));
        };
        if items.len() > MAX_FIRST {
            return Err(refuse(
                value.span(),
                format!(
                    "`first` has {} lines, and it may have {MAX_FIRST}: put two into one with \
                     `&&`",
                    items.len()
                ),
            ));
        }
        for item in items.iter() {
            let Some(line) = item.get_ref().as_str() else {
                return Err(refuse(item.span(), SHAPE.into()));
            };
            if let Some(why) = line_problem(line) {
                return Err(refuse(item.span(), format!("a line of `first` {why}")));
            }
            first.push(line.to_string());
        }
    }

    // The program's name.
    let program = match field("program") {
        None => None,
        Some(value) => match value.get_ref().as_str().filter(|p| is_program_name(p)) {
            Some(p) => Some(p.to_string()),
            None => {
                return Err(refuse(
                    value.span(),
                    "`program` must be a plain file name in quotes, no folder in it: letters, \
                     digits, spaces and . _ + -, at most 64, beginning with a letter, a digit \
                     or _"
                        .into(),
                ))
            }
        },
    };

    // The environment.
    let mut env = BTreeMap::new();
    if let Some(value) = field("env") {
        let Some(entries) = value.get_ref().as_table() else {
            return Err(refuse(
                value.span(),
                "`env` must be written env = { NAME = \"value\" }".into(),
            ));
        };
        if entries.iter().count() > MAX_ENV {
            return Err(refuse(
                value.span(),
                format!("`env` may set at most {MAX_ENV} names"),
            ));
        }
        for (key, value) in entries.iter() {
            let env_name = key.get_ref().as_ref();
            if OWN_ENV.contains(&env_name) {
                return Err(refuse(
                    key.span(),
                    format!(
                        "`env` may not set {env_name}: each run has a {env_name} folder of its \
                         own, which it may write; leave the entry out"
                    ),
                ));
            }
            if !is_env_name(env_name) {
                return Err(refuse(
                    key.span(),
                    format!(
                        "`env` cannot set {env_name:?}: a name is letters, digits and _, at \
                         most {MAX_NAME_BYTES}, not beginning with a digit"
                    ),
                ));
            }
            let Some(set) = value.get_ref().as_str() else {
                return Err(refuse(
                    value.span(),
                    format!("`env`: the value of {env_name} must be in quotes"),
                ));
            };
            if set.len() > MAX_LINE_BYTES || set.chars().any(|c| c.is_control() && c != '\t') {
                return Err(refuse(
                    value.span(),
                    format!(
                        "`env`: the value of {env_name} must be one line of at most \
                         {MAX_LINE_BYTES} bytes"
                    ),
                ));
            }
            env.insert(env_name.to_string(), set.to_string());
        }
    }

    // The time.
    let (least, most, usual) = MINUTES;
    let minutes = match field("minutes") {
        None => usual,
        Some(value) => match integer(value.get_ref())
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (least..=most).contains(n))
        {
            Some(n) => n,
            None => {
                return Err(refuse(
                    value.span(),
                    format!("`minutes` must be a whole number from {least} to {most}, no quotes"),
                ))
            }
        },
    };

    // Said last: a suite that never names the program would test nothing.
    let named = |s: &String| s.contains(PROGRAM);
    if !run.contains(PROGRAM) && !first.iter().any(named) && !env.values().any(named) {
        return Err(refuse(
            run_value.span(),
            format!(
                "{PROGRAM} stands nowhere in it, so the tests would not be given the program to \
                 test: write {PROGRAM} where your command takes the program's path (in `run`, in \
                 a line of `first`, or in an `env` value your tests read)"
            ),
        ));
    }
    Ok(Suite {
        name: name.to_string(),
        first,
        run: run.to_string(),
        program,
        env,
        minutes,
    })
}

/// `line` with every [`PROGRAM`] replaced by `path`, quoted for the shell as
/// it stands there: bare, inside double quotes or inside single quotes. So a
/// path with a space in it stays one word, but for one place: a command
/// written inside double quotes (`"$( {program} -v )"`, or between backticks),
/// where the shell begins its quoting anew and this reader does not. There the
/// program is best named by an `env` value of the suite: `"$( "$TOOL" -v )"`.
pub fn line_with(line: &str, path: &str) -> String {
    #[derive(PartialEq)]
    enum Quote {
        Bare,
        Single,
        Double,
    }
    let mut out = String::with_capacity(line.len() + path.len());
    let mut quote = Quote::Bare;
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix(PROGRAM) {
            match quote {
                Quote::Bare => {
                    out.push('\'');
                    out.push_str(&path.replace('\'', "'\\''"));
                    out.push('\'');
                }
                Quote::Single => out.push_str(&path.replace('\'', "'\\''")),
                Quote::Double => {
                    for c in path.chars() {
                        if "$`\"\\".contains(c) {
                            out.push('\\');
                        }
                        out.push(c);
                    }
                }
            }
            rest = after;
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
        match (&quote, c) {
            (Quote::Bare, '\'') => quote = Quote::Single,
            (Quote::Bare, '"') => quote = Quote::Double,
            (Quote::Single, '\'') | (Quote::Double, '"') => quote = Quote::Bare,
            // The next character stands for itself (`{` never begins a
            // `{program}` the person wants replaced then).
            (Quote::Bare | Quote::Double, '\\') => {
                if let Some(next) = rest.chars().next() {
                    out.push(next);
                    rest = &rest[next.len_utf8()..];
                }
            }
            _ => {}
        }
    }
    out
}

// ---- What the runs come to -------------------------------------------------

/// Which program a run was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Given {
    /// The program all in C.
    C,
    /// The stand-in: a program that prints nothing and ends with 1.
    StandIn,
    /// The program as it stands.
    AsItStands,
}

impl Given {
    /// Its log's file name.
    pub fn log_name(self) -> &'static str {
        match self {
            Given::C => "c.log",
            Given::StandIn => "stand-in.log",
            Given::AsItStands => "as-it-stands.log",
        }
    }
}

/// The three, in the order they are run.
pub const RUNS: [Given; 3] = [Given::C, Given::StandIn, Given::AsItStands];

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "kebab-case")]
pub enum Ended {
    /// The test command ended by itself, with `code` (as `/bin/sh` gives it:
    /// 128 and the signal's number for one a signal ended).
    Ended {
        /// Its exit code.
        code: i32,
    },
    /// The test command had not ended when the time was up, and was stopped.
    OutOfTime,
    /// A `first` line did not end with 0, so the test command was not run.
    CouldNotBePrepared {
        /// The line, as the person wrote it.
        line: String,
        /// Its exit code.
        code: i32,
    },
    /// The time was up while a `first` line ran, so the test command was not
    /// started.
    NotPreparedInTime {
        /// The line, as the person wrote it.
        line: String,
    },
    /// The confinement did not start it.
    CouldNotBeStarted,
}

impl Ended {
    /// The test command ended with 0: what "passes" means here.
    pub fn passes(&self) -> bool {
        matches!(self, Ended::Ended { code: 0 })
    }
}

/// One run made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    /// The program it was given.
    pub given: Given,
    /// How it ended.
    pub ended: Ended,
    /// How long it took, its `first` lines included, in seconds (to a tenth).
    pub seconds: f64,
    /// Its log: standard output and standard error together, relative to
    /// [`DIR`].
    pub log: String,
    /// The log's size on disk, in bytes.
    pub log_bytes: u64,
    /// The log was over the cap: its middle was left out.
    pub log_cut: bool,
}

/// What a suite's runs come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// Passes with the C, not with the stand-in, and as the program stands.
    Passes,
    /// Passes with the C and not with the stand-in, and does not pass as the
    /// program stands: a finding.
    RustDoesNotPass,
    /// Passes with the C and not with the stand-in; nothing is in Rust.
    NothingInRust,
    /// Does not pass with the C.
    CDoesNotPass,
    /// Passes with the stand-in too: a pass would not show that the tests use
    /// the program they are given.
    StandInPasses,
    /// Had not ended with the stand-in when the time was up: whether the tests
    /// notice what they are given is not known.
    StandInOutOfTime,
    /// Could not be prepared with the C or with the stand-in: a `first` line
    /// failed, or had not ended when the time was up.
    NotPrepared,
    /// Ran out of time with the C.
    OutOfTime,
    /// Could not be started.
    NotStarted,
}

/// What `ended` (the runs made so far, in the order of [`RUNS`]) come to, or
/// `None` when the next run is to be made. `any_rust`: the program as it
/// stands holds the Rust of at least one piece.
///
/// [`Outcome::Passes`] comes of one combination alone: the test command ended
/// with 0 with the C, ended by itself and not with 0 with the stand-in, and
/// ended with 0 with the program as it stands.
pub fn judge(ended: &[&Ended], any_rust: bool) -> Option<Outcome> {
    let (c, stand_in, as_it_stands) = (ended.first(), ended.get(1), ended.get(2));
    match c? {
        Ended::Ended { code: 0 } => {}
        Ended::Ended { .. } => return Some(Outcome::CDoesNotPass),
        Ended::OutOfTime => return Some(Outcome::OutOfTime),
        Ended::CouldNotBePrepared { .. } | Ended::NotPreparedInTime { .. } => {
            return Some(Outcome::NotPrepared)
        }
        Ended::CouldNotBeStarted => return Some(Outcome::NotStarted),
    }
    match stand_in? {
        Ended::Ended { code: 0 } => return Some(Outcome::StandInPasses),
        Ended::Ended { .. } => {}
        // One that waits for the program cannot be told from one that ignores
        // it and is slow.
        Ended::OutOfTime => return Some(Outcome::StandInOutOfTime),
        // The command itself was not run: whether it notices is not known.
        Ended::CouldNotBePrepared { .. } | Ended::NotPreparedInTime { .. } => {
            return Some(Outcome::NotPrepared)
        }
        Ended::CouldNotBeStarted => return Some(Outcome::NotStarted),
    }
    if !any_rust {
        return Some(Outcome::NothingInRust);
    }
    Some(match as_it_stands? {
        Ended::Ended { code: 0 } => Outcome::Passes,
        Ended::CouldNotBeStarted => Outcome::NotStarted,
        Ended::Ended { .. }
        | Ended::OutOfTime
        | Ended::CouldNotBePrepared { .. }
        | Ended::NotPreparedInTime { .. } => Outcome::RustDoesNotPass,
    })
}

// ---- The report ------------------------------------------------------------

/// One suite's last run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuiteReport {
    /// The suite as it was written when it ran.
    pub suite: Suite,
    /// When it ran (`YYYY-MM-DDTHH:MM:SSZ`, UTC).
    pub ran_at: String,
    /// What the runs come to.
    pub outcome: Outcome,
    /// The file name the program under test had.
    pub program: String,
    /// How many pieces the program had, as `harness state status` counts them
    /// ([`Pieces::of`]).
    pub pieces: usize,
    /// How many more stayed C, outside that count ([`Pieces::stay_c`]);
    /// absent when none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stay_c: usize,
    /// The pieces accepted in Rust, each with its Rust's digest and what the
    /// program as it stands held of it, as `inputs-check.json` says them.
    pub accepted: Vec<Piece>,
    /// The runs made, in order.
    pub runs: Vec<RunReport>,
}

/// Whether a count is left out of the report.
fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl SuiteReport {
    /// The pieces of the program as it stood, counted.
    pub fn counted(&self) -> Pieces {
        Pieces {
            in_rust: self.accepted.iter().filter(|p| p.in_use == "rust").count(),
            of: self.pieces,
            stay_c: self.stay_c,
        }
    }

    /// The run given `given`, when it was made.
    pub fn run(&self, given: Given) -> Option<&RunReport> {
        self.runs.iter().find(|r| r.given == given)
    }
}

/// `<ledger>/own-tests/report.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// [`SCHEMA_NAME`].
    pub schema: String,
    /// [`SCHEMA_VERSION`].
    pub schema_version: u64,
    /// The mapped tool (`--tool`), `None` for a project with one program.
    pub tool: Option<String>,
    /// The last run of each suite whose result is kept: a run of every suite
    /// of the file takes out those the file no longer has, and any run those
    /// not known to have been made on this computer ([`NotKept`]).
    pub suites: Vec<SuiteReport>,
}

impl Report {
    /// A report with nothing in it.
    pub fn new(tool: Option<&str>) -> Report {
        Report {
            schema: SCHEMA_NAME.into(),
            schema_version: SCHEMA_VERSION,
            tool: tool.map(str::to_string),
            suites: Vec::new(),
        }
    }

    /// Put `suite` in, in the place of its own earlier run; the others stay.
    pub fn put(&mut self, suite: SuiteReport) {
        let name = &suite.suite.name;
        match self
            .suites
            .iter_mut()
            .find(|s| s.suite.name.eq_ignore_ascii_case(name))
        {
            Some(old) => *old = suite,
            None => self.suites.push(suite),
        }
    }

    /// Take out every result not known to have been made on this computer
    /// (`made`: of this report, asked before anything is written over it),
    /// and give them back, each with why: this report is written as this
    /// computer's.
    pub fn take_out_not_made_here(&mut self, made: ReportMade) -> Vec<(SuiteReport, NotKept)> {
        self.take_out(|suite| match made.at(&suite.ran_at) {
            Made::Here => None,
            Made::CameWith => Some(NotKept::CameWith),
            Made::NotKnown => Some(NotKept::NotKnown),
        })
    }

    /// Take out every result of a suite that is not among `suites`, all those
    /// of the person's file, and give them back.
    pub fn take_out_gone(&mut self, suites: &[Suite]) -> Vec<(SuiteReport, NotKept)> {
        self.take_out(|old| {
            let there = |s: &Suite| s.name.eq_ignore_ascii_case(&old.suite.name);
            (!suites.iter().any(there)).then_some(NotKept::Gone)
        })
    }

    fn take_out(
        &mut self,
        why: impl Fn(&SuiteReport) -> Option<NotKept>,
    ) -> Vec<(SuiteReport, NotKept)> {
        let mut out = Vec::new();
        for suite in std::mem::take(&mut self.suites) {
            match why(&suite) {
                None => self.suites.push(suite),
                Some(why) => out.push((suite, why)),
            }
        }
        out
    }

    /// Its bytes on disk: pretty JSON, one newline at the end.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| Error::Invariant(format!("cannot serialize the own-tests report: {e}")))?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// The report at `path`, a new one when there is none. One this harness
    /// cannot read is an error: a run would lose the other suites' results.
    pub fn load(path: &Path, tool: Option<&str>) -> Result<Report, Error> {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Report::new(tool)),
            Err(e) => return Err(Error::io(path, e)),
            Ok(_) => {}
        }
        let bytes = crate::ledger::read_regular(path, MAX_REPORT_BYTES)?;
        let not_ours = || {
            Error::Invariant(format!(
                "{} is not a report this harness can read, and it holds the results of your \
                 suites: move it away, then run this again",
                path.display()
            ))
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| not_ours())?;
        if value["schema"] != SCHEMA_NAME {
            return Err(not_ours());
        }
        if let Some(n) = value["schema_version"]
            .as_u64()
            .filter(|n| *n > SCHEMA_VERSION)
        {
            return Err(Error::SchemaTooNew {
                path: path.to_path_buf(),
                found: n,
                supported: SCHEMA_VERSION,
            });
        }
        let report: Report = serde_json::from_value(value).map_err(|_| not_ours())?;
        if report.schema_version != SCHEMA_VERSION {
            return Err(not_ours());
        }
        Ok(report)
    }
}

// ---- What the report is worth today ----------------------------------------

/// What the report on disk is worth today.
#[derive(Debug, Clone, PartialEq)]
pub enum Today {
    /// There is no report.
    None,
    /// There is one, and it cannot be read.
    Unreadable,
    /// There is one, of a version newer than this harness reads.
    Newer,
    /// It was read.
    Read(ReportToday),
}

/// A report that was read, held to the project as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportToday {
    /// Each suite the report has a result of, in its order.
    pub suites: Vec<SuiteToday>,
    /// The names of the suites in the person's file, in its order; `None`
    /// when it cannot be read.
    pub in_file: Option<Vec<String>>,
}

/// One suite's last result, and what became since of what it ran. Its fields
/// are apart because they are independent: a result can be a finding, of Rust
/// that changed, by a suite the file no longer has.
#[derive(Debug, Clone, PartialEq)]
pub struct SuiteToday {
    /// The result.
    pub report: SuiteReport,
    /// Where it was made.
    pub made: Made,
    /// What became of the pieces in Rust since.
    pub since: crate::inputs_check::Since,
    /// What became of the suite in the person's file.
    pub text: SuiteText,
}

impl SuiteToday {
    /// The accepted pieces whose C was used because their Rust did not build
    /// then: the result says nothing of their Rust.
    pub fn not_in_it(&self) -> Vec<&str> {
        without_rust(&self.report)
    }
}

/// What became of a suite in the person's file since it ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuiteText {
    /// It says what ran.
    Same,
    /// It says something else.
    Changed,
    /// It is no longer there.
    Gone,
    /// The file cannot be read.
    NotKnown,
}

/// What `ctx`'s report is worth today, `pieces_now` being the pieces in Rust
/// now ([`crate::inputs_check::pieces_now`]). It reads, and runs and writes
/// nothing; whatever is on disk, it never fails. A change to the C, to the
/// tests or to a file they read is not seen: the report records none of them.
pub fn today(ctx: &crate::config::TargetContext, pieces_now: &[(String, String)]) -> Today {
    let ledger = Ledger::of(ctx);
    let path = report_path(&ledger);
    if matches!(std::fs::symlink_metadata(&path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        return Today::None;
    }
    let report = match Report::load(&path, None) {
        Ok(report) => report,
        Err(Error::SchemaTooNew { .. }) => return Today::Newer,
        Err(_) => return Today::Unreadable,
    };
    let file = suites_now(&ledger);
    let made = crate::adopt::report_made(&ctx.root, &path);
    let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let suites = report.suites.into_iter().map(|report| SuiteToday {
        made: made.at(&report.ran_at),
        since: crate::inputs_check::since(&report.accepted, pieces_now),
        text: match &file {
            None => SuiteText::NotKnown,
            Some(file) => match file.iter().find(|s| is(&s.name, &report.suite.name)) {
                None => SuiteText::Gone,
                Some(now) if *now == report.suite => SuiteText::Same,
                Some(_) => SuiteText::Changed,
            },
        },
        report,
    });
    Today::Read(ReportToday {
        suites: suites.collect(),
        in_file: file.map(|file| file.into_iter().map(|s| s.name).collect()),
    })
}

/// The person's file of suites as it is, for where there is no report to hold
/// it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuitesFile {
    /// There is none.
    Missing,
    /// There is one, and it cannot be read.
    Unreadable,
    /// The names of its suites, in its order; none in one that holds no suite.
    Names(Vec<String>),
}

impl SuitesFile {
    /// It names a suite, so there is one that can be run again: with no file, one
    /// that cannot be read and one with no suite in it the command runs none.
    pub fn names_a_suite(&self) -> bool {
        matches!(self, SuitesFile::Names(names) if !names.is_empty())
    }
}

/// [`SuitesFile`] of `ledger`. It never fails.
pub fn suites_file(ledger: &Ledger) -> SuitesFile {
    let path = ledger.dir().join(DIR).join(SUITES_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SuitesFile::Missing,
        _ => match suites_now(ledger) {
            Some(suites) => SuitesFile::Names(suites.into_iter().map(|s| s.name).collect()),
            None => SuitesFile::Unreadable,
        },
    }
}

/// The suites of the person's file now, none when there is no file; `None`
/// when it cannot be read.
fn suites_now(ledger: &Ledger) -> Option<Vec<Suite>> {
    let path = ledger.dir().join(DIR).join(SUITES_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        _ => {}
    }
    let bytes = crate::ledger::read_regular(&path, MAX_SUITES_BYTES).ok()?;
    parse(std::str::from_utf8(&bytes).ok()?).ok()
}

/// The report's path in `ledger`.
pub fn report_path(ledger: &Ledger) -> PathBuf {
    ledger.dir().join(DIR).join(REPORT_FILE)
}

/// A log's path relative to [`DIR`].
pub fn log_rel(suite: &str, given: Given) -> String {
    format!("{LOGS_DIR}/{suite}/{}", given.log_name())
}

// ---- The words -------------------------------------------------------------

/// Said once in a call, before the first run: what "passes" means here.
pub const WHAT_PASSES_MEANS: &str = "\"passes\" means one thing here: your command ended with 0. \
                                     The tool does not read what your tests print and does not \
                                     count test cases";

/// Said once in a call: what a run has not.
pub const WHAT_A_RUN_HAS_NOT: &str = "each run is made in a fresh copy of the project, with no \
                                      network and no terminal; it can read nothing else of your \
                                      home folder, and write only in the copy, $HOME and $TMPDIR, \
                                      and in files named /tmp/diff.XXXXXXXX (macOS's `diff` needs \
                                      one)";

/// The stand-in, as the sentences name it.
const STAND_IN: &str = "the stand-in, a program that only fails";

/// `given`, as a sentence names it; `pieces` are those of the program as it
/// stands.
pub fn given_words(given: Given, pieces: Pieces) -> String {
    match given {
        Given::C => "the program all in C".into(),
        Given::StandIn => STAND_IN.into(),
        Given::AsItStands => crate::build_to::as_it_stands_words(pieces),
    }
}

/// "12.3 s", "4 min 05 s", "1 h 02 min".
pub fn time_words(seconds: f64) -> String {
    let whole = seconds.round() as u64;
    if whole < 60 {
        return format!("{seconds:.1} s");
    }
    if whole < 3600 {
        return format!("{} min {:02} s", whole / 60, whole % 60);
    }
    format!("{} h {:02} min", whole / 3600, whole % 3600 / 60)
}

/// "the run's 30 minutes were up", "the run's 1 minute was up": the limit is
/// the whole run's, its `first` lines included.
fn minutes_up(minutes: u32) -> String {
    format!(
        "the run's {} {} up",
        minutes_words(minutes),
        if minutes == 1 { "was" } else { "were" }
    )
}

/// "30 minutes", "1 minute".
fn minutes_words(minutes: u32) -> String {
    format!("{minutes} minute{}", if minutes == 1 { "" } else { "s" })
}

/// Said before a suite's first run: what is about to run, as the person's file
/// (which may have come with somebody else's project) has it.
pub fn what_it_runs(suite: &Suite) -> Vec<String> {
    let mut lines = vec!["this is what it runs:".to_string()];
    lines.extend(
        suite
            .first
            .iter()
            .map(|line| format!("  first: {}", crate::text::safe_line(line))),
    );
    lines.push(format!("  run: {}", crate::text::safe_line(&suite.run)));
    if let Some(program) = &suite.program {
        lines.push(format!("  program: {}", crate::text::safe_line(program)));
    }
    lines.extend(suite.env.iter().map(|(name, value)| {
        format!(
            "  env: {} = {}",
            crate::text::safe_line(name),
            crate::text::safe_line(value)
        )
    }));
    lines
}

/// Said before a run is made.
pub fn starting_words(suite: &Suite, given: Given, pieces: Pieces) -> String {
    format!(
        "running it with {} (at most {})…",
        given_words(given, pieces),
        minutes_words(suite.minutes)
    )
}

/// Said when a run ended.
pub fn ended_words(suite: &Suite, run: &RunReport, pieces: Pieces) -> String {
    let how = match &run.ended {
        Ended::Ended { code: 0 } => "passes (your command ended with 0)".to_string(),
        Ended::Ended { code } => format!("does not pass (your command ended with {code})"),
        Ended::OutOfTime => format!(
            "had not ended when {} and was stopped",
            minutes_up(suite.minutes)
        ),
        Ended::CouldNotBePrepared { line, code } => format!(
            "could not be prepared (the line `{}` ended with {code})",
            crate::text::safe_line(line)
        ),
        Ended::NotPreparedInTime { line } => format!(
            "could not be prepared (the line `{}` had not ended when {}, and was stopped)",
            crate::text::safe_line(line),
            minutes_up(suite.minutes)
        ),
        Ended::CouldNotBeStarted => "could not be started".to_string(),
    };
    format!(
        "with {}: {how}, {}",
        given_words(run.given, pieces),
        time_words(run.seconds)
    )
}

/// The last [`SHOWN_LINES`] lines of `log`, each as it may be shown on a
/// terminal, a long one cut.
pub fn last_lines(log: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(log);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(SHOWN_LINES)..]
        .iter()
        .map(|line| {
            let mut shown: String = crate::text::safe_line(line)
                .chars()
                .take(SHOWN_CHARS)
                .collect();
            if line.chars().count() > SHOWN_CHARS {
                shown.push('…');
            }
            shown
        })
        .collect()
}

/// What a suite came to, for a person: the first line says it, the others
/// say why and what to do. `ledger_rel` is the ledger folder, root-relative;
/// `last` the last lines of the log that explains it ([`explained_by`]).
pub fn verdict_lines(report: &SuiteReport, ledger_rel: &str, last: &[String]) -> Vec<String> {
    let suite = &report.suite;
    let file = file_in(ledger_rel);
    let tool = crate::runtime_view::tool_of(ledger_rel);
    let command = |c: &str| crate::runtime_view::command_line(c, tool);
    let log = |given: Given| format!("{ledger_rel}/{DIR}/{}", log_rel(&suite.name, given));
    let took = |given: Given| {
        report
            .run(given)
            .map_or_else(String::new, |r| time_words(r.seconds))
    };
    let stands = given_words(Given::AsItStands, report.counted());
    let mut lines = Vec::new();
    let explain = |lines: &mut Vec<String>, given: Given| {
        if last.is_empty() {
            lines.push("the run printed nothing".to_string());
        } else {
            lines.push(match last.len() {
                1 => "the last line of its log:".to_string(),
                n => format!("the last {n} lines of its log:"),
            });
            lines.extend(last.iter().map(|l| format!("  | {l}")));
        }
        lines.push(format!("its whole log: {}", log(given)));
    };
    match report.outcome {
        Outcome::Passes => {
            lines.push(format!(
                "PASSES. Your command passes with {stands}, in {}; with the program all in C it \
                 took {}. It does not pass with {STAND_IN}, so your tests do notice the program \
                 they are given",
                took(Given::AsItStands),
                took(Given::C)
            ));
            lines.extend(not_in_it(report, true));
        }
        Outcome::RustDoesNotPass => {
            let how = match report.run(Given::AsItStands).map(|r| &r.ended) {
                Some(Ended::OutOfTime) => format!(
                    "there it had not ended when {} and was stopped",
                    minutes_up(suite.minutes)
                ),
                Some(Ended::CouldNotBePrepared { line, code }) => format!(
                    "there the line `{}` ended with {code}, so your command was not run",
                    crate::text::safe_line(line)
                ),
                Some(Ended::NotPreparedInTime { line }) => format!(
                    "there the line `{}` had not ended when {} and was stopped, so your command \
                     was not run",
                    crate::text::safe_line(line),
                    minutes_up(suite.minutes)
                ),
                Some(Ended::Ended { code }) => {
                    format!(
                        "there it ended with {code}, after {}",
                        took(Given::AsItStands)
                    )
                }
                _ => String::new(),
            };
            lines.push(format!(
                "A FINDING. Your command passes with the program all in C, in {}, and does not \
                 pass with {stands}: {how}",
                took(Given::C)
            ));
            explain(&mut lines, Given::AsItStands);
            lines.push(format!(
                "the same command's log with the C, to lay beside it: {}",
                log(Given::C)
            ));
            if matches!(
                report.run(Given::AsItStands).map(|r| &r.ended),
                Some(Ended::OutOfTime | Ended::NotPreparedInTime { .. })
            ) {
                lines.push(format!(
                    "if it may only need longer, raise `minutes` for this suite in {file} (at \
                     most {})",
                    MINUTES.1
                ));
            }
            lines.push(format!(
                "to find the piece: put the input that test uses in {ledger_rel}/{}/ and run \
                 `{}`. A test that does not end the same way every time can do this too: run \
                 this again to see",
                crate::inputs_check::INPUTS_DIR,
                command("inputs check")
            ));
            lines.extend(not_in_it(report, false));
        }
        Outcome::NothingInRust => {
            lines.push(format!(
                "READY, NOTHING MORE TO COMPARE YET. Your command passes with the program all in \
                 C, in {}, and does not pass with {STAND_IN}, so your tests do notice the \
                 program they are given",
                took(Given::C)
            ));
            lines.push(if report.accepted.is_empty() {
                format!(
                    "no piece is in Rust yet: run `{}` again once you have accepted one",
                    command("own-tests run")
                )
            } else {
                format!(
                    "no piece's Rust builds now, so the program as it stands is the same C: \
                     verify {} to see why",
                    if report.accepted.len() == 1 {
                        "the piece"
                    } else {
                        "the pieces"
                    }
                )
            });
        }
        Outcome::CDoesNotPass => {
            let code = match report.run(Given::C).map(|r| &r.ended) {
                Some(Ended::Ended { code }) => *code,
                _ => 0,
            };
            lines.push(format!(
                "CANNOT JUDGE THE RUST. Your command does not pass here with the program all in \
                 C (it ended with {code}), so it was not run with the Rust and says nothing of it"
            ));
            explain(&mut lines, Given::C);
            lines.push(
                "what to check: does the command pass when you type it in the top folder of the \
                 project? Then it may need what a run here has not: the network, a terminal, a \
                 file of your home folder, or a place to write outside the copy, such as /tmp \
                 (tests that write to $TMPDIR instead work)"
                    .into(),
            );
            lines.push(format!(
                "a helper the tests need can be built by a line of `first` in {file}"
            ));
        }
        Outcome::StandInPasses => {
            lines.push(format!(
                "SAYS NOTHING OF THE RUST. Your command passes with {STAND_IN}, as with the C, \
                 so a pass would not show that your tests use the program they are given. It was \
                 not run with the Rust"
            ));
            lines.push(format!(
                "what to check: does {PROGRAM} stand where your test command takes the program's \
                 path, in {file}? The tests may build and run a program of their own instead"
            ));
            lines.push(format!(
                "its log with the stand-in: {}",
                log(Given::StandIn)
            ));
        }
        Outcome::StandInOutOfTime => {
            lines.push(format!(
                "CANNOT SAY WHETHER YOUR TESTS NOTICE THE PROGRAM. With {STAND_IN}, your command \
                 had not ended when {} and was stopped; with the program all in C it took {}. A \
                 command that waits for the program cannot be told from one that ignores it and \
                 is slow, so it was not run with the Rust, and nothing is said of it",
                minutes_up(suite.minutes),
                took(Given::C)
            ));
            explain(&mut lines, Given::StandIn);
            lines.push(format!(
                "what to do: a test that waits without end for a program that fails needs a \
                 limit of its own, or is left out of this command. If the command only needs \
                 longer, raise `minutes` for this suite in {file} (at most {})",
                MINUTES.1
            ));
        }
        Outcome::NotPrepared => {
            let (given, line, code) = report
                .runs
                .iter()
                .find_map(|r| match &r.ended {
                    Ended::CouldNotBePrepared { line, code } => {
                        Some((r.given, line.as_str(), Some(*code)))
                    }
                    Ended::NotPreparedInTime { line } => Some((r.given, line.as_str(), None)),
                    _ => None,
                })
                .unwrap_or((Given::C, "", None));
            lines.push(format!(
                "COULD NOT BE PREPARED. With {}, the line `{}` {}, so your command was not run, \
                 and nothing is said of the Rust",
                given_words(given, report.counted()),
                crate::text::safe_line(line),
                match code {
                    Some(code) => format!("ended with {code}"),
                    None => format!(
                        "had not ended when {} and was stopped",
                        minutes_up(suite.minutes)
                    ),
                }
            ));
            explain(&mut lines, given);
            lines.push(match (given, code) {
                (Given::StandIn, Some(_)) => format!(
                    "that line ended with 0 with the C, so it seems to use the program under \
                     test: write it into `run`, before your command and joined to it with `&&`, \
                     in {file}"
                ),
                (Given::StandIn, None) => format!(
                    "that line ended with 0 with the C, so it seems to wait for the program under \
                     test: give it a limit of its own and write it into `run`, before your command \
                     and joined to it with `&&`, in {file}"
                ),
                (_, Some(_)) => {
                    format!("mend that line of `first` in {file}, then run this again")
                }
                (_, None) => format!(
                    "mend that line of `first` in {file}, or raise `minutes` for this suite (at \
                     most {}), then run this again",
                    MINUTES.1
                ),
            });
        }
        Outcome::OutOfTime => {
            lines.push(format!(
                "OUT OF TIME. With the program all in C your command had not ended when {} and \
                 was stopped, with every process it had started. It was not run with the Rust, \
                 and nothing is said of it",
                minutes_up(suite.minutes)
            ));
            explain(&mut lines, Given::C);
            lines.push(format!(
                "raise `minutes` for this suite in {file} (at most {}), or give a shorter command",
                MINUTES.1
            ));
        }
        Outcome::NotStarted => {
            let given = report.runs.last().map_or(Given::C, |r| r.given);
            lines.push(format!(
                "COULD NOT BE STARTED. With {} the confinement did not start your command, so \
                 nothing is said of the Rust",
                given_words(given, report.counted())
            ));
            explain(&mut lines, given);
        }
    }
    lines
}

/// Why a result is taken out of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotKept {
    /// It came with the project.
    CameWith,
    /// It is not known to have been made on this computer.
    NotKnown,
    /// Its suite is no longer in the person's file.
    Gone,
}

/// Said of a result that is taken out of the report: what it was, its day,
/// and why it is not kept.
pub fn not_kept_words(suite: &SuiteReport, why: NotKept) -> String {
    let day = safe_line(suite.ran_at.get(..10).unwrap_or("no date"));
    let was = match suite.outcome {
        Outcome::Passes => "it passed",
        Outcome::RustDoesNotPass => "it did not pass with the Rust",
        Outcome::NothingInRust => "it was ready, with no piece's Rust in the program",
        Outcome::CDoesNotPass => "it did not pass with the C",
        Outcome::StandInPasses => "it passed with a program that only fails",
        Outcome::StandInOutOfTime => "it had not ended with a program that only fails",
        Outcome::NotPrepared => "it could not be prepared",
        Outcome::OutOfTime => "it ran out of time with the C",
        Outcome::NotStarted => "it could not be started",
    };
    let c = match (suite.outcome, without_rust(suite).as_slice()) {
        (Outcome::Passes | Outcome::RustDoesNotPass, [one]) => {
            format!(", without the Rust of {}", safe_line(one))
        }
        (Outcome::Passes | Outcome::RustDoesNotPass, [_, _, ..]) => {
            format!(", without the Rust of {} pieces", without_rust(suite).len())
        }
        _ => String::new(),
    };
    let why = match why {
        NotKept::CameWith => "came with this project".to_string(),
        NotKept::NotKnown => "is not known to have been made on this computer".to_string(),
        NotKept::Gone => format!("is of a suite that is no longer in {SUITES_FILE}"),
    };
    format!("its earlier result ({was}{c}, {day} UTC) {why}, so it is not kept")
}

/// The accepted pieces of `report` whose C was used.
fn without_rust(report: &SuiteReport) -> Vec<&str> {
    let c = report.accepted.iter().filter(|p| p.in_use != "rust");
    c.map(|p| p.unit.as_str()).collect()
}

/// The accepted pieces whose C was used because their Rust does not build
/// now: a pass, or a finding, says nothing of them.
fn not_in_it(report: &SuiteReport, passes: bool) -> Option<String> {
    let c = without_rust(report);
    let (first, more) = c.split_first()?;
    Some(format!(
        "{first}{}: accepted, but the Rust does not build now, so the C was used and this {} \
         says nothing of that Rust (verify to see why)",
        match more.len() {
            0 => String::new(),
            n => format!(" and {n} more"),
        },
        if passes { "pass" } else { "finding" }
    ))
}

/// The run whose log explains `outcome`, when one does.
pub fn explained_by(outcome: Outcome, runs: &[RunReport]) -> Option<Given> {
    match outcome {
        Outcome::Passes | Outcome::NothingInRust | Outcome::StandInPasses => None,
        // The last run made is the one that decided it.
        _ => runs.last().map(|r| r.given),
    }
}

/// Said of a tool that is a library (`l-…`): nothing is built and nothing
/// run. `None` for a program.
pub fn library_refusal(tool: Option<&str>) -> Option<String> {
    let tool = tool.filter(|t| t.starts_with("l-"))?;
    Some(format!(
        "{tool} is a library: it has no program to give to your tests, so nothing was run. The \
         page docs/topics/own-tests.md says how to link a library's tests against the Rust (\"A \
         library: link its tests against the Rust\")"
    ))
}

/// Where there is no confinement: nothing is run, and no switch changes it.
pub const NO_CONFINEMENT: &str = "this computer has no confinement for the tool to run your tests \
                                  in (it needs macOS and its sandbox-exec), so nothing was run. \
                                  `harness build --to <folder>` hands you the two programs to run \
                                  them on yourself";

/// What `harness own-tests init` writes: every line of a suite is there to
/// uncomment, so nothing runs before the person wrote it.
pub const STARTER: &str = r#"schema_version = 1
# Your project's own tests, run by `harness own-tests run`: first with your program all in C,
# then with a stand-in that only fails (to see that the tests notice what they are given), then
# with the program as it stands, with the pieces you accepted in Rust.
#
# Write one [[suite]] for each test command (at most 8). {program} stands for the path of the
# program under test: write it where your tests take that path.
#
# Each run is made in a fresh copy of the project, with no network and no terminal. It can read
# nothing else of your home folder, and it can write only in that copy, in $HOME and $TMPDIR, and
# in files named /tmp/diff.XXXXXXXX (macOS's `diff` needs one).
#
# [[suite]]
# name = "cli"                          # a plain name
# run = "sh tests/run.sh {program}"     # the test command, one line, as you type it in the project
# first = ["make -C tests helper"]      # if needed: lines run before it, at most 8
# program = "wordcount"                 # if needed: the file name the program is given
# env = { WORDCOUNT = "{program}" }     # if needed: what your tests read from the environment
# minutes = 30                          # how long one run may take, 1 to 240 (30 when not said)
"#;

#[cfg(test)]
mod tests;
