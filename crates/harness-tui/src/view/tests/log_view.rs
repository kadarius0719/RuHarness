//! The Log view (docs/RUN-LOG-DESIGN.md §3 and §5): its goldens, the keys it
//! keeps and passes, and a pause on a hand-off said first in the details.

use super::*;

/// Fixed events for the Log view's goldens (docs/RUN-LOG-DESIGN.md §3),
/// at a fixed clock shown in UTC.
fn log_events(app: &mut App) {
    use crate::runlog::{Kind, Tone as L};
    use std::time::{Duration, UNIX_EPOCH};
    app.runlog.set_offset(Some(0));
    let t0 = UNIX_EPOCH + Duration::from_secs(1_762_535_553);
    let at = |s: u64| t0 + Duration::from_secs(s);
    type Row<'a> = (u64, Kind, Option<&'a str>, &'a str, Option<&'a str>, L);
    let rows: [Row; 10] = [
        (0, Kind::Dialog, Some("u-lib"), "Re-check u-lib? — Run", None, L::Label),
        (
            1,
            Kind::Command,
            Some("u-lib"),
            "Re-check u-lib — started (allowed by you)",
            Some("/opt/ruharness/bin/harness --json verify u-lib --target=/work/case"),
            L::Plain,
        ),
        (
            2,
            Kind::Command,
            Some("u-lib"),
            "[check] symbol-set ✓ 1 exported symbol(s) match",
            Some(r#"{"k":"check","unit":"u-lib","name":"symbol-set","passed":true,"detail":"1 exported symbol(s) match"}"#),
            L::Good,
        ),
        (
            40,
            Kind::Command,
            Some("u-lib"),
            "turn 1 generate → …  (d-8378804af048)",
            Some(r#"{"k":"turn-start","unit":"u-lib","attempt":"d-8378804af048","index":1,"kind":"generate"}"#),
            L::Plain,
        ),
        (
            41,
            Kind::Command,
            Some("u-lib"),
            "waiting for the chat's answer to turn 1",
            Some("exit 1 · paused: waiting for the chat's answer to turn 1 (the reply goes to …/bec63844.response.json) (41 s)"),
            L::Notice,
        ),
        (
            42,
            Kind::Chat,
            Some("u-lib"),
            "told the chat how it ended: waiting for its answer",
            Some("told the chat: Ran by the cockpit after the person confirmed it: {\"outcome\":\"awaiting\"}"),
            L::Dim,
        ),
        (
            55,
            Kind::Chat,
            Some("u-lib"),
            "· read the request of d-8378804a… (page 1)",
            Some(r#"harness_request {"attempt":"d-8378804af048","page":1}"#),
            L::Dim,
        ),
        (
            56,
            Kind::Chat,
            Some("u-lib"),
            "· read the request of d-8378804a… (page 1) — done",
            None,
            L::Dim,
        ),
        (
            400,
            Kind::Chat,
            Some("u-lib"),
            "Claude Code says: the reply hit the output limit; the chat goes on from where it was cut",
            None,
            L::Cockpit,
        ),
        (
            401,
            Kind::Notice,
            None,
            "a notice the row showed, with a \u{1b}[31mcontrol\u{1b}[0m in it",
            None,
            L::Notice,
        ),
    ];
    for (s, k, piece, words, raw, tone) in rows {
        app.runlog.push_at(at(s), k, piece, words, raw, tone);
    }
}

/// Goldens of the Log view (docs/RUN-LOG-DESIGN.md §3): plain, raw,
/// scrolled with its hint, the footer's two states, the narrow
/// terminal's one row, the title's count of what memory dropped.
#[test]
fn golden_log_plain_raw_and_scrolled() {
    let mut app = app("glog");
    log_events(&mut app);
    key(&mut app, 'L');
    assert!(matches!(
        app.mode,
        Mode::Log {
            follow: true,
            raw: false,
            ..
        }
    ));
    let buffer = render(&mut app, 120, 30);
    golden("log.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(
        screen.contains("17:12:33  u-lib  Re-check u-lib? — Run"),
        "{screen}"
    );
    assert!(
        screen.contains("copy this file when reporting a problem"),
        "{screen}"
    );
    assert!(
        !screen.contains("verify u-lib --target"),
        "raw off: {screen}"
    );
    assert!(!screen.contains('\u{1b}'), "filtered: {screen}");
    assert!(
        screen.lines().last().unwrap().contains(" r raw "),
        "{screen}"
    );
    // Raw on: the command line, the event record, the tool call.
    key(&mut app, 'r');
    let buffer = render(&mut app, 120, 30);
    golden("log-raw.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(screen.contains("Log — this session · raw"), "{screen}");
    assert!(screen.contains("verify u-lib --target"), "{screen}");
    assert!(screen.contains(r#"harness_request {"attempt""#), "{screen}");
    assert!(
        screen.lines().last().unwrap().contains(" r raw off "),
        "{screen}"
    );
    // Scrolled up: the hint to the newest; End follows again.
    key(&mut app, 'r');
    let buffer = render(&mut app, 120, 14);
    assert!(
        text(&buffer).contains("Claude Code says"),
        "follows the end"
    );
    code(&mut app, KeyCode::Up);
    code(&mut app, KeyCode::Up);
    let buffer = render(&mut app, 120, 14);
    golden("log-scrolled.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(screen.contains("End: newest"), "{screen}");
    assert!(matches!(app.mode, Mode::Log { follow: false, .. }));
    code(&mut app, KeyCode::End);
    let buffer = render(&mut app, 120, 14);
    assert!(matches!(app.mode, Mode::Log { follow: true, .. }));
    assert!(!text(&buffer).contains("End: newest"));
    // The footer when the file is not written; the title's count.
    app.runlog.not_written =
        Some("migration/build is not a directory (symlinks are refused)".into());
    app.runlog.dropped = 12;
    let screen = text(&render(&mut app, 120, 30));
    assert!(
        screen.contains("not written: migration/build is not a directory (symlinks are refused) — this view shows this session only"),
        "{screen}"
    );
    assert!(
        screen.contains("(the first 12 are in the file)"),
        "{screen}"
    );
    // Too narrow: one row, offering Esc.
    let screen = text(&render(&mut app, 38, 20));
    assert!(
        screen.contains("make the window wider") && screen.contains("Esc closes"),
        "{screen}"
    );
    code(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal));
    // Nothing yet: said.
    let mut empty = app_of(READ_SCALEFACTORS, "glog-empty");
    empty.runlog.events.clear();
    key(&mut empty, 'L');
    assert!(text(&render(&mut empty, 120, 30)).contains("Nothing yet: the log fills"));
}

/// docs/RUN-LOG-DESIGN.md §3: the keys the Log keeps and the ones it
/// passes — `r` is raw, never Retry; `m` does nothing; `x` cancels and
/// `q` quits through their dialogs; `L` and Esc close; Ctrl-L opens it
/// from the chat; the wheel scrolls it.
#[test]
fn the_log_keeps_its_keys_and_passes_cancel_and_quit() {
    let mut app = app("log-keys");
    log_events(&mut app);
    running(&mut app);
    key(&mut app, 'L');
    render(&mut app, 120, 30);
    key(&mut app, 'm');
    assert!(matches!(app.mode, Mode::Log { .. }));
    assert_eq!(
        app.notice.as_ref().map(|n| n.text.as_str()),
        Some("the log is open — Esc closes it")
    );
    key(&mut app, 'r');
    assert!(
        matches!(app.mode, Mode::Log { raw: true, .. }),
        "raw, never Retry"
    );
    key(&mut app, 'a');
    assert!(
        matches!(app.mode, Mode::Log { .. }),
        "no accelerator: {:?}",
        app.mode
    );
    key(&mut app, 'x');
    assert!(
        matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel),
        "{:?}",
        app.mode
    );
    app.mode = Mode::Normal;
    key(&mut app, 'L');
    key(&mut app, 'q');
    assert!(
        matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit),
        "{:?}",
        app.mode
    );
    app.mode = Mode::Normal;
    key(&mut app, 'L');
    key(&mut app, 'L');
    assert!(matches!(app.mode, Mode::Normal));
    // From the chat: Ctrl-L; letters there are text.
    app.focus = Focus::Chat;
    app.chat_on = true;
    key(&mut app, 'L');
    assert!(
        matches!(app.mode, Mode::Normal),
        "a letter is text in the chat"
    );
    app.on_key(
        KeyEvent::new(
            KeyCode::Char('l'),
            ratatui::crossterm::event::KeyModifiers::CONTROL,
        ),
        Instant::now(),
    );
    assert!(matches!(app.mode, Mode::Log { .. }));
    let screen = text(&render(&mut app, 120, 30));
    assert!(
        screen.lines().last().unwrap().contains("Ctrl-X cancel"),
        "{screen}"
    );
    // The wheel scrolls the log, never the pane under it.
    let before = app.mode.clone();
    app.on_mouse(
        ratatui::crossterm::event::MouseEvent {
            kind: ratatui::crossterm::event::MouseEventKind::ScrollUp,
            column: 40,
            row: 10,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        },
        Instant::now(),
        std::time::Duration::ZERO,
    );
    assert!(
        matches!(app.mode, Mode::Log { follow: false, .. }),
        "{:?} from {before:?}",
        app.mode
    );
}

/// docs/RUN-LOG-DESIGN.md §5: a run that paused on a hand-off says so
/// first in Details, in plain words; a finished run has no such row.
#[test]
fn details_say_the_pause_is_normal_first() {
    let mut app = app("details-pause");
    running(&mut app);
    app.running = false;
    if let Some(run) = app.run.as_mut() {
        run.narrator.on_event(&crate::events::Event::Awaiting {
            attempt: Some("a-0123456789ab".into()),
            path: "/work/case/migration/units/u-lib/traces/external/0123abcd.response.json".into(),
            resume: "harness migrate u-lib".into(),
            args: None,
            request_key: Some("0123abcd".into()),
        });
        run.exit = Some("paused: waiting for your answer — …/0123abcd.response.json".into());
    }
    key(&mut app, 'c');
    let screen = text(&render(&mut app, 120, 30));
    let first = screen
        .lines()
        .position(|l| l.contains("This pause is normal: the harness wrote its question to a file"))
        .expect(&screen);
    let argv = screen
        .lines()
        .position(|l| l.contains("$ /opt/ruharness"))
        .unwrap();
    assert!(first < argv, "the pause row comes first: {screen}");
    assert!(screen.contains("waits for your answer —"), "{screen}");
    assert!(
        screen.contains("/work/case/migration/units/u-lib/traces/external/0123abcd.response.json"),
        "{screen}"
    );
    app.mode = Mode::Normal;
    if let Some(run) = app.run.as_mut() {
        run.exit = Some("exit 0".into());
    }
    key(&mut app, 'c');
    assert!(!text(&render(&mut app, 120, 30)).contains("This pause is normal"));
}
