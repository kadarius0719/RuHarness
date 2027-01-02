//! How the program is run, changed in another terminal while the cockpit is
//! open on it (the reader of 2027-01-01: the start screen said the check was
//! off while it was on, and Enter in its dialog would have erased the flags).
//! Every test here writes only the files a command writes, and then reads, or
//! presses the keys: none sets what the screen remembers.

use super::start_how_run::{dialog_open_of, event_of, ASKED};
use super::start_screen::{screen, up};
use super::unread::{lands, Mistake};
use super::*;
use crate::app::asks::tests::{press, MODEL};
use crate::app::tests::{strs, HARNESS};
use crate::app::{Act, LoadWhy};
use crate::spawn::ChildMsg;
use crate::testutil::{file_list_tool, TmpDir, LZG_TOOL};
use std::os::unix::process::ExitStatusExt;

/// What the line says while nobody has said how the program is run.
const OFF: &str = "Its whole-program check is off until you say how it is run";

/// The cockpit open on the program of a mapped project, its start screen up;
/// the folder of the sink its chat is.
fn open(tag: &str) -> (TmpDir, TmpDir, App) {
    let (dir, chat) = (file_list_tool(tag), TmpDir::new(&format!("{tag}-chat")));
    map(&dir.0, "main");
    let config = crate::app::Config {
        target: dir.0.clone(),
        tool: Some(LZG_TOOL.into()),
        harness: Some(PathBuf::from(HARNESS)),
        allow_unsandboxed: false,
        layout: LayoutMode::Auto,
        providers: vec!["external".into()],
    };
    let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
    let mut app = App::new(config, read);
    app.join_project();
    app.chat_on = true;
    app.chat.test_live(&chat.0, MODEL);
    app.chat.turn = false;
    (dir, chat, up(app))
}

