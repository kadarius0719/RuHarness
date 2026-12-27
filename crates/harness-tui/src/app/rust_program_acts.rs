//! The finished program written to a folder from the cockpit (docs/
//! SCHEMAS.md "`harness export`"): the Program row's state, its card's
//! words, Write the Rust program to a folder behind its dialog (with two
//! typed fields, the folder and the name), the row's Next step and the
//! tool row's once the program is finished. The screen names the act,
//! never the command.

use super::{notice, Act, App, Command, Mode, Pending};
use crate::dialog::Choice;
use crate::files::UnitState;
use crate::menu::Action;
use crate::next::Advice;
use crate::rust_program::{self as rp, Row};
use harness_core::export as ex;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::{Path, PathBuf};

/// Which value the dialog's typed field changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The folder the program is written to.
    Folder,
    /// The program's name (its cargo package and binary).
    Name,
    /// The folder both programs are built into, for the person's own
    /// tests (Build both programs, [`crate::both_programs`]).
    BuildFolder,
}

impl Field {
    /// It holds a folder (the typed path's rules and limit).
    pub fn is_folder(self) -> bool {
        matches!(self, Field::Folder | Field::BuildFolder)
    }
}

/// The folder and the name the next write uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// The folder, absolute; `None` when none can be proposed.
    pub folder: Option<PathBuf>,
    /// The program's name; `None` when none can be proposed.
    pub name: Option<String>,
}

/// The dialog's second line, always.
pub const BUILT_FIRST: &str =
    "It is built and compared with the C program first; nothing in your project changes.";

/// The dialog's third line, when the folder holds an earlier write.
pub const REPLACED: &str = "The files written there last time are replaced.";

impl App {
    /// The person's home folder, for paths said with `~`.
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    /// `path` as the screen says it: under the home folder with `~`, cut
    /// in the middle to `width` characters.
    pub fn shown_path(&self, path: &Path, width: usize) -> String {
        let text = crate::display::line(&path.display().to_string());
        rp::cut_middle(&rp::tilde(&text, self.home()), width)
    }

    /// Why the program is not finished yet, in one sentence, or `None` when
    /// it is: every piece and the program's start accepted in Rust, none
    /// needing attention or a re-check.
    pub fn program_missing(&self) -> Option<String> {
        let states: Vec<(&str, &UnitState, bool)> = self
            .snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .filter(|(u, _)| u.is_piece())
            .map(|(u, i)| (u.unit.id.as_str(), &i.state, u.program_start().is_some()))
            .collect();
        if states.is_empty() {
            return Some("There is no plan yet.".into());
        }
        let Some((start, _, _)) = states.iter().find(|(_, _, s)| *s) else {
            return Some(
                "No piece holds the program's main, so it cannot be written as a program.".into(),
            );
        };
        let first = |f: &dyn Fn(&UnitState) -> bool| {
            states
                .iter()
                .find(|(_, s, _)| f(s))
                .map(|(id, _, _)| id.to_string())
        };
        if let Some(id) = first(&|s| matches!(s, UnitState::Attention(_) | UnitState::Failing)) {
            return Some(format!("{id} needs attention first."));
        }
        if let Some(id) = first(&|s| *s == UnitState::Busy(crate::files::Busy::Judging)) {
            return Some(format!("The answer to {id}'s question is being judged."));
        }
        if let Some(id) = first(&|s| matches!(s, UnitState::Busy(_))) {
            return Some(format!(
                "{id} is being written right now; wait a few seconds."
            ));
        }
        if let Some(id) = first(&|s| matches!(s, UnitState::Blocked)) {
            // Why, and what a person can do, when that is known: the card of
            // the piece says it whole.
            return Some(match self.snapshot.unit(&id) {
                Some(u) if u.report.stands_still.is_some() => format!(
                    "{id} is set aside and holds the program back; its card says what to do."
                ),
                _ => {
                    format!("{id} is set aside, so the program cannot be finished in this version.")
                }
            });
        }
        if let Some(id) = first(&|s| matches!(s, UnitState::NoTestPossible)) {
            return Some(format!(
                "{id} stays C for now, so the program cannot be finished in this version."
            ));
        }
        let to_go = states
            .iter()
            .filter(|(_, s, is_start)| !is_start && !s.in_rust())
            .count();
        if to_go > 0 {
            return Some(format!(
                "{} to go, then the program's start.",
                rp::pieces(to_go)
            ));
        }
        if !states.iter().all(|(_, s, _)| s.in_rust()) {
            return Some(format!("The program's start, {start}, is next."));
        }
        if let Some(id) = first(&|s| matches!(s, UnitState::RecheckDue(_))) {
            return Some(format!("{id} needs a re-check first."));
        }
        // Behind by the command's own rule (its features not checked on
        // the program as it stands): read only once everything is in Rust.
        if let Some(id) = self.behind_pieces().first() {
            return Some(format!("{id} needs a re-check first."));
        }
        if let Some(id) = self.behind_not_checkable().first() {
            return Some(format!(
                "{id} needs a re-check first, and waits for you before that: its card says why."
            ));
        }
        if !self.builds_with_cargo_alone() {
            return Some("Not every piece is in Rust yet.".into());
        }
        None
    }

