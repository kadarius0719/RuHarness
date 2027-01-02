//! The Project view's state and acts (docs/PROJECT-MAP-DESIGN.md §3.7; pass
//! 3 of docs/reviews/2026-10-18-cockpit-usability-critique.md): on a project
//! with no root `harness.toml` the cockpit opens on the project — its left
//! pane the rows of what the map found, its right pane the project in words
//! — with the same menus, dialogs, activity details and keys as a tool's
//! screen. Map, Ask and Accept run `harness project …` through the cockpit's
//! own armed dialog; Accept's held choices are picked in a menu, one per
//! held set, first. An accepted tool opens from its row ("Open tool"), and
//! its screen keeps a row back here.

use super::{notice, os, Act, App, Config, Focus, Menu, Mode, Pending};
use crate::menu::{item, Action, Item};
use crate::next::Advice;
use crate::project::{self, Group, MapView, Offered, State};
use crate::tree::{Row, RowKind, Selection};
use harness_core::text::safe_line;
use std::collections::BTreeMap;
use std::path::Path;

/// The Project view's Next step when more than one program could be the
/// one to move, or none is outside the folded groups: the person picks it,
/// and Space only says so.
pub const PICK_PROGRAM: &str = "Pick the program to move: ↑↓ to choose, then Space";

/// Accept `o`, in the Next step's words, with why for the menu.
fn accept_advice(o: &Offered) -> Advice {
    let (text, why) = match o.state {
        State::Held => (
            format!("Accept {} — it asks for the file", safe_line(&o.id)),
            "it needs a decision",
        ),
        State::Linked => (format!("Accept {}", safe_line(&o.id)), "it links"),
        _ => (format!("Accept {}", safe_line(&o.id)), "it compiles"),
    };
    Advice {
        text,
        action: Some(Action::AcceptProgram {
            id: o.id.clone(),
            run_name: false,
        }),
        reason: Some(why.to_string()),
        ..Advice::default()
    }
}

/// Why a program that builds as it is can be accepted, after its id on the
/// Next line: nothing said how the project is built, and the map built it
/// with none of the project's own settings (the whole line fits 80
/// columns).
pub const AS_IT_BUILDS: &str = "it builds without your project's settings";

/// The Accept dialog's line for a program that builds as it is: the
/// trade-off in plain words, and the way out when it is the wrong one.
pub const ACCEPT_AS_IT_BUILDS: &str = "It was built without your project's settings (no -D or -I \
     flags): accepting it records that your build needs none. If it needs some, choose Say how \
     the project is built first.";

/// What the Accept dialog adds to "It writes:" for a program that builds as
/// it is: the build dialog's own statement, and the map under it.
pub const AS_IT_BUILDS_WRITES: &str = "migration/map/config.toml, saying the build adds no \
     flags, with the map it made again under it";

/// Accept `o`, which builds as it is ([`App::builds_as_it_is`]): the Next
/// line says so honestly; its card says what to do if the build needs
/// settings.
fn accept_as_it_builds(o: &Offered) -> Advice {
    Advice {
        text: format!("Accept {} — {AS_IT_BUILDS}", safe_line(&o.id)),
        action: Some(Action::AcceptProgram {
            id: o.id.clone(),
            run_name: false,
        }),
        reason: Some("it builds as it is".to_string()),
        ..Advice::default()
    }
}

/// What the Project view knows of the project.
#[derive(Debug, Clone)]
pub struct ProjectState {
    /// The Project view is shown (else a tool's screen is, with its row
    /// back here).
    pub shown: bool,
    /// The map as last read: none yet, or why it cannot be read.
    pub map: Result<Option<MapView>, String>,
    /// The accepted tools, by id.
    pub tools: Vec<String>,
    /// The model's advice on the held sets, by set.
    pub advice: BTreeMap<String, project::Advice>,
    /// The chat pane is wanted (on the Project view and the tools'
    /// screens alike).
    pub chat_wanted: bool,
    /// Accept's picker, while it asks.
    pub pick: Option<Pick>,
    /// The model's labels of the map's programs, by id.
    pub labels: BTreeMap<String, project::Label>,
    /// `migration/map/config.toml` says another configuration than the one
    /// the map was made under: the map does not use it yet (Map the project
    /// again does).
    pub config_newer: bool,
    /// The tool an Accept just made, until it is opened: the Next step.
    pub just_accepted: Option<String>,
    /// Each accepted tool's progress, read cheaply from its ledger (its plan
    /// and attempt records) when the project is read (fix pass, item 4).
    pub progress: BTreeMap<String, ToolProgress>,
    /// How each accepted tool's program is run, from its configuration
    /// (its whole-program check on or off), when it could be read.
    pub runs: BTreeMap<String, super::typed_ask::ToolRun>,
}

/// What one read finds of the project itself. It reaches the screens only
/// through [`ProjectState::takes_project`], which takes it apart whole: a
/// value added here that no screen takes does not compile.
#[derive(Debug, Clone)]
pub struct ProjectNow {
    map: Result<Option<MapView>, String>,
    tools: Vec<String>,
    advice: BTreeMap<String, project::Advice>,
    labels: BTreeMap<String, project::Label>,
    config_newer: bool,
}

impl ProjectNow {
    /// Read under `root`.
    pub(super) fn read(root: &Path) -> ProjectNow {
        let map = project::read_map(root);
        let (advice, labels) = match &map {
            Ok(Some(m)) => (project::read_advice(root, m), project::read_labels(root, m)),
            _ => (BTreeMap::new(), BTreeMap::new()),
        };
        let config_newer = map.as_ref().ok().and_then(Option::as_ref).is_some_and(|m| {
            let (digest, guessed) = &m.made_from;
            harness_oracle::projectmap::config::says_otherwise(root, digest, *guessed, m.proposed)
        });
        ProjectNow {
            map,
            tools: harness_core::config::mapped_tools(root),
            advice,
            labels,
            config_newer,
        }
    }
}

/// What one read finds of one accepted tool: how its program is run, and its
/// pieces; each, or why it cannot be read. Taken whole, as [`ProjectNow`] is,
/// by [`ProjectState::takes_tool`].
#[derive(Debug, Clone)]
pub struct ToolNow {
    run: Result<super::typed_ask::ToolRun, String>,
    progress: Result<ToolProgress, String>,
}

impl ToolNow {
    /// Read tool `id` under `root`.
    pub(super) fn read(root: &Path, id: &str) -> ToolNow {
        ToolNow {
            run: super::typed_ask::ToolRun::read(root, id),
            progress: ToolProgress::read(root, id),
        }
    }
}

/// What a good read brings of the project while a tool of it is open: the
/// same two as the Project view's own refresh ([`ProjectState::reads`]).
#[derive(Debug, Clone)]
pub struct OpenNow {
    project: ProjectNow,
    id: String,
    tool: ToolNow,
}

impl OpenNow {
    /// Read the project at `root` and its open tool `id`; `Err` when a file
    /// of the tool cannot be read.
    pub fn read(root: &Path, id: &str) -> Result<OpenNow, String> {
        let tool = ToolNow::read(root, id);
        if let Err(why) = &tool.run {
            return Err(why.clone());
        }
        if let Err(why) = &tool.progress {
            return Err(why.clone());
        }
        Ok(OpenNow {
            project: ProjectNow::read(root),
            id: id.to_string(),
            tool,
        })
    }
}

/// An accepted tool's progress, as its card and the project's Next say it:
/// its pieces, how many are done, how many wait for the person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolProgress {
    /// It has a plan.
    pub planned: bool,
    /// Its pieces (blocked ones left out).
    pub pieces: usize,
    /// Of them, done (verified or merged).
    pub done: usize,
    /// Of the done, those whose last check was made elsewhere
    /// (it came with the adopted folder): in Rust, to re-check here.
    pub not_here: usize,
    /// Of them, with a green try that waits for Accept.
    pub accept: usize,
    /// Of them, with a try that waits for an answer.
    pub answer: usize,
    /// Of them, the piece holding main while another piece is still C: it
    /// moves last (a piece that calls others moves,
    /// docs/BEYOND-LEAVES-DESIGN.md §5). Once every other piece is done it
    /// is counted as any piece is.
    pub moves_last: usize,
    /// Of them, the pieces no test program can check (asked for one, the
    /// model answered that none can): they stay C too
    /// ([`harness_core::status::no_test_possible`]).
    pub no_test: usize,
    /// The person's features file is written.
    pub features: bool,
    /// The pieces with a question open, whatever their state (one in Rust or
    /// set aside too): a try of the Rust or of the test program waits for an
    /// answer. Accepting the program again would leave that answer without a
    /// home.
    pub questions: usize,
}

