//! How the program is run, changed in another terminal while the cockpit is
//! open on it (the reader of 2027-01-01: the start screen said the check was
//! off while it was on, and Enter in its dialog would have erased the flags).
//! Every test here writes only the files a command writes, and then reads, or
//! presses the keys: none sets what the screen remembers.

use super::start_how_run::{dialog_open_of, event_of, ASKED};
use super::start_screen::{screen, up};
use super::support::keep_answer_in;
use super::unread::{lands, Mistake};
use super::*;
use crate::app::asks::tests::{finished_rust_try, press, MODEL};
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

/// The two files the person was once asked to choose from, and a third.
const DECODE: &str = "src/other/decode.c";
const MINI: &str = "src/other/mini.c";
const A_THIRD: &str = "src/a/third.c";

/// The project's map, holding one choice between `definers`, in this order.
fn map_asks(root: &std::path::Path, definers: &[&str]) {
    let of: Vec<String> = (definers.iter().enumerate())
        .map(|(n, path)| format!(r#"{{"index":"d1.{}","path":"{path}"}}"#, n + 1))
        .collect();
    let of = of.join(",");
    let program = format!(r#"{{"id":"{LZG_TOOL}","path":"src/tools/lzg.c","kind":"main"}}"#);
    let set = format!(r#"{{"set":"d1","definers":[{of}]}}"#);
    let closure = format!(r#"{{"program":"{LZG_TOOL}","questions":["d1"],"duplicates":[{set}]}}"#);
    let text = format!(r#"{{"programs":[{program}],"closures":[{closure}]}}"#);
    crate::project::tests::write_map(root, &text);
}

/// An accept recorded that the person chose `keep` from [`DECODE`] and
/// [`MINI`].
fn chosen_on_disk(app: &App, keep: &str) {
    picks_on_disk(app, &[(&[DECODE, MINI], keep, "person")]);
}

/// An accept recorded those picks: between which files, the one kept, by whom.
fn picks_on_disk(app: &App, picks: &[(&[&str], &str, &str)]) {
    let file = app.config.config_file();
    let text = std::fs::read_to_string(&file).unwrap();
    let text: String = (text.lines().filter(|l| !l.starts_with("picks = ")))
        .map(|l| format!("{l}\n"))
        .collect();
    let of: Vec<String> = (picks.iter())
        .map(|(of, keep, by)| format!("{{ definers = {of:?}, keep = \"{keep}\", by = \"{by}\" }}"))
        .collect();
    let at = "configuration = ";
    let picks = format!("picks = [{}]\n{at}", of.join(", "));
    std::fs::write(file, text.replacen(at, &picks, 1)).unwrap();
}

/// A try of the piece `u-encode`, of the test program when `test`, as it is on
/// disk while it waits for an answer, or once another terminal ended it.
fn a_try(app: &App, test: bool, outcome: &str) {
    let (ledger, id) = (app.config.ledger(), "a-0000000000e1");
    let dir = match test {
        true => harness_core::attempts::driver_attempt_dir(&ledger, "u-encode", id),
        false => harness_core::attempts::attempt_dir(&ledger, "u-encode", id),
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut record = finished_rust_try("u-encode", id);
    record.outcome = outcome.into();
    record.stage = test.then(|| "driver".to_string());
    record.store(&dir).unwrap();
}

/// The run dialog, from the menu of the tool's row in the detail view.
fn from_the_menu(app: &mut App) {
    if app.start.up {
        press(app, KeyCode::Char('d'));
    }
    let run = crate::menu::Action::RunWith(LZG_TOOL.into());
    app.choose(&crate::menu::item("", run, None));
    assert!(matches!(app.mode, Mode::Typed(_)), "{:?}", app.mode);
}

/// Enter in the dialog runs nothing and keeps it open: why, as it says it.
fn refused(app: &mut App, what: &str) -> String {
    assert_eq!(later(app, KeyCode::Enter), Command::None, "{what}");
    assert!(!app.running);
    let Mode::Typed(t) = &app.mode else {
        panic!("{what}: {:?}", app.mode)
    };
    let why = t.problem.clone().unwrap_or_default();
    let s = screen(app, what);
    assert!(s.contains("Not run: ") && !s.contains(".."), "{s}");
    why
}

/// Enter runs the accept: its argv.
fn runs(app: &mut App) -> Vec<String> {
    match later(app, KeyCode::Enter) {
        Command::Accept(p) => strs(&p.argv),
        other => panic!("no accept: {other:?} {:?} {:?}", app.mode, app.notice),
    }
}

/// What `harness project accept` leaves in the program's file, run from
/// another terminal (or as this cockpit's command): its run name, and its
/// check on with `flags` or off.
fn accepted_on_disk(app: &App, name: &str, flags: Option<&[&str]>) {
    accepted_on_disk_in(&app.config.target, name, flags);
}

/// [`accepted_on_disk`], of the project at `root`.
fn accepted_on_disk_in(root: &std::path::Path, name: &str, flags: Option<&[&str]>) {
    let file = harness_core::config::tool_dir(root, LZG_TOOL).join("harness.toml");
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
    let Command::Accept(p) = later(app, KeyCode::Enter) else {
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
    let Command::Accept(p) = later(&mut app, KeyCode::Enter) else {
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
    let Command::Accept(p) = later(&mut app, KeyCode::Enter) else {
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
/// asked. One that cannot be read is said at Enter, and nothing runs.
#[test]
fn the_map_is_read_again_too() {
    let (dir, _chat, mut app) = open("run-elsewhere-map");
    let s = screen(&mut app, "a program");
    assert!(s.contains(ASKED), "{s}");
    press(&mut app, KeyCode::Char(' '));
    crate::project::tests::write_map(&dir.0, "{");
    let s = refused(&mut app, "a map that cannot be read");
    assert!(s.contains("could not be read as JSON"), "{s}");
    later(&mut app, KeyCode::Esc);
    app.start.not_now.clear();
    map(&dir.0, "fuzz");
    lands(&mut app);
    let s = screen(&mut app, "no program to run");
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
    // What that accept wrote is known, though no read came after it.
    let known = &app.project.as_ref().unwrap().runs[LZG_TOOL];
    assert_eq!(known.flags, Some(vec!["-h".to_string()]));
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

/// The three ways to what the screens know of a program: the cockpit started on
/// it; opened from the project view; open while another terminal changed it,
/// and then read. Each value of the project and of the program is the same.
#[test]
fn every_way_in_knows_the_same() {
    let (dir, _chat, mut app) = open("run-elsewhere-ways");
    let mut viewed = App::new_project({
        let mut c = app.config.clone();
        c.tool = None;
        c
    });
    accepted_on_disk(&app, "other", Some(&["-c"]));
    map_asks(&dir.0, &[DECODE, MINI]);
    a_try(&app, true, "in-progress");
    lands(&mut app);
    let read = || crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
    let mut started = App::new(app.config.clone(), read());
    started.join_project();
    viewed.open_tool(LZG_TOOL.into(), read());
    let all = |app: &App| {
        let p = app.project.as_ref().unwrap();
        // No `..`: a value added to it is compared here too, or said not to be
        // of the project.
        let crate::app::ProjectState {
            map,
            tools,
            advice,
            labels,
            config_newer,
            progress,
            runs,
            // The screen's own.
            shown: _,
            chat_wanted: _,
            just_accepted: _,
        } = p;
        assert_eq!(runs[LZG_TOOL].run_name, "other");
        assert_eq!(runs[LZG_TOOL].flags, Some(vec!["-c".to_string()]));
        assert_eq!(progress[LZG_TOOL].waits, ["u-encode"]);
        assert_eq!(p.map().unwrap().get(LZG_TOOL).unwrap().held.len(), 1);
        format!("{map:?} {tools:?} {advice:?} {labels:?} {config_newer} {progress:?} {runs:?}")
    };
    assert_eq!(all(&app), all(&started));
    assert_eq!(all(&app), all(&viewed));
}

/// A question open when the cockpit read it last and answered elsewhere since:
/// Enter is not refused for it, with no read between.
#[test]
fn a_question_answered_elsewhere_refuses_nothing() {
    for test in [false, true] {
        let (_dir, _chat, mut app) = open(&format!("run-elsewhere-answered-{test}"));
        a_try(&app, test, "in-progress");
        lands(&mut app);
        from_the_menu(&mut app);
        let why = refused(&mut app, "a question is open");
        assert!(why.contains("tool t-lzg has a question open"), "{why}");
        a_try(&app, test, "red");
        assert_eq!(runs(&mut app).last().unwrap(), "--run-with=");
    }
}

/// A question posed elsewhere since the last read, of a try of the Rust or of
/// the test program: Enter is refused in its words, and nothing is written.
#[test]
fn a_question_posed_elsewhere_refuses_enter() {
    for test in [false, true] {
        let (_dir, _chat, mut app) = open(&format!("run-elsewhere-posed-{test}"));
        press(&mut app, KeyCode::Char(' '));
        a_try(&app, test, "in-progress");
        let why = refused(&mut app, "a question was posed");
        assert!(why.contains("tool t-lzg has a question open"), "{why}");
    }
}

/// A file of the program saved with a mistake since the last read: Enter says
/// that the project cannot be read and why, and the screens say it next.
#[test]
fn a_read_that_fails_at_enter_runs_nothing() {
    for plan in [false, true] {
        let (_dir, _chat, mut app) = open(&format!("run-elsewhere-enter-{plan}"));
        press(&mut app, KeyCode::Char(' '));
        let _mistake = match plan {
            true => Mistake::in_plan(&app),
            false => Mistake::in_config(&app),
        };
        let why = refused(&mut app, "it cannot be read at Enter");
        assert!(
            why.contains("the project cannot be read: parse error in"),
            "{why}"
        );
        assert!(!app.load_now() && app.unread().is_some());
    }
}

/// Nor does the dialog open over a project that cannot be read: the screen says
/// so, as after any read that failed.
#[test]
fn it_does_not_open_on_what_cannot_be_read() {
    let (_dir, _chat, mut app) = open("run-elsewhere-opening");
    let _mistake = Mistake::in_config(&app);
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::Reload);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    app.request_load(LoadWhy::Key);
    assert!(!goes_on(&mut app));
    let s = words(&screen(&mut app, "it could not be read"));
    assert!(
        s.contains("Cannot read the project") && s.contains("parse error in"),
        "{s}"
    );
}

/// The map made again with a third file that defines the same functions, first
/// by its path: the number of the file the person chose is another file's now.
/// Enter names theirs by its path.
#[test]
fn a_file_chosen_is_named_by_its_path() {
    let (dir, _chat, mut app) = open("run-elsewhere-third");
    chosen_on_disk(&app, MINI);
    map_asks(&dir.0, &[DECODE, MINI]);
    lands(&mut app);
    // An accept of this session too: its command is not used again.
    let keep = format!("d1={MINI}");
    let argv = answers(&mut app, "-x", "error", false);
    assert!(argv.contains(&keep), "{argv:?}");
    assert!(goes_on(&mut app));
    press(&mut app, KeyCode::Char(' '));
    map_asks(&dir.0, &[A_THIRD, DECODE, MINI]);
    let argv = runs(&mut app);
    assert!(argv.contains(&keep), "{argv:?}");
    assert!(!argv.iter().any(|a| a.contains("d1.")), "{argv:?}");
}

/// The file the person chose is no longer there to choose: nothing is accepted,
/// that is said, and they choose again; the accept that follows keeps the flags
/// they typed and names the new file by its path.
#[test]
fn a_file_no_longer_there_is_asked_about_again() {
    let (dir, _chat, mut app) = open("run-elsewhere-gone");
    chosen_on_disk(&app, MINI);
    map_asks(&dir.0, &[DECODE, MINI]);
    lands(&mut app);
    press(&mut app, KeyCode::Char(' '));
    later(&mut app, KeyCode::Char('-'));
    later(&mut app, KeyCode::Char('c'));
    map_asks(&dir.0, &[A_THIRD, DECODE]);
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    let Mode::Menu(m) = &app.mode else {
        panic!("not asked: {:?} {:?}", app.mode, app.notice)
    };
    let gone = format!("{MINI}, which you chose before, is no longer one of the files to keep.");
    assert_eq!(m.note[0], gone);
    let files: Vec<&str> = m.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(files, [format!("1  {A_THIRD}"), format!("2  {DECODE}")]);
    let second = m.items[1].clone();
    // The map made again once more, the other way round, under the open menu.
    map_asks(&dir.0, &[DECODE, A_THIRD]);
    app.choose(&second);
    let Mode::Dialog(c) = &app.mode else {
        panic!("no accept to confirm: {:?} {:?}", app.mode, app.notice)
    };
    let crate::app::Purpose::Act(p) = &c.purpose else {
        panic!("{:?}", c.purpose)
    };
    let argv = strs(&p.argv);
    assert!(argv.contains(&format!("d1={DECODE}")), "{argv:?}");
    assert_eq!(argv.last().unwrap(), "--run-with=-c");
}

/// A file chosen once, and no choice left to make: Enter says so, and where the
/// program is accepted again.
#[test]
fn a_choice_that_is_over_is_said() {
    let (dir, _chat, mut app) = open("run-elsewhere-over");
    chosen_on_disk(&app, MINI);
    map_asks(&dir.0, &[DECODE, MINI]);
    lands(&mut app);
    press(&mut app, KeyCode::Char(' '));
    map(&dir.0, "main");
    let why = refused(&mut app, "no choice is left");
    assert!(
        why.contains(MINI) && why.contains("from the project view"),
        "{why}"
    );
}

/// A read by itself brings the change while the person types: an Enter within
/// the quiet time after that change, not after their last key, writes nothing.
#[test]
fn the_quiet_time_counts_from_the_change() {
    let (_dir, _chat, mut app) = open("run-elsewhere-quiet");
    press(&mut app, KeyCode::Char(' '));
    app.on_key(KeyEvent::from(KeyCode::Char('-')), Instant::now());
    app.on_key(KeyEvent::from(KeyCode::Char('k')), Instant::now());
    // Longer than the quiet time after the last key and the opening, whose
    // clock the helper sets a little ahead.
    std::thread::sleep(crate::dialog::ARM_QUIET + ms(500));
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    lands(&mut app);
    let enter = KeyEvent::from(KeyCode::Enter);
    let did = app.on_key(enter, Instant::now());
    assert_eq!(did, Command::None, "the change was not seen yet");
    assert_eq!(line(&app), "-k");
    let s = screen(&mut app, "changed by a read");
    assert!(s.contains("│press Enter.  "), "{s}");
    assert!(!s.contains("..") && !s.contains("Not run"), "{s}");
}

/// Left with Esc after it showed flags given elsewhere: a read follows, and no
/// piece says any more that nobody said how the program is run.
#[test]
fn esc_is_followed_by_a_read() {
    let (_dir, _chat, mut app) = open("run-elsewhere-esc");
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    press(&mut app, KeyCode::Char(' '));
    later(&mut app, KeyCode::Esc);
    assert!(goes_on(&mut app), "no read followed");
    let s = words(&screen(&mut app, "left, and read"));
    assert!(!s.contains("is not said yet") && !s.contains(ASKED), "{s}");
    assert!(s.contains("press Space to start the run"), "{s}");
}

/// Said elsewhere while the dialog was open, and left with Esc before any read:
/// Esc reads, so the screen does not ask what is answered.
#[test]
fn esc_goes_by_what_the_files_hold() {
    let (_dir, _chat, mut app) = open("run-elsewhere-esc-late");
    press(&mut app, KeyCode::Char(' '));
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    assert!(app.load_request.is_none());
    later(&mut app, KeyCode::Esc);
    assert!(app.load_request.is_some(), "no read follows");
    let flags = app.tool_run(LZG_TOOL).unwrap().flags;
    assert_eq!(flags, Some(vec!["-c".to_string()]));
    let s = words(&screen(&mut app, "left, not read whole yet"));
    assert!(!s.contains(ASKED), "{s}");
}

/// The chat answered a choice while the program is open: all a read brings of
/// the project is taken, its map too.
#[test]
fn the_chats_answer_takes_the_project_as_it_is() {
    let (dir, _chat, mut app) = open("run-elsewhere-answer");
    map_asks(&dir.0, &[DECODE, MINI]);
    let held = |app: &App| (app.project_offered(LZG_TOOL)).map_or(0, |o| o.held.len());
    assert_eq!(held(&app), 0);
    app.chat_map_answered();
    assert_eq!(held(&app), 1);
}

/// A plan that cannot be read is not a program without one: what a read
/// brings says why, whoever asks for it.
#[test]
fn a_plan_that_cannot_be_read_is_said() {
    let (dir, _chat, app) = open("run-elsewhere-plan");
    assert!(crate::app::OpenNow::read(&dir.0, LZG_TOOL).is_ok());
    let _mistake = Mistake::in_plan(&app);
    let why = crate::app::OpenNow::read(&dir.0, LZG_TOOL).unwrap_err();
    assert!(why.contains("parse error in"), "{why}");
}

/// Accepted elsewhere from other C with the same flags: what this session's
/// trial of the program before saw is not said of this one.
#[test]
fn a_trial_is_of_the_program_it_tried() {
    let (_dir, _chat, mut app) = open("run-elsewhere-other-c");
    answers(&mut app, "-x", "error", false);
    assert!(goes_on(&mut app));
    let s = screen(&mut app, "bad flags");
    assert!(s.contains(ASKED), "{s}");
    let file = app.config.config_file();
    let text = std::fs::read_to_string(&file).unwrap();
    let hash = |c: &str| format!("blake3:{}", c.repeat(64));
    let stamp = format!(
        "map = {{ root_hash = \"{}\", inputs_hash = \"{}\" }}\nconfiguration = ",
        hash("a"),
        hash("b")
    );
    std::fs::write(&file, text.replacen("configuration = ", &stamp, 1)).unwrap();
    lands(&mut app);
    let s = screen(&mut app, "the same flags, another program");
    assert!(!s.contains(ASKED), "{s}");
}

/// In the project view too: the dialog opens on what the files hold, the rows
/// follow, and a program that cannot be read opens nothing and says why.
#[test]
fn the_project_view_goes_by_the_files_too() {
    let (dir, _chat, app) = open("run-elsewhere-view");
    let mut config = app.config.clone();
    config.tool = None;
    let mut app = App::new_project(config);
    app.select(crate::tree::Selection::Program(LZG_TOOL.into()));
    assert!(!screen(&mut app, "the view").contains("needs a decision"));
    map_asks(&dir.0, &[DECODE, MINI]);
    accepted_on_disk_in(&dir.0, "lzg", Some(&["-c"]));
    a_row(&mut app, LZG_TOOL);
    assert_eq!(line(&app), "-c");
    later(&mut app, KeyCode::Esc);
    crate::project::tests::write_map(&dir.0, r#"{"programs":[]}"#);
    a_row(&mut app, LZG_TOOL);
    later(&mut app, KeyCode::Esc);
    let tool = crate::tree::Selection::Tool(LZG_TOOL.into());
    assert!(
        crate::tree::row_of(&app.rows, &tool).is_some(),
        "no row of its own"
    );
    let file = harness_core::config::tool_dir(&dir.0, LZG_TOOL).join("harness.toml");
    std::fs::write(file, "[oracle\n").unwrap();
    let run = crate::menu::Action::RunWith(LZG_TOOL.into());
    assert_eq!(app.choose(&crate::menu::item("", run, None)), Command::None);
    // Too long for the status line: on a card.
    assert!(matches!(app.mode, Mode::Explain { .. }), "{:?}", app.mode);
    let said = app
        .notice
        .as_ref()
        .map(|n| n.text.clone())
        .unwrap_or_default();
    assert!(
        said.contains("the project cannot be read: parse error in"),
        "{said}"
    );
}

/// The run dialog of `id`, from a menu.
fn a_row(app: &mut App, id: &str) {
    app.choose(&crate::menu::item(
        "",
        crate::menu::Action::RunWith(id.into()),
        None,
    ));
    assert!(
        matches!(app.mode, Mode::Typed(_)),
        "{:?} {:?}",
        app.mode,
        app.notice
    );
}

/// Nothing new on disk: the dialog opens, and is left, with no read after it.
#[test]
fn nothing_new_reads_nothing_more() {
    let (_dir, _chat, mut app) = open("run-elsewhere-same");
    press(&mut app, KeyCode::Char(' '));
    later(&mut app, KeyCode::Esc);
    assert!(app.load_request.is_none());
}

/// Each file is checked before it is read: a plan that is a link is not read.
#[test]
fn a_plan_that_is_a_link_is_not_read() {
    let (dir, _chat, mut app) = open("run-elsewhere-link");
    press(&mut app, KeyCode::Char(' '));
    let plan = app.config.ledger().plan_path();
    std::fs::rename(&plan, dir.0.join("elsewhere.toml")).unwrap();
    std::os::unix::fs::symlink(dir.0.join("elsewhere.toml"), &plan).unwrap();
    let why = refused(&mut app, "a link");
    assert!(why.contains("is not a regular file"), "{why}");
}

/// A question of a piece in Rust, or of one set aside, is a question open; one
/// that another try took the place of is not.
#[test]
fn which_questions_count() {
    for status in ["verified", "blocked", "pending"] {
        let (_dir, _chat, mut app) = open(&format!("run-elsewhere-count-{status}"));
        from_the_menu(&mut app);
        let plan = app.config.ledger().plan_path();
        let text = std::fs::read_to_string(&plan).unwrap();
        let at = text.find("id = \"u-encode\"").unwrap();
        let (head, tail) = text.split_at(at);
        let tail = tail.replacen("\"pending\"", &format!("\"{status}\""), 1);
        std::fs::write(&plan, format!("{head}{tail}")).unwrap();
        a_try(&app, false, "in-progress");
        let why = refused(&mut app, status);
        assert!(why.contains("has a question open"), "{status}: {why}");
        if status != "pending" {
            continue;
        }
        // Another try of the same C, asked later, was accepted.
        let mut later_try = finished_rust_try("u-encode", "a-0000000000e2");
        (later_try.promoted, later_try.step) = (true, 2);
        let dir =
            harness_core::attempts::attempt_dir(&app.config.ledger(), "u-encode", "a-0000000000e2");
        std::fs::create_dir_all(&dir).unwrap();
        later_try.store(&dir).unwrap();
        runs(&mut app);
    }
}

/// Which of the files chosen before answers a choice of the map as it is now:
/// the one chosen from the most of its files; two that disagree are the
/// person's to settle; what the harness picked by itself is not theirs.
#[test]
fn which_choice_answers_a_set() {
    let other = "src/other/else.c";
    let (dir, _chat, mut app) = open("run-elsewhere-which");
    map_asks(&dir.0, &[A_THIRD, DECODE, MINI]);
    picks_on_disk(
        &app,
        &[
            (&[A_THIRD, other], A_THIRD, "person"),
            (&[DECODE, MINI], MINI, "person"),
        ],
    );
    from_the_menu(&mut app);
    // The other one answers nothing here and is gone: asked only for that.
    let why = refused(&mut app, "one answers it, one is gone");
    assert!(why.contains(A_THIRD) && !why.contains(MINI), "{why}");
    picks_on_disk(
        &app,
        &[
            (&[A_THIRD, other], A_THIRD, "links"),
            (&[DECODE, MINI], MINI, "person"),
        ],
    );
    let argv = runs(&mut app);
    assert!(argv.contains(&format!("d1={MINI}")), "{argv:?}");
    picks_on_disk(
        &app,
        &[
            (&[A_THIRD, other], A_THIRD, "person"),
            (&[other, MINI], MINI, "person"),
        ],
    );
    from_the_menu(&mut app);
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    let Mode::Menu(m) = &app.mode else {
        panic!("not asked: {:?}", app.mode)
    };
    assert_eq!(m.items.len(), 3);
    assert!(m.note[0].contains(" and "), "{:?}", m.note);
}

/// A question open refuses before the person is asked to choose again.
#[test]
fn a_question_refuses_before_a_choice_is_asked() {
    let (dir, _chat, mut app) = open("run-elsewhere-both");
    chosen_on_disk(&app, MINI);
    map_asks(&dir.0, &[A_THIRD, DECODE]);
    from_the_menu(&mut app);
    a_try(&app, false, "in-progress");
    let why = refused(&mut app, "both");
    assert!(why.contains("has a question open"), "{why}");
}

/// Accepted elsewhere with the same flags and another file chosen: the trial
/// before it is not this program's. An accept with no trial leaves none.
#[test]
fn a_trial_goes_with_the_files_it_tried() {
    let (_dir, _chat, mut app) = open("run-elsewhere-other-file");
    chosen_on_disk(&app, MINI);
    let tried = |app: &mut App| {
        let bad = event_of(LZG_TOOL, "person", "\"-x\"", "error", 0, "", false);
        app.trial_seen(
            LZG_TOOL,
            crate::app::typed_ask::Trial::from_event(LZG_TOOL, &bad),
        );
    };
    accepted_on_disk(&app, "lzg", Some(&["-x"]));
    lands(&mut app);
    tried(&mut app);
    assert!(app.trial(LZG_TOOL).is_some());
    chosen_on_disk(&app, DECODE);
    lands(&mut app);
    assert!(app.trial(LZG_TOOL).is_none());
    tried(&mut app);
    app.trial_seen(LZG_TOOL, None);
    assert!(app.trial(LZG_TOOL).is_none());
}

/// "Changed elsewhere" goes with the next thing the person types, in each way,
/// and gives way to what refuses the next Enter.
#[test]
fn the_changed_line_goes_with_the_next_key() {
    type Types = fn(&mut App);
    let ways: [(&str, Types); 4] = [
        ("a letter", |a| {
            later(a, KeyCode::Char('k'));
        }),
        ("backspace", |a| {
            later(a, KeyCode::Backspace);
        }),
        ("a paste", |a| a.on_paste("k")),
        ("a refusal", |a| {
            a_try(a, false, "in-progress");
            refused(a, "refused after a change");
        }),
    ];
    let (_dir, _chat, mut app) = open("run-elsewhere-line");
    press(&mut app, KeyCode::Char(' '));
    for (n, (what, types)) in ways.into_iter().enumerate() {
        accepted_on_disk(&app, "lzg", Some(&[["-a", "-b"][n % 2]]));
        lands(&mut app);
        let said = "was changed elsewhere";
        assert!(screen(&mut app, what).contains(said), "{what}");
        types(&mut app);
        assert!(!screen(&mut app, what).contains(said), "{what}");
    }
}

/// The reader of 2027-01-01: an answer the judge could not rule on is kept, and
/// another try is accepted later. Nothing of it waits, so Enter runs.
#[test]
fn a_try_that_was_settled_refuses_nothing() {
    let (_dir, _chat, mut app) = open("run-elsewhere-settled");
    a_try(&app, false, "in-progress");
    keep_answer_in(&app.config.ledger(), "u-encode", "a-0000000000e1", "seen");
    let mut later_try = finished_rust_try("u-encode", "a-0000000000e2");
    (later_try.promoted, later_try.step) = (true, 9);
    let dir =
        harness_core::attempts::attempt_dir(&app.config.ledger(), "u-encode", "a-0000000000e2");
    std::fs::create_dir_all(&dir).unwrap();
    later_try.store(&dir).unwrap();
    from_the_menu(&mut app);
    assert_eq!(runs(&mut app).last().unwrap(), "--run-with=");
}

/// The file chosen is gone and its menu is open; the program is accepted
/// elsewhere with other flags: the menu's end runs nothing over them, and the
/// dialog shows them.
#[test]
fn flags_given_while_a_file_is_chosen_are_not_erased() {
    let (dir, _chat, mut app) = open("run-elsewhere-menu");
    chosen_on_disk(&app, MINI);
    map_asks(&dir.0, &[A_THIRD, DECODE]);
    from_the_menu(&mut app);
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    let Mode::Menu(m) = &app.mode else {
        panic!("not asked: {:?} {:?}", app.mode, app.notice)
    };
    let row = m.items[1].clone();
    accepted_on_disk(&app, "lzg", Some(&["-c"]));
    assert_eq!(app.choose(&row), Command::None);
    assert!(matches!(app.mode, Mode::Typed(_)), "{:?}", app.mode);
    assert_eq!(line(&app), "-c");
    let s = words(&screen(&mut app, "accepted elsewhere under the menu"));
    assert!(s.contains("was changed elsewhere"), "{s}");
}

/// The same menu, the map made again under it and read: the row chosen keeps
/// the file it showed or is asked anew, never another file.
#[test]
fn a_row_keeps_the_file_it_showed() {
    let (dir, _chat, mut app) = open("run-elsewhere-row");
    chosen_on_disk(&app, MINI);
    map_asks(&dir.0, &[A_THIRD, DECODE]);
    from_the_menu(&mut app);
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    let Mode::Menu(m) = &app.mode else {
        panic!("not asked: {:?} {:?}", app.mode, app.notice)
    };
    let row = m.items[1].clone();
    assert!(row.label.contains(DECODE), "{}", row.label);
    map_asks(&dir.0, &[DECODE, A_THIRD]);
    lands(&mut app);
    app.choose(&row);
    let argv = crate::app::tests::dialog_argv(&app);
    assert!(argv.contains(&format!("d1={DECODE}")), "{argv:?}");
}
