//! Every way the cockpit starts a `project accept`
//! ([`crate::app::accept::Way::ALL`]), against every change another terminal
//! can make between the last read and the last key ([`Change::after`]). Each test
//! here changes only files, lets a read land or not, and presses the keys. What
//! starts never goes over what the files hold unless the person was told of it
//! first, and a refusal names something a screen shows.
//!
//! A new way or a new change has to be given its place in the walk, or it does
//! not compile: [`after`] and [`Change::after`] match each of them, and the walk
//! goes by them alone.
//!
//! Not walked: the statement of how the project is built, written, changed or
//! taken away; a map older than that statement; a library; a choice asked only
//! after another one; a map that cannot be read, or does not name the program
//! any more. Nor what keeps every command from starting (one at work elsewhere,
//! no `harness`), which the start screen's own tests walk.

use super::project::cockpit;
use super::start_screen::up;
use super::support::keep_answer_in;
use super::*;
use crate::app::accept::Way;
use crate::app::asks::tests::{finished_rust_try, press};
use crate::app::start_view::chain::LEFT;
use crate::app::tests::{arm, key, strs};
use crate::app::typed_ask::ToolRun;
use crate::menu::{item, Action};
use crate::testutil::{file_list_tool, TmpDir, LZG_TOOL};
use harness_core::ledger::Ledger;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const DECODE: &str = "src/other/decode.c";
const MINI: &str = "src/other/mini.c";
const A_THIRD: &str = "src/a/third.c";
const FIRST: &str = "src/0/first.c";
/// What the person types in the run dialog.
const TYPED: &str = "-k";
/// The run name they type.
const NAMED: &str = "mine";

/// What another terminal does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// The program accepted with other flags, under another run name.
    FlagsSet,
    /// The same flags, under another run name.
    NameChanged,
    /// The same flags and name, the other file kept.
    FileChanged,
    /// Its flags taken out.
    FlagsRemoved,
    /// A question posed, for a try of one of its pieces.
    QuestionPosed,
    /// An answer nobody could judge was kept, and another try accepted since.
    KeptThenAccepted,
    /// An answer nobody could judge was kept, and the C changed since.
    KeptThenOtherC,
    /// The map made again with one more file to choose from, first in its list.
    OneFileMore,
    /// The map made again without the file the person chooses.
    FileGone,
    /// The program's own file saved with a mistake.
    FileBroken,
}

impl Change {
    /// The change walked after this one: each has one, or is the last.
    fn after(self) -> Option<Change> {
        match self {
            Change::FlagsSet => Some(Change::NameChanged),
            Change::NameChanged => Some(Change::FileChanged),
            Change::FileChanged => Some(Change::FlagsRemoved),
            Change::FlagsRemoved => Some(Change::QuestionPosed),
            Change::QuestionPosed => Some(Change::KeptThenAccepted),
            Change::KeptThenAccepted => Some(Change::KeptThenOtherC),
            Change::KeptThenOtherC => Some(Change::OneFileMore),
            Change::OneFileMore => Some(Change::FileGone),
            Change::FileGone => Some(Change::FileBroken),
            Change::FileBroken => None,
        }
    }

    /// They all. One that [`Change::after`] leads to from none of the others is
    /// never constructed, and the gate's clippy refuses that.
    fn all() -> impl Iterator<Item = Change> {
        std::iter::successors(Some(Change::FlagsSet), |c| c.after())
    }

    /// Make it, in the files.
    fn made(self, w: &mut World) {
        let root = w.dir.0.clone();
        // Of a program nobody accepted yet, another terminal accepts it first;
        // the map is made again as it is.
        let of_the_map = matches!(self, Change::OneFileMore | Change::FileGone);
        if !of_the_map && w.aside().exists() {
            std::fs::rename(w.aside(), tool_dir(&root)).unwrap();
        }
        match self {
            Change::FlagsSet => w.accepted_with("other", Some("-d"), MINI),
            Change::NameChanged => w.accepted_with("other", Some("-c"), MINI),
            Change::FileChanged => w.accepted_with("lzg", Some("-c"), DECODE),
            Change::FlagsRemoved => w.accepted_with("lzg", None, MINI),
            Change::QuestionPosed => {
                let mut r = finished_rust_try("u-encode", "a-0000000000e1");
                r.outcome = "in-progress".into();
                stored(&root, &r);
            }
            Change::KeptThenAccepted => {
                let (c, driver) = kept_answer(&root);
                let mut r = finished_rust_try("u-encode", "a-0000000000e2");
                (r.unit_source, r.driver) = (c, driver);
                (r.promoted, r.step) = (true, 9);
                stored(&root, &r);
            }
            Change::KeptThenOtherC => {
                kept_answer(&root);
                let file = root.join("src/lib/encode.c");
                let c = std::fs::read_to_string(&file).unwrap();
                std::fs::write(file, c + "/* changed */\n").unwrap();
            }
            Change::OneFileMore => {
                w.files.insert(0, FIRST);
                // Of a program that links as it is, there is a choice now.
                if w.files.len() == 1 {
                    w.files.push(w.wants);
                }
                w.writes_map();
            }
            Change::FileGone => {
                let gone = w.wants;
                w.files.retain(|f| *f != gone);
                w.files.insert(0, FIRST);
                if w.files.len() == 1 {
                    w.files.push(A_THIRD);
                }
                w.wants = w.files[1];
                w.writes_map();
            }
            Change::FileBroken => {
                let file = tool_dir(&root).join("harness.toml");
                let text = std::fs::read_to_string(&file).unwrap();
                std::fs::write(file, text + "\n[oracle\n").unwrap();
            }
        }
    }
}