impl ToolProgress {
    /// Read from `migration/tools/<id>/`: its plan's statuses and its
    /// attempt records (no hashing: a cheap look, as the card needs). `Err`
    /// when its plan is there and cannot be read.
    pub fn read(root: &Path, id: &str) -> Result<ToolProgress, String> {
        let dir = root.join("migration/tools").join(id);
        let file = dir.join("plan.toml");
        if std::fs::symlink_metadata(&file).is_err() {
            return Ok(ToolProgress::default());
        }
        let plan = harness_core::plan::Plan::load(&file).map_err(|e| e.to_string())?;
        let mut p = ToolProgress {
            planned: true,
            features: dir
                .join(harness_core::features::FEATURES_DIR)
                .join(harness_core::features::FEATURES_FILE)
                .is_file(),
            ..ToolProgress::default()
        };
        // The piece holding main moves last: while any other piece is not
        // done (one set aside included, but for a unit that is no piece of
        // the program, as `harness migrate` counts them).
        // A cheap look: the whole-program check is the tool's own card's to
        // say.
        let none =
            harness_core::program::no_pieces(&harness_core::ledger::Ledger::at(root, &dir), &plan);
        let others_done = plan.units.iter().all(|u| {
            u.holds_main()
                || none.contains(&u.id)
                || matches!(u.status.as_str(), "verified" | "merged")
        });
        let ledger = harness_core::ledger::Ledger::at(root, &dir);
        for u in &plan.units {
            let unit = dir.join("units").join(&u.id);
            let rust = records_in(&unit.join("attempts"));
            let tests = records_in(&unit.join("driver-attempts"));
            let waiting = (rust.iter().chain(&tests)).filter(|r| r.outcome == "in-progress");
            if waiting.count() > harness_core::waiting::left_of(&ledger, &rust, &tests).len() {
                p.questions += 1;
            }
            if u.status.as_str() == "blocked" {
                continue;
            }
            p.pieces += 1;
            if matches!(u.status.as_str(), "verified" | "merged") {
                p.done += 1;
                // Its last check came with the adopted folder (fix 5 of the
                // newcomer walk): in Rust, to re-check here.
                let verdict =
                    harness_core::ledger::Ledger::at(root, &dir).verdict_latest_path(&u.id);
                if harness_core::adopt::made_before_adoption(root, &verdict) {
                    p.not_here += 1;
                }
                continue;
            }
            if u.holds_main() && !others_done {
                p.moves_last += 1;
                continue;
            }
            if harness_core::status::no_test_possible_in(
                &harness_core::ledger::Ledger::at(root, &dir),
                &plan,
                u,
            ) {
                p.no_test += 1;
                continue;
            }
            let left = harness_core::waiting::left_of(&ledger, &rust, &[]);
            let open = (rust.iter()).filter(|r| r.outcome == "in-progress").count();
            if open > left.len() {
                p.answer += 1;
            } else if rust.iter().any(|r| r.outcome == "green" && !r.promoted) {
                p.accept += 1;
            }
        }
        Ok(p)
    }

    /// Something waits for the person in it.
    pub fn waiting(&self) -> bool {
        self.accept + self.answer > 0
    }

    /// Its pieces that can move (those that stay C left out).
    pub fn movable(&self) -> usize {
        self.pieces.saturating_sub(self.moves_last + self.no_test)
    }

    /// Every piece that can move is done.
    pub fn moved(&self) -> bool {
        self.planned && self.done >= self.movable()
    }

    /// Its progress in the state word's place on its row: `not scanned
    /// yet`, `2/4 in Rust`, `done`.
    pub fn row_word(&self) -> String {
        if !self.planned {
            "not scanned yet".into()
        } else if self.moved() && self.not_here > 0 {
            "to re-check here".into()
        } else if self.moved() {
            "done".into()
        } else {
            format!("{}/{} in Rust", self.done, self.movable())
        }
    }

    /// What it still needs, most first, for the project's Next: `None`
    /// when it is as far as this version goes (its features written).
    pub fn to_do(&self) -> Option<(u8, String)> {
        if !self.planned {
            Some((0, "not scanned yet".into()))
        } else if self.not_here > 0 {
            let n = self.not_here;
            Some((
                1,
                format!("{n} piece{} to re-check", if n == 1 { "" } else { "s" }),
            ))
        } else if !self.moved() {
            let left = self.movable() - self.done;
            Some((
                1,
                format!("{left} piece{} to move", if left == 1 { "" } else { "s" }),
            ))
        } else if !self.features {
            Some((2, "its features are not written".into()))
        } else {
            None
        }
    }

    /// In words: "3 pieces · 1 done · 1 waits for your Accept".
    pub fn words(&self) -> String {
        if !self.planned {
            return "not scanned and planned yet".into();
        }
        let mut parts = vec![format!(
            "{} piece{}",
            self.pieces,
            if self.pieces == 1 { "" } else { "s" }
        )];
        if self.done > 0 && self.not_here > 0 {
            // As the tool's own header counts them (fix 5 of the newcomer
            // walk): in Rust, its checks not made on this computer.
            parts.push(if self.not_here >= self.done {
                format!("{} in Rust, to re-check here", self.done)
            } else {
                format!("{} in Rust, {} to re-check here", self.done, self.not_here)
            });
        } else if self.done > 0 {
            parts.push(format!("{} done", self.done));
        }
        if self.accept > 0 {
            parts.push(format!("{} waits for your Accept", self.accept));
        }
        if self.answer > 0 {
            parts.push(format!("{} waits for your answer", self.answer));
        }
        if self.moves_last > 0 {
            // The piece holding main, which moves last.
            parts.push(format!(
                "{} {} last (the program's start)",
                self.moves_last,
                if self.moves_last == 1 {
                    "moves"
                } else {
                    "move"
                }
            ));
        }
        if self.no_test > 0 {
            // No test program can check it: it stays C too.
            parts.push(format!(
                "{} {} C (no test found)",
                self.no_test,
                if self.no_test == 1 { "stays" } else { "stay" }
            ));
        }
        parts.join(" · ")
    }
}

/// The records of the tries in `dir`, a piece's folder of them (a thousand at
/// most).
fn records_in(dir: &Path) -> Vec<harness_core::attempts::AttemptRecord> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    (entries.flatten().take(1000))
        .filter_map(|e| harness_core::attempts::AttemptRecord::load(&e.path()).ok())
        .collect()
}

/// An accept again, asked from the run dialog, whose file the person chose is
/// no longer one of the choices: they choose again first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Again {
    /// The flags typed.
    pub flags: String,
    /// The program's run name.
    pub run_name: String,
    /// The files chosen before, no longer there to choose.
    pub gone: Vec<String>,
}

/// Accept's picker in progress: the held sets answered so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pick {
    /// The program or library accepted.
    pub id: String,
    /// The definers kept so far (indexes).
    pub kept: Vec<String>,
    /// The sets answered so far.
    pub asked: Vec<String>,
    /// The `--keep` values so far, each file by its path (`d1=src/b.c`): its
    /// number is another file's once the map is made again.
    pub keeps: Vec<String>,
    /// A run name of the person's is typed before the dialog.
    pub run_name: bool,
    /// Accepted again from the run dialog.
    pub again: Option<Again>,
}

impl ProjectState {
    /// The project at `root` as it stands: its map, its tools, the advice.
    pub fn read(root: &Path) -> ProjectState {
        let mut p = ProjectState {
            shown: true,
            map: Ok(None),
            tools: Vec::new(),
            advice: BTreeMap::new(),
            chat_wanted: false,
            pick: None,
            labels: BTreeMap::new(),
            config_newer: false,
            just_accepted: None,
            progress: BTreeMap::new(),
            runs: BTreeMap::new(),
        };
        p.reads(root);
        p
    }

    /// Read it all again: the project, then every tool of it.
    fn reads(&mut self, root: &Path) {
        self.takes_project(ProjectNow::read(root));
        self.progress.clear();
        self.runs.clear();
        for id in self.tools.clone() {
            self.takes_tool(&id, ToolNow::read(root, &id));
        }
    }

    /// The project is what `now` found. Whether that is something new.
    pub(super) fn takes_project(&mut self, now: ProjectNow) -> bool {
        let ProjectNow {
            map,
            tools,
            advice,
            labels,
            config_newer,
        } = now;
        let new = self.map != map
            || self.tools != tools
            || self.advice != advice
            || self.labels != labels
            || self.config_newer != config_newer;
        self.map = map;
        self.tools = tools;
        self.advice = advice;
        self.labels = labels;
        self.config_newer = config_newer;
        new
    }

    /// Tool `id` is what `now` found: how its program is run is not known
    /// while its file cannot be read. Whether that is something new.
    pub(super) fn takes_tool(&mut self, id: &str, now: ToolNow) -> bool {
        let ToolNow { run, progress } = now;
        let (run, progress) = (run.ok(), progress.unwrap_or_default());
        let new = self.runs.get(id) != run.as_ref()
            || self.progress.get(id).cloned().unwrap_or_default() != progress;
        match run {
            Some(run) => self.runs.insert(id.to_string(), run),
            None => self.runs.remove(id),
        };
        self.progress.insert(id.to_string(), progress);
        new
    }

