//! `harness-tui` — the review cockpit's terminal front end
//! (docs/TUI-DESIGN.md §3–§6). It reads the ledger with the library's read
//! model and spawns `harness --json …` for every write; it never takes the
//! writer lock and never writes the ledger itself.
//!
//! Signals (§4 "The TUI's own signals"): SIGINT, SIGTERM and SIGHUP (and
//! QUIT, USR1, USR2, ALRM: every common signal whose default ends the
//! process) → the mouse off, interrupt the running command (it leads its
//! own process group, so the terminal's signal never reached it), wait
//! ≤ 1 s, restore the terminal, die BY the signal. In raw mode Ctrl-C is a
//! key, not a signal. While the editor of a hand edit runs in the
//! foreground, SIGINT belongs to the editor; the others are forwarded to
//! it, and the cockpit dies by them once it is gone — never under it. A hand edit that was not recorded is
//! never removed on the way out: its path is printed. The restores never
//! block (the terminal guard, `harness_tui::termguard`), and the ledger is
//! read on a loader thread (`harness_tui::load`), the preflight first.
//!
//! The chat (docs/CHAT-PANE-DESIGN.md §1.4): every way out ends its process
//! group — quit and New chat gracefully (interrupt, stdin closed, then TERM
//! and KILL), the signal path, the panic hook and a hand edit's editor dying
//! by a signal bounded (TERM at once, KILL 300 ms later, through one
//! [`die`]).

#![forbid(unsafe_code)]

use harness_tui::app::{Act, App, Command, Config, LayoutMode, LoadWhy};
use harness_tui::chat::{self, runtime::Procs};
use harness_tui::frames::Pacer;
use harness_tui::handedit;
use harness_tui::load::{self, Loader};
use harness_tui::spawn::{self, ChildSlot, Running};
use harness_tui::termguard::{EnableMouse, TermGuard, ENABLE_WAIT};
use harness_tui::view;
use ratatui::crossterm::cursor;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, Event as TermEvent,
};
use ratatui::crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::crossterm::ExecutableCommand;
use ratatui::DefaultTerminal;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode, ExitStatus, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The terminal guard: every enable runs under it; the signal path and the
/// panic hook restore through it without ever blocking. Once it is dying
/// the loop stops drawing.
static GUARD: TermGuard = TermGuard::new();

const USAGE: &str = "\
usage: harness-tui [--target DIR] [--tool ID] [--harness PATH] [--provider NAME]... [--allow-unsandboxed]
                   [--layout split|stacked] [--no-mouse] [--theme NAME] [--steps] [--no-motion]
                   [--no-chat] [--chat-runtime PATH] [--harness-mcp PATH] [--chat-model NAME]

The review cockpit over a target's migration ledger. Every write is a spawned
`harness --json …` command whose exact argv is shown and confirmed first.

  --target DIR          the target repository root (default: .)
  --tool ID             the project's mapped tool to open (migration/tools/ID/);
                        without it: the root's harness.toml, else the only tool,
                        else the tools are listed to pick from
  --harness PATH        the harness binary acts spawn (default: `harness` on PATH,
                        else the one next to this binary)
  --provider NAME       a provider profile model acts may use (repeatable;
                        default: external). Modify passes the first; Retry
                        runs only for an attempt whose provider is listed.
                        The target's harness.toml never chooses it.
  --allow-unsandboxed   pass --allow-unsandboxed to acts that run code
  --layout split|stacked
                        force side-by-side pairs, or stacked ones (default: side by
                        side at 110 columns and wider)
  --no-mouse            start with the mouse off (m in Help turns it on): for
                        a terminal whose clicks print odd characters, or to
                        select text with the mouse as usual
  --theme NAME          the colours: dark or light (designed for a dark or a
                        white background; the default is the one that fits
                        your terminal's background, which the cockpit asks
                        for, else COLORFGBG says); terminal (your terminal's
                        own blue, cyan, magenta, green, red and yellow: the
                        earlier look, and the default when the background is
                        unknown); mono (no colour: bold,
                        underline and reverse carry everything). Also
                        RUHARNESS_THEME=NAME; NO_COLOR picks mono. It beats the
                        settings file, ~/Library/Application Support/
                        ruharness/cockpit.toml (~/.config/ruharness/ on Linux;
                        $RUHARNESS_COCKPIT_CONFIG when set), whose [theme] name
                        names a theme and whose [colors] sets a role's colour
                        (a name such as bright-blue, 0-255, or #rrggbb); the
                        roles: text muted heading accent section status
                        notice label good bad attention selected disabled
                        border
  --steps               open on every step (the detail view), not on the start
                        screen; also open = \"steps\" in the settings file (s
                        shows the start screen, d there comes back)
  --no-motion           nothing on the start screen moves; also motion = false
                        in the settings file
  --no-chat             no chat pane
  --chat-runtime PATH   the Claude Code binary the chat runs (default: `claude`
                        on PATH)
  --harness-mcp PATH    the harness-mcp the chat reads through (default: the
                        one next to this binary, else on PATH)
  --chat-model NAME     the chat's model (default: Claude Code's own)
";

struct Args {
    target: PathBuf,
    tool: Option<String>,
    harness: Option<PathBuf>,
    allow_unsandboxed: bool,
    layout: LayoutMode,
    providers: Vec<String>,
    mouse: bool,
    theme: Option<String>,
    chat: bool,
    chat_runtime: Option<PathBuf>,
    harness_mcp: Option<PathBuf>,
    chat_model: Option<String>,
    steps: bool,
    no_motion: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        target: PathBuf::from("."),
        tool: None,
        harness: None,
        allow_unsandboxed: false,
        layout: LayoutMode::Auto,
        providers: Vec::new(),
        mouse: true,
        theme: None,
        chat: true,
        chat_runtime: None,
        harness_mcp: None,
        chat_model: None,
        steps: false,
        no_motion: false,
    };
    let mut it = std::env::args_os().skip(1);
    while let Some(arg) = it.next() {
        let text = arg.to_string_lossy().into_owned();
        let (flag, attached) = match text.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (text.clone(), None),
        };
        let mut value = |name: &str| -> Result<std::ffi::OsString, String> {
            match &attached {
                Some(v) => Ok(v.into()),
                None => it.next().ok_or(format!("{name} needs a value")),
            }
        };
        match flag.as_str() {
            "-h" | "--help" => return Err(String::new()),
            "--target" => args.target = PathBuf::from(value("--target")?),
            "--tool" => {
                let id = value("--tool")?.to_string_lossy().into_owned();
                harness_core::config::check_tool_id(&id).map_err(|why| format!("--tool: {why}"))?;
                args.tool = Some(id);
            }
            "--harness" => args.harness = Some(PathBuf::from(value("--harness")?)),
            "--allow-unsandboxed" => args.allow_unsandboxed = true,
            "--no-mouse" => args.mouse = false,
            "--theme" => {
                let name = value("--theme")?.to_string_lossy().into_owned();
                // Checked here, so a bad name is refused before anything starts.
                harness_tui::theme::Theme::choose(Some(&name), None, |_| None, || None)?;
                args.theme = Some(name);
            }
            "--no-chat" => args.chat = false,
            "--steps" => args.steps = true,
            "--no-motion" => args.no_motion = true,
            "--chat-runtime" => args.chat_runtime = Some(PathBuf::from(value("--chat-runtime")?)),
            "--harness-mcp" => args.harness_mcp = Some(PathBuf::from(value("--harness-mcp")?)),
            "--chat-model" => {
                let name = value("--chat-model")?.to_string_lossy().into_owned();
                if !harness_tui::fence::valid_model(&name) {
                    return Err(format!("--chat-model {name:?}: not a model name"));
                }
                args.chat_model = Some(name);
            }
            "--provider" => {
                let name = value("--provider")?.to_string_lossy().into_owned();
                // A profile name travels attached in one argv element: a
                // plain word, never a flag or a path.
                if name.is_empty()
                    || name.len() > 64
                    || !name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
                    || name.starts_with(['-', '.'])
                {
                    return Err(format!("--provider {name:?}: not a provider profile name"));
                }
                if !args.providers.contains(&name) {
                    args.providers.push(name);
                }
            }
            "--layout" => {
                args.layout = match value("--layout")?.to_str() {
                    Some("split") => LayoutMode::Split,
                    Some("stacked") => LayoutMode::Stacked,
                    _ => return Err("--layout is split or stacked".into()),
                }
            }
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    if args.providers.is_empty() {
        args.providers
            .push(harness_tui::app::EXTERNAL_PROVIDER.to_string());
    }
    Ok(args)
}

fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `--harness`, else `harness` on PATH, else the `harness` next to this
/// binary (a workspace build) — resolved to a path, so the argv each act
/// shows is exactly what runs.
fn resolve_harness(flag: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    if let Some(path) = flag {
        let path = path
            .canonicalize()
            .map_err(|e| format!("--harness {}: {e}", path.display()))?;
        if !executable(&path) {
            return Err(format!(
                "--harness {}: not an executable file",
                path.display()
            ));
        }
        return Ok(Some(path));
    }
    let on_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("harness"))
            .find(|p| executable(p))
    });
    let sibling = || {
        std::env::current_exe()
            .ok()?
            .parent()
            .map(|dir| dir.join("harness"))
            .filter(|p| executable(p))
    };
    Ok(on_path.or_else(sibling))
}

/// Where the kept hand edits live (mirrors `App::kept_paths`) — for the
/// signal path, which cannot reach the `App`: they are never removed there,
/// only named, so a signal never costs the user their edit.
static KEPT_EDITS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// The hand edit's editor while it runs: TERM/HUP (the handled signals but
/// INT) are forwarded to it and
/// recorded here; the main thread, which owns it, dies by the signal once
/// the editor is gone.
static EDITOR: Mutex<Option<Editing>> = Mutex::new(None);

#[derive(Default)]
struct Editing {
    child: Option<Child>,
    signal: Option<i32>,
}

fn guard<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long a restore or an announcement may take: a terminal that stopped
/// reading (a frozen ssh session) must never hold up dying (review PROC-2).
const WRITE_WAIT: Duration = Duration::from_millis(250);

/// Run `f` on a helper thread and wait at most `budget` for it: the writes
/// go through the stdout lock, which a main thread blocked in a write to a
/// stalled terminal holds (harness-cli's signal path does the same).
/// A helper that cannot be started runs `f` here instead (review PROC-B-8):
/// an unbounded restore beats none. The trade-off (review N-C3-8): with no
/// thread to be had AND the main thread stuck in a write to a stalled
/// terminal (holding the stdout lock), this waits for that lock — two
/// failures at once; with one of them alone the restore still happens, and
/// never blocks in the first case alone.
fn bounded(budget: Duration, f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let job = std::sync::Arc::new(Mutex::new(Some(f)));
    let theirs = job.clone();
    let helper = std::thread::Builder::new().spawn(move || {
        if let Some(f) = guard_of(&theirs).take() {
            f();
        }
        let _ = tx.send(());
    });
    match helper {
        Ok(_) => {
            let _ = rx.recv_timeout(budget);
        }
        Err(_) => {
            if let Some(f) = guard_of(&job).take() {
                f();
            }
        }
    }
}

fn guard_of<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long the mouse's last reports are waited for once it is turned off.
const MOUSE_DRAIN: Duration = Duration::from_millis(100);

/// Turn the mouse off while still in raw mode and read away the reports
/// already on their way — a release, a wheel notch — before the terminal is
/// handed to the editor or the shell, which would read them as text (review
/// PROC-B-1). Bounded: the write by [`WRITE_WAIT`], the reads by
/// [`MOUSE_DRAIN`]. The main thread only: it owns the event reader.
fn quiet_mouse() {
    bounded(WRITE_WAIT, || {
        let _ = std::io::stdout().execute(DisableMouseCapture);
    });
    let deadline = Instant::now() + MOUSE_DRAIN;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match event::poll(left) {
            Ok(true) => {
                if event::read().is_err() {
                    break;
                }
            }
            _ => break,
        }
    }
}

/// One line on stderr, bounded (the terminal may have stopped reading).
fn say(line: String) {
    bounded(WRITE_WAIT, move || {
        let _ = writeln!(std::io::stderr(), "{line}");
    });
}

/// Tell the user where every kept hand edit is (stderr, after the
/// terminal is restored) — bounded.
fn announce_kept_edits() {
    use harness_tui::app::features_edit::DraftKind;
    let dirs = guard(&KEPT_EDITS).clone();
    bounded(WRITE_WAIT, move || {
        for dir in dirs {
            // A draft is its private dir; a hand edit its `edit`.
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let what = match DraftKind::ALL
                .into_iter()
                .find(|k| name.starts_with(k.prefix()))
            {
                Some(k) => format!("your {} draft, not saved,", k.noun()),
                None => "a hand edit that was not recorded".to_string(),
            };
            let _ = writeln!(
                std::io::stderr(),
                "harness-tui: {what} is kept in {}",
                dir.display()
            );
        }
    });
}

