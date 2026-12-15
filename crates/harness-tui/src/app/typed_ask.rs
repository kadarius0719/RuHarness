//! Small dialogs of one typed line each, for the questions a newcomer
//! meets on a project the harness has never seen. **How is this project
//! built?** asks for the compiler flags of its build, if any: the project
//! is mapped under them at once. **How is <program> run?** asks for the
//! flags an accepted program takes before its input file, when its accept
//! left the whole-program check off: it is accepted again with them. Enter
//! runs, Esc leaves; a flag the rules refuse is said under the line, which
//! stays as typed. The screen names neither the command nor a file of
//! ours.

use super::{notice, Act, App, Command, Mode, Pending};
use crate::project;
use harness_oracle::projectmap::{accept, config};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::ffi::OsString;
use std::path::Path;
use std::time::Instant;

/// The build dialog's title.
pub const BUILD_TITLE: &str = "How is this project built?";

/// The build step's words in the Next line and the menus, while the
/// dialog is the way (no statement written yet, no draft kept).
pub const BUILD_STEP: &str = "Say how the project is built";

/// The build dialog's question, under its title.
pub const BUILD_ASK: &str = "If your build passes settings to the compiler, such as -DNAME or \
                             -Iinclude, type them here. If it does not, leave this empty.";

/// The run dialog's question, under what the trial saw.
pub const RUN_ASK: &str = "Type the flags it takes before its input file, such as -d or -c -9. \
                           Leave this empty if it takes only the input file.";

/// The longest line the field takes.
pub const MAX_INPUT: usize = 512;

/// Which question the dialog asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// How the project is built.
    Build,
    /// How the accepted program `id` is run.
    RunWith(String),
}

/// What an accept's trial of the program showed, as this session read it
/// from the accept's own lines (the trial is not kept on disk).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Run on the sample files with `flags` ("no flags", "-9"): what the
    /// program did, in the accept's words ("printed nothing …").
    Ran {
        /// The flags it was run with, in words.
        flags: String,
        /// What it did.
        evidence: String,
    },
    /// It could not be run with `flags`: why.
    CouldNotTry {
        /// The flags, in words.
        flags: String,
        /// Why.
        why: String,
    },
    /// Not tried: there is no sandbox here.
    NoSandbox,
}

impl Seen {
    /// The dialog's line on what the trial saw.
    pub fn line(&self) -> String {
        match self {
            Seen::Ran { flags, evidence } => format!(
                "Tried on the sample files with {flags}, the program {evidence}, so its \
                 whole-program check is off."
            ),
            Seen::CouldNotTry { flags, why } => format!(
                "It could not be tried with {flags} ({why}), so its whole-program check is off."
            ),
            Seen::NoSandbox => "It was not tried: there is no sandbox here to run it in safely, \
                                so its whole-program check is off."
                .into(),
        }
    }

    /// A short clause on why the check stayed off, for the ending line.
    pub fn short(&self) -> &'static str {
        match self {
            Seen::Ran { evidence, .. } if evidence.contains("printed nothing") => {
                "it printed nothing on the samples"
            }
            Seen::Ran { .. } => "it did not end well on the samples",
            Seen::CouldNotTry { .. } => "it could not be tried",
            Seen::NoSandbox => "it was not tried here (no sandbox)",
        }
    }
}

/// What the cockpit knows of an accept it ran in this session: its argv
/// (the picks and run name it was given) and what its trial showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptSeen {
    /// The accept's argv, as spawned.
    pub argv: Vec<OsString>,
    /// What its trial showed, when its lines said.
    pub seen: Option<Seen>,
}

/// How an accepted tool's program is run now, read from its
/// configuration: the whole-program check's flags (`None`: the check is
/// off), its run name and the person's picks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRun {
    /// The flags the whole-program check runs it with; `None` when off.
    pub flags: Option<Vec<String>>,
    /// Its run name.
    pub run_name: String,
    /// The picks between duplicate definers, as accepted.
    pub picks: Vec<harness_core::config::Pick>,
}

