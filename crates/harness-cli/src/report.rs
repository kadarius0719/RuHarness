//! Where the CLI's stdout goes (docs/CLI-HARDENING.md §4): human lines as
//! always, or — under the global `--json` flag — a newline-delimited stream
//! of `ruharness-events` objects, one compact JSON object per line and
//! nothing else on stdout. Human logs and errors stay on stderr in both
//! modes. Events are a courtesy for a live consumer: every value they carry
//! is the ledger's own, and the ledger stays the truth.

use serde::Serialize;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

/// `schema` of the events stream.
pub const EVENTS_SCHEMA_NAME: &str = "ruharness-events";
/// Its version: additive changes never bump it.
pub const EVENTS_SCHEMA_VERSION: u64 = 1;

/// Whether stdout carries events (`--json`) or human lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Human lines, as before.
    Human,
    /// NDJSON events only.
    Json,
}

static MODE: OnceLock<Mode> = OnceLock::new();
/// The command line after the program name, without `--json`.
static ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// Remember the command line (after the program name, without `--json`).
pub fn set_args(args: Vec<String>) {
    let _ = ARGS.set(args);
}

/// The command line as [`set_args`] recorded it.
pub fn args() -> &'static [String] {
    ARGS.get().map(Vec::as_slice).unwrap_or(&[])
}

/// `s` as one POSIX shell word: unchanged when it is made only of safe
/// characters, else single-quoted (`'` → `'\''`).
pub fn shell_quote(s: &str) -> String {
    let safe = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}
/// Serialises whole-line writes across threads (`bench --jobs`).
static STDOUT: Mutex<()> = Mutex::new(());

/// Choose the mode once, at startup. A second call is ignored.
pub fn init(mode: Mode) {
    let _ = MODE.set(mode);
}

/// The mode in force (human until [`init`]).
pub fn mode() -> Mode {
    MODE.get().copied().unwrap_or(Mode::Human)
}

/// Write one line to stdout, ignoring EPIPE (`harness … | head` must exit
/// with a documented code, not a broken-pipe panic; a consumer that went
/// away does not stop a run the ledger will record anyway).
fn write_line(line: &str) {
    let _guard = STDOUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(line.as_bytes());
    let _ = stdout.write_all(b"\n");
    let _ = stdout.flush();
}

/// `text` for a terminal: every control character but a newline or a tab
/// shown as `?` (review T2) — target files (a features.toml key, a plan's
/// parse error) reach human lines, and an escape sequence in them must not
/// drive the person's terminal. The JSON mode escapes the same characters
/// as `\uXXXX` (`harness_core::text::json_safe`).
pub fn terminal_safe(text: &str) -> String {
    text.chars()
        .map(|c| {
            if harness_core::text::unsafe_to_show(c) && c != '\n' && c != '\t' {
                '?'
            } else {
                c
            }
        })
        .collect()
}

/// The human lines held back instead of printed, in order, while
/// [`hold`] is in force (`harness demo` without `--all`); `None`: none are.
static HELD: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// From now on, hold the human lines [`line`] and [`human_line`] would
/// print, in order, until [`take_held`] hands them out; [`shown`] lines are
/// printed still. Human output only: under `--json` nothing is held.
/// `harness demo` alone turns it on, to keep its story on one screen.
pub fn hold() {
    if mode() == Mode::Human {
        *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
    }
}

/// The lines held back since the last call, in order (none when nothing
/// is held).
pub fn take_held() -> Vec<String> {
    HELD.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .map(std::mem::take)
        .unwrap_or_default()
}

/// Print a human line, or hold it back while [`hold`] is in force.
fn write_human(text: &str) {
    let safe = terminal_safe(text);
    if let Some(held) = HELD.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        held.push(safe);
        return;
    }
    write_line(&safe);
}

/// A human line: printed with [`terminal_safe`] (or held back, see
/// [`hold`]), or wrapped in a `message` event.
pub fn line(text: String) {
    match mode() {
        Mode::Human => write_human(&text),
        Mode::Json => event(&Message {
            k: "message",
            text: &text,
        }),
    }
}

