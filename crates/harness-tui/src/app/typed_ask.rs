//! Small dialogs of one typed line each, for the questions a newcomer
//! meets on a project the harness has never seen. **How is this project
//! built?** asks for the compiler flags of its build, if any: the project
//! is mapped under them at once. **How is <program> run?** asks for the
//! flags an accepted program takes before its input file, when its accept
//! left the whole-program check off: it is accepted again with them. Enter
//! runs, Esc leaves; a flag the rules refuse is said under the line, which
//! stays as typed. The screen names neither the command nor a file of
//! ours.

use super::project_view::{Again, OpenNow, Pick};
use super::{notice, Act, App, Command, LoadWhy, Mode, Pending};
use crate::project;
use harness_core::config::Pick as Chosen;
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
pub const RUN_ASK: &str = "Type the flags it takes before its input file, such as -c or -c -9. \
                           Leave this empty if it takes only the input file. This check reads \
                           what the program prints: one that writes a file beside its input needs \
                           the flag that prints instead.";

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

/// One sample's run in an accept's trial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialRun {
    /// The sample file.
    pub sample: String,
    /// How it ended: `well`, `error`, `crash`, `timeout` or `not-run`.
    pub ended: String,
    /// How many bytes it printed.
    pub stdout_bytes: u64,
    /// The first line it wrote to its error output, if any.
    pub said: Option<String>,
}

/// What an accept's trial of the program showed, read from the accept's
/// `whole-program-trial` event (docs/SCHEMAS.md): the trial is not kept on
/// disk, so only an accept this session ran is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trial {
    /// The flags it was tried with, before its input file.
    pub flags: Vec<String>,
    /// The person typed the flags (`--run-with`); else the accept chose.
    pub by_person: bool,
    /// It was tried.
    pub tried: bool,
    /// Why it could not be run, when it was tried and could not be.
    pub not_tried: Option<String>,
    /// Each sample's run.
    pub runs: Vec<TrialRun>,
    /// Every run ended well and printed the same, on both its outputs,
    /// whatever the file: the runs do not show that it reads its input.
    pub same_output: bool,
    /// The whole-program check is on.
    pub on: bool,
}