impl ToolRun {
    /// Read tool `id`'s configuration under `root`; `None` when it cannot
    /// be read.
    pub fn read(root: &Path, id: &str) -> Option<ToolRun> {
        let path = harness_core::config::tool_dir(root, id).join(harness_core::config::CONFIG_FILE);
        let c = harness_core::config::TargetConfig::load_file(&path, root).ok()?;
        let flags = c.oracle.get("whole_program").map(|w| {
            w.get("args")
                .and_then(toml::Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(toml::Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        });
        let picks = match c.target.form {
            harness_core::config::Form::FileList(f) => f.picks,
            harness_core::config::Form::Folder(_) => Vec::new(),
        };
        Some(ToolRun {
            flags,
            run_name: c.target.name,
            picks,
        })
    }
}

/// `flags` in words: "its input file alone", else "<flags> before its
/// input file".
pub fn run_words(flags: &[String]) -> String {
    if flags.is_empty() {
        "its input file alone".into()
    } else {
        format!(
            "{} before its input file",
            harness_core::text::safe_line(&flags.join(" "))
        )
    }
}

pub use crate::model::run_step;

/// What the trial of program `id` showed, from the lines `harness project
/// accept` printed (its trial line, the one line that names how the
/// program was run); `None` when no such line is there.
pub fn seen_in(lines: &[String], id: &str) -> Option<Seen> {
    let head = format!("project accept {id}: ");
    // The tail the accept adds after what it saw.
    let tail = |text: &str| {
        [", so the whole-program check", ": the whole-program check"]
            .iter()
            .filter_map(|m| text.find(m))
            .min()
    };
    lines.iter().rev().find_map(|line| {
        let rest = line.strip_prefix(&head)?;
        if let Some(run) = rest.strip_prefix("run on ") {
            let (_, after) = run.split_once(" with ")?;
            let (flags, said) = after.split_once(", the program ")?;
            // Past what the program itself said (`(it said: "…")`, its
            // own words, which could hold the same).
            let from = said.rfind("\")").map_or(0, |i| i + 2);
            let end = tail(&said[from..])?;
            return Some(Seen::Ran {
                flags: flags.to_string(),
                evidence: said[..from + end].to_string(),
            });
        }
        if let Some(rest) = rest.strip_prefix("the program could not be tried with ") {
            let (flags, after) = rest.split_once(" (")?;
            let why = after[..tail(after)?].strip_suffix(')')?;
            return Some(Seen::CouldNotTry {
                flags: flags.to_string(),
                why: why.to_string(),
            });
        }
        rest.starts_with("the program was not tried, since there is no sandbox here")
            .then_some(Seen::NoSandbox)
    })
}

/// The run dialog's refusal of `input`, in screen words, by the
/// whole-program check's own rule ([`accept::run_with_flags`]): `None`
/// when the flags are taken.
fn run_with_problem(input: &str) -> Option<String> {
    accept::run_with_flags(input).err()?;
    let words = accept::flag_words(input);
    if let Some(bad) = words.iter().find(|w| accept::run_with_flags(w).is_err()) {
        return Some(format!(
            "`{}` is not a flag; type only flags, such as -d or --quiet: the input file is added \
             after them",
            harness_core::text::safe_line(bad)
        ));
    }
    Some("at most four flags; the input file is added after them".into())
}

/// `argv` without its `--run-with` (either spelling).
fn without_run_with(argv: &[OsString]) -> Vec<OsString> {
    let mut out = Vec::with_capacity(argv.len());
    let mut skip = false;
    for a in argv {
        if skip {
            skip = false;
            continue;
        }
        let s = a.to_string_lossy();
        if s == "--run-with" {
            skip = true;
            continue;
        }
        if s.starts_with("--run-with=") {
            continue;
        }
        out.push(a.clone());
    }
    out
}

/// The open dialog: its question, the line typed so far, why the last
/// Enter did not run, and when it opened (an Enter typed ahead of it is
/// not taken).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// The question.
    pub asked: Asked,
    /// The line so far.
    pub input: String,
    /// Why the last Enter did not run, in the dialog's words.
    pub problem: Option<String>,
    /// When it opened.
    pub opened: Instant,
}

/// The words a dialog draws: its title, its lines above the field, what
/// goes under the field (the hint, or the refusal), and its keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedText {
    /// The title.
    pub title: String,
    /// The lines above the field.
    pub lines: Vec<String>,
    /// The line under the field when nothing was refused.
    pub hint: String,
    /// The keys, as the bottom row says them.
    pub keys: String,
}

impl App {
    /// The build dialog is the build step: no statement written yet and no
    /// draft kept (the editor continues a draft, and changes a statement
    /// that exists — the dialog only writes a new one).
    pub fn build_dialog_wanted(&self) -> bool {
        let kind = super::features_edit::DraftKind::BuildConfig;
        self.draft(kind).is_none()
            && std::fs::symlink_metadata(self.config.target.join(config::CONFIG_FILE)).is_err()
    }

    /// The build step as the Next line and a card's way out say it, with
    /// what follows: the dialog maps itself; the editor is followed by Map
    /// the project again.
    pub fn build_step(&self) -> String {
        if self.build_dialog_wanted() {
            BUILD_STEP.into()
        } else {
            format!("{}, then Map the project again", self.build_config_label())
        }
    }

