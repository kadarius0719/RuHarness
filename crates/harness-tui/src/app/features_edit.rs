//! Writing the person's own files from the cockpit — the features file
//! (docs/FEATURES-DESIGN.md §7.2), the workloads file
//! (docs/PERF-DESIGN.md §3.11) and, on the Project view, the build
//! configuration (`migration/map/config.toml`, docs/PROJECT-MAP-DESIGN.md
//! §3.2: no `harness` command writes it, so the cockpit writes the person's
//! checked draft itself, then the map is read again — the person then
//! chooses Map the project again). One flow for all: the file (or its starter)
//! is copied into a private draft, a dialog says which editor opens and how
//! to leave it, the draft is validated on return, and a confirmed
//! `harness features save` or `harness perf save` — the text on its stdin,
//! `--expect` the bytes the edit started from — writes it. The cockpit never
//! writes the ledger itself; a draft is kept (named on quit) until it is
//! saved or discarded.

use super::{notice, Act, App, Command, Mode, Pending, Purpose};
use crate::dialog::{Choice, Dialog, Kind};
use crate::handedit;
use harness_core::features;
use harness_core::perf::workloads;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Which of the person's files a draft is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DraftKind {
    /// `migration/features/features.toml`.
    #[default]
    Features,
    /// `migration/perf/workloads.toml`.
    Workloads,
    /// The project's `migration/map/config.toml` (the Project view's
    /// "Write the build configuration").
    BuildConfig,
}

impl DraftKind {
    /// The file's word: "the features file", "your workloads draft".
    pub fn noun(self) -> &'static str {
        match self {
            DraftKind::Features => "features",
            DraftKind::Workloads => "workloads",
            DraftKind::BuildConfig => "build configuration",
        }
    }

    /// Every kind, for naming kept drafts.
    pub const ALL: [DraftKind; 3] = [
        DraftKind::Features,
        DraftKind::Workloads,
        DraftKind::BuildConfig,
    ];

    /// The file, target-relative, as the dialogs name it
    /// (`migration/features/features.toml`, or under a tool's ledger).
    pub fn rel_path(self, config: &crate::app::Config) -> String {
        let path = self.path(config);
        path.strip_prefix(&config.target)
            .unwrap_or(&path)
            .display()
            .to_string()
    }

    fn dir(self, config: &crate::app::Config) -> PathBuf {
        match self {
            DraftKind::Features => features::features_dir(&config.ledger()),
            DraftKind::Workloads => harness_core::perf::perf_dir(&config.ledger()),
            DraftKind::BuildConfig => self
                .path(config)
                .parent()
                .map_or_else(|| config.target.clone(), Path::to_path_buf),
        }
    }

    fn path(self, config: &crate::app::Config) -> PathBuf {
        match self {
            DraftKind::Features => features::features_path(&config.ledger()),
            DraftKind::Workloads => workloads::workloads_path(&config.ledger()),
            DraftKind::BuildConfig => config.target.join(CONFIG_FILE),
        }
    }

    fn max_bytes(self) -> u64 {
        match self {
            DraftKind::Features => features::MAX_FEATURES_BYTES,
            DraftKind::Workloads => workloads::MAX_WORKLOADS_BYTES,
            DraftKind::BuildConfig => harness_oracle::projectmap::config::MAX_CONFIG_BYTES,
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            DraftKind::Features => features::FEATURES_FILE,
            DraftKind::Workloads => workloads::WORKLOADS_FILE,
            DraftKind::BuildConfig => "config.toml",
        }
    }

    /// The chat's proposal of the file, beside it
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.6); the build configuration's is
    /// the map's own, read on the Project view.
    pub fn proposed_path(self, config: &crate::app::Config) -> Option<PathBuf> {
        match self {
            DraftKind::Features => Some(features::proposed_path(&config.ledger())),
            DraftKind::Workloads => Some(workloads::proposed_path(&config.ledger())),
            DraftKind::BuildConfig => None,
        }
    }

    /// The name every such draft's private dir starts with (named on quit).
    pub fn prefix(self) -> &'static str {
        match self {
            DraftKind::Features => DRAFT_DIR_PREFIX,
            DraftKind::Workloads => WORKLOADS_DRAFT_DIR_PREFIX,
            DraftKind::BuildConfig => CONFIG_DRAFT_DIR_PREFIX,
        }
    }

    /// The text a new file starts from: `example` is the map's suggested
    /// configuration (the build configuration's).
    fn starter(self, config: &crate::app::Config, example: &str) -> String {
        match self {
            DraftKind::Features => config
                .target_config()
                .map(|c| features::starter(&c))
                .unwrap_or_default(),
            DraftKind::Workloads => workloads::STARTER.to_string(),
            DraftKind::BuildConfig => example.to_string(),
        }
    }

    /// Whether `text` validates: else the reader's words and the line they
    /// name. `root` is the project a build configuration's paths resolve in.
    fn check(
        self,
        text: &str,
        file: &Path,
        ledger_rel: &str,
        root: &Path,
    ) -> Result<(), (String, Option<u32>)> {
        match self {
            DraftKind::BuildConfig => harness_oracle::projectmap::config::check_text(root, text)
                .map(|_| ())
                .map_err(|message| {
                    let line = message
                        .strip_prefix("line ")
                        .and_then(|r| r.split(':').next())
                        .and_then(|n| n.parse().ok());
                    (message, line)
                }),
            DraftKind::Features => {
                features::parse(text, file, ledger_rel)
                    .map(|_| ())
                    .map_err(|e| {
                        let message = match e {
                            harness_core::Error::InvalidPlan(m) => m,
                            other => other.to_string(),
                        };
                        let line = error_line(&message);
                        (message, line)
                    })
            }
            DraftKind::Workloads => match workloads::parse(text, file) {
                Ok(_) => Ok(()),
                Err(workloads::ParseError::Rule(e)) => Err((e.to_string(), Some(e.line as u32))),
                Err(workloads::ParseError::TooNew(e)) => Err((e.to_string(), None)),
            },
        }
    }

    /// The act that saves it (the build configuration has none: the
    /// cockpit writes it).
    pub fn save_act(self) -> Option<Act> {
        match self {
            DraftKind::Features => Some(Act::SaveFeatures),
            DraftKind::Workloads => Some(Act::SaveWorkloads),
            DraftKind::BuildConfig => None,
        }
    }

    /// The draft an act saves, if it saves one.
    pub fn of_act(act: Act) -> Option<DraftKind> {
        match act {
            Act::SaveFeatures => Some(DraftKind::Features),
            Act::SaveWorkloads => Some(DraftKind::Workloads),
            _ => None,
        }
    }

    /// "Continue my features draft": the menu item a kept draft offers.
    pub fn continue_words(self) -> String {
        format!("Continue my {} draft", self.noun())
    }
}

/// A draft being written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// Which file it is of.
    pub kind: DraftKind,
    /// Its private temp dir (0700).
    pub tmp: PathBuf,
    /// `<tmp>/features.toml` (or `workloads.toml`), the file the editor
    /// opens.
    pub file: PathBuf,
    /// What `--expect` names: the blake3 of the file's bytes when the edit
    /// started, or `none` when there was no file.
    pub expect: String,
    /// The text the draft started from (the file, or the starter): a draft
    /// that differs from it holds the person's work and is never dropped
    /// unasked (review C1).
    pub origin: String,
    /// The draft's text when it was last handed to the editor.
    pub before: String,
    /// The line of the last validation error, for the editor's `+N`.
    pub error_line: Option<u32>,
    /// When the editor was started.
    pub started: Option<Instant>,
    /// It started from the chat's proposal (docs/COCKPIT-WRAPPER-DESIGN.md
    /// §9.6): left as it is, it is still offered for saving, and once
    /// saved the proposal goes.
    pub from_proposal: bool,
}

