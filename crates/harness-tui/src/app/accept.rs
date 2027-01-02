//! The one door of `harness project accept` in the cockpit. Every way the
//! person starts one ([`Way`]) ends in [`App::accept`], at the moment the
//! command would start: it reads the project, decides by that read, and makes
//! the command from it. What the person was shown goes with the asking
//! ([`Ask`]); where the files no longer agree with that, nothing runs, and what
//! holds now is shown with what changed.
//!
//! No other code can start one: the loop runs an accept only as an
//! [`Accepting`], whose field and making are private to this module, and a
//! [`Pending`] called an accept starts nothing ([`super::spawn_argv`]). An
//! [`Accepting`] is no copy of another: one reading starts one accept.

use super::project_view::ProjectNow;
use super::typed_ask::{run_with_problem, ToolRun};
use super::{notice, Act, App, Command, LoadWhy, Menu, Mode, Pending};
use crate::menu::{item, Action};
use crate::project::{self, HeldSet, Offered};
use harness_core::config::Pick as Chosen;
use harness_core::text::safe_line;
use harness_oracle::projectmap::accept::flag_words;
use ratatui::text::Span;
use std::ffi::OsString;

/// The ways the person starts an accept. Each is walked against every change
/// another terminal makes meanwhile (the tests' `accept_ways`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The run dialog: its Enter starts it.
    RunDialog,
    /// A program's Accept in the project view, or taken on the start screen
    /// when a file is to be chosen for it: its box's Accept starts it.
    Accept,
    /// The same under a run name typed first.
    AcceptNamed,
    /// An accepted program's Accept again.
    AcceptAgain,
    /// The start screen's first steps: that Space allowed it, no box asks.
    FirstSteps,
    /// `t` after an accept that could not start, or met a lock: its box again.
    TryAgain,
}

impl Way {
    /// Every way.
    pub const ALL: [Way; 6] = [
        Way::RunDialog,
        Way::Accept,
        Way::AcceptNamed,
        Way::AcceptAgain,
        Way::FirstSteps,
        Way::TryAgain,
    ];

    /// It starts without a box, while nothing changed and no file is chosen.
    fn at_once(self) -> bool {
        matches!(self, Way::RunDialog | Way::FirstSteps)
    }
}

/// How the program was accepted, as the person saw it when they were asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Saw {
    /// The run dialog: only how the program is run.
    Line(Option<Vec<String>>),
    /// All the screens know of it: `None` when it was not accepted.
    Tool(Option<ToolRun>),
}

impl Saw {
    /// How it was run.
    fn flags(&self) -> Option<&Vec<String>> {
        match self {
            Saw::Line(flags) => flags.as_ref(),
            Saw::Tool(run) => run.as_ref()?.flags.as_ref(),
        }
    }

    /// What is different in `now`, in words.
    fn changed(&self, now: Option<&ToolRun>) -> Option<&'static str> {
        if let (Saw::Tool(None), Some(_)) = (self, now) {
            return Some("This program was accepted");
        }
        if let (Saw::Tool(Some(_)), None) = (self, now) {
            return Some("What this program was accepted with was taken away");
        }
        if self.flags() != now.and_then(|r| r.flags.as_ref()) {
            return Some("How this program is run was changed");
        }
        let (Saw::Tool(Some(was)), Some(now)) = (self, now) else {
            return None;
        };
        if was.picks != now.picks {
            Some("The files this program keeps were changed")
        } else if was.run_name != now.run_name {
            Some("This program's run name was changed")
        } else {
            None
        }
    }
}

/// The run name of the accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Name {
    /// The one it has; else the program file's own.
    AsItIs,
    /// The person types one first.
    ToType,
    /// The one they typed.
    Typed(String),
}

/// A file chosen from a menu, and the files it was chosen from: paths, as the
/// menu showed them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Every file of the menu, in order of their names.
    of: Vec<String>,
    /// The one to keep.
    keep: String,
}

/// The files of `h`, as a [`Choice`] holds them.
fn files_of(h: &HeldSet) -> Vec<String> {
    let mut of: Vec<String> = h.definers.iter().map(|(_, path)| path.clone()).collect();
    of.sort();
    of
}