    /// The build step chosen: the dialog, or the editor on a statement
    /// that exists (or the draft kept).
    pub(super) fn open_build_step(&mut self) -> Command {
        if !self.build_dialog_wanted() {
            return self.start_edit(super::features_edit::DraftKind::BuildConfig);
        }
        if self.running {
            self.notice = notice(format!(
                "{BUILD_STEP}: a command is running (one at a time)"
            ));
            return Command::None;
        }
        self.open_typed(Asked::Build);
        Command::None
    }

    /// The run dialog of accepted program `id`.
    pub(super) fn open_run_with(&mut self, id: &str) -> Command {
        if self.running {
            self.notice = notice(format!(
                "{}: a command is running (one at a time)",
                run_step(id)
            ));
            return Command::None;
        }
        // Seen once: the Next step after the set-up moves on.
        self.ask_run = None;
        self.open_typed(Asked::RunWith(id.to_string()));
        Command::None
    }

    /// How tool `id`'s program is run now, as last read.
    pub fn tool_run(&self, id: &str) -> Option<ToolRun> {
        match self.project.as_ref().and_then(|p| p.runs.get(id)) {
            Some(r) => Some(r.clone()),
            None => ToolRun::read(&self.config.target, id),
        }
    }

    /// Accepted program `id` has its whole-program check off: a program of
    /// the map (not a library) whose configuration has no such check.
    pub fn run_with_off(&self, id: &str) -> bool {
        let program = self.project_offered(id).is_none_or(|o| o.kind == "main");
        program && self.tool_run(id).is_some_and(|r| r.flags.is_none())
    }

    /// The open tool, when it is one the project map made and its
    /// program's whole-program check is off: the run dialog is its way
    /// out.
    pub fn open_tool_run_off(&self) -> Option<String> {
        self.mapped_tool()
            .filter(|id| self.tool_run(id).is_some_and(|r| r.flags.is_none()))
    }

    /// The open tool, when the project map made it (accepting it again is
    /// the way to change how its program is run).
    pub fn mapped_tool(&self) -> Option<String> {
        let id = self.config.tool.as_ref()?;
        (self.project.is_some()
            && self
                .config
                .target
                .join(harness_core::ledger::PROJECT_MAP_FILE)
                .is_file())
        .then(|| id.clone())
    }

    /// What this session saw of program `id`'s last trial.
    pub fn seen(&self, id: &str) -> Option<&Seen> {
        self.trials.get(id).and_then(|a| a.seen.as_ref())
    }

    pub(super) fn open_typed(&mut self, asked: Asked) {
        self.mode = Mode::Typed(Box::new(Typed {
            asked,
            input: String::new(),
            problem: None,
            opened: self.now,
        }));
    }

    /// The dialog's words.
    pub fn typed_text(&self, t: &Typed) -> TypedText {
        match &t.asked {
            Asked::Build => {
                let mut lines = vec![BUILD_ASK.to_string()];
                if let Some(line) = self.project_map().and_then(project::MapView::guess_line) {
                    lines.push(line);
                }
                TypedText {
                    title: BUILD_TITLE.into(),
                    lines,
                    hint: if t.input.trim().is_empty() {
                        "Enter maps the project with no settings. For a build that needs more, \
                         press e to write it in your editor."
                    } else {
                        "Enter maps the project with these settings."
                    }
                    .into(),
                    keys: "Enter map · e editor (line empty) · Esc not now".into(),
                }
            }
            Asked::RunWith(id) => {
                let first = match (self.tool_run(id).and_then(|r| r.flags), self.seen(id)) {
                    (Some(flags), _) => format!(
                        "Its whole-program check is on: it is run with {}.",
                        run_words(&flags)
                    ),
                    (None, Some(seen)) => seen.line(),
                    (None, None) => "Its whole-program check is off until you say how the \
                                     program is run."
                        .into(),
                };
                TypedText {
                    title: format!("How is {} run?", harness_core::text::safe_line(id)),
                    lines: vec![first, RUN_ASK.into()],
                    hint: "Enter accepts it again with these flags: it is tried on the sample \
                           files, and the whole-program check runs the C and the Rust this way."
                        .into(),
                    keys: "Enter try it · Esc not now".into(),
                }
            }
        }
    }