    /// The map, when one was read.
    pub fn map(&self) -> Option<&MapView> {
        self.map.as_ref().ok().and_then(Option::as_ref)
    }
}

fn heading(text: String) -> Row {
    Row {
        depth: 0,
        kind: RowKind::Heading(text),
        expandable: false,
        open: false,
    }
}

/// A group's heading and its counts ("Programs (3) · 1 accepted · 2 need a
/// decision") when the whole of it fits the tree's `width` on one line (0:
/// not drawn yet), else the heading alone: a second line would read as a
/// row.
fn headings(head: String, counts: &[String], width: usize) -> Vec<Row> {
    let full = std::iter::once(head.clone())
        .chain(counts.iter().cloned())
        .collect::<Vec<_>>()
        .join(" · ");
    if width == 0 || full.chars().count() <= width {
        vec![heading(full)]
    } else {
        vec![heading(head)]
    }
}

/// Why the person is asked to choose a file again: those they chose before.
pub(super) fn gone_words(gone: &[String]) -> String {
    let files: Vec<String> = gone.iter().map(|g| safe_line(g)).collect();
    match files.as_slice() {
        [one] => format!("{one}, which you chose before, is no longer one of the files to keep."),
        many => format!(
            "{}, which you chose before, are no longer among the files to keep.",
            many.join(" and ")
        ),
    }
}

/// A count in words: "1 needs a decision", "2 need a decision".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A file holding a `main` that did not compile: a program's row.
fn failed(depth: usize, path: &str) -> Row {
    Row {
        depth,
        kind: RowKind::Failed(Selection::NotCompiled(path.to_string())),
        expandable: false,
        open: false,
    }
}

fn node(depth: usize, sel: Selection) -> Row {
    Row {
        depth,
        kind: RowKind::Node(sel),
        expandable: false,
        open: false,
    }
}

impl App {
    /// The cockpit on the project at `config.target` (no root
    /// `harness.toml`), opened on its Project view.
    pub fn new_project(config: Config) -> App {
        let read = crate::load::Read::empty(&config.target);
        let mut app = App::new(config, read);
        app.project = Some(ProjectState::read(&app.config.target));
        app.selection = Selection::MapProject;
        app.rebuild_rows();
        app.select_first_project_row();
        app.select_work_row();
        app
    }

    /// On opening, where the work is: the accepted tool's row (the most
    /// advanced when there are several), its group opened when it sits in
    /// one (the copy of cmark, 2026-12-14: the view opened on a program
    /// that did not link while the work was in the tool).
    fn select_work_row(&mut self) {
        let Some(p) = &self.project else {
            return;
        };
        let key = |id: &String| {
            let pr = p.progress.get(id).cloned().unwrap_or_default();
            (pr.planned, pr.moved(), pr.done, pr.pieces)
        };
        let Some(id) = p.tools.iter().max_by_key(|id| key(id)).cloned() else {
            return;
        };
        self.reveal_project_row(&Selection::Program(id.clone()));
        self.rebuild_rows();
        if let Some(sel) = [Selection::Program(id.clone()), Selection::Tool(id)]
            .into_iter()
            .find(|sel| crate::tree::row_of(&self.rows, sel).is_some())
        {
            self.selection = sel;
        }
    }

    /// A tool's screen opened on a project (`--tool`, or its only tool):
    /// its first row goes back to the Project view.
    pub fn join_project(&mut self) {
        let mut p = ProjectState::read(&self.config.target);
        p.shown = false;
        self.project = Some(p);
        self.rebuild_rows();
    }

    /// The Project view is shown.
    pub fn in_project_view(&self) -> bool {
        self.project.as_ref().is_some_and(|p| p.shown)
    }

    /// The chat pane on or off (`--chat`): on the Project view too, where
    /// the chat answers the map's open question (docs/CHAT-PANE-DESIGN.md
    /// §3.6) with no tool open.
    pub fn set_chat(&mut self, on: bool) {
        if let Some(p) = self.project.as_mut() {
            p.chat_wanted = on;
        }
        self.chat_on = on;
    }

    /// The map's program or library `id`.
    pub fn project_offered(&self, id: &str) -> Option<&Offered> {
        self.project.as_ref()?.map()?.get(id)
    }

    /// The accepted tools.
    pub fn project_tools(&self) -> &[String] {
        self.project.as_ref().map_or(&[], |p| p.tools.as_slice())
    }

    /// The Project view's map, when one was read.
    pub fn project_map(&self) -> Option<&MapView> {
        self.project.as_ref()?.map()
    }

    /// Read the map and the tools again; the selection stays when its row
    /// does, else the first row.
    pub fn reload_project(&mut self) {
        let Some(p) = self.project.as_mut() else {
            return;
        };
        p.reads(&self.config.target);
        p.pick = None;
        // The tool just accepted stays the Next step while it is a tool.
        if p.just_accepted
            .as_ref()
            .is_some_and(|id| !p.tools.contains(id))
        {
            p.just_accepted = None;
        }
        self.rebuild_rows();
        if crate::tree::row_of(&self.rows, &self.selection).is_none() {
            // A row folded away is shown again (its group opened).
            let sel = self.selection.clone();
            self.reveal_project_row(&sel);
            self.rebuild_rows();
        }
        if crate::tree::row_of(&self.rows, &self.selection).is_none() {
            self.select_first_project_row();
        }
    }

    /// What a read found of the project and its open tool is what the screens
    /// go by, whoever changed it (a command in another terminal too). Whether
    /// that is something new.
    pub(super) fn takes(&mut self, now: OpenNow) -> bool {
        let Some(p) = self.project.as_mut() else {
            return false;
        };
        let project = p.takes_project(now.project);
        p.takes_tool(&now.id, now.tool) || project
    }

    fn select_first_project_row(&mut self) {
        if let Some(sel) = self.rows.iter().find_map(|r| r.selection().cloned()) {
            self.selection = sel;
        }
        self.scroll = 0;
        self.link = None;
    }