/// Signal the editor with `sig` — only while it is unreaped (never a pid
/// the system may have reused).
fn forward(child: &mut Child, sig: i32) {
    if matches!(child.try_wait(), Ok(None)) {
        let args = harness_core::signal_target::kill_args(&sig.to_string(), child.id(), false);
        let Some(args) = args else {
            return;
        };
        let _ = std::process::Command::new("/bin/kill")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Leave the terminal as the shell expects it: cooked mode first (on the
/// tty's own descriptor, no stdout lock), then — bounded — the mouse off
/// (every mode, whether or not it was on: a shell left in mouse mode gets
/// escape codes for every click), no bracketed paste, cursor shown, main
/// screen.
fn restore_terminal() {
    let _ = terminal::disable_raw_mode();
    bounded(WRITE_WAIT, || {
        let mut out = std::io::stdout();
        let _ = out.execute(DisableMouseCapture);
        let _ = out.execute(DisableBracketedPaste);
        let _ = out.execute(cursor::Show);
        let _ = ratatui::try_restore();
    });
}

/// Every chat process (the live one and the ending ones), for the signal
/// path, the panic hook and a dying hand edit — which cannot reach the
/// `App`.
static CHATS: std::sync::OnceLock<Procs> = std::sync::OnceLock::new();

fn chats() -> Procs {
    CHATS.get_or_init(Procs::default).clone()
}

/// The bounded end (docs/CHAT-PANE-DESIGN.md §1.4): SIGTERM to every chat's
/// group now, the running command interrupted (its own ≤ 1 s), SIGKILL to
/// the chats' groups no sooner than 300 ms after the TERM, their
/// directories removed; then the terminal restored and the cockpit dies by
/// `sig`. The signal thread and a hand edit's editor dying by a signal
/// both come here.
fn die(sig: i32, slot: &ChildSlot) -> ! {
    GUARD.mark_dying();
    // The mouse off before the waits: a click meanwhile never reaches the
    // shell (review PROC-B-1).
    bounded(WRITE_WAIT, || {
        let _ = std::io::stdout().execute(DisableMouseCapture);
    });
    let procs = chats();
    let termed = Instant::now();
    chat::runtime::term_all(&procs);
    // The CLI's 250 ms courtesy budget plus its group kill.
    let _ = spawn::interrupt_and_wait(slot, Duration::from_secs(1));
    if let Some(left) =
        (termed + chat::runtime::BOUNDED_KILL_AFTER).checked_duration_since(Instant::now())
    {
        std::thread::sleep(left);
    }
    chat::runtime::kill_all(&procs);
    GUARD.restore_for_death(restore_terminal, ENABLE_WAIT);
    announce_kept_edits();
    die_by(sig);
}

fn install_signal_path(slot: ChildSlot) -> std::io::Result<()> {
    use signal_hook::consts::{SIGALRM, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGUSR1, SIGUSR2};
    // The common signals whose default ends the process restore the
    // terminal first — a shell left in mouse mode prints codes for every
    // click (review PROC-B-9). Not handled: a stop (TSTP — raw mode makes
    // Ctrl-Z a key, so only another process stops the cockpit) and the rare
    // PROF, VTALRM, XCPU, XFSZ, SYS.
    let mut signals = signal_hook::iterator::Signals::new([
        SIGINT, SIGTERM, SIGHUP, SIGQUIT, SIGUSR1, SIGUSR2, SIGALRM,
    ])?;
    std::thread::spawn(move || {
        for sig in signals.forever() {
            {
                let mut editing = guard(&EDITOR);
                if let Some(e) = editing.as_mut() {
                    // The editor owns the terminal: SIGINT is its own; the
                    // other handled signals reach it (never a reaped pid),
                    // and the main thread dies by them once it is gone.
                    if sig != SIGINT {
                        e.signal.get_or_insert(sig);
                        if let Some(child) = e.child.as_mut() {
                            forward(child, sig);
                        }
                    }
                    continue;
                }
            }
            die(sig, &slot);
        }
    });
    Ok(())
}

fn die_by(sig: i32) -> ! {
    let _ = signal_hook::low_level::emulate_default_handler(sig);
    std::process::exit(128 + sig);
}

/// Hand the terminal to the editor: the mouse off, cooked mode, main
/// screen, cursor shown.
fn suspend(terminal: &mut DefaultTerminal, drain: bool) -> std::io::Result<()> {
    std::io::stdout().execute(DisableMouseCapture)?;
    // The click that chose Hand edit came up before it acted; anything of
    // the mouse's still on its way is read away here, never by the editor.
    if drain {
        quiet_mouse();
    }
    std::io::stdout().execute(DisableBracketedPaste)?;
    terminal.show_cursor()?;
    terminal::disable_raw_mode()?;
    std::io::stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}

/// Take the terminal back and repaint everything — through `resize`, not
/// `Terminal::clear`, which asks the terminal for the cursor position (a
/// terminal that never answers would stall it and fail). Under the guard:
/// once the cockpit is dying it never re-enables anything — the mouse
/// neither (the signal path owns the terminal; this thread parks until the
/// process ends).
fn resume(terminal: &mut DefaultTerminal, mouse: bool) -> std::io::Result<()> {
    let enabled = GUARD.enable(|| -> std::io::Result<()> {
        std::io::stdout().execute(EnterAlternateScreen)?;
        terminal::enable_raw_mode()?;
        std::io::stdout().execute(EnableBracketedPaste)?;
        if mouse {
            std::io::stdout().execute(EnableMouse)?;
        }
        terminal.hide_cursor()?;
        let size = terminal.size()?;
        terminal.resize(ratatui::layout::Rect::new(0, 0, size.width, size.height))
    });
    match enabled {
        Some(result) => result,
        None => park(),
    }
}

/// The signal path is ending the process: wait for it — bounded, well past
/// its worst case (1 s for the child, the guard's wait, two bounded
/// restores and the announcement), so a dying cockpit never lingers.
fn park() -> ! {
    std::thread::sleep(Duration::from_secs(10));
    std::process::exit(1);
}

/// Run the editor on the session's files as a tracked child (so TERM/HUP
/// and the other handled signals but INT
/// can be forwarded to it), and wait. The signal that arrived meanwhile, if
/// any, is returned: the caller dies by it once the edit is safe.
fn edit_in_editor(session: &handedit::Session) -> (std::io::Result<ExitStatus>, Option<i32>) {
    let editor = handedit::editor_command(std::env::var_os("VISUAL"), std::env::var_os("EDITOR"));
    *guard(&EDITOR) = Some(Editing::default());
    let status = match session.spawn_editor(&editor) {
        Ok(child) => {
            let pid = child.id();
            if let Some(e) = guard(&EDITOR).as_mut() {
                // A signal (not INT) that arrived while the editor was starting is
                // forwarded now.
                let child = e.child.insert(child);
                if let Some(sig) = e.signal {
                    forward(child, sig);
                }
            }
            loop {
                let done = match guard(&EDITOR).as_mut().and_then(|e| e.child.as_mut()) {
                    Some(child) => child.try_wait(),
                    None => Err(std::io::Error::other(format!("editor {pid} lost"))),
                };
                match done {
                    Ok(Some(status)) => break Ok(status),
                    Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                    Err(e) => break Err(e),
                }
            }
        }
        Err(e) => Err(e),
    };
    let signal = guard(&EDITOR).take().and_then(|e| e.signal);
    (status, signal)
}

/// The hand edit: copy, edit (the terminal handed to the editor), stage —
/// the staged edit comes first, so a terminal that does not come back
/// cleanly never costs the user their edit, and an editor that exits
/// non-zero after saving keeps it too. `Ok` = staged (its note, then the
/// argv, are asked for next).
fn hand_edit(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    unit: &str,
    crate_dir: &Path,
) -> Result<(), String> {
    let session = handedit::prepare(crate_dir, &std::env::temp_dir())
        .map_err(|e| format!("hand edit: {e}"))?;
    // Named on any way out from now on, until finish_edit decides: a signal
    // between the editor's exit and the staging names it too (PROC-4).
    let edit = session.tmp.join("edit");
    guard(&KEPT_EDITS).push(edit.clone());
    let mouse = app.mouse;
    // A click's last reports are read away first — only when the mouse was
    // in use: an `e` typed on the keyboard loses no key typed after it.
    let drain = app.mouse_busy(Instant::now());
    if let Err(e) = suspend(terminal, drain) {
        let _ = resume(terminal, mouse);
        guard(&KEPT_EDITS).retain(|d| *d != edit);
        let _ = std::fs::remove_dir_all(&session.tmp);
        return Err(format!("hand edit: {e}"));
    }
    let (status, signal) = edit_in_editor(&session);
    finish_edit(app, unit, &session, status, signal, || {
        let resumed = resume(terminal, mouse);
        // Keys typed into the cooked terminal while the editor ran answer
        // nothing (a buffered Esc or `n` must not decide about this edit).
        while event::poll(Duration::ZERO).unwrap_or(false) {
            if event::read().is_err() {
                break;
            }
        }
        resumed
    })
}

/// The features Edit (docs/FEATURES-DESIGN.md §7.2): the terminal handed to
/// the editor on the draft, taken back, and the draft judged by the app.
fn features_edit(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    file: &Path,
    line: Option<u32>,
) -> Result<(), String> {
    let mouse = app.mouse;
    let drain = app.mouse_busy(Instant::now());
    if let Err(e) = suspend(terminal, drain) {
        let _ = resume(terminal, mouse);
        return Err(format!("features edit: {e}"));
    }
    let editor = app.features_editor();
    *guard(&EDITOR) = Some(Editing::default());
    let status = match std::process::Command::new("/bin/sh")
        .args(harness_tui::app::features_edit::editor_argv(
            &editor, file, line,
        ))
        .spawn()
    {
        Ok(child) => {
            if let Some(e) = guard(&EDITOR).as_mut() {
                let child = e.child.insert(child);
                if let Some(sig) = e.signal {
                    forward(child, sig);
                }
            }
            loop {
                let done = match guard(&EDITOR).as_mut().and_then(|e| e.child.as_mut()) {
                    Some(child) => child.try_wait(),
                    None => Err(std::io::Error::other("the editor was lost")),
                };
                match done {
                    Ok(Some(status)) => break Ok(status),
                    Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                    Err(e) => break Err(e),
                }
            }
        }
        Err(e) => Err(e),
    };
    let signal = guard(&EDITOR).take().and_then(|e| e.signal);
    if let Some(sig) = signal {
        // The draft is kept (named on the way out); the cockpit dies by it.
        die(sig, &ChildSlot::default());
    }
    let resumed = resume(terminal, mouse);
    while event::poll(Duration::ZERO).unwrap_or(false) {
        if event::read().is_err() {
            break;
        }
    }
    if let harness_tui::app::Command::Cleanup(tmp) = app.features_edited(status) {
        *guard(&KEPT_EDITS) = app.kept_paths();
        let _ = std::fs::remove_dir_all(tmp);
    }
    resumed.map_err(|e| format!("the terminal did not come back cleanly ({e})"))
}

/// After the editor: what it saved, or left beside the files, joins the
/// kept list the signal path prints BEFORE anything else happens — staging,
/// or `resume`, which a signal may interrupt (SAFE-10, CHK-5) — then the
/// edit is staged and the terminal taken back.
fn finish_edit(
    app: &mut App,
    unit: &str,
    session: &handedit::Session,
    status: std::io::Result<ExitStatus>,
    signal: Option<i32>,
    resume: impl FnOnce() -> std::io::Result<()>,
) -> Result<(), String> {
    let discard = |why: String| {
        let _ = std::fs::remove_dir_all(&session.tmp);
        why
    };
    let changed = session.changed().unwrap_or(true);
    // What the editor saved, or left beside the files (its recovery data
    // after a hangup): never removed.
    let keep = changed || session.has_leftovers();
    {
        let edit = session.tmp.join("edit");
        let mut kept = guard(&KEPT_EDITS);
        if !keep {
            kept.retain(|d| *d != edit);
        } else if !kept.contains(&edit) {
            kept.push(edit);
        }
    }
    if let Some(sig) = signal {
        // A signal (not INT) while editing: the edit is kept, the cockpit
        // dies by it — the chat's group with it, through the same end as
        // the signal thread's (docs/CHAT-PANE-DESIGN.md §1.4).
        if !keep {
            let _ = std::fs::remove_dir_all(&session.tmp);
        }
        die(sig, &ChildSlot::default());
    }
    let staged = match status {
        Ok(status) if status.success() => session.stage().map_err(|e| format!("hand edit: {e}")),
        Ok(status) => Err(format!("hand edit aborted: the editor exited {status}")),
        Err(e) => Err(format!("hand edit: the editor: {e}")),
    };
    let resumed = resume();
    let result = match staged {
        Ok(Some(stage)) => {
            app.edit_staged(unit.to_string(), stage, session.tmp.clone());
            if let Err(e) = resumed {
                app.say(format!(
                    "the terminal did not come back cleanly ({e}); the edit is kept"
                ));
            }
            Ok(())
        }
        Ok(None) if session.has_leftovers() => {
            app.leftovers.push(session.tmp.clone());
            Err("no change to record; what the editor left is kept (printed on quit)".into())
        }
        Ok(None) => Err(discard("no change; nothing to record".into())),
        // An abort is not a discard: macOS `vi` exits 1 after any error
        // message even when `:wq` wrote the files — a changed edit is kept
        // (E offers it), recovery data too.
        Err(why) if changed => match session.stage() {
            Ok(Some(stage)) => {
                app.keep_edit(unit.to_string(), stage, session.tmp.clone());
                Err(format!("{why}; the edit is kept — E offers it"))
            }
            _ => {
                app.leftovers.push(session.tmp.clone());
                Err(format!(
                    "{why}; the edited files are kept (printed on quit)"
                ))
            }
        },
        Err(why) if keep => {
            app.leftovers.push(session.tmp.clone());
            Err(format!(
                "{why}; what the editor left is kept (printed on quit)"
            ))
        }
        Err(why) => Err(discard(why)),
    };
    *guard(&KEPT_EDITS) = app.kept_paths();
    result
}

/// Start the loads the app asked for, and hand it the ones that finished:
/// the requests in flight fold (the loader answers the latest), so each
/// finished load carries the strongest reason asked for up to it — and one
/// that a later reaped or asked-for read supersedes is dropped
/// (`app::fold_loaded`).
/// Whether a finished load was handed to the app (the screen may differ;
/// a read starting or ending shows in `app.loading`, the frame's face).
fn pump_loads(app: &mut App, loader: &mut Loader, whys: &mut Vec<(u64, LoadWhy)>) -> bool {
    if let Some(why) = app.load_request.filter(|why| !app.read_later(*why)) {
        app.load_request = None;
        let seq = loader.request(&app.config.target);
        whys.push((seq, why));
    }
    let mut applied = false;
    if let Some(loaded) = loader.poll() {
        if let Some(why) = harness_tui::app::fold_loaded(whys, loaded.seq) {
            app.on_loaded(loaded.result, why);
            applied = true;
        }
    }
    app.loading = loader.loading();
    applied
}

/// Quit (docs/CHAT-PANE-DESIGN.md §1.4): the chat's turn interrupted and
/// its stdin closed now; after the terminal is restored the cockpit waits
/// ≤ 1.5 s for it ([`finish_chats`]), then TERM, then KILL 300 ms later.
fn end_chat_for_quit(app: &mut App) {
    app.chat.end(
        Instant::now(),
        chat::runtime::QUIT_WAIT,
        chat::runtime::QUIT_WAIT + chat::runtime::BOUNDED_KILL_AFTER,
    );
}

/// Step every ending chat until reaped, bounded by their own timers (and a
/// margin): nothing of the chat's outlives the cockpit.
fn finish_chats(app: &mut App) {
    let deadline = Instant::now()
        + chat::runtime::QUIT_WAIT
        + chat::runtime::BOUNDED_KILL_AFTER
        + Duration::from_millis(700);
    loop {
        app.chat.ending.retain_mut(|e| !e.step(Instant::now()));
        if app.chat.ending.is_empty() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    chat::runtime::kill_all(&app.chat.procs);
}

/// The most input events one frame applies: a flood of them (a long burst
/// of wheel notches) still lets the screen be drawn.
const DRAIN_CAP: usize = 200;

/// Where the loop's input comes from: the terminal, or a test's queue.
trait InputSource {
    /// Another event already waiting, read or not.
    fn waiting(&mut self) -> std::io::Result<bool>;
    /// The next event (one is waiting).
    fn read(&mut self) -> std::io::Result<TermEvent>;
}

/// The terminal's own queue.
struct TermQueue;

impl InputSource for TermQueue {
    fn waiting(&mut self) -> std::io::Result<bool> {
        event::poll(Duration::ZERO)
    }

    fn read(&mut self) -> std::io::Result<TermEvent> {
        event::read()
    }
}

/// Reads the input already waiting and applies it before the next frame.
/// A wheel or a trackpad sends dozens to hundreds of notches at once; drawn
/// one per frame they kept the screen scrolling long after the wheel
/// stopped, with the person's clicks waiting behind them. One event is
/// waiting when this is called. It stops at the first event that asks for
/// a command (the events after it wait for the next frame, so nothing is
/// read past a quit), when the queue is empty, or at [`DRAIN_CAP`].
fn drain_input(
    app: &mut App,
    queue: &harness_tui::app::QueueClock,
    source: &mut impl InputSource,
) -> std::io::Result<Command> {
    for _ in 0..DRAIN_CAP {
        let event = source.read()?;
        let now = Instant::now();
        // More input already waiting: this event is part of a burst.
        app.input_pending = source.waiting()?;
        // Every input read restarts an open dialog's quiet time (the
        // mouse's too), then it is a key, a click or a paste.
        let command = app.on_event(event, now, queue.late(now));
        if !matches!(command, Command::None) || !app.input_pending {
            return Ok(command);
        }
    }
    Ok(Command::None)
}

fn run(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    slot: &ChildSlot,
    loader: &mut Loader,
) -> std::io::Result<()> {
    let mut running: Option<Running> = None;
    let mut last_tick = Instant::now();
    let mut whys: Vec<(u64, LoadWhy)> = Vec::new();
    // The terminal's mouse modes, as last written: none yet — the first
    // iteration turns the mouse on (under the guard, like every enable).
    let mut mouse_on: Option<bool> = None;
    // Double clicks are timed by the cockpit (§7): how long each event may
    // have waited in the queue (review PROC-B-5).
    let mut queue = harness_tui::app::QueueClock::new(Instant::now());
    // A frame only when it could differ from the last one
    // (docs/COCKPIT-WRAPPER-DESIGN.md §9.8, as built (c)).
    let mut pacer = Pacer::new();
    loop {
        if GUARD.dying() {
            // The signal path owns the terminal now.
            park();
        }
        // The frame's clock: the heartbeat and the Log view's live row
        // tick with the screen, not with the last key.
        let clock = Instant::now();
        app.set_frame_clock(clock);
        if pump_loads(app, loader, &mut whys) {
            pacer.changed();
        }
        if app.chat_pump(Instant::now()) {
            pacer.changed();
        }
        app.expire_notice(Instant::now());
        app.log_waits(Instant::now());
        app.log_pass();
        if pacer.due(&app.face(clock)) {
            // A frame due only to a clock keeps the tree's widest row.
            app.labels_steady = pacer.clock_only();
            let rows = app.rows_gen;
            // Under the guard: a frame in flight when a signal restores the
            // terminal finishes before the second restore (PROC-5).
            match GUARD.enable(|| terminal.draw(|f| view::draw(f, app)).map(|_| ())) {
                Some(drawn) => drawn?,
                None => park(),
            }
            pacer.drawn(app.face(clock));
            // The frame rebuilt the tree's rows (its height changed): drawn
            // again from them, as the next frame always did.
            if app.rows_gen != rows {
                pacer.changed();
            }
        }
        // A dialog drawn whole, quiet for 300 ms, with no input pending,
        // arms: typed-ahead, pasted or auto-repeated input never answers it.
        if app.dialog_waiting() {
            let pending = event::poll(Duration::ZERO)?;
            app.arm(Instant::now(), pending);
        }
        let mut command = Command::None;
        // Proved empty first: only then does an event the wait returns
        // count as having come during it (review N2-3).
        let empty = !event::poll(Duration::ZERO)?;
        let began = Instant::now();
        let ready = event::poll(app.input_wait(running.is_some()))?;
        queue.polled(began, empty, ready, Instant::now());
        if ready {
            command = drain_input(app, &queue, &mut TermQueue)?;
            pacer.changed();
        }
        if let Some(r) = running.as_mut() {
            for msg in r.drain() {
                app.on_child_msg(msg);
                pacer.changed();
            }
            r.poll_exit()?;
            if let Some(status) = r.finished() {
                pacer.changed();
                running = None;
                if let Some(tmp) = app.on_child_exit(status) {
                    // The mirror first: a signal never names a removed edit.
                    *guard(&KEPT_EDITS) = app.kept_paths();
                    let _ = std::fs::remove_dir_all(tmp);
                }
            }
        }
        if last_tick.elapsed() >= Duration::from_secs(2) {
            app.tick();
            last_tick = Instant::now();
        }
        // A Continue under the continuation permission, once nothing holds it
        // — never once the cockpit is dying (review SAF-9).
        if matches!(command, Command::None) && running.is_none() && !GUARD.dying() {
            // A Continue that waited is taken now (run, refused or asked
            // about): the screen changes.
            let waited = app.asks.waiting.is_some();
            command = app.chat_step(Instant::now());
            if waited && app.asks.waiting.is_none() {
                pacer.changed();
            }
        }
        // The set-up after an Accept (the tool opened, its scan, its plan),
        // never while a command runs or once the cockpit is dying.
        if matches!(command, Command::None) && running.is_none() && !GUARD.dying() {
            let before = app.setup.clone();
            command = app.setup_step();
            if app.setup != before {
                pacer.changed();
            }
        }
        // The start screen's begin chain (the check-up, the map, the one
        // Accept), as the set-up's: never while a command runs.
        if matches!(command, Command::None) && running.is_none() && !GUARD.dying() {
            let before = app.start.chain.clone();
            command = app.start_chain_step();
            if app.start.chain != before {
                pacer.changed();
            }
        }
        // The plan run's step (docs/RUN-THE-PLAN-DESIGN.md), after the
        // chat's: never while a command runs or once the cockpit is dying.
        if matches!(command, Command::None)
            && running.is_none()
            && !GUARD.dying()
            && app.plan_run.is_some()
        {
            let before = app.plan_run_face();
            command = app.plan_run_step(Instant::now());
            if app.plan_run_face() != before {
                pacer.changed();
            }
        }
        // The re-check of the pieces made elsewhere, one after another:
        // never while a command runs or once the cockpit is dying.
        if matches!(command, Command::None)
            && running.is_none()
            && !GUARD.dying()
            && app.recheck_run.is_some()
        {
            let before = app.recheck_run_face();
            command = app.recheck_run_step(Instant::now());
            if app.recheck_run_face() != before {
                pacer.changed();
            }
        }
        // The check-up of this computer after a plan run stopped for three
        // pieces in a row: run as every command is, never while another
        // runs or once the cockpit is dying.
        if matches!(command, Command::None) && running.is_none() && !GUARD.dying() {
            command = app.checkup_step();
        }
        if !matches!(command, Command::None) {
            pacer.changed();
        }
        match command {
            Command::None => {}
            Command::Quit => {
                app.log_end();
                end_chat_for_quit(app);
                break;
            }
            Command::CancelAndQuit => {
                app.log_end();
                end_chat_for_quit(app);
                // The mouse off before the wait (up to 1.5 s, nothing read):
                // what comes meanwhile is read away on the way out, never by
                // the shell (review N2-1).
                if app.mouse {
                    bounded(WRITE_WAIT, || {
                        let _ = std::io::stdout().execute(DisableMouseCapture);
                    });
                }
                let _ = spawn::interrupt_and_wait(slot, Duration::from_secs(1));
                // A reaped child is finished the normal way (a recorded
                // hand edit is removed).
                if let Some(r) = running.as_mut() {
                    let deadline = Instant::now() + Duration::from_millis(500);
                    loop {
                        for msg in r.drain() {
                            app.on_child_msg(msg);
                        }
                        r.poll_exit()?;
                        if let Some(status) = r.finished() {
                            if let Some(tmp) = app.on_child_exit(status) {
                                *guard(&KEPT_EDITS) = app.kept_paths();
                                let _ = std::fs::remove_dir_all(tmp);
                            }
                            break;
                        }
                        if Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                app.mouse_may_report(Instant::now());
                break;
            }
            // Nothing starts once the signal path owns the process.
            Command::Spawn(_) if GUARD.dying() => park(),
            Command::Spawn(pending) => match Running::spawn_with_input(
                harness_tui::app::spawn_argv(&pending),
                slot.clone(),
                // A chat's answer rides on the command's stdin, never a
                // file (docs/CHAT-PANE-DESIGN.md §3.4).
                pending
                    .chat
                    .as_ref()
                    .and_then(|c| c.answer.clone())
                    .or_else(|| pending.stdin.clone())
                    .map(String::into_bytes),
            ) {
                Ok(r) => {
                    app.on_spawned(&pending);
                    running = Some(r);
                }
                Err(e) => app.on_spawn_failed(pending, &e.to_string()),
            },
            Command::Cancel => {
                if let Some(r) = running.as_mut() {
                    match r.interrupt() {
                        Ok(true) => app.say("SIGINT sent; the command cancels"),
                        Ok(false) => app.say("the command already ended"),
                        Err(e) => app.say(format!("cancel failed: {e}")),
                    }
                }
            }
            Command::Reload => app.request_load(LoadWhy::Key),
            Command::Edit { unit, crate_dir } => {
                if let Err(why) = hand_edit(terminal, app, &unit, &crate_dir) {
                    app.say(why);
                }
                // `resume` turned the mouse back on — unless a write failed
                // on the way: written again below either way (PROC-B-4).
                mouse_on = None;
            }
            Command::Cleanup(tmp) => {
                *guard(&KEPT_EDITS) = app.kept_paths();
                let _ = std::fs::remove_dir_all(tmp);
            }
            // An accepted tool of the project, from the Project view: read
            // as at the start (a ledger made elsewhere refused in words),
            // then shown, its own loader from now on.
            Command::OpenTool(id) => {
                match load::read_tool(&app.config.target, Some(&id)).and_then(|read| {
                    Loader::for_tool(Some(id.clone()))
                        .map(|l| (read, l))
                        .map_err(|e| format!("the loader thread: {e}"))
                }) {
                    Ok((read, l)) => {
                        *loader = l;
                        whys.clear();
                        app.open_tool(id, read);
                    }
                    Err(why) => app.tool_not_opened(&id, &why),
                }
            }
            Command::EditFeatures { file, line } => {
                // The draft is named on any way out from now on.
                *guard(&KEPT_EDITS) = app.kept_paths();
                if let Err(why) = features_edit(terminal, app, &file, line) {
                    app.say(why);
                }
                *guard(&KEPT_EDITS) = app.kept_paths();
                mouse_on = None;
            }
        }
        // The mouse turned on or off (Help): the terminal follows, under the
        // guard — nothing is enabled once the cockpit is dying.
        if mouse_on != Some(app.mouse) {
            let on = app.mouse;
            let set = GUARD.enable(|| {
                let mut out = std::io::stdout();
                if on {
                    out.execute(EnableMouse).map(|_| ())
                } else {
                    out.execute(DisableMouseCapture).map(|_| ())
                }
            });
            match set {
                Some(set) => set?,
                None => park(),
            }
            mouse_on = Some(on);
        }
        *guard(&KEPT_EDITS) = app.kept_paths();
    }
    *guard(&KEPT_EDITS) = app.kept_paths();
    Ok(())
}

/// A ledger made elsewhere is asked about before the terminal is taken
/// (docs/PROJECT-MAP-DESIGN.md §3.7): the same question as the CLI's
/// `--adopt`; away from a terminal it is refused in the cockpit's own
/// words. `Some(code)` when the cockpit stops here.
fn adoption_gate(target: &Path, tool: Option<&str>) -> Option<ExitCode> {
    use std::io::IsTerminal;
    let e = harness_core::adopt::check(target).err()?;
    let harness_core::Error::NotAdopted {
        root,
        units,
        verified,
    } = &e
    else {
        match e {
            // The sentence names the folder itself.
            harness_core::Error::ForeignMigration { .. } => eprintln!("harness-tui: {e}"),
            _ => eprintln!("harness-tui: {} is unreadable: {e}", target.display()),
        }
        return Some(ExitCode::from(1));
    };
    if !std::io::stdin().is_terminal() {
        eprintln!(
            "harness-tui: {}",
            e.words_for(harness_core::adopt::Way::Cockpit)
        );
        return Some(ExitCode::from(1));
    }
    let asked = harness_tui::adoption::ask(
        target,
        tool,
        &harness_core::adopt::made_elsewhere(root, *units, *verified),
        &mut std::io::stdin().lock(),
        &mut std::io::stderr(),
    );
    match asked {
        Ok(true) => None,
        Ok(false) => Some(ExitCode::from(1)),
        Err(why) => {
            eprintln!("harness-tui: {why}");
            Some(ExitCode::from(1))
        }
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(why) if why.is_empty() => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("harness-tui: {why}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // The colours: --theme, else RUHARNESS_THEME, else cockpit.toml's
    // theme, else mono under NO_COLOR, else dark or light from the
    // terminal's answer to the background query (asked only then: raw mode
    // on for 150 ms, before the event reader exists; §9.7), else
    // COLORFGBG's background, else the terminal's own; then the file's
    // per-role colours. What the file gets wrong is said, by name, and the
    // default used.
    let env = |k: &str| std::env::var(k).ok();
    let settings = harness_tui::theme::config_path(env)
        .map(|p| harness_tui::theme::read_settings(&p))
        .unwrap_or_default();
    for why in &settings.refused {
        eprintln!("harness-tui: {why}");
    }
    let chosen =
        match harness_tui::theme::Theme::choose(args.theme.as_deref(), settings.theme, env, || {
            harness_tui::background::query(harness_tui::background::TIMEOUT)
        }) {
            Ok(chosen) => chosen,
            Err(why) => {
                eprintln!("harness-tui: {why}");
                return ExitCode::from(2);
            }
        };
    let palette = settings.apply(chosen.theme);
    // Every hint the cockpit shows carries `--target` when the person
    // started it on another folder.
    harness_core::runtime_view::set_hint_target(&args.target);
    let target = match args.target.canonicalize() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("harness-tui: --target {}: {e}", args.target.display());
            return ExitCode::from(2);
        }
    };
    // A project with no root harness.toml and no --tool — no tool yet, a
    // map to act on, or several tools — opens on the Project view: the map's
    // programs as rows, Map, Ask and Accept in their menus, each the
    // cockpit's own dialog over the `harness project` command, and each
    // accepted tool a row that opens it (docs/PROJECT-MAP-DESIGN.md §3.7).
    // In a terminal only: away from one the folder is refused below in the
    // command line's words, as before.
    let project_view = harness_tui::project::applies(&target, args.tool.as_deref()) && {
        use std::io::IsTerminal;
        std::io::stdin().is_terminal()
    };
    // The target otherwise: `--tool`, else the root's harness.toml, else the
    // project's only mapped tool.
    let tool = if project_view {
        None
    } else {
        match harness_tui::chooser::choose(&target, args.tool.as_deref()) {
            Ok(tool) => tool,
            // Not a usage error (the id was checked with the arguments): the
            // folder names no target to open — exit 1, as the command line.
            Err(why) => {
                eprintln!("harness-tui: {why}");
                return ExitCode::from(1);
            }
        }
    };
    // A ledger made elsewhere is asked about first, before the terminal is
    // taken (docs/PROJECT-MAP-DESIGN.md §3.7).
    if let Some(code) = adoption_gate(&target, tool.as_deref()) {
        return code;
    }
    // The first read runs here, before the terminal is taken: a target the
    // preflight refuses is refused in words. The Project view reads only
    // its map.
    let snapshot = if project_view {
        load::Read::empty(&target)
    } else {
        match load::read_tool(&target, tool.as_deref()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("harness-tui: {} is unreadable: {e}", target.display());
                return ExitCode::from(1);
            }
        }
    };
    // Every background re-read opens the same tool as the first read.
    let mut loader = match Loader::for_tool(tool.clone()) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("harness-tui: the loader thread: {e}");
            return ExitCode::from(1);
        }
    };
    let harness = match resolve_harness(args.harness) {
        Ok(h) => h,
        Err(why) => {
            eprintln!("harness-tui: {why}");
            return ExitCode::from(2);
        }
    };
    let slot = ChildSlot::default();
    if let Err(e) = install_signal_path(slot.clone()) {
        eprintln!("harness-tui: signals: {e}");
        return ExitCode::from(1);
    }
    let config = Config {
        target,
        harness: harness.clone(),
        allow_unsandboxed: args.allow_unsandboxed,
        layout: args.layout,
        providers: args.providers,
        tool,
    };
    let mut app = if project_view {
        App::new_project(config)
    } else {
        let mut app = App::new(config, snapshot);
        // A project's tool keeps a row back to the Project view.
        if harness_tui::project::is_project(&app.config.target) {
            app.join_project();
        }
        app
    };
    if harness.is_none() {
        app.say("no `harness` binary found (PATH, or --harness <path>): read-only, acts disabled");
    }
    app.mouse = args.mouse;
    app.palette = palette;
    app.theme_chosen = chosen;
    app.files_width = settings.files_width;
    // The start screen first, unless --steps or the settings file says
    // every step (harness_tui::app::start_view).
    app.start.motion = !args.no_motion && settings.motion != Some(false);
    if !args.steps && settings.open_steps != Some(true) {
        app.start_open(Instant::now());
    }
    for why in &settings.refused {
        app.say(why);
    }
    app.set_chat(args.chat);
    if args.chat {
        // Kept: Check again looks for the binaries again (a `claude`
        // installed while the cockpit runs).
        let resolver = chat::Resolver {
            runtime: args.chat_runtime.clone(),
            mcp: args.harness_mcp.clone(),
            exe: std::env::current_exe().ok(),
            path: std::env::var_os("PATH"),
        };
        let bins = resolver.resolve();
        let vars: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().collect();
        app.chat = chat::Chat::new(
            bins,
            &vars,
            args.chat_model.clone(),
            app.config.target.clone(),
            chats(),
        );
        app.chat.tool = app.config.tool.clone();
        app.chat.resolver = Some(resolver);
    }
    // Under the guard: a signal during the setup restores after it.
    let Some(terminal) = GUARD.enable(|| {
        let terminal = ratatui::init();
        let _ = std::io::stdout().execute(EnableBracketedPaste);
        terminal
    }) else {
        park();
    };
    // Never dropped: ratatui's drop shows the cursor with an unbounded write
    // (a stalled terminal would hang the exit, or a panic's unwinding);
    // `restore_terminal` does it bounded (review N2-7).
    let mut terminal = std::mem::ManuallyDrop::new(terminal);
    // Our own hook, not ratatui's: its restore is an unbounded write to the
    // terminal (review NEW-12). Ours restores through the guard — without
    // its mutex on the main thread, which may hold it (a panic inside an
    // enable) — names the kept edits and prints the panic, every write
    // bounded. A helper thread's panic (the loader, a pipe reader, the
    // signal path) ends the process: the main thread parks once the guard is
    // dying — the running command is interrupted first, and the guard waits
    // for a frame in flight (PROC-3; harness-mcp does the same).
    let _ratatui_hook = std::panic::take_hook();
    let hook_slot = slot.clone();
    std::panic::set_hook(Box::new(move |info| {
        let helper = std::thread::current().name() != Some("main");
        // The chat's groups: TERM now, KILL 300 ms later — never blocking on
        // a lock the panicking thread may hold (§1.4).
        let procs = chats();
        chat::runtime::try_term_all(&procs);
        let termed = Instant::now();
        if helper {
            let _ = spawn::try_interrupt(&hook_slot);
            GUARD.restore_for_death(restore_terminal, ENABLE_WAIT);
        } else {
            GUARD.restore_on_panic(restore_terminal);
        }
        if let Some(left) =
            (termed + chat::runtime::BOUNDED_KILL_AFTER).checked_duration_since(Instant::now())
        {
            std::thread::sleep(left);
        }
        chat::runtime::try_kill_all(&procs);
        announce_kept_edits();
        say(format!("harness-tui: {info}"));
        if helper {
            std::process::exit(101);
        }
    }));
    let result = run(&mut terminal, &mut app, &slot, &mut loader);
    // The loop's error: the chat ends too (quit already began its end).
    if result.is_err() {
        end_chat_for_quit(&mut app);
    }
    // Anything of the mouse's still on its way after the click that quit
    // (or one just before a key did) is read here, not by the shell; a quit
    // from the keyboard with the mouse idle drains nothing (review N-C3-5).
    if app.mouse_busy(Instant::now()) {
        quiet_mouse();
    }
    restore_terminal();
    finish_chats(&mut app);
    announce_kept_edits();
    if app.running && app.run.as_ref().is_some_and(|r| r.act == Act::HandEdit) {
        say(format!(
            "harness-tui: the hand-edit override is still running and may yet record the latest \
             of these (`{}` shows it)",
            app.snapshot.hint("state status")
        ));
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(format!("harness-tui: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    /// The kept-edit mirror is process-wide: its tests run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// With the loader itself: a run that waits for a project that cannot be
    /// read, each read longer than the two seconds after which the next is
    /// asked for. One read is made at a time; Esc then stops the run with the
    /// end of the one on its way, whatever the person asked for after it, and
    /// that is read afterwards.
    #[test]
    fn a_waiting_run_reads_one_at_a_time_and_esc_ends_it_with_that_read() {
        use harness_tui::app::recheck_run::RecheckRun;
        use std::sync::mpsc;
        let case = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib")
            .canonicalize()
            .unwrap();
        harness_core::adopt::testing::adopt(&case);
        let mut app = App::new(
            Config {
                target: case.clone(),
                tool: None,
                harness: None,
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            load::read(&case).unwrap(),
        );
        // Each read says that it began, and fails when it is let go.
        let (began, begins) = mpsc::channel();
        let (let_go, go) = mpsc::channel::<()>();
        let mut loader = Loader::spawn(move |_: &Path| {
            let _ = began.send(());
            let _ = go.recv();
            Err("parse error".to_string())
        })
        .unwrap();
        let mut whys = Vec::new();
        const LONG: Duration = Duration::from_secs(10);
        let lands = |app: &mut App, loader: &mut Loader, whys: &mut Vec<_>| {
            let_go.send(()).unwrap();
            let end = Instant::now() + LONG;
            while !pump_loads(app, loader, whys) {
                assert!(Instant::now() < end, "the read never landed");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let pieces = vec![("u-lib".to_string(), "d".to_string())];
        app.recheck_run = Some(RecheckRun::new(pieces, Instant::now()));
        app.request_load(LoadWhy::Tick);
        pump_loads(&mut app, &mut loader, &mut whys);
        begins.recv_timeout(LONG).unwrap();
        lands(&mut app, &mut loader, &mut whys);
        assert!(app.unread().is_some() && !app.loading);

        // Four ticks while the next read is on its way: that one only.
        for _ in 0..4 {
            app.tick();
            assert!(!pump_loads(&mut app, &mut loader, &mut whys));
            assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
        }
        begins.recv_timeout(LONG).unwrap();
        assert_eq!(whys.len(), 1);
        // Esc, and an impatient g.
        app.recheck_run.as_mut().unwrap().esc = true;
        app.request_load(LoadWhy::Key);
        app.tick();
        assert!(!pump_loads(&mut app, &mut loader, &mut whys));
        assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
        assert!(app.recheck_run.is_some());
        lands(&mut app, &mut loader, &mut whys);
        assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
        assert!(app.recheck_run.is_none(), "it stopped with that read");
        // The person's read is made now.
        assert!(!pump_loads(&mut app, &mut loader, &mut whys));
        begins.recv_timeout(LONG).unwrap();
        lands(&mut app, &mut loader, &mut whys);
        assert!(!app.loading && app.load_request.is_none());
    }

    /// Review PROC-2: a restore or an announcement that blocks (a terminal
    /// that stopped reading) holds up the caller at most its budget.
    #[test]
    fn a_blocked_write_never_holds_up_dying() {
        // The caller runs on a thread of its own, so a regression fails the
        // test in 2 s instead of hanging it.
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (_keep, blocked) = std::sync::mpsc::channel::<()>();
            bounded(Duration::from_millis(100), move || {
                let _ = blocked.recv();
            });
            let _ = done.send(());
        });
        assert!(
            finished.recv_timeout(Duration::from_secs(2)).is_ok(),
            "a blocked write held the caller up"
        );
    }

    /// Review PROC-4: an edit the editor left unchanged (nothing to keep)
    /// leaves the kept list it joined when the editor started.
    #[test]
    fn an_unchanged_edit_leaves_the_kept_list() {
        let _serial = guard(&SERIAL);
        let base =
            std::env::temp_dir().join(format!("harness-tui-unchanged-{}", std::process::id()));
        harness_core::test_folders::register(&base);
        let _ = std::fs::remove_dir_all(&base);
        let crate_dir = base.join("crate");
        std::fs::create_dir_all(crate_dir.join("src")).unwrap();
        for f in handedit::EDIT_FILES {
            std::fs::write(crate_dir.join(f), "pub fn f() {}\n").unwrap();
        }
        let session = handedit::prepare(&crate_dir, &base).unwrap();
        let edit = session.tmp.join("edit");
        guard(&KEPT_EDITS).push(edit.clone());
        let case = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib")
            .canonicalize()
            .unwrap();
        harness_core::adopt::testing::adopt(&case);
        let mut app = App::new(
            Config {
                target: case.clone(),
                tool: None,
                harness: None,
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            load::read(&case).unwrap(),
        );
        let mut named_at_resume = None;
        let result = finish_edit(
            &mut app,
            "u-lib",
            &session,
            Ok(ExitStatus::from_raw(0)),
            None,
            || {
                named_at_resume = Some(guard(&KEPT_EDITS).contains(&edit));
                Ok(())
            },
        );
        assert!(result.is_err(), "no change, nothing to record");
        // Gone before resume: a signal then never names a removed edit.
        assert_eq!(named_at_resume, Some(false));
        assert!(!guard(&KEPT_EDITS).contains(&edit));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// SAFE-10, CHK-5: a changed hand edit is on the kept list the signal
    /// path prints BEFORE `resume` runs — a signal that lands during
    /// `resume` names it.
    #[test]
    fn a_changed_edit_is_kept_before_the_terminal_is_taken_back() {
        let _serial = guard(&SERIAL);
        let base = std::env::temp_dir().join(format!("harness-tui-finish-{}", std::process::id()));
        harness_core::test_folders::register(&base);
        let _ = std::fs::remove_dir_all(&base);
        let crate_dir = base.join("crate");
        std::fs::create_dir_all(crate_dir.join("src")).unwrap();
        for f in handedit::EDIT_FILES {
            std::fs::write(crate_dir.join(f), "pub fn f() {}\n").unwrap();
        }
        let session = handedit::prepare(&crate_dir, &base).unwrap();
        std::fs::write(&session.files[0], "pub fn f() { /* edited */ }\n").unwrap();
        let case = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib")
            .canonicalize()
            .unwrap();
        harness_core::adopt::testing::adopt(&case);
        let mut app = App::new(
            Config {
                target: case.clone(),
                tool: None,
                harness: None,
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            load::read(&case).unwrap(),
        );
        let edit = session.tmp.join("edit");
        let mut kept_at_resume = None;
        let result = finish_edit(
            &mut app,
            "u-lib",
            &session,
            Ok(ExitStatus::from_raw(0)),
            None,
            || {
                kept_at_resume = Some(guard(&KEPT_EDITS).contains(&edit));
                Ok(())
            },
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            kept_at_resume,
            Some(true),
            "the edit was not kept before resume"
        );
        assert!(guard(&KEPT_EDITS).contains(&edit));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A test's input queue: the events still waiting, and how many the
    /// drain took.
    struct Fake {
        events: std::collections::VecDeque<TermEvent>,
        taken: usize,
    }

    impl Fake {
        fn of(events: Vec<TermEvent>) -> Fake {
            Fake {
                events: events.into(),
                taken: 0,
            }
        }
    }

    impl InputSource for Fake {
        fn waiting(&mut self) -> std::io::Result<bool> {
            Ok(!self.events.is_empty())
        }

        fn read(&mut self) -> std::io::Result<TermEvent> {
            self.taken += 1;
            Ok(self.events.pop_front().expect("an event is waiting"))
        }
    }

    /// The tractor case's cockpit, drawn once at 120x16, and the middle of
    /// its Files pane.
    fn drawn_app() -> (App, (u16, u16)) {
        let case = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib")
            .canonicalize()
            .unwrap();
        harness_core::adopt::testing::adopt(&case);
        let mut app = App::new(
            Config {
                target: case.clone(),
                tool: None,
                harness: None,
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            load::read(&case).unwrap(),
        );
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 16)).unwrap();
        terminal.draw(|f| view::draw(f, &mut app)).unwrap();
        let files = harness_tui::app::Hit::Pane(harness_tui::app::Focus::Files);
        let (r, _) = app
            .hits
            .iter()
            .rev()
            .find(|(_, h)| *h == files)
            .expect("the Files pane is drawn");
        let spot = (r.x + r.width / 2, r.y);
        (app, spot)
    }

    fn wheel(at: (u16, u16)) -> TermEvent {
        TermEvent::Mouse(event::MouseEvent {
            kind: event::MouseEventKind::ScrollDown,
            column: at.0,
            row: at.1,
            modifiers: event::KeyModifiers::NONE,
        })
    }

    fn quit_key() -> TermEvent {
        TermEvent::Key(event::KeyEvent::from(event::KeyCode::Char('q')))
    }

    /// A wheel burst is applied before the next frame, at most
    /// [`DRAIN_CAP`] notches of it: the rest waits for the next frame.
    #[test]
    fn a_wheel_burst_is_applied_in_one_frame_up_to_the_cap() {
        let (mut app, files) = drawn_app();
        let mut source = Fake::of((0..300).map(|_| wheel(files)).collect());
        let queue = harness_tui::app::QueueClock::new(Instant::now());
        let command = drain_input(&mut app, &queue, &mut source).unwrap();
        assert_eq!(command, Command::None);
        assert_eq!(source.taken, DRAIN_CAP);
        assert_eq!(source.events.len(), 300 - DRAIN_CAP);
        assert!(app.input_pending, "the rest of the burst still waits");
    }

    /// The first event that asks for a command ends the drain: the events
    /// after a quit are never read.
    #[test]
    fn a_command_in_a_burst_stops_the_drain() {
        let (mut app, files) = drawn_app();
        let mut events: Vec<TermEvent> = (0..4).map(|_| wheel(files)).collect();
        events.push(quit_key());
        events.extend((0..10).map(|_| wheel(files)));
        let mut source = Fake::of(events);
        let queue = harness_tui::app::QueueClock::new(Instant::now());
        let command = drain_input(&mut app, &queue, &mut source).unwrap();
        assert_eq!(command, Command::Quit);
        assert_eq!(source.taken, 5);
        assert_eq!(source.events.len(), 10);
    }

    /// One event with nothing behind it is read and applied alone, as
    /// before the drain.
    #[test]
    fn a_lone_event_is_applied_alone() {
        let (mut app, files) = drawn_app();
        let mut source = Fake::of(vec![wheel(files)]);
        let queue = harness_tui::app::QueueClock::new(Instant::now());
        let command = drain_input(&mut app, &queue, &mut source).unwrap();
        assert_eq!(command, Command::None);
        assert_eq!(source.taken, 1);
        assert!(!app.input_pending);
    }
}
