//! The activity panel's plain-language narration
//! (docs/COCKPIT-WRAPPER-DESIGN.md §6.1): a stateful [`Narrator`] fed the
//! run's argv and every event of its `ruharness-events` stream says what the
//! running command is doing now, and — once it is reaped — how it ended.
//! Every value it quotes is untrusted: the view filters it for display.

use crate::events::Event;
use harness_core::error::{ERROR_KIND_INTERRUPTED, ERROR_KIND_LOCKED, EXIT_RED};
use std::ffi::OsString;
use std::time::Duration;

/// A check's name in words (the raw name stays in the details): one rule,
/// shared with `harness demo`.
pub use harness_core::verdict::check_words;

/// What a check proves, in one sentence, for the checks overlay (fix 22 of
/// the newcomer walk); `None` for a name it does not know.
pub fn check_proves(name: &str) -> Option<&'static str> {
    Some(match name {
        "symbol-set" => {
            "The Rust offers the same functions and shared variables, under the same names, as \
             the C it replaces."
        }
        "capabilities" => {
            "The Rust reaches for nothing the C does not: no files, environment, clock, network \
             or other programs."
        }
        "driver-shape" => {
            "The test program cannot tell the C from the Rust, so the two are compared fairly."
        }
        "rust-build" => "The Rust compiles, built the way the judge builds it.",
        "differential-driver" => {
            "The test program prints the same on the C and on the Rust, byte for byte."
        }
        "sanitizers" => {
            "The C side, run under memory checkers, shows no hidden fault the comparison relies on."
        }
        "sanitizers-rust" => {
            "The test program linked with the Rust, run under memory checkers, gives back no \
             block twice, too early or that C never handed out."
        }
        "boundary" => "Where the C calls the Rust, the Rust touches no memory the C did not.",
        n if n.starts_with("whole-program") => {
            "The whole program, with this Rust inside, prints and ends as the all-C program does."
        }
        n if n.starts_with("feature:") => {
            "Your scenario prints and ends the same with this Rust as with the C."
        }
        _ => return None,
    })
}

/// Why a check did not run, for a check the oracle records as not run (an
/// unconfigured whole-program check, recorded `passed: true`): `verify`'s
/// own screen line ([`harness_oracle::check_screen_line`]) decides, so the
/// cockpit and the CLI never disagree, and the sentence is the CLI's
/// ("not configured for this target (…)", with the way to turn it on; for
/// the mapped tool `tool`, where the CLI names its `project accept`
/// command, the screen names the run dialog). `None` for a check that ran.
pub fn not_run_why(name: &str, passed: bool, detail: &str, tool: Option<&str>) -> Option<String> {
    let line = harness_oracle::check_screen_line(
        &harness_core::verdict::Check {
            name: name.into(),
            passed,
            detail: detail.into(),
        },
        tool,
    );
    let rest = line.strip_prefix("[SKIP] ")?;
    // A mapped tool: the CLI's way out is a command; the screen's is the
    // run dialog, by its name.
    if let Some(t) = tool {
        return Some(format!(
            "{} (turn it on: {})",
            harness_oracle::WHOLE_PROGRAM_NOT_CONFIGURED,
            crate::model::run_step(t)
        ));
    }
    Some(
        rest.split_once("not run: ")
            .map_or(rest, |(_, why)| why)
            .to_string(),
    )
}

/// "1 not run (whole-program: not configured …)" for the checks that did
/// not run, each `(name, why)`; empty when every check ran.
pub fn not_run_words(not_run: &[(String, String)]) -> String {
    if not_run.is_empty() {
        return String::new();
    }
    // A check not configured is "not set up", by its name in words; the
    // `c` details keep the CLI's sentence (fix pass, item 10).
    let (unset, other): (Vec<_>, Vec<_>) = not_run
        .iter()
        .partition(|(_, why)| why.starts_with("not configured"));
    let mut parts = Vec::new();
    if !unset.is_empty() {
        let names: Vec<String> = unset.iter().map(|(n, _)| n.replace('-', " ")).collect();
        parts.push(format!("{} not set up ({})", unset.len(), names.join(", ")));
    }
    if !other.is_empty() {
        let each: Vec<String> = other
            .iter()
            .map(|(name, why)| format!("{name}: {why}"))
            .collect();
        parts.push(format!("{} not run ({})", other.len(), each.join("; ")));
    }
    parts.join(", ")
}

/// A turn's result in words.
pub fn result_words(result: &str) -> String {
    match result {
        "green" => "passed".into(),
        "format" => "the reply was not in the expected form".into(),
        "check" => "a check failed".into(),
        "build" => "the Rust did not build".into(),
        "oracle" => "the outputs differ from C".into(),
        "crash-timeout" => "it crashed or timed out".into(),
        "truncated" => "the reply was cut off".into(),
        "blocked" => "the safety scan refused it".into(),
        other => other.into(),
    }
}

/// `41 s`, `2 min 5 s`.
pub fn elapsed_words(d: Duration) -> String {
    let s = d.as_secs();
    if s < 60 {
        format!("{s} s")
    } else {
        format!("{} min {} s", s / 60, s % 60)
    }
}

/// The piece of a `verify --behind` line "verify: u-lorem (1 of 3)", and
/// `None` for any other line.
fn sweep_piece(line: &str) -> Option<&str> {
    let (unit, count) = line.strip_prefix("verify: ")?.split_once(" (")?;
    let (i, n) = count.strip_suffix(')')?.split_once(" of ")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (!unit.is_empty() && !unit.contains(' ') && digits(i) && digits(n)).then_some(unit)
}

/// How many pieces a line of `verify --behind` names that no re-check
/// settles: "verify: passed over: …", "verify: u-a still needs this: …", or
/// the head of its list, "verify: 2 pieces in Rust need something else
/// first:".
fn sweep_waits(line: &str) -> usize {
    let Some(said) = line.strip_prefix("verify: ") else {
        return 0;
    };
    if said.starts_with("passed over: ") || said.contains(" still needs this: ") {
        return 1;
    }
    let head = said
        .strip_suffix(" in Rust needs something else first:")
        .or_else(|| said.strip_suffix(" in Rust need something else first:"));
    head.and_then(|h| h.split(' ').next()?.parse().ok())
        .unwrap_or(0)
}