impl Trial {
    /// The trial of program `id` from one line of the accept's event
    /// stream; `None` for any other line.
    pub fn from_event(id: &str, line: &str) -> Option<Trial> {
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        let text = |v: &serde_json::Value, key: &str| {
            v.get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        };
        if text(&v, "k").as_deref() != Some("whole-program-trial")
            || text(&v, "id").as_deref() != Some(id)
        {
            return None;
        }
        let flags = v
            .get("flags")?
            .as_array()?
            .iter()
            .map(|f| f.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()?;
        let runs = v
            .get("runs")
            .and_then(serde_json::Value::as_array)
            .map(|runs| {
                runs.iter()
                    .map(|r| TrialRun {
                        sample: text(r, "sample").unwrap_or_default(),
                        ended: text(r, "ended").unwrap_or_default(),
                        stdout_bytes: r
                            .get("stdout_bytes")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0),
                        said: text(r, "stderr_first_line").filter(|s| !s.trim().is_empty()),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Trial {
            flags,
            by_person: text(&v, "by").as_deref() == Some("person"),
            tried: v.get("tried")?.as_bool()?,
            not_tried: text(&v, "not_tried"),
            runs,
            // Written only when it is so.
            same_output: v
                .get("same_output")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            on: v.get("on")?.as_bool()?,
        })
    }

    /// Every sample's run ended well.
    fn ended_well(&self) -> bool {
        !self.runs.is_empty() && self.runs.iter().all(|r| r.ended == "well")
    }

    /// The check has something to compare: every run ended well and one
    /// printed something.
    pub fn compares_something(&self) -> bool {
        self.ended_well() && self.runs.iter().any(|r| r.stdout_bytes > 0)
    }

    /// The person's flags were taken, but run with them the program gives
    /// the check nothing to compare: it printed nothing, did not end well,
    /// or could not be run.
    pub fn typed_in_vain(&self) -> bool {
        self.by_person && self.tried && !self.compares_something()
    }

    /// The flags in words: "no flags" or the flags.
    fn flags_words(&self) -> String {
        if self.flags.is_empty() {
            "no flags".into()
        } else {
            harness_core::text::safe_line(&self.flags.join(" "))
        }
    }

    /// What the program did, in words ("ended well each time but printed
    /// nothing on any sample", "ended with an error on the samples (it
    /// said: "…")").
    fn evidence(&self) -> String {
        if let Some(why) = &self.not_tried {
            return format!("could not be run ({})", harness_core::text::safe_line(why));
        }
        if self.ended_well() {
            return if self.compares_something() {
                "printed something and ended well each time".into()
            } else {
                "ended well each time but printed nothing on any sample".into()
            };
        }
        let bad: Vec<&TrialRun> = self.runs.iter().filter(|r| r.ended != "well").collect();
        let how = match bad.first().map(|r| r.ended.as_str()) {
            Some("error") => "ended with an error",
            Some("crash") => "crashed",
            Some("timeout") => "ran too long and was stopped",
            _ => "did not end well",
        };
        let on = if bad.len() == self.runs.len() {
            "on the samples"
        } else {
            "on some samples"
        };
        let said = bad
            .iter()
            .find_map(|r| r.said.as_deref())
            .map(|s| {
                let s = harness_core::text::safe_line(s.trim());
                let s = match s.char_indices().nth(60) {
                    Some((at, _)) => format!("{}…", &s[..at]),
                    None => s,
                };
                format!(" (it said: \"{s}\")")
            })
            .unwrap_or_default();
        format!("{how} {on}{said}")
    }

    /// The run dialog's line on what the trial saw.
    pub fn line(&self) -> String {
        let flags = self.flags_words();
        if !self.tried {
            return if self.by_person {
                "Its whole-program check is on as you said, but it was not tried: there is no \
                 sandbox here to run it in safely."
                    .into()
            } else {
                "It was not tried: there is no sandbox here to run it in safely, so its \
                 whole-program check is off."
                    .into()
            };
        }
        if self.typed_in_vain() {
            // The consequence first: it is what the person has to know.
            let what = if self.ended_well() {
                "it compares nothing yet"
            } else {
                "every check of it will fail"
            };
            return format!(
                "Its whole-program check is on as you said, but {what}: run with {flags}, the \
                 program {}.",
                self.evidence()
            );
        }
        if let Some(why) = &self.not_tried {
            return format!(
                "It could not be tried with {flags} ({}), so its whole-program check is off.",
                harness_core::text::safe_line(why)
            );
        }
        if self.same_output {
            return format!(
                "Tried on the sample files with {flags}, the program printed the same for each of \
                 the three different files: this does not show that it reads its input (it may \
                 have printed its help), so its whole-program check is off."
            );
        }
        let why = if self.ended_well() && !self.compares_something() {
            " (the check compares what the program prints)"
        } else {
            ""
        };
        format!(
            "Tried on the sample files with {flags}, the program {}{why}, so its whole-program \
             check is off.",
            self.evidence()
        )
    }

    /// What it saw, in the start screen's one line: "Without flags it
    /// printed the same for each of the three sample files".
    pub fn start_line(&self) -> String {
        let run = if self.flags.is_empty() {
            "Without flags it".to_string()
        } else {
            format!("With {} it", self.flags_words())
        };
        if !self.tried {
            return format!("{run} was not tried: there is no sandbox here to run it in safely");
        }
        if self.same_output {
            return format!("{run} printed the same for each of the three sample files");
        }
        format!("{run} {}", self.evidence())
    }

    /// The person's flags were taken, and run with them the program printed
    /// the same whatever the file: said once where the trial's result is
    /// said, and it stops nothing. (An accept that chose the flags itself
    /// leaves the check off then.)
    pub fn same_as_typed(&self) -> bool {
        self.on && self.same_output
    }

    /// The accept's ending words when the person's flags give the check
    /// nothing to compare; `None` otherwise.
    pub fn in_vain_ending(&self) -> Option<String> {
        if !self.by_person {
            return None;
        }
        if !self.tried {
            return Some(
                "its whole-program check is on but untried: there is no sandbox \
                 here"
                    .into(),
            );
        }
        if !self.typed_in_vain() {
            return None;
        }
        // The outcome first: a status line cut short still says it.
        Some(if self.ended_well() {
            "nothing to compare yet: run this way the program printed \
             nothing on the samples"
                .into()
        } else {
            format!(
                "every check will fail: run this way the program {}",
                self.evidence()
            )
        })
    }

    /// A short clause on why the check stayed off, for the ending line.
    pub fn short(&self) -> &'static str {
        if !self.tried {
            "it was not tried here (no sandbox)"
        } else if self.not_tried.is_some() {
            "it could not be tried"
        } else if self.same_output {
            "it printed the same for each sample"
        } else if self.ended_well() {
            "it printed nothing on the samples"
        } else {
            "it did not end well on the samples"
        }
    }
}

/// What the trial of an accept this session ran showed, and of which program:
/// that accept's command is not kept, since the files it chose are in the
/// configuration, by their paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialSeen {
    /// What it showed.
    trial: Trial,
    /// The program it tried.
    of: Option<Tried>,
}

/// Which program a trial is of: the files chosen for it, and the map it was
/// accepted from (its C and how it is built, by their hashes).
type Tried = (
    Vec<harness_core::config::Pick>,
    Option<harness_core::config::MapStamp>,
);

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
    /// The map it was accepted from.
    pub map: Option<harness_core::config::MapStamp>,
}