/// The way walked after `way`: each of them has one, or is the last.
fn after(way: Way) -> Option<Way> {
    match way {
        Way::RunDialog => Some(Way::Accept),
        Way::Accept => Some(Way::AcceptNamed),
        Way::AcceptNamed => Some(Way::AcceptAgain),
        Way::AcceptAgain => Some(Way::FirstSteps),
        Way::FirstSteps => Some(Way::TryAgain),
        Way::TryAgain => None,
    }
}

fn tool_dir(root: &Path) -> PathBuf {
    harness_core::config::tool_dir(root, LZG_TOOL)
}

fn ledger(root: &Path) -> Ledger {
    Ledger::at(root, tool_dir(root))
}

fn stored(root: &Path, r: &harness_core::attempts::AttemptRecord) {
    let dir = harness_core::attempts::attempt_dir(&ledger(root), &r.unit, &r.id);
    std::fs::create_dir_all(&dir).unwrap();
    r.store(&dir).unwrap();
}

/// A try of `u-encode`'s C of today whose answer is kept with no verdict: the
/// digests of that C and of its test program.
fn kept_answer(root: &Path) -> (String, String) {
    let ctx = harness_core::TargetContext::open(root, Some(LZG_TOOL)).unwrap();
    let ledger = ledger(root);
    let facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    let plan = harness_core::Plan::load(&ledger.plan_path()).unwrap();
    let unit = plan.units.iter().find(|u| u.id == "u-encode").unwrap();
    let lookup = harness_core::deps::Lookup::new(&plan);
    let now = harness_core::attempts::binding_as_read(&ctx, &lookup, &facts, unit).unwrap();
    let mut r = finished_rust_try("u-encode", "a-0000000000e1");
    r.outcome = "in-progress".into();
    (r.unit_source, r.driver) = now.clone();
    stored(root, &r);
    keep_answer_in(&ledger, "u-encode", &r.id, "seen");
    now
}

/// The project, the cockpit on it, and the person at its keys.
struct World {
    app: App,
    dir: TmpDir,
    /// The files the map's one choice is between; none: it links as it is.
    files: Vec<&'static str>,
    /// The file the person keeps of them.
    wants: &'static str,
    /// The first key of the way.
    first: fn(&mut App) -> Command,
    /// The files of the menu they chose from last, and the one they chose.
    chose: Option<(Vec<String>, String)>,
    /// They were told that something was changed.
    told: bool,
}

impl World {
    fn aside(&self) -> PathBuf {
        self.dir.0.join("accepted-elsewhere")
    }

    /// The project's map: its program, and its choice.
    fn writes_map(&self) {
        let of: Vec<serde_json::Value> = (self.files.iter().enumerate())
            .map(|(n, path)| serde_json::json!({"index": format!("d1.{}", n + 1), "path": path}))
            .collect();
        let links: Vec<String> = (1..=of.len()).map(|n| format!("d1.{n}")).collect();
        let (questions, sets) = match of.is_empty() {
            true => (vec![], vec![]),
            false => (
                vec!["d1"],
                vec![serde_json::json!({
                    "set": "d1", "symbols": ["lzg_decode"], "definers": of, "links": links
                })],
            ),
        };
        let map = serde_json::json!({
            "root_hash": "blake3:aa", "inputs_hash": "blake3:bb",
            "configuration": {
                "name": "make", "from": "make", "source": "stated", "proposed": false
            },
            "programs": [{
                "id": LZG_TOOL, "index": "p1", "path": "src/tools/lzg.c", "kind": "main",
                "kind_guess": "tool"
            }],
            "closures": [{
                "program": LZG_TOOL, "files": ["src/tools/lzg.c"], "questions": questions,
                "duplicates": sets, "linked": "ok"
            }]
        });
        crate::project::tests::write_map(&self.dir.0, &map.to_string());
    }