/// How the run ended, for the idle line and the `[Try again]` offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Exit 0.
    Done,
    /// Exit 10: the oracle said red.
    Red,
    /// Paused on a hand-off.
    Paused,
    /// Refused because another command held the writer lock.
    Locked,
    /// Refused (exit 1) for another reason.
    Refused,
    /// Stopped by a signal, or interrupted.
    Stopped,
    /// Anything else.
    Other,
}

/// See the module docs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrator {
    /// The act in words ("Re-check u-lib").
    pub label: String,
    subcommand: String,
    model: Option<String>,
    steer: bool,
    /// A run for the chat (`--requester=chat`): its hand-offs are the
    /// chat's to answer (docs/CHAT-PANE-DESIGN.md §3.4).
    chat: bool,
    turn: Option<u64>,
    step: String,
    checks: Vec<(String, bool)>,
    /// The checks that did not run: name, why (the CLI's words).
    not_run: Vec<(String, String)>,
    verdict: Option<String>,
    awaited: bool,
    awaited_path: Option<String>,
    error: Option<(String, String)>,
    last_message: Option<String>,
    locked_by: Option<String>,
    /// The perf rows this run wrote.
    perf_rows: usize,
    /// The row a `perf run` is measuring now, from its progress lines.
    perf_on: Option<crate::speed::InProgress>,
    /// A `verify --behind` run: one verdict per piece it re-checks.
    sweep: bool,
    /// A `gen-driver --measure-again` run: a test program measured, not made.
    measures_test: bool,
    /// The piece a `verify --behind` run is on (its "(1 of 3)" line), and
    /// the one whose verdict was red.
    sweep_on: Option<String>,
    /// It said that it stopped at that piece.
    sweep_ended_early: bool,
    /// The pieces it named that no re-check settles: passed over, left, or
    /// checked and still in need of something. It ends with exit 1 for them
    /// alone, which is no failure of the run.
    sweep_waiting: usize,
    /// A real-inputs check's counts, from its `inputs-check` event.
    inputs: Option<InputsCounts>,
    /// A write of the Rust program: what its events said.
    export: ExportSeen,
    /// The mapped tool it runs on (`--tool=<id>`), for the way a check that
    /// did not run is turned on.
    tool: Option<String>,
}

/// What a write of the Rust program (`export`) said in its events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ExportSeen {
    /// The folder written (its `export` event's `dir`).
    dir: Option<String>,
    /// A sample check that failed (an `export-check` that did not pass).
    sample_differs: bool,
}

/// The counts a real-inputs check's `inputs-check` event reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputsCounts {
    /// Runs in all.
    pub runs: u64,
    /// Same result on both programs.
    pub identical: u64,
    /// Different results.
    pub different: u64,
    /// The program with the Rust pieces linked.
    pub linked: bool,
}

/// The counts of a real-inputs check's `inputs-check` event line.
fn inputs_counts(line: &str) -> Option<InputsCounts> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let n = |key: &str| v.get(key).and_then(serde_json::Value::as_u64);
    Some(InputsCounts {
        runs: n("runs")?,
        identical: n("identical")?,
        different: n("different")?,
        linked: v.get("linked").and_then(serde_json::Value::as_bool)?,
    })
}

/// The person's home folder (`HOME`), for paths said with `~`.
fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from)
}

