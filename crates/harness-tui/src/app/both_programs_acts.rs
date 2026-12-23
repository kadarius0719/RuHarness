//! Build both programs for your own tests, from the cockpit (docs/
//! SCHEMAS.md "`harness build --to`", docs/topics/own-tests.md): the
//! all-C program and the program as it stands built into a folder of the
//! person's, behind a dialog with one typed field, the folder. Greyed
//! exactly when Check on real inputs is, in its words; listed beside it.
//! The typed field is Write the Rust program's ([`Field::BuildFolder`]).
//! The screen names the act, never the command.

use super::rust_program_acts::Field;
use super::{notice, Act, App, Command, Pending};
use crate::both_programs as bp;
use crate::dialog::Choice;
use std::path::{Path, PathBuf};

impl App {
    /// The folder a build proposes: beside the project, `-programs`.
    pub fn build_folder_default(&self) -> Option<PathBuf> {
        let root = self
            .snapshot
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.snapshot.root.clone());
        bp::proposed_folder(&root)
    }

    /// The folder the dialog shows now: the one typed, else the proposal.
    pub fn build_folder_now(&self) -> Option<PathBuf> {
        self.build_folder
            .clone()
            .or_else(|| self.build_folder_default())
    }

    /// The build's argv: `build --to <folder>` with the target (and tool),
    /// and the sandbox flag as every act passes it; refused with Check on
    /// real inputs' words when that check cannot run.
    pub(super) fn build_argv(&self) -> Result<Vec<std::ffi::OsString>, String> {
        if let Some(why) = self.inputs_not_yet() {
            return Err(why);
        }
        let folder = self
            .build_folder_now()
            .ok_or("no folder can be proposed beside this project — choose one with f")?;
        let rest = vec![
            "build".into(),
            "--to".into(),
            folder.into_os_string(),
            self.target_arg(),
        ];
        Ok(self.with_sandbox_flag(self.harness_argv(&rest)?))
    }

    /// The dialog's three lines: what is built, where (and that an earlier
    /// build's files there are replaced), what to do next.
    pub fn build_dialog_lines(&self, p: &Pending) -> Vec<String> {
        let folder = folder_of(p);
        // The dialog's 74 columns, less "To " and the full stop.
        let shown = folder
            .as_deref()
            .map(|f| self.shown_path(f, 70))
            .unwrap_or_default();
        let mut to = format!("To {shown}.");
        if folder.as_deref().is_some_and(earlier_build_there) {
            to = format!("{to} {}", bp::REPLACED);
        }
        vec![
            bp::what_line(self.snapshot.inputs.in_rust, self.snapshot.piece_count()),
            to,
            bp::THEN_TESTS.into(),
        ]
    }

    /// The act's card (`i`): what it is for and how to use it.
    pub fn build_card_lines(&self) -> Vec<String> {
        bp::card_lines(&self.snapshot.program_name)
    }

    /// The build's dialog closed with `choice`: the folder's field opened;
    /// `None` for the usual handling (Run spawns, Cancel says "not run").
    /// The typed folder goes with a closed dialog.
    pub(super) fn close_build_dialog(&mut self, choice: Choice) -> Option<Command> {
        match choice {
            Choice::Folder => {
                self.open_program_field(Field::BuildFolder, None);
                Some(Command::None)
            }
            _ => {
                self.build_folder = None;
                None
            }
        }
    }

    /// The build's dialog again, with the folder as it is now.
    pub(super) fn reopen_build(&mut self) {
        match self.act_argv(Act::BuildPrograms, None, None, None) {
            Ok(p) => self.ask(p),
            Err(why) => {
                self.build_folder = None;
                self.notice = notice(format!("{}: {why}", bp::RUN_LABEL));
            }
        }
    }
}

/// The folder `p`'s argv builds into.
fn folder_of(p: &Pending) -> Option<PathBuf> {
    p.argv
        .iter()
        .position(|a| a == "--to")
        .and_then(|i| p.argv.get(i + 1))
        .map(PathBuf::from)
}

/// `folder` holds a readable marker of an earlier build: the command will
/// replace the files it lists.
fn earlier_build_there(folder: &Path) -> bool {
    use harness_core::build_to as bt;
    std::fs::symlink_metadata(folder).is_ok_and(|m| m.file_type().is_dir())
        && harness_core::ledger::read_regular(&folder.join(bt::MARKER_FILE), bt::MAX_MARKER_BYTES)
            .ok()
            .is_some_and(|bytes| bt::Marker::parse(&bytes).is_ok())
}