impl ToolRun {
    /// Read tool `id`'s configuration under `root`; `Err` is why it cannot
    /// be read.
    pub fn read(root: &Path, id: &str) -> Result<ToolRun, String> {
        let path = harness_core::config::tool_dir(root, id).join(harness_core::config::CONFIG_FILE);
        let c = harness_core::config::TargetConfig::load_file(&path, root)
            .map_err(|e| e.to_string())?;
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
        let (picks, map) = match c.target.form {
            harness_core::config::Form::FileList(f) => (f.picks, f.map),
            harness_core::config::Form::Folder(_) => (Vec::new(), None),
        };
        Ok(ToolRun {
            flags,
            run_name: c.target.name,
            picks,
            map,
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
    /// When it opened, or last changed by itself.
    pub opened: Instant,
    /// How the program is run was changed under it: what it says and its line
    /// are what holds now, and the person has not typed since.
    pub moved: bool,
    /// The flags its line opened with, as they stood then.
    from: Option<Vec<String>>,
}

/// The line that holds `flags`.
fn line_of(flags: Option<&Vec<String>>) -> String {
    flags.map(|f| f.join(" ")).unwrap_or_default()
}

/// The accept again of the run dialog: what its picks come to on the map as it
/// is now.
#[derive(Debug, Default)]
struct Keeps {
    /// The `--keep set=path` of each file the person chose.
    keeps: Vec<String>,
    /// Their indexes in this map.
    kept: Vec<String>,
    /// The sets they answer.
    asked: Vec<String>,
    /// The files chosen before that no set offers any more.
    gone: Vec<String>,
    /// A set they do not answer is there to ask about.
    open: bool,
}

/// What the run dialog says when how the program is run was changed under it.
pub const MOVED: &str = "How it is run was changed elsewhere while this was open. Look again, \
                         then press Enter.";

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

/// What Enter in the run dialog came to.
enum Decided {
    /// The accept runs.
    Run(Box<Pending>),
    /// The person chooses a file again first.
    Choose(Pick),
}

/// The file of `chosen` the person chose from the files of `h`, and that file
/// there: of the choices whose file is one of them, the one made between the
/// most of these files. None when two such choices kept different ones: which
/// is this set's is then the person's to say.
fn chosen_of<'c, 'h>(
    chosen: &[&'c Chosen],
    h: &'h project::HeldSet,
) -> Option<(&'c Chosen, &'h (String, String))> {
    let here = |path: &String| h.definers.iter().find(|(_, d)| d == path);
    let shared = |p: &Chosen| p.definers.iter().filter(|d| here(d).is_some()).count();
    let mut of: Vec<&Chosen> = (chosen.iter().copied())
        .filter(|p| here(&p.keep).is_some())
        .collect();
    let most = of.iter().map(|p| shared(p)).max()?;
    of.retain(|p| shared(p) == most);
    let first = *of.first()?;
    if of.iter().any(|p| p.keep != first.keep) {
        return None;
    }
    Some((first, here(&first.keep)?))
}

impl App {
    /// The build dialog is the build step: no draft kept, and no statement
    /// written yet or one of the dialog's own shape, only its flags the
    /// person's (the editor continues a draft, and changes any other
    /// statement).
    pub fn build_dialog_wanted(&self) -> bool {
        let kind = super::features_edit::DraftKind::BuildConfig;
        self.draft(kind).is_none()
            && (std::fs::symlink_metadata(self.config.target.join(config::CONFIG_FILE)).is_err()
                || self.simple_build_flags().is_some())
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
        // What it says and what its line starts with is what holds now: another
        // terminal may have accepted it since the last read.
        if let Err(why) = self.read_program(id) {
            let line = self.reason_line(&why);
            self.notice = notice(format!(
                "{}: the project cannot be read: {line}",
                run_step(id)
            ));
            // The tool's screens say so as they always do.
            return match self.in_project_view() {
                true => Command::None,
                false => Command::Reload,
            };
        }
        // The Next step behind it still names it while it is open; closed
        // with nothing changed, the Next step after the set-up moves on.
        self.open_typed(Asked::RunWith(id.to_string()));
        Command::None
    }

    /// Read the project and its program `id` again, now: what a good read
    /// brings ([`OpenNow`]), every file of it checked first as every read's
    /// are. Something new is followed by a read of the whole, so that the
    /// pieces say it too. `Err` leaves what is known.
    fn read_program(&mut self, id: &str) -> Result<(), String> {
        let root = self.config.target.clone();
        crate::preflight::preflight_tool(&root, Some(id))?;
        if self.takes(OpenNow::read(&root, id)?) {
            match self.in_project_view() {
                true => self.reload_project(),
                false => self.request_load(LoadWhy::Tick),
            }
        }
        Ok(())
    }

    /// The run dialog goes by what is known now. When how its program is run
    /// changed under it, it says so and its quiet time starts again; a line the
    /// person has not touched takes the new flags. Whether it did.
    pub(super) fn typed_moved(&mut self) -> bool {
        let Mode::Typed(t) = &self.mode else {
            return false;
        };
        let Asked::RunWith(id) = &t.asked else {
            return false;
        };
        let flags = self.tool_run(id).and_then(|r| r.flags);
        // From the change, not from the last key: a read brings one at any time.
        let at = Instant::now().max(self.now).max(t.opened);
        let Mode::Typed(t) = &mut self.mode else {
            return false;
        };
        if flags == t.from {
            return false;
        }
        if t.input == line_of(t.from.as_ref()) {
            t.input = line_of(flags.as_ref());
        }
        t.from = flags;
        t.problem = None;
        t.moved = true;
        t.opened = at;
        true
    }

    /// How tool `id`'s program is run now, as last read.
    pub fn tool_run(&self, id: &str) -> Option<ToolRun> {
        match self.project.as_ref().and_then(|p| p.runs.get(id)) {
            Some(r) => Some(r.clone()),
            None => ToolRun::read(&self.config.target, id).ok(),
        }
    }

    /// Accepted program `id` has its whole-program check off: a program of
    /// the map (not a library) whose configuration has no such check, or
    /// one whose check is on with the flags the person typed, which this
    /// session's trial saw give it nothing to compare.
    pub fn run_with_off(&self, id: &str) -> bool {
        let program = self.project_offered(id).is_none_or(|o| o.kind == "main");
        program
            && self.tool_run(id).is_some_and(|r| match r.flags {
                None => true,
                Some(flags) => self
                    .trial(id)
                    .is_some_and(|t| t.typed_in_vain() && t.flags == flags),
            })
    }

    /// Why program `id`'s run step comes first, as the Next line's
    /// reason says it ([`App::run_with_off`]).
    pub fn run_with_why(&self, id: &str) -> &'static str {
        if self.tool_run(id).is_some_and(|r| r.flags.is_some()) {
            "its whole-program check compares nothing yet"
        } else {
            "its whole-program check is off"
        }
    }

    /// What this session's trial of `id` saw, while the program's file still
    /// says what that accept wrote: a check turned on or off, or run with
    /// other flags, since then is not that trial's.
    pub fn trial_that_stands(&self, id: &str) -> Option<&Trial> {
        let now = self.tool_run(id)?.flags;
        self.trial(id).filter(|t| match &now {
            None => !t.on,
            Some(flags) => t.on && t.flags == *flags,
        })
    }

    /// The open tool, when it is one the project map made and its
    /// program's whole-program check is off: the run dialog is its way
    /// out.
    pub fn open_tool_run_off(&self) -> Option<String> {
        self.mapped_tool()
            .filter(|id| self.tool_run(id).is_some_and(|r| r.flags.is_none()))
    }

    /// The open tool, when the project map made it and it is a program (a
    /// library is not run): how it is run is its run dialog's, at any time.
    pub fn run_dialog_tool(&self) -> Option<String> {
        self.mapped_tool().filter(|id| {
            self.project_offered(id).is_none_or(|o| o.kind == "main") && self.tool_run(id).is_some()
        })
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

    /// What this session saw of program `id`'s last trial, while it is the same
    /// program: accepted elsewhere since from other C, or with other files
    /// chosen, it is not.
    pub fn trial(&self, id: &str) -> Option<&Trial> {
        let seen = self.trials.get(id)?;
        (seen.of == self.tried(id)).then_some(&seen.trial)
    }

    /// The program `id` is now, as its trial is kept for it.
    fn tried(&self, id: &str) -> Option<Tried> {
        self.tool_run(id).map(|r| (r.picks, r.map))
    }

    /// The accept of `id` ended well, `trial` what it showed.
    pub(crate) fn trial_seen(&mut self, id: &str, trial: Option<Trial>) {
        let of = self.tried(id);
        match trial {
            Some(trial) => self.trials.insert(id.to_string(), TrialSeen { trial, of }),
            None => self.trials.remove(id),
        };
    }

    /// The flags of the build statement when the build dialog may replace
    /// it: the shape it writes, only its flags the person's.
    pub fn simple_build_flags(&self) -> Option<Vec<String>> {
        let root = &self.config.target;
        let from = config::example_from(&harness_oracle::projectmap::build_files(root));
        let plain = std::fs::symlink_metadata(root.join(config::CONFIG_FILE))
            .is_ok_and(|m| m.file_type().is_file());
        plain
            .then(|| config::simple_statement_flags(root, from))
            .flatten()
    }

    /// The dialog opens with what holds now: the build's flags when the
    /// statement is the dialog's own shape, the program's flags when its
    /// whole-program check is on.
    pub(super) fn open_typed(&mut self, asked: Asked) {
        let from = match &asked {
            Asked::Build => self.simple_build_flags(),
            Asked::RunWith(id) => self.tool_run(id).and_then(|r| r.flags),
        };
        self.mode = Mode::Typed(Box::new(Typed {
            asked,
            input: line_of(from.as_ref()),
            problem: None,
            opened: self.now,
            moved: false,
            from,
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
                let flags = self.tool_run(id).and_then(|r| r.flags);
                let first = match (flags, self.trial(id)) {
                    // On as the person said, but it compares nothing.
                    (Some(_), Some(trial)) if self.run_with_off(id) => trial.line(),
                    (Some(flags), _) => format!(
                        "Its whole-program check is on: it is run with {}.",
                        run_words(&flags)
                    ),
                    (None, _) => self.trial_that_stands(id).map_or_else(
                        || {
                            "Its whole-program check is off until you say how the program is run."
                                .into()
                        },
                        Trial::line,
                    ),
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
            _ if key.code == KeyCode::Esc || ctrl_c => {
                self.notice = notice("not now: nothing changed");
                // Seen and left: the Next step after the set-up moves on,
                // and so does the start screen when it was opened there.
                if let Asked::RunWith(id) = &t.asked {
                    self.ask_run = None;
                    // Whether that leaves it unanswered is for what holds now.
                    // While it cannot be read, what is known stands.
                    let _ = self.read_program(id);
                    self.start_run_not_now(id);
                }
            }
            KeyCode::Enter
                if now.saturating_duration_since(t.opened) < crate::dialog::ARM_QUIET =>
            {
                self.mode = Mode::Typed(Box::new(t));
            }
            KeyCode::Enter => match t.asked.clone() {
                Asked::Build => {
                    let pending = self.build_pending(&t.input);
                    match pending.and_then(|p| self.confirm_gate(&p).map(|()| p)) {
                        Ok(p) => return Command::Spawn(p),
                        Err(why) => {
                            t.problem = Some(why);
                            self.mode = Mode::Typed(Box::new(t));
                        }
                    }
                }
                Asked::RunWith(id) => return self.run_with_enter(&id, t),
            },
            KeyCode::Char('e') if plain && t.asked == Asked::Build && t.input.is_empty() => {
                return self.start_edit(super::features_edit::DraftKind::BuildConfig);
            }
            KeyCode::Backspace => {
                t.input.pop();
                t.problem = None;
                t.moved = false;
                self.mode = Mode::Typed(Box::new(t));
            }
            KeyCode::Char(c) if plain && !c.is_control() => {
                if t.input.len() + c.len_utf8() <= MAX_INPUT {
                    t.input.push(c);
                }
                t.problem = None;
                t.moved = false;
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

    /// Enter in the run dialog `t` of program `id`: it reads, then decides by
    /// what that read brought. Flags said elsewhere meanwhile are shown, and
    /// nothing runs; what refuses an accept is what holds now; a file the
    /// person chose that is no longer there to choose is asked about again.
    fn run_with_enter(&mut self, id: &str, mut t: Typed) -> Command {
        self.mode = Mode::Typed(Box::new(t.clone()));
        let read = self.read_program(id);
        if read.is_ok() && self.typed_moved() {
            return Command::None;
        }
        let decided = match read {
            Err(why) => {
                // The screens say it too, once it is read as they read it.
                self.request_load(LoadWhy::Tick);
                Err(format!(
                    "the project cannot be read: {}",
                    self.reason_line(&why)
                ))
            }
            Ok(()) => self.run_with_decided(id, &t.input),
        };
        match decided {
            Ok(Decided::Run(p)) => {
                self.mode = Mode::Normal;
                Command::Spawn(*p)
            }
            Ok(Decided::Choose(pick)) => {
                self.mode = Mode::Normal;
                self.choose_again(pick);
                Command::None
            }
            Err(why) => {
                t.problem = Some(why);
                t.moved = false;
                self.mode = Mode::Typed(Box::new(t));
                Command::None
            }
        }
    }

    /// What Enter does with the flags `input` for program `id`, by what was
    /// just read.
    fn run_with_decided(&mut self, id: &str, input: &str) -> Result<Decided, String> {
        if let Some(why) = run_with_problem(input) {
            return Err(why);
        }
        // Nothing is chosen from a map that cannot be read.
        if let Some(Err(why)) = self.project.as_ref().map(|p| &p.map) {
            return Err(why.clone());
        }
        let run = self.tool_run(id);
        let run_name = run.as_ref().map(|r| r.run_name.clone()).unwrap_or_default();
        let found = self.keeps_of(id, run.as_ref());
        let flags = accept::flag_words(input).join(" ");
        let p = self.accept_again(id, &found.keeps, &run_name, &flags)?;
        self.confirm_gate(&p)?;
        if found.gone.is_empty() {
            return Ok(Decided::Run(Box::new(p)));
        }
        if !found.open {
            return Err(format!(
                "{} The project's map has no such choice to make now: accept the program again from \
                 the project view, then say how it is run",
                super::project_view::gone_words(&found.gone)
            ));
        }
        Ok(Decided::Choose(Pick {
            id: id.to_string(),
            kept: found.kept,
            asked: found.asked,
            keeps: found.keeps,
            run_name: false,
            again: Some(Again {
                flags,
                run_name,
                gone: found.gone,
            }),
        }))
    }

    /// Accept `id` again, run with `flags` under `run_name`, the files the
    /// person chose by their paths (`keeps`): made anew each time, from the
    /// configuration and the map as they are.
    pub(super) fn accept_again(
        &self,
        id: &str,
        keeps: &[String],
        run_name: &str,
        flags: &str,
    ) -> Result<Pending, String> {
        let mut words = project::argv(
            project::Act::Accept,
            &self.config.target,
            self.project_map(),
            id,
            keeps,
            Some(run_name).filter(|n| !n.is_empty()),
        );
        words.push(format!("--run-with={flags}"));
        let unit = Some(id.to_string());
        self.project_pending(Act::ProjectAccept, format!("Accept {id}"), unit, words)
    }

    /// What the files the person chose come to on the map as it is now: each
    /// set it asks about is answered with the one they chose from it
    /// ([`chosen_of`]), by its path; those no set offers any more are gone.
    fn keeps_of(&self, id: &str, run: Option<&ToolRun>) -> Keeps {
        let mut out = Keeps::default();
        let chosen: Vec<&Chosen> = run
            .iter()
            .flat_map(|r| &r.picks)
            .filter(|p| p.by == "person")
            .collect();
        let (mut seen, mut used) = (Vec::new(), Vec::new());
        if let Some(o) = self.project_offered(id) {
            while let Some(h) = o.next_held(&out.kept, &seen) {
                seen.push(h.set.clone());
                let of = chosen_of(&chosen, h);
                let Some((p, (index, path))) = of else {
                    out.open = true;
                    continue;
                };
                used.push(p);
                out.keeps.push(format!("{}={path}", h.set));
                out.kept.push(index.clone());
                out.asked.push(h.set.clone());
            }
        }
        out.gone = (chosen.iter())
            .filter(|p| !used.contains(*p))
            .map(|p| p.keep.clone())
            .collect();
        out
    }

    /// The ending words of an accept of `id` that ended well: what its
    /// trial settled, read from its configuration as written and the
    /// trial's own event: led by what it means when the person's flags give
    /// the check nothing to compare. `None` for a library.
    pub(super) fn accept_ending(&self, id: &str, seen: Option<&Trial>) -> Option<String> {
        if self.project_offered(id).is_some_and(|o| o.kind != "main") {
            return None;
        }
        let run = ToolRun::read(&self.config.target, id).ok()?;
        Some(match (run.flags, seen) {
            (Some(_), Some(trial)) if trial.in_vain_ending().is_some() => {
                trial.in_vain_ending().unwrap_or_default()
            }
            (Some(flags), seen) => format!(
                "its whole-program check is on, the program run with {}{}",
                run_words(&flags),
                match seen.is_some_and(Trial::same_as_typed) {
                    true => "; it printed the same for each sample",
                    false => "",
                }
            ),
            (None, Some(seen)) => format!("its whole-program check is off: {}", seen.short()),
            (None, None) => "its whole-program check is off".into(),
        })
    }

    /// A project act's Pending: the harness, then `words`, as
    /// [`App::ask_project`] spawns them (an accept gets `--json` at its spawn, [`spawn_argv`](super::spawn_argv)).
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

    /// The trial is read from its event, each shape the accept prints:
    /// another program's event, or another kind, is no trial.
    #[test]
    fn the_trial_is_read_from_the_accepts_event() {
        let ran = r#"{"k":"whole-program-trial","id":"t-x","flags":["-9"],"by":"person","tried":true,"runs":[{"sample":"empty","ended":"error","exit":2,"stdout_bytes":0,"stderr_first_line":"usage: x [-d] file"},{"sample":"text","ended":"well","exit":0,"stdout_bytes":12}],"on":true,"changed":true}"#;
        let t = Trial::from_event("t-x", ran).unwrap();
        assert_eq!(t.flags, ["-9"]);
        assert!(t.by_person && t.tried && t.on && t.typed_in_vain());
        assert_eq!(
            t.evidence(),
            "ended with an error on some samples (it said: \"usage: x [-d] file\")"
        );
        assert_eq!(Trial::from_event("t-other", ran), None);
        assert_eq!(
            Trial::from_event("t-x", r#"{"k":"project-accept","id":"t-x"}"#),
            None
        );
        let no_sandbox = r#"{"k":"whole-program-trial","id":"t-x","flags":[],"by":"accept","tried":false,"runs":[],"on":false,"changed":false}"#;
        let t = Trial::from_event("t-x", no_sandbox).unwrap();
        assert!(!t.tried && !t.typed_in_vain());
        assert_eq!(t.short(), "it was not tried here (no sandbox)");
        let could_not = r#"{"k":"whole-program-trial","id":"t-x","flags":[],"by":"accept","tried":true,"not_tried":"the build failed (cc exited 1)","runs":[],"on":false,"changed":false}"#;
        let t = Trial::from_event("t-x", could_not).unwrap();
        assert_eq!(
            t.line(),
            "It could not be tried with no flags (the build failed (cc exited 1)), so its \
             whole-program check is off."
        );
        let good = r#"{"k":"whole-program-trial","id":"t-x","flags":["-d"],"by":"person","tried":true,"runs":[{"sample":"text","ended":"well","stdout_bytes":5}],"on":true,"changed":true}"#;
        let t = Trial::from_event("t-x", good).unwrap();
        assert!(t.compares_something() && !t.typed_in_vain());
        assert_eq!(t.in_vain_ending(), None);
        // Absent, the runs did not all print the same.
        assert!(!t.same_output && !t.same_as_typed());
    }

    /// The start screen's one line, for each way a trial can come out that
    /// leaves something to say.
    #[test]
    fn the_start_screens_line_is_what_the_trial_saw() {
        let run = |ended: &str, bytes: u64, said: &str| {
            let said = match said {
                "" => String::new(),
                s => format!(r#","stderr_first_line":"{s}""#),
            };
            format!(r#"{{"sample":"text","ended":"{ended}","stdout_bytes":{bytes}{said}}}"#)
        };
        let of = |flags: &str, by: &str, more: &str, runs: &[String]| {
            let line = format!(
                r#"{{"k":"whole-program-trial","id":"t-x","flags":[{flags}],"by":"{by}",{more}"runs":[{}],"on":{},"changed":false}}"#,
                runs.join(","),
                by == "person"
            );
            Trial::from_event("t-x", &line).unwrap()
        };
        let three = |r: String| vec![r.clone(), r.clone(), r];
        let same = r#""tried":true,"same_output":true,"#;
        let t = of("", "accept", same, &three(run("well", 32, "")));
        assert!(t.same_output && !t.same_as_typed() && !t.typed_in_vain());
        assert_eq!(
            t.start_line(),
            "Without flags it printed the same for each of the three sample files"
        );
        let t = of(r#""-h""#, "person", same, &three(run("well", 32, "")));
        assert!(t.same_as_typed() && !t.typed_in_vain());
        let tried = r#""tried":true,"#;
        assert_eq!(
            of(
                "",
                "accept",
                tried,
                &three(run("error", 0, "usage: x -9 file"))
            )
            .start_line(),
            "Without flags it ended with an error on the samples (it said: \"usage: x -9 file\")"
        );
        assert_eq!(
            of("", "accept", tried, &three(run("well", 0, ""))).start_line(),
            "Without flags it ended well each time but printed nothing on any sample"
        );
        assert_eq!(
            of(r#""-q""#, "person", tried, &three(run("well", 0, ""))).start_line(),
            "With -q it ended well each time but printed nothing on any sample"
        );
        let not = r#""tried":true,"not_tried":"it did not build: error: no x.h","#;
        assert_eq!(
            of("", "accept", not, &[]).start_line(),
            "Without flags it could not be run (it did not build: error: no x.h)"
        );
        assert_eq!(
            of("", "accept", r#""tried":false,"#, &[]).start_line(),
            "Without flags it was not tried: there is no sandbox here to run it in safely"
        );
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
}