/// What a box showed: the command, and its title and words.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    argv: Vec<OsString>,
    words: (String, Vec<String>),
}

/// An accept being asked about: what the person said so far, and what they were
/// shown while they did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    way: Way,
    /// The program or library.
    id: String,
    /// The flags typed in the run dialog. `None`: how it is run stays as it is.
    flags: Option<String>,
    name: Name,
    /// The files chosen while asking.
    chosen: Vec<Choice>,
    /// Why files chosen in an earlier accept are asked about again.
    gone: Option<String>,
    saw: Saw,
    /// What changed since, for what is shown next.
    news: Option<String>,
    /// Its box, once one was shown.
    shown: Option<Box<Shown>>,
}

impl Ask {
    /// Of `id`, by `way`, over what the person saw.
    pub(super) fn new(way: Way, id: &str, saw: Saw) -> Ask {
        Ask {
            way,
            id: id.to_string(),
            flags: None,
            name: match way {
                Way::AcceptNamed => Name::ToType,
                _ => Name::AsItIs,
            },
            chosen: Vec::new(),
            gone: None,
            saw,
            news: None,
            shown: None,
        }
    }

    /// The run dialog's: `flags` typed over the line that held `from`.
    pub(super) fn run_with(id: &str, flags: &str, from: Option<Vec<String>>) -> Ask {
        Ask {
            flags: Some(flags.to_string()),
            ..Ask::new(Way::RunDialog, id, Saw::Line(from))
        }
    }

    /// With the run name typed (nothing typed: the one it has, or its own).
    pub(super) fn named(mut self, name: String) -> Ask {
        self.name = match name.is_empty() {
            true => Name::AsItIs,
            false => Name::Typed(name),
        };
        self
    }
}

/// A row of the menu that asks which file to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepRow {
    ask: Ask,
    choice: Choice,
}

/// An accept that starts now. Only [`App::accept`] makes one.
#[derive(Debug, PartialEq, Eq)]
pub struct Accepting(Pending);

impl Accepting {
    /// The argv it is started with: as shown, but with the events stream on
    /// (`--json` after the harness), so its trial is read from its
    /// `whole-program-trial` event; the command the box shows, and the one
    /// offered again, stay the person's own.
    pub fn argv(&self) -> Vec<OsString> {
        let mut argv = self.0.argv.clone();
        argv.insert(1, OsString::from("--json"));
        argv
    }

    /// The command as the log and the activity panel keep it.
    pub fn into_pending(self) -> Pending {
        self.0
    }
}

impl std::ops::Deref for Accepting {
    type Target = Pending;

    fn deref(&self) -> &Pending {
        &self.0
    }
}

/// A file chosen in an earlier accept that nobody is asked about any more.
struct Gone {
    file: String,
    /// The one of its choices that links now, when linking settled it.
    links: Option<String>,
}

/// Why the person is asked to choose again: what they chose before.
fn gone_words(gone: &[Gone]) -> String {
    let not_there: Vec<String> = (gone.iter().filter(|g| g.links.is_none()))
        .map(|g| safe_line(&g.file))
        .collect();
    let mut said = match not_there.as_slice() {
        [] => Vec::new(),
        [one] => vec![format!(
            "{one}, which you chose before, is no longer one of the files to keep."
        )],
        many => vec![format!(
            "{}, which you chose before, are no longer among the files to keep.",
            many.join(" and ")
        )],
    };
    said.extend(gone.iter().filter_map(|g| {
        let links = safe_line(g.links.as_ref()?);
        let file = safe_line(&g.file);
        Some(format!(
            "{file}, which you chose before, does not link any more: of those files only {links} \
             does."
        ))
    }));
    said.join(" ")
}