    /// The Project view's rows (§9.3 of the cockpit design: one list): one
    /// row "Map the project" before a map (or when the map is unreadable or
    /// offers nothing); after a map the heading with its counts, one row
    /// per program — an accepted program's row is its tool's row — then the
    /// libraries when there are any. A tool the map does not name keeps a
    /// row of its own.
    pub(crate) fn project_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let Some(p) = &self.project else {
            return rows;
        };
        let width = self.layout.tree_width;
        let map = p.map();
        if map.is_none_or(|m| m.offered.is_empty() && m.not_compiled.is_empty()) {
            rows.push(node(0, Selection::MapProject));
        }
        // Tools the map does not name (or no map is read).
        let others: Vec<&String> = p
            .tools
            .iter()
            .filter(|id| map.is_none_or(|m| m.get(id).is_none()))
            .collect();
        let Some(m) = map else {
            if !others.is_empty() {
                rows.extend(headings(format!("Tools ({})", others.len()), &[], width));
                rows.extend(
                    others
                        .iter()
                        .map(|id| node(0, Selection::Tool((*id).clone()))),
                );
            }
            return rows;
        };
        let likely = m.group(Group::Likely);
        // The likely programs, open: the heading with its counts, then
        // each row as it always was.
        if likely.program_count() + others.len() > 0 {
            rows.extend(headings(
                format!("Programs ({})", likely.program_count() + others.len()),
                &self.group_counts(&likely, others.len(), false),
                width,
            ));
        }
        for o in &likely.programs {
            rows.push(node(0, Selection::Program(o.id.clone())));
        }
        for id in others {
            rows.push(node(0, Selection::Tool(id.clone())));
        }
        for path in &likely.not_compiled {
            rows.push(failed(0, path));
        }
        // The project's own tests, examples and benchmarks: one row each,
        // folded until opened, its rows indented under it.
        for g in Group::FOLDED {
            let view = m.group(g);
            if view.is_empty() {
                continue;
            }
            let sel = Selection::ProjectGroup(g);
            let open = self.expansion.is_open(&sel);
            rows.push(Row {
                depth: 0,
                kind: RowKind::Node(sel),
                expandable: true,
                open,
            });
            if open {
                for o in &view.programs {
                    rows.push(node(1, Selection::Program(o.id.clone())));
                }
                for path in &view.not_compiled {
                    rows.push(failed(1, path));
                }
                for o in &view.libraries {
                    rows.push(node(1, Selection::Program(o.id.clone())));
                }
            }
        }
        if !likely.libraries.is_empty() {
            rows.extend(headings(
                format!("Libraries ({})", likely.libraries.len()),
                &[],
                width,
            ));
            for o in &likely.libraries {
                rows.push(node(0, Selection::Program(o.id.clone())));
            }
        }
        rows
    }

    /// The Project view's group that starts open: the first folded group
    /// that holds anything, when the map found no likely program (and no
    /// tool it does not name).
    pub(crate) fn project_open_group(&self) -> Option<Group> {
        let p = self.project.as_ref()?;
        let m = p.map()?;
        let others = p.tools.iter().any(|id| m.get(id).is_none());
        if others || m.group(Group::Likely).program_count() > 0 {
            return None;
        }
        Group::FOLDED.into_iter().find(|g| !m.group(*g).is_empty())
    }

    /// The group a Project view row is in — a program's or a library's, a
    /// file's that did not compile — by the map's one rule (`None` for any
    /// other row).
    pub fn project_group_of(&self, sel: &Selection) -> Option<Group> {
        let m = self.project_map()?;
        match sel {
            Selection::Program(id) => m.get(id).map(Offered::group),
            Selection::NotCompiled(path) => Some(Group::of_path(path)),
            _ => None,
        }
    }

    /// Open the folded group `sel` is in, so that its row shows: a Next
    /// step, a jump or a re-read never selects a row folded away.
    pub(crate) fn reveal_project_row(&mut self, sel: &Selection) {
        if let Some(g) = self.project_group_of(sel).filter(|g| *g != Group::Likely) {
            self.expansion.set(&Selection::ProjectGroup(g), true);
        }
    }

    /// A group's counts by state, in words ("1 accepted", "2 need a
    /// decision", "20 link", "21 did not compile", "2 did not link"), with
    /// `others` tools the map does not name among the accepted; with
    /// `every`, the fuzzers, drivers and incomplete ones too, so that the
    /// counts add up to the group's programs.
    pub(crate) fn group_counts(
        &self,
        view: &project::GroupView<'_>,
        others: usize,
        every: bool,
    ) -> Vec<String> {
        let tools = self.project_tools();
        let accepted = |o: &Offered| tools.contains(&o.id);
        let by = |f: &dyn Fn(&Offered) -> bool| view.programs.iter().filter(|o| f(o)).count();
        let state = |s: State| by(&|o| !accepted(o) && o.state == s);
        let n_accepted = by(&|o| accepted(o)) + others;
        let n_not_compiled = state(State::DidNotCompile) + view.not_compiled.len();
        let mut counts = vec![
            (n_accepted, count(n_accepted, "accepted", "accepted")),
            (
                state(State::Held),
                count(state(State::Held), "needs a decision", "need a decision"),
            ),
            (
                state(State::Linked),
                count(state(State::Linked), "links", "link"),
            ),
            (
                n_not_compiled,
                count(n_not_compiled, "did not compile", "did not compile"),
            ),
            (
                state(State::DidNotLink),
                count(state(State::DidNotLink), "did not link", "did not link"),
            ),
        ];
        if every {
            counts.extend([
                (
                    state(State::Fuzzer),
                    count(state(State::Fuzzer), "is a fuzzer", "are fuzzers"),
                ),
                (
                    state(State::Driver),
                    count(
                        state(State::Driver),
                        "is a fuzzing driver",
                        "are fuzzing drivers",
                    ),
                ),
                (
                    state(State::Incomplete),
                    count(state(State::Incomplete), "is incomplete", "are incomplete"),
                ),
            ]);
        }
        counts
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(_, words)| words)
            .collect()
    }

    /// The project's Next step, from its state: no map → Map; a guess →
    /// state the build or Ask for a proposal; a held choice → pick it in
    /// Accept; a program ready → Accept it; a tool → open it. Its words
    /// are one line (§9.3 of the cockpit design): "<verb phrase> — <key>";
    /// the menu's reason is the verb phrase.
    pub fn project_next(&self) -> Option<Advice> {
        let p = self.project.as_ref()?;
        let say = |text: String, why: &str, action: Option<Action>| {
            Some(Advice {
                text,
                action,
                reason: Some(why.to_string()),
                ..Advice::default()
            })
        };
        // The step lives on a program's (or a tool's) row: Space goes there.
        let row = |id: &str| {
            if self.project_map().is_some_and(|m| m.get(id).is_some()) {
                Selection::Program(id.to_string())
            } else {
                Selection::Tool(id.to_string())
            }
        };
        // A command was refused because the results were made elsewhere:
        // nothing else runs until the folder is adopted.
        if self.not_adopted.is_some() {
            return say(
                "Adopt this folder — its results were made elsewhere".into(),
                "its results were made elsewhere",
                Some(Action::Adopt),
            );
        }
        // A hand-off's pause: the person's answer is what comes next.
        if let Some((act, words)) = &self.project_waiting {
            return say(
                words.clone(),
                "a model's answer is awaited",
                Some(Action::Project(*act)),
            );
        }
        let m = match &p.map {
            Err(_) => {
                return say(
                    "Map the project again — the map could not be read".into(),
                    "the map could not be read",
                    Some(Action::Project(project::Act::Map)),
                )
            }
            Ok(None) => {
                return say(
                    "Map the project".into(),
                    "nothing is mapped yet",
                    Some(Action::Project(project::Act::Map)),
                )
            }
            Ok(Some(m)) => m,
        };
        // Right after an Accept, the new tool first, before any other
        // program's held choice.
        if let Some(id) = &p.just_accepted {
            // Its whole-program check left off: how it is run comes first.
            if self.run_with_off(id) {
                return say(
                    super::typed_ask::run_step(id),
                    self.run_with_why(id),
                    Some(Action::RunWith(id.clone())),
                )
                .map(|a| a.at(row(id)));
            }
            return say(
                format!("Open tool {}", safe_line(id)),
                "it was just accepted",
                Some(Action::OpenTool(id.clone())),
            )
            .map(|a| a.at(row(id)));
        }
        // The program the cursor is on, when it can be accepted: Accept it
        // (the cold walk on cJSON, 2026-12-14: Next named a test program
        // while the person's own program was selected). A map the build
        // configuration is newer than is made again first.
        if !p.config_newer {
            if let Some(a) = self.selected_accept(m) {
                return Some(a);
            }
        }
        // Work waiting in a tool comes before a new program (fix pass,
        // item 4).
        if let Some((id, pr)) = p.progress.iter().find(|(_, pr)| pr.waiting()) {
            let what = if pr.accept > 0 {
                "Rust waits for your Accept"
            } else {
                "a try waits for your answer"
            };
            return say(
                format!("Open tool {} — {what}", safe_line(id)),
                what,
                Some(Action::OpenTool(id.clone())),
            )
            .map(|a| a.at(row(id)));
        }
        // A configuration written since the map: the map does not use it
        // until it is made again.
        if p.config_newer {
            return say(
                "Map the project again".into(),
                "the build configuration is newer than the map",
                Some(Action::Project(project::Act::Map)),
            );
        }
        // No program compiled because a header is not in the project: no
        // flag helps, so the configuration is not the step yet. The line
        // names the headers to add; Space goes to the file's row (its pane
        // says how) and offers Map again.
        if let Some((path, f)) = m.blocked_by_header() {
            let headers: Vec<String> = m.missing_headers().iter().map(|h| safe_line(h)).collect();
            let named = match headers.len() {
                0..=3 => project::and_list(&headers),
                n => format!("{}, {} and {} more", headers[0], headers[1], n - 2),
            };
            let made = match (f.made_by.is_some(), headers.len() == 1) {
                (true, true) => "its own build makes it",
                (true, false) => "its own build makes them",
                (false, true) => "its own build may make it",
                (false, false) => "its own build may make them",
            };
            return say(
                format!(
                    "add {named} to the project — {made} (i says how), then Map the project \
                     again"
                ),
                "a header is not in the project",
                Some(Action::Project(project::Act::Map)),
            )
            .map(|a| a.at(Selection::NotCompiled(path.to_string())));
        }
        let write = self.build_config_label();
        if m.proposed {
            // The project's own configuration is only proposed: the person
            // writes theirs (or adopts the project's on the command line).
            return say(
                format!("{write} — the project's own is only a proposal"),
                "the configuration came with the project",
                Some(Action::WriteBuildConfig),
            );
        }
        if m.guessed {
            // Nothing said how it is built, and the program to move builds
            // as it is: Accept it (the person-pressed Accept states the build
            // as adding nothing); the build step stays in its menu.
            if let Some(a) = self.as_it_builds_next(m) {
                return Some(a);
            }
            // The chat's item is named only while the chat can be used
            // (the line stays under 80 characters).
            if self.chat_unavailable().is_none() {
                return say(
                    format!("{write}, or Ask for a proposal in the chat"),
                    "the configuration is a guess",
                    Some(Action::WriteBuildConfig),
                )
                .map(Advice::choice);
            }
            return say(
                write,
                "the configuration is a guess",
                Some(Action::WriteBuildConfig),
            );
        }
        let open = |o: &&Offered| o.acceptable() && !p.tools.contains(&o.id);
        // The tool with the most to do: not scanned yet, then pieces to
        // move, then features not written (the person, 2026-10-20).
        let most = p
            .tools
            .iter()
            .filter_map(|id| {
                p.progress
                    .get(id)
                    .and_then(ToolProgress::to_do)
                    .map(|(rank, why)| (rank, id, why))
            })
            .min_by_key(|(rank, _, _)| *rank);
        let open_tool = |id: &String, why: &str| {
            say(
                format!("Open tool {} — {why}", safe_line(id)),
                why,
                Some(Action::OpenTool(id.clone())),
            )
            .map(|a| a.at(row(id)))
        };
        // An accepted tool with something to do comes first, then a program
        // that links, then one that needs a decision (the whole-journey
        // check, item 10: the decision came first and hid the work ready in
        // the tool just accepted; fix 12 of the newcomer walk: Space led a
        // newcomer from their tool to a test program the map found).
        if let Some((_, id, why)) = most.as_ref() {
            return open_tool(id, why);
        }
        // A program to accept: the one listed outside the folded groups
        // (tests, examples, benchmarks) when there is exactly one, never
        // one inside them; otherwise the person picks (Space only says so).
        let can = |o: &&Offered| {
            open(o) && matches!(o.state, State::Linked | State::Compiles | State::Held)
        };
        if m.offered.iter().any(|o| can(&o)) {
            // Its programs first; a library only when no program is there.
            let outside_of = |library: bool| -> Vec<&Offered> {
                m.offered
                    .iter()
                    .filter(can)
                    .filter(|o| o.group() == Group::Likely && (o.kind == "library") == library)
                    .collect()
            };
            let mut outside = outside_of(false);
            if outside.is_empty() {
                outside = outside_of(true);
            }
            if let [o] = outside.as_slice() {
                return Some(accept_advice(o).at(Selection::Program(o.id.clone())));
            }
            // With a tool accepted, a program left only in the folded
            // groups is not proposed: the tools' line below.
            if !outside.is_empty() || p.tools.is_empty() {
                return say(PICK_PROGRAM.into(), "pick the program to move", None);
            }
        }
        if let Some(first) = p.tools.first() {
            return match most {
                Some((_, id, why)) => open_tool(id, &why),
                None => say(
                    "Every program is as far as this version goes — write features and \
                     workloads for what matters"
                        .into(),
                    "every tool is done",
                    Some(Action::OpenTool(first.clone())),
                )
                .map(|a| a.at(row(first))),
            };
        }
        say(
            self.build_step(),
            "no program links yet",
            Some(Action::WriteBuildConfig),
        )
    }

    /// Accept the program the cursor is on, when it can be accepted now:
    /// a program or library of the map, not accepted yet, that links,
    /// compiles or asks for a file, its configuration stated (or a program
    /// that builds as it is) and no question open.
    fn selected_accept(&self, m: &MapView) -> Option<Advice> {
        let Selection::Program(id) = &self.selection else {
            return None;
        };
        let o = m.get(id)?;
        let as_it_builds = m.unstated() && self.builds_as_it_is(m, o);
        let can = o.acceptable()
            && !self.project_tools().contains(id)
            && matches!(o.state, State::Linked | State::Compiles | State::Held)
            && (!m.unstated() || as_it_builds)
            && self
                .question_guard(Act::ProjectAccept, Some(id), false)
                .is_none();
        can.then(|| {
            if as_it_builds {
                accept_as_it_builds(o)
            } else {
                accept_advice(o)
            }
        })
    }

    /// Program `o` of map `m` can be accepted as it builds: nothing says
    /// how the project is built — no statement written, no draft of one
    /// kept, and the map's guess had nothing behind it, so every file was
    /// compiled with no flags — and `o` is a `main` program of the map,
    /// not accepted yet, that links with no choice held. Accept then states
    /// the build as adding nothing, in the build dialog's own form, without
    /// a second map (`harness project accept`'s own rule). A program that
    /// only compiles or asks for a file waits for the build as before: a
    /// link is the only proof the map has that nothing was missing.
    pub fn builds_as_it_is(&self, m: &MapView, o: &Offered) -> bool {
        m.bare_guess()
            && o.kind == "main"
            && o.state == State::Linked
            && o.acceptable()
            && !self.project_tools().contains(&o.id)
            && self
                .draft(super::features_edit::DraftKind::BuildConfig)
                .is_none()
            && std::fs::symlink_metadata(self.config.target.join(super::features_edit::CONFIG_FILE))
                .is_err()
    }

    /// The project's Next step while nothing says how it is built, when
    /// the program to move builds as it is: the one program outside the
    /// folded groups, or the person picks among several that all do.
    /// `None` (the build step) when none is there, or when any program
    /// outside the folded groups does not build as it is — one that did
    /// not compile or link with no settings, or asks for a file, says the
    /// build likely needs some, so the question comes first (a program
    /// that links keeps Accept on its own row).
    fn as_it_builds_next(&self, m: &MapView) -> Option<Advice> {
        let tools = self.project_tools();
        let likely = m.group(Group::Likely);
        let mains: Vec<&Offered> = likely
            .programs
            .iter()
            .copied()
            .filter(|o| o.kind == "main" && !tools.contains(&o.id))
            .collect();
        if mains.is_empty()
            || !likely.not_compiled.is_empty()
            || !mains.iter().all(|o| self.builds_as_it_is(m, o))
        {
            return None;
        }
        Some(match mains.as_slice() {
            [o] => accept_as_it_builds(o).at(Selection::Program(o.id.clone())),
            _ => Advice {
                text: PICK_PROGRAM.into(),
                reason: Some("pick the program to move".into()),
                ..Advice::default()
            },
        })
    }

    /// The build configuration act's words: "Say how the project is
    /// built" (its dialog) while there is no `migration/map/config.toml`,
    /// else "Edit the build configuration"; "Continue my build
    /// configuration draft" while one is kept.
    pub fn build_config_label(&self) -> String {
        let kind = super::features_edit::DraftKind::BuildConfig;
        if self.draft(kind).is_some() {
            return kind.continue_words();
        }
        if self.build_dialog_wanted() {
            super::typed_ask::BUILD_STEP.into()
        } else {
            "Edit the build configuration".into()
        }
    }

    /// A Project view row's Next step (the menu's recommended item), in
    /// the Next step's words.
    pub fn project_row_advice(&self, sel: &Selection) -> Option<Advice> {
        let say = |text: String, why: &str, action: Option<Action>| {
            Some(Advice {
                text,
                action,
                reason: Some(why.to_string()),
                ..Advice::default()
            })
        };
        let open = |id: &str| {
            // Just accepted with its whole-program check left off: how it
            // is run comes first, as the Next step says.
            let just = self
                .project
                .as_ref()
                .is_some_and(|p| p.just_accepted.as_deref() == Some(id));
            if just && self.run_with_off(id) {
                return say(
                    super::typed_ask::run_step(id),
                    self.run_with_why(id),
                    Some(Action::RunWith(id.to_string())),
                );
            }
            say(
                format!("Open tool {}", safe_line(id)),
                "it is accepted",
                Some(Action::OpenTool(id.to_string())),
            )
        };
        match sel {
            Selection::ProjectHome => say(
                "the project's programs, Map, Ask and Accept are on the project view — go back \
                 to it"
                    .into(),
                "the project's acts are there",
                Some(Action::BackToProject),
            ),
            Selection::Tool(id) => open(id),
            Selection::NotCompiled(path) => self.not_compiled_advice(path),
            Selection::Program(id) => {
                let m = self.project_map()?;
                let o = m.get(id)?;
                // An accepted program is its tool: open it, whatever the
                // map's configuration says now (fix pass, item 17).
                if self.project_tools().contains(id) {
                    return open(id);
                }
                if m.unstated() {
                    if self.builds_as_it_is(m, o) {
                        return Some(accept_as_it_builds(o));
                    }
                    return self.project_next();
                }
                let accept = Some(Action::AcceptProgram {
                    id: id.clone(),
                    run_name: false,
                });
                match o.state {
                    State::Held => say(
                        format!("Accept {} — it asks for the file", safe_line(id)),
                        "it needs a decision",
                        accept,
                    ),
                    State::Linked => say(format!("Accept {}", safe_line(id)), "it links", accept),
                    State::Compiles => {
                        say(format!("Accept {}", safe_line(id)), "it compiles", accept)
                    }
                    State::DidNotCompile | State::DidNotLink | State::Incomplete => say(
                        self.build_step(),
                        o.state.words(),
                        Some(Action::WriteBuildConfig),
                    ),
                    State::Fuzzer | State::Driver => say(
                        "nothing here — a fuzzer is not accepted as a tool".into(),
                        "",
                        None,
                    ),
                }
            }
            _ => self.project_next(),
        }
    }

    /// The act a file that did not compile recommends: Map the project
    /// again once the headers that are not in the project are supplied;
    /// otherwise the build configuration, then Map.
    pub fn not_compiled_advice(&self, path: &str) -> Option<Advice> {
        let missing = self
            .project_map()
            .and_then(|m| m.failure(path))
            .is_some_and(|f| f.not_in_project);
        Some(if missing {
            Advice {
                text: "Map the project again".into(),
                action: Some(Action::Project(project::Act::Map)),
                reason: Some("once the missing headers are in the project".into()),
                ..Advice::default()
            }
        } else {
            Advice {
                text: self.build_step(),
                action: Some(Action::WriteBuildConfig),
                reason: Some("it did not compile".into()),
                ..Advice::default()
            }
        })
    }

    /// The menu on a Project view row (or a tool's row back to it): the
    /// row's own items, then Map and Ask; the recommended one first. A menu
    /// that would hold only the Next step's own item is not shown: the item
    /// is chosen at once (its dialog opens), so one choice is one Enter.
    pub(crate) fn open_project_menu(&mut self) -> super::Command {
        let (mut items, reason) = self.menu_now();
        if let ([only], Some(_)) = (items.as_slice(), &reason) {
            let only = only.clone();
            return self.choose(&only);
        }
        items.push(crate::menu::explain_item());
        self.mode = Mode::Menu(Menu {
            on: self.selection.clone(),
            items,
            focus: 0,
            footer: None,
            reason,
            title: None,
            note: Vec::new(),
        });
        super::Command::None
    }

    /// The items of the selected Project view row.
    pub fn project_menu_items(&self) -> Vec<Item> {
        self.project_menu_items_on(&self.selection)
    }

    /// The same of row `sel`, selected or not.
    pub(crate) fn project_menu_items_on(&self, sel: &Selection) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::new();
        if *sel == Selection::ProjectHome {
            let mut it = item("Back to the project view", Action::BackToProject, None);
            it.greyed = self.switch_refusal();
            items.push(it);
            return items;
        }
        let busy = self.busy();
        let map = self.project_map();
        let switch = self.switch_refusal();
        match sel {
            Selection::Tool(id) => {
                let mut it = item(
                    format!("Open tool {id}"),
                    Action::OpenTool(id.clone()),
                    None,
                );
                it.greyed = switch.clone();
                items.push(it);
            }
            Selection::Program(id) => {
                if self.project_tools().contains(id) {
                    let mut it = item(
                        format!("Open tool {id}"),
                        Action::OpenTool(id.clone()),
                        None,
                    );
                    it.greyed = switch.clone();
                    items.push(it);
                }
                if let Some(o) = map.and_then(|m| m.get(id)) {
                    let why = if !o.acceptable() {
                        Some(
                            "a fuzzer is not accepted as a tool: it is linked only with the \
                             project's driver"
                                .to_string(),
                        )
                    } else if map.is_some_and(|m| m.unstated() && !self.builds_as_it_is(m, o)) {
                        Some(if self.chat_unavailable().is_none() {
                            project::ACCEPT_NEEDS_STATED.to_string()
                        } else {
                            // Never the chat's item while it cannot be used
                            // (the whole-journey check, item 13).
                            project::ACCEPT_NEEDS_STATED
                                .replace(" (or Ask for a proposal — ask in chat)", "")
                        })
                    } else {
                        busy.clone()
                    };
                    // An accepted one leads with Open tool; accepting it
                    // again is the second thing (fix pass, item 17).
                    let accepted = self.project_tools().contains(id);
                    // How an accepted program is run: its dialog, at any
                    // time (first while its whole-program check is off).
                    if accepted && o.kind == "main" && self.tool_run(id).is_some() {
                        let mut it = item(
                            format!("{}…", super::typed_ask::run_step(id)),
                            Action::RunWith(id.clone()),
                            None,
                        );
                        it.greyed = busy
                            .clone()
                            .or_else(|| self.question_guard(Act::ProjectAccept, Some(id), false));
                        items.push(it);
                    }
                    let kinds: &[bool] = if accepted { &[false] } else { &[false, true] };
                    for &run_name in kinds {
                        let label = if accepted {
                            "Accept again…".to_string()
                        } else if run_name {
                            "Accept it under a run name of your own…".to_string()
                        } else {
                            format!("Accept this {}", o.noun())
                        };
                        let mut it = item(
                            label,
                            Action::AcceptProgram {
                                id: id.clone(),
                                run_name,
                            },
                            None,
                        );
                        it.greyed = why
                            .clone()
                            .or_else(|| self.question_guard(Act::ProjectAccept, Some(id), false));
                        items.push(it);
                    }
                }
            }
            _ => {}
        }
        // The build configuration, once a map exists (it names the example
        // to start from): its dialog, or the person's editor on
        // migration/map/config.toml once one is written.
        if map.is_some() {
            let kind = super::features_edit::DraftKind::BuildConfig;
            let label = self.build_config_label();
            let mut it = if self.draft(kind).is_some() {
                item(label, Action::WriteBuildConfig, None)
            } else if self.build_dialog_wanted() {
                item(format!("{label}…"), Action::WriteBuildConfig, None)
            } else {
                let name = super::features_edit::editor_name(&self.features_editor());
                item(
                    format!("{label} (in {name})"),
                    Action::WriteBuildConfig,
                    None,
                )
            };
            if self.running {
                it.greyed = Some("a command is running (one at a time)".into());
            }
            items.push(it);
            if self.draft(kind).is_some() {
                items.push(item(
                    "Discard my build configuration draft",
                    Action::DiscardBuildConfigDraft,
                    None,
                ));
            }
        }
        if self.not_adopted.is_some() {
            let mut it = item("Adopt this folder…", Action::Adopt, None);
            if self.running {
                it.greyed = Some("a command is running (one at a time)".into());
            }
            items.push(it);
        }
        let mut it = item(
            if map.is_some() {
                "Map the project again"
            } else {
                "Map the project"
            },
            Action::Project(project::Act::Map),
            None,
        );
        it.greyed = busy.clone();
        items.push(it);
        // Model work goes through the chat (docs/CHAT-PANE-DESIGN.md §3.6):
        // once a map exists, its open question is asked in chat — the
        // question typed into the chat, the chat answering through the
        // harness. (`harness project ask` stays the command line's.)
        let chat_off = self.chat_unavailable();
        self.check_chat_item(&mut items);
        if map.is_some() {
            let build = project::asks_for_build(map);
            let mut it = item(
                if build {
                    "Ask for a proposal — ask in chat"
                } else {
                    "Ask for advice — ask in chat"
                },
                Action::AskInChat { build },
                None,
            );
            it.model = true;
            it.greyed = chat_off.clone().or_else(|| {
                (!self.chat.input.is_empty())
                    .then(|| "the chat has a draft — send or clear it first".to_string())
            });
            items.push(it);
        }
        if self.chat_on {
            let mut it = item("Ask a question — ask in chat", Action::AskChat, None);
            it.model = true;
            it.greyed = chat_off;
            items.push(it);
        }
        // Model-backed items last, under the separator.
        items.sort_by_key(|i| i.model);
        items
    }

    /// Why the cockpit cannot move between the Project view and a tool now,
    /// if it cannot: what the screen holds would be lost. A conversation in
    /// the chat is not a refusal: the move asks, and a new chat starts
    /// there (`Purpose::Switch`).
    pub fn switch_refusal(&self) -> Option<String> {
        if self.running {
            return Some("a command is running (one at a time)".into());
        }
        if self.recheck_run.is_some() {
            return Some(self.recheck_running().into());
        }
        if !self.kept_edits.is_empty() {
            return Some("a hand edit is kept — record or discard it first (E)".into());
        }
        if self.features_draft.is_some()
            || self.workloads_draft.is_some()
            || self.config_draft.is_some()
        {
            return Some("a draft is kept — save or discard it first".into());
        }
        if !self.awaiting.is_empty() {
            return Some(
                "a question for a model waits for its answer here — answer it first".into(),
            );
        }
        None
    }

    /// Accept: its held choices picked first, one menu per held set.
    pub(crate) fn start_accept(&mut self, id: &str, run_name: bool) {
        let Some(p) = self.project.as_mut() else {
            return;
        };
        p.pick = Some(Pick {
            id: id.to_string(),
            run_name,
            ..Pick::default()
        });
        self.pick_next();
    }

    /// The picker of an accept again, its earlier choices made ([`Again`]).
    pub(super) fn choose_again(&mut self, pick: Pick) {
        if let Some(p) = self.project.as_mut() {
            p.pick = Some(pick);
        }
        self.pick_next();
    }

    /// The next held set's menu, or — every set answered — the run name or
    /// the dialog.
    fn pick_next(&mut self) {
        let Some(pick) = self.project.as_ref().and_then(|p| p.pick.clone()) else {
            return;
        };
        let Some(o) = self.project_offered(&pick.id).cloned() else {
            self.notice = notice(format!("{} is no longer in the map", pick.id));
            return;
        };
        if let Some(h) = o.next_held(&pick.kept, &pick.asked) {
            // The files numbered, none recommended; the one the model
            // advises marked, and its why above them. The set and definer
            // ids stay behind the items (the command's --keep flags).
            let advice = self.project.as_ref().and_then(|p| p.advice.get(&h.set));
            let mut note = Vec::new();
            if let Some(again) = &pick.again {
                note.push(gone_words(&again.gone));
            }
            note.push(project::keep_question(h.definers.len()));
            if !h.under.is_empty() {
                let path_of = |index: &str| {
                    o.held
                        .iter()
                        .flat_map(|x| x.definers.iter())
                        .find(|(i, _)| i == index)
                        .map_or_else(|| index.to_string(), |(_, path)| safe_line(path))
                };
                let paths: Vec<String> = h.under.iter().map(|u| path_of(u)).collect();
                note.push(format!("Asked only if you keep {}.", paths.join(" or ")));
            }
            if let Some(a) = advice {
                note.push(a.why_line());
            }
            let items = h
                .definers
                .iter()
                .enumerate()
                .map(|(n, (index, path))| {
                    let advised = advice.is_some_and(|a| &a.keep == index);
                    item(
                        format!(
                            "{}  {}{}",
                            n + 1,
                            safe_line(path),
                            if advised {
                                format!("  {}", project::ADVISED)
                            } else {
                                String::new()
                            }
                        ),
                        Action::Keep(index.clone()),
                        None,
                    )
                })
                .collect();
            // The highlight starts on the advised file: nothing is picked
            // until Enter, so a second Enter never takes the other one.
            let focus = advice
                .and_then(|a| h.definers.iter().position(|(i, _)| *i == a.keep))
                .unwrap_or(0);
            self.mode = Mode::Menu(Menu {
                on: self.selection.clone(),
                items,
                focus,
                footer: None,
                reason: None,
                title: Some(format!("Accept {}", o.id)),
                note,
            });
            return;
        }
        if let Some(again) = pick.again {
            match self.accept_again(&pick.id, &pick.keeps, &again.run_name, &again.flags) {
                Ok(p) => self.ask(p),
                Err(why) => self.notice = notice(format!("Accept {}: {why}", pick.id)),
            }
        } else if pick.run_name {
            self.mode = Mode::RunName {
                input: String::new(),
                id: pick.id,
                keeps: pick.keeps,
            };
        } else {
            self.ask_project(project::Act::Accept, &pick.id, pick.keeps, None);
        }
    }

    /// Accept's picker: `index` kept for the set it belongs to.
    pub(crate) fn keep_chosen(&mut self, index: &str) {
        let Some((set, _)) = index.split_once('.') else {
            return;
        };
        let Some(pick) = self.project.as_ref().and_then(|p| p.pick.as_ref()) else {
            return;
        };
        // By its path, as the menu showed it: made again meanwhile, the map may
        // give this number to another file.
        let path = self.project_offered(&pick.id).and_then(|o| {
            let mut all = o.held.iter().flat_map(|h| &h.definers);
            all.find(|(i, _)| i == index).map(|(_, path)| path.clone())
        });
        let Some(pick) = self.project.as_mut().and_then(|p| p.pick.as_mut()) else {
            return;
        };
        let Some(path) = path else {
            return;
        };
        pick.kept.push(index.to_string());
        pick.asked.push(set.to_string());
        pick.keeps.push(format!("{set}={path}"));
        self.pick_next();
    }

    /// Open the dialog of a project act (nothing runs yet).
    pub(crate) fn ask_project(
        &mut self,
        act: project::Act,
        id: &str,
        keeps: Vec<String>,
        run_name: Option<String>,
    ) {
        let Some(harness) = self.config.harness.clone() else {
            self.notice =
                notice("no `harness` binary found (PATH, or --harness <path>): read-only");
            return;
        };
        let words = project::argv(
            act,
            &self.config.target,
            self.project_map(),
            id,
            &keeps,
            run_name.as_deref(),
        );
        let mut argv = vec![harness.into_os_string()];
        argv.extend(words.into_iter().map(os));
        let (kind, label) = match act {
            project::Act::Map => (Act::ProjectMap, "Map the project".to_string()),
            project::Act::Ask => (Act::ProjectAsk, "Ask in chat".to_string()),
            project::Act::Accept => (Act::ProjectAccept, format!("Accept {id}")),
        };
        self.ask(Pending {
            act: kind,
            argv,
            label,
            unit: (!id.is_empty()).then(|| id.to_string()),
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
            stdin: None,
        });
    }

    /// A project act's dialog: its title, then what it does, runs, takes
    /// and writes — the command line's words (docs/PROJECT-MAP-DESIGN.md
    /// §3.7).
    pub(crate) fn project_dialog_words(&self, p: &Pending) -> (String, Vec<String>) {
        let words: Vec<String> = p
            .argv
            .iter()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let map = self.project_map();
        let act = p.act.project().unwrap_or(project::Act::Map);
        let title = match act {
            project::Act::Map if map.is_some() => "Map the project again?".to_string(),
            project::Act::Map => "Map the project?".to_string(),
            project::Act::Ask if words.iter().any(|w| w == "--build") => {
                "Ask in chat for a proposal?".to_string()
            }
            project::Act::Ask => "Ask in chat for advice?".to_string(),
            project::Act::Accept => format!(
                "Accept {}?",
                safe_line(p.unit.as_deref().unwrap_or("the program"))
            ),
        };
        let mut body = project::dialog(act, map, &words);
        let as_it_builds = act == project::Act::Accept
            && map.is_some_and(|m| {
                m.unstated()
                    && p.unit
                        .as_deref()
                        .and_then(|id| m.get(id))
                        .is_some_and(|o| self.builds_as_it_is(m, o))
            });
        if as_it_builds {
            // The trade-off in one plain clause, then what is written.
            body.insert(1, ACCEPT_AS_IT_BUILDS.to_string());
            if let Some(writes) = body.iter_mut().find(|l| l.starts_with("It writes: ")) {
                if let Some(head) = writes.strip_suffix('.') {
                    *writes = format!("{head}; and {AS_IT_BUILDS_WRITES}.");
                }
            }
        }
        if act == project::Act::Accept {
            // Each decision in words, before the command's --keep flags.
            let picks = self.keep_words(p.unit.as_deref().unwrap_or_default(), &words);
            let n = picks.len();
            body.splice(1..1, picks);
            // What follows by itself once it ends well (the set-up).
            body.insert(
                (1 + n).min(body.len()),
                super::setup::ACCEPT_THEN.to_string(),
            );
        }
        (title, body)
    }

    /// Accept's decisions in words, one line each, from the command's
    /// `--keep <set>=<path>` flags: "Keeps src/lib/decode.c for the
    /// functions both files define (the model advised this file)".
    fn keep_words(&self, id: &str, words: &[String]) -> Vec<String> {
        let Some(o) = self.project_offered(id) else {
            return Vec::new();
        };
        let advice = self.project.as_ref().map(|p| &p.advice);
        let mut out = Vec::new();
        for pair in words.windows(2).filter(|w| w[0] == "--keep") {
            let Some((set, keep)) = pair[1].split_once('=') else {
                continue;
            };
            let Some(h) = o.held.iter().find(|h| h.set == set) else {
                continue;
            };
            // The command names the file by its path, the advice by its index.
            let definer = |k: &str| h.definers.iter().find(|(i, path)| i == k || path == k);
            let path_of = |k: &str| definer(k).map(|(_, path)| safe_line(path));
            let Some(path) = path_of(keep) else {
                continue;
            };
            let files = if h.definers.len() == 2 {
                "both files".to_string()
            } else {
                format!("these {} files", h.definers.len())
            };
            let mut line = format!("Keeps {path} for the functions {files} define");
            match advice.and_then(|a| a.get(set)) {
                Some(a) if definer(&a.keep) == definer(keep) => {
                    line.push_str(" (the model advised this file)")
                }
                Some(a) => {
                    if let Some(other) = path_of(&a.keep) {
                        line.push_str(&format!(" (the model advised {other} instead)"));
                    }
                }
                None => {}
            }
            out.push(format!("{line}."));
        }
        out
    }

    /// Open the accepted tool `id` over what `read` found: the tool's
    /// screen, with its row back to the Project view; what the activity
    /// showed is kept.
    pub fn open_tool(&mut self, id: String, mut read: crate::load::Read) {
        // What that read found of the project, as every later one brings it.
        if let Some(now) = read.now.take() {
            self.takes(*now);
        }
        let exe = std::env::current_exe().ok();
        let mut config = self.config.clone();
        config.tool = Some(id.clone());
        let mut next = App::new_from(config, read, exe.as_deref());
        let mut project = self.project.take();
        let chat_wanted = project.as_ref().is_some_and(|p| p.chat_wanted);
        if let Some(p) = project.as_mut() {
            p.shown = false;
            p.pick = None;
            // A tool opened: the one just accepted is no longer the Next
            // step, whichever it was.
            p.just_accepted = None;
        }
        next.project = project;
        next.not_adopted = self.not_adopted.take();
        std::mem::swap(&mut next.chat, &mut self.chat);
        next.chat.tool = Some(id.clone());
        next.chat_on = chat_wanted;
        next.run = self.run.take();
        next.chain_runs = std::mem::take(&mut self.chain_runs);
        // The session's log goes on: the Accept's lines stay in it.
        std::mem::swap(&mut next.runlog, &mut self.runlog);
        // A screen never opens with another screen's last command (the
        // details, c, keep it).
        next.last = None;
        self.last = None;
        next.mouse = self.mouse;
        next.now = self.now;
        next.layout = self.layout.clone();
        // The colours are the session's, not the screen's (the person's
        // --theme dark went back to the terminal theme on Open tool) — and
        // so are why that theme is on, the pane width cockpit.toml fixed,
        // the chat's column, the first move made, and the editor leftovers
        // and old drafts named on quit (the whole-journey check, item 9).
        next.palette = self.palette;
        next.theme_chosen = self.theme_chosen;
        next.files_width = self.files_width;
        next.chat_column = self.chat_column;
        next.moved = self.moved;
        next.leftovers = std::mem::take(&mut self.leftovers);
        next.kept_drafts = std::mem::take(&mut self.kept_drafts);
        next.trials = std::mem::take(&mut self.trials);
        // The set-up after an Accept goes on in the tool it opened.
        next.setup = self.setup.take();
        next.ask_run = self.ask_run.take();
        // The start screen and its chain go on in the tool it opened.
        next.start = std::mem::take(&mut self.start);
        // A run cut short is said in the diary once a session.
        next.plan_report_noticed = self.plan_report_noticed;
        next.plan_report_notice();
        next.rebuild_rows();
        next.refresh_view(true);
        next.notice = notice(format!(
            "opened tool {id} — the first row goes back to the project view"
        ));
        *self = next;
    }

    /// The person leaves the tool's screen for the Project view, which has no
    /// run: one of the plan stops, and that is said there. `chat`: its chat
    /// ends too.
    pub(super) fn leave_tool(&mut self, chat: bool) {
        let ran = self.plan_run.is_some();
        self.plan_run_stop(super::plan_run::Stop::LeftScreen);
        let said = self.last.clone().filter(|_| ran);
        if chat {
            self.chat_new_chat();
        }
        self.show_project();
        if let Some(line) = said {
            self.say(line);
        }
    }

    /// Back from a tool's screen to the Project view, the map read again.
    pub fn show_project(&mut self) {
        let chat_on = self.chat_on;
        let Some(p) = self.project.as_mut() else {
            return;
        };
        p.shown = true;
        p.chat_wanted = chat_on;
        // The tool's last command is not the project's, nor its plan's
        // summary, nor why the tool could not be read.
        self.read_is_good();
        self.last = None;
        self.plan_notice = None;
        self.last_waiting = false;
        // The next chat starts on the project, no tool open (the switch
        // waits while the chat holds a conversation).
        self.chat.tool = None;
        let tool = self.config.tool.take();
        self.focus = Focus::Files;
        self.mode = Mode::Normal;
        self.back.clear();
        self.pairs.clear();
        self.source = None;
        self.reload_project();
        // The tool just left is selected: its program's row (its group
        // opened), or its own.
        if let Some(id) = &tool {
            self.reveal_project_row(&Selection::Program(id.clone()));
            self.rebuild_rows();
        }
        match tool
            .into_iter()
            .flat_map(|id| [Selection::Program(id.clone()), Selection::Tool(id)])
            .find(|sel| crate::tree::row_of(&self.rows, sel).is_some())
        {
            Some(sel) => self.selection = sel,
            None => self.select_first_project_row(),
        }
        self.scroll = 0;
        self.link = None;
    }
}