    /// The program's file, as an accept of it leaves it: `keep` chosen from two
    /// files, where the map asks.
    fn accepted_with(&self, name: &str, flags: Option<&str>, keep: &str) {
        let file = tool_dir(&self.dir.0).join("harness.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let text = text.split("[oracle.whole_program]").next().unwrap();
        let mut out = String::new();
        for l in text.lines().filter(|l| !l.starts_with("picks = ")) {
            if l.starts_with("name = ") {
                out += &format!("name = \"{name}\"\n");
                continue;
            }
            if l.starts_with("configuration = ") && !self.files.is_empty() {
                out += &format!(
                    "picks = [{{ definers = [\"{DECODE}\", \"{MINI}\"], keep = \"{keep}\", \
                     by = \"person\" }}]\n"
                );
            }
            out += &format!("{l}\n");
        }
        if let Some(flags) = flags {
            out += &format!("[oracle.whole_program]\nargs = [\"{flags}\"]\n");
        }
        std::fs::write(file, out).unwrap();
    }

    /// A read lands, or fails, as one by itself does in the tool's screen, and
    /// as one after any command does in the project view.
    fn reads(&mut self) {
        match self.app.in_project_view() {
            true => self.app.reload_project(),
            false => {
                self.app.request_load(crate::app::LoadWhy::Tick);
                self.app.load_now();
            }
        }
    }

    /// The key the person presses next on what is open.
    fn presses(&mut self, begun: bool) -> Command {
        let app = &mut self.app;
        let command = match &app.mode {
            Mode::Menu(m) => {
                let file = |label: &str| label.split_whitespace().nth(1).unwrap().to_string();
                let files: Vec<String> = m.items.iter().map(|i| file(&i.label)).collect();
                let at = files.iter().position(|f| f == self.wants).unwrap_or(0);
                let row = m.items[at].clone();
                self.chose = Some((files.clone(), files[at].clone()));
                app.mode = Mode::Normal;
                app.choose(&row)
            }
            Mode::Typed(_) => enter(app),
            Mode::RunName { .. } => {
                for c in NAMED.chars() {
                    key(app, c);
                }
                enter(app)
            }
            Mode::Dialog(_) => {
                arm(app);
                key(app, 'y')
            }
            Mode::Normal if !begun => (self.first)(app),
            other => panic!("nothing to press: {other:?}"),
        };
        self.told |= match &self.app.mode {
            Mode::Menu(m) => m.note[0].contains("elsewhere"),
            Mode::Dialog(c) => c.body[0].contains("elsewhere"),
            Mode::Typed(t) => t.moved,
            _ => false,
        };
        command
    }

    /// Why nothing runs, as the person is told it.
    fn refusal(&self) -> Option<String> {
        if let Mode::Typed(t) = &self.app.mode {
            return t.problem.clone();
        }
        // Too long for the status line: on a card.
        if let Mode::Explain { lines, .. } = &self.app.mode {
            return Some(lines.join(" "));
        }
        let chain = self.app.start.chain.as_ref().and_then(|c| c.failed.clone());
        matches!(self.app.mode, Mode::Normal)
            .then(|| match chain {
                Some(failed) => Some(failed.words),
                None => self.app.notice.as_ref().map(|n| n.text.clone()),
            })
            .flatten()
    }
}

fn enter(app: &mut App) -> Command {
    let t = app.now.max(Instant::now()) + crate::dialog::ARM_QUIET + Duration::from_millis(10);
    app.on_key(KeyEvent::from(KeyCode::Enter), t)
}

fn accepts(app: &mut App, run_name: bool) -> Command {
    let id = LZG_TOOL.to_string();
    app.choose(&item("", Action::AcceptProgram { id, run_name }, None))
}

/// The run dialog open, [`TYPED`] on its line.
fn types_flags(app: &mut App) {
    if app.start.up {
        press(app, KeyCode::Char('d'));
    }
    app.choose(&item("", Action::RunWith(LZG_TOOL.into()), None));
    let Mode::Typed(t) = &mut app.mode else {
        panic!("no dialog: {:?}", app.notice)
    };
    t.input = TYPED.into();
}

/// The cockpit where the last keys of `way` begin. `gone`: the file the person
/// chose in an earlier accept is not in the map any more.
fn begin(way: Way, gone: bool) -> World {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let dir = file_list_tool(&format!(
        "accept-ways-{}",
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    let root = dir.0.clone();
    let mut w = World {
        app: cockpit(&root),
        dir,
        files: match way {
            Way::FirstSteps => vec![],
            _ if gone => vec![A_THIRD, DECODE],
            _ => vec![DECODE, MINI],
        },
        wants: if gone { DECODE } else { MINI },
        first: |_| panic!("its first key is pressed"),
        chose: None,
        told: false,
    };
    w.writes_map();
    w.accepted_with("lzg", Some("-c"), MINI);
    match way {
        Way::RunDialog => {
            let mut config = w.app.config.clone();
            config.tool = Some(LZG_TOOL.into());
            let read = crate::load::read_tool(&root, Some(LZG_TOOL)).unwrap();
            w.app = App::new(config, read);
            w.app.join_project();
            types_flags(&mut w.app);
        }
        Way::AcceptAgain => w.first = |a| accepts(a, false),
        Way::TryAgain => {
            w.app.reload_project();
            types_flags(&mut w.app);
            let Command::Accept(a) = enter(&mut w.app) else {
                panic!("no accept: {:?} {:?}", w.app.mode, w.app.notice)
            };
            w.app.on_spawn_failed(a.into_pending(), "no such file");
            w.first = |a| key(a, 't');
        }
        Way::Accept | Way::AcceptNamed | Way::FirstSteps => {
            std::fs::rename(tool_dir(&root), w.aside()).unwrap();
        }
    }
    match way {
        Way::Accept => w.first = |a| accepts(a, false),
        Way::AcceptNamed => w.first = |a| accepts(a, true),
        Way::FirstSteps => {
            w.app = up(cockpit(&root));
            assert_eq!(w.app.start_take(LZG_TOOL.into()), Command::None);
            assert!(w.app.start_chain_on());
            w.first = App::start_chain_step;
        }
        Way::RunDialog | Way::AcceptAgain | Way::TryAgain => {}
    }
    if w.app.in_project_view() && way != Way::FirstSteps {
        w.app.reload_project();
    }
    w
}

/// What the accept `argv` writes holds with what the files say now.
fn holds(w: &World, way: Way, change: Option<Change>, argv: &[String], what: &str) {
    let value = |flag: &str| {
        let at = argv.iter().position(|a| a == flag)?;
        Some(argv[at + 1].clone())
    };
    let disk = ToolRun::read(&w.dir.0, LZG_TOOL).ok();
    // Flags given elsewhere are written over only by who was told of them.
    let said = argv.iter().find_map(|a| a.strip_prefix("--run-with="));
    let changed = match change {
        Some(Change::FlagsSet | Change::FlagsRemoved) => true,
        // The run dialog shows neither, and its accept keeps them as they are.
        Some(Change::NameChanged | Change::FileChanged) => way != Way::RunDialog,
        _ => false,
    };
    assert!(w.told || !changed, "{what}: not told: {argv:?}");
    let types = matches!(way, Way::RunDialog | Way::TryAgain);
    assert_eq!(said, types.then_some(TYPED), "{what}");
    // So is a run name.
    let name = value("--run-name").unwrap_or_else(|| "lzg".into());
    let kept = (disk.iter().flat_map(|d| &d.picks)).find(|p| p.by == "person");
    let kept = kept.map(|p| p.keep.clone());
    let of_disk = disk.map_or("lzg".into(), |d| d.run_name);
    assert!(
        name == of_disk || way == Way::AcceptNamed && name == NAMED,
        "{what}: {name} over {of_disk}"
    );
    // The file kept is one of the map's as it is, and the one they chose, from
    // these files; where nothing was asked, the one of the accept before.
    match (value("--keep"), &w.chose) {
        (Some(keep), Some((from, chose))) => {
            assert_eq!(keep, format!("d1={chose}"), "{what}");
            assert_eq!(*from, w.files, "{what}: chosen from other files");
        }
        (Some(keep), None) => {
            let kept = kept.expect(what);
            assert!(types && keep == format!("d1={kept}"), "{what}: {keep}");
            assert!(w.files.contains(&kept.as_str()), "{what}: it is gone");
        }
        (None, _) => assert!(w.files.is_empty(), "{what}: no file: {argv:?}"),
    }
}

/// Keys until an accept starts, or is refused.
fn goes_on(w: &mut World, mut begun: bool, what: &str) -> Result<Vec<String>, String> {
    for _ in 0..8 {
        let command = w.presses(begun);
        begun = true;
        match command {
            Command::Accept(a) => return Ok(strs(&a.argv)),
            Command::None => {}
            other => panic!("{what}: {other:?}"),
        }
        if let Some(why) = w.refusal() {
            return Err(why);
        }
    }
    panic!("{what}: no end: {:?}", w.app.mode)
}

/// The pieces the tool's own screen says a question of is open, over the files
/// as they are.
fn shown_open(w: &World) -> Vec<String> {
    if !tool_dir(&w.dir.0).exists() {
        return Vec::new();
    }
    let mut config = w.app.config.clone();
    config.tool = Some(LZG_TOOL.into());
    let read = crate::load::read_tool(&w.dir.0, Some(LZG_TOOL)).unwrap();
    let open = App::new(config, read).open_questions();
    open.into_iter().map(|(id, _)| id).collect()
}

/// The states `way` is walked from: the file chosen in the accept before is
/// there, or gone (only the run dialog goes by that one).
fn states(way: Way) -> &'static [bool] {
    match way {
        Way::RunDialog => &[false, true],
        _ => &[false],
    }
}

/// Every way, every change, before each of its keys, with a read between and
/// without.
#[test]
fn no_way_writes_over_what_another_terminal_said() {
    let mut walked = Vec::new();
    let mut next = Some(Way::ALL[0]);
    while let Some(way) = next {
        walked.push(way);
        next = after(way);
        for gone in states(way) {
            let (mut w, mut keys) = (begin(way, *gone), 1);
            let quiet = format!("{way:?}, gone {gone}, nothing changed");
            loop {
                let command = w.presses(keys > 1);
                if let Command::Accept(a) = &command {
                    holds(&w, way, None, &strs(&a.argv), &quiet);
                    break;
                }
                assert_eq!(w.refusal(), None, "{quiet}");
                keys += 1;
                assert!(keys < 8, "{quiet}: {:?}", w.app.mode);
            }
            assert!(!w.told, "{quiet}: told of a change");
            for change in Change::all() {
                for at in 0..keys {
                    for lands in [false, true] {
                        let what = format!(
                            "{way:?}, gone {gone}, {change:?} before key {}, read: {lands}",
                            at + 1
                        );
                        let mut w = begin(way, *gone);
                        for n in 0..at {
                            assert_eq!(w.presses(n > 0), Command::None, "{what}");
                        }
                        change.made(&mut w);
                        if lands {
                            w.reads();
                            // The dialog of its flags shows what the read
                            // found; so do the rows an Accept is chosen from.
                            let rows = at == 0
                                && matches!(way, Way::Accept | Way::AcceptNamed | Way::AcceptAgain);
                            let moved = matches!(&w.app.mode, Mode::Typed(t) if t.moved);
                            w.told |= rows || moved;
                        }
                        walk(w, way, change, at > 0, &what);
                    }
                }
            }
        }
    }
    assert_eq!(walked, Way::ALL, "a way that is not walked");
}

/// `change` was made: what comes of the keys that follow.
fn walk(mut w: World, way: Way, change: Change, begun: bool, what: &str) {
    let end = goes_on(&mut w, begun, what);
    match change {
        Change::QuestionPosed => {
            let why = end.expect_err(what);
            assert!(
                why.contains("has a question open, on u-encode"),
                "{what}: {why}"
            );
            assert_eq!(shown_open(&w), ["u-encode"], "{what}");
        }
        Change::FileBroken => {
            let why = end.expect_err(what);
            assert!(
                why.to_lowercase()
                    .contains("the project cannot be read: parse error in")
                    && why.contains("put that right, then try again"),
                "{what}: {why}"
            );
        }
        _ => {
            let argv = end.unwrap_or_else(|why| panic!("{what}: refused: {why}"));
            assert!(shown_open(&w).is_empty(), "{what}");
            holds(&w, way, Some(change), &argv, what);
        }
    }
}

/// An answer kept with no verdict is a question open while the tool's own
/// screen says it waits, and no longer.
#[test]
fn a_kept_answer_refuses_only_while_it_waits() {
    let mut w = begin(Way::RunDialog, false);
    kept_answer(&w.dir.0.clone());
    assert_eq!(shown_open(&w), ["u-encode"]);
    let why = goes_on(&mut w, true, "kept").unwrap_err();
    assert!(why.contains("has a question open, on u-encode"), "{why}");
    let file = w.dir.0.join("src/lib/encode.c");
    let c = std::fs::read_to_string(&file).unwrap();
    std::fs::write(file, c + "/* changed */\n").unwrap();
    assert!(shown_open(&w).is_empty());
    assert!(goes_on(&mut w, true, "settled").is_ok());
}

/// A tool whose tries cannot be held to its C of today has no question to name:
/// it is said that it cannot be read.
#[test]
fn a_tool_that_cannot_be_read_names_no_question() {
    let mut w = begin(Way::RunDialog, false);
    Change::QuestionPosed.made(&mut w);
    std::fs::write(ledger(&w.dir.0).facts_path(), "{").unwrap();
    let why = goes_on(&mut w, true, "no facts to read").unwrap_err();
    assert!(why.contains("cannot be read"), "{why}");
    let app = cockpit(&w.dir.0);
    let why = app.question_guard(crate::app::Act::ProjectAccept, Some(LZG_TOOL), false);
    let why = why.expect("it is refused");
    assert!(why.starts_with("tool t-lzg cannot be read: "), "{why}");
}

/// Nothing but the one door starts an accept: one kept from before is refused
/// where commands start.
#[test]
fn an_accept_kept_from_before_starts_nothing() {
    let mut w = begin(Way::RunDialog, false);
    let Command::Accept(a) = enter(&mut w.app) else {
        panic!("no accept: {:?} {:?}", w.app.mode, w.app.notice)
    };
    assert_eq!(strs(&a.argv())[1], "--json");
    assert!(crate::app::spawn_argv(&a.into_pending()).is_err());
}

/// A choice linking has settled since the person made it: Enter keeps their
/// file where it is the one that links, and says what is so where it is not.
#[test]
fn a_choice_linking_settled_is_said_as_it_is() {
    for (links, keeps) in [(MINI, true), (DECODE, false)] {
        let mut w = begin(Way::RunDialog, false);
        let map = w.dir.0.join("migration/map/project-map.json");
        let text = std::fs::read_to_string(&map).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let index = if keeps { "d1.2" } else { "d1.1" };
        v["closures"][0]["questions"] = serde_json::json!([]);
        v["closures"][0]["duplicates"][0]["links"] = serde_json::json!([index]);
        v["closures"][0]["duplicates"][0]["choice"] =
            serde_json::json!({"keep": index, "by": "links"});
        std::fs::write(&map, v.to_string()).unwrap();
        match goes_on(&mut w, true, links) {
            Ok(argv) => {
                assert!(keeps, "{argv:?}");
                assert!(argv.contains(&format!("d1={MINI}")), "{argv:?}");
            }
            Err(why) => {
                assert!(!keeps, "{why}");
                let want = format!(
                    "{MINI}, which you chose before, does not link any more: of those files only \
                     {DECODE} does."
                );
                assert!(why.starts_with(&want), "{why}");
            }
        }
    }
}

/// `t` after the flags were changed elsewhere: the dialog they were typed in is
/// open again, and says so.
#[test]
fn a_changed_line_is_shown_over_what_was_typed() {
    let mut w = begin(Way::TryAgain, false);
    w.accepted_with("lzg", Some("-d"), MINI);
    assert_eq!(w.presses(false), Command::None);
    let Mode::Typed(t) = &w.app.mode else {
        panic!("no dialog: {:?}", w.app.mode)
    };
    assert!(t.moved);
    assert_eq!(t.input, TYPED);
}

/// A window of 80 columns as drawn, its words in one line: of each row, what
/// stands in its widest frame.
fn drawn(app: &mut App) -> String {
    let screen = text(&render(app, 80, 24));
    let widest = |row: &str| {
        let parts = row.split('│').map(str::trim);
        parts.max_by_key(|p| p.chars().count()).map(String::from)
    };
    let rows: Vec<String> = screen.lines().filter_map(widest).collect();
    let words = rows.join(" ");
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Accept again over a broken file: at 80 columns the screen names the file and
/// the way out, and that way works.
#[test]
fn a_broken_file_names_its_way_out_on_the_screen() {
    let mut w = begin(Way::AcceptAgain, false);
    let file = tool_dir(&w.dir.0).join("harness.toml");
    let whole = std::fs::read_to_string(&file).unwrap();
    Change::FileBroken.made(&mut w);
    drawn(&mut w.app);
    goes_on(&mut w, false, "broken").unwrap_err();
    let s = drawn(&mut w.app);
    assert!(s.contains("put that right, then try again"), "{s}");
    assert!(s.contains("harness.toml: line "), "{s}");
    std::fs::write(&file, whole).unwrap();
    press(&mut w.app, KeyCode::Esc);
    assert_eq!(w.app.mode, Mode::Normal);
    let argv = goes_on(&mut w, false, "mended").expect("mended");
    assert!(argv.contains(&format!("d1={MINI}")), "{argv:?}");
    // The same where the run dialog is opened from the project view.
    Change::FileBroken.made(&mut w);
    let run = item("", Action::RunWith(LZG_TOOL.into()), None);
    assert_eq!(w.app.choose(&run), Command::None);
    let s = drawn(&mut w.app);
    assert!(s.contains("put that right, then try again"), "{s}");
}

/// A refusal the status line has no room for is on a card, whole and as it is
/// said; one that fits stays in that line, with nothing over the list. Two
/// sentences of an accept are tried, then three made up at the edge (the line
/// keeps one column free at 80), then one that begins with a file's name.
#[test]
fn a_refusal_is_on_the_screen_to_its_last_word() {
    let mut w = begin(Way::AcceptAgain, false);
    let long = crate::project::ACCEPT_NEEDS_STATED.to_string();
    let wide = |n: usize| {
        let (head, end) = ("Accept t-lzg: ".len(), "that is the last of it");
        format!("{} {end}", "x".repeat(n - head - 1 - end.len()))
    };
    let named = format!("{MINI}, which you chose before, {}", "and so on ".repeat(8));
    for (why, card) in [
        ("it is no longer in the map".to_string(), false),
        (long, true),
        (wide(78), false),
        (wide(79), false),
        (wide(80), true),
        (format!("{named}to the end of it"), true),
    ] {
        w.app.mode = Mode::Normal;
        drawn(&mut w.app);
        w.app.say_refused("Accept t-lzg", why.clone());
        match &w.app.mode {
            Mode::Explain { lines, .. } => {
                assert!(card && lines == std::slice::from_ref(&why), "{lines:?}")
            }
            _ => assert!(!card, "{why}"),
        }
        let s = drawn(&mut w.app);
        let words: Vec<&str> = why.split(' ').collect();
        let end = words[words.len() - 5..].join(" ");
        assert!(s.contains(&end), "{why}: {s}");
        assert!(s.contains(words[0]), "{why}: {s}");
    }
}

/// A run name the command line would refuse: the rule is on the screen to its
/// last word at 80 columns, and the name typed is there again after it.
#[test]
fn the_rule_of_a_run_name_is_on_the_screen() {
    let mut w = begin(Way::AcceptNamed, false);
    for _ in 0..3 {
        if matches!(w.app.mode, Mode::RunName { .. }) {
            break;
        }
        let begun = w.app.mode != Mode::Normal;
        assert_eq!(w.presses(begun), Command::None);
    }
    assert!(
        matches!(w.app.mode, Mode::RunName { .. }),
        "{:?}",
        w.app.mode
    );
    drawn(&mut w.app);
    key(&mut w.app, '-');
    press(&mut w.app, KeyCode::Enter);
    let s = drawn(&mut w.app);
    assert!(s.contains("a run name is letters, digits,"), "{s}");
    assert!(s.contains("not starting with `-` or `.`"), "{s}");
    press(&mut w.app, KeyCode::Esc);
    let Mode::RunName { input, .. } = &w.app.mode else {
        panic!("the box is gone: {:?}", w.app.mode)
    };
    assert_eq!(input, "-");
    // Where the line has room, the box stays.
    render(&mut w.app, 160, 24);
    press(&mut w.app, KeyCode::Enter);
    assert!(
        matches!(w.app.mode, Mode::RunName { .. }),
        "{:?}",
        w.app.mode
    );
    press(&mut w.app, KeyCode::Backspace);
    for c in NAMED.chars() {
        key(&mut w.app, c);
    }
    press(&mut w.app, KeyCode::Enter);
    assert!(matches!(w.app.mode, Mode::Dialog(_)), "{:?}", w.app.mode);
}

/// A tool whose plan cannot be read is not one with no question open, whichever
/// read of the project view found it so.
#[test]
fn a_plan_that_cannot_be_read_refuses() {
    let mut w = begin(Way::AcceptAgain, false);
    std::fs::write(ledger(&w.dir.0).plan_path(), "[broken").unwrap();
    w.reads();
    let guard = |app: &App| {
        app.question_guard(crate::app::Act::ProjectAccept, Some(LZG_TOOL), false)
            .expect("it is refused")
    };
    let why = guard(&w.app);
    assert!(why.starts_with("tool t-lzg cannot be read: "), "{why}");
    let why = goes_on(&mut w, false, "no plan to read").unwrap_err();
    assert!(why.contains("put that right, then try again"), "{why}");
}

/// What the loop does by itself once a key was handled and nothing runs: the
/// set-up's step, then the first steps'.
fn by_itself(app: &mut App) -> Command {
    for _ in 0..4 {
        for step in [App::setup_step, App::start_chain_step] {
            let command = step(app);
            if command != Command::None {
                return command;
            }
        }
    }
    Command::None
}

/// Esc in what the first steps ask means not now: the program was accepted
/// elsewhere meanwhile, and its tool is opened by the next Space, not by itself.
/// So for the box, for the menu of the files to keep, and for a refusal.
#[test]
fn what_the_first_steps_ask_is_left_with_esc() {
    let leave = |w: &mut World, what: &str| {
        let esc = KeyEvent::from(KeyCode::Esc);
        assert_eq!(w.app.on_key(esc, Instant::now()), Command::None, "{what}");
        stands(w, LEFT, what);
    };
    /// Nothing goes on, the note says so, and Space has an act.
    fn stands(w: &mut World, says: &str, what: &str) {
        assert_eq!(by_itself(&mut w.app), Command::None, "{what}");
        assert!(w.app.setup.is_none(), "{what}: {:?}", w.app.setup);
        assert!(!w.app.start_chain_on(), "{what}");
        assert_eq!(w.app.mode, Mode::Normal, "{what}");
        let shown = w.app.start_model(Instant::now());
        let note = shown.note.unwrap_or_default();
        assert!(note.contains(says), "{what}: {note}");
        assert!(shown.action.is_some(), "{what}");
        assert!(w.app.start_does().is_some(), "{what}");
    }

    let mut w = begin(Way::FirstSteps, false);
    Change::FlagsSet.made(&mut w);
    assert_eq!(w.presses(false), Command::None);
    assert!(matches!(w.app.mode, Mode::Dialog(_)), "{:?}", w.app.mode);
    leave(&mut w, "the box");
    assert_eq!(w.app.start_does().as_deref(), Some("GoOn"));
    // The next Space goes on with what the screen says.
    let t = w.app.now + Duration::from_secs(10);
    w.app.start_drawn(t);
    w.app.start_arm(t + Duration::from_secs(2), false);
    w.app.on_key(
        KeyEvent::from(KeyCode::Char(' ')),
        t + Duration::from_secs(3),
    );
    assert!(w.app.start_chain_on(), "{:?}", w.app.start.note);
    let did = by_itself(&mut w.app);
    assert!(did != Command::None || w.app.setup.is_some());

    // A program with a file to choose, taken on that screen.
    let takes = || {
        let mut w = begin(Way::Accept, false);
        w.app = up(cockpit(&w.dir.0));
        assert_eq!(w.app.start_take(LZG_TOOL.into()), Command::None);
        assert!(matches!(w.app.mode, Mode::Menu(_)), "{:?}", w.app.mode);
        w
    };
    leave(&mut takes(), "the menu");
    let mut w = takes();
    Change::FileBroken.made(&mut w);
    assert_eq!(w.presses(true), Command::None);
    stands(&mut w, "the project cannot be read", "a refusal after it");

    // Refused at once: nothing is begun.
    let mut w = begin(Way::Accept, false);
    w.app = up(cockpit(&w.dir.0));
    Change::FileBroken.made(&mut w);
    assert_eq!(w.app.start_take(LZG_TOOL.into()), Command::None);
    stands(&mut w, "the project cannot be read", "a refusal at once");
}

/// The box of the first steps' Accept is open: a file to choose, chosen.
fn boxed() -> World {
    let mut w = begin(Way::Accept, false);
    w.app = up(cockpit(&w.dir.0));
    assert_eq!(w.app.start_take(LZG_TOOL.into()), Command::None);
    assert_eq!(w.presses(true), Command::None);
    assert!(matches!(w.app.mode, Mode::Dialog(_)), "{:?}", w.app.mode);
    assert!(w.app.start_chain_on());
    w
}

/// Yes in that box: the Accept to run.
fn said_yes(w: &mut World) -> crate::app::Pending {
    match w.presses(true) {
        Command::Accept(a) => a.into_pending(),
        other => panic!("no accept: {other:?} {:?}", w.app.notice),
    }
}

/// The box of the first steps is open, and a command ends. Another one is no
/// answer to it, nor is an Accept of the chat's: Esc after it ends the first
/// steps, as after an Accept that was refused. One that failed stops them.
#[test]
fn only_an_accept_answers_the_first_steps_box() {
    use crate::app::{Act, Pending};
    use std::os::unix::process::ExitStatusExt;
    // A command that starts, ends and is read: what the loop then does.
    let ends = |w: &mut World, p: &Pending, code: i32| {
        w.app.on_spawned(p);
        w.app
            .on_child_exit(std::process::ExitStatus::from_raw(code << 8));
        w.app.load_now();
        by_itself(&mut w.app)
    };
    // Two commands that answer nothing.
    for chats in [false, true] {
        let mut w = boxed();
        let p = match chats {
            false => w.app.act_argv(Act::CheckUp, None, None, None).unwrap(),
            true => {
                let mut other = boxed();
                let mut p = said_yes(&mut other);
                p.chat = Some(Box::new(super::setup_chain::a_chat_tag()));
                p
            }
        };
        assert_eq!(ends(&mut w, &p, 0), Command::None, "{chats}");
        assert!(matches!(w.app.mode, Mode::Dialog(_)), "{:?}", w.app.mode);
        w.app.on_key(KeyEvent::from(KeyCode::Esc), Instant::now());
        assert_eq!(by_itself(&mut w.app), Command::None, "{chats}");
        assert!(!w.app.start_chain_on() && w.app.setup.is_none(), "{chats}");
        let s = drawn(&mut w.app);
        assert!(s.contains(LEFT), "{chats}: {s}");
    }

    // The Accept itself: refused at the y, then failed.
    let mut w = boxed();
    Change::FlagsSet.made(&mut w);
    assert_eq!(w.presses(true), Command::None);
    assert!(matches!(w.app.mode, Mode::Dialog(_)), "{:?}", w.app.mode);
    w.app.on_key(KeyEvent::from(KeyCode::Esc), Instant::now());
    assert_eq!(by_itself(&mut w.app), Command::None);
    let s = drawn(&mut w.app);
    assert!(s.contains(LEFT), "{s}");
    let mut w = boxed();
    let p = said_yes(&mut w);
    assert_eq!(ends(&mut w, &p, 1), Command::None);
    let chain = w
        .app
        .start
        .chain
        .as_ref()
        .expect("it says where it stopped");
    assert!(chain.failed.is_some() && w.app.setup.is_none());
}

/// The person's own Accept in the first steps ended well, a warning beside it or
/// not: the set-up opens the tool, scans it and makes its plan, and the screen
/// never says that nothing was accepted.
#[test]
fn an_accept_that_ended_well_is_never_called_none() {
    use crate::app::Act;
    use crate::spawn::ChildMsg;
    use std::os::unix::process::ExitStatusExt;
    for warned in [false, true] {
        let mut w = boxed();
        let p = said_yes(&mut w);
        std::fs::rename(w.aside(), tool_dir(&w.dir.0)).unwrap();
        let root = w.dir.0.clone();
        // Not scanned and not planned yet, as a tool just accepted.
        let whole = ["facts.jsonl", "plan.toml"].map(|f| {
            let path = tool_dir(&root).join(f);
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            (path, text)
        });
        w.app.on_spawned(&p);
        if warned {
            let line = "harness: could not write .gitignore".to_string();
            w.app.on_child_msg(ChildMsg::Stderr(line));
        }
        w.app.on_child_exit(std::process::ExitStatus::from_raw(0));
        w.app.load_now();
        let Command::OpenTool(id) = by_itself(&mut w.app) else {
            panic!("not opened: {warned} {:?}", w.app.notice)
        };
        let read = crate::load::read_tool(&root, Some(&id)).unwrap();
        w.app.open_tool(id, read);
        for (act, (path, text)) in [Act::Scan, Act::Plan].into_iter().zip(&whole) {
            let Command::Spawn(p) = by_itself(&mut w.app) else {
                panic!("no {act:?}: {warned} {:?}", w.app.notice)
            };
            assert_eq!(p.act, act, "{warned}");
            w.app.on_spawned(&p);
            std::fs::write(path, text).unwrap();
            w.app.on_child_exit(std::process::ExitStatus::from_raw(0));
            w.app.load_now();
            let s = drawn(&mut w.app);
            assert!(!s.contains("accepted here"), "{act:?}: {s}");
        }
        assert_eq!(by_itself(&mut w.app), Command::None);
        assert!(!w.app.start_chain_on() && w.app.setup.is_none());
        let s = drawn(&mut w.app);
        assert!(!s.contains("accepted here"), "{s}");
        assert!(!s.contains("by itself"), "{s}");
        assert_eq!(w.app.start.note, None, "{s}");
        assert!(s.contains("cut into 2 pieces"), "{s}");
    }
}
