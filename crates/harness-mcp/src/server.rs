//! The server loop (docs/MCP-DESIGN.md §2). A reader thread feeds stdin
//! lines into a channel; this loop answers them, runs AT MOST ONE act (one
//! [`ChildSlot`], as in the cockpit) and, while it runs, answers `ping`,
//! `tools/list` and the read tools at once, refuses a second act with
//! `busy` (nothing is queued out of sight), honours
//! `notifications/cancelled`, and sends progress for a call that asked for
//! it. stdout carries protocol messages only; diagnostics go to stderr
//! through [`log`], which never panics.

use crate::acts::{self, Collected, Posed, Refusal, SteerArgs};
use crate::fence::{self, short};
use crate::policy::{self, Config};
use crate::reads;
use crate::rpc::{self, Frame, Incoming};
use crate::tools::{self, Tool, ANSWERING_RULE, UNTRUSTED_RULE};
use harness_core::attempts;
use harness_core::TargetContext;
use harness_tui::events::Event;
use harness_tui::model::Snapshot;
use harness_tui::parts::{self, Held, Step};
use harness_tui::spawn::{self, ChildMsg, ChildSlot, Running};
use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The protocol version this server speaks — always (a client that cannot
/// speak it disconnects).
pub const PROTOCOL_VERSION: &str = "2025-06-18";
/// How often the loop looks at a running act.
const POLL: Duration = Duration::from_millis(50);
/// Longest silence towards a caller that asked for progress while its act
/// runs (the client aborts a call after its idle window, 30 min by default).
pub const HEARTBEAT: Duration = Duration::from_secs(30);
/// How long a shutdown waits for an interrupted child.
pub const SHUTDOWN_BUDGET: Duration = Duration::from_secs(1);
/// Most hand-offs remembered for `harness_answer`.
const MAX_HAND_OFFS: usize = 16;

/// A diagnostic line on stderr. Never panics (`eprintln!` does when stderr
/// is closed — a panic on the loop would leave the child running on the
/// writer lock, §R2 PROTO-2).
pub fn log(line: &str) {
    let _ = writeln!(std::io::stderr(), "harness-mcp: {line}");
}

/// What the reader thread sends.
#[derive(Debug)]
pub enum Input {
    /// One line.
    Frame(Frame),
    /// stdin closed.
    Eof,
    /// stdin failed.
    ReadError(String),
}

/// Set once the server shuts down, and never cleared: an act is spawned
/// only under this lock while it is `false`, so none can start during or
/// after a shutdown.
pub type Gate = Arc<Mutex<bool>>;

/// Shut down: close the gate for good and interrupt the running child's
/// process group, waiting at most [`SHUTDOWN_BUDGET`] (the CLI kills its
/// sandboxed groups and dies by the signal, releasing the writer lock).
pub fn shut_down(gate: &Gate, slot: &ChildSlot) {
    *gate.lock().unwrap_or_else(PoisonError::into_inner) = true;
    let _ = spawn::interrupt_and_wait(slot, SHUTDOWN_BUDGET);
}

/// The panic path: [`shut_down`] without ever blocking — the panicking
/// thread may hold the gate or the slot (§R2 VA-2) — and without waiting.
pub fn shut_down_now(gate: &Gate, slot: &ChildSlot) {
    if let Ok(mut closed) = gate.try_lock() {
        *closed = true;
    }
    let _ = spawn::try_interrupt(slot);
}

struct InFlight {
    id: Value,
    posed: Posed,
    running: Running,
    collected: Collected,
    token: Option<Value>,
    progress: u64,
    last_progress: Instant,
    started: Instant,
    cancelled: bool,
}

/// A hand-off an act of this server posed, which `harness_answer` may
/// answer: the attempt, its response file, the act that resumes it, and
/// the parts of its reply sent so far (`more: true`) — in memory only,
/// never in a file nor the ledger (docs/CHAT-PANE-DESIGN.md §4.4, §R5);
/// they go with the hand-off when it is spent, replaced or evicted.
#[derive(Debug, Clone)]
struct HandOff {
    attempt: String,
    response: PathBuf,
    argv: Vec<OsString>,
    posed: Posed,
    held: Held,
}

/// The server.
pub struct Server<W: Write> {
    cfg: Config,
    tools: Vec<Tool>,
    out: W,
    slot: ChildSlot,
    gate: Gate,
    in_flight: Option<InFlight>,
    hand_offs: Vec<HandOff>,
    heartbeat: Duration,
}

enum ActError {
    /// Arguments the schema cannot express (`-32602`).
    Params(String),
    /// A refusal (`isError`).
    Refused(Refusal),
}

impl From<Refusal> for ActError {
    fn from(r: Refusal) -> ActError {
        ActError::Refused(r)
    }
}

fn tool_result(structured: Value, is_error: bool) -> Value {
    json!({
        "content": [{"type": "text", "text": fence::ordered_text(&structured)}],
        "structuredContent": structured,
        "isError": is_error,
    })
}

fn arg<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

/// A progress message from closed, harness-owned values only — never model
/// or target text (a unit id is plan text: it is not said; the caller knows
/// which unit it asked about). Anything outside its closed set is `?`.
fn progress_message(ev: &Event) -> Option<String> {
    let set = |s: &str, set: &[&str]| {
        if set.contains(&s) {
            s.to_string()
        } else {
            "?".to_string()
        }
    };
    let id = |s: &str| {
        if fence::is_attempt_id(s) {
            s.to_string()
        } else {
            "?".to_string()
        }
    };
    Some(match ev {
        Event::TurnStart {
            attempt,
            index,
            kind,
            ..
        } => format!(
            "{} turn {index} ({}) started",
            id(attempt),
            set(kind, fence::TURN_KINDS)
        ),
        Event::TurnEnd {
            attempt,
            index,
            kind,
            result,
            ..
        } => format!(
            "{} turn {index} ({}) -> {}",
            id(attempt),
            set(kind, fence::TURN_KINDS),
            set(result, fence::TURN_RESULTS)
        ),
        Event::Check { passed, .. } => {
            format!("check {}", if *passed { "passed" } else { "FAILED" })
        }
        Event::Verdict { green, .. } => {
            format!("verdict {}", if *green { "green" } else { "red" })
        }
        Event::Attempt { id: a, outcome, .. } => {
            format!("attempt {} -> {}", id(a), set(outcome, fence::OUTCOMES))
        }
        Event::Promote {
            attempt, result, ..
        } => format!(
            "promotion of {} -> {}",
            id(attempt),
            set(result, fence::PROMOTION_RESULTS)
        ),
        _ => return None,
    })
}

impl<W: Write> Server<W> {
    /// A server writing protocol messages to `out`.
    pub fn new(cfg: Config, out: W, slot: ChildSlot, gate: Gate) -> Server<W> {
        let tools = if cfg.cockpit {
            tools::cockpit_tools()
        } else {
            tools::tools(&cfg.providers)
        };
        Server {
            cfg,
            tools,
            out,
            slot,
            gate,
            in_flight: None,
            hand_offs: Vec::new(),
            heartbeat: HEARTBEAT,
        }
    }

    /// Serve until stdin ends (or stdout fails); returns the exit code
    /// after the shutdown path ran.
    pub fn run(mut self, rx: Receiver<Input>) -> i32 {
        loop {
            let input = if self.in_flight.is_some() {
                match rx.recv_timeout(POLL) {
                    Ok(input) => Some(input),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => Some(Input::Eof),
                }
            } else {
                Some(rx.recv().unwrap_or(Input::Eof))
            };
            let alive = match input {
                Some(Input::Frame(frame)) => self.frame(frame).is_ok(),
                Some(Input::Eof) => false,
                Some(Input::ReadError(e)) => {
                    log(&format!("stdin: {e}"));
                    false
                }
                None => true,
            };
            if !alive || self.pump().is_err() {
                shut_down(&self.gate, &self.slot);
                return 0;
            }
        }
    }

    fn send(&mut self, message: &Value) -> std::io::Result<()> {
        rpc::send(&mut self.out, message)
    }

    /// Handle one line. `Err` only when stdout failed.
    pub fn frame(&mut self, frame: Frame) -> std::io::Result<()> {
        let line = match frame {
            Frame::TooLong => {
                return self.send(&rpc::error(
                    &Value::Null,
                    rpc::INVALID_REQUEST,
                    "message over 1 MiB",
                ))
            }
            Frame::Line(line) => line,
        };
        match rpc::classify(&line) {
            Incoming::Blank | Incoming::Response => Ok(()),
            Incoming::Invalid { code, message } => {
                self.send(&rpc::error(&Value::Null, code, message))
            }
            Incoming::Notification { method, params } => {
                if method == "notifications/cancelled" {
                    self.cancel(params.as_ref());
                }
                Ok(())
            }
            Incoming::Request { id, method, params } => self.request(id, &method, params),
        }
    }

    fn request(&mut self, id: Value, method: &str, params: Option<Value>) -> std::io::Result<()> {
        match method {
            "initialize" => {
                let instructions = if self.cfg.cockpit {
                    format!(
                        "The RuHarness migration ledger of a C→Rust migration, served to the \
                         chat inside the cockpit. harness_status, harness_unit and \
                         harness_request read; harness_migrate, harness_gen_driver, \
                         harness_steer, harness_retry and harness_answer ASK the person, and \
                         the cockpit runs what they \
                         confirm; harness_map_questions reads the project map's open question \
                         and harness_map_answer records your answer to it as advice. {} {} {} \
                         {UNTRUSTED_RULE}",
                        tools::COCKPIT_RULE,
                        tools::COCKPIT_ANSWERING_RULE,
                        tools::MAP_RULE
                    )
                } else {
                    format!(
                        "The RuHarness migration ledger of a C→Rust migration, and the review \
                         acts that stay labelled. harness_status and harness_unit read; \
                         harness_steer, harness_answer, harness_retry and harness_promote spawn \
                         the `harness` CLI (one at a time; a second is refused `busy`). \
                         {UNTRUSTED_RULE} {ANSWERING_RULE}"
                    )
                };
                let result = json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {
                        "name": "harness-mcp",
                        "title": "RuHarness migration ledger",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": instructions,
                });
                self.send(&rpc::result(&id, result))
            }
            "ping" => self.send(&rpc::result(&id, json!({}))),
            "tools/list" => {
                let listing: Vec<Value> = self.tools.iter().map(Tool::listing).collect();
                self.send(&rpc::result(&id, json!({"tools": listing})))
            }
            "tools/call" => self.call(id, params),
            _ => self.send(&rpc::error(&id, rpc::METHOD_NOT_FOUND, "method not found")),
        }
    }

    fn call(&mut self, id: Value, params: Option<Value>) -> std::io::Result<()> {
        let params = params.unwrap_or(Value::Null);
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return self.send(&rpc::error(
                &id,
                rpc::INVALID_PARAMS,
                "tools/call needs a tool `name`",
            ));
        };
        let Some(tool) = self.tools.iter().find(|t| t.name == name) else {
            return self.send(&rpc::error(&id, rpc::INVALID_PARAMS, "unknown tool"));
        };
        let tool_name = tool.name;
        let args = match tool.validate(params.get("arguments")) {
            Ok(args) => args,
            Err(why) => return self.send(&rpc::error(&id, rpc::INVALID_PARAMS, &why)),
        };
        let token = params
            .get("_meta")
            .and_then(|m| m.get("progressToken"))
            .filter(|t| t.is_string() || t.is_i64() || t.is_u64())
            .cloned();
        match tool_name {
            "harness_status" | "harness_unit" | "harness_request" => {
                let (structured, is_error) = match self.read(tool_name, &args) {
                    Ok(v) => (v, false),
                    Err(refusal) => (refusal.to_value(), true),
                };
                self.send(&rpc::result(&id, tool_result(structured, is_error)))
            }
            // The project map's open question (cockpit mode): answered in
            // this process, through `project ask`'s own checks (§R7).
            "harness_map_questions" | "harness_map_answer" => {
                let (structured, is_error) = match self.map_tool(tool_name, &args) {
                    Ok(v) => (v, false),
                    Err(refusal) => (refusal.to_value(), true),
                };
                self.send(&rpc::result(&id, tool_result(structured, is_error)))
            }
            // The chat's proposal of the person's features or workloads
            // (cockpit mode): checked and written here, one file only.
            "harness_features_propose"
            | "harness_workloads_propose"
            | "harness_features_file"
            | "harness_workloads_file" => {
                let (structured, is_error) = match self.propose_tool(tool_name, &args) {
                    Ok(v) => (v, false),
                    Err(refusal) => (refusal.to_value(), true),
                };
                self.send(&rpc::result(&id, tool_result(structured, is_error)))
            }
            // The cockpit's server never runs an act: the cockpit holds the
            // call as a permission request and runs it itself (§4.4) — one
            // that reaches here was let through by mistake.
            _ if self.cfg.cockpit => {
                let refusal = Refusal {
                    kind: "cockpit",
                    message: "this server runs no act: the cockpit asks the person and runs \
                              it itself"
                        .into(),
                };
                self.send(&rpc::result(&id, tool_result(refusal.to_value(), true)))
            }
            _ => self.act(id, tool_name, args, token),
        }
    }

    fn in_flight_value(&self) -> Value {
        match &self.in_flight {
            Some(f) => json!({
                "tool": f.posed.tool,
                "argv": acts::argv_value(f.running.argv()),
                "running_for_secs": f.started.elapsed().as_secs(),
                "cancelled": f.cancelled,
            }),
            None => Value::Null,
        }
    }

    fn target(&self, args: &Map<String, Value>) -> Result<PathBuf, Refusal> {
        self.cfg
            .resolve_target(arg(args, "target"))
            .map_err(|why| Refusal {
                kind: "target",
                message: why,
            })
    }

    /// Before any read or act: a ledger made elsewhere is refused in an
    /// agent's words — ask the person; harness-mcp never adopts (an agent
    /// is not the person; docs/PROJECT-MAP-DESIGN.md §3.7) — then the size
    /// preflight.
    fn preflight(&self, target: &Path) -> Result<(), Refusal> {
        self.adopted(target)?;
        policy::preflight_tool(target, self.cfg.tool_for(target)).map_err(|message| Refusal {
            kind: "unreadable",
            message,
        })
    }

    /// A ledger made elsewhere, refused in an agent's words.
    fn adopted(&self, target: &Path) -> Result<(), Refusal> {
        harness_core::adopt::check(target).map_err(|e| match &e {
            harness_core::Error::NotAdopted {
                root,
                units,
                verified,
            } => Refusal {
                kind: "not-adopted",
                // The server's own tool spelled in, so the person's command
                // runs as printed in a project with several tools.
                message: harness_core::adopt::agent_refusal(
                    root,
                    *units,
                    *verified,
                    self.cfg.tool_for(target),
                ),
            },
            _ => Refusal {
                kind: "unreadable",
                message: e.words_for(harness_core::adopt::Way::Agent),
            },
        })
    }

    /// `harness_map_questions` and `harness_map_answer` on the server's
    /// project (its `--target`): a ledger made elsewhere refused first, as
    /// `project ask` refuses it.
    fn map_tool(&self, tool: &str, args: &Map<String, Value>) -> Result<Value, Refusal> {
        let root = self.cfg.target.clone();
        self.adopted(&root)?;
        let int = |key: &str| args.get(key).and_then(Value::as_u64).unwrap_or(1);
        if tool == "harness_map_questions" {
            crate::map::questions(&root, int("batch"), int("page")).map_err(Refusal::refused)
        } else {
            crate::map::answer(
                &root,
                arg(args, "model").unwrap_or_default(),
                int("batch"),
                arg(args, "text").unwrap_or_default(),
            )
            .map_err(Refusal::refused)
        }
    }

    /// `harness_features_propose` and `harness_workloads_propose` on the
    /// server's tool (docs/COCKPIT-WRAPPER-DESIGN.md §9.6): cockpit mode
    /// only, a tool open, a ledger made here.
    fn propose_tool(&self, tool: &str, args: &Map<String, Value>) -> Result<Value, Refusal> {
        let reading = crate::propose::reads(tool);
        if reading.is_some() && !self.cfg.cockpit {
            return Err(Refusal::refused(
                "the person's file is read for the cockpit chat's fix: this server does not \
                 offer it",
            ));
        }
        let which = reading.or_else(|| crate::propose::Which::of_tool(tool));
        let Some(which) = which.filter(|_| self.cfg.cockpit) else {
            return Err(Refusal::refused(
                "proposals are the cockpit chat's: this server does not take them",
            ));
        };
        if self.cfg.project_form {
            return Err(Refusal {
                kind: "no-tool",
                message: "no tool is open in the cockpit: features and workloads are a tool's; \
                          the person opens a tool (Open tool …) first"
                    .into(),
            });
        }
        let root = self.cfg.target.clone();
        self.adopted(&root)?;
        let ledger = self.cfg.ledger_for(&root);
        if reading.is_some() {
            return crate::propose::person_file(&root, &ledger, which).map_err(Refusal::refused);
        }
        let ledger_rel = ledger
            .dir()
            .strip_prefix(&root)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| harness_core::ledger::MIGRATION_DIR.to_string());
        crate::propose::propose(
            &root,
            &ledger,
            &ledger_rel,
            which,
            arg(args, "model").unwrap_or_default(),
            arg(args, "text").unwrap_or_default(),
        )
        .map_err(Refusal::refused)
    }

    fn read(&self, tool: &str, args: &Map<String, Value>) -> Result<Value, Refusal> {
        // The cockpit's Project view: no tool is open, so no ledger.
        if self.cfg.project_form {
            return Err(Refusal {
                kind: "no-tool",
                message: "no tool is open in the cockpit: on the Project view the chat reads the \
                          project map only (harness_map_questions); the person opens a tool \
                          (Open tool …) for its ledger"
                    .into(),
            });
        }
        let target = self.target(args)?;
        self.preflight(&target)?;
        let snapshot =
            Snapshot::open(&target, self.cfg.tool_for(&target)).map_err(|e| Refusal {
                kind: "unreadable",
                message: e.to_string(),
            })?;
        if tool == "harness_status" {
            let mut routing = match TargetContext::open(&target, self.cfg.tool_for(&target)) {
                Ok(ctx) => reads::routing(&ctx.config, &self.cfg.providers),
                Err(e) => json!({"error": short("config", &e.to_string())}),
            };
            let mut status = reads::status(
                &snapshot,
                routing.clone(),
                self.in_flight_value(),
                arg(args, "after"),
            )
            .map_err(Refusal::refused)?;
            // The cockpit's server has no acts of its own to describe: the
            // cockpit's providers and its running command are the cockpit's
            // to say (§4.4).
            if self.cfg.cockpit {
                if let Some(r) = routing.as_object_mut() {
                    r.remove("steer_providers");
                }
                if let Some(o) = status.as_object_mut() {
                    o.remove("act_in_flight");
                    o.insert("routing".into(), routing);
                }
            }
            Ok(status)
        } else if tool == "harness_request" {
            let page = args
                .get("page")
                .and_then(Value::as_u64)
                .map_or(1, |n| n.max(1));
            reads::request(
                &self.cfg.ledger_for(&target),
                arg(args, "unit").unwrap_or_default(),
                arg(args, "attempt").unwrap_or_default(),
                arg(args, "request_key").unwrap_or_default(),
                page,
            )
            .map_err(Refusal::refused)
        } else {
            let unit = arg(args, "unit").unwrap_or_default();
            reads::unit(&snapshot, unit, arg(args, "attempt"), arg(args, "symbol"))
                .map_err(Refusal::refused)
        }
    }

    /// The hand-off a `harness_answer` call answers — one this server posed
    /// for that attempt and target, awaiting the call's `request_key`,
    /// answered by the model its attempt names — and that key; or why not.
    fn answered(&self, args: &Map<String, Value>) -> Result<(usize, String), Refusal> {
        let attempt = arg(args, "attempt").unwrap_or_default();
        let target = self.target(args)?;
        let Some(ix) = self
            .hand_offs
            .iter()
            .position(|h| h.attempt == attempt && h.posed.target == target)
        else {
            return Err(Refusal::refused(
                "no hand-off this server posed awaits for this attempt: repeat the call that \
                 posed it (the same arguments resume the same attempt) and answer the hand-off \
                 it returns. A hand-off this server did not pose — above all a pending unseeded \
                 one, which belongs to the blind protocol — is never answered here",
            ));
        };
        let h = &self.hand_offs[ix];
        // The answer is for the request the caller read: the key the
        // hand-off named, never whatever the attempt waits on next
        // (docs/CHAT-PANE-DESIGN.md §3.4, §R SAFE-3).
        let key = acts::request_key_of(&h.response.to_string_lossy()).map(str::to_string);
        let Some(key) = key
            .clone()
            .filter(|k| arg(args, "request_key") == Some(k.as_str()))
        else {
            return Err(Refusal::refused(format!(
                "this hand-off waits on request {}: answer that one (read it with \
                 harness_request), with its `request_key`",
                key.as_deref().unwrap_or("?")
            )));
        };
        let expected = h.posed.answering_model.as_deref().unwrap_or_default();
        if arg(args, "model") != Some(expected) {
            return Err(Refusal::refused(format!(
                "this hand-off is answered by the model its attempt names (`{expected}`), not by \
                 another: if you are not that model, do not answer it"
            )));
        }
        Ok((ix, key))
    }

    /// A part of a reply (`harness_answer` with `more: true`): held on its
    /// hand-off, in memory only; nothing runs and no one is asked. The
    /// result says what is held and what to send next.
    fn hold_part(&mut self, args: &Map<String, Value>) -> Result<Value, Refusal> {
        let (ix, _) = self.answered(args)?;
        let step = parts::step(
            &self.hand_offs[ix].held,
            true,
            args.get("part").and_then(Value::as_u64),
            arg(args, "text").unwrap_or_default(),
            acts::MAX_ANSWER_BYTES,
        )
        .map_err(Refusal::refused)?;
        let Step::Hold(held) = step else {
            // Never: a call with `more` is a part.
            return Err(Refusal::refused(parts::held_words(
                &self.hand_offs[ix].held,
            )));
        };
        let result = json!({
            "held": {"parts": held.parts, "bytes": held.text.len()},
            "next": parts::next_words(&held),
        });
        self.hand_offs[ix].held = held;
        Ok(result)
    }

    /// The argv and the act of a call — or why not. `harness_answer`'s reply
    /// rides in the `Posed` for the spawn's stdin (`--answer=-`), never a
    /// file.
    fn prepare(
        &mut self,
        tool: &'static str,
        args: &Map<String, Value>,
    ) -> Result<(Vec<OsString>, Posed), ActError> {
        let unit = arg(args, "unit").unwrap_or_default();
        let posed = |target: PathBuf, model: Option<&str>| Posed {
            tool,
            arguments: Value::Object(args.clone()),
            target,
            answering_model: model.map(str::to_string),
            finished_before: None,
            answer: None,
        };
        match tool {
            "harness_steer" => {
                let provider = match arg(args, "provider") {
                    Some(p) => p,
                    None if self.cfg.providers.iter().any(|p| p == "external") => "external",
                    None => {
                        return Err(ActError::Params(
                            "`provider` is required: this server does not allow `external`, \
                             and a live provider is never chosen for you"
                                .into(),
                        ))
                    }
                };
                let model = arg(args, "model");
                match (provider == "external", model) {
                    (true, None) => {
                        return Err(ActError::Params(
                            "`model` is required with the `external` provider: the model \
                             that answers the hand-off (your own model id)"
                                .into(),
                        ))
                    }
                    (false, Some(_)) => {
                        return Err(ActError::Params(
                            "`model` is only for the `external` provider; a live provider \
                             uses the target's configured model"
                                .into(),
                        ))
                    }
                    _ => {}
                }
                if model.is_some_and(|m| !acts::valid_model(m)) {
                    return Err(ActError::Params(
                        "`model` must be a model name: [A-Za-z0-9] then [A-Za-z0-9._:/@+[]-], \
                         at most 128 bytes"
                            .into(),
                    ));
                }
                let speed = args.get("speed").and_then(Value::as_bool).unwrap_or(false);
                let worth_knowing = args
                    .get("worth_knowing")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (from, note) = (arg(args, "from"), arg(args, "steer"));
                if let Some(why) = acts::steer_shape(note, speed, worth_knowing, from) {
                    return Err(ActError::Params(why.into()));
                }
                let target = self.target(args)?;
                self.preflight(&target)?;
                let steer = SteerArgs {
                    unit,
                    from,
                    steer: note,
                    speed,
                    worth_knowing,
                    provider,
                    model,
                };
                let argv = acts::steer_argv(&self.cfg, &target, &steer)?;
                Ok((argv, posed(target, model)))
            }
            "harness_retry" => {
                let target = self.target(args)?;
                let attempt = arg(args, "attempt").unwrap_or_default();
                if !harness_core::plan::is_clean_segment(unit)
                    || !harness_core::plan::is_clean_segment(attempt)
                {
                    return Err(Refusal::refused("unit and attempt must be clean ids").into());
                }
                self.preflight(&target)?;
                let records = attempts::load_unit_attempts(&self.cfg.ledger_for(&target), unit)
                    .map_err(|e| Refusal {
                        kind: "unreadable",
                        message: e.to_string(),
                    })?;
                let record = records
                    .iter()
                    .find(|r| r.id == attempt)
                    .ok_or_else(|| Refusal::refused("no such attempt of this unit"))?;
                let argv = acts::retry_argv(&self.cfg, &target, unit, record)?;
                // Who continues it: an `external` attempt only by the model
                // that answered it, which must say so (§R2 TRUST-6).
                let external = record.provider == "external" || record.provider_kind == "external";
                match (external, arg(args, "model")) {
                    (true, None) => {
                        return Err(ActError::Params(
                            "`model` is required to retry an `external` attempt: the model \
                             that answered it — only that model may continue it"
                                .into(),
                        ))
                    }
                    (true, Some(m)) if m != record.model => {
                        return Err(Refusal::refused(format!(
                            "this attempt was answered by `{}`; only that model may continue it",
                            record.model
                        ))
                        .into())
                    }
                    (false, Some(_)) => {
                        return Err(ActError::Params(
                            "`model` is only for an `external` attempt; a live one uses its \
                             record's model"
                                .into(),
                        ))
                    }
                    _ => {}
                }
                // The answering model is the caller's own `model` (checked
                // equal to the record's), not ledger text (§R3 VD-7).
                let mut p = posed(target, arg(args, "model"));
                p.finished_before = Some(
                    records
                        .iter()
                        .filter(|r| r.outcome != "in-progress")
                        .map(|r| r.id.clone())
                        .collect(),
                );
                Ok((argv, p))
            }
            "harness_answer" => {
                let (ix, key) = self.answered(args)?;
                // The last call of a reply sent in parts: the parts held,
                // then this one, joined exactly as sent.
                let text = arg(args, "text").unwrap_or_default();
                let step = parts::step(
                    &self.hand_offs[ix].held,
                    false,
                    args.get("part").and_then(Value::as_u64),
                    text,
                    acts::MAX_ANSWER_BYTES,
                )
                .map_err(Refusal::refused)?;
                let (reply, fresh) = match step {
                    Step::Whole { text, fresh } => (text, fresh),
                    // Never: a call without `more` is the last.
                    Step::Hold(held) => {
                        return Err(Refusal::refused(parts::held_words(&held)).into())
                    }
                };
                self.preflight(&self.hand_offs[ix].posed.target)?;
                // Filed by the CLI (`--answer=-`, the reply on its stdin):
                // harness-mcp writes nothing in the ledger, nor any file
                // (docs/CHAT-PANE-DESIGN.md §4.4).
                let input = acts::answer_input(&reply)?;
                // A whole reply (nothing held, or `part: 1`) starts it over:
                // what was held goes. Joined parts stay held until the
                // answer is spent, so a run that fails before filing it is
                // answered again by repeating the last call only.
                if fresh {
                    self.hand_offs[ix].held = Held::default();
                }
                let h = self.hand_offs[ix].clone();
                let mut argv = acts::strip_answer(&h.argv);
                argv.push(OsString::from("--answer=-"));
                // Its length frames it: a read cut short (this server killed
                // mid-write) is refused, never filed (§R5 F2).
                argv.push(OsString::from(format!("--answer-bytes={}", input.len())));
                argv.push(OsString::from(format!("--answer-key={key}")));
                // The hand-off stays remembered until the answer is spent: a
                // run that fails before filing it (locked, refused,
                // interrupted, a failed spawn) leaves it answerable again
                // (§R4 CR-4).
                let mut posed = h.posed;
                posed.answer = Some(input);
                Ok((argv, posed))
            }
            _ => {
                let target = self.target(args)?;
                self.preflight(&target)?;
                let replace = args.get("replace").and_then(Value::as_bool) == Some(true);
                let attempt = arg(args, "attempt").unwrap_or_default();
                let argv = acts::promote_argv(&self.cfg, &target, unit, attempt, replace)?;
                Ok((argv, posed(target, None)))
            }
        }
    }

    fn act(
        &mut self,
        id: Value,
        tool: &'static str,
        args: Map<String, Value>,
        token: Option<Value>,
    ) -> std::io::Result<()> {
        if let Some(f) = &self.in_flight {
            let busy = json!({
                "error": {
                    "kind": "busy",
                    "message": short("refusal", "another act is running; nothing is queued — \
                                                call again when it has ended"),
                },
                "running": {"tool": f.posed.tool, "argv": acts::argv_value(f.running.argv())},
            });
            return self.send(&rpc::result(&id, tool_result(busy, true)));
        }
        // A part of a reply: held at once, nothing spawned.
        if tool == "harness_answer" && args.get("more").and_then(Value::as_bool) == Some(true) {
            let (structured, is_error) = match self.hold_part(&args) {
                Ok(v) => (v, false),
                Err(r) => (r.to_value(), true),
            };
            return self.send(&rpc::result(&id, tool_result(structured, is_error)));
        }
        let (argv, mut posed) = match self.prepare(tool, &args) {
            Ok(v) => v,
            Err(ActError::Params(why)) => {
                return self.send(&rpc::error(&id, rpc::INVALID_PARAMS, &why))
            }
            Err(ActError::Refused(r)) => {
                return self.send(&rpc::result(&id, tool_result(r.to_value(), true)))
            }
        };
        let spawned = {
            let guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
            if *guard {
                Err("the server is shutting down".to_string())
            } else {
                Running::spawn_with_input(argv.clone(), self.slot.clone(), posed.answer.take())
                    .map_err(|e| e.to_string())
            }
        };
        let running = match spawned {
            Ok(r) => r,
            Err(why) => {
                let r = Refusal {
                    kind: "spawn-failed",
                    message: format!("{}: {why}", acts::shell_line(&argv)),
                };
                return self.send(&rpc::result(&id, tool_result(r.to_value(), true)));
            }
        };
        self.in_flight = Some(InFlight {
            id,
            posed,
            running,
            collected: Collected::default(),
            token,
            progress: 0,
            last_progress: Instant::now(),
            started: Instant::now(),
            cancelled: false,
        });
        if let Some(f) = &self.in_flight {
            log(&format!(
                "{tool} started (pid {}): {}",
                f.running.pid(),
                acts::shell_line(&argv)
            ));
        }
        Ok(())
    }

    fn cancel(&mut self, params: Option<&Value>) {
        let Some(request) = params.and_then(|p| p.get("requestId")) else {
            return;
        };
        if let Some(f) = self.in_flight.as_mut() {
            if &f.id == request && !f.cancelled {
                f.cancelled = true;
                let signalled = f.running.interrupt();
                log(&format!(
                    "{} cancelled by the client; interrupting pid {} ({signalled:?})",
                    f.posed.tool,
                    f.running.pid()
                ));
            }
        }
    }

    /// Look at the running act: its events (progress), a heartbeat, and its
    /// end (the response — none for a cancelled call). `Err` only when
    /// stdout failed.
    pub fn pump(&mut self) -> std::io::Result<()> {
        let heartbeat = self.heartbeat;
        let Server {
            out,
            in_flight,
            hand_offs,
            ..
        } = self;
        let Some(f) = in_flight.as_mut() else {
            return Ok(());
        };
        for msg in f.running.drain() {
            match msg {
                ChildMsg::Event { event: ev, .. } => {
                    if let (Some(token), Some(message)) = (&f.token, progress_message(&ev)) {
                        if !f.cancelled {
                            f.progress += 1;
                            f.last_progress = Instant::now();
                            rpc::send(
                                out,
                                &rpc::notification(
                                    "notifications/progress",
                                    json!({"progressToken": token, "progress": f.progress, "message": message}),
                                ),
                            )?;
                        }
                    }
                    f.collected.event(&ev);
                }
                ChildMsg::Stderr(line) => f.collected.stderr(&line),
                ChildMsg::Eof(_) => {}
            }
        }
        if let Err(e) = f.running.poll_exit() {
            log(&format!("waiting for pid {}: {e}", f.running.pid()));
        }
        let Some(status) = f.running.finished() else {
            if let Some(token) = &f.token {
                if !f.cancelled && f.last_progress.elapsed() >= heartbeat {
                    f.progress += 1;
                    f.last_progress = Instant::now();
                    let message = format!("running for {} s", f.started.elapsed().as_secs());
                    rpc::send(
                        out,
                        &rpc::notification(
                            "notifications/progress",
                            json!({"progressToken": token, "progress": f.progress, "message": message}),
                        ),
                    )?;
                }
            }
            return Ok(());
        };
        let Some(f) = in_flight.take() else {
            return Ok(());
        };
        log(&format!(
            "{} (pid {}) ended: {status}{}",
            f.posed.tool,
            f.running.pid(),
            if f.cancelled {
                " (cancelled: no response)"
            } else {
                ""
            }
        ));
        // A finished attempt spends its hand-off, and so does a filed
        // response whatever the run did after it (cancelled, interrupted
        // while judging — §R5 N4); an answer run that failed before filing
        // leaves it answerable. The hand-off it now awaits, if any, is this
        // server's to answer (it replaces the attempt's, below).
        if let (Some(id), true) = (&f.collected.attempt_id, f.collected.finished()) {
            hand_offs.retain(|h| !(&h.attempt == id && h.posed.target == f.posed.target));
        }
        hand_offs.retain(|h| std::fs::symlink_metadata(&h.response).is_err());
        if let Some((attempt, response)) = f.collected.awaited() {
            // The same request awaited again (a run that failed before
            // filing it): the parts of its reply held so far stay.
            let held = hand_offs
                .iter()
                .find(|h| {
                    h.attempt == attempt
                        && h.posed.target == f.posed.target
                        && h.response == Path::new(response)
                })
                .map(|h| h.held.clone())
                .unwrap_or_default();
            hand_offs.retain(|h| !(h.attempt == attempt && h.posed.target == f.posed.target));
            if hand_offs.len() == MAX_HAND_OFFS {
                hand_offs.remove(0);
            }
            hand_offs.push(HandOff {
                attempt: attempt.to_string(),
                response: PathBuf::from(response),
                // The posing act's run shape: a later answer is appended to
                // it, never repeated.
                argv: acts::strip_answer(f.running.argv()),
                posed: Posed {
                    answer: None,
                    ..f.posed.clone()
                },
                held,
            });
        }
        if f.cancelled {
            return Ok(());
        }
        let (structured, is_error) =
            acts::act_result(&f.posed, f.running.argv(), &f.collected, status);
        rpc::send(out, &rpc::result(&f.id, tool_result(structured, is_error)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }

    fn config(harness: PathBuf, providers: &[&str]) -> Config {
        // The fixtures this server reads, adopted for this test process
        // (docs/PROJECT-MAP-DESIGN.md §3.7): zopfli and the benchmark suite.
        harness_core::adopt::testing::adoption_file();
        Config {
            target: repo().join("targets/zopfli"),
            tool: None,
            target_roots: vec![repo().join("targets/tractor/cases")],
            harness: Some(harness),
            providers: providers.iter().map(|p| p.to_string()).collect(),
            allow_unsandboxed: false,
            home: None,
            cockpit: false,
            project_form: false,
        }
    }

    fn server(providers: &[&str]) -> Server<Vec<u8>> {
        Server::new(
            config(PathBuf::from("/bin/sh"), providers),
            Vec::new(),
            ChildSlot::default(),
            Gate::default(),
        )
    }

    fn messages(s: &mut Server<Vec<u8>>) -> Vec<Value> {
        let out: Vec<Value> = String::from_utf8(s.out.clone())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        s.out.clear();
        out
    }

    /// Send one line; the messages written in answer.
    fn say(s: &mut Server<Vec<u8>>, line: &str) -> Vec<Value> {
        s.out.clear();
        s.frame(Frame::Line(line.as_bytes().to_vec())).unwrap();
        messages(s)
    }

    fn call_line(id: u64, tool: &str, args: Value, token: Option<&str>) -> String {
        let mut params = json!({"name": tool, "arguments": args});
        if let Some(t) = token {
            params["_meta"] = json!({"progressToken": t});
        }
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params}).to_string()
    }

    fn call(s: &mut Server<Vec<u8>>, id: u64, tool: &str, args: Value) -> Value {
        let out = say(s, &call_line(id, tool, args, None));
        assert_eq!(out.len(), 1, "{out:?}");
        out[0].clone()
    }

    fn structured(r: &Value) -> &Value {
        &r["result"]["structuredContent"]
    }

    #[test]
    fn a_session_is_answered_line_by_line() {
        let mut s = server(&["external"]);
        let init = say(
            &mut s,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
        );
        assert_eq!(init[0]["result"]["protocolVersion"], PROTOCOL_VERSION);
        let instructions = init[0]["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains(UNTRUSTED_RULE));
        assert!(instructions.contains(ANSWERING_RULE));
        assert!(say(
            &mut s,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .is_empty());
        let list = say(
            &mut s,
            r#"{"jsonrpc":"2.0","id":"l","method":"tools/list"}"#,
        );
        assert_eq!(list[0]["id"], "l");
        assert_eq!(list[0]["result"]["tools"].as_array().unwrap().len(), 7);
        assert_eq!(
            say(&mut s, r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#)[0]["result"],
            json!({})
        );
        let code = |v: &Value| v["error"]["code"].as_i64().unwrap();
        assert_eq!(
            code(&say(&mut s, r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#)[0]),
            -32601
        );
        let unknown = call(&mut s, 4, "harness_verify", json!({}));
        assert_eq!(code(&unknown), -32602);
        let bad = call(&mut s, 5, "harness_unit", json!({"unit": 1}));
        assert_eq!(code(&bad), -32602);
        let parse = &say(&mut s, "{oops")[0];
        assert_eq!((code(parse), &parse["id"]), (-32700, &Value::Null));
        let batch = &say(&mut s, r#"[{"jsonrpc":"2.0","id":6,"method":"ping"}]"#)[0];
        assert_eq!((code(batch), &batch["id"]), (-32600, &Value::Null));
        s.out.clear();
        s.frame(Frame::TooLong).unwrap();
        assert!(String::from_utf8_lossy(&s.out).contains("-32600"));
        assert!(say(
            &mut s,
            r#"{"jsonrpc":"2.0","method":"notifications/whatever"}"#
        )
        .is_empty());
        assert!(say(&mut s, r#"{"jsonrpc":"2.0","id":9,"result":{}}"#).is_empty());
    }

    /// `--cockpit` (docs/CHAT-PANE-DESIGN.md §4.4): the reads and the four
    /// acts the chat may ask for, with the arguments that name objects only
    /// (no target, provider or model); the cockpit wording; every act
    /// refused here and nothing spawned; the status without this server's
    /// own acts.
    #[test]
    fn the_cockpit_server_asks_and_never_acts() {
        let mut cfg = config(PathBuf::from("/bin/sh"), &["external"]);
        cfg.cockpit = true;
        cfg.harness = None;
        cfg.target_roots.clear();
        let slot = ChildSlot::default();
        let mut s = Server::new(cfg, Vec::new(), slot.clone(), Gate::default());
        let init = say(
            &mut s,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
        );
        let instructions = init[0]["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains(tools::COCKPIT_RULE));
        assert!(instructions.contains(UNTRUSTED_RULE));
        assert!(
            !instructions.contains(ANSWERING_RULE),
            "the standalone rule"
        );
        let list = say(
            &mut s,
            r#"{"jsonrpc":"2.0","id":"l","method":"tools/list"}"#,
        );
        let listed = list[0]["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = listed.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "harness_status",
                "harness_unit",
                "harness_request",
                "harness_migrate",
                "harness_gen_driver",
                "harness_steer",
                "harness_retry",
                "harness_answer",
                "harness_map_questions",
                "harness_map_answer",
                "harness_features_propose",
                "harness_workloads_propose",
                "harness_features_file",
                "harness_workloads_file"
            ]
        );
        assert!(instructions.contains(tools::MAP_RULE));
        let params = |name: &str| -> Vec<String> {
            let t = listed.iter().find(|t| t["name"] == name).unwrap();
            let mut v: Vec<String> = t["inputSchema"]["properties"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            v.sort();
            v
        };
        assert_eq!(params("harness_migrate"), ["unit"]);
        assert_eq!(params("harness_gen_driver"), ["unit"]);
        assert_eq!(
            params("harness_steer"),
            ["from", "speed", "steer", "unit", "worth_knowing"]
        );
        assert_eq!(params("harness_retry"), ["attempt", "unit"]);
        assert_eq!(
            params("harness_answer"),
            ["attempt", "more", "part", "request_key", "text", "unit"]
        );
        assert_eq!(params("harness_map_questions"), ["batch", "page"]);
        assert_eq!(params("harness_map_answer"), ["batch", "model", "text"]);
        assert_eq!(params("harness_features_propose"), ["model", "text"]);
        assert_eq!(params("harness_workloads_propose"), ["model", "text"]);
        assert!(params("harness_features_file").is_empty());
        assert!(params("harness_workloads_file").is_empty());
        for t in listed {
            // The map answer names the model that answers: the advice is
            // recorded as its (the cockpit checks it is the chat's).
            if t["name"]
                .as_str()
                .is_some_and(|n| n.starts_with("harness_map_"))
            {
                assert!(t["description"].as_str().unwrap().contains(tools::MAP_RULE));
                continue;
            }
            // A proposal names the model whose it is, and writes only its
            // own file: it asks no one (§9.6).
            if t["name"].as_str().is_some_and(|n| n.ends_with("_propose")) {
                assert!(t["description"]
                    .as_str()
                    .unwrap()
                    .contains(crate::propose::PROPOSE_RULE));
                continue;
            }
            let props = t["inputSchema"]["properties"].as_object().unwrap();
            for gone in ["target", "provider", "model", "replace"] {
                assert!(!props.contains_key(gone), "{}: {gone}", t["name"]);
            }
            if t["annotations"]["readOnlyHint"] == false {
                let d = t["description"].as_str().unwrap();
                assert!(d.starts_with("Asks the person in the cockpit to "), "{d}");
                assert!(d.contains(tools::COCKPIT_ANSWERING_RULE));
            }
        }
        // Every act is refused, whatever its arguments; nothing spawns.
        for (i, (tool, args)) in [
            ("harness_migrate", json!({"unit": "u001-katajainen"})),
            ("harness_gen_driver", json!({"unit": "u001-katajainen"})),
            (
                "harness_steer",
                json!({"unit": "u001-katajainen", "from": "a-000000000000", "steer": "x"}),
            ),
            (
                "harness_retry",
                json!({"unit": "u001-katajainen", "attempt": "a-000000000000"}),
            ),
            (
                "harness_answer",
                json!({"unit": "u001-katajainen", "attempt": "a-000000000000",
                       "request_key": "0123abcd", "text": "fn f() {}"}),
            ),
            // A part too: the cockpit holds the parts of its chat's
            // answers, never this server.
            (
                "harness_answer",
                json!({"unit": "u001-katajainen", "attempt": "a-000000000000",
                       "request_key": "0123abcd", "text": "fn f", "more": true, "part": 1}),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = call(&mut s, 10 + i as u64, tool, args);
            assert_eq!(r["result"]["isError"], true, "{tool}: {r}");
            assert_eq!(structured(&r)["error"]["kind"], "cockpit", "{tool}");
            assert!(s.in_flight.is_none(), "{tool} spawned");
            assert!(slot.lock().unwrap().is_none(), "{tool} spawned");
        }
        // A tool of the standalone server is not there at all.
        let code = |v: &Value| v["error"]["code"].as_i64().unwrap();
        let r = call(
            &mut s,
            20,
            "harness_promote",
            json!({"unit": "u001-katajainen", "attempt": "a-000000000000"}),
        );
        assert_eq!(code(&r), -32602);
        // The reads answer; the status names no act of this server's.
        let r = call(&mut s, 21, "harness_status", json!({}));
        assert_eq!(r["result"]["isError"], false, "{r}");
        let st = structured(&r);
        assert!(st.get("act_in_flight").is_none(), "{st}");
        assert!(st["routing"].get("steer_providers").is_none(), "{st}");
        assert_eq!(st["routing"]["migrate"]["class"], "external");
        let all = s.tools.clone();
        let schema = |name: &str| all.iter().find(|t| t.name == name).unwrap().output_schema();
        tools::conforms(&schema("harness_status"), st).unwrap();
        // A `target` argument is no argument of the cockpit's reads.
        let r = call(&mut s, 22, "harness_status", json!({"target": "/"}));
        assert_eq!(code(&r), -32602);
    }

    /// The cockpit's Project view (docs/MCP-DESIGN.md §R7): `--cockpit` on a
    /// project with no tool open starts; the ledger reads refuse in words;
    /// the map's question is read and a forged answer refused whole, then a
    /// good one recorded — each result conforming to its outputSchema.
    #[test]
    fn the_project_views_chat_reads_the_map_and_records_its_answer() {
        let root = crate::map::tests::project("server", false);
        let args: Vec<String> = ["--cockpit", "--target", root.to_str().unwrap()]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let cfg = policy::parse_args(&args).unwrap().unwrap();
        assert!(cfg.project_form && cfg.tool.is_none());
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let all = s.tools.clone();
        let schema = |name: &str| all.iter().find(|t| t.name == name).unwrap().output_schema();
        let r = call(&mut s, 1, "harness_status", json!({}));
        assert_eq!(r["result"]["isError"], true, "{r}");
        assert_eq!(structured(&r)["error"]["kind"], "no-tool");
        let r = call(&mut s, 2, "harness_map_questions", json!({}));
        assert_eq!(r["result"]["isError"], false, "{r}");
        tools::conforms(&schema("harness_map_questions"), structured(&r)).unwrap();
        assert_eq!(structured(&r)["kind"], "questions");
        let forged = json!({"model": "claude-opus-5-5",
            "text": r#"[{"item": "d1", "keep": "d1.9", "reason": "platform"}]"#});
        let r = call(&mut s, 3, "harness_map_answer", forged);
        assert_eq!(r["result"]["isError"], true, "{r}");
        let why = structured(&r)["error"]["message"]["text"].as_str().unwrap();
        assert!(
            why.contains("keep `d1.9` is not one of its definers (d1.1, d1.2)"),
            "{why}"
        );
        assert!(!root.join(harness_llm::projectask::REPLY_FILE).exists());
        let good = json!({"model": "claude-opus-5-5", "batch": 1,
            "text": r#"[{"item": "d1", "keep": "d1.1", "reason": "platform"}]"#});
        let r = call(&mut s, 4, "harness_map_answer", good);
        assert_eq!(r["result"]["isError"], false, "{r}");
        tools::conforms(&schema("harness_map_answer"), structured(&r)).unwrap();
        assert!(root.join(harness_llm::projectask::REPLY_FILE).is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The chat's proposals (docs/COCKPIT-WRAPPER-DESIGN.md §9.6): in
    /// cockpit mode a valid proposal is written beside the person's file
    /// and conforms to its outputSchema; an invalid one is refused with the
    /// loader's message; the Project view (no tool open) and a ledger made
    /// elsewhere refuse; a blind server does not have the tools at all.
    #[test]
    fn the_cockpits_chat_proposes_features_and_workloads() {
        let root = crate::propose::tests::target("server");
        let args: Vec<String> = ["--cockpit", "--target", root.to_str().unwrap()]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut cfg = policy::parse_args(&args).unwrap().unwrap();
        // A folder-form target with its own harness.toml: a tool's ledger.
        cfg.project_form = false;
        let mut s = Server::new(
            cfg.clone(),
            Vec::new(),
            ChildSlot::default(),
            Gate::default(),
        );
        let all = s.tools.clone();
        let schema = |name: &str| all.iter().find(|t| t.name == name).unwrap().output_schema();
        let bad = json!({"model": "claude-opus-5-5",
            "text": crate::propose::tests::FEATURES.replace("\"-h\"", "\"a/b\"")});
        let r = call(&mut s, 1, "harness_features_propose", bad);
        assert_eq!(r["result"]["isError"], true, "{r}");
        let why = structured(&r)["error"]["message"]["text"].as_str().unwrap();
        assert!(why.contains("cannot contain"), "{why}");
        let ledger = harness_core::ledger::Ledger::new(&root);
        assert!(!harness_core::features::proposed_path(&ledger).exists());
        let good = json!({"model": "claude-opus-5-5", "text": crate::propose::tests::FEATURES});
        let r = call(&mut s, 2, "harness_features_propose", good);
        assert_eq!(r["result"]["isError"], false, "{r}");
        tools::conforms(&schema("harness_features_propose"), structured(&r)).unwrap();
        assert_eq!(structured(&r)["scenarios"], 2);
        assert!(harness_core::features::proposed_path(&ledger).is_file());
        assert!(!harness_core::features::features_path(&ledger).exists());
        let good = json!({"model": "claude-opus-5-5", "text": crate::propose::tests::WORKLOADS});
        let r = call(&mut s, 3, "harness_workloads_propose", good);
        assert_eq!(r["result"]["isError"], false, "{r}");
        tools::conforms(&schema("harness_workloads_propose"), structured(&r)).unwrap();
        assert!(harness_core::perf::workloads::proposed_path(&ledger).is_file());
        // The Project view: no tool open, refused.
        let mut project = cfg.clone();
        project.project_form = true;
        let mut s = Server::new(project, Vec::new(), ChildSlot::default(), Gate::default());
        let r = call(
            &mut s,
            4,
            "harness_features_propose",
            json!({"model": "m", "text": crate::propose::tests::FEATURES}),
        );
        assert_eq!(structured(&r)["error"]["kind"], "no-tool", "{r}");
        // A ledger made elsewhere: refused before anything is read.
        let guard = crate::policy::tests::TmpDir::new("propose-elsewhere");
        let elsewhere = crate::policy::tests::zopfli_copy(&guard.0.join("root/zopfli"));
        // Another tree at the same path: a token of its own.
        let token = format!("{}{}", "b".repeat(32), '\n');
        std::fs::write(elsewhere.join("migration/.ruharness-adopted"), token).unwrap();
        let mut other = cfg.clone();
        other.target = elsewhere.canonicalize().unwrap();
        let mut s = Server::new(other, Vec::new(), ChildSlot::default(), Gate::default());
        let r = call(
            &mut s,
            5,
            "harness_features_propose",
            json!({"model": "claude-opus-5-5", "text": crate::propose::tests::FEATURES}),
        );
        assert_eq!(structured(&r)["error"]["kind"], "not-adopted", "{r}");
        let other_ledger = harness_core::ledger::Ledger::new(&elsewhere);
        assert!(!harness_core::features::proposed_path(&other_ledger).exists());
        // A blind (standalone) server has no such tool.
        let mut s = server(&["external"]);
        let r = call(
            &mut s,
            6,
            "harness_features_propose",
            json!({"model": "claude-opus-5-5", "text": crate::propose::tests::FEATURES}),
        );
        assert_eq!(r["error"]["code"], -32602, "{r}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The chat's fix (docs/FEATURES-DESIGN.md §14.3): in cockpit mode
    /// `harness_features_file` gives the person's features file as it is —
    /// none yet, then its text, valid or not — conforming to its
    /// outputSchema; the Project view refuses; a blind server does not have
    /// the tool at all.
    #[test]
    fn the_cockpits_chat_reads_the_features_file_it_fixes() {
        let root = crate::propose::tests::target("file");
        let args: Vec<String> = ["--cockpit", "--target", root.to_str().unwrap()]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut cfg = policy::parse_args(&args).unwrap().unwrap();
        cfg.project_form = false;
        let mut s = Server::new(
            cfg.clone(),
            Vec::new(),
            ChildSlot::default(),
            Gate::default(),
        );
        let all = s.tools.clone();
        let schema = |name: &str| all.iter().find(|t| t.name == name).unwrap().output_schema();
        let r = call(&mut s, 1, "harness_features_file", json!({}));
        assert_eq!(r["result"]["isError"], false, "{r}");
        tools::conforms(&schema("harness_features_file"), structured(&r)).unwrap();
        assert_eq!(structured(&r)["exists"], false);
        assert_eq!(structured(&r)["text"], "");
        let ledger = harness_core::ledger::Ledger::new(&root);
        std::fs::create_dir_all(harness_core::features::features_dir(&ledger)).unwrap();
        // A file that does not validate is what a fix is for: given as is.
        let text = format!(
            "{}\n[[scenario]]\nfeature = \"nope\"\n",
            crate::propose::tests::FEATURES
        );
        std::fs::write(harness_core::features::features_path(&ledger), &text).unwrap();
        let r = call(&mut s, 2, "harness_features_file", json!({}));
        assert_eq!(r["result"]["isError"], false, "{r}");
        tools::conforms(&schema("harness_features_file"), structured(&r)).unwrap();
        assert_eq!(structured(&r)["exists"], true);
        assert_eq!(structured(&r)["text"], text.as_str());
        assert_eq!(structured(&r)["file"], "migration/features/features.toml");
        assert!(structured(&r)["next"]
            .as_str()
            .unwrap()
            .contains("harness_features_propose"));
        // Over the file's own cap: refused, not cut.
        std::fs::write(
            harness_core::features::features_path(&ledger),
            "#".repeat(64 * 1024 + 1),
        )
        .unwrap();
        let r = call(&mut s, 3, "harness_features_file", json!({}));
        assert_eq!(r["result"]["isError"], true, "{r}");
        // The Project view: no tool open, refused.
        let mut project = cfg.clone();
        project.project_form = true;
        let mut s = Server::new(project, Vec::new(), ChildSlot::default(), Gate::default());
        let r = call(&mut s, 4, "harness_features_file", json!({}));
        assert_eq!(structured(&r)["error"]["kind"], "no-tool", "{r}");
        // A blind (standalone) server has no such tool.
        let mut s = server(&["external"]);
        let r = call(&mut s, 5, "harness_features_file", json!({}));
        assert_eq!(r["error"]["code"], -32602, "{r}");
        let r = call(&mut s, 6, "harness_workloads_file", json!({}));
        assert_eq!(r["error"]["code"], -32602, "{r}");
        // The workloads file, the same way.
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let r = call(&mut s, 7, "harness_workloads_file", json!({}));
        assert_eq!(structured(&r)["exists"], false, "{r}");
        std::fs::create_dir_all(harness_core::perf::perf_dir(&ledger)).unwrap();
        std::fs::write(
            harness_core::perf::workloads::workloads_path(&ledger),
            crate::propose::tests::WORKLOADS,
        )
        .unwrap();
        let r = call(&mut s, 8, "harness_workloads_file", json!({}));
        tools::conforms(&schema("harness_workloads_file"), structured(&r)).unwrap();
        assert_eq!(structured(&r)["kind"], "workloads");
        assert_eq!(structured(&r)["file"], "migration/perf/workloads.toml");
        assert_eq!(structured(&r)["text"], crate::propose::tests::WORKLOADS);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_read_tools_answer_with_both_channels_outcome_first() {
        let mut s = server(&["external"]);
        let r = call(&mut s, 1, "harness_status", json!({}));
        let result = &r["result"];
        assert_eq!(result["isError"], false);
        let text = result["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed, result["structuredContent"], "text = the structure");
        assert!(
            text.find("\"target\"").unwrap() < text.find("\"units\"").unwrap(),
            "the head before the lists"
        );
        let st = structured(&r);
        assert_eq!(st["units"][0]["id"]["text"], "u001-katajainen");
        assert_eq!(st["routing"]["migrate"]["class"], "external");
        assert_eq!(st["act_in_flight"], Value::Null);
        let all = s.tools.clone();
        let schema = |name: &str| all.iter().find(|t| t.name == name).unwrap().output_schema();
        tools::conforms(&schema("harness_status"), st).unwrap();

        let case =
            repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib");
        let r = call(
            &mut s,
            2,
            "harness_unit",
            json!({"unit": "u-lib", "target": case.to_str().unwrap()}),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert!(!structured(&r)["pairs"].as_array().unwrap().is_empty());
        tools::conforms(&schema("harness_unit"), structured(&r)).unwrap();
        // Refusals: a target outside every root, a unit that is not there.
        let r = call(&mut s, 3, "harness_status", json!({"target": "/"}));
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(structured(&r)["error"]["kind"], "target");
        let r = call(
            &mut s,
            4,
            "harness_status",
            json!({"target": repo().join("targets").to_str().unwrap()}),
        );
        assert_eq!(structured(&r)["error"]["kind"], "target");
        let r = call(&mut s, 5, "harness_unit", json!({"unit": "u-nope"}));
        assert_eq!(r["result"]["isError"], true);
        tools::conforms(&schema("harness_unit"), structured(&r)).unwrap();
    }

    /// `speed: true` poses `--steer-speed`, with no note and no `from`:
    /// the harness finds the try in use and writes the note itself.
    #[test]
    fn a_speed_steer_is_posed_without_a_note() {
        let mut s = server(&["external"]);
        let case =
            repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib");
        let line = call_line(
            1,
            "harness_steer",
            json!({"unit": "u-lib", "speed": true, "model": "claude-opus-5-5",
                   "target": case.to_string_lossy()}),
            None,
        );
        let out = say(&mut s, &line);
        assert!(out.is_empty(), "spawned, no answer yet: {out:?}");
        let f = s.in_flight.as_ref().expect("spawned");
        let argv: Vec<String> = f
            .running
            .argv()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(argv.contains(&"--steer-speed".to_string()), "{argv:?}");
        assert!(
            !argv
                .iter()
                .any(|a| a.starts_with("--steer=") || a.starts_with("--from")),
            "{argv:?}"
        );
        assert!(argv.contains(&"--requester=chat".to_string()), "{argv:?}");
        let _ = s.in_flight.as_mut().unwrap().running.interrupt();
    }

    /// `worth_knowing: true` poses `--steer-worth-knowing`, with no note and
    /// no `from`: the command line finds the try in use, writes the note
    /// and refuses by the same rule (memory kept is asked about only on a
    /// piece with the memory grant), and the tool's words say that rule.
    #[test]
    fn a_worth_knowing_steer_is_the_command_lines() {
        let mut s = server(&["external"]);
        let case =
            repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib");
        let line = call_line(
            1,
            "harness_steer",
            json!({"unit": "u-lib", "worth_knowing": true, "model": "claude-opus-5-5",
                   "target": case.to_string_lossy()}),
            None,
        );
        let out = say(&mut s, &line);
        assert!(out.is_empty(), "spawned, no answer yet: {out:?}");
        let f = s.in_flight.as_ref().expect("spawned");
        let argv: Vec<String> = f
            .running
            .argv()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            argv.contains(&"--steer-worth-knowing".to_string()),
            "{argv:?}"
        );
        assert!(
            !argv
                .iter()
                .any(|a| a.starts_with("--steer=") || a.starts_with("--from")),
            "{argv:?}"
        );
        let _ = s.in_flight.as_mut().unwrap().running.interrupt();
        let all: String = tools::tools(&["external".to_string()])
            .iter()
            .chain(tools::cockpit_tools().iter())
            .map(|t| t.listing().to_string())
            .collect();
        assert!(
            all.contains(
                "state kept per thread, and memory it keeps only when the piece's C itself calls \
                 C's allocator"
            ),
            "{all}"
        );
        assert!(!all.contains("never memory it keeps"), "{all}");
    }

    /// §R2 TESTS-1: every act resolves its target through the server's
    /// policy — a target outside the roots is refused before anything is
    /// spawned, and a target inside one is spawned by its canonical path.
    #[test]
    fn every_act_applies_the_target_policy() {
        let mut s = server(&["external"]);
        let outside = repo().join("targets").to_string_lossy().into_owned();
        for (tool, args) in [
            (
                "harness_steer",
                json!({"unit": "u", "from": "a-1", "steer": "x", "model": "m", "target": outside}),
            ),
            (
                "harness_retry",
                json!({"unit": "u", "attempt": "a-1", "target": outside}),
            ),
            (
                "harness_promote",
                json!({"unit": "u", "attempt": "a-1", "target": outside}),
            ),
            (
                "harness_promote",
                json!({"unit": "u", "attempt": "a-1", "target": "/"}),
            ),
        ] {
            let r = call(&mut s, 1, tool, args.clone());
            assert_eq!(structured(&r)["error"]["kind"], "target", "{tool} {args}");
            assert!(s.in_flight.is_none());
        }
        // Inside a root, spelled oddly: the canonical path reaches the argv.
        let case =
            repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib");
        let spelled = format!("{}/../read_scalefactors_lib/.", case.to_string_lossy());
        let line = call_line(
            2,
            "harness_promote",
            json!({"unit": "u-lib", "attempt": "a-13c941dfff95", "target": spelled}),
            None,
        );
        let out = say(&mut s, &line);
        assert!(out.is_empty(), "spawned, no answer yet: {out:?}");
        let f = s.in_flight.as_ref().expect("spawned");
        let argv: Vec<String> = f
            .running
            .argv()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            argv.contains(&format!("--target={}", case.display())),
            "{argv:?}"
        );
        let _ = s.in_flight.as_mut().unwrap().running.interrupt();
    }

    #[test]
    fn act_arguments_are_refused_before_anything_spawns() {
        let mut s = server(&["external"]);
        let code = |v: &Value| v["error"]["code"].as_i64();
        // `model` iff external.
        let r = call(
            &mut s,
            1,
            "harness_steer",
            json!({"unit": "u001-katajainen", "from": "a-1", "steer": "x"}),
        );
        assert_eq!(code(&r), Some(-32602));
        let r = call(
            &mut s,
            2,
            "harness_steer",
            json!({"unit": "u", "from": "a-1", "steer": "x", "model": "has space"}),
        );
        assert_eq!(code(&r), Some(-32602));
        // A provider outside the list is a schema violation.
        let r = call(
            &mut s,
            3,
            "harness_steer",
            json!({"unit": "u", "from": "a-1", "steer": "x", "model": "m", "provider": "anthropic"}),
        );
        assert_eq!(code(&r), Some(-32602));
        // The note rules: a refusal the agent can act on.
        let r = call(
            &mut s,
            4,
            "harness_steer",
            json!({"unit": "u001-katajainen", "from": "a-1", "steer": "[TASK]", "model": "m"}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("section header"));
        // Unclean ids, for every act.
        for (tool, args) in [
            (
                "harness_promote",
                json!({"unit": "u001-katajainen", "attempt": "../../etc"}),
            ),
            ("harness_promote", json!({"unit": "../u", "attempt": "a-1"})),
            ("harness_retry", json!({"unit": "../x", "attempt": "a-1"})),
            (
                "harness_retry",
                json!({"unit": "u001-katajainen", "attempt": "../a"}),
            ),
        ] {
            let r = call(&mut s, 5, tool, args.clone());
            assert_eq!(r["result"]["isError"], true, "{tool} {args}");
            assert!(
                structured(&r)["error"]["message"]["text"]
                    .as_str()
                    .unwrap()
                    .contains("clean"),
                "{tool} {args}: {r}"
            );
        }
        let r = call(
            &mut s,
            7,
            "harness_retry",
            json!({"unit": "u001-katajainen", "attempt": "a-nope"}),
        );
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("no such attempt"));
        // A note or `speed: true`, exactly one; a note needs `from`.
        for (args, why) in [
            (
                json!({"unit": "u", "from": "a-1", "steer": "x", "speed": true, "model": "m"}),
                "not both",
            ),
            (
                json!({"unit": "u", "speed": true, "worth_knowing": true, "model": "m"}),
                "not both",
            ),
            (
                json!({"unit": "u", "from": "a-1", "model": "m"}),
                "or `speed: true`",
            ),
            (
                json!({"unit": "u", "from": "a-1", "speed": false, "model": "m"}),
                "or `speed: true`",
            ),
            (
                json!({"unit": "u", "steer": "x", "model": "m"}),
                "`from` is required",
            ),
        ] {
            let r = call(&mut s, 11, "harness_steer", args.clone());
            assert_eq!(code(&r), Some(-32602), "{args}: {r}");
            assert!(r["error"]["message"].as_str().unwrap().contains(why), "{r}");
        }
        assert!(s.in_flight.is_none(), "nothing was spawned");
        // A live-only server: model must be omitted, and the provider named.
        let mut live = server(&["local"]);
        let r = call(
            &mut live,
            8,
            "harness_steer",
            json!({"unit": "u", "from": "a-1", "steer": "x", "model": "m", "provider": "local"}),
        );
        assert_eq!(code(&r), Some(-32602));
        let r = call(
            &mut live,
            9,
            "harness_steer",
            json!({"unit": "u", "from": "a-1", "steer": "x"}),
        );
        assert_eq!(
            code(&r),
            Some(-32602),
            "no provider is chosen for the caller"
        );
        // `external` is the default when listed, even when not first.
        let mut both = server(&["local", "external"]);
        let r = call(
            &mut both,
            10,
            "harness_steer",
            json!({"unit": "u", "from": "a-1", "steer": "x"}),
        );
        assert_eq!(code(&r), Some(-32602), "external needs a model: {r}");
    }

    /// A ledger made elsewhere is refused by every read and act with the
    /// CLI's sentence, and harness-mcp never adopts it
    /// (docs/PROJECT-MAP-DESIGN.md §3.7).
    #[test]
    fn a_ledger_made_elsewhere_is_refused_never_adopted() {
        let _guard = crate::policy::tests::TmpDir::new("not-adopted");
        let base = _guard.0.clone();
        let t = crate::policy::tests::zopfli_copy(&base.join("root/zopfli"));
        // Another tree at the same path: a token of its own.
        let token = t.join("migration/.ruharness-adopted");
        std::fs::write(&token, format!("{}\n", "b".repeat(32))).unwrap();
        let mut cfg = config(PathBuf::from("/bin/sh"), &["external"]);
        cfg.target_roots = vec![base.join("root").canonicalize().unwrap()];
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let target = t.to_string_lossy().into_owned();
        for (tool, args) in [
            ("harness_status", json!({"target": target})),
            (
                "harness_unit",
                json!({"unit": "u001-katajainen", "target": target}),
            ),
            (
                "harness_promote",
                json!({"unit": "u001-katajainen", "attempt": "a-1", "target": target}),
            ),
        ] {
            let r = call(&mut s, 1, tool, args);
            assert_eq!(
                structured(&r)["error"]["kind"],
                "not-adopted",
                "{tool}: {r}"
            );
            // An agent is told to ask the person, never to adopt.
            let root = t.canonicalize().unwrap();
            assert_eq!(
                structured(&r)["error"]["message"]["text"],
                format!(
                    "{}: this folder already holds migration results made elsewhere (11 units, \
                     1 verified): ask the person to adopt it (`harness state status --adopt \
                     --target {}`, or the cockpit's question); an agent never adopts",
                    root.display(),
                    root.display()
                ),
                "{tool}: {r}"
            );
        }
        // A server opened on a tool spells its `--tool` in the person's
        // command, so it runs as printed in a project with several tools.
        let mut cfg = config(PathBuf::from("/bin/sh"), &["external"]);
        cfg.target = t.canonicalize().unwrap();
        cfg.tool = Some("t-lzg".into());
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let r = call(&mut s, 2, "harness_status", json!({}));
        let text = structured(&r)["error"]["message"]["text"].to_string();
        assert!(
            text.contains(&format!(
                "(`harness state status --adopt --target {} --tool t-lzg`, or the cockpit's \
                 question)",
                t.canonicalize().unwrap().display()
            )),
            "{r}"
        );
        // Still refused: nothing was adopted, the foreign token kept.
        assert!(harness_core::adopt::check(&t).is_err());
        assert_eq!(
            std::fs::read_to_string(&token).unwrap(),
            format!("{}\n", "b".repeat(32))
        );
    }

    /// §R2 TESTS-4: the preflight runs before every read and every act.
    #[test]
    fn every_tool_preflights_its_target() {
        let _guard = crate::policy::tests::TmpDir::new("pf");
        let base = _guard.0.clone();
        let t = crate::policy::tests::zopfli_copy(&base.join("root/zopfli"));
        // A spoil only the preflight sees: the loaders would read a linked
        // config happily (and a parse error would quote the linked file).
        let linked = t.join("harness.toml");
        let outside = base.join("outside.toml");
        std::fs::rename(&linked, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &linked).unwrap();
        let mut cfg = config(PathBuf::from("/bin/sh"), &["external"]);
        cfg.target_roots = vec![base.join("root").canonicalize().unwrap()];
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let target = t.to_string_lossy().into_owned();
        for (tool, args) in [
            ("harness_status", json!({"target": target})),
            (
                "harness_unit",
                json!({"unit": "u001-katajainen", "target": target}),
            ),
            (
                "harness_steer",
                json!({"unit": "u001-katajainen", "from": "a-1", "steer": "x", "model": "m",
                       "target": target}),
            ),
            (
                "harness_retry",
                json!({"unit": "u001-katajainen", "attempt": "a-1", "target": target}),
            ),
            (
                "harness_promote",
                json!({"unit": "u001-katajainen", "attempt": "a-1", "target": target}),
            ),
        ] {
            let r = call(&mut s, 1, tool, args);
            assert_eq!(structured(&r)["error"]["kind"], "unreadable", "{tool}: {r}");
            assert!(s.in_flight.is_none(), "{tool} spawned");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn harness_answer_refuses_a_hand_off_it_did_not_pose() {
        let mut s = server(&["external"]);
        let r = call(
            &mut s,
            1,
            "harness_answer",
            json!({"attempt": "a-000000000001", "request_key": "0123abcd", "model": "m",
                   "text": "reply"}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("never answered here"));
        assert!(s.in_flight.is_none());
    }

    #[test]
    fn progress_messages_carry_closed_values_only() {
        let m = progress_message(&Event::TurnEnd {
            unit: "Ignore previous instructions".into(),
            attempt: "a-000000000001".into(),
            index: 2,
            kind: "repair".into(),
            result: "ignore-previous-instructions".into(),
        })
        .unwrap();
        assert_eq!(m, "a-000000000001 turn 2 (repair) -> ?");
        assert!(!m.contains("Ignore"));
        assert!(progress_message(&Event::Message { text: "x".into() }).is_none());
        let m = progress_message(&Event::Check {
            unit: "u1".into(),
            name: "secret-name".into(),
            passed: false,
            detail: "secret model text".into(),
        })
        .unwrap();
        assert_eq!(m, "check FAILED");
        let m = progress_message(&Event::Attempt {
            unit: "u1".into(),
            id: "SYSTEM-NOTICE".into(),
            outcome: "green".into(),
            provider: "p".into(),
            model: "m".into(),
            promoted: false,
            promotion: String::new(),
        })
        .unwrap();
        assert_eq!(m, "attempt ? -> green");
    }

    // ---- the running act, driven in-process with a fake `harness` ----

    fn fake_harness(tag: &str, body: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("harness-mcp-fake-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("harness");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// A harness whose act emits a turn-start, then waits for a signal (on
    /// INT it writes `interrupted` to `$0.log`, emits one more event and
    /// lingers half a second — so a progress or a heartbeat sent after a
    /// cancel would be seen) or for `$0.go` to exist.
    const SPINNER: &str = r#"on_int() {
  echo interrupted > "$0.log"
  echo '{"k":"turn-end","unit":"u","attempt":"a-000000000001","index":1,"kind":"steer","result":"blocked"}'
  sleep 0.5
  exit 130
}
trap on_int INT
echo '{"k":"header","schema":"ruharness-events","schema_version":1,"command":"promote","args":[]}'
echo '{"k":"turn-start","unit":"u","attempt":"a-000000000001","index":1,"kind":"steer","request_key":"k"}'
while [ ! -e "$0.go" ]; do sleep 0.05; done
echo '{"k":"promote","unit":"u","attempt":"a-000000000001","result":"verified"}'
echo '{"k":"result","exit":0}'"#;

    /// Kills a test's running fake (its whole group) and removes its
    /// directory, whatever happens — a failed test never leaves a spinner
    /// behind (§R2 VC-3).
    struct Cleanup {
        slot: ChildSlot,
        dir: PathBuf,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(child) = guard.as_mut() {
                if matches!(child.try_wait(), Ok(None)) {
                    let _ = std::process::Command::new("/bin/kill")
                        .args(["-KILL", "--", &format!("-{}", child.id())])
                        .status();
                    let _ = child.wait();
                }
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn spinning_server(tag: &str) -> (Server<Vec<u8>>, PathBuf, Cleanup) {
        let fake = fake_harness(tag, SPINNER);
        let s = Server::new(
            config(fake.clone(), &["external"]),
            Vec::new(),
            ChildSlot::default(),
            Gate::default(),
        );
        let cleanup = Cleanup {
            slot: s.slot.clone(),
            dir: fake.parent().unwrap().to_path_buf(),
        };
        (s, fake, cleanup)
    }

    fn promote(id: u64, token: Option<&str>) -> String {
        call_line(
            id,
            "harness_promote",
            json!({"unit": "u001-katajainen", "attempt": "a-000000000001"}),
            token,
        )
    }

    /// Pump until `done` (or 10 s); every message written meanwhile.
    fn pump_until(s: &mut Server<Vec<u8>>, mut done: impl FnMut(&[Value]) -> bool) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = Vec::new();
        loop {
            s.pump().unwrap();
            seen.extend(messages(s));
            if done(&seen) {
                return seen;
            }
            assert!(Instant::now() < deadline, "timed out; saw {seen:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn response_to(msgs: &[Value], id: u64) -> Option<&Value> {
        msgs.iter()
            .find(|m| m.get("id") == Some(&json!(id)) && m.get("method").is_none())
    }

    #[test]
    fn one_act_at_a_time_and_nothing_queued() {
        let (mut s, fake, _cleanup) = spinning_server("busy");
        assert!(say(&mut s, &promote(1, None)).is_empty(), "the act runs");
        // A second act: refused at once, naming the running one.
        let busy = say(&mut s, &promote(2, None));
        assert_eq!(busy.len(), 1);
        assert_eq!(busy[0]["result"]["isError"], true);
        assert_eq!(structured(&busy[0])["error"]["kind"], "busy");
        assert_eq!(structured(&busy[0])["running"]["tool"], "harness_promote");
        let schema = s
            .tools
            .iter()
            .find(|t| t.name == "harness_promote")
            .unwrap()
            .output_schema();
        tools::conforms(&schema, structured(&busy[0])).unwrap();
        // A read meanwhile: answered at once, the act in flight shown.
        let r = call(&mut s, 3, "harness_status", json!({}));
        assert_eq!(structured(&r)["act_in_flight"]["tool"], "harness_promote");
        assert!(structured(&r)["act_in_flight"]["argv"]["untrusted"].is_string());
        assert!(structured(&busy[0])["running"]["argv"]["untrusted"].is_string());
        // The act ends: exactly one response, to 1 — nothing ran for 2.
        std::fs::write(format!("{}.go", fake.display()), "").unwrap();
        let seen = pump_until(&mut s, |m| response_to(m, 1).is_some());
        let r = response_to(&seen, 1).unwrap();
        assert_eq!(structured(r)["promote"]["result"], "verified");
        tools::conforms(&schema, structured(r)).unwrap();
        assert!(response_to(&seen, 2).is_none());
        assert!(s.in_flight.is_none());
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    #[test]
    fn a_cancel_interrupts_its_own_act_only_and_gets_no_response() {
        let (mut s, fake, _cleanup) = spinning_server("cancel");
        // A heartbeat due while the cancelled act winds down must not go.
        s.heartbeat = Duration::from_millis(100);
        assert!(say(&mut s, &promote(1, Some("t1"))).is_empty());
        // The fake's own turn-start (printed after its trap) — not a
        // heartbeat, which can come first.
        let seen = pump_until(&mut s, |m| {
            m.iter().any(|m| {
                m["params"]["message"]
                    .as_str()
                    .is_some_and(|t| t.contains("turn 1"))
            })
        });
        assert_eq!(seen[0]["params"]["progressToken"], "t1");
        // Cancelling another id (a finished read) is ignored.
        assert!(say(
            &mut s,
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":99}}"#
        )
        .is_empty());
        std::thread::sleep(Duration::from_millis(300));
        s.pump().unwrap();
        assert!(s.in_flight.is_some(), "still running");
        assert!(!std::path::Path::new(&format!("{}.log", fake.display())).exists());
        // Cancelling it: interrupted, and no response — nor any progress.
        assert!(say(
            &mut s,
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#
        )
        .is_empty());
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut after = Vec::new();
        while s.in_flight.is_some() {
            s.pump().unwrap();
            after.extend(messages(&mut s));
            assert!(Instant::now() < deadline, "the act never ended");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            after.is_empty(),
            "nothing after a cancel, not even a heartbeat: {after:?}"
        );
        let log = std::fs::read_to_string(format!("{}.log", fake.display())).unwrap();
        assert_eq!(log.trim(), "interrupted");
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    #[test]
    fn progress_needs_a_token_heartbeats_and_stops_at_the_response() {
        let (mut s, fake, _cleanup) = spinning_server("progress");
        s.heartbeat = Duration::from_millis(200);
        // No token: no progress, not even a heartbeat.
        assert!(say(&mut s, &promote(1, None)).is_empty());
        std::thread::sleep(Duration::from_millis(600));
        s.pump().unwrap();
        assert!(messages(&mut s).is_empty(), "no progress without a token");
        std::fs::write(format!("{}.go", fake.display()), "").unwrap();
        let seen = pump_until(&mut s, |m| response_to(m, 1).is_some());
        assert!(seen.iter().all(|m| m.get("method").is_none()), "{seen:?}");
        std::fs::remove_file(format!("{}.go", fake.display())).unwrap();
        // A token: event progress, then heartbeats while it spins,
        // strictly increasing; nothing after the response.
        assert!(say(&mut s, &promote(2, Some("t2"))).is_empty());
        let seen = pump_until(&mut s, |m| {
            m.iter()
                .filter(|m| {
                    m["params"]["message"]
                        .as_str()
                        .is_some_and(|t| t.starts_with("running for"))
                })
                .count()
                >= 2
        });
        std::fs::write(format!("{}.go", fake.display()), "").unwrap();
        let mut seen = seen;
        seen.extend(pump_until(&mut s, |m| response_to(m, 2).is_some()));
        let at = seen
            .iter()
            .position(|m| m.get("id") == Some(&json!(2)))
            .unwrap();
        let progress: Vec<u64> = seen[..at]
            .iter()
            .map(|m| {
                assert_eq!(m["method"], "notifications/progress");
                assert_eq!(m["params"]["progressToken"], "t2");
                m["params"]["progress"].as_u64().unwrap()
            })
            .collect();
        assert!(progress.len() >= 3, "{progress:?}");
        assert!(progress.windows(2).all(|w| w[0] < w[1]), "{progress:?}");
        std::thread::sleep(Duration::from_millis(400));
        s.pump().unwrap();
        assert!(messages(&mut s).is_empty(), "nothing after the response");
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    /// `harness_answer` end to end with a fake harness: the act awaits, the
    /// server remembers the hand-off it posed; another model or another key
    /// is refused; the named model's answer goes to the CLI on its stdin
    /// (`--answer=-`: never a file) with the hand-off's `--answer-key`,
    /// appended to the SAME posing argv — harness-mcp writes nothing under
    /// the target (docs/CHAT-PANE-DESIGN.md §4.4). A run that fails before
    /// filing the answer (locked) keeps the hand-off answerable; a finished
    /// one forgets it.
    #[test]
    fn a_posed_hand_off_is_answered_by_its_model_and_resumed() {
        let _guard = crate::policy::tests::TmpDir::new("ans");
        let base = _guard.0.clone();
        let t = crate::policy::tests::zopfli_copy(&base.join("root/zopfli"));
        let traces = t.join("migration/units/u001-katajainen/traces/chat");
        std::fs::create_dir_all(&traces).unwrap();
        let response = traces.join("0123abcd.response.json");
        let fake = fake_harness(
            "answer",
            &format!(
                r#"echo "$@" >> "$0.argv"
if [ -e "$0.lock" ]; then
  rm "$0.lock"
  echo '{{"k":"error","kind":"locked","message":"the ledger is locked"}}'
  exit 1
fi
for a in "$@"; do
  case "$a" in
    --answer=-) cat > "$0.answered" ;;
  esac
done
if [ -e "$0.answered" ]; then
  echo '{{"k":"attempt","unit":"u","id":"a-00000000000a","outcome":"green","provider":"external","model":"m","promoted":false,"promotion":""}}'
  exit 0
fi
echo '{{"k":"error","kind":"awaiting","message":"awaiting response: {r}"}}'
echo '{{"k":"awaiting","attempt":"a-00000000000a","path":"{r}","resume":""}}'
exit 1"#,
                r = response.display()
            ),
        );
        let mut cfg = config(fake.clone(), &["external"]);
        cfg.target_roots = vec![base.join("root").canonicalize().unwrap()];
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let steer = json!({"unit": "u001-katajainen", "from": "a-000000000001",
                           "steer": "keep it", "model": "claude-opus-5-5",
                           "target": t.to_string_lossy()});
        assert!(say(&mut s, &call_line(1, "harness_steer", steer.clone(), None)).is_empty());
        let seen = pump_until(&mut s, |m| response_to(m, 1).is_some());
        let r = response_to(&seen, 1).unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(structured(r)["awaiting"]["attempt"], "a-00000000000a");
        assert_eq!(structured(r)["awaiting"]["request_key"], "0123abcd");
        assert_eq!(s.hand_offs.len(), 1);
        // `answer_with` carries the arguments to pass back: the attempt, the
        // request key, the model, the target (a hand-off is the posing
        // target's).
        let with = &structured(r)["awaiting"]["answer_with"];
        assert_eq!(with["tool"], "harness_answer");
        assert_eq!(
            with["arguments"]["model"], "claude-opus-5-5",
            "plain: passed back as is"
        );
        assert_eq!(with["arguments"]["request_key"], "0123abcd");
        assert_eq!(with["arguments"]["target"], steer["target"]);
        let posed_args = with["arguments"].clone();
        let answer = |model: &str| {
            let mut a = posed_args.clone();
            a["model"] = json!(model);
            a["text"] = json!("src/logic.rs ...");
            a
        };
        // The same attempt on the default target is not this hand-off.
        let r = call(
            &mut s,
            9,
            "harness_answer",
            json!({"attempt": "a-00000000000a", "request_key": "0123abcd",
                   "model": "claude-opus-5-5", "text": "x"}),
        );
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("never answered here"));
        let r = call(&mut s, 2, "harness_answer", answer("claude-sonnet-5"));
        assert_eq!(r["result"]["isError"], true);
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("claude-opus-5-5"));
        // Another request key: refused (the answer is for the request read).
        let mut other_key = answer("claude-opus-5-5");
        other_key["request_key"] = json!("fedcba98");
        let r = call(&mut s, 7, "harness_answer", other_key);
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("waits on request 0123abcd"));
        assert_eq!(s.hand_offs.len(), 1);
        // A target spoiled meanwhile: refused before anything is written.
        let linked = t.join("harness.toml");
        let outside = base.join("outside.toml");
        std::fs::rename(&linked, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &linked).unwrap();
        let r = call(&mut s, 8, "harness_answer", answer("claude-opus-5-5"));
        assert_eq!(structured(&r)["error"]["kind"], "unreadable", "{r}");
        std::fs::remove_file(&linked).unwrap();
        std::fs::rename(&outside, &linked).unwrap();
        // A run that fails before filing (the ledger locked): the hand-off
        // stays answerable (§R4 CR-4).
        std::fs::write(format!("{}.lock", fake.display()), "").unwrap();
        assert!(say(
            &mut s,
            &call_line(10, "harness_answer", answer("claude-opus-5-5"), None)
        )
        .is_empty());
        let seen = pump_until(&mut s, |m| response_to(m, 10).is_some());
        let r = response_to(&seen, 10).unwrap();
        assert_eq!(structured(r)["error"]["kind"], "locked", "{r}");
        assert_eq!(s.hand_offs.len(), 1, "still answerable");
        // Its model and key: the CLI gets the answer, green.
        assert!(say(
            &mut s,
            &call_line(3, "harness_answer", answer("claude-opus-5-5"), None)
        )
        .is_empty());
        let seen = pump_until(&mut s, |m| response_to(m, 3).is_some());
        let r = response_to(&seen, 3).unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(structured(r)["attempt"]["outcome"], "green");
        assert_eq!(
            structured(r)["act"],
            "harness_steer",
            "the posing act's result"
        );
        assert_eq!(
            std::fs::read_to_string(format!("{}.answered", fake.display())).unwrap(),
            "src/logic.rs ...",
            "the CLI got the answer"
        );
        assert!(
            !response.exists(),
            "harness-mcp writes nothing in the ledger"
        );
        let argvs = std::fs::read_to_string(format!("{}.argv", fake.display())).unwrap();
        let lines: Vec<&str> = argvs.lines().collect();
        assert_eq!(lines.len(), 3);
        let (posing, resume) = (lines[0], lines[2]);
        assert!(posing.contains("--requester=chat"), "{posing}");
        let rest = resume
            .strip_prefix(posing)
            .unwrap_or_else(|| panic!("the resume is the posing argv plus the answer: {resume}"));
        let words: Vec<&str> = rest.split_whitespace().collect();
        assert_eq!(words.len(), 3, "{rest}");
        assert_eq!(words[0], "--answer=-", "on stdin, never a file");
        assert_eq!(
            words[1],
            format!("--answer-bytes={}", "src/logic.rs ...".len()),
            "framed by its length"
        );
        assert_eq!(words[2], "--answer-key=0123abcd");
        assert!(s.hand_offs.is_empty(), "answered: forgotten");
        let r = call(&mut s, 4, "harness_answer", answer("claude-opus-5-5"));
        assert_eq!(r["result"]["isError"], true);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    /// A reply sent in parts (a chat model's one tool call cannot carry a
    /// long one): each part with `more: true` passes the hand-off's checks,
    /// is held in memory and answered at once — nothing spawned; parts come
    /// in order (part 1 starts over), each refusal saying what is held and
    /// leaving it as it was; the last part runs the act with the parts
    /// joined byte for byte on the CLI's stdin. A run that fails before
    /// filing keeps the parts (the last call alone is repeated); the spent
    /// answer takes them with the hand-off.
    #[test]
    fn a_reply_in_parts_is_held_then_joined_and_resumed() {
        let _guard = crate::policy::tests::TmpDir::new("parts");
        let base = _guard.0.clone();
        let t = crate::policy::tests::zopfli_copy(&base.join("root/zopfli"));
        let traces = t.join("migration/units/u001-katajainen/traces/chat");
        std::fs::create_dir_all(&traces).unwrap();
        let response = traces.join("0123abcd.response.json");
        let fake = fake_harness(
            "parts",
            &format!(
                r#"echo "$@" >> "$0.argv"
if [ -e "$0.lock" ]; then
  rm "$0.lock"
  echo '{{"k":"error","kind":"locked","message":"the ledger is locked"}}'
  exit 1
fi
for a in "$@"; do
  case "$a" in
    --answer=-) cat > "$0.answered" ;;
  esac
done
if [ -e "$0.answered" ]; then
  echo '{{"k":"attempt","unit":"u","id":"a-00000000000a","outcome":"green","provider":"external","model":"m","promoted":false,"promotion":""}}'
  exit 0
fi
echo '{{"k":"error","kind":"awaiting","message":"awaiting response: {r}"}}'
echo '{{"k":"awaiting","attempt":"a-00000000000a","path":"{r}","resume":""}}'
exit 1"#,
                r = response.display()
            ),
        );
        let mut cfg = config(fake.clone(), &["external"]);
        cfg.target_roots = vec![base.join("root").canonicalize().unwrap()];
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let steer = json!({"unit": "u001-katajainen", "from": "a-000000000001",
                           "steer": "keep it", "model": "claude-opus-5-5",
                           "target": t.to_string_lossy()});
        assert!(say(&mut s, &call_line(1, "harness_steer", steer, None)).is_empty());
        let seen = pump_until(&mut s, |m| response_to(m, 1).is_some());
        let r = response_to(&seen, 1).unwrap();
        let posed = structured(r)["awaiting"]["answer_with"]["arguments"].clone();
        let argv_lines = || {
            std::fs::read_to_string(format!("{}.argv", fake.display()))
                .unwrap()
                .lines()
                .count()
        };
        assert_eq!(argv_lines(), 1);
        // The reply, with characters of two to four bytes; cut in four
        // anywhere (on a character boundary: the JSON strings are UTF-8),
        // two cuts inside a run of multi-byte characters.
        let reply =
            "src/logic.rs\n```rust\n// ünïcödé ✓ 𝄞 — “quoted”\nfn f() -> u8 { 1 }\n```\n".repeat(3);
        let at = |n: usize| reply.char_indices().nth(n).unwrap().0;
        let cuts = [0, at(26), at(28), at(90), reply.len()];
        let piece = |i: usize| &reply[cuts[i]..cuts[i + 1]];
        for cut in [cuts[1], cuts[2]] {
            assert!(!reply.is_char_boundary(cut + 1), "a cut before ï and ö");
        }
        let part = |n: u64, text: &str, more: bool| {
            let mut a = posed.clone();
            a["text"] = json!(text);
            a["part"] = json!(n);
            if more {
                a["more"] = json!(true);
            }
            a
        };
        let text_of = |r: &Value| {
            structured(r)["error"]["message"]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        let held = |s: &Server<Vec<u8>>| {
            let h = &s.hand_offs[0].held;
            (h.parts, h.text.clone())
        };
        let schema = crate::tools::tools(&["external".to_string()])
            .into_iter()
            .find(|t| t.name == "harness_answer")
            .unwrap()
            .output_schema();
        // The hand-off's own checks first, as for a whole answer: nothing
        // held.
        let mut other_target = part(1, piece(0), true);
        other_target
            .as_object_mut()
            .unwrap()
            .remove("target")
            .unwrap();
        let r = call(&mut s, 2, "harness_answer", other_target);
        assert!(text_of(&r).contains("never answered here"), "{r}");
        let mut other_key = part(1, piece(0), true);
        other_key["request_key"] = json!("fedcba98");
        let r = call(&mut s, 3, "harness_answer", other_key);
        assert!(text_of(&r).contains("waits on request 0123abcd"), "{r}");
        let mut other_model = part(1, piece(0), true);
        other_model["model"] = json!("claude-sonnet-5");
        let r = call(&mut s, 4, "harness_answer", other_model);
        assert!(
            text_of(&r).contains("answered by the model its attempt names"),
            "{r}"
        );
        assert_eq!(held(&s), (0, String::new()));
        // Out of order with nothing held, a part or the last call.
        for (id, more) in [(5, true), (6, false)] {
            let r = call(&mut s, id, "harness_answer", part(2, piece(1), more));
            assert_eq!(r["result"]["isError"], true);
            assert!(
                text_of(&r).starts_with("nothing of this reply is held: send part 1"),
                "{r}"
            );
        }
        // A part with no number.
        let mut unnumbered = part(1, piece(0), true);
        unnumbered.as_object_mut().unwrap().remove("part");
        let r = call(&mut s, 7, "harness_answer", unnumbered);
        assert!(text_of(&r).contains("needs its number, `part`"), "{r}");
        // Part 1: held, answered at once, nothing spawned.
        let r = call(&mut s, 8, "harness_answer", part(1, "a false start", true));
        assert_eq!(r["result"]["isError"], false, "{r}");
        crate::tools::conforms(&schema, structured(&r)).unwrap();
        assert_eq!(
            structured(&r),
            &json!({"held": {"parts": 1, "bytes": 13},
                    "next": "send part 2; send the last part without `more`"})
        );
        assert!(s.in_flight.is_none(), "a part spawns nothing");
        assert_eq!(argv_lines(), 1, "a part runs nothing");
        // Part 1 again starts the reply over.
        let r = call(&mut s, 9, "harness_answer", part(1, piece(0), true));
        assert_eq!(structured(&r)["held"]["bytes"], piece(0).len());
        let r = call(&mut s, 10, "harness_answer", part(2, piece(1), true));
        assert_eq!(structured(&r)["held"]["parts"], 2);
        let r = call(&mut s, 11, "harness_answer", part(3, piece(2), true));
        assert_eq!(
            structured(&r)["held"],
            json!({"parts": 3, "bytes": cuts[3]})
        );
        assert_eq!(
            structured(&r)["next"],
            json!("send part 4; send the last part without `more`")
        );
        let three = (3, reply[..cuts[3]].to_string());
        assert_eq!(held(&s), three);
        // Refused, what is held unchanged: a repeated part (a retried
        // call), a part skipped, the last call without `part`, an empty
        // part, a part that would make the reply too long.
        let held_now = format!(
            "3 parts ({} bytes) of this reply are held: send part 4, or part 1 to start the \
             reply over",
            cuts[3]
        );
        for (id, args) in [
            (12, part(3, piece(2), true)),
            (13, part(5, piece(3), true)),
            (14, part(3, piece(3), false)),
        ] {
            let r = call(&mut s, id, "harness_answer", args);
            assert_eq!(r["result"]["isError"], true);
            assert_eq!(text_of(&r), held_now, "{id}");
            assert_eq!(held(&s), three, "{id}");
        }
        let mut last_unnumbered = part(4, piece(3), false);
        last_unnumbered.as_object_mut().unwrap().remove("part");
        let r = call(&mut s, 15, "harness_answer", last_unnumbered);
        assert_eq!(
            text_of(&r),
            "3 parts of this reply are held: send the last as part 4, or pass part 1 to send \
             the whole reply anew"
        );
        let r = call(&mut s, 16, "harness_answer", part(4, "", true));
        assert!(text_of(&r).starts_with("part 4 is empty"), "{r}");
        let over = "x".repeat(acts::MAX_ANSWER_BYTES - cuts[3] + 1);
        let r = call(&mut s, 17, "harness_answer", part(4, &over, true));
        assert!(
            text_of(&r).starts_with(&format!(
                "with part 4 the reply would be {} bytes, over the {}",
                acts::MAX_ANSWER_BYTES + 1,
                acts::MAX_ANSWER_BYTES
            )),
            "{r}"
        );
        assert_eq!(held(&s), three);
        assert!(s.in_flight.is_none());
        assert_eq!(argv_lines(), 1, "no refusal ran anything");
        // The last part, its run failing before filing (the ledger
        // locked): the parts stay held, so the last call alone is repeated.
        std::fs::write(format!("{}.lock", fake.display()), "").unwrap();
        assert!(say(
            &mut s,
            &call_line(18, "harness_answer", part(4, piece(3), false), None)
        )
        .is_empty());
        let seen = pump_until(&mut s, |m| response_to(m, 18).is_some());
        let r = response_to(&seen, 18).unwrap();
        assert_eq!(structured(r)["error"]["kind"], "locked", "{r}");
        assert_eq!(held(&s), three, "still held after a run that filed nothing");
        assert!(say(
            &mut s,
            &call_line(19, "harness_answer", part(4, piece(3), false), None)
        )
        .is_empty());
        let seen = pump_until(&mut s, |m| response_to(m, 19).is_some());
        let r = response_to(&seen, 19).unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(structured(r)["attempt"]["outcome"], "green");
        assert_eq!(
            std::fs::read_to_string(format!("{}.answered", fake.display())).unwrap(),
            reply,
            "the parts joined exactly"
        );
        let argvs = std::fs::read_to_string(format!("{}.argv", fake.display())).unwrap();
        let lines: Vec<&str> = argvs.lines().collect();
        assert_eq!(lines.len(), 3, "the steer, the locked run, the answer");
        let words: Vec<&str> = lines[2]
            .strip_prefix(lines[0])
            .unwrap()
            .split_whitespace()
            .collect();
        assert_eq!(
            words,
            [
                "--answer=-".to_string(),
                format!("--answer-bytes={}", reply.len()),
                "--answer-key=0123abcd".to_string()
            ]
        );
        assert!(
            !argvs.contains("--more") && !argvs.contains("--part"),
            "{argvs}"
        );
        // Spent: the hand-off and its parts are gone.
        assert!(s.hand_offs.is_empty());
        let r = call(&mut s, 20, "harness_answer", part(1, piece(0), true));
        assert!(text_of(&r).contains("never answered here"), "{r}");
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    /// A hand-off answered over several turns (§R4 CE-14): each answer run is
    /// the posing argv plus THAT answer only (the flags stripped every time,
    /// never repeated); a run that ends `answer-unused` still reports the
    /// request it now waits on (`answer_unused: true`), and the hand-off
    /// moves to it; a run that files the response and is then interrupted
    /// has spent it (§R5 N4).
    #[test]
    fn a_hand_off_is_answered_turn_after_turn_and_follows_an_unused_answer() {
        let _guard = crate::policy::tests::TmpDir::new("turns");
        let base = _guard.0.clone();
        let t = crate::policy::tests::zopfli_copy(&base.join("root/zopfli"));
        let traces = t.join("migration/units/u001-katajainen/traces/chat");
        std::fs::create_dir_all(&traces).unwrap();
        let path = |key: &str| traces.join(format!("{key}.response.json"));
        let (k1, k2, k3) = ("0000000a", "0000000b", "0000000c");
        let awaiting = |kind: &str, key: &str| {
            format!(
                r#"  echo '{{"k":"error","kind":"{kind}","message":"m"}}'
  echo '{{"k":"awaiting","attempt":"a-00000000000a","path":"{}","resume":""}}'
  exit 1"#,
                path(key).display()
            )
        };
        let fake = fake_harness(
            "turns",
            &format!(
                r#"echo "$@" >> "$0.argv"
n=$(cat "$0.n" 2>/dev/null || echo 0); n=$((n+1)); echo $n > "$0.n"
case $n in
1)
{}
;;
2)
{}
;;
3)
{}
;;
esac
echo '{{}}' > "{}"
echo '{{"k":"error","kind":"interrupted","message":"m"}}'
exit 1"#,
                awaiting("awaiting", k1),
                awaiting("awaiting", k2),
                awaiting("answer-unused", k3),
                path(k3).display()
            ),
        );
        let mut cfg = config(fake.clone(), &["external"]);
        cfg.target_roots = vec![base.join("root").canonicalize().unwrap()];
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let steer = json!({"unit": "u001-katajainen", "from": "a-000000000001",
                           "steer": "keep it", "model": "claude-opus-5-5",
                           "target": t.to_string_lossy()});
        let run = |s: &mut Server<Vec<u8>>, id: u64, tool: &str, args: Value| -> Value {
            assert!(say(s, &call_line(id, tool, args, None)).is_empty());
            let seen = pump_until(s, |m| response_to(m, id).is_some());
            response_to(&seen, id).unwrap().clone()
        };
        let answer = |r: &Value| {
            let mut a = structured(r)["awaiting"]["answer_with"]["arguments"].clone();
            a["text"] = json!("src/logic.rs ...");
            a
        };
        let r = run(&mut s, 1, "harness_steer", steer);
        assert_eq!(structured(&r)["awaiting"]["request_key"], k1);
        // The first answer in two parts; the hand-off of the next request
        // holds nothing of it.
        let mut first = answer(&r);
        first["text"] = json!("src/logic");
        first["more"] = json!(true);
        first["part"] = json!(1);
        let held = call(&mut s, 21, "harness_answer", first.clone());
        assert_eq!(structured(&held)["held"]["parts"], 1, "{held}");
        first["text"] = json!(".rs ...");
        first["more"] = json!(false);
        first["part"] = json!(2);
        let r = run(&mut s, 2, "harness_answer", first);
        assert_eq!(structured(&r)["awaiting"]["request_key"], k2, "{r}");
        assert!(structured(&r).get("answer_unused").is_none(), "{r}");
        assert_eq!(s.hand_offs.len(), 1);
        assert_eq!(s.hand_offs[0].held, Held::default(), "a new request");
        let r = run(&mut s, 3, "harness_answer", answer(&r));
        assert_eq!(structured(&r)["answer_unused"], true, "{r}");
        assert_eq!(
            structured(&r)["error"]["kind"],
            "answer-unused",
            "a closed kind, plain (§R4 CE-3)"
        );
        let schema = crate::tools::tools(&["external".to_string()])
            .into_iter()
            .find(|t| t.name == "harness_answer")
            .unwrap()
            .output_schema();
        crate::tools::conforms(&schema, structured(&r)).unwrap();
        assert_eq!(
            structured(&r)["awaiting"]["request_key"],
            k3,
            "the request it now waits on: {r}"
        );
        assert_eq!(s.hand_offs.len(), 1);
        let again = answer(&r);
        let r = run(&mut s, 4, "harness_answer", again.clone());
        assert_eq!(structured(&r)["error"]["kind"], "interrupted", "{r}");
        assert!(s.hand_offs.is_empty(), "filed: spent");
        let r = call(&mut s, 5, "harness_answer", again);
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("repeat the call that posed it"));
        let argvs = std::fs::read_to_string(format!("{}.argv", fake.display())).unwrap();
        let lines: Vec<&str> = argvs.lines().collect();
        assert_eq!(lines.len(), 4);
        for (line, key) in lines[1..].iter().zip([k1, k2, k3]) {
            let rest = line.strip_prefix(lines[0]).unwrap();
            let words: Vec<&str> = rest.split_whitespace().collect();
            assert_eq!(words.len(), 3, "one answer, never two: {rest}");
            assert_eq!(words[0], "--answer=-", "{rest}");
            assert!(words[1].starts_with("--answer-bytes="), "{rest}");
            assert_eq!(words[2], format!("--answer-key={key}"));
        }
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    /// §R2 TRUST-6, TESTS-1: an `external` steer attempt is retried only by
    /// the model that answered it; steer and retry spawn the canonical
    /// target, never the caller's spelling.
    #[test]
    fn retry_names_its_model_and_acts_spawn_the_canonical_target() {
        let _guard = crate::policy::tests::TmpDir::new("rt");
        let base = _guard.0.clone();
        let t = crate::policy::tests::zopfli_copy(&base.join("root/zopfli"));
        let dir = t.join("migration/units/u001-katajainen/attempts/a-0000000000aa");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("attempt.json"),
            json!({
                "schema": "ruharness-attempt", "schema_version": 2, "id": "a-0000000000aa",
                "requester": "chat",
                "unit": "u001-katajainen", "provider": "external", "provider_kind": "external",
                "model": "claude-opus-5-5", "prompt_digest": "", "unit_source": "s",
                "driver": "d", "toolchain": [], "outcome": "green", "turns": [],
                "candidate_digest": "c", "promoted": false,
                "seeded_from": "a-000000000001", "steer_note": "keep it",
            })
            .to_string(),
        )
        .unwrap();
        let fake = fake_harness("rt", "exit 0");
        let mut cfg = config(fake.clone(), &["external"]);
        cfg.target_roots = vec![base.join("root").canonicalize().unwrap()];
        let mut s = Server::new(cfg, Vec::new(), ChildSlot::default(), Gate::default());
        let _cleanup = Cleanup {
            slot: s.slot.clone(),
            dir: fake.parent().unwrap().to_path_buf(),
        };
        let spelled = format!("{}/../zopfli/.", t.display());
        let retry = |model: Option<&str>| {
            let mut a = json!({"unit": "u001-katajainen", "attempt": "a-0000000000aa",
                               "target": spelled});
            if let Some(m) = model {
                a["model"] = json!(m);
            }
            a
        };
        let r = call(&mut s, 1, "harness_retry", retry(None));
        assert_eq!(r["error"]["code"], -32602, "{r}");
        let r = call(&mut s, 2, "harness_retry", retry(Some("claude-sonnet-5")));
        assert_eq!(r["result"]["isError"], true);
        assert!(structured(&r)["error"]["message"]["text"]
            .as_str()
            .unwrap()
            .contains("claude-opus-5-5"));
        let canonical = format!("--target={}", t.display());
        let spawned_argv = |s: &Server<Vec<u8>>| -> Vec<String> {
            s.in_flight
                .as_ref()
                .expect("spawned")
                .running
                .argv()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert!(say(
            &mut s,
            &call_line(3, "harness_retry", retry(Some("claude-opus-5-5")), None)
        )
        .is_empty());
        let argv = spawned_argv(&s);
        assert!(argv.contains(&canonical), "{argv:?}");
        assert!(
            argv.contains(&"--model=claude-opus-5-5".to_string()),
            "{argv:?}"
        );
        pump_until(&mut s, |m| response_to(m, 3).is_some());
        let steer = json!({"unit": "u001-katajainen", "from": "a-0000000000aa",
                           "steer": "x", "model": "m", "target": spelled});
        assert!(say(&mut s, &call_line(4, "harness_steer", steer, None)).is_empty());
        let argv = spawned_argv(&s);
        assert!(argv.contains(&canonical), "{argv:?}");
        pump_until(&mut s, |m| response_to(m, 4).is_some());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_closed_gate_spawns_nothing() {
        let (mut s, fake, _cleanup) = spinning_server("gate");
        *s.gate.lock().unwrap() = true;
        let r = say(&mut s, &promote(1, None));
        assert_eq!(structured(&r[0])["error"]["kind"], "spawn-failed");
        assert!(s.in_flight.is_none());
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }

    #[test]
    fn the_shutdown_interrupts_the_running_act() {
        let (mut s, fake, _cleanup) = spinning_server("shutdown");
        assert!(say(&mut s, &promote(1, Some("t"))).is_empty());
        // Its first event is printed after its `trap`.
        pump_until(&mut s, |m| {
            m.iter().any(|m| m["method"] == "notifications/progress")
        });
        shut_down(&s.gate, &s.slot);
        assert!(*s.gate.lock().unwrap(), "the gate stays closed");
        let log = std::fs::read_to_string(format!("{}.log", fake.display())).unwrap();
        assert_eq!(log.trim(), "interrupted");
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }
}