    /// The Program row's state.
    pub fn rust_program_row(&self) -> Row {
        Row::of(
            self.program_missing().is_none(),
            &self.snapshot.rust_program,
        )
    }

    /// The tree's label: `Program — to write`.
    pub fn rust_program_label(&self) -> String {
        self.rust_program_row().label()
    }

    /// The name a first write proposes: the stem of the file holding
    /// `main`, else the project folder's name, when cargo takes it
    /// ([`ex::proposed_name`]).
    pub fn proposed_name(&self) -> Option<String> {
        let facts = self.snapshot.facts.as_ref()?;
        let start = self
            .snapshot
            .units
            .iter()
            .find(|u| u.program_start().is_some())?;
        let file = ex::main_file(facts, &start.unit)?;
        let root = self
            .snapshot
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.snapshot.root.clone());
        ex::proposed_name(&file, &root)
    }

    /// The defaults of a write: the last write's folder and name while
    /// that folder still holds the program; else the proposals.
    pub fn write_defaults(&self) -> Draft {
        match self.snapshot.rust_program.still_there() {
            Some(r) => Draft {
                folder: Some(PathBuf::from(&r.to)),
                name: Some(r.name.clone()),
            },
            None => Draft {
                folder: self.snapshot.rust_program.proposed_folder.clone(),
                name: self.proposed_name(),
            },
        }
    }

    /// The folder and name the dialog shows now: the ones typed, else the
    /// defaults.
    pub fn write_draft_now(&self) -> Draft {
        self.write_draft
            .clone()
            .unwrap_or_else(|| self.write_defaults())
    }

    /// Why the write cannot run now, with the way out; `None` when it can.
    pub fn write_not_yet(&self) -> Option<String> {
        self.program_missing().map(|why| {
            format!(
                "the program is not finished — {}",
                why.trim_end_matches('.')
                    .chars()
                    .enumerate()
                    .map(|(i, c)| if i == 0 { c.to_ascii_lowercase() } else { c })
                    .collect::<String>()
            )
        })
    }

    /// The write's argv: `export --to <folder> [--name <name>]` with the
    /// target (and tool), and the sandbox flag as every act passes it.
    pub(super) fn write_argv(&self) -> Result<Vec<std::ffi::OsString>, String> {
        if let Some(why) = self.write_not_yet() {
            return Err(why);
        }
        let draft = self.write_draft_now();
        let folder = draft
            .folder
            .ok_or("no folder can be proposed beside this project — choose one with f")?;
        let mut rest = vec!["export".into(), "--to".into(), folder.into_os_string()];
        if let Some(name) = draft.name {
            rest.push("--name".into());
            rest.push(name.into());
        }
        rest.push(self.target_arg());
        Ok(self.with_sandbox_flag(self.harness_argv(&rest)?))
    }

    /// The folder `p`'s argv writes to, and the name it gives.
    fn write_of(p: &Pending) -> (Option<PathBuf>, Option<String>) {
        let after = |flag: &str| {
            p.argv
                .iter()
                .position(|a| a == flag)
                .and_then(|i| p.argv.get(i + 1))
                .cloned()
        };
        (
            after("--to").map(PathBuf::from),
            after("--name").map(|n| n.to_string_lossy().into_owned()),
        )
    }

    /// What the checks of the whole program say today that a person should know
    /// before writing it by hand: the check on real inputs, unless it is up to
    /// date and its runs agree, in the words of the Inputs row; and a finding of
    /// the project's own tests, in the words `harness export` ends with. Empty
    /// when neither has anything to say.
    pub fn write_checks_words(&self) -> Vec<String> {
        use crate::inputs::Row as Inputs;
        let read = &self.snapshot.inputs;
        let agrees = matches!(
            read.row(),
            Inputs::Agree | Inputs::PieceInC | Inputs::MoreWays
        );
        let inputs = (!agrees).then(|| {
            let words = read.state_words();
            let why = match read.row() {
                Inputs::NoneCompared => "; the Inputs row says why",
                _ => "",
            };
            format!("Real inputs: {}{why}.", words.trim_end_matches('.'))
        });
        let held = self.snapshot.held_back();
        let found = crate::own_tests::finding(&held).map(|found| format!("{found}."));
        inputs.into_iter().chain(found).collect()
    }

    /// The dialog's lines (three at most): where and under which name; what
    /// the checks say, when they say something ([`App::write_checks_words`]);
    /// that it is checked first and the project does not change; the files of
    /// an earlier write there replaced, when there are some.
    pub fn write_dialog_lines(&self, p: &Pending) -> Vec<String> {
        let (folder, name) = Self::write_of(p);
        // The dialog's 74 columns, less "To " and the name's words.
        let width = 74usize.saturating_sub(4 + name.as_ref().map_or(0, |n| n.len() + 4));
        let shown = folder
            .as_deref()
            .map(|f| self.shown_path(f, width))
            .unwrap_or_default();
        let to = match &name {
            Some(n) => format!("To {shown} as {n}."),
            None => format!("To {shown}. Give the program its name first: press r."),
        };
        let checks = self.write_checks_words().join(" ");
        let mut rest = vec![BUILT_FIRST.to_string()];
        if folder.as_deref().is_some_and(earlier_write_there) {
            rest.push(REPLACED.into());
        }
        let unsandboxed = p.argv.iter().any(|a| a == "--allow-unsandboxed");
        let rest = match (checks.is_empty(), unsandboxed) {
            (true, false) => rest,
            // The sandbox's line takes the third: all is said in the second.
            (true, true) => vec![rest.join(" ")],
            (false, true) => vec![format!("{checks} {}", rest.join(" "))],
            (false, false) => vec![checks, rest.join(" ")],
        };
        [vec![to], rest].concat()
    }

    /// The act's card (`i` in its dialog): what it does at length.
    pub fn write_card_lines(&self, p: &Pending) -> Vec<String> {
        let (folder, name) = Self::write_of(p);
        let folder = folder
            .as_deref()
            .map(|f| self.shown_path(f, usize::MAX))
            .unwrap_or_default();
        let mut lines = vec![
            "Builds the finished program in a scratch folder with cargo alone, then runs it and \
             the C program on the judge's three samples and compares what they print."
                .into(),
            match name {
                Some(n) => format!(
                    "Only when they match is it written to {folder} as {n}: a folder of its own, \
                     outside this project, with a README that says what was checked."
                ),
                None => format!(
                    "Only when they match is it written to {folder}: a folder of its own, outside \
                     this project, with a README that says what was checked."
                ),
            },
            "Writing it again replaces the files the earlier write put there; any other file \
             there stays."
                .into(),
            "Nothing in your project changes.".into(),
        ];
        lines.extend(self.write_checks_words());
        lines
    }

    /// The card's context at `width` columns: paths with `~`, cut to fit
    /// one row.
    pub fn rust_program_card_context(&self, width: usize) -> rp::CardContext {
        let read = &self.snapshot.rust_program;
        let cut = width.saturating_sub(2).max(12);
        let path = |p: &str| self.shown_path(Path::new(p), cut);
        let (folder, name, date) = match read.still_there() {
            Some(r) => (path(&r.to), Some(r.name.clone()), r.date().to_string()),
            None => {
                let d = self.write_draft_now();
                (
                    d.folder
                        .as_deref()
                        .map(|f| self.shown_path(f, cut))
                        .unwrap_or_default(),
                    d.name,
                    String::new(),
                )
            }
        };
        rp::CardContext {
            missing: self.program_missing().unwrap_or_default(),
            folder,
            name,
            date,
            gone: read.gone().map(|r| (path(&r.to), r.date().to_string())),
            changed: read.changed().map(<[String]>::to_vec).unwrap_or_default(),
            worth_knowing: self
                .snapshot
                .units
                .iter()
                .filter(|u| !u.worth_knowing.is_empty())
                .map(|u| u.unit.id.clone())
                .collect(),
            writers_said: (self.snapshot.units.iter())
                .filter(|u| !u.writers_said.is_empty())
                .map(|u| u.unit.id.clone())
                .collect(),
        }
    }

    /// The Program row's Next step, from its state.
    pub fn rust_program_advice(&self) -> Advice {
        let write = || Some(Action::Act(Act::WriteProgram));
        let say = |text: String, action: Option<Action>| Advice {
            text,
            action,
            ..Advice::default()
        };
        match self.rust_program_row() {
            Row::NotYet => Advice {
                text: "nothing to write yet — the program is not finished".into(),
                idle: true,
                ..Advice::default()
            },
            Row::ToWrite => say(WRITE_NEXT.into(), write()),
            Row::Changed => say(self.write_again_next(), write()),
            // An end, not a step: writing it again stays in the menu.
            Row::Written => say(
                self.finished_program_words()
                    .unwrap_or_else(|| crate::next::FINISHED_LEAD.to_string()),
                None,
            ),
        }
    }

    /// The finish line, once every piece is in Rust and checked and the
    /// program is written to its folder with nothing newer since: `Done ✓ —
    /// your program is in Rust, in ~/cjson-rust`; while a check holds a write
    /// back, `Done, but no real-input run could be compared — your program is in
    /// Rust, in ~/cjson-rust`. `None` otherwise.
    pub fn finished_program_words(&self) -> Option<String> {
        if self.rust_program_row() != Row::Written {
            return None;
        }
        let r = self.snapshot.rust_program.still_there()?;
        let held = self.snapshot.held_back();
        let lead = match held.is_empty() {
            true => crate::next::FINISHED_LEAD.to_string(),
            false => format!(
                "{}{} — your program is in Rust",
                crate::next::HELD_LEAD,
                crate::own_tests::reasons(&held)
            ),
        };
        Some(format!(
            "{lead}, in {}",
            self.shown_path(Path::new(&r.to), usize::MAX)
        ))
    }

    /// `Write the Rust program again — 2 pieces changed since it was
    /// written`.
    fn write_again_next(&self) -> String {
        let n = self
            .snapshot
            .rust_program
            .changed()
            .map_or(0, <[String]>::len);
        format!(
            "{WRITE_AGAIN} — {} changed since it was written",
            rp::pieces(n)
        )
    }

    /// The tool row's step once the program is finished and its real
    /// inputs say nothing more: write it, or write it again; while a check
    /// holds a write back, with what it found after the step, as what speaks
    /// against it and not as why (`Write the Rust program to a folder, though no
    /// real-input run could be compared`). `None` otherwise.
    pub fn rust_program_tool_advice(&self) -> Option<Advice> {
        let held = self.snapshot.held_back();
        let though = |write: &str| format!("{write}, though {}", crate::own_tests::reasons(&held));
        let text = match self.rust_program_row() {
            Row::ToWrite if held.is_empty() => WRITE_NEXT.to_string(),
            Row::ToWrite => though(WRITE_NEXT),
            Row::Changed if held.is_empty() => self.write_again_next(),
            Row::Changed => though(WRITE_AGAIN),
            Row::Written | Row::NotYet => return None,
        };
        // What is wrong is no reason to write.
        let reason = (!held.is_empty()).then(|| WRITE_LEFT.to_string());
        Some(Advice {
            text,
            action: Some(Action::Act(Act::WriteProgram)),
            reason,
            ..Advice::default()
        })
    }

    /// The finished tool's last words once the program is written and up
    /// to date: `written to ~/cmark-rust`.
    pub fn rust_program_done_words(&self) -> Option<String> {
        if self.rust_program_row() != Row::Written {
            return None;
        }
        let r = self.snapshot.rust_program.still_there()?;
        Some(format!(
            "written to {}",
            self.shown_path(Path::new(&r.to), usize::MAX)
        ))
    }

    /// The write dialog closed with `choice`: a field opened, or the name
    /// asked for when there is none; `None` for the usual handling (Run
    /// spawns, Cancel says "not run"). The typed values go with a closed
    /// dialog.
    pub(super) fn close_write_dialog(&mut self, p: &Pending, choice: Choice) -> Option<Command> {
        match choice {
            Choice::Folder => {
                self.open_program_field(Field::Folder, None);
                Some(Command::None)
            }
            Choice::Name => {
                self.open_program_field(Field::Name, None);
                Some(Command::None)
            }
            Choice::Run if Self::write_of(p).1.is_none() => {
                self.open_program_field(
                    Field::Name,
                    Some("the program needs its name before it is written".into()),
                );
                Some(Command::None)
            }
            _ => {
                self.write_draft = None;
                None
            }
        }
    }

    /// The typed field over the dialog, holding the value shown now.
    pub fn open_program_field(&mut self, field: Field, problem: Option<String>) {
        let draft = self.write_draft_now();
        let shown = |f: Option<&Path>| {
            f.map(|f| self.shown_path(f, usize::MAX))
                .unwrap_or_default()
        };
        let input = match field {
            Field::Folder => shown(draft.folder.as_deref()),
            Field::Name => draft.name.unwrap_or_default(),
            Field::BuildFolder => shown(self.build_folder_now().as_deref()),
        };
        if field == Field::BuildFolder {
            self.build_folder = self.build_folder_now();
        } else {
            self.write_draft = Some(self.write_draft_now());
        }
        self.mode = Mode::ProgramField {
            field,
            input,
            problem,
        };
    }

    /// The write's dialog again, with the values as they are now (a fresh
    /// dialog: its command is read to the end before it can arm).
    pub(super) fn reopen_write(&mut self) {
        match self.act_argv(Act::WriteProgram, None, None, None) {
            Ok(p) => self.ask(p),
            Err(why) => {
                self.write_draft = None;
                self.notice = notice(format!("{}: {why}", rp::RUN_LABEL));
            }
        }
    }

    /// The dialog the typed `field` belongs to, again.
    fn reopen_after_field(&mut self, field: Field) {
        match field {
            Field::BuildFolder => self.reopen_build(),
            Field::Folder | Field::Name => self.reopen_write(),
        }
    }

    /// A key in the typed field: Enter keeps the value (a name cargo does
    /// not take is said under the field and not kept), Esc (or Ctrl-C)
    /// cancels the edit; both go back to the dialog. Backspace and plain
    /// characters edit.
    pub(super) fn on_program_field_key(
        &mut self,
        key: KeyEvent,
        field: Field,
        mut input: String,
        problem: Option<String>,
    ) -> Command {
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let keep = |app: &mut App, input: String, problem: Option<String>| {
            app.mode = Mode::ProgramField {
                field,
                input,
                problem,
            };
        };
        match key.code {
            KeyCode::Esc => self.reopen_after_field(field),
            _ if ctrl_c => self.reopen_after_field(field),
            KeyCode::Enter => match self.program_field_value(field, &input) {
                Ok(()) => self.reopen_after_field(field),
                Err(why) => keep(self, input, Some(why)),
            },
            KeyCode::Backspace => {
                input.pop();
                keep(self, input, None);
            }
            KeyCode::Char(c) if plain && !c.is_control() => {
                let max = match field {
                    Field::Folder | Field::BuildFolder => rp::MAX_FOLDER_BYTES,
                    Field::Name => ex::MAX_NAME_BYTES + 1,
                };
                if input.len() + c.len_utf8() <= max {
                    input.push(c);
                }
                keep(self, input, None);
            }
            _ => keep(self, input, problem),
        }
        Command::None
    }

    /// Keep `input` as the field's value, or say why not: a name cargo
    /// does not take ([`ex::name_problem`]'s words), an empty folder. A
    /// folder is kept as typed (`~/` and a relative path resolved): the
    /// command judges it.
    pub(super) fn program_field_value(&mut self, field: Field, input: &str) -> Result<(), String> {
        let mut draft = self.write_draft_now();
        let beside = self
            .snapshot
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.snapshot.root.clone());
        let beside = beside.parent().unwrap_or(&beside).to_path_buf();
        match field {
            Field::Folder => {
                let folder = rp::typed_folder(input, &beside, self.home())
                    .ok_or("type the folder to write the program to")?;
                draft.folder = Some(folder);
            }
            Field::BuildFolder => {
                let folder = rp::typed_folder(input, &beside, self.home())
                    .ok_or("type the folder to build both programs into")?;
                self.build_folder = Some(folder);
                return Ok(());
            }
            Field::Name => {
                let name = input.trim();
                if let Some(why) = ex::name_problem(name) {
                    return Err(why);
                }
                draft.name = Some(name.to_string());
            }
        }
        self.write_draft = Some(draft);
        Ok(())
    }
}

/// The tool row's and the Program row's Next step for a first write.
pub const WRITE_NEXT: &str = "Write the Rust program to a folder";

/// The Next step once the Rust of a program written before has changed.
pub const WRITE_AGAIN: &str = "Write the Rust program again";

/// Why the tool row's menu recommends the write while a check holds it back:
/// the dialog's lines on the checks ([`App::write_checks_words`]) come before
/// its buttons.
pub const WRITE_LEFT: &str = "left to do; its dialog says first what the checks found";

/// `folder` holds a readable marker of an earlier write: the command will
/// replace the files it lists.
fn earlier_write_there(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder).is_ok_and(|m| m.file_type().is_dir())
        && harness_core::ledger::read_regular(&folder.join(ex::MARKER_FILE), ex::MAX_MARKER_BYTES)
            .ok()
            .is_some_and(|bytes| ex::Marker::parse(&bytes).is_ok())
}
