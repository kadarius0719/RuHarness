//! The start screen while the chat cannot write: each trouble the cockpit has
//! a dialog for, which Space opens; the chat's helper program missing, which
//! has none; and Check again from this screen, which checks and sends nothing.

use super::connection::script;
use super::start_screen::{screen, up};
use super::*;
use crate::app::asks::tests::press;
use crate::app::start_view::RUN_ACCEPTS;
use crate::app::tests::{app_of, arm, key};
use crate::app::Purpose;
use crate::chat::runtime::Binaries;
use crate::chat::{Problem, Resolver, Trouble};
use crate::testutil::TmpDir;

/// zopfli's start screen, the chat on and not started.
pub(super) fn chat_idle(tag: &str) -> App {
    let mut app = up(app_of("targets/zopfli", tag));
    app.chat_on = true;
    app.chat.bins = Ok(Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    app
}

/// `trouble` as the cockpit keeps it.
pub(super) fn problem(trouble: Trouble) -> Option<Problem> {
    Some(Problem {
        trouble,
        seen: "what was seen".into(),
        fix: None,
    })
}

/// Each trouble that has a dialog: the row says its title, the bottom line how
/// to go on, and Space opens that dialog; Esc there comes back, and nothing
/// was started.
#[test]
fn a_trouble_with_a_dialog_is_one_space_away() {
    let mut app = chat_idle("start-trouble");
    for (trouble, title) in [
        (Trouble::NotFound, "Claude Code was not found"),
        (Trouble::NoRuntimeFile, "--chat-runtime names no program"),
        (
            Trouble::CheckFailed,
            "Claude Code was found, but its check failed",
        ),
        (Trouble::NotSignedIn, "Claude Code is not signed in"),
        (Trouble::Stopped, "Claude Code stopped"),
        (
            Trouble::OldTools,
            "The chat's harness tools are out of date",
        ),
    ] {
        app.chat.problem = problem(trouble);
        let s = screen(&mut app, title);
        assert!(s.contains(&format!("Who writes    ⚠ {title}\n")), "{s}");
        assert!(s.contains("▶  press Space to see how to fix it\n"), "{s}");
        assert!(!s.contains("sign-in is checked"), "{s}");
        assert!(!s.contains(RUN_ACCEPTS), "no run starts from here: {s}");
        press(&mut app, KeyCode::Char(' '));
        let Mode::Dialog(c) = &app.mode else {
            panic!("{title}: no dialog: {:?}", app.mode)
        };
        assert_eq!(c.purpose, Purpose::Connection);
        assert_eq!(c.title, title);
        press(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal) && app.start.up);
        assert!(app.plan_run.is_none() && !app.chat.alive());
    }
}

/// harness-mcp missing has no dialog: the row says what is missing, the line
/// under it the way, there is no action, and Space says both again.
#[test]
fn the_helper_program_missing_says_its_way() {
    let mut app = chat_idle("start-helper");
    for (why, what, way) in [
        (
            "harness-mcp not found: build it beside harness-tui or pass --harness-mcp",
            "the chat's helper program, harness-mcp, was not found",
            "install it as you installed harness-tui, then start the cockpit again",
        ),
        (
            "--harness-mcp /no/such: not an executable file",
            "--harness-mcp names no program",
            "start the cockpit again with the right path after it, or without it",
        ),
    ] {
        app.chat.bins = Err(why.into());
        let s = screen(&mut app, what);
        let words = s.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains(&format!("Who writes ⚠ {what} {way}")), "{s}");
        assert!(!s.contains("▶"), "no action: {s}");
        assert!(!s.contains(RUN_ACCEPTS), "no run starts from here: {s}");
        press(&mut app, KeyCode::Char(' '));
        assert!(matches!(app.mode, Mode::Normal) && app.start.up);
        assert!(app.plan_run.is_none());
        let note = app.start.note.clone().expect("a refusal");
        assert!(
            note[1..].contains(&format!("{}: {way}, or press d", &what[1..])),
            "{note}"
        );
    }
    // The words it is told by are `runtime::resolve`'s own.
    let tmp = TmpDir::new("start-helper-resolve");
    let claude = script(&tmp.0, "claude", "exit 0");
    let no = |mcp: Option<&std::path::Path>| {
        crate::chat::runtime::resolve(Some(&claude), mcp, None, None).unwrap_err()
    };
    for why in [no(None), no(Some(&tmp.0.join("no-such")))] {
        app.chat.bins = Err(why.clone());
        assert!(app.chat_helper_missing().is_some(), "{why}");
    }
}