/// `text` with every path under the home folder said with `~`
/// (`/Users/p/x-rust is not empty` → `~/x-rust is not empty`).
fn tilde_in(text: &str) -> String {
    let Some(home) = home().and_then(|h| h.to_str().map(str::to_string)) else {
        return text.to_string();
    };
    let home = format!("{}/", home.trim_end_matches('/'));
    if home == "/" {
        return text.to_string();
    }
    text.split(' ')
        .map(|word| match word.strip_prefix(home.as_str()) {
            Some(rest) => format!("~/{rest}"),
            None => word.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn arg_value(argv: &[OsString], flag: &str) -> Option<String> {
    argv.iter().find_map(|a| {
        a.to_string_lossy()
            .strip_prefix(flag)
            .and_then(|rest| rest.strip_prefix('='))
            .map(str::to_string)
    })
}

/// The start of what a command says that paused for the chat's answer; the turn
/// follows.
const PAUSED: &str = "Paused: the chat answers ";

/// `last`, a command's last words ([`Narrator::last`]), once the chat it paused
/// for is gone: `Migrate u-cache (asked in chat) — Paused at turn 1 and did not go
/// on (3 s)`. `None` for any other words.
pub fn pause_over(last: &str) -> Option<String> {
    let (head, rest) = last.split_once(PAUSED)?;
    let (turn, took) = rest.split_once(" (")?;
    let at = match turn {
        "its turn" => String::new(),
        turn => format!(" at {turn}"),
    };
    Some(format!("{head}Paused{at} and did not go on ({took}"))
}

impl Narrator {
    /// A narrator for the run of `argv` (`harness --json <subcommand> …`).
    pub fn new(label: &str, argv: &[OsString]) -> Narrator {
        let subcommand = argv
            .iter()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .find(|a| !a.starts_with('-'))
            .unwrap_or_default();
        let step = match subcommand.as_str() {
            "verify" | "promote" => {
                "Running the judge… (the checks are reported when it finishes)".into()
            }
            _ => "Starting…".into(),
        };
        Narrator {
            label: label.to_string(),
            model: arg_value(argv, "--model"),
            steer: argv
                .iter()
                .any(|a| a.to_string_lossy().starts_with("--steer=")),
            chat: argv.iter().any(|a| a == "--requester=chat"),
            turn: None,
            step,
            checks: Vec::new(),
            not_run: Vec::new(),
            verdict: None,
            awaited: false,
            awaited_path: None,
            error: None,
            last_message: None,
            locked_by: None,
            perf_rows: 0,
            perf_on: None,
            sweep: subcommand == "verify" && argv.iter().any(|a| a == "--behind"),
            measures_test: argv.iter().any(|a| a == "--measure-again"),
            sweep_on: None,
            sweep_ended_early: false,
            sweep_waiting: 0,
            inputs: None,
            export: ExportSeen::default(),
            tool: arg_value(argv, "--tool"),
            subcommand,
        }
    }

    /// What the command is doing now.
    pub fn step(&self) -> &str {
        &self.step
    }

    /// The row a `perf run` is measuring now (its side, workload and
    /// progress), from its lines; `None` between rows.
    pub fn perf_on(&self) -> Option<&crate::speed::InProgress> {
        self.perf_on.as_ref()
    }

    /// The checks this run reported, in order.
    pub fn checks(&self) -> &[(String, bool)] {
        &self.checks
    }

    /// One event of the run.
    pub fn on_event(&mut self, event: &Event) {
        match event {
            // The real-inputs check's progress and counts (its own kinds).
            Event::Other { k, line } if self.subcommand == "inputs" => {
                if k == "inputs-progress" {
                    let v: Option<serde_json::Value> = serde_json::from_str(line).ok();
                    let n = |key: &str| {
                        v.as_ref()
                            .and_then(|v| v.get(key))
                            .and_then(serde_json::Value::as_u64)
                    };
                    if let (Some(done), Some(of)) = (n("done"), n("of")) {
                        self.step = format!(
                            "{} of {}",
                            harness_core::inputs_check::thousands(done),
                            crate::inputs::runs_count(of)
                        );
                    }
                } else if k == "inputs-check" {
                    self.inputs = inputs_counts(line);
                }
            }
            // A write of the Rust program: its folder, its sample checks.
            Event::Other { k, line } if self.subcommand == "export" => {
                let v: Option<serde_json::Value> = serde_json::from_str(line).ok();
                let field = |key: &str| v.as_ref().and_then(|v| v.get(key)).cloned();
                match k.as_str() {
                    "export" => {
                        self.export.dir = field("dir").and_then(|d| d.as_str().map(str::to_string))
                    }
                    "export-check" => {
                        if field("passed").and_then(|p| p.as_bool()) == Some(false) {
                            self.export.sample_differs = true;
                        }
                    }
                    _ => {}
                }
            }
            // Both programs built: their folder.
            Event::Other { k, line } if self.subcommand == "build" && k == "build" => {
                let v: Option<serde_json::Value> = serde_json::from_str(line).ok();
                self.export.dir = v
                    .as_ref()
                    .and_then(|v| v.get("dir"))
                    .and_then(|d| d.as_str())
                    .map(str::to_string);
            }
            Event::Header { .. } | Event::Result { .. } | Event::Other { .. } => {}
            Event::NotJson { line } => self.step = line.clone(),
            Event::Message { text } => {
                if self.sweep {
                    // "verify: u-lorem (1 of 3)": the piece it moves to.
                    if let Some(unit) = sweep_piece(text) {
                        self.sweep_on = Some(unit.to_string());
                    }
                    self.sweep_ended_early |= text.starts_with("verify: stopped at ");
                    self.sweep_waiting += sweep_waits(text);
                }
                if self.subcommand == "perf" {
                    if let Some(on) = crate::speed::InProgress::of_message(text) {
                        self.perf_on = Some(on);
                    }
                }
                // The check's lines say their command's name: never shown.
                let text = match self.subcommand.as_str() {
                    "inputs" => crate::inputs::message_words(text),
                    "export" => crate::rust_program::message_words(text),
                    "build" => crate::both_programs::message_words(text),
                    "gen-driver" if self.measures_test => text
                        .strip_prefix("gen-driver: ")
                        .unwrap_or(text)
                        .to_string(),
                    _ => text.clone(),
                };
                self.step = text.clone();
                self.last_message = Some(text);
            }
            Event::TurnStart { index, kind, .. } => {
                self.turn = Some(*index);
                self.step = match kind.as_str() {
                    "human" => format!("Turn {index}: checking your hand edit"),
                    _ => {
                        let model = self
                            .model
                            .as_deref()
                            .map(|m| format!(" (`{m}`)"))
                            .unwrap_or_default();
                        let why = match kind.as_str() {
                            "translate" => " for a translation".to_string(),
                            "repair" => " to repair it".to_string(),
                            "steer" => " to apply your note".to_string(),
                            other => format!(" ({other})"),
                        };
                        format!("Turn {index}: asking the model{model}{why}")
                    }
                };
            }
            Event::TurnEnd { index, result, .. } => {
                self.step = format!("Turn {index}: {}", result_words(result));
            }
            Event::Check {
                name,
                passed,
                detail,
                ..
            } => {
                self.checks.push((name.clone(), *passed));
                let state = match not_run_why(name, *passed, detail, self.tool.as_deref()) {
                    Some(why) => {
                        let state = format!("not run: {why}");
                        self.not_run.push((name.clone(), why));
                        state
                    }
                    None if *passed => "passed".into(),
                    None => "FAILED".into(),
                };
                self.step = format!("Checked: {} — {state}", check_words(name));
            }
            Event::Verdict { green, .. } => {
                let n = self.checks.len();
                let skipped = not_run_words(&self.not_run);
                let text = if *green && skipped.is_empty() {
                    format!("GREEN — all {n} checks passed")
                } else if *green {
                    let passed = n - self.not_run.len();
                    let s = if passed == 1 { "" } else { "s" };
                    format!("GREEN — {passed} check{s} passed, {skipped}")
                } else {
                    let failed: Vec<String> = self
                        .checks
                        .iter()
                        .filter(|(_, ok)| !ok)
                        .map(|(name, _)| check_words(name))
                        .collect();
                    let skipped = if skipped.is_empty() {
                        skipped
                    } else {
                        format!("; {skipped}")
                    };
                    format!(
                        "RED — {} of {n} checks failed: {}{skipped}",
                        failed.len(),
                        failed.join(", ")
                    )
                };
                self.step = format!("Verdict: {text}");
                self.verdict = Some(text);
                // Each piece of a sweep counts its own checks.
                if self.sweep {
                    self.checks.clear();
                    self.not_run.clear();
                }
            }
            Event::Attempt { id, outcome, .. } => {
                self.step = format!("Recorded try {id}: {outcome}");
            }
            Event::PerfRow {
                side,
                unit,
                workload,
                words,
                ..
            } => {
                self.perf_rows += 1;
                // The row is written: the run moves on.
                self.perf_on = None;
                let who = match (side.as_str(), unit) {
                    ("unit", Some(u)) => u.clone(),
                    ("program", _) => "the program as it stands".into(),
                    _ => "the C".into(),
                };
                self.step = format!("{who} on {workload} — {words}");
            }
            Event::Promote {
                unit,
                attempt,
                result,
            } => {
                self.step = if result == "verified" {
                    format!("Accepted {attempt} as {unit}'s Rust: verified")
                } else {
                    format!("Accepting {attempt} rolled back — the Rust in use is unchanged")
                };
            }
            Event::Awaiting { path, .. } => {
                self.awaited = true;
                self.awaited_path = Some(path.clone());
                self.step = if self.chat {
                    self.paused_words()
                } else if self.steer {
                    format!(
                        "Paused: waiting for the answer to its question (request next to \
                         {path}). Write the answer, then choose Resume."
                    )
                } else {
                    // The cockpit's own acts never pose one (Retry refuses
                    // an unseeded `external` attempt): a guard.
                    "Paused: a question only the audited protocol \
                     (targets/tractor/handoff-tools) may answer; an answer written by hand \
                     is recorded as pipeline output."
                        .into()
                };
            }
            Event::Error {
                kind,
                message,
                holder,
            } => {
                self.error = Some((kind.clone(), message.clone()));
                match kind.as_str() {
                    // Folded into the pause.
                    "awaiting" => {}
                    ERROR_KIND_LOCKED => {
                        // In the screen's words, never the command's own
                        // name (it stays in the run log and Details).
                        let who = holder.as_ref().map_or_else(
                            || "another command".into(),
                            |h| crate::files::Busy::running_words(&h.command),
                        );
                        self.locked_by = Some(who.clone());
                        self.step = format!(
                            "Another command is changing this project ({who}). Nothing was done."
                        );
                    }
                    "stale" => self.step = format!("Out of date: {message}"),
                    ERROR_KIND_INTERRUPTED => self.step = "Stopped.".into(),
                    _ if self.subcommand == "inputs" => {
                        self.step = crate::inputs::message_words(message)
                    }
                    _ if self.subcommand == "export" => {
                        self.step = crate::rust_program::refusal_words(message)
                    }
                    _ if self.subcommand == "build" => {
                        self.step = crate::both_programs::refusal_words(message)
                    }
                    _ => self.step = format!("The harness reported: {message}"),
                }
            }
        }
    }

    fn paused_words(&self) -> String {
        match self.turn {
            Some(n) => format!("{PAUSED}turn {n}"),
            None => format!("{PAUSED}its turn"),
        }
    }

    /// The file the run's `awaiting` event names, when it paused on a
    /// hand-off.
    pub fn awaited_path(&self) -> Option<&str> {
        self.awaited_path.as_deref()
    }

    /// How a reaped run ended: `code` is its exit code, `signal` the
    /// signal's name when it died by one.
    pub fn ending(&self, code: Option<i32>, signal: Option<&str>) -> Ending {
        if signal.is_some() {
            return Ending::Stopped;
        }
        match (code, self.error.as_ref().map(|(k, _)| k.as_str())) {
            (Some(0), _) => Ending::Done,
            (Some(code), _) if code == i32::from(EXIT_RED) => Ending::Red,
            (Some(1), _) if self.awaited => Ending::Paused,
            (Some(1), Some(ERROR_KIND_LOCKED)) => Ending::Locked,
            (_, Some(ERROR_KIND_INTERRUPTED)) => Ending::Stopped,
            (Some(1), _) => Ending::Refused,
            _ => Ending::Other,
        }
    }

    /// The idle line's sentence for a reaped run.
    pub fn last(&self, code: Option<i32>, signal: Option<&str>, took: Duration) -> String {
        let ending = self.ending(code, signal);
        let outcome = match (ending, &self.sweep_on) {
            _ if self.sweep_left_some(ending) => Some(format!(
                "{}{} for something else first: {} (i) says what",
                if self.sweep_on.is_some() {
                    "GREEN; "
                } else {
                    ""
                },
                match self.sweep_waiting {
                    1 => "1 piece waits".to_string(),
                    n => format!("{n} pieces wait"),
                },
                if self.sweep_waiting == 1 {
                    "its card"
                } else {
                    "each one's card"
                }
            )),
            // `verify --behind`: every piece green, or the one it stopped at.
            (Ending::Done, _) if self.sweep => Some("GREEN".to_string()),
            (Ending::Red, Some(unit)) if self.sweep => Some(format!(
                "stopped at {unit}: {}",
                self.verdict.as_deref().unwrap_or("RED")
            )),
            (Ending::Refused | Ending::Other, Some(unit)) if self.sweep => Some(format!(
                "stopped at {unit}: {}",
                self.outcome(ending, code, signal)
            )),
            _ => None,
        }
        .unwrap_or_else(|| self.outcome(ending, code, signal));
        format!("{} — {outcome} ({})", self.label, elapsed_words(took))
    }

    /// The piece a `verify --behind` run was on last: the red one when it
    /// ended red.
    pub fn sweep_at(&self) -> Option<&str> {
        self.sweep_on.as_deref()
    }

    /// A `verify --behind` run that stopped at a piece: it wants a look.
    pub fn sweep_stopped(&self, code: Option<i32>, signal: Option<&str>) -> bool {
        let ending = self.ending(code, signal);
        self.sweep
            && self.sweep_on.is_some()
            && matches!(ending, Ending::Red | Ending::Refused | Ending::Other)
            && !self.sweep_left_some(ending)
    }

    /// A `verify --behind` run that went through every piece it could, and
    /// ended with exit 1 only because some wait for something else.
    fn sweep_left_some(&self, ending: Ending) -> bool {
        self.sweep
            && self.sweep_waiting > 0
            && !self.sweep_ended_early
            && matches!(ending, Ending::Refused | Ending::Other)
    }

    /// A real-inputs check that ended with a run that differed (or a
    /// program that did not link): a result, as a red check is, never a
    /// failed command.
    pub fn inputs_differ(&self, code: Option<i32>, signal: Option<&str>) -> bool {
        self.inputs.is_some() && self.ending(code, signal) == Ending::Red
    }

    /// A write of the Rust program that ended red (exit 10): a sample that
    /// differs or a build that failed, nothing written — a result, never a
    /// failed command.
    pub fn export_red(&self, code: Option<i32>, signal: Option<&str>) -> bool {
        self.subcommand == "export" && self.ending(code, signal) == Ending::Red
    }

    /// A write of the Rust program that wrote its folder (exit 0): said in
    /// the good colour.
    pub fn export_done(&self, code: Option<i32>, signal: Option<&str>) -> bool {
        self.subcommand == "export" && self.ending(code, signal) == Ending::Done
    }

    /// Both programs built into their folder (exit 0): said in the good
    /// colour.
    pub fn build_done(&self, code: Option<i32>, signal: Option<&str>) -> bool {
        self.subcommand == "build" && self.ending(code, signal) == Ending::Done
    }

    /// A run whose red ending is a result, said in the failing colour as a
    /// state: a real-inputs check that differed, or a write of the Rust
    /// program that did not match.
    pub fn red_result(&self, code: Option<i32>, signal: Option<&str>) -> bool {
        self.inputs_differ(code, signal) || self.export_red(code, signal)
    }

    /// How a write of the Rust program ended, or a build of both programs
    /// that built them, in words (`None` for any other run, or an ending
    /// that is not exit 0 or, for a write, 10).
    pub fn export_words(&self, code: Option<i32>, signal: Option<&str>) -> Option<String> {
        let dir = self
            .export
            .dir
            .as_deref()
            .map(|d| crate::rust_program::tilde(&crate::display::line(d), home().as_deref()));
        if self.build_done(code, signal) {
            return Some(crate::both_programs::ending_words(dir.as_deref()));
        }
        if self.subcommand != "export" {
            return None;
        }
        match self.ending(code, signal) {
            Ending::Done => Some(crate::rust_program::ending_words(
                dir.as_deref(),
                false,
                false,
            )),
            Ending::Red => Some(crate::rust_program::ending_words(
                None,
                true,
                self.export.sample_differs,
            )),
            _ => None,
        }
    }

    /// The real-inputs check's counts, once its report is written.
    pub fn inputs_counts(&self) -> Option<InputsCounts> {
        self.inputs
    }

    /// Why a refused run was refused, in the screen's words: its error's
    /// message (else its last line), without the command's own prefix for a
    /// real-inputs check or a write of the Rust program.
    pub fn refusal(&self) -> String {
        let why = self
            .error
            .as_ref()
            .filter(|(k, _)| k != "awaiting")
            .map(|(_, m)| m.clone())
            .or_else(|| self.last_message.clone())
            .unwrap_or_else(|| "exit 1".into());
        match self.subcommand.as_str() {
            "inputs" => crate::inputs::message_words(&why),
            // The folder said with `~`, as the dialog says it.
            "export" => tilde_in(&crate::rust_program::refusal_words(&why)),
            "build" => tilde_in(&crate::both_programs::refusal_words(&why)),
            _ => why,
        }
    }

    /// How a reaped run ended, in words: [`Narrator::last`]'s outcome,
    /// without the label and the time.
    pub fn outcome_words(&self, code: Option<i32>, signal: Option<&str>) -> String {
        self.outcome(self.ending(code, signal), code, signal)
    }

    /// How a run ended, in words (the idle line's, after the label).
    fn outcome(&self, ending: Ending, code: Option<i32>, signal: Option<&str>) -> String {
        if let (Ending::Done | Ending::Red, Some(c)) = (ending, &self.inputs) {
            return crate::inputs::ending_words(c.runs, c.identical, c.different, c.linked);
        }
        if let Some(words) = self.export_words(code, signal) {
            return words;
        }
        match ending {
            Ending::Done if self.measures_test => "it passed again".into(),
            Ending::Red if self.measures_test => {
                "it did not pass; the piece's card (i) says what to do".into()
            }
            Ending::Done => match (&self.verdict, self.subcommand.as_str()) {
                (Some(v), _) => v.clone(),
                // docs/PERF-DESIGN.md §3.11: "Measured 4 rows — see Speed".
                (None, "perf") if self.perf_rows > 0 => format!(
                    "Measured {} row{} — see Speed",
                    self.perf_rows,
                    if self.perf_rows == 1 { "" } else { "s" }
                ),
                _ => "done".into(),
            },
            Ending::Red => match &self.verdict {
                Some(v) => v.clone(),
                None => "Finished — red".into(),
            },
            Ending::Paused if self.chat => self.paused_words(),
            Ending::Paused => "Paused".into(),
            Ending::Locked => format!(
                "Refused: another command is changing this project ({}) — nothing was done",
                self.locked_by.as_deref().unwrap_or("another command")
            ),
            Ending::Refused => format!("Refused: {}", self.refusal()),
            Ending::Stopped => match signal {
                Some(sig) => format!("Stopped ({sig})"),
                None => "Stopped".into(),
            },
            // Never "done": a run that failed says so (the newcomer's ten
            // minutes, finding 2).
            Ending::Other => match code {
                Some(c) => format!("failed (exit {c})"),
                None => "ended".into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::parse_line;
    use std::path::PathBuf;

    /// The command line's exit status for a red verdict, as the reaper sees it.
    const RED: i32 = EXIT_RED as i32;

    fn argv(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn fixture(name: &str) -> Vec<Event> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/events")
            .join(name);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .lines()
            .map(parse_line)
            .collect()
    }

    fn run(n: &mut Narrator, events: &[Event]) -> Vec<String> {
        events
            .iter()
            .map(|e| {
                n.on_event(e);
                n.step().to_string()
            })
            .collect()
    }

    fn sweep_events(red_second: bool) -> Vec<Event> {
        let msg = |t: &str| Event::Message { text: t.into() };
        let check = |unit: &str, passed| Event::Check {
            unit: unit.into(),
            name: "differential-driver".into(),
            passed,
            detail: String::new(),
        };
        let verdict = |unit: &str, green| Event::Verdict {
            unit: unit.into(),
            green,
            path: format!("migration/units/{unit}/oracle-latest.json"),
        };
        let mut events = vec![
            msg("verify: u-a (1 of 3)"),
            check("u-a", true),
            msg("verify: [PASS] feature:help/flag — exit 0 (same as C)"),
            verdict("u-a", true),
            msg("verify: u-b (2 of 3)"),
            check("u-b", !red_second),
            verdict("u-b", !red_second),
        ];
        if red_second {
            events.push(msg("verify: stopped at u-b — 1 piece not re-checked"));
        } else {
            events.push(msg("verify: u-c (3 of 3)"));
            events.push(check("u-c", true));
            events.push(verdict("u-c", true));
        }
        events
    }

    /// `verify --behind`: GREEN when every piece passed; a red piece is the
    /// one named, with its own checks only.
    #[test]
    fn a_recheck_of_the_pieces_behind_ends_green_or_names_where_it_stopped() {
        let argv = argv(&["harness", "--json", "verify", "--behind", "--target=."]);
        let mut n = Narrator::new("Re-check 3 pieces", &argv);
        run(&mut n, &sweep_events(false));
        let took = Duration::from_secs(45);
        assert_eq!(
            n.last(Some(0), None, took),
            "Re-check 3 pieces — GREEN (45 s)"
        );
        assert!(!n.sweep_stopped(Some(0), None));
        let mut n = Narrator::new("Re-check 3 pieces", &argv);
        run(&mut n, &sweep_events(true));
        assert_eq!(
            n.last(Some(RED), None, took),
            "Re-check 3 pieces — stopped at u-b: RED — 1 of 1 checks failed: same outputs as \
             C (45 s)"
        );
        assert!(n.sweep_stopped(Some(RED), None));
        // Every piece it could check is green, and some wait: exit 1, and
        // no piece it stopped at.
        let msg = |t: &str| Event::Message { text: t.into() };
        let waits = [
            msg("verify: u-b still needs this: its test program is out of date"),
            msg("verify: 3 pieces re-checked on the program as it stands — all green"),
            msg("verify: passed over: u-d was not checked, and its Rust stays in use: why"),
            msg("verify: 2 pieces in Rust need something else first:"),
            msg("verify:   u-e — why"),
            msg("verify:   u-f — why"),
        ];
        let mut n = Narrator::new("Re-check 3 pieces", &argv);
        run(&mut n, &sweep_events(false));
        run(&mut n, &waits);
        assert_eq!(
            n.last(Some(1), None, took),
            "Re-check 3 pieces — GREEN; 4 pieces wait for something else first: each one's card \
             (i) says what (45 s)"
        );
        assert!(!n.sweep_stopped(Some(1), None));
        // None it could check at all.
        let mut n = Narrator::new("Re-check 1 piece", &argv);
        run(&mut n, &waits[2..3]);
        assert_eq!(
            n.last(Some(1), None, took),
            "Re-check 1 piece — 1 piece waits for something else first: its card (i) says what \
             (45 s)"
        );
        // Stopped at one: that is said, whatever else waits.
        let mut n = Narrator::new("Re-check 3 pieces", &argv);
        run(&mut n, &sweep_events(true));
        run(&mut n, &waits[2..]);
        assert!(n.sweep_stopped(Some(RED), None));
        assert!(n.last(Some(RED), None, took).contains("stopped at u-b"));
        // A plain verify is unchanged: never a sweep.
        let n = Narrator::new(
            "Re-check u-b",
            &super::tests::argv(&["harness", "--json", "verify", "u-b"]),
        );
        assert!(!n.sweep_stopped(Some(RED), None));
        assert_eq!(sweep_piece("verify: u-a (1 of 3)"), Some("u-a"));
        assert_eq!(sweep_piece("verify: [PASS] x — y (2 of 3)"), None);
        assert_eq!(
            sweep_piece("verify: u-a GREEN — status set to verified"),
            None
        );
    }

    #[test]
    fn a_green_migrate_is_narrated_turn_by_turn() {
        let mut n = Narrator::new(
            "Modify a-13c9",
            &argv(&[
                "harness",
                "--json",
                "migrate",
                "u-lib",
                "--model=m-1",
                "--steer=x",
            ]),
        );
        let steps = run(&mut n, &fixture("migrate-green.ndjson"));
        assert!(
            steps
                .iter()
                .any(|s| s.starts_with("Turn 1: asking the model (`m-1`)")),
            "{steps:#?}"
        );
        assert!(steps.iter().any(|s| s == "Turn 1: passed"), "{steps:#?}");
        assert!(
            steps.iter().any(|s| s.starts_with("Recorded try a-")),
            "{steps:#?}"
        );
        assert_eq!(n.ending(Some(0), None), Ending::Done);
    }

    #[test]
    fn an_awaiting_run_pauses_and_a_blind_one_is_flagged() {
        let events = fixture("migrate-awaiting.ndjson");
        let mut blind = Narrator::new("Retry", &argv(&["harness", "--json", "migrate", "u"]));
        run(&mut blind, &events);
        assert!(
            blind.step().contains("only the audited protocol"),
            "{}",
            blind.step()
        );
        assert_eq!(blind.ending(Some(1), None), Ending::Paused);
        let mut steer = Narrator::new(
            "Modify",
            &argv(&["harness", "--json", "migrate", "u", "--steer=- x"]),
        );
        run(&mut steer, &events);
        assert!(steer.step().starts_with("Paused: waiting for the answer"));
        assert_eq!(
            steer.last(Some(1), None, Duration::from_secs(3)),
            "Modify — Paused (3 s)"
        );
        // A chat run: the chat answers it (docs/CHAT-PANE-DESIGN.md §3.4).
        let mut chat = Narrator::new(
            "Migrate u (asked in chat)",
            &argv(&["harness", "--json", "migrate", "u", "--requester=chat"]),
        );
        run(&mut chat, &events);
        assert_eq!(chat.step(), "Paused: the chat answers turn 1");
        assert_eq!(
            chat.last(Some(1), None, Duration::from_secs(3)),
            "Migrate u (asked in chat) — Paused: the chat answers turn 1 (3 s)"
        );
        // Once that chat is gone.
        let over = |last: String| pause_over(&last).expect("a pause's words");
        assert_eq!(
            over(chat.last(Some(1), None, Duration::from_secs(3))),
            "Migrate u (asked in chat) — Paused at turn 1 and did not go on (3 s)"
        );
        chat.turn = None;
        assert_eq!(
            over(chat.last(Some(1), None, Duration::from_secs(3))),
            "Migrate u (asked in chat) — Paused and did not go on (3 s)"
        );
    }

    #[test]
    fn a_locked_refusal_names_the_holder_and_offers_try_again() {
        let mut n = Narrator::new("Scan the project", &argv(&["harness", "--json", "scan"]));
        run(&mut n, &fixture("scan-locked.ndjson"));
        assert!(
            n.step()
                .starts_with("Another command is changing this project ("),
            "{}",
            n.step()
        );
        assert!(n.step().ends_with("Nothing was done."));
        assert_eq!(n.ending(Some(1), None), Ending::Locked);
        assert_eq!(
            n.last(Some(1), None, Duration::from_secs(1)),
            "Scan the project — Refused: another command is changing this project (re-checking \
             u001-katajainen) — nothing was done (1 s)"
        );
    }

    #[test]
    fn a_rolled_back_promotion_says_the_crate_is_unchanged() {
        let mut n = Narrator::new(
            "Accept a-1",
            &argv(&["harness", "--json", "promote", "u", "a-1"]),
        );
        assert!(n.step().starts_with("Running the judge"));
        let steps = run(&mut n, &fixture("promote-rolled-back.ndjson"));
        assert!(
            steps
                .iter()
                .any(|s| s.contains("rolled back — the Rust in use is unchanged")),
            "{steps:#?}"
        );
    }

    /// A test program measured again: the command's name is on no line, and
    /// the end says whether it passed, never "red" (its Rust was not judged).
    #[test]
    fn a_test_program_measured_again_says_how_it_ended() {
        let words = argv(&["harness", "--json", "gen-driver", "u", "--measure-again"]);
        let mut n = Narrator::new("Measure u's test program", &words);
        n.on_event(&Event::Message {
            text: "gen-driver: checking the test program where it lives".into(),
        });
        assert_eq!(n.step(), "checking the test program where it lives");
        let last = |code| n.last(Some(code), None, Duration::from_secs(1));
        assert_eq!(last(0), "Measure u's test program — it passed again (1 s)");
        assert_eq!(
            last(RED),
            "Measure u's test program — it did not pass; the piece's card (i) says what to do (1 s)"
        );
    }

    #[test]
    fn a_verdict_counts_this_runs_checks() {
        let mut n = Narrator::new("Re-check u-lib", &argv(&["harness", "--json", "verify"]));
        let check = |name: &str, passed| Event::Check {
            unit: "u".into(),
            name: name.into(),
            passed,
            detail: String::new(),
        };
        n.on_event(&check("symbol-set", true));
        assert_eq!(n.step(), "Checked: same exports — passed");
        n.on_event(&check("differential-driver", false));
        assert_eq!(n.step(), "Checked: same outputs as C — FAILED");
        n.on_event(&check("whole-program:zopfli", true));
        n.on_event(&Event::Verdict {
            unit: "u".into(),
            green: false,
            path: "p".into(),
        });
        assert_eq!(
            n.step(),
            "Verdict: RED — 1 of 3 checks failed: same outputs as C"
        );
        assert_eq!(
            n.last(Some(RED), None, Duration::from_secs(125)),
            "Re-check u-lib — RED — 1 of 3 checks failed: same outputs as C (2 min 5 s)"
        );
        assert_eq!(n.ending(None, Some("SIGINT")), Ending::Stopped);
    }

    /// Fixtures recorded from the CLI's own runs (docs/COCKPIT-WRAPPER-
    /// DESIGN.md §13): verify green and red, plan, detect, a stale refusal.
    #[test]
    fn recorded_cli_runs_are_narrated() {
        let argv_of = |sub: &str| argv(&["harness", "--json", sub, "u-lib"]);
        let mut green = Narrator::new("Re-check u-lib", &argv_of("verify"));
        run(&mut green, &fixture("verify-green.ndjson"));
        assert_eq!(
            green.last(Some(0), None, Duration::from_secs(41)),
            "Re-check u-lib — GREEN — 6 checks passed, 1 not set up (whole program) (41 s)"
        );
        let mut red = Narrator::new("Re-check u-lib", &argv_of("verify"));
        let steps = run(&mut red, &fixture("verify-red.ndjson"));
        assert!(
            steps.contains(&"Checked: same outputs as C — FAILED".to_string()),
            "{steps:#?}"
        );
        assert_eq!(red.ending(Some(RED), None), Ending::Red);
        assert_eq!(
            red.last(Some(RED), None, Duration::from_secs(3)),
            "Re-check u-lib — RED — 1 of 6 checks failed: same outputs as C; 1 not set up \
             (whole program) (3 s)"
        );
        let mut plan = Narrator::new("Refresh the plan", &argv_of("plan"));
        let steps = run(&mut plan, &fixture("plan.ndjson"));
        assert!(
            steps.contains(&"plan: no changes (1 units)".to_string()),
            "{steps:#?}"
        );
        assert_eq!(
            plan.last(Some(0), None, Duration::ZERO),
            "Refresh the plan — done (0 s)"
        );
        let mut detect = Narrator::new("Find risky patterns", &argv_of("detect"));
        let steps = run(&mut detect, &fixture("detect.ndjson"));
        assert!(
            steps.iter().any(|s| s.starts_with("detect: 0 finding(s)")),
            "{steps:#?}"
        );
        let mut stale = Narrator::new("Find risky patterns", &argv_of("detect"));
        run(&mut stale, &fixture("detect-stale.ndjson"));
        assert!(
            stale
                .step()
                .starts_with("Out of date: facts.jsonl is stale"),
            "{}",
            stale.step()
        );
        assert_eq!(stale.ending(Some(1), None), Ending::Refused);
        assert!(stale
            .last(Some(1), None, Duration::ZERO)
            .starts_with("Find risky patterns — Refused: facts.jsonl is stale"));
    }

    /// On a mapped tool (`--tool=<id>`), the check that did not run names
    /// the run dialog that turns it on, where `verify` prints a command.
    #[test]
    fn a_mapped_tools_unconfigured_check_names_the_run_dialog() {
        let mut n = Narrator::new(
            "Re-check u",
            &argv(&["harness", "--json", "verify", "u", "--tool=t-main"]),
        );
        n.on_event(&Event::Check {
            unit: "u".into(),
            name: "whole-program".into(),
            passed: true,
            detail: harness_oracle::WHOLE_PROGRAM_NOT_CONFIGURED.into(),
        });
        assert_eq!(
            n.step(),
            "Checked: whole program — not run: not configured for this target (turn it on: Say \
             how t-main is run)"
        );
    }

    /// An unconfigured whole-program check did not run: the narration says
    /// so, as `verify` does, and never counts it among the passes.
    #[test]
    fn an_unconfigured_whole_program_check_is_not_run_not_passed() {
        let mut n = Narrator::new("Re-check u", &argv(&["harness", "--json", "verify"]));
        let check = |name: &str, detail: &str| Event::Check {
            unit: "u".into(),
            name: name.into(),
            passed: true,
            detail: detail.into(),
        };
        n.on_event(&check("symbol-set", "ok"));
        n.on_event(&check(
            "whole-program",
            harness_oracle::WHOLE_PROGRAM_NOT_CONFIGURED,
        ));
        assert_eq!(
            n.step(),
            "Checked: whole program — not run: not configured for this target (add \
             [oracle.whole_program] args = [...] to harness.toml)"
        );
        n.on_event(&Event::Verdict {
            unit: "u".into(),
            green: true,
            path: "p".into(),
        });
        assert_eq!(
            n.step(),
            "Verdict: GREEN — 1 check passed, 1 not set up (whole program)"
        );
        // A whole-program check that ran is a pass like any other.
        assert_eq!(
            not_run_why("whole-program", true, "3 sample(s) identical", None),
            None
        );
        assert_eq!(
            not_run_why(
                "whole-program",
                false,
                "not configured for this target",
                None
            ),
            None
        );
    }

    /// The verify fixtures say what today's binary prints: every check's
    /// screen line is `verify: ` + `harness_oracle::check_screen_line`.
    #[test]
    fn the_verify_fixtures_print_what_verify_prints() {
        for name in ["verify-green.ndjson", "verify-red.ndjson"] {
            let events = fixture(name);
            let lines: Vec<String> = events
                .iter()
                .filter_map(|e| match e {
                    Event::Check {
                        name,
                        passed,
                        detail,
                        ..
                    } => Some(format!(
                        "verify: {}",
                        harness_oracle::check_screen_line(
                            &harness_core::verdict::Check {
                                name: name.clone(),
                                passed: *passed,
                                detail: detail.clone(),
                            },
                            None
                        )
                    )),
                    _ => None,
                })
                .collect();
            let printed: Vec<&String> = events
                .iter()
                .filter_map(|e| match e {
                    Event::Message { text } if text.starts_with("verify: [") => Some(text),
                    _ => None,
                })
                .collect();
            assert_eq!(printed.len(), lines.len(), "{name}");
            for (p, l) in printed.iter().zip(&lines) {
                assert_eq!(*p, l, "{name}");
            }
        }
    }

    #[test]
    fn words_for_checks_and_results() {
        assert_eq!(check_words("whole-program:zopfli"), "whole program");
        assert_eq!(check_words("mystery"), "mystery");
        assert_eq!(check_words("sanitizers-rust"), "sanitizers with the Rust");
        assert!(check_proves("sanitizers-rust").is_some());
        assert_eq!(check_proves("mystery"), None);
        assert_eq!(result_words("crash-timeout"), "it crashed or timed out");
        assert_eq!(result_words("odd"), "odd");
    }

    #[test]
    fn a_perf_run_counts_its_rows() {
        let mut n = Narrator::new(
            "Measure speed",
            &argv(&["harness", "--json", "perf", "run", "--target=/t"]),
        );
        for line in [
            r#"{"k":"perf-row","side":"c","workload":"big","outcome":"baseline","words":"CPU about 1.2 s"}"#,
            r#"{"k":"perf-row","side":"unit","unit":"u001","workload":"big","outcome":"measured","words":"about as fast"}"#,
        ] {
            n.on_event(&parse_line(line));
        }
        assert_eq!(n.step(), "u001 on big — about as fast");
        assert!(
            n.last(Some(0), None, Duration::from_secs(3))
                .starts_with("Measure speed — Measured 2 rows — see Speed"),
            "{}",
            n.last(Some(0), None, Duration::from_secs(3))
        );
        let mut none = Narrator::new(
            "Measure speed",
            &argv(&["harness", "--json", "perf", "run"]),
        );
        none.on_event(&parse_line(r#"{"k":"perf-row","side":"program"}"#));
        assert!(none.last(Some(0), None, Duration::ZERO).contains("— done"));
    }
}
