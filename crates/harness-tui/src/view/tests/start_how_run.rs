//! The start screen's question "how your program is run" (2026-12-27): once
//! there is a plan, for a program the project map made whose whole-program
//! check is off. Its line is what this session's trial saw; Space opens the
//! run dialog over the screen; Enter there accepts the program again; `Esc
//! not now` goes on to what the screen shows otherwise, for the session.
//! Silent where the answer would move nothing, and for a project set up by
//! hand. On the zopfli fixture, given a map and a tool as the program start's
//! own tests do. Set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::recheck_here::made_elsewhere;
use super::start_moment::{at, frame, held_elsewhere, lock, nothing_started, space};
use super::start_screen::{live, screen, up};
use super::*;
use crate::app::asks::tests::press;
use crate::app::recheck_run::RecheckRun;
use crate::app::start_view::moment::Refusal;
use crate::app::tests::{strs, HARNESS};
use crate::app::typed_ask::{AcceptSeen, Asked, ToolRun, Trial};
use crate::app::{Act, ProjectState};
use crate::menu::Hold;
use crate::spawn::ChildMsg;
use crate::testutil::TmpDir;
use std::os::unix::process::ExitStatusExt;

/// The tool the map made.
const ID: &str = "t-zopfli";

/// The piece that holds `main`.
const MAIN: &str = "u-zopfli_bin";

/// The question's heading.
pub(super) const ASKED: &str = "One thing to say: how your program is run";

/// Its action.
const SAY: &str = "press Space to say how it is run";