/// Check again from the start screen: Claude Code answers, the row and the
/// bottom line are what is so now, and nothing is sent — not the last message
/// either, which a run may have written.
#[test]
fn check_again_from_here_only_checks() {
    let tmp = TmpDir::new("start-check-again");
    let mut app = chat_idle("start-check-again");
    app.chat.temp = tmp.0.clone();
    app.chat.last_sent = Some("Move u-cache".into());
    app.chat.problem = problem(Trouble::NotSignedIn);
    let good = script(
        &tmp.0,
        "claude",
        "[ \"$1\" = --version ] && { echo '2.1.274 (Claude Code)'; exit 0; }\nexec cat > /dev/null",
    );
    app.chat.resolver = Some(Resolver {
        runtime: Some(good),
        mcp: Some("/bin/sh".into()),
        exe: None,
        path: None,
    });
    press(&mut app, KeyCode::Char(' '));
    arm(&mut app);
    key(&mut app, 'y');
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    assert!(app.chat.problem.is_none() && app.chat.installed);
    assert!(!app.chat.alive(), "no chat was started");
    assert!(app.chat.input.is_empty() && app.start.up);
    assert!(app.notice.is_none(), "{:?}", app.notice);
    let s = screen(&mut app, "after Check again");
    // What it found came after the key: Space waits a moment.
    assert!(app.start_waits());
    assert!(
        s.contains("Who writes    Claude Code, with its own sign-in\n"),
        "{s}"
    );
    assert!(!s.contains("how to fix it"), "{s}");
    assert!(s.contains("▶  press Space to go on with the run\n"), "{s}");
    assert!(s.contains(RUN_ACCEPTS), "{s}");
}

/// A sign-in that fails as a run starts stops it, and the run's report opens
/// over the start screen: its way out is what that screen offers. Over the
/// detail view it is the item of the tool row's menu, as it was.
#[test]
fn the_report_of_a_failed_sign_in_says_the_way_from_where_it_opens() {
    for start in [true, false] {
        let tmp = TmpDir::new("start-signed-out");
        let mut app = super::start_screen::live("start-signed-out", &tmp);
        press(&mut app, KeyCode::Char(' '));
        assert!(app.plan_run.is_some());
        app.start.up = start;
        let problem = problem(Trouble::NotSignedIn).unwrap();
        app.chat.problem = Some(problem.clone());
        app.on_chat_event(
            crate::chat::Event::Unavailable { problem },
            std::time::Instant::now(),
        );
        assert!(app.plan_run.is_none());
        let s = screen(&mut app, &format!("signed out, start {start}"));
        let card = |app: &App| match &app.mode {
            Mode::Explain { lines, .. } => lines.clone(),
            other => panic!("no report: {other:?}"),
        };
        let lines = card(&app);
        let menu = "choose Check the chat's connection to see how to fix it — check the chat's \
                    connection (the tool row's menu), then Space on the tool row starts a new run.";
        let here = "Space on the start screen shows how to fix it.";
        let (is, is_not) = if start { (here, menu) } else { (menu, here) };
        let head = format!("the chat cannot be used: Claude Code is not signed in — {is} No piece");
        assert!(lines[0].contains(&head), "{lines:?}");
        assert!(!lines[0].contains(is_not), "{lines:?}");
        let again = "Space on the tool row starts a new run over what is left.";
        assert_eq!(lines.last().unwrap() == again, !start, "{lines:?}");
        assert!(!start || !s.contains("tool row"), "{s}");
        // Said and so: the card closed, Space there opens the dialog.
        press(&mut app, KeyCode::Esc);
        if start {
            press(&mut app, KeyCode::Char(' '));
            let Mode::Dialog(c) = &app.mode else {
                panic!("no dialog: {:?}", app.mode)
            };
            assert_eq!(c.purpose, Purpose::Connection);
            // Where Space opens a piece first, the way is the detail view's.
            press(&mut app, KeyCode::Esc);
            for u in &mut app.files.units {
                u.state = crate::files::UnitState::Failing;
            }
            app.open_plan_report();
            let lines = card(&app);
            let way = "d on the start screen shows every step, and the tool row's menu there has \
                       Check the chat's connection.";
            assert!(
                lines[0].contains(&format!("signed in — {way} No piece")),
                "{lines:?}"
            );
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Char('d'));
            app.select(crate::tree::Selection::Project);
            press(&mut app, KeyCode::Enter);
            let Mode::Menu(m) = &app.mode else {
                panic!("no menu: {:?}", app.mode)
            };
            let has = |i: &crate::menu::Item| i.label.contains("Check the chat's connection");
            assert!(m.items.iter().any(has), "{:?}", m.items);
        }
    }
}