/// The name every features draft's private dir starts with (named on quit).
pub const DRAFT_DIR_PREFIX: &str = "harness-tui-features";

/// The name every workloads draft's private dir starts with.
pub const WORKLOADS_DRAFT_DIR_PREFIX: &str = "harness-tui-workloads";

/// The name every build configuration draft's private dir starts with.
pub const CONFIG_DRAFT_DIR_PREFIX: &str = "harness-tui-config";

/// The build configuration, relative to the project's root.
pub const CONFIG_FILE: &str = harness_oracle::projectmap::config::CONFIG_FILE;

/// Editors that take `+N` to open at a line.
const LINE_EDITORS: [&str; 7] = ["nano", "pico", "vi", "vim", "nvim", "emacs", "micro"];

/// The editor the features Edit opens: `$VISUAL`, else `$EDITOR`, else
/// `nano` when it is on `PATH`, else `vi` (the hand edit keeps its own
/// default: it opens two files).
pub fn features_editor(visual: Option<OsString>, editor: Option<OsString>) -> String {
    let chosen = [visual, editor]
        .into_iter()
        .flatten()
        .map(|v| v.to_string_lossy().into_owned())
        .find(|v| !v.trim().is_empty());
    chosen.unwrap_or_else(|| {
        if on_path("nano") {
            "nano".into()
        } else {
            "vi".into()
        }
    })
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|dir| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.is_file()))
    })
}

/// The editor's name as the person reads it: the basename of the command's
/// first word.
pub fn editor_name(editor: &str) -> String {
    let trimmed = editor.trim_start();
    let first = match trimmed.chars().next() {
        Some(q @ ('"' | '\'')) => trimmed[1..].split(q).next().unwrap_or(""),
        _ => trimmed.split_whitespace().next().unwrap_or(trimmed),
    };
    Path::new(first)
        .file_name()
        .map_or_else(|| first.to_string(), |n| n.to_string_lossy().into_owned())
}

/// How to use the editor, in words (§7.2 step 3).
pub fn editor_instructions(name: &str) -> String {
    match name {
        "nano" | "pico" => "Type your changes. Ctrl-O then Enter saves; Ctrl-X leaves.".into(),
        "vi" | "vim" | "nvim" => "Press i to type. To save and leave: Esc, then :wq, then Enter. \
                                  To leave without saving: Esc, then :q!, then Enter."
            .into(),
        _ => "Save and close the file to come back here.".into(),
    }
}

/// The argv of the editor on `file`, at `line` when it takes `+N`.
pub fn editor_argv(editor: &str, file: &Path, line: Option<u32>) -> Vec<OsString> {
    let mut argv = vec![
        OsString::from("-c"),
        OsString::from(handedit::editor_script(editor)),
        OsString::from("sh"),
    ];
    if let Some(n) = line.filter(|_| LINE_EDITORS.contains(&editor_name(editor).as_str())) {
        argv.push(OsString::from(format!("+{n}")));
    }
    argv.push(file.as_os_str().to_owned());
    argv
}

/// The build configuration's editor dialog: what opens (the map's example,
/// or the file as it is), what goes in its flags, how to leave the editor,
/// and what happens after — the file is checked and written, and the person
/// then chooses Map the project again.
pub fn build_config_words(editor: &str, new: bool) -> Vec<String> {
    let mut words = build_config_card(editor, new);
    // Three lines before the command (the whole-journey check, item 11):
    // the rest is the dialog's card (`i`).
    words.truncate(1);
    words.push(
        "In flags, put the -I and -D parts of your compile line, like [\"-Isrc/include\"].".into(),
    );
    words.push(format!(
        "Back here, the cockpit checks it and writes {CONFIG_FILE}; then Map the project again."
    ));
    words
}

/// The Write (Edit) the build configuration dialog's card: its words in
/// full.
pub fn build_config_card(editor: &str, new: bool) -> Vec<String> {
    vec![
        if new {
            format!("{editor} opens {CONFIG_FILE}, filled in with the example the map suggests.")
        } else {
            format!("{editor} opens {CONFIG_FILE} as it is now.")
        },
        "It holds one [[configuration]]: its name, from (the build it stands for) and flags."
            .into(),
        "In flags, put the include folders and defines your build uses (the -I and -D \
         parts of your compile line), each in quotes, like [\"-Isrc/include\"]; flags = [] \
         says it needs none."
            .into(),
        editor_instructions(editor),
        format!(
            "When you come back, the cockpit checks it and writes {CONFIG_FILE}; then choose Map \
             the project again to map with it."
        ),
    ]
}

/// The proposal dialog's first line (§9.6): "The chat's proposal, 4
/// scenarios in 3 features, opens in nano: read it, change what you like,
/// save."
pub fn proposal_words(kind: DraftKind, text: &str, editor: &str) -> String {
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let counts = match kind {
        DraftKind::Features => features::parse(text, Path::new("features.toml"), "migration")
            .ok()
            .map(|f| {
                format!(
                    ", {} in {},",
                    plural(f.scenarios.len(), "scenario"),
                    plural(f.features.len(), "feature")
                )
            }),
        DraftKind::Workloads => workloads::parse(text, Path::new(workloads::WORKLOADS_FILE))
            .ok()
            .map(|w| format!(", {},", plural(w.workloads.len(), "workload"))),
        DraftKind::BuildConfig => None,
    };
    format!(
        "The chat's proposal{} opens in {editor}: read it, change what you like, save.",
        counts.unwrap_or_default()
    )
}