#[cfg(test)]
mod progress_tests {
    use super::ToolProgress;

    /// The piece holding main moves last: the card says so in those words
    /// while another piece is still C, and the pieces that call others count
    /// among those that can move (docs/BEYOND-LEAVES-DESIGN.md §5).
    #[test]
    fn the_card_names_the_piece_holding_main() {
        let p = ToolProgress {
            planned: true,
            pieces: 4,
            done: 1,
            moves_last: 1,
            ..ToolProgress::default()
        };
        assert_eq!(
            p.words(),
            "4 pieces · 1 done · 1 moves last (the program's start)"
        );
        assert_eq!(p.row_word(), "1/3 in Rust");
        let two = ToolProgress { moves_last: 2, ..p };
        assert!(two.words().ends_with("· 2 move last (the program's start)"));
        // A piece no test program can check stays C: not one that can
        // move, and the start cannot move after it, so a tool whose every
        // other piece is done reads as done.
        let lz4 = ToolProgress {
            planned: true,
            pieces: 10,
            done: 8,
            moves_last: 1,
            no_test: 1,
            ..ToolProgress::default()
        };
        assert_eq!(lz4.movable(), 8);
        assert!(lz4.moved());
        assert_eq!(lz4.row_word(), "done");
        assert_eq!(
            lz4.words(),
            "10 pieces · 8 done · 1 moves last (the program's start) · 1 stays C (no test found)"
        );
        // Fixes 5 and 12 of the newcomer walk: its checks came with an
        // adopted folder — in Rust, to re-check here, and that is the
        // project's next step for it.
        let adopted = ToolProgress {
            not_here: 8,
            features: true,
            ..lz4
        };
        assert_eq!(
            adopted.words(),
            "10 pieces · 8 in Rust, to re-check here · 1 moves last (the program's start) · 1 \
             stays C (no test found)"
        );
        assert_eq!(adopted.row_word(), "to re-check here");
        assert_eq!(
            adopted.to_do(),
            Some((1, "8 pieces to re-check".to_string()))
        );
    }