/// [`line`], never held back: a line the person sees even while the
/// demo holds the steps' own lines (the demo's, a run's result per piece).
pub fn shown(text: String) {
    match mode() {
        Mode::Human => write_line(&terminal_safe(&text)),
        Mode::Json => line(text),
    }
}

/// A line for a person at a terminal only: printed as [`line`] prints (or
/// held back, see [`hold`]), and nothing at all under `--json`, so the
/// cockpit and the chat's server, which always read `--json`, never see it.
pub fn human_line(text: String) {
    if mode() == Mode::Human {
        write_human(&text);
    }
}

/// An event: one compact JSON object on stdout under `--json`; nothing in
/// human mode (the command prints its own lines).
pub fn event(ev: &impl Serialize) {
    if mode() != Mode::Json {
        return;
    }
    match event_json(ev) {
        Ok(json) => write_line(&json),
        Err(e) => eprintln!("events: cannot serialize an event: {e}"),
    }
}

/// One event as its line of JSON, escaped by `harness_core::text::json_safe`
/// (the cockpit's log is escaped the same way).
fn event_json(ev: &impl Serialize) -> serde_json::Result<String> {
    serde_json::to_string(ev).map(|json| harness_core::text::json_safe(&json))
}

#[derive(Serialize)]
struct Message<'a> {
    k: &'static str,
    text: &'a str,
}

/// The stream's first line.
#[derive(Serialize)]
pub struct Header<'a> {
    /// `header`.
    pub k: &'static str,
    /// [`EVENTS_SCHEMA_NAME`].
    pub schema: &'static str,
    /// [`EVENTS_SCHEMA_VERSION`].
    pub schema_version: u64,
    /// The subcommand.
    pub command: &'a str,
    /// Its positional/flag arguments as given.
    pub args: &'a [String],
    /// This process.
    pub pid: u32,
    /// The harness build.
    pub harness: &'static str,
}

/// Emit the header for `command` with `args`.
pub fn header(command: &str, args: &[String]) {
    event(&Header {
        k: "header",
        schema: EVENTS_SCHEMA_NAME,
        schema_version: EVENTS_SCHEMA_VERSION,
        command,
        args,
        pid: std::process::id(),
        harness: env!("CARGO_PKG_VERSION"),
    });
}

/// The stream's last line.
#[derive(Serialize)]
pub struct ResultEvent<'a> {
    /// `result`.
    pub k: &'static str,
    /// The shell-visible exit code (128+N on signal death).
    pub exit: i32,
    /// The signal the harness dies by, when it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal: Option<&'a str>,
}

/// Emit the `result` line.
pub fn result(exit: i32, signal: Option<&str>) {
    event(&ResultEvent {
        k: "result",
        exit,
        signal,
    });
}

/// The machine kind of a failed command's error: from the typed
/// `harness_core::Error` variants, never from prose.
pub fn error_kind(e: &anyhow::Error) -> &'static str {
    match e.downcast_ref::<harness_core::Error>() {
        Some(harness_core::Error::Locked { .. }) => harness_core::error::ERROR_KIND_LOCKED,
        Some(harness_core::Error::Stale { .. }) => "stale",
        Some(harness_core::Error::Awaiting { .. }) => "awaiting",
        Some(harness_core::Error::Interrupted) => harness_core::error::ERROR_KIND_INTERRUPTED,
        Some(harness_core::Error::AnswerUnused { .. }) => "answer-unused",
        Some(harness_core::Error::AnswerRefused { .. }) => "answer-refused",
        _ => "harness",
    }
}

#[derive(Serialize)]
struct ErrorEvent<'a> {
    k: &'static str,
    kind: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    holder: Option<&'a harness_core::ledger::Holder>,
}

/// Emit the `error` event for a failed command (the human text goes to
/// stderr by the caller).
pub fn error(e: &anyhow::Error) {
    let holder = match e.downcast_ref::<harness_core::Error>() {
        Some(harness_core::Error::Locked { holder }) => holder.as_ref(),
        _ => None,
    };
    event(&ErrorEvent {
        k: "error",
        kind: error_kind(e),
        message: format!("{e:#}"),
        holder,
    });
}