fn flat(screen: &str) -> String {
    screen.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `app` (zopfli) opened as the tool of a mapped project, its program run
/// with `flags` (`None`: nobody has said, and its whole-program check is off).
pub(super) fn mapped(app: &mut App, flags: Option<&[&str]>) {
    let root = app.config.target.clone();
    let map = root.join(harness_core::ledger::PROJECT_MAP_FILE);
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(&map, "{}").unwrap();
    app.config.tool = Some(ID.into());
    let mut p = ProjectState::read(&root);
    p.shown = false;
    app.project = Some(p);
    run_with(app, flags);
}

/// How the program is run now, as its accept wrote it: the tool's file, and
/// what the screen has read of it.
fn run_with(app: &mut App, flags: Option<&[&str]>) {
    let root = app.config.target.clone();
    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::write(root.join("tools/x.c"), "int main(void) { return 0; }\n").unwrap();
    let dir = harness_core::config::tool_dir(&root, ID);
    std::fs::create_dir_all(&dir).unwrap();
    let check = flags.map_or_else(String::new, |f| {
        format!("[oracle.whole_program]\nargs = {f:?}\n")
    });
    std::fs::write(
        dir.join("harness.toml"),
        format!(
            "schema_version = 2\n[target]\nname = \"zopfli\"\nfiles = [\n\
             {{ path = \"tools/x.c\", include_dirs = [] }},\n]\n\
             configuration = {{ name = \"make\", from = \"stated\", flags = [] }}\n{check}"
        ),
    )
    .unwrap();
    let run = ToolRun::read(&root, ID).expect("the tool's file");
    let runs = &mut app.project.as_mut().unwrap().runs;
    runs.insert(ID.into(), run);
    let m = main_at(app);
    let start = app.snapshot.units[m].program.as_mut().unwrap();
    start.check_off = match flags {
        Some(_) => None,
        None => Some(format!("{MAIN} cannot move yet: `harness project accept`")),
    };
}

fn main_at(app: &App) -> usize {
    let mut units = app.snapshot.units.iter();
    units.position(|u| u.unit.id == MAIN).unwrap()
}

/// The event of a trial by `by` with `flags` (as JSON holds them): three runs
/// that each ended `ended`, printed `bytes` and said `said`.
fn event(by: &str, flags: &str, ended: &str, bytes: u64, said: &str, same: bool) -> String {
    event_of(ID, by, flags, ended, bytes, said, same)
}

/// [`event`], of the program `id`.
pub(super) fn event_of(
    id: &str,
    by: &str,
    flags: &str,
    ended: &str,
    bytes: u64,
    said: &str,
    same: bool,
) -> String {
    let said = match said {
        "" => String::new(),
        s => format!(r#","stderr_first_line":"{s}""#),
    };
    let run = format!(r#"{{"sample":"s","ended":"{ended}","stdout_bytes":{bytes}{said}}}"#);
    let same = if same { r#""same_output":true,"# } else { "" };
    format!(
        r#"{{"k":"whole-program-trial","id":"{id}","flags":[{flags}],"by":"{by}","tried":true,"runs":[{run},{run},{run}],{same}"on":{},"changed":true}}"#,
        by == "person"
    )
}

/// This session's accept saw that.
fn seen(app: &mut App, event: &str) {
    let trial = Trial::from_event(ID, event);
    assert!(trial.is_some(), "{event}");
    let argv = [HARNESS, "project", "accept", ID, "--target", "x"];
    app.trials.insert(
        ID.into(),
        AcceptSeen {
            argv: argv.iter().map(std::ffi::OsString::from).collect(),
            trial,
            wrote: ToolRun::read(&app.config.target, ID),
        },
    );
}

/// A key once the dialog's quiet time is over.
fn later(app: &mut App, code: KeyCode) -> Command {
    app.on_key(
        KeyEvent::from(code),
        Instant::now() + crate::dialog::ARM_QUIET + ms(500),
    )
}

/// The dialog of the program is open over the start screen.
fn dialog_open(app: &App) -> bool {
    dialog_open_of(app, ID)
}

/// [`dialog_open`], of the program `id`.
pub(super) fn dialog_open_of(app: &App, id: &str) -> bool {
    app.start.up && matches!(&app.mode, Mode::Typed(t) if t.asked == Asked::RunWith(id.into()))
}

/// The person types `flags` and presses Enter; the accept it runs ends well,
/// its trial `event`, the file written with those flags; the screen after it.
fn answered(app: &mut App, flags: &[&str], event: &str) -> String {
    press(app, KeyCode::Char(' '));
    assert!(dialog_open(app), "{:?}", app.mode);
    // The line opens holding the flags it runs with now.
    for _ in 0..40 {
        later(app, KeyCode::Backspace);
    }
    for c in flags.join(" ").chars() {
        later(app, KeyCode::Char(c));
    }
    let Command::Spawn(p) = later(app, KeyCode::Enter) else {
        panic!("no accept: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(p.act, Act::ProjectAccept);
    let with = format!("--run-with={}", flags.join(" "));
    assert_eq!(strs(&p.argv).last(), Some(&with));
    app.on_spawned(&p);
    let s = screen(app, "the accept again, at work");
    assert!(s.contains("building your program"), "{s}");
    app.on_child_msg(ChildMsg::event(crate::events::parse_line(event)));
    run_with(app, Some(flags));
    app.on_child_exit(std::process::ExitStatus::from_raw(0));
    // The read after it is the fixture's own: its tool has no ledger.
    app.load_request = None;
    app.setup = None;
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(!app.start_chain_on());
    screen(app, "after the accept again")
}

/// Asked before a run: the heading, the line of a session that has not tried
/// it, the action; Space opens the dialog over the screen. `Esc not now` goes
/// on to the run's screen, and `d` and `s` do not bring the question back; the
/// next start of the cockpit asks again.
#[test]
fn it_asks_and_not_now_goes_on_for_the_session() {
    let tmp = TmpDir::new("how-run-ask");
    let mut app = live("how-run-ask", &tmp);
    mapped(&mut app, None);
    let s = screen(&mut app, "how it is run, no trial this session");
    assert!(s.contains(ASKED), "{s}");
    let off = "Its whole-program check is off until you say how it is run";
    assert!(flat(&s).contains(off), "{s}");
    assert!(s.contains(&format!("▶  {SAY}")), "{s}");
    assert!(!s.contains("Go on") && !s.contains("harness "), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert!(dialog_open(&app), "{:?}", app.mode);
    let s = screen(&mut app, "its dialog over the start screen");
    assert!(s.contains("How is t-zopfli run?"), "{s}");
    assert_eq!(app.start_chain_step(), Command::None);
    later(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal) && app.start.up);
    assert!(!app.start_chain_on(), "nothing waits for the dialog");
    // The person's own key: what Space does now is known.
    assert!(!app.start_waits());
    let s = screen(&mut app, "after not now");
    assert!(s.contains("Go on") && !s.contains(ASKED), "{s}");
    press(&mut app, KeyCode::Char('d'));
    app.start_open(Instant::now());
    let s = screen(&mut app, "after not now, d and s");
    assert!(s.contains("Go on") && !s.contains(ASKED), "{s}");
    // The next start: the screen's own state is new.
    app.start = crate::app::start_view::StartScreen::default();
    let s = screen(&mut up(app), "the next start");
    assert!(s.contains(ASKED), "{s}");
}

/// After `not now` the piece that holds `main` needs the person: first under
/// "Needs you first", however many others do, never under "Stays as C"; its
/// reason names a way of the cockpit's that is there. `i` says the same.
#[test]
fn after_not_now_the_piece_that_holds_main_needs_you() {
    let tmp = TmpDir::new("how-run-needs");
    let mut app = live("how-run-needs", &tmp);
    mapped(&mut app, None);
    app.start.not_now.insert(ID.into());
    let why = "how the program is run is not said yet: d, then Enter on the tool's row, offers it";
    let s = screen(&mut app, "after not now, main needs you");
    assert!(s.contains("Needs you first"), "{s}");
    assert!(flat(&s).contains(&format!("{MAIN}: {why}")), "{s}");
    assert!(!s.contains("Stays as C") && !s.contains("harness "), "{s}");
    assert!(s.contains("1 in Rust · 1 needs you · 9 to go"), "{s}");
    press(&mut app, KeyCode::Char('i'));
    let Mode::Explain { lines, .. } = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let line = format!("{MAIN} — left as it is: {why}");
    assert!(lines.contains(&line), "{lines:?}");
    press(&mut app, KeyCode::Esc);
    // Four others that need the person: it is still the first of the three.
    let failing: Vec<usize> = (0..app.files.units.len())
        .filter(|i| *i != main_at(&app) && !app.files.units[*i].state.in_rust())
        .take(4)
        .collect();
    for i in failing {
        app.files.units[i].state = crate::files::UnitState::Failing;
    }
    let s = screen(&mut app, "main first of five");
    let first = s.lines().find(|l| l.contains("Needs you first")).unwrap();
    assert!(first.contains(MAIN), "{s}");
    assert!(s.contains("and 2 more: i shows them"), "{s}");
    // The way its reason names: d, then Enter on the tool's row.
    press(&mut app, KeyCode::Char('d'));
    app.focus = crate::app::Focus::Files;
    app.select(crate::tree::Selection::Project);
    press(&mut app, KeyCode::Enter);
    let Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let offers = |i: &crate::menu::Item| {
        i.action == crate::menu::Action::RunWith(ID.into()) && i.greyed.is_none()
    };
    assert!(m.items.iter().any(offers), "{:?}", m.items);
}

/// With every other piece left out too: the same reason on "Needs you", and
/// Space opens the piece.
#[test]
fn with_nothing_else_to_move_it_needs_you() {
    let mut app = app_of("targets/zopfli", "how-run-alone");
    mapped(&mut app, None);
    let m = main_at(&app);
    for (i, info) in app.files.units.iter_mut().enumerate() {
        if i != m {
            info.state = crate::files::UnitState::Migrated(crate::files::Origin::Pipeline);
        }
    }
    let mut app = up(app);
    app.start.not_now.insert(ID.into());
    let s = screen(&mut app, "main alone");
    assert!(s.contains("Needs you"), "{s}");
    assert!(flat(&s).contains("d, then Enter on the tool's row"), "{s}");
    assert!(s.contains(&format!("press Space to open {MAIN}")), "{s}");
}

/// A project set up by hand has no dialog: the piece stays as C, its reason
/// the file to change, as before.
#[test]
fn a_project_set_up_by_hand_keeps_its_words() {
    let tmp = TmpDir::new("how-run-hand");
    let mut app = live("how-run-hand", &tmp);
    let m = main_at(&app);
    let start = app.snapshot.units[m].program.as_mut().unwrap();
    let off = "cannot move yet: add [oracle.whole_program] args = [...] to harness.toml";
    start.check_off = Some(format!("{MAIN} {off}"));
    let s = screen(&mut app, "set up by hand, the check off");
    assert!(!s.contains(ASKED) && s.contains("Stays as C"), "{s}");
    assert!(flat(&s).contains(&format!("{MAIN}: {off}")), "{s}");
    assert!(!s.contains("Needs you first"), "{s}");
}

/// The Inputs card, which turned the check on by a file to change, names the
/// dialog of a program the project map made; its Next line points at it.
#[test]
fn the_inputs_card_names_the_dialog() {
    let mut app = app_of("targets/zopfli", "how-run-inputs");
    mapped(&mut app, None);
    app.snapshot.inputs.whole_program_on = false;
    app.snapshot.inputs.in_rust = 1;
    let card = |app: &App| -> Vec<String> {
        crate::inputs::card(&app.snapshot.inputs, &app.inputs_card_context())
            .into_iter()
            .map(|l| l.text)
            .collect()
    };
    let lines = card(&app);
    let off = "Not set up yet: the whole-program check is off, so the harness does not know how \
               your program is run.";
    let way = "To turn it on: \"Say how t-zopfli is run\", in the Enter menu of the tool's row.";
    assert!(lines.iter().any(|l| l == off), "{lines:?}");
    assert!(lines.iter().any(|l| l == way), "{lines:?}");
    assert!(!lines.join("\n").contains("harness.toml"), "{lines:?}");
    // Set up by hand: its file, as before.
    app.config.tool = None;
    let lines = card(&app).join("\n");
    assert!(
        lines.contains("[oracle.whole_program]") && lines.contains("harness.toml"),
        "{lines}"
    );
    assert!(!lines.contains(way), "{lines}");
}

/// Esc in the detail view's dialog is not "not now" for this screen.
#[test]
fn not_now_in_the_detail_view_is_not_this_screens() {
    let tmp = TmpDir::new("how-run-detail");
    let mut app = live("how-run-detail", &tmp);
    mapped(&mut app, None);
    press(&mut app, KeyCode::Char('d'));
    app.select(crate::tree::Selection::Project);
    let items = app.menu_items();
    let it = items
        .iter()
        .find(|i| i.action == crate::menu::Action::RunWith(ID.into()))
        .expect("its item on the tool's row")
        .clone();
    app.choose(&it);
    assert!(matches!(app.mode, Mode::Typed(_)), "{:?}", app.mode);
    later(&mut app, KeyCode::Esc);
    app.start_open(Instant::now());
    let s = screen(&mut app, "asked all the same");
    assert!(s.contains(ASKED), "{s}");
}

/// The line is what this session's trial saw, and no other's: a trial of
/// flags the file no longer has is not said.
#[test]
fn its_line_is_what_the_trial_saw() {
    let tmp = TmpDir::new("how-run-line");
    let mut app = live("how-run-line", &tmp);
    mapped(&mut app, None);
    let off = "Its whole-program check is off until you say how it is run";
    for (event, line) in [
        (
            event("accept", "", "well", 32, "", true),
            "Without flags it printed the same for each of the three sample files",
        ),
        (
            event("accept", "", "error", 0, "usage: x -9 file", false),
            "Without flags it ended with an error on the samples (it said: \"usage: x -9 file\")",
        ),
        (
            event("accept", "", "well", 0, "", false),
            "Without flags it ended well each time but printed nothing on any sample",
        ),
        (event("person", r#""-d""#, "well", 9, "", false), off),
    ] {
        seen(&mut app, &event);
        let s = screen(&mut app, line);
        assert!(s.contains(ASKED), "{s}");
        assert!(flat(&s).contains(line), "{line}\n{s}");
        assert!(s.contains(SAY), "{s}");
    }
    // Nor does the dialog say it: the file has no flags now.
    press(&mut app, KeyCode::Char(' '));
    let s = flat(&screen(
        &mut app,
        "the dialog, a trial that no longer stands",
    ));
    let off = "Its whole-program check is off until you say how the program is run.";
    assert!(s.contains(off), "{s}");
}

/// Flags that end in an error: the check is on, as the person said, and the
/// screen asks once more with what the trial saw, even after a `not now`;
/// left then, it goes on. Flags that print the same whatever the file are
/// said once, under the action, and nothing is asked; good flags say nothing.
#[test]
fn the_answer_is_tried_and_said_here() {
    let tmp = TmpDir::new("how-run-answer");
    let mut app = live("how-run-answer", &tmp);
    mapped(&mut app, None);
    let bad = event("person", r#""-x""#, "error", 0, "x: no such flag", false);
    let s = answered(&mut app, &["-x"], &bad);
    assert!(s.contains(ASKED), "{s}");
    let line = "With -x it ended with an error on the samples (it said: \"x: no such flag\")";
    assert!(flat(&s).contains(line), "{s}");
    // Left, it goes on; then, as at the next start, it is answered again.
    press(&mut app, KeyCode::Char(' '));
    later(&mut app, KeyCode::Esc);
    let s = screen(&mut app, "bad flags, not now");
    assert!(!s.contains(ASKED) && s.contains("Go on"), "{s}");
    app.start.not_now.clear();
    let same = event("person", r#""-h""#, "well", 32, "", true);
    let s = answered(&mut app, &["-h"], &same);
    assert!(!s.contains(ASKED) && s.contains("Go on"), "{s}");
    let note = "Run with -h before its input file, your program printed the same for each of the \
                three sample files: these runs do not show that it reads its input";
    assert!(flat(&s).contains(note), "{s}");
    // It came with the accept's end, by no key: an early Space's answer stands
    // over it, and it is there again after that.
    assert!(app.start_waits());
    let t = app.now.max(Instant::now()) + ms(10);
    let did = space(&mut app, t);
    assert!(nothing_started(&app, &did), "{did:?}");
    let s = flat(&frame(&mut app, t + ms(10)));
    assert!(s.contains("One moment") && !s.contains(note), "{s}");
    at(&mut app, KeyCode::Char('x'), t + ms(20));
    let s = flat(&frame(&mut app, t + ms(30)));
    assert!(!s.contains("One moment") && s.contains(note), "{s}");
    // Said until the next key, and no more.
    press(&mut app, KeyCode::Char('i'));
    press(&mut app, KeyCode::Esc);
    let s = screen(&mut app, "the note seen");
    assert!(!s.contains("printed the same"), "{s}");
}

/// A trial with new flags of the person's that end badly is news: it is asked
/// about although the question was left before.
#[test]
fn a_bad_answer_after_not_now_asks_again() {
    let tmp = TmpDir::new("how-run-news");
    let mut app = live("how-run-news", &tmp);
    mapped(&mut app, None);
    app.start.not_now.insert(ID.into());
    // An accept without the person's word leaves it as it was.
    seen(&mut app, &event("accept", "", "well", 0, "", false));
    app.start_trial_seen(ID);
    assert!(app.start.not_now.contains(ID));
    seen(&mut app, &event("person", r#""-q""#, "well", 0, "", false));
    run_with(&mut app, Some(&["-z"]));
    assert_eq!(app.trial_that_stands(ID), None, "other flags since");
    run_with(&mut app, Some(&["-q"]));
    assert!(app.trial_that_stands(ID).is_some());
    app.start.note = Some("said before".into());
    app.start_trial_seen(ID);
    assert_eq!(app.start.note.as_deref(), Some("said before"));
    let s = screen(&mut app, "a bad answer after not now");
    assert!(s.contains(ASKED), "{s}");
}

/// Nothing is asked where the answer is known, or would not move the piece
/// that holds `main`: the check on; that piece in Rust; its own C beyond the
/// rules; a project set up by hand, which has no dialog.
#[test]
fn it_is_silent_where_the_answer_is_no_help() {
    let tmp = TmpDir::new("how-run-silent");
    type Make = fn(&mut App);
    let cases: [(&str, Make); 4] = [
        ("on", |a| run_with(a, Some(&["-c"]))),
        ("in Rust", |a| {
            let m = main_at(a);
            a.files.units[m].state =
                crate::files::UnitState::Migrated(crate::files::Origin::Pipeline);
        }),
        ("cannot move", |a| {
            let m = main_at(a);
            a.snapshot.units[m].cannot_move = Some(format!("{MAIN} stays in C for now"));
        }),
        ("by hand", |a| a.config.tool = None),
    ];
    for (i, (what, make)) in cases.into_iter().enumerate() {
        let mut app = live(&format!("how-run-silent-{i}"), &tmp);
        mapped(&mut app, None);
        assert!(screen(&mut app, what).contains(ASKED), "{what}");
        make(&mut app);
        let s = screen(&mut app, what);
        assert!(!s.contains(ASKED), "{what}: {s}");
    }
}

/// Asked before pieces checked elsewhere are checked here, which would be
/// checked without the program; not while such a check is on.
#[test]
fn it_comes_before_the_check_of_pieces_made_elsewhere() {
    let (mut app, ids) = made_elsewhere("how-run-first", 2);
    mapped(&mut app, None);
    let mut app = up(app);
    let s = screen(&mut app, "before the check here");
    assert!(s.contains(ASKED), "{s}");
    let pieces = ids.iter().map(|i| (i.clone(), "d".into())).collect();
    app.recheck_run = Some(RecheckRun::new(pieces, Instant::now()));
    assert!(!screen(&mut app, "the check on").contains(ASKED));
    app.recheck_run = None;
    app.start.not_now.insert(ID.into());
    let s = screen(&mut app, "not now, then the check here");
    assert!(s.contains("One thing first: check 2 pieces"), "{s}");
}

/// While a command runs Space opens nothing and says why.
#[test]
fn a_command_at_work_is_said() {
    let tmp = TmpDir::new("how-run-busy");
    let mut app = live("how-run-busy", &tmp);
    mapped(&mut app, None);
    app.running = true;
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Normal) && !app.start_chain_on());
    let s = screen(&mut app, "a command at work");
    assert!(s.contains("a command is running (one at a time)"), "{s}");
    // It ends, and Space would open the dialog: that is new, and waits.
    app.running = false;
    screen(&mut app, "the command ended");
    assert!(app.start_waits());
}

/// What would refuse the accept and may be over once the line is typed: Space
/// opens the box all the same, and Enter says it there, the line kept. With no
/// `harness` nothing could come of it: Space says that and opens nothing.
#[test]
fn what_refuses_the_accept_is_said_at_enter() {
    let tmp = TmpDir::new("how-run-held");
    type Comes = fn(&mut App);
    let later_on: [(Comes, &str); 3] = [
        (|a| held_elsewhere(a, true), "wait for it to finish"),
        (
            |a| {
                let lock = lock(a);
                let _ = std::fs::remove_file(&lock);
                std::fs::create_dir(&lock).unwrap();
            },
            "the writer lock could not be read",
        ),
        (
            |a| {
                let p = a.project.as_mut().unwrap();
                p.progress.entry(ID.into()).or_default().answer = 1;
            },
            "tool t-zopfli has a question open",
        ),
    ];
    for (i, (comes, words)) in later_on.into_iter().enumerate() {
        let mut app = live(&format!("how-run-held-{i}"), &tmp);
        mapped(&mut app, None);
        comes(&mut app);
        app.refresh_holder();
        assert_eq!(app.start_refusal(), None, "{words}");
        press(&mut app, KeyCode::Char(' '));
        assert!(dialog_open(&app), "{words}: {:?}", app.start.note);
        later(&mut app, KeyCode::Char('-'));
        later(&mut app, KeyCode::Char('c'));
        assert_eq!(later(&mut app, KeyCode::Enter), Command::None, "{words}");
        let Mode::Typed(t) = &app.mode else {
            panic!("{words}: {:?}", app.mode)
        };
        assert_eq!(t.input, "-c");
        let said = t.problem.clone().unwrap_or_default();
        assert!(said.contains(words), "{words}: {said}");
        // And out of it, as at other times.
        later(&mut app, KeyCode::Esc);
        assert!(!screen(&mut app, words).contains(ASKED));
    }
    let mut app = live("how-run-no-harness", &tmp);
    mapped(&mut app, None);
    app.config.harness = None;
    let no = Some(Refusal::Held(Hold::NoHarness));
    assert_eq!(app.start_refusal(), no);
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Normal) && !app.start_chain_on());
    let note = app.start.note.clone().unwrap_or_default();
    assert!(note.contains("no `harness` binary found"), "{note}");
}