/// The line a loader message names (`… at line N, column M …`).
fn error_line(message: &str) -> Option<u32> {
    let rest = message.split("at line ").nth(1)?;
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

impl App {
    /// The editor this session's Edit opens.
    pub fn features_editor(&self) -> String {
        features_editor(std::env::var_os("VISUAL"), std::env::var_os("EDITOR"))
    }

    /// The Features row takes features of this program: the scan is there and
    /// found one file with `main`. Its menu then offers to write them.
    pub fn takes_features(&self) -> bool {
        !self.features.no_single_main && self.snapshot.facts.is_some()
    }

    /// The kept draft of `kind`.
    pub fn draft(&self, kind: DraftKind) -> Option<&Draft> {
        match kind {
            DraftKind::Features => self.features_draft.as_ref(),
            DraftKind::Workloads => self.workloads_draft.as_ref(),
            DraftKind::BuildConfig => self.config_draft.as_ref(),
        }
    }

    fn draft_slot(&mut self, kind: DraftKind) -> &mut Option<Draft> {
        match kind {
            DraftKind::Features => &mut self.features_draft,
            DraftKind::Workloads => &mut self.workloads_draft,
            DraftKind::BuildConfig => &mut self.config_draft,
        }
    }

    /// Menu: Write / Edit the features file, or continue the kept draft.
    pub fn start_features_edit(&mut self) -> Command {
        self.start_edit(DraftKind::Features)
    }

    /// Menu: Write / Edit the `kind` file, or continue its kept draft —
    /// the dialog that says which editor opens and how to leave it. With
    /// no file and the chat's proposal waiting, the draft is the proposal.
    pub fn start_edit(&mut self, kind: DraftKind) -> Command {
        self.start_edit_from(kind, false)
    }

    /// Menu: Edit from the chat's proposal… — the proposal as the draft,
    /// against the file as it is now: saving replaces it, as any edit
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.6).
    pub fn start_edit_from_proposal(&mut self, kind: DraftKind) -> Command {
        if self.draft(kind).is_some() {
            self.editing = kind;
            self.notice = notice("a draft of yours is kept — save or discard it first");
            return Command::None;
        }
        self.start_edit_from(kind, true)
    }

    fn start_edit_from(&mut self, kind: DraftKind, from_proposal: bool) -> Command {
        self.editing = kind;
        let noun = kind.noun();
        if self.running {
            self.notice = notice(format!(
                "a command is running — edit the {noun} file when it is done"
            ));
            return Command::None;
        }
        let root = self.config.target.clone();
        let dir = kind.dir(&self.config);
        let path = kind.path(&self.config);
        for p in [&dir, &path] {
            if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {
                self.notice = notice(format!(
                    "{} is a symlink — replace it with a regular file outside the cockpit",
                    p.strip_prefix(&root).unwrap_or(p).display()
                ));
                return Command::None;
            }
        }
        if self.draft(kind).is_none() {
            let (text, expect) = match harness_core::ledger::read_regular(&path, kind.max_bytes()) {
                Ok(bytes) => (
                    String::from_utf8_lossy(&bytes).into_owned(),
                    harness_core::hash::bytes_hash(&bytes),
                ),
                Err(e) if e.is_not_found() => {
                    let example = self
                        .project_map()
                        .map(|m| m.example.clone())
                        .unwrap_or_default();
                    (kind.starter(&self.config, &example), "none".to_string())
                }
                Err(e) => {
                    self.notice = notice(format!("the {noun} file cannot be read: {e}"));
                    return Command::None;
                }
            };
            // The chat's proposal: asked for, or the file's place when
            // there is no file (§9.6).
            let proposal = if from_proposal || expect == "none" {
                match self.read_proposal(kind) {
                    Ok(p) => p,
                    Err(why) => {
                        self.notice = notice(why);
                        return Command::None;
                    }
                }
            } else {
                None
            };
            if from_proposal && proposal.is_none() {
                self.notice = notice("the chat's proposal is gone — ask the chat again");
                return Command::None;
            }
            let from_proposal = proposal.is_some();
            let text = proposal.unwrap_or(text);
            let tmp = match handedit::private_dir(&std::env::temp_dir(), kind.prefix()) {
                Ok(t) => t,
                Err(e) => {
                    self.notice = notice(format!("no private draft directory: {e}"));
                    return Command::None;
                }
            };
            let file = tmp.join(kind.file_name());
            if let Err(e) = std::fs::write(&file, &text) {
                let _ = std::fs::remove_dir_all(&tmp);
                self.notice = notice(format!("the draft cannot be written: {e}"));
                return Command::None;
            }
            *self.draft_slot(kind) = Some(Draft {
                kind,
                tmp,
                file,
                expect,
                origin: text.clone(),
                before: text,
                error_line: None,
                started: None,
                from_proposal,
            });
        }
        self.open_editor_dialog();
        Command::None
    }

    /// The chat's proposal of `kind`'s file, read as the person's own
    /// file is: a regular file (never through a link), within the file's
    /// cap, UTF-8. `Ok(None)` when there is none; `Err` in words.
    pub(crate) fn read_proposal(&self, kind: DraftKind) -> Result<Option<String>, String> {
        let Some(path) = kind.proposed_path(&self.config) else {
            return Ok(None);
        };
        match harness_core::ledger::read_regular(&path, kind.max_bytes()) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| "the chat's proposal is not UTF-8 text — ask the chat again".into()),
            Err(e) if e.is_not_found() => Ok(None),
            Err(e) => Err(format!("the chat's proposal cannot be read: {e}")),
        }
    }

    /// The saved draft came from the chat's proposal: the proposal goes
    /// (its text lives in the file now) — only while it is still what the
    /// draft started from, so a newer proposal stays.
    fn remove_proposal(&self, kind: DraftKind, origin: &str) {
        let Some(path) = kind.proposed_path(&self.config) else {
            return;
        };
        if harness_core::ledger::read_regular(&path, kind.max_bytes())
            .is_ok_and(|bytes| bytes == origin.as_bytes())
        {
            let _ = std::fs::remove_file(&path);
        }
    }

    fn open_editor_dialog(&mut self) {
        let kind = self.editing;
        let editor = self.features_editor();
        let name = editor_name(&editor);
        if let Some(d) = self.draft(kind).filter(|d| d.from_proposal) {
            let title = format!("Open the chat's proposal in {name}?");
            let mut body = vec![proposal_words(kind, &d.origin, &name)];
            body.push(if d.expect == "none" {
                format!(
                    "It is a private copy: {} is written only when you save.",
                    kind.rel_path(&self.config)
                )
            } else {
                format!(
                    "It is a private copy: saving replaces {} as it is now.",
                    kind.rel_path(&self.config)
                )
            });
            body.push(editor_instructions(&name));
            body.push(
                "When you come back, the cockpit checks it and asks before saving it.".into(),
            );
            let mut dialog = Dialog::new(Kind::OpenEditor, self.now);
            dialog.chat_rules = false;
            if let Some(open) = dialog
                .buttons
                .iter_mut()
                .find(|b| b.choice == crate::dialog::Choice::Run)
            {
                open.label = format!("Open {name}").into();
            }
            self.mode = Mode::Dialog(Box::new(super::Confirm {
                dialog,
                title,
                body,
                purpose: Purpose::OpenEditor,
            }));
            return;
        }
        let title = match kind {
            DraftKind::BuildConfig if self.draft(kind).is_some_and(|d| d.expect == "none") => {
                format!("Write the build configuration in {name}?")
            }
            DraftKind::BuildConfig => format!("Edit the build configuration in {name}?"),
            _ => format!("Open the {} file in {name}?", kind.noun()),
        };
        let body = if kind == DraftKind::BuildConfig {
            build_config_words(&name, self.draft(kind).is_some_and(|d| d.expect == "none"))
        } else {
            vec![
                format!(
                    "The cockpit steps aside and {name} opens a private copy of {}.",
                    kind.rel_path(&self.config)
                ),
                editor_instructions(&name),
                "When you come back, the cockpit checks it and asks before saving it.".into(),
            ]
        };
        let mut dialog = Dialog::new(Kind::OpenEditor, self.now);
        dialog.chat_rules = false;
        // The button says what opens (§7.2 step 3).
        if let Some(open) = dialog
            .buttons
            .iter_mut()
            .find(|b| b.choice == crate::dialog::Choice::Run)
        {
            open.label = format!("Open {name}").into();
        }
        self.mode = Mode::Dialog(Box::new(super::Confirm {
            dialog,
            title,
            body,
            purpose: Purpose::OpenEditor,
        }));
    }

    /// The draft's words for a notice: "your workloads draft is kept in … —
    /// the menu offers Continue my workloads draft".
    fn kept_words(&self, kind: DraftKind) -> String {
        match self.draft(kind) {
            Some(d) => format!(
                "your {} draft is kept in {} — the menu offers {}",
                kind.noun(),
                d.file.display(),
                kind.continue_words()
            ),
            None => format!("your {} draft is gone", kind.noun()),
        }
    }

    /// The editor dialog closed (or the edit-again, discard or changed-file
    /// one).
    pub(super) fn close_features_dialog(&mut self, purpose: Purpose, choice: Choice) -> Command {
        let kind = self.editing;
        match (purpose, choice) {
            (Purpose::OpenEditor | Purpose::EditAgain, Choice::Run) => {
                let Some(draft) = self.draft_slot(kind).as_mut() else {
                    return Command::None;
                };
                draft.started = Some(Instant::now());
                draft.before = std::fs::read_to_string(&draft.file).unwrap_or_default();
                Command::EditFeatures {
                    file: draft.file.clone(),
                    line: draft.error_line,
                }
            }
            // §7.2 step 5: the draft stays kept (named on quit); a fresh one
            // starts from the file as it is now.
            (Purpose::FeaturesChanged, Choice::Run) => {
                let Some(old) = self.draft_slot(kind).take() else {
                    return Command::None;
                };
                let command = self.start_edit(kind);
                if self.draft(kind).is_some() {
                    self.kept_drafts.push(old.tmp);
                } else {
                    // The new edit could not start (its notice says why):
                    // the old draft stays the one the menu offers (N1).
                    *self.draft_slot(kind) = Some(old);
                }
                command
            }
            (Purpose::EditAgain | Purpose::FeaturesChanged, Choice::Discard) => {
                self.discard_draft(kind)
            }
            (purpose, _) => {
                let Some(d) = self.draft(kind) else {
                    return Command::None;
                };
                // A Cancel before the editor opened, with nothing of the
                // person's in the draft: nothing to keep (review C9). Any
                // other Esc keeps it, as its dialog says (N2).
                if purpose == Purpose::OpenEditor
                    && std::fs::read_to_string(&d.file).is_ok_and(|t| t == d.origin)
                {
                    return self.discard_quietly(kind);
                }
                self.notice = notice(self.kept_words(kind));
                Command::None
            }
        }
    }

    /// Menu: Discard my features draft — asked first, as a hand edit's
    /// discard is (review C9).
    pub fn ask_discard_features_draft(&mut self) -> Command {
        self.ask_discard_draft(DraftKind::Features)
    }

    /// Menu: Discard my `kind` draft — asked first.
    pub fn ask_discard_draft(&mut self, kind: DraftKind) -> Command {
        let Some(d) = self.draft(kind) else {
            return Command::None;
        };
        let body = vec![
            format!("It is kept in {}.", d.file.display()),
            "Discard deletes it; Edit again opens it; Esc keeps it for later.".into(),
        ];
        self.editing = kind;
        let mut dialog = Dialog::new(Kind::EditAgain, self.now);
        dialog.chat_rules = false;
        self.mode = Mode::Dialog(Box::new(super::Confirm {
            dialog,
            title: format!("Discard your {} draft?", kind.noun()),
            body,
            purpose: Purpose::EditAgain,
        }));
        Command::None
    }

    /// Discard the kept features draft.
    pub fn discard_features_draft(&mut self) -> Command {
        self.discard_draft(DraftKind::Features)
    }

    /// Discard the kept `kind` draft.
    pub fn discard_draft(&mut self, kind: DraftKind) -> Command {
        match self.draft_slot(kind).take() {
            Some(d) => {
                self.notice = notice(format!("{} draft discarded", kind.noun()));
                Command::Cleanup(d.tmp)
            }
            None => Command::None,
        }
    }

    /// The editor returned: no change, a draft that does not validate (the
    /// error, Edit again or Discard), or the confirmed save.
    pub fn features_edited(
        &mut self,
        status: std::io::Result<std::process::ExitStatus>,
    ) -> Command {
        let kind = self.editing;
        let Some(draft) = self.draft(kind).cloned() else {
            return Command::None;
        };
        let quick = draft
            .started
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1));
        let text = match std::fs::read_to_string(&draft.file) {
            Ok(t) => t,
            Err(e) => {
                self.notice = notice(format!(
                    "the draft cannot be read ({e}); it is kept in {}",
                    draft.tmp.display()
                ));
                return Command::None;
            }
        };
        if let Ok(st) = &status {
            if !st.success() {
                self.notice = notice(format!(
                    "the editor exited {st}; your draft is kept in {} — the menu offers it again",
                    draft.file.display()
                ));
                return Command::None;
            }
        }
        if let Err(e) = &status {
            self.notice = notice(format!(
                "the editor could not run ({e}); set $VISUAL or $EDITOR — the draft is kept in {}",
                draft.file.display()
            ));
            return Command::None;
        }
        let untouched = text == draft.origin;
        if quick && text == draft.before {
            self.notice = notice(format!(
                "The editor returned at once — if it opened a window, use its 'wait' option \
                 (for VS Code: code -w){}",
                if untouched {
                    String::new()
                } else {
                    format!("; your draft is kept in {}", draft.file.display())
                }
            ));
            return if untouched {
                self.discard_quietly(kind)
            } else {
                Command::None
            };
        }
        // Only a draft with nothing of the person's in it goes: a kept draft
        // that came back unchanged is checked and offered again (review C1).
        // The map's example, left as it is where there was no file, is a
        // configuration all the same ("no flags"): the person saw it and
        // left, so it is written.
        let example_kept = kind == DraftKind::BuildConfig && draft.expect == "none";
        // The chat's proposal, read and left as it is, is the person's
        // choice all the same (§9.6): it is offered for saving.
        let example_kept = example_kept || draft.from_proposal;
        if untouched && !example_kept {
            self.notice = notice("No change.");
            return self.discard_quietly(kind);
        }
        let root = self.config.target.clone();
        match kind.check(&text, &draft.file, &self.snapshot.ledger_rel(), &root) {
            Err((message, line)) => {
                if let Some(d) = self.draft_slot(kind).as_mut() {
                    d.error_line = line;
                }
                let mut dialog = Dialog::new(Kind::EditAgain, self.now);
                dialog.chat_rules = false;
                self.mode = Mode::Dialog(Box::new(super::Confirm {
                    dialog,
                    title: format!("Your {} file has an error", kind.noun()),
                    body: vec![
                        message,
                        format!(
                            "Edit again opens your draft{}; Discard drops it; Esc keeps it for \
                             later.",
                            if line.is_some() { " at that line" } else { "" }
                        ),
                    ],
                    purpose: Purpose::EditAgain,
                }));
                Command::None
            }
            Ok(()) => {
                if let Some(d) = self.draft_slot(kind).as_mut() {
                    d.error_line = None;
                }
                if kind == DraftKind::BuildConfig {
                    return self.write_build_config(&draft, &text);
                }
                match self.save_draft_pending(&draft, &text) {
                    Ok(p) => {
                        self.ask(p);
                        Command::None
                    }
                    Err(why) => {
                        self.notice = notice(format!("{why}; your draft is kept"));
                        Command::None
                    }
                }
            }
        }
    }

    fn discard_quietly(&mut self, kind: DraftKind) -> Command {
        match self.draft_slot(kind).take() {
            Some(d) => Command::Cleanup(d.tmp),
            None => Command::None,
        }
    }

    /// The checked build configuration written to the project's
    /// `migration/map/config.toml` — only while the file is still what the
    /// edit started from (else the draft is kept, said), never through a
    /// link — and the map read again: its Next step then says to Map the
    /// project again.
    fn write_build_config(&mut self, draft: &Draft, text: &str) -> Command {
        let kind = DraftKind::BuildConfig;
        let root = self.config.target.clone();
        let path = kind.path(&self.config);
        let kept = format!(
            "your draft is kept in {} — the menu offers {}",
            draft.file.display(),
            kind.continue_words()
        );
        if self.running {
            self.notice = notice(format!("a command is running — not written; {kept}"));
            return Command::None;
        }
        // No link on the way: migration/, migration/map/, the file.
        let mut at = root.clone();
        for part in Path::new(CONFIG_FILE).components() {
            at.push(part);
            if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
                self.notice = notice(format!(
                    "{} is a link — not written; {kept}",
                    at.strip_prefix(&root).unwrap_or(&at).display()
                ));
                return Command::None;
            }
        }
        if self.file_digest(kind).as_deref() != Some(draft.expect.as_str()) {
            self.notice = notice(format!(
                "{CONFIG_FILE} changed since you started editing — not written; {kept}"
            ));
            return Command::None;
        }
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                harness_core::ledger::write_atomic(&path, text.as_bytes())
                    .map_err(|e| std::io::Error::other(e.to_string()))
            });
        if let Err(e) = written {
            self.notice = notice(format!("{CONFIG_FILE} could not be written ({e}); {kept}"));
            return Command::None;
        }
        self.notice = notice(format!(
            "{CONFIG_FILE} is written — choose Map the project again to map with it"
        ));
        self.reload_project();
        self.discard_quietly(kind)
    }

    /// The confirmed save: `harness features save` (or `harness perf
    /// save`) `--expect … --bytes N`, the text on its stdin.
    fn save_draft_pending(&self, draft: &Draft, text: &str) -> Result<Pending, String> {
        let (sub, act) = match (draft.kind, draft.kind.save_act()) {
            (DraftKind::Features, Some(act)) => ("features", act),
            (DraftKind::Workloads, Some(act)) => ("perf", act),
            _ => return Err("no command saves this file".into()),
        };
        let argv = self.harness_argv(&[
            OsString::from(sub),
            OsString::from("save"),
            OsString::from(format!("--expect={}", draft.expect)),
            OsString::from(format!("--bytes={}", text.len())),
            self.target_arg(),
        ])?;
        Ok(Pending {
            act,
            argv,
            label: act.label().to_string(),
            unit: None,
            attempt: None,
            cleanup: Some(draft.tmp.clone()),
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
            stdin: Some(text.to_string()),
            accept: None,
        })
    }

    /// The Save dialog's words, by what changed (§7.2 step 4).
    pub(super) fn save_features_words(&self, p: &Pending) -> (String, Vec<String>) {
        let text = p.stdin.clone().unwrap_or_default();
        let Ok(mut new) = features::parse(
            &text,
            Path::new("features.toml"),
            &self.snapshot.ledger_rel(),
        ) else {
            return ("Save the features file?".into(), vec![]);
        };
        // The digest on record is of the files' bytes too.
        new.read_inputs(&self.config.target);
        let config = self.config.target_config().ok();
        let new_digest = config.as_ref().map(|c| features::features_digest(&new, c));
        let (old_digest, old) = match &self.snapshot.features {
            features::FeatureSnapshot::Valid { digest, features } => {
                (Some(digest.clone()), features.scenarios.as_slice())
            }
            _ => (None, &[][..]),
        };
        // The digest does not say where a file lies, and a way of the check on
        // real inputs does: the ways are compared as that check would. The
        // whole program's own flags are the same on both sides.
        let ways = |scenarios| harness_core::inputs_check::shapes(&[], scenarios).0;
        let old_ways = ways(old);
        let another_way =
            || (ways(&new.scenarios).iter()).any(|w| !old_ways.iter().any(|o| o.same_way(w)));
        let n = new.scenarios.len();
        let f = new.features.len();
        let mut body = vec![format!(
            "{n} scenario{} in {f} feature{}.",
            if n == 1 { "" } else { "s" },
            if f == 1 { "" } else { "s" }
        )];
        if new_digest.is_some() && new_digest == old_digest && another_way() {
            body.push(
                "Your scenarios run as before: no check of a piece is affected. A scenario names \
                 another place for a file beside its input now, and a check on real inputs made \
                 with the old place does not cover the new one."
                    .into(),
            );
        } else if new_digest.is_some() && new_digest == old_digest {
            body.push("Only names changed: no check result is affected.".into());
        } else if n > 0 {
            body.push(
                "From now on every Re-check runs them; checks made before show \"not checked \
                 since you changed them\" until re-checked."
                    .into(),
            );
        }
        body.push(format!(
            "Writes {}/features/features.toml — commit it with your work.",
            self.snapshot.ledger_rel()
        ));
        ("Save the features file?".into(), body)
    }

    /// The workloads Save dialog's words (docs/PERF-DESIGN.md §3.11).
    pub(super) fn save_workloads_words(&self, p: &Pending) -> (String, Vec<String>) {
        let text = p.stdin.clone().unwrap_or_default();
        let title = "Save the workloads file?".to_string();
        let Ok(new) = workloads::parse(&text, Path::new(workloads::WORKLOADS_FILE)) else {
            return (title, vec![]);
        };
        let n = new.workloads.len();
        let mut body = vec![if n == 0 {
            "No workload yet: Speed has nothing to measure until you add one.".to_string()
        } else {
            format!(
                "{n} workload{}: {}.",
                if n == 1 { "" } else { "s" },
                new.workloads
                    .iter()
                    .map(|w| w.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }];
        body.push(
            "Nothing is measured now. Rows measured before on a workload you changed read \"out \
             of date: your workload changed\" until measured again."
                .into(),
        );
        body.push(format!(
            "Writes {}/perf/workloads.toml — commit it with your work.",
            self.snapshot.ledger_rel()
        ));
        (title, body)
    }

    /// A save ended: saved → the draft goes; refused → it stays, said; refused
    /// because the file changed since the edit started → §7.2 step 5's choice
    /// (review C2: the same `--expect` could never succeed).
    /// `saved`: the text the save wrote — the draft goes only when it still
    /// holds exactly that (fix check P1: it may have moved on meanwhile).
    pub(super) fn features_save_ended(
        &mut self,
        kind: DraftKind,
        success: bool,
        saved: &str,
    ) -> Option<PathBuf> {
        let noun = kind.noun();
        if success {
            let d = self.draft(kind)?;
            if std::fs::read_to_string(&d.file).is_ok_and(|now| now == saved) {
                if d.from_proposal {
                    let origin = d.origin.clone();
                    self.remove_proposal(kind, &origin);
                }
                return self.draft_slot(kind).take().map(|d| d.tmp);
            }
            self.notice = notice(format!(
                "saved — your draft has changed since, and is kept in {} — the menu offers {}",
                d.file.display(),
                kind.continue_words()
            ));
            return None;
        }
        let d = self.draft(kind)?;
        let expect = d.expect.clone();
        let file = d.file.clone();
        let changed = self.file_digest(kind).is_some_and(|now| now != expect);
        if changed && matches!(self.mode, Mode::Normal) {
            self.editing = kind;
            let mut dialog = Dialog::new(Kind::FeaturesChanged, self.now);
            dialog.chat_rules = false;
            self.mode = Mode::Dialog(Box::new(super::Confirm {
                dialog,
                title: format!("The {noun} file changed since you started editing"),
                body: vec![
                    format!("Your draft is kept at {}.", file.display()),
                    "Edit the new file opens the file as it is now — your draft stays kept, \
                     named when you quit; Discard my draft drops it; Esc keeps it for later."
                        .into(),
                ],
                purpose: Purpose::FeaturesChanged,
            }));
            return None;
        }
        self.notice = notice(format!(
            "not saved{} — {}",
            if changed {
                format!(" (the {noun} file changed since you started editing)")
            } else {
                String::new()
            },
            self.kept_words(kind)
        ));
        None
    }

    /// The blake3 of the `kind` file's bytes now, `none` when there is none,
    /// `None` when it cannot be read.
    fn file_digest(&self, kind: DraftKind) -> Option<String> {
        let path = kind.path(&self.config);
        match harness_core::ledger::read_regular(&path, kind.max_bytes() + 1) {
            Ok(bytes) => Some(harness_core::hash::bytes_hash(&bytes)),
            Err(e) if e.is_not_found() => Some("none".into()),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_is_named_and_explained() {
        assert_eq!(features_editor(Some("code -w".into()), None), "code -w");
        assert_eq!(features_editor(Some(" ".into()), Some("vim".into())), "vim");
        assert_eq!(editor_name("\"/My Apps/ed\" -w"), "ed");
        assert_eq!(editor_name("/usr/bin/nano"), "nano");
        assert!(editor_instructions("nano").contains("Ctrl-X leaves"));
        assert!(editor_instructions("vim").contains("Press i to type"));
        assert!(editor_instructions("code").contains("Save and close"));
    }

    #[test]
    fn the_editor_opens_at_the_error_line_when_it_can() {
        let file = Path::new("/tmp/x/features.toml");
        let argv = editor_argv("nano", file, Some(7));
        assert_eq!(argv[3], OsString::from("+7"));
        assert_eq!(argv[4], file.as_os_str());
        let argv = editor_argv("code -w", file, Some(7));
        assert_eq!(argv.len(), 4, "no +N for an editor that does not take it");
        assert_eq!(
            error_line("…: not valid TOML at line 4, column 7: x"),
            Some(4)
        );
        assert_eq!(error_line("no line here"), None);
    }

    fn ok() -> std::io::Result<std::process::ExitStatus> {
        use std::os::unix::process::ExitStatusExt;
        Ok(std::process::ExitStatus::from_raw(0))
    }

    fn open_draft(app: &mut App) -> PathBuf {
        assert_eq!(app.start_features_edit(), Command::None);
        let Mode::Dialog(c) = &app.mode else {
            panic!("the editor dialog: {:?}", app.mode)
        };
        assert_eq!(c.purpose, Purpose::OpenEditor);
        assert!(
            c.title.starts_with("Open the features file in "),
            "{}",
            c.title
        );
        let confirm = match std::mem::replace(&mut app.mode, Mode::Normal) {
            Mode::Dialog(c) => *c,
            _ => unreachable!(),
        };
        match app.close_features_dialog(confirm.purpose, Choice::Run) {
            Command::EditFeatures { file, .. } => file,
            other => panic!("{other:?}"),
        }
    }

    const GOOD: &str = "schema_version = 1\n[[feature]]\nid = \"help\"\nname = \"Show the help\"\n\
                        [[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n";

    /// The Save dialog holds the edited file to the one on record by what the
    /// scenarios' files hold as well, an input's and one's beside it: a new
    /// name for a feature affects no check, another file does.
    #[test]
    fn the_save_dialog_reads_the_files_the_scenarios_name() {
        for (key, tag) in [
            ("input", "feat-save-input"),
            ("files", "feat-save-files"),
            ("both", "feat-save-both"),
        ] {
            let text = |name: &str, file: &str| {
                let gives = match key {
                    "input" => format!("args = [\"{{input}}\"]\ninput = \"{file}\""),
                    "files" => format!("args = [\"x.dict\"]\nfiles = [\"{file}\"]"),
                    _ => format!(
                        "args = [\"-D\", \"x.dict\", \"{{input}}\"]\n\
                         input = \"sample:text\"\nfiles = [\"{file}\"]"
                    ),
                };
                format!(
                    "schema_version = 1\n[[feature]]\nid = \"zip\"\nname = \"{name}\"\n\
                     [[scenario]]\nfeature = \"zip\"\nid = \"a\"\n{gives}\n"
                )
            };
            let base = crate::app::tests::app_of_without_features("targets/zopfli", tag);
            let root = base.config.target.clone();
            std::fs::create_dir_all(root.join("b")).unwrap();
            std::fs::write(root.join("b/x.dict"), "one").unwrap();
            let path = DraftKind::Features.path(&base.config);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            // What the dialog's card says when `saved` is on disk and `edited`
            // comes back from the editor.
            let said = |saved: &str, edited: &str| {
                std::fs::write(&path, saved).unwrap();
                let mut app = crate::app::tests::app_of_path(&root);
                let file = open_draft(&mut app);
                std::fs::write(&file, edited).unwrap();
                assert_eq!(app.features_edited(ok()), Command::None);
                let Purpose::Act(p) = purpose(&app) else {
                    panic!("the save dialog")
                };
                app.save_features_words(&p).1.remove(1)
            };
            const NAMES: &str = "Only names changed: no check result is affected.";
            const AGAIN: &str = "From now on every Re-check runs them; checks made before show \
                                 \"not checked since you changed them\" until re-checked.";
            let (here, gone) = ("b/x.dict", "a/x.dict");
            assert_eq!(said(&text("Zip", here), &text("Pack", here)), NAMES);
            assert_eq!(said(&text("Zip", gone), &text("Pack", gone)), NAMES);
            assert_eq!(said(&text("Zip", gone), &text("Zip", here)), AGAIN);
            assert_eq!(said(&text("Zip", here), &text("Zip", gone)), AGAIN);
            // The same bytes in another folder. A way of the check on real
            // inputs says where a file beside its input lies, never where a
            // scenario's input does; a scenario without an input makes none.
            const MOVED: &str = "Your scenarios run as before: no check of a piece is affected. A \
                                 scenario names another place for a file beside its input now, \
                                 and a check on real inputs made with the old place does not \
                                 cover the new one.";
            std::fs::create_dir_all(root.join("c")).unwrap();
            std::fs::write(root.join("c/x.dict"), "one").unwrap();
            let moved = if key == "both" { MOVED } else { NAMES };
            assert_eq!(said(&text("Zip", here), &text("Zip", "c/x.dict")), moved);
            // A place where no file is, changed to another such place: the
            // words say where the scenario looks, never that a file is there.
            assert_eq!(said(&text("Zip", gone), &text("Zip", "d/x.dict")), moved);
        }
    }

    #[test]
    fn writing_a_features_file_saves_through_the_cli_with_the_text_on_stdin() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-write");
        let file = open_draft(&mut app);
        let starter = std::fs::read_to_string(&file).unwrap();
        assert!(
            starter.contains("schema_version = 1"),
            "the starter: {starter}"
        );
        assert!(
            app.kept_paths()
                .contains(&file.parent().unwrap().to_path_buf()),
            "the draft's dir is named on quit (an editor's recovery file lands beside it)"
        );
        std::fs::write(&file, GOOD).unwrap();
        assert_eq!(app.features_edited(ok()), Command::None);
        let Mode::Dialog(c) = &app.mode else {
            panic!("the save dialog: {:?}", app.mode)
        };
        let Purpose::Act(p) = &c.purpose else {
            panic!()
        };
        assert_eq!(p.act, Act::SaveFeatures);
        assert_eq!(p.stdin.as_deref(), Some(GOOD));
        let argv = crate::app::tests::strs(&p.argv);
        assert_eq!(
            argv[..5],
            [
                crate::app::tests::HARNESS,
                "--json",
                "features",
                "save",
                "--expect=none"
            ]
        );
        assert!(argv.contains(&format!("--bytes={}", GOOD.len())));
        assert!(
            c.body
                .iter()
                .any(|l| l.starts_with("1 scenario in 1 feature")),
            "{:?}",
            c.body
        );
        // The target's file is untouched until the CLI saves it.
        assert!(
            !harness_core::features::features_path(&harness_core::ledger::Ledger::new(
                &app.config.target
            ))
            .exists()
        );
        // Saved: the draft goes.
        let tmp = app.features_draft.as_ref().unwrap().tmp.clone();
        assert_eq!(
            app.features_save_ended(DraftKind::Features, true, GOOD),
            Some(tmp)
        );
        assert!(app.features_draft.is_none());
    }

    #[test]
    fn a_draft_with_an_error_is_kept_and_offered_again_at_its_line() {
        let mut app =
            crate::app::tests::app_of_without_features("targets/zopfli", "feat-invalid-draft");
        let file = open_draft(&mut app);
        std::fs::write(&file, "schema_version = 1\n[[feature]]\nid = \n").unwrap();
        app.features_edited(ok());
        let Mode::Dialog(c) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert_eq!(c.purpose, Purpose::EditAgain);
        assert!(c.body[0].contains("at line 3"), "{:?}", c.body);
        assert_eq!(app.features_draft.as_ref().unwrap().error_line, Some(3));
        app.mode = Mode::Normal;
        match app.close_features_dialog(Purpose::EditAgain, Choice::Run) {
            Command::EditFeatures { line, .. } => assert_eq!(line, Some(3)),
            other => panic!("{other:?}"),
        }
        // Esc keeps it; the menu offers it; Discard drops it.
        app.close_features_dialog(Purpose::EditAgain, Choice::Safe);
        app.selection = crate::tree::Selection::Features;
        let labels: Vec<String> = app.menu_items().into_iter().map(|i| i.label).collect();
        assert!(
            labels.contains(&"Continue my features draft".to_string()),
            "{labels:?}"
        );
        let tmp = app.features_draft.as_ref().unwrap().tmp.clone();
        assert_eq!(app.discard_features_draft(), Command::Cleanup(tmp));
        assert!(app.features_draft.is_none());
    }

    #[test]
    fn no_change_and_a_refused_save_say_so_and_keep_what_matters() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-nochange");
        let _file = open_draft(&mut app);
        assert!(
            matches!(app.features_edited(ok()), Command::Cleanup(_)),
            "nothing to keep"
        );
        assert!(app.features_draft.is_none());
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        app.mode = Mode::Normal;
        assert_eq!(
            app.features_save_ended(DraftKind::Features, false, GOOD),
            None,
            "a refused save keeps the draft"
        );
        assert!(app.features_draft.is_some());
        assert!(
            app.notice.as_ref().unwrap().text.contains("not saved"),
            "{:?}",
            app.notice
        );
    }

    /// Close the open dialog with `choice`.
    fn close(app: &mut App, choice: Choice) -> Command {
        let confirm = match std::mem::replace(&mut app.mode, Mode::Normal) {
            Mode::Dialog(c) => *c,
            other => panic!("no dialog: {other:?}"),
        };
        app.close_dialog(confirm, choice)
    }

    fn purpose(app: &App) -> Purpose {
        match &app.mode {
            Mode::Dialog(c) => c.purpose.clone(),
            other => panic!("no dialog: {other:?}"),
        }
    }

    /// Review C1: a kept draft that comes back from the editor unchanged is
    /// the person's work — checked and offered again, never dropped.
    #[test]
    fn a_kept_draft_that_comes_back_unchanged_is_offered_again() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-kept");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        assert!(matches!(purpose(&app), Purpose::Act(p) if p.act == Act::SaveFeatures));
        // Esc on the save: kept, in the draft's own words.
        assert_eq!(close(&mut app, Choice::Safe), Command::None);
        let words = &app.notice.as_ref().unwrap().text;
        assert!(words.contains("your features draft is kept in"), "{words}");
        assert!(!words.contains("hand edit"), "{words}");
        // Continue → the editor → nothing typed.
        assert_eq!(app.start_features_edit(), Command::None);
        assert!(matches!(
            close(&mut app, Choice::Run),
            Command::EditFeatures { .. }
        ));
        app.features_draft.as_mut().unwrap().started =
            Some(Instant::now() - Duration::from_secs(5));
        assert_eq!(app.features_edited(ok()), Command::None, "never a Cleanup");
        assert!(matches!(purpose(&app), Purpose::Act(p) if p.act == Act::SaveFeatures));
        assert!(app.features_draft.is_some());
        // An editor that returns at once (a window): kept, said.
        close(&mut app, Choice::Safe);
        app.start_features_edit();
        close(&mut app, Choice::Run);
        assert_eq!(app.features_edited(ok()), Command::None);
        assert!(app.features_draft.is_some());
        let words = &app.notice.as_ref().unwrap().text;
        assert!(
            words.contains("returned at once") && words.contains("kept in"),
            "{words}"
        );
    }

    /// Review C9: a Cancel before the editor opened keeps nothing.
    #[test]
    fn a_cancel_before_the_editor_keeps_nothing() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-cancel");
        assert_eq!(app.start_features_edit(), Command::None);
        assert!(matches!(close(&mut app, Choice::Safe), Command::Cleanup(_)));
        assert!(app.features_draft.is_none());
        assert!(app.kept_paths().is_empty());
    }

    /// Review C2 / §7.2 step 5: the file changed while the person edited —
    /// the same `--expect` could never succeed, so they choose.
    #[test]
    fn a_save_refused_because_the_file_changed_offers_the_new_file() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-changed");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        close(&mut app, Choice::Run);
        // Meanwhile, someone else wrote the file.
        let path = harness_core::features::features_path(&harness_core::ledger::Ledger::new(
            &app.config.target,
        ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let theirs = GOOD.replace("Show the help", "Their help");
        std::fs::write(&path, &theirs).unwrap();
        assert_eq!(
            app.features_save_ended(DraftKind::Features, false, GOOD),
            None
        );
        assert_eq!(purpose(&app), Purpose::FeaturesChanged);
        // Edit the new file: the old draft is kept (named on quit), a new
        // one starts from their file, with its digest as --expect.
        close(&mut app, Choice::Run);
        let old_dir = file.parent().unwrap().to_path_buf();
        assert_eq!(app.kept_drafts, std::slice::from_ref(&old_dir));
        assert!(file.exists(), "the earlier draft stays");
        let d = app.features_draft.as_ref().unwrap();
        assert_ne!(d.file, file);
        assert_eq!(d.origin, theirs);
        assert_eq!(d.expect, harness_core::hash::bytes_hash(theirs.as_bytes()));
        assert!(app.kept_paths().contains(&old_dir));
        assert_eq!(purpose(&app), Purpose::OpenEditor);
        // Unchanged since the edit started: a plain refusal, said.
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-plain");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        close(&mut app, Choice::Run);
        assert_eq!(
            app.features_save_ended(DraftKind::Features, false, GOOD),
            None
        );
        assert!(matches!(app.mode, Mode::Normal));
        assert!(app
            .notice
            .as_ref()
            .unwrap()
            .text
            .starts_with("not saved — "));
    }

    /// Review C11: the loader's own words, and a line only when it has one.
    #[test]
    fn a_draft_error_is_the_loaders_words() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-words");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD.replace("[\"-h\"]", "[\"a/b\"]")).unwrap();
        app.features_edited(ok());
        let Mode::Dialog(c) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert!(!c.body[0].starts_with("invalid plan"), "{:?}", c.body);
        assert!(c.body[0].contains("is not allowed"), "{:?}", c.body);
        assert!(!c.body[1].contains("at that line"), "{:?}", c.body);
    }

    /// Review C9: the menu's Discard asks first.
    #[test]
    fn discarding_the_draft_asks_first() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-discard");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        close(&mut app, Choice::Safe);
        assert_eq!(app.ask_discard_features_draft(), Command::None);
        assert_eq!(purpose(&app), Purpose::EditAgain);
        assert_eq!(close(&mut app, Choice::Safe), Command::None);
        assert!(app.features_draft.is_some(), "Esc keeps it");
        app.ask_discard_features_draft();
        assert!(matches!(
            close(&mut app, Choice::Discard),
            Command::Cleanup(_)
        ));
        assert!(app.features_draft.is_none());
    }

    fn save_pending(app: &App) -> Pending {
        match &app.mode {
            Mode::Dialog(c) => match &c.purpose {
                Purpose::Act(p) if p.act == Act::SaveFeatures => p.clone(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    /// Fix check P1: a save the busy ledger refused is no `t` retry (its
    /// text is the draft's as it was); and a save of older text never
    /// removes a draft that moved on.
    #[test]
    fn a_busy_ledger_never_turns_a_features_save_into_a_retry() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-locked");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        let p = save_pending(&app);
        app.mode = Mode::Normal;
        // A save that could not start is not offered on `t` either (fix
        // check 2 N6).
        app.on_spawn_failed(p.clone(), "no such file");
        assert!(app.try_again.is_none(), "{:?}", app.try_again);
        assert!(app.notice.as_ref().unwrap().text.contains("draft is kept"));
        crate::app::tests::locked(&mut app, &p);
        assert!(app.try_again.is_none(), "{:?}", app.try_again);
        assert!(app.features_draft.is_some());
        std::fs::write(&file, GOOD.replace("Show the help", "Help me")).unwrap();
        assert_eq!(
            app.features_save_ended(DraftKind::Features, true, GOOD),
            None
        );
        assert!(app.features_draft.is_some(), "the newer text is kept");
        assert!(app.notice.as_ref().unwrap().text.contains("changed since"));
    }

    /// Fix check N1: Edit the new file that cannot start keeps the old
    /// draft as the one the menu offers.
    #[test]
    fn edit_the_new_file_that_cannot_start_keeps_the_old_draft() {
        let mut app =
            crate::app::tests::app_of_without_features("targets/zopfli", "feat-changed-fail");
        let file = open_draft(&mut app);
        std::fs::write(&file, GOOD).unwrap();
        app.features_edited(ok());
        close(&mut app, Choice::Run);
        let path = harness_core::features::features_path(&harness_core::ledger::Ledger::new(
            &app.config.target,
        ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, GOOD.replace("Show the help", "Theirs")).unwrap();
        app.features_save_ended(DraftKind::Features, false, GOOD);
        assert_eq!(purpose(&app), Purpose::FeaturesChanged);
        // Before the choice, the file becomes a link: the new edit cannot
        // start.
        let elsewhere = app.config.target.join("elsewhere.toml");
        std::fs::rename(&path, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        close(&mut app, Choice::Run);
        assert_eq!(app.features_draft.as_ref().unwrap().file, file);
        assert!(app.kept_drafts.is_empty());
    }

    /// Fix check N2: Esc on the Discard question keeps the draft — even one
    /// that equals where it started.
    #[test]
    fn esc_on_the_discard_question_keeps_the_draft() {
        use std::os::unix::process::ExitStatusExt;
        let mut app =
            crate::app::tests::app_of_without_features("targets/zopfli", "feat-discard-esc");
        let _file = open_draft(&mut app);
        // The editor failed: the untouched draft is kept.
        app.features_edited(Ok(std::process::ExitStatus::from_raw(1 << 8)));
        assert!(app.features_draft.is_some());
        app.ask_discard_features_draft();
        assert_eq!(close(&mut app, Choice::Safe), Command::None);
        assert!(app.features_draft.is_some());
    }

    #[test]
    fn a_symlinked_features_dir_is_refused_before_anything() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-symlink");
        let elsewhere = app.config.target.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, app.config.target.join("migration/features"))
            .unwrap();
        assert_eq!(app.start_features_edit(), Command::None);
        assert!(app.features_draft.is_none());
        assert!(app.notice.as_ref().unwrap().text.contains("symlink"));
    }

    /// The workloads file goes through the same flow: its starter, its
    /// reader's line, `perf save` with the text on stdin.
    #[test]
    fn the_workloads_file_is_written_through_the_same_flow() {
        let mut app = crate::app::tests::app_of("targets/zopfli", "workloads-write");
        assert_eq!(app.start_edit(DraftKind::Workloads), Command::None);
        let Mode::Dialog(c) = &app.mode else {
            panic!("the editor dialog: {:?}", app.mode)
        };
        assert!(
            c.title.starts_with("Open the workloads file in "),
            "{}",
            c.title
        );
        assert!(
            c.body[0].contains("migration/perf/workloads.toml"),
            "{:?}",
            c.body
        );
        let confirm = match std::mem::replace(&mut app.mode, Mode::Normal) {
            Mode::Dialog(c) => *c,
            _ => unreachable!(),
        };
        let file = match app.close_features_dialog(confirm.purpose, Choice::Run) {
            Command::EditFeatures { file, .. } => file,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            harness_core::perf::workloads::STARTER
        );
        assert!(file
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(WORKLOADS_DRAFT_DIR_PREFIX));
        assert!(app.features_draft.is_none(), "the features draft is apart");
        // A rule broken: its line, Edit again opens there.
        std::fs::write(&file, "schema_version = 1\n[[workload]]\nid = \"W\"\n").unwrap();
        assert_eq!(app.features_edited(ok()), Command::None);
        let Mode::Dialog(c) = &app.mode else {
            panic!("the error dialog: {:?}", app.mode)
        };
        assert_eq!(c.title, "Your workloads file has an error");
        assert!(c.body[0].contains("line 3, column 6"), "{:?}", c.body);
        assert_eq!(app.workloads_draft.as_ref().unwrap().error_line, Some(3));
        app.mode = Mode::Normal;
        // Valid: the save's dialog and argv.
        let good = "schema_version = 1\n[[workload]]\nid = \"help\"\nargs = [\"-h\"]\n";
        std::fs::write(&file, good).unwrap();
        assert_eq!(app.features_edited(ok()), Command::None);
        let Mode::Dialog(c) = &app.mode else {
            panic!("the save dialog: {:?}", app.mode)
        };
        let Purpose::Act(p) = &c.purpose else {
            panic!()
        };
        assert_eq!(p.act, Act::SaveWorkloads);
        assert_eq!(c.title, "Save the workloads file?");
        assert!(
            c.body.iter().any(|l| l == "1 workload: help."),
            "{:?}",
            c.body
        );
        let argv = crate::app::tests::strs(&p.argv);
        assert_eq!(
            argv[..5],
            [
                crate::app::tests::HARNESS,
                "--json",
                "perf",
                "save",
                "--expect=none"
            ]
        );
        assert!(argv.contains(&format!("--bytes={}", good.len())));
        // Refused: the draft stays, named with its own words.
        assert_eq!(
            app.features_save_ended(DraftKind::Workloads, false, good),
            None
        );
        assert!(
            app.notice
                .as_ref()
                .is_some_and(|n| n.text.contains("Continue my workloads draft")),
            "{:?}",
            app.notice
        );
        // Saved: it goes.
        let tmp = app.workloads_draft.as_ref().unwrap().tmp.clone();
        assert_eq!(
            app.features_save_ended(DraftKind::Workloads, true, good),
            Some(tmp.clone())
        );
        assert!(app.workloads_draft.is_none());
        let _ = std::fs::remove_dir_all(tmp);
    }
}