/// The project's map, the program of `kind`.
fn map(root: &std::path::Path, kind: &str) {
    let program = format!(r#"{{"id":"{LZG_TOOL}","path":"src/tools/lzg.c","kind":"{kind}"}}"#);
    crate::project::tests::write_map(root, &format!(r#"{{"programs":[{program}]}}"#));
}

/// What `harness project accept` leaves in the program's file, run from
/// another terminal (or as this cockpit's command): its run name, and its
/// check on with `flags` or off.
fn accepted_on_disk(app: &App, name: &str, flags: Option<&[&str]>) {
    let file = app.config.config_file();
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.split("[oracle.whole_program]").next().unwrap();
    let was = text.lines().find(|l| l.starts_with("name = ")).unwrap();
    let text = text.replace(was, &format!("name = \"{name}\""));
    let check = flags.map_or_else(String::new, |f| {
        format!("[oracle.whole_program]\nargs = {f:?}\n")
    });
    std::fs::write(file, format!("{text}{check}")).unwrap();
}

/// `g` in the detail view, then `s`.
fn g_then_s(app: &mut App) -> String {
    press(app, KeyCode::Char('d'));
    assert_eq!(press(app, KeyCode::Char('g')), Command::Reload);
    app.request_load(LoadWhy::Key);
    assert!(app.load_now(), "{:?}", app.unread());
    press(app, KeyCode::Char('s'));
    assert!(app.start.up);
    words(&screen(app, "after g and s"))
}

fn words(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The read after a command's end, and what the loop does next: whether the
/// read landed.
fn goes_on(app: &mut App) -> bool {
    let landed = app.load_now();
    for _ in 0..3 {
        assert_eq!(app.setup_step(), Command::None);
        assert_eq!(app.start_chain_step(), Command::None);
    }
    assert!(app.setup.is_none() && !app.start_chain_on());
    landed
}

/// A key once the dialog's quiet time is over, on the app's own clock.
fn later(app: &mut App, code: KeyCode) -> Command {
    let t = app.now.max(Instant::now()) + crate::dialog::ARM_QUIET + ms(10);
    app.on_key(KeyEvent::from(code), t)
}

/// The line of the open dialog.
fn line(app: &App) -> &str {
    match &app.mode {
        Mode::Typed(t) => &t.input,
        other => panic!("no dialog: {other:?}"),
    }
}

/// `flags` typed over whatever the line holds, and Enter: the argv of the
/// accept it runs, which ends well, its trial `ended`; the read after it is
/// still to come.
fn answers(app: &mut App, flags: &str, ended: &str, same: bool) -> Vec<String> {
    let argv = typed_and_run(app, flags);
    ends(app, flags, ended, same);
    argv
}

/// [`answers`], until the accept runs.
fn typed_and_run(app: &mut App, flags: &str) -> Vec<String> {
    press(app, KeyCode::Char(' '));
    assert!(dialog_open_of(app, LZG_TOOL), "{:?}", app.mode);
    for _ in 0..40 {
        later(app, KeyCode::Backspace);
    }
    for c in flags.chars() {
        later(app, KeyCode::Char(c));
    }
    let Command::Spawn(p) = later(app, KeyCode::Enter) else {
        panic!("no accept: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(p.act, Act::ProjectAccept);
    app.on_spawned(&p);
    strs(&p.argv)
}

/// [`answers`], from there on.
fn ends(app: &mut App, flags: &str, ended: &str, same: bool) {
    let bytes = if ended == "error" { 0 } else { 9 };
    let flag = format!("\"{flags}\"");
    let trial = event_of(LZG_TOOL, "person", &flag, ended, bytes, "", same);
    app.on_child_msg(ChildMsg::event(crate::events::parse_line(&trial)));
    accepted_on_disk(app, "lzg", Some(&[flags]));
    app.on_child_exit(std::process::ExitStatus::from_raw(0));
}

/// Said in another terminal, then `g` and `s`: nothing is asked, the run is
/// offered. So it is when a read lands by itself.
#[test]
fn said_in_another_terminal_it_is_not_asked() {
    let (_dir, _chat, mut app) = open("run-elsewhere-said");
    let s = words(&screen(&mut app, "nobody has said"));
    assert!(s.contains(ASKED) && s.contains(OFF), "{s}");
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    let s = g_then_s(&mut app);
    assert!(!s.contains(ASKED) && !s.contains(OFF), "{s}");
    assert!(s.contains("press Space to start the run"), "{s}");
    // Taken out again there: asked again, by the next read that lands.
    accepted_on_disk(&app, "lzg", None);
    lands(&mut app);
    let s = words(&screen(&mut app, "taken out again"));
    assert!(s.contains(ASKED) && s.contains(OFF), "{s}");
}

/// Flags that ended in an error here, then good ones in another terminal: the
/// old trial's error is over, and so is the question.
#[test]
fn bad_flags_here_then_good_ones_elsewhere() {
    let (_dir, _chat, mut app) = open("run-elsewhere-mended");
    answers(&mut app, "-x", "error", false);
    assert!(goes_on(&mut app));
    let s = words(&screen(&mut app, "bad flags"));
    let error = "With -x it ended with an error on the samples";
    assert!(s.contains(ASKED) && s.contains(error), "{s}");
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    let s = g_then_s(&mut app);
    assert!(!s.contains(ASKED) && !s.contains("-x"), "{s}");
    assert!(s.contains("press Space to start the run"), "{s}");
}

/// Good flags here, then the setting taken out in another terminal: asked
/// again, and the old trial says nothing of it.
#[test]
fn good_flags_here_then_none_elsewhere() {
    let (_dir, _chat, mut app) = open("run-elsewhere-out");
    answers(&mut app, "-c", "well", false);
    assert!(goes_on(&mut app));
    let s = words(&screen(&mut app, "good flags"));
    assert!(!s.contains(ASKED), "{s}");
    accepted_on_disk(&app, "lzg", None);
    let s = g_then_s(&mut app);
    assert!(s.contains(ASKED) && s.contains(OFF), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(line(&app), "");
}

/// A read that fails leaves what is known, and the screen says the project
/// cannot be read.
#[test]
fn a_read_that_fails_leaves_what_is_known() {
    let (_dir, _chat, mut app) = open("run-elsewhere-unread");
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    lands(&mut app);
    accepted_on_disk(&app, "lzg", None);
    let mistake = Mistake::in_config(&app);
    super::unread::fails(&mut app, LoadWhy::Tick);
    let flags = |app: &App| app.tool_run(LZG_TOOL).unwrap().flags;
    assert_eq!(flags(&app), Some(vec!["-c".to_string()]));
    let s = words(&screen(&mut app, "the project cannot be read"));
    assert!(
        s.contains("Cannot read the project") && !s.contains(ASKED),
        "{s}"
    );
    mistake.mend();
    lands(&mut app);
    assert_eq!(flags(&app), None);
    let s = words(&screen(&mut app, "read again"));
    assert!(s.contains(ASKED), "{s}");
}

/// Space before any read: the dialog opens on what the file holds, its line
/// the flags, and Enter keeps them. `Esc not now` there leaves no question
/// unanswered: taken out again elsewhere, it is asked again.
#[test]
fn the_dialog_starts_with_the_flags_the_file_holds() {
    let (_dir, _chat, mut app) = open("run-elsewhere-dialog");
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(line(&app), "-c");
    let s = words(&screen(&mut app, "the dialog, said elsewhere"));
    let on = "Its whole-program check is on: it is run with -c";
    assert!(s.contains(on) && !s.contains("check is off"), "{s}");
    later(&mut app, KeyCode::Esc);
    assert!(app.start.not_now.is_empty());
    press(&mut app, KeyCode::Char('d'));
    // The menu's way in, from the tool's row.
    accepted_on_disk(&app, "lzg", Some(&["-k", "-c"]));
    app.select(crate::tree::Selection::Project);
    let run = crate::menu::Action::RunWith(LZG_TOOL.into());
    let item = app.menu_items().into_iter().find(|i| i.action == run);
    app.choose(&item.expect("its item"));
    assert_eq!(line(&app), "-k -c");
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no accept: {:?}", app.mode)
    };
    assert_eq!(strs(&p.argv).last().unwrap(), "--run-with=-k -c");
}

/// Said elsewhere while the dialog is open on an empty line: Enter runs
/// nothing, the line takes the flags and the dialog says so; the next Enter,
/// past its quiet time, keeps them. What the person typed stays theirs. The
/// same when a read lands while it is open.
#[test]
fn enter_never_erases_flags_said_while_it_was_open() {
    let (_dir, _chat, mut app) = open("run-elsewhere-open");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(line(&app), "");
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    assert!(dialog_open_of(&app, LZG_TOOL) && !app.running);
    assert_eq!(line(&app), "-c");
    let s = words(&screen(&mut app, "said while it was open"));
    assert!(s.contains("it is run with -c"), "{s}");
    assert!(
        s.contains("was changed elsewhere while this was open"),
        "{s}"
    );
    // Typed over, then changed again, seen by a read: the person's stays.
    later(&mut app, KeyCode::Char('k'));
    accepted_on_disk(&app, "lzg", None);
    lands(&mut app);
    assert_eq!(line(&app), "-ck");
    let s = words(&screen(&mut app, "changed under what was typed"));
    assert!(s.contains("was changed elsewhere"), "{s}");
    assert!(s.contains("Its whole-program check is off"), "{s}");
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no accept: {:?}", app.mode)
    };
    assert_eq!(strs(&p.argv).last().unwrap(), "--run-with=-ck");
}

/// The line changed by itself under the person's hand: an Enter already on
/// its way runs nothing.
#[test]
fn an_enter_typed_ahead_of_the_change_runs_nothing() {
    let (_dir, _chat, mut app) = open("run-elsewhere-ahead");
    press(&mut app, KeyCode::Char(' '));
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    let t = Instant::now() + crate::dialog::ARM_QUIET + ms(500);
    let enter = KeyEvent::from(KeyCode::Enter);
    assert_eq!(app.on_key(enter, t), Command::None);
    assert_eq!(line(&app), "-c");
    assert_eq!(app.on_key(enter, t + ms(10)), Command::None);
    assert!(dialog_open_of(&app, LZG_TOOL));
}

/// Accepted again elsewhere under another run name: the next answer here is
/// for that one, not for what this session's accept said.
#[test]
fn the_accept_goes_by_what_the_file_holds() {
    let (_dir, _chat, mut app) = open("run-elsewhere-name");
    answers(&mut app, "-x", "error", false);
    assert!(goes_on(&mut app));
    accepted_on_disk(&app, "other", Some(&["-x"]));
    lands(&mut app);
    let argv = answers(&mut app, "-c", "well", false);
    assert!(argv.iter().any(|a| a == "other"), "{argv:?}");
}

/// The map made again elsewhere says it is no program to run: nothing is
/// asked. One that cannot be read leaves what the last one said.
#[test]
fn the_map_is_read_again_too() {
    let (dir, _chat, mut app) = open("run-elsewhere-map");
    let s = screen(&mut app, "a program");
    assert!(s.contains(ASKED), "{s}");
    map(&dir.0, "fuzz");
    lands(&mut app);
    let s = screen(&mut app, "no program to run");
    assert!(!s.contains(ASKED), "{s}");
    crate::project::tests::write_map(&dir.0, "{");
    lands(&mut app);
    let s = screen(&mut app, "a map that cannot be read");
    assert!(!s.contains(ASKED), "{s}");
}

/// The program printed the same whatever the file, and the read after that
/// accept fails: why the project cannot be read is what stands there, and the
/// note goes.
#[test]
fn why_it_cannot_be_read_stands_before_the_trials_note() {
    let (_dir, _chat, mut app) = open("run-elsewhere-note");
    answers(&mut app, "-h", "well", true);
    let same = "these runs do not show that it reads its input";
    assert!(app.start.note.as_ref().is_some_and(|n| n.contains(same)));
    let mistake = Mistake::in_config(&app);
    assert!(!goes_on(&mut app));
    let s = words(&screen(&mut app, "the same for each, unread"));
    assert!(!s.contains(same) && s.contains("parse error in"), "{s}");
    mistake.mend();
    lands(&mut app);
    let s = words(&screen(&mut app, "read again"));
    assert!(!s.contains("parse error") && !s.contains(ASKED), "{s}");
}

/// The same when a read failed while that accept was at work.
#[test]
fn a_read_that_failed_before_the_accepts_end_keeps_its_reason() {
    let (_dir, _chat, mut app) = open("run-elsewhere-note-late");
    typed_and_run(&mut app, "-h");
    let _mistake = Mistake::in_plan(&app);
    super::unread::fails(&mut app, LoadWhy::Tick);
    ends(&mut app, "-h", "well", true);
    assert!(!goes_on(&mut app));
    let s = words(&screen(
        &mut app,
        "the same for each, unread before its end",
    ));
    assert!(!s.contains("do not show that it reads"), "{s}");
    assert!(s.contains("parse error in"), "{s}");
}

/// That the set-up stopped is still said where a step of it was left, or where
/// nothing stands under it: in the detail view, before there is a plan, and
/// once its scan has run.
#[test]
fn a_set_up_that_had_a_step_left_still_says_it_stopped() {
    use crate::app::setup::Setup;
    let stopped = "The set-up stopped: the project could not be read.";
    for (tag, step, plan, up, said) in [
        ("none", Setup::Scan, true, true, false),
        ("no-plan", Setup::Scan, false, true, true),
        ("plan", Setup::Plan, true, true, true),
        ("detail", Setup::Scan, true, false, true),
    ] {
        let (_dir, _chat, mut app) = open(&format!("run-elsewhere-setup-{tag}"));
        if !up {
            press(&mut app, KeyCode::Char('d'));
        }
        let _mistake = Mistake::in_config(&app);
        super::unread::fails(&mut app, LoadWhy::Reaped);
        if !plan {
            app.snapshot.units.clear();
        }
        app.setup = Some(step);
        assert!(!goes_on(&mut app));
        let says = match up {
            true => app.start.note.as_deref() == Some(stopped),
            false => (app.notice.as_ref()).is_some_and(|n| n.text.contains("The set-up stopped")),
        };
        assert_eq!(says, said, "{tag}: {:?} {:?}", app.start.note, app.notice);
    }
}