/// `awaiting`: the `external` hand-off wants a response file.
#[derive(Serialize)]
pub struct Awaiting<'a> {
    /// `awaiting`.
    pub k: &'static str,
    /// The attempt being resumed (`None` for triage).
    pub attempt: Option<&'a str>,
    /// The response file the next run picks up.
    pub path: String,
    /// The command that resumes it, as a human would type it (shell-quoted;
    /// it omits global flags such as `--json`).
    pub resume: String,
    /// This run's command line after the program name, without `--json`
    /// and without `--answer`/`--answer-key` (an answer is filed once) —
    /// what a client re-runs (with its own global flags) instead of parsing
    /// `resume`.
    pub args: Vec<String>,
    /// The pending request's trace key (`<key>.request.json` beside the
    /// response file), when it names one — what `harness migrate
    /// --answer-key` and harness-mcp's `harness_request` take.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_key: Option<String>,
}

/// [`args`] without `--answer`/`--answer-key` (attached `=value` or as the
/// next word): the command line that resumes a run, answer or not.
pub fn args_without_answer() -> Vec<String> {
    without_answer(args())
}

/// `args` without `--answer`/`--answer-key`/`--answer-bytes` (attached or as
/// the next word).
pub fn without_answer(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for arg in args {
        if skip {
            skip = false;
            continue;
        }
        if arg == "--answer" || arg == "--answer-key" || arg == "--answer-bytes" {
            skip = true;
            continue;
        }
        if arg.starts_with("--answer=")
            || arg.starts_with("--answer-key=")
            || arg.starts_with("--answer-bytes=")
        {
            continue;
        }
        out.push(arg.clone());
    }
    out
}

/// The trace key named by a hand-off's response path (`<key>.response.json`).
pub fn request_key_of(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let key = name.strip_suffix(".response.json")?;
    harness_core::traces::is_trace_key(key).then(|| key.to_string())
}

/// `check`: one oracle check of a verdict.
#[derive(Serialize)]
pub struct CheckEvent<'a> {
    /// `check`.
    pub k: &'static str,
    /// The unit.
    pub unit: &'a str,
    /// Check name.
    pub name: &'a str,
    /// Passed.
    pub passed: bool,
    /// Its detail, verbatim.
    pub detail: &'a str,
}

/// `verdict`: a verdict was stored.
#[derive(Serialize)]
pub struct VerdictEvent<'a> {
    /// `verdict`.
    pub k: &'static str,
    /// The unit.
    pub unit: &'a str,
    /// Green.
    pub green: bool,
    /// Where it was stored.
    pub path: String,
}

/// Emit one `check` per oracle check of `verdict` (no `verdict` line: for
/// a verdict that is NOT stored, e.g. a rolled-back promotion's).
pub fn checks(unit: &str, verdict: &harness_core::Verdict) {
    if mode() != Mode::Json {
        return;
    }
    for c in &verdict.checks {
        event(&CheckEvent {
            k: "check",
            unit,
            name: &c.name,
            passed: c.passed,
            detail: &c.detail,
        });
    }
}

/// Emit one `check` per oracle check and the `verdict` line — only after
/// the verdict was stored at `path`.
pub fn verdict(unit: &str, verdict: &harness_core::Verdict, path: &std::path::Path) {
    if mode() != Mode::Json {
        return;
    }
    checks(unit, verdict);
    event(&VerdictEvent {
        k: "verdict",
        unit,
        green: verdict.green,
        path: path.display().to_string(),
    });
}

/// `attempt`: a run ended (or a recorded attempt was verified).
#[derive(Serialize)]
pub struct AttemptEvent<'a> {
    /// `attempt`.
    pub k: &'static str,
    /// The unit.
    pub unit: &'a str,
    /// The attempt id.
    pub id: &'a str,
    /// Its outcome.
    pub outcome: &'a str,
    /// Provider profile.
    pub provider: &'a str,
    /// Model string.
    pub model: &'a str,
    /// Whether it is promoted (after this command).
    pub promoted: bool,
    /// Why it was or was not promoted (courtesy; the ledger has the flag).
    pub promotion: &'a str,
}