    /// A key in the dialog: Enter runs what is typed (after the dialog's
    /// quiet time, so a key typed ahead never runs it), `e` on an empty
    /// build line opens the editor, Esc or Ctrl-C leaves; Backspace and
    /// plain characters edit.
    pub(super) fn on_typed_key(&mut self, key: KeyEvent, mut t: Typed, now: Instant) -> Command {
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc => self.notice = notice("not now: nothing changed"),
            _ if ctrl_c => self.notice = notice("not now: nothing changed"),
            KeyCode::Enter
                if now.saturating_duration_since(t.opened) < crate::dialog::ARM_QUIET =>
            {
                self.mode = Mode::Typed(Box::new(t));
            }
            KeyCode::Enter => {
                let pending = match &t.asked {
                    Asked::Build => self.build_pending(&t.input),
                    Asked::RunWith(id) => self.run_with_pending(id, &t.input),
                };
                match pending.and_then(|p| self.confirm_gate(&p).map(|()| p)) {
                    Ok(p) => return Command::Spawn(p),
                    Err(why) => {
                        t.problem = Some(why);
                        self.mode = Mode::Typed(Box::new(t));
                    }
                }
            }
            KeyCode::Char('e') if plain && t.asked == Asked::Build && t.input.is_empty() => {
                return self.start_edit(super::features_edit::DraftKind::BuildConfig);
            }
            KeyCode::Backspace => {
                t.input.pop();
                t.problem = None;
                self.mode = Mode::Typed(Box::new(t));
            }
            KeyCode::Char(c) if plain && !c.is_control() => {
                if t.input.len() + c.len_utf8() <= MAX_INPUT {
                    t.input.push(c);
                }
                t.problem = None;
                self.mode = Mode::Typed(Box::new(t));
            }
            _ => self.mode = Mode::Typed(Box::new(t)),
        }
        Command::None
    }

    /// The map with the build statement: `project map --target <root>
    /// --flags <words>`, the words checked by the configuration's own rules
    /// first (its refusal kept in its own words).
    pub(super) fn build_pending(&self, input: &str) -> Result<Pending, String> {
        let words = accept::flag_words(input);
        config::check_flags(&self.config.target, &words)?;
        let mut argv = project::argv(
            project::Act::Map,
            &self.config.target,
            self.project_map(),
            "",
            &[],
            None,
        );
        argv.extend(["--flags".to_string(), words.join(" ")]);
        self.project_pending(Act::ProjectMap, "Map the project".into(), None, argv)
    }

    /// Accept `id` again with `--run-with=<words>`: as the accept this
    /// session ran (its picks and run name: `project accept`'s own "accept
    /// it again"), else with the picks and run name its configuration
    /// records.
    pub(super) fn run_with_pending(&self, id: &str, input: &str) -> Result<Pending, String> {
        if let Some(why) = run_with_problem(input) {
            return Err(why);
        }
        let with = format!("--run-with={}", accept::flag_words(input).join(" "));
        let label = format!("Accept {id}");
        let unit = Some(id.to_string());
        if let Some(a) = self.trials.get(id) {
            let mut argv = without_run_with(&a.argv);
            argv.push(with.into());
            return Ok(Pending {
                argv,
                ..self.project_pending(Act::ProjectAccept, label, unit, Vec::new())?
            });
        }
        let run = self.tool_run(id);
        let keeps = self.keeps_of(id, run.as_ref());
        let mut words = project::argv(
            project::Act::Accept,
            &self.config.target,
            self.project_map(),
            id,
            &keeps,
            run.as_ref().map(|r| r.run_name.as_str()),
        );
        words.push(with);
        self.project_pending(Act::ProjectAccept, label, unit, words)
    }

    /// The `--keep set=path` of each pick the person made, by the map's
    /// set whose definers it names.
    fn keeps_of(&self, id: &str, run: Option<&ToolRun>) -> Vec<String> {
        let (Some(run), Some(o)) = (run, self.project_offered(id)) else {
            return Vec::new();
        };
        run.picks
            .iter()
            .filter(|p| p.by == "person")
            .filter_map(|p| {
                let mut theirs = p.definers.clone();
                theirs.sort();
                o.held.iter().find_map(|h| {
                    let mut paths: Vec<String> =
                        h.definers.iter().map(|(_, path)| path.clone()).collect();
                    paths.sort();
                    (paths == theirs).then(|| format!("{}={}", h.set, p.keep))
                })
            })
            .collect()
    }

    /// The ending words of an accept of `id` that ended well: what its
    /// trial settled, read from its configuration as written and the
    /// trial's own line. `None` for a library.
    pub(super) fn accept_ending(&self, id: &str, seen: Option<&Seen>) -> Option<String> {
        if self.project_offered(id).is_some_and(|o| o.kind != "main") {
            return None;
        }
        let run = ToolRun::read(&self.config.target, id)?;
        Some(match (run.flags, seen) {
            (Some(flags), _) => format!(
                "its whole-program check is on, the program run with {}",
                run_words(&flags)
            ),
            (None, Some(seen)) => format!("its whole-program check is off: {}", seen.short()),
            (None, None) => "its whole-program check is off".into(),
        })
    }

    /// A project act's Pending: the harness, then `words`, as
    /// [`App::ask_project`] spawns them (no `--json`).
    pub(super) fn project_pending(
        &self,
        act: Act,
        label: String,
        unit: Option<String>,
        words: Vec<String>,
    ) -> Result<Pending, String> {
        let harness = self
            .config
            .harness
            .clone()
            .ok_or("no `harness` binary found (PATH, or --harness <path>): read-only")?;
        let mut argv = vec![harness.into_os_string()];
        argv.extend(words.into_iter().map(OsString::from));
        Ok(Pending {
            act,
            argv,
            label,
            unit,
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
            stdin: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|s| s.to_string()).collect()
    }

    /// The accept's trial line, each of its shapes (the words
    /// `harness project accept` prints today), read back.
    #[test]
    fn the_trial_is_read_from_the_accepts_own_line() {
        let ran = lines(&[
            "project accept t-cjson: keeping `a.c` over `b.c` for `f`",
            "project accept t-cjson: run on the three sample files with no flags, the program \
             printed nothing; it ended well on each, so the whole-program check is still off: \
             say how the program is run, for example harness project accept t-cjson --target \
             /p --run-with=-9",
            "project accept: wrote migration/tools/t-cjson/harness.toml (…)",
        ]);
        assert_eq!(
            seen_in(&ran, "t-cjson"),
            Some(Seen::Ran {
                flags: "no flags".into(),
                evidence: "printed nothing; it ended well on each".into()
            })
        );
        let bad = lines(&[
            "project accept t-lzg: run on the three sample files with -9, the program ended \
             with an error each time (it said: \"usage: the whole-program check\"): the \
             whole-program check is on with these flags. Note: with these flags the C program \
             does not end well on every sample.",
        ]);
        assert_eq!(
            seen_in(&bad, "t-lzg"),
            Some(Seen::Ran {
                flags: "-9".into(),
                evidence: "ended with an error each time (it said: \"usage: the whole-program \
                           check\")"
                    .into()
            })
        );
        let could_not = lines(&[
            "project accept t-x: the program could not be tried with no flags (the build \
             failed (cc exited 1)), so the whole-program check is still off: say how the \
             program is run, for example harness project accept t-x --target '/p (1)' \
             --run-with=-9",
        ]);
        assert_eq!(
            seen_in(&could_not, "t-x"),
            Some(Seen::CouldNotTry {
                flags: "no flags".into(),
                why: "the build failed (cc exited 1)".into()
            })
        );
        let no_sandbox = lines(&[
            "project accept t-x: the program was not tried, since there is no sandbox here and \
             the trial would run the project's code unconfined, so the whole-program check is \
             still off",
        ]);
        assert_eq!(seen_in(&no_sandbox, "t-x"), Some(Seen::NoSandbox));
        // Another program's line, or none: nothing seen.
        assert_eq!(seen_in(&ran, "t-other"), None);
        assert_eq!(seen_in(&[], "t-x"), None);
    }

    /// The run dialog refuses what the whole-program check refuses, in
    /// its own words, naming the word.
    #[test]
    fn the_run_flags_are_held_to_the_checks_rule() {
        assert_eq!(run_with_problem(""), None);
        assert_eq!(run_with_problem("-c -9"), None);
        assert_eq!(
            run_with_problem("-c input.txt").as_deref(),
            Some(
                "`input.txt` is not a flag; type only flags, such as -d or --quiet: the input \
                 file is added after them"
            )
        );
        assert_eq!(
            run_with_problem("-a -b -c -d -e").as_deref(),
            Some("at most four flags; the input file is added after them")
        );
    }

    #[test]
    fn a_run_with_is_taken_out_of_an_argv_either_way() {
        let argv: Vec<OsString> = [
            "h",
            "project",
            "accept",
            "t",
            "--run-with=-9",
            "--keep",
            "d1=a",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        assert_eq!(
            without_run_with(&argv),
            ["h", "project", "accept", "t", "--keep", "d1=a"]
                .iter()
                .map(OsString::from)
                .collect::<Vec<_>>()
        );
        let spaced: Vec<OsString> = ["h", "--run-with", "-9", "x"]
            .iter()
            .map(OsString::from)
            .collect();
        assert_eq!(
            without_run_with(&spaced),
            ["h", "x"].iter().map(OsString::from).collect::<Vec<_>>()
        );
    }
}