/// The file of `chosen` the person chose from the files of `h`, and that file
/// there: of the choices whose file is one of them, the one made between the
/// most of these files. None when two such choices kept different ones: which
/// is this set's is then the person's to say.
fn chosen_of<'c, 'h>(
    chosen: &[&'c Chosen],
    h: &'h HeldSet,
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

/// What the files chosen come to on the map as it is now.
#[derive(Default)]
struct Files {
    /// The `--keep set=path` of each.
    keeps: Vec<String>,
    /// The first set nobody answered.
    next: Option<HeldSet>,
    /// The files chosen in an earlier accept that answer nothing now.
    gone: Vec<Gone>,
    /// The choices made while asking that answer a set of today.
    chosen: Vec<Choice>,
}

/// Each set `o` asks about is answered with the file chosen from just these
/// files while asking (`chosen`), or else the one of an earlier accept
/// (`before`, [`chosen_of`]). One of `before` that linking settled the same way
/// is kept as the person's.
fn files(o: &Offered, chosen: &[Choice], before: &[&Chosen]) -> Files {
    let mut out = Files::default();
    let (mut kept, mut seen) = (Vec::new(), Vec::new());
    let mut used: Vec<&Chosen> = Vec::new();
    while let Some(h) = o.next_held(&kept, &seen) {
        seen.push(h.set.clone());
        let of = files_of(h);
        let now = chosen.iter().find(|c| c.of == of);
        let keep = match now {
            Some(c) => h.definers.iter().find(|(_, path)| *path == c.keep),
            None => chosen_of(before, h).map(|(p, keep)| {
                used.push(p);
                keep
            }),
        };
        out.chosen.extend(now.cloned());
        let Some((index, path)) = keep else {
            out.next.get_or_insert_with(|| h.clone());
            continue;
        };
        out.keeps.push(format!("{}={path}", h.set));
        kept.push(index.clone());
    }
    for p in before.iter().filter(|p| !used.contains(*p)) {
        let settled = o.settled.iter().find(|s| s.definers.contains(&p.keep));
        match settled {
            Some(s) if s.keep == p.keep => {
                let keep = format!("{}={}", s.set, s.keep);
                if !out.keeps.contains(&keep) {
                    out.keeps.push(keep);
                }
            }
            _ => out.gone.push(Gone {
                file: p.keep.clone(),
                links: settled.map(|s| s.keep.clone()),
            }),
        }
    }
    out
}

/// What is said when the files the person chose from are others now.
const OTHER_FILES: &str = "The files to choose from were changed";

/// What is said when the program does not link as it is any more.
const OTHER_MAP: &str = "What the map says of this program was changed";

/// What is said when the box would say something else now.
const OTHER_WORDS: &str = "What this box says was changed";

/// What the person can do about a file that cannot be read: it is named before.
/// Not to move the program's own file away: with it goes what its tries are held
/// to, so nothing says any more that one of them waits for an answer.
pub(super) const MEND: &str = "put that right, then try again";

/// `what` was changed by someone else, and the person looks again.
fn look_again(what: &str) -> String {
    format!("{what} elsewhere in the meantime: look again before you accept it.")
}

impl App {
    /// The one way an accept starts: read, then decide by what was just read,
    /// then make the command from it. `Ok` is the accept, or nothing: what has
    /// to be chosen, typed or looked at first is open then. `Err` is what
    /// refuses it, in words.
    pub(super) fn accept(&mut self, mut ask: Ask) -> Result<Command, String> {
        let id = ask.id.clone();
        if let Err(why) = self.read_to_accept(&ask) {
            // The screens say it too, once it is read as they read it.
            if !self.in_project_view() {
                self.request_load(LoadWhy::Tick);
            }
            let why = self.reason_line(&why);
            return Err(format!("the project cannot be read: {why} — {MEND}"));
        }
        let now = self.tool_run(&id);
        // What the person saw, and what the files say.
        if let Some(what) = ask.saw.changed(now.as_ref()) {
            let flags = now.as_ref().and_then(|r| r.flags.as_ref());
            if let Some(typed) = ask.flags.as_ref().filter(|_| ask.saw.flags() != flags) {
                // Flags were typed over others than it has now: its dialog.
                let (typed, from) = (typed.clone(), ask.saw.flags().cloned());
                self.run_dialog_again(&id, typed, from);
                return Ok(Command::None);
            }
            ask.news = Some(look_again(what));
        }
        ask.saw = Saw::Tool(now.clone());
        // What refuses it.
        if let Some(why) = ask.flags.as_deref().and_then(run_with_problem) {
            return Err(why);
        }
        if let Some(Err(why)) = self.project.as_ref().map(|p| &p.map) {
            // Nothing is chosen from a map that cannot be read.
            return Err(why.clone());
        }
        let offered = self.project_offered(&id).cloned();
        if ask.flags.is_none() {
            let o = offered.as_ref().ok_or("it is no longer in the map")?;
            if let Some(why) = self.accept_needs(o) {
                return Err(why);
            }
        }
        // The files it keeps.
        let before: Vec<&Chosen> = (now.iter())
            .filter(|_| ask.flags.is_some())
            .flat_map(|r| &r.picks)
            .filter(|p| p.by == "person")
            .collect();
        let found = match &offered {
            Some(o) => files(o, &ask.chosen, &before),
            None => Files {
                gone: (before.iter())
                    .map(|p| Gone {
                        file: p.keep.clone(),
                        links: None,
                    })
                    .collect(),
                ..Files::default()
            },
        };
        if found.chosen.len() < ask.chosen.len() {
            ask.news.get_or_insert_with(|| look_again(OTHER_FILES));
        }
        ask.chosen = found.chosen;
        if ask.way.at_once() {
            // Refused now rather than after a file was chosen.
            let p = self.accept_pending(&ask, &found.keeps, now.as_ref(), offered.as_ref())?;
            self.confirm_gate(&p)?;
        }
        let gone = (!found.gone.is_empty()).then(|| gone_words(&found.gone));
        let asks = ask.flags.is_none() || gone.is_some() || ask.gone.is_some();
        if let (Some(h), Some(o), true) = (&found.next, &offered, asks) {
            ask.gone = gone.or(ask.gone);
            self.keep_menu(ask, o, h);
            self.start_asks();
            return Ok(Command::None);
        }
        if let Some(gone) = gone.filter(|_| ask.chosen.is_empty()) {
            return Err(format!(
                "{gone} The project's map has no such choice to make now: accept the program \
                 again from the project view, then say how it is run"
            ));
        }
        if ask.name == Name::ToType {
            self.mode = Mode::RunName {
                input: String::new(),
                id,
                ask: Box::new(ask),
            };
            return Ok(Command::None);
        }
        let linked = (offered.as_ref()).is_some_and(|o| o.state == project::State::Linked);
        let as_it_is = ask.chosen.is_empty() && ask.shown.is_none();
        if ask.way == Way::FirstSteps && as_it_is && !linked {
            // The first steps take only a program that links as it is.
            ask.news.get_or_insert_with(|| look_again(OTHER_MAP));
        }
        // The command, and whether it is the one the person said yes to.
        let mut p = self.accept_pending(&ask, &found.keeps, now.as_ref(), offered.as_ref())?;
        let shown = Shown {
            argv: p.argv.clone(),
            words: self.dialog_words(&p),
        };
        let agreed = match &ask.shown {
            Some(was) => **was == shown,
            None => ask.way.at_once() && ask.chosen.is_empty(),
        };
        if agreed && ask.news.is_none() {
            self.confirm_gate(&p)?;
            self.mode = Mode::Normal;
            p.accept = Some(Box::new(ask));
            return Ok(Command::Accept(Accepting(p)));
        }
        let other = ask.shown.is_some().then(|| look_again(OTHER_WORDS));
        let news = ask.news.take().or(other);
        ask.shown = Some(Box::new(shown));
        p.accept = Some(Box::new(ask));
        self.ask(p);
        self.start_asks();
        if let (Some(news), Mode::Dialog(c)) = (news, &mut self.mode) {
            c.body.insert(0, news);
        }
        Ok(Command::None)
    }

    /// [`App::accept`], a refusal said ([`App::say_refused`]).
    pub(super) fn accept_said(&mut self, ask: Ask) -> Command {
        let id = ask.id.clone();
        self.accept(ask).unwrap_or_else(|why| {
            self.say_refused(&format!("Accept {id}"), why);
            Command::None
        })
    }

    /// `what` was refused, for `why`. The status line is cut at the window's
    /// width, and the way out comes last: one it has no room for is shown whole
    /// on a card, and the box where a name is typed comes back after it. On the
    /// start screen it stands under the action, where it wraps.
    pub(crate) fn say_refused(&mut self, what: &str, why: String) {
        let said = format!("{what}: {why}");
        let width = match self.layout.frame.width {
            0 => 80,
            w => usize::from(w),
        };
        if self.start.up {
            self.start.note = Some(said.clone());
            self.start.came = false;
        } else if Span::raw(said.as_str()).width() + 1 > width {
            let typing = matches!(self.mode, Mode::RunName { .. });
            let under = std::mem::replace(&mut self.mode, Mode::Normal);
            self.mode = Mode::Explain {
                title: what.to_string(),
                lines: vec![why],
                scroll: 0,
                back: typing.then(|| Box::new(under)),
            };
        }
        self.notice = notice(said);
    }

    /// Read what the accept of `ask` goes by: the project, and the program when
    /// it is accepted. `Err` leaves what is known.
    fn read_to_accept(&mut self, ask: &Ask) -> Result<(), String> {
        let root = self.config.target.clone();
        let file =
            harness_core::config::tool_dir(&root, &ask.id).join(harness_core::config::CONFIG_FILE);
        if ask.flags.is_some() || std::fs::symlink_metadata(&file).is_ok() {
            return self.read_program(&ask.id);
        }
        let Some(p) = self.project.as_mut() else {
            return Ok(());
        };
        let known = p.runs.remove(&ask.id).is_some() | p.progress.remove(&ask.id).is_some();
        if p.takes_project(ProjectNow::read(&root)) || known {
            self.shows_what_is_new();
        }
        Ok(())
    }

    /// The Pending of the accept of `ask`, which keeps `keeps`, of the program
    /// accepted as `now`. It starts nothing.
    fn accept_pending(
        &self,
        ask: &Ask,
        keeps: &[String],
        now: Option<&ToolRun>,
        offered: Option<&Offered>,
    ) -> Result<Pending, String> {
        let target = self.config.target.to_string_lossy().into_owned();
        let words = ["project", "accept", &ask.id, "--target", &target];
        let mut words: Vec<String> = words.map(String::from).into();
        for keep in keeps {
            words.extend(["--keep".to_string(), keep.clone()]);
        }
        // Without `--run-name` the command names it by its file, whatever it is
        // called now.
        let own = |o: &Offered| {
            let file = o.path.rsplit('/').next().unwrap_or(&o.path);
            file.strip_suffix(".c").unwrap_or(file).to_string()
        };
        let name = match &ask.name {
            Name::Typed(name) => Some(name),
            _ => (now.map(|r| &r.run_name)).filter(|name| {
                !name.is_empty()
                    && (ask.flags.is_some()
                        || offered.is_some_and(|o| o.kind == "main" && own(o) != **name))
            }),
        };
        if let Some(name) = name {
            words.extend(["--run-name".to_string(), name.clone()]);
        }
        if let Some(flags) = &ask.flags {
            words.push(format!("--run-with={}", flag_words(flags).join(" ")));
        }
        let (label, unit) = (format!("Accept {}", ask.id), Some(ask.id.clone()));
        self.project_pending(Act::ProjectAccept, label, unit, words)
    }

    /// The menu that asks which file of `h` to keep. Each of its rows holds the
    /// path it shows.
    fn keep_menu(&mut self, mut ask: Ask, o: &Offered, h: &HeldSet) {
        // The files numbered, none recommended; the one the model advises
        // marked, and its why above them. The set and definer ids stay out of
        // it: they are another file's once the map is made again.
        let advice = self.project.as_ref().and_then(|p| p.advice.get(&h.set));
        ask.shown = None;
        let mut note = Vec::new();
        note.extend(ask.news.take());
        note.extend(ask.gone.clone());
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
        let of = files_of(h);
        let row = |(n, (index, path)): (usize, &(String, String))| {
            let mark = match advice.is_some_and(|a| &a.keep == index) {
                true => format!("  {}", project::ADVISED),
                false => String::new(),
            };
            let choice = Choice {
                of: of.clone(),
                keep: path.clone(),
            };
            let ask = ask.clone();
            item(
                format!("{}  {}{mark}", n + 1, safe_line(path)),
                Action::Keep(Box::new(KeepRow { ask, choice })),
                None,
            )
        };
        let items = h.definers.iter().enumerate().map(row).collect();
        // The highlight starts on the advised file: nothing is picked until
        // Enter, so a second Enter never takes the other one.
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
    }

    /// A file chosen in that menu.
    pub(crate) fn keep_chosen(&mut self, row: &KeepRow) -> Command {
        let mut ask = row.ask.clone();
        ask.chosen.push(row.choice.clone());
        self.accept_said(ask)
    }

    /// `t`: the command `p`, which did not start or met a lock, is asked again.
    pub(super) fn try_it_again(&mut self, p: Pending) -> Command {
        let Some(ask) = p.accept.clone() else {
            self.ask(p);
            return Command::None;
        };
        // An accept is asked from its beginning, with what was said of it.
        self.accept_said(Ask {
            way: Way::TryAgain,
            shown: None,
            ..*ask
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A row that keeps `keep`.
    pub(crate) fn a_row(keep: &str) -> KeepRow {
        KeepRow {
            ask: Ask::new(Way::Accept, "t", Saw::Tool(None)),
            choice: Choice {
                of: vec![keep.to_string()],
                keep: keep.to_string(),
            },
        }
    }

    fn held(set: &str, files: &[&str]) -> HeldSet {
        HeldSet {
            set: set.into(),
            definers: (files.iter().enumerate())
                .map(|(n, f)| (format!("{set}.{}", n + 1), f.to_string()))
                .collect(),
            under: Vec::new(),
        }
    }

    fn offered(held: Vec<HeldSet>, settled: Vec<project::Settled>) -> Offered {
        Offered {
            id: "t-a".into(),
            path: "a.c".into(),
            kind: "main".into(),
            kind_guess: "tool".into(),
            state: project::State::Held,
            held,
            settled,
            index: "p1".into(),
            problem: String::new(),
            files: None,
        }
    }

    fn before(of: &[&str], keep: &str) -> Chosen {
        Chosen {
            definers: of.iter().map(|f| f.to_string()).collect(),
            keep: keep.into(),
            by: "person".into(),
        }
    }

    /// A file chosen while asking answers only the files it was chosen from;
    /// one of an earlier accept answers a choice that has one file more.
    #[test]
    fn what_a_chosen_file_answers() {
        let two = offered(vec![held("d1", &["b.c", "a.c"])], vec![]);
        let three = offered(vec![held("d1", &["0.c", "b.c", "a.c"])], vec![]);
        let choice = Choice {
            of: vec!["a.c".into(), "b.c".into()],
            keep: "b.c".into(),
        };
        let said = files(&two, std::slice::from_ref(&choice), &[]);
        assert_eq!(said.keeps, ["d1=b.c"]);
        assert!(said.next.is_none());
        let said = files(&three, &[choice], &[]);
        assert!(said.keeps.is_empty() && said.chosen.is_empty());
        assert_eq!(said.next.map(|h| h.definers.len()), Some(3));
        let old = before(&["a.c", "b.c"], "b.c");
        assert_eq!(files(&three, &[], &[&old]).keeps, ["d1=b.c"]);
    }

    /// Linking settled what the person once chose: the same file stays their
    /// choice; another one is said as it is.
    #[test]
    fn a_choice_linking_settles() {
        let old = before(&["a.c", "b.c"], "b.c");
        let settles = |keep: &str| {
            let settled = project::Settled {
                set: "d1".into(),
                definers: vec!["a.c".into(), "b.c".into()],
                keep: keep.into(),
            };
            files(&offered(vec![], vec![settled]), &[], &[&old])
        };
        let same = settles("b.c");
        assert_eq!(same.keeps, ["d1=b.c"]);
        assert!(same.gone.is_empty());
        let other = settles("a.c");
        assert!(other.keeps.is_empty());
        assert_eq!(
            gone_words(&other.gone),
            "b.c, which you chose before, does not link any more: of those files only a.c does."
        );
    }
}
