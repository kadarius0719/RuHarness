//! Small dialogs of one typed line each, for the questions a newcomer
//! meets on a project the harness has never seen. **How is this project
//! built?** asks for the compiler flags of its build, if any: the project
//! is mapped under them at once. Enter runs, Esc leaves; a flag the rules
//! refuse is said under the line, which stays as typed. The screen names
//! neither the command nor a file of ours.

use super::{notice, Act, App, Command, Mode, Pending};
use crate::project;
use harness_oracle::projectmap::{accept, config};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::ffi::OsString;
use std::time::Instant;

/// The build dialog's title.
pub const BUILD_TITLE: &str = "How is this project built?";

/// The build step's words in the Next line and the menus, while the
/// dialog is the way (no statement written yet, no draft kept).
pub const BUILD_STEP: &str = "Say how the project is built";

/// The build dialog's question, under its title.
pub const BUILD_ASK: &str = "If your build passes settings to the compiler, such as -DNAME or \
                             -Iinclude, type them here. If it does not, leave this empty.";

/// The longest line the field takes.
pub const MAX_INPUT: usize = 512;

/// Which question the dialog asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// How the project is built.
    Build,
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