/// `promote`: a promotion ended.
#[derive(Serialize)]
pub struct PromoteEvent<'a> {
    /// `promote`.
    pub k: &'static str,
    /// The unit.
    pub unit: &'a str,
    /// The attempt.
    pub attempt: &'a str,
    /// `verified` or `rolled-back`.
    pub result: &'static str,
}

/// `turn-start` / `turn-end`, from the trajectory's progress hook.
#[derive(Serialize)]
struct TurnStart<'a> {
    k: &'static str,
    unit: &'a str,
    attempt: &'a str,
    index: usize,
    kind: &'a str,
    request_key: &'a str,
}

#[derive(Serialize)]
struct TurnEnd<'a> {
    k: &'static str,
    unit: &'a str,
    attempt: &'a str,
    index: usize,
    #[serde(flatten)]
    turn: &'a harness_core::attempts::Turn,
}

/// The progress sink installed under `--json`: turn events, verbatim.
pub struct Progress;

impl harness_llm::Progress for Progress {
    fn turn_start(&self, unit: &str, attempt: &str, index: usize, kind: &str, request_key: &str) {
        event(&TurnStart {
            k: "turn-start",
            unit,
            attempt,
            index,
            kind,
            request_key,
        });
    }

    fn turn_end(
        &self,
        unit: &str,
        attempt: &str,
        index: usize,
        turn: &harness_core::attempts::Turn,
    ) {
        event(&TurnEnd {
            k: "turn-end",
            unit,
            attempt,
            index,
            turn,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_human_line_never_carries_a_control_sequence() {
        assert_eq!(
            terminal_safe("key `a\u{7}b\u{1b}[31mRED\u{1b}]0;x\u{7}` \u{9b}2J\u{7f}"),
            "key `a?b?[31mRED?]0;x?` ?2J?"
        );
        assert_eq!(terminal_safe("two\nlines\tand é"), "two\nlines\tand é");
    }

    /// `--json` escapes every character a terminal must not be handed raw:
    /// DEL, a C1 control (U+0085), a bidi override (U+202E), a tag character
    /// past U+FFFF — and the line still reads back as the same text.
    #[test]
    fn json_events_escape_every_unsafe_character() {
        let text = "a\u{7f}b\u{85}c\u{202e}d\u{e0041}e\u{1b}f é";
        let json = event_json(&Message { k: "message", text }).expect("json");
        assert_eq!(
            json,
            r#"{"k":"message","text":"a\u007fb\u0085c\u202ed\udb40\udc41e\u001bf é"}"#
        );
        assert!(!json.chars().any(harness_core::text::unsafe_to_show));
        let back: serde_json::Value = serde_json::from_str(&json).expect("reads back");
        assert_eq!(back["text"], text);
    }

    /// An `awaiting` event's `args` never carry the answer (§R4 CE-14):
    /// neither attached nor as the next word, whatever else is kept.
    #[test]
    fn the_answer_flags_are_dropped_in_both_spellings() {
        let args: Vec<String> = [
            "harness",
            "--json",
            "migrate",
            "u1",
            "--answer",
            "/tmp/a.txt",
            "--requester=chat",
            "--answer-key",
            "0123abcd",
            "--answer=/tmp/b.txt",
            "--answer-key=fedcba98",
            "--answer-bytes",
            "12",
            "--answer-bytes=34",
            "--steer=--answer",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            without_answer(&args),
            [
                "harness",
                "--json",
                "migrate",
                "u1",
                "--requester=chat",
                "--steer=--answer"
            ]
        );
        assert_eq!(
            request_key_of(std::path::Path::new(
                "/t/traces/chat/0123abcd.response.json"
            )),
            Some("0123abcd".to_string())
        );
        assert_eq!(
            request_key_of(std::path::Path::new("/t/traces/NOTAKEY1.response.json")),
            None
        );
    }
}