    /// Read from a tool's plan: the piece holding main moves last while
    /// another piece is not done; once every other piece is, it counts as
    /// a piece to move like any other.
    #[test]
    fn the_start_moves_last_until_every_other_piece_is_done() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let dir = crate::testutil::TmpDir::new("progress-start");
        let tool = dir.0.join("migration/tools/t-p");
        std::fs::create_dir_all(&tool).unwrap();
        let plan = |lib: &str| {
            format!(
                "schema_version = 1\ntarget = \"p\"\n\n[[unit]]\nid = \"u-lib\"\nstatus = \
                 \"{lib}\"\nfiles = [\"lib.c\"]\nsymbols = [\"f\"]\ndepends_on = []\n\n\
                 [[unit]]\nid = \"u-main\"\nstatus = \"pending\"\nfiles = [\"main.c\"]\n\
                 symbols = [\"main\"]\ndepends_on = [\"u-lib\"]\n"
            )
        };
        std::fs::write(tool.join("plan.toml"), plan("pending")).unwrap();
        let p = ToolProgress::read(&dir.0, "t-p").unwrap();
        assert_eq!((p.pieces, p.moves_last, p.movable()), (2, 1, 1));
        assert_eq!(p.words(), "2 pieces · 1 moves last (the program's start)");
        std::fs::write(tool.join("plan.toml"), plan("verified")).unwrap();
        let p = ToolProgress::read(&dir.0, "t-p").unwrap();
        assert_eq!((p.pieces, p.done, p.moves_last, p.movable()), (2, 1, 0, 2));
        assert_eq!(p.row_word(), "1/2 in Rust");
        assert_eq!(p.words(), "2 pieces · 1 done");
        // A unit whose file left the project neither counts nor holds the
        // start back; one set aside whose C is still the project's does.
        harness_core::Facts {
            files: vec![harness_core::facts::FileRecord {
                path: "aside.c".into(),
                hash: "blake3:00".into(),
                includes: Vec::new(),
            }],
            ..Default::default()
        }
        .store(&tool.join("facts.jsonl"))
        .unwrap();
        for (file, moves_last) in [("gone.c", 0), ("aside.c", 1)] {
            let aside = format!(
                "\n[[unit]]\nid = \"u-aside\"\nstatus = \"blocked\"\nfiles = [\"{file}\"]\n"
            );
            std::fs::write(tool.join("plan.toml"), plan("verified") + &aside).unwrap();
            let p = ToolProgress::read(&dir.0, "t-p").unwrap();
            assert_eq!((p.pieces, p.moves_last), (2, moves_last), "{file}");
        }
    }
}
