//! The mouse's timing, from the checks of the mouse build: how long input
//! waited, a held press, a press read late, the swallow window, follow, and
//! the rest of the gestures.

use super::*;

/// Review PROC-B-5, TEST-B-4: an event may have waited in the queue
/// since the last poll that saw it empty — a poll that found nothing,
/// or had to wait for its event; never since one that returned at once.
#[test]
fn the_queue_clock_bounds_how_long_input_waited() {
    let t = Instant::now();
    let mut q = QueueClock::new(t);
    q.polled(t, true, false, t + ms(60));
    assert_eq!(q.late(t + ms(70)), ms(10));
    // Input already queued (the zero poll found it): it may have waited
    // since the last empty poll — a stall included — however long the
    // poll that returned it took (review N2-3: a slow poll proves
    // nothing).
    q.polled(t + ms(500), false, true, t + ms(502));
    assert_eq!(q.late(t + ms(502)), ms(442));
    // Proved empty, then returned by the wait: it came during the wait,
    // and is charged all of it.
    q.polled(t + ms(600), true, true, t + ms(630));
    assert_eq!(q.late(t + ms(631)), ms(31));
}

// ----- the check of the fix pass (§R7) -----------------------------------

/// Mutation-checked rule, checks N-C1-1 / N-C2-1 / N-C3-1 (found by all
/// three): a press held while a key opens something is dropped — its
/// release never answers a dialog it was not pressed in, nor a screen
/// it was not pressed on.
#[test]
fn a_held_press_never_answers_what_a_key_opened() {
    // (a) [Cancel x] held in the panes; `q` opens the quit dialog; it
    // arms; the release.
    let mut app = app("mheld");
    running(&mut app);
    let t = Instant::now();
    render(&mut app, 120, 30);
    let cancel = spot(&app, &Hit::Activity("x"));
    event(&mut app, LEFT, cancel, t);
    app.now = t + ms(10);
    app.on_event(
        TermEvent::Key(KeyEvent::from(KeyCode::Char('q'))),
        t + ms(10),
        Duration::ZERO,
    );
    let when = ready(&mut app, 120, 30, t + ms(10));
    assert_eq!(event(&mut app, UP, cancel, when), Command::None);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit));
    // (b) An accepted press on "Quit, let it finish"; Esc, x: the cancel
    // dialog, unarmed, where the button was; the release.
    let quit = spot(&app, &Hit::Button(1));
    assert_eq!(event(&mut app, LEFT, quit, when + ms(100)), Command::None);
    crate::app::tests::code(&mut app, KeyCode::Esc);
    key(&mut app, 'x');
    render(&mut app, 120, 30);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
    assert_eq!(event(&mut app, UP, quit, when + ms(200)), Command::None);
    assert!(matches!(app.mode, Mode::Dialog(_)));
    // (c) A ready Scan dialog: Run pressed; Esc; the same dialog again,
    // at the same place; the release.
    let mut app = crate::app::tests::app("mheld2");
    let t = Instant::now();
    let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.now = t;
    app.ask(scan.clone());
    let when = ready(&mut app, 120, 30, t);
    let run = spot(&app, &Hit::Button(1));
    event(&mut app, LEFT, run, when);
    crate::app::tests::code(&mut app, KeyCode::Esc);
    app.now = when + ms(50);
    app.ask(scan);
    render(&mut app, 120, 30);
    assert_eq!(event(&mut app, UP, run, when + ms(100)), Command::None);
    // A paste drops it too.
    let when = ready(&mut app, 120, 30, when + ms(50));
    event(&mut app, LEFT, run, when);
    app.on_event(TermEvent::Paste("x".into()), when, Duration::ZERO);
    assert_eq!(event(&mut app, UP, run, when + ms(50)), Command::None);
}

/// Check N-C2-2: every window allows for how long a press may have
/// waited in the queue — a press read late may have come within the
/// settle time (refused) or right after the gesture (swallowed).
#[test]
fn a_press_read_late_is_judged_by_when_it_may_have_come() {
    let mut app = app("mlate");
    let t = Instant::now();
    let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.now = t;
    app.ask(scan);
    let _ = ready(&mut app, 120, 30, t);
    let run = spot(&app, &Hit::Button(1));
    let read = t + CLICK_SETTLE + ms(100);
    app.on_event(TermEvent::Mouse(mouse(LEFT, run)), read, ms(610));
    assert_eq!(
        app.on_event(TermEvent::Mouse(mouse(UP, run)), read + ms(5), ms(610)),
        Command::None
    );
    // A triple click whose third press was read late: still swallowed.
    let mut app = crate::app::tests::app("mlate2");
    render(&mut app, 120, 30);
    let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
    let t = Instant::now();
    click(&mut app, unit, t);
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(150));
    assert!(matches!(app.mode, Mode::Menu(_)));
    render(&mut app, 120, 30);
    app.on_event(TermEvent::Mouse(mouse(LEFT, unit)), t + ms(700), ms(420));
    app.on_event(TermEvent::Mouse(mouse(UP, unit)), t + ms(705), ms(420));
    assert!(
        matches!(app.mode, Mode::Menu(_)),
        "swallowed, the menu open"
    );
}

/// Checks N-C1-3 / N-C3-2: the swallow window runs from the gesture —
/// steady clicks on the dialog it opened are not all eaten; and keys
/// that open nothing count every click.
#[test]
fn a_swallow_never_eats_steady_clicks() {
    let mut app = app("mchain");
    let t = Instant::now();
    app.select(Selection::Project);
    app.open_menu();
    render(&mut app, 120, 30);
    let Mode::Menu(m) = &app.mode else { panic!() };
    let detect = m
        .items
        .iter()
        .position(|i| i.label.starts_with("Find risky patterns"))
        .unwrap();
    click_on(&mut app, &Hit::MenuItem(detect), t);
    render(&mut app, 120, 30);
    app.arm(t + ms(30), false);
    app.arm(t + ms(340), false);
    render(&mut app, 120, 30);
    let cancel = spot(&app, &Hit::Button(0));
    // 370: swallowed; 720: refused, it says so; 1070: settled — closed.
    click(&mut app, cancel, t + ms(370));
    assert!(matches!(&app.mode, Mode::Dialog(c) if !c.dialog.click_refused));
    click(&mut app, cancel, t + ms(720));
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.click_refused));
    render(&mut app, 120, 30);
    assert!(text(&render(&mut app, 120, 30)).contains("Too soon — click again"));
    click(&mut app, cancel, t + ms(1070));
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    // Tab, clicked twice quickly: two Tabs.
    render(&mut app, 120, 30);
    let tab = spot(&app, &Hit::Hint("Tab"));
    let focus = app.focus;
    click(&mut app, tab, t + ms(3000));
    render(&mut app, 120, 30);
    click(&mut app, tab, t + ms(3150));
    assert_eq!(app.focus, focus, "two Tabs");
}

/// Check N-C3-3: the tree follows its selection again after a key in
/// the panes that leaves the focus in it (Tab into it), never after a
/// key in or out of an overlay; the same for a list's chosen link.
#[test]
fn follow_comes_back_only_with_a_key_in_the_panes() {
    let mut app = app_of("targets/zopfli", "mfollow");
    app.expansion.set(&Selection::Dir("src".into()), true);
    app.rebuild_rows();
    let t = Instant::now();
    render(&mut app, 120, 16);
    let files = spot(&app, &Hit::Pane(Focus::Files));
    for _ in 0..3 {
        event(&mut app, MouseEventKind::ScrollDown, files, t);
    }
    render(&mut app, 120, 16);
    let wheeled = app.tree_offset;
    assert!(wheeled > 0);
    // Help, opened and closed with the focus in the tree: still wheeled.
    key(&mut app, '?');
    crate::app::tests::code(&mut app, KeyCode::Esc);
    render(&mut app, 120, 16);
    assert_eq!(app.tree_offset, wheeled);
    // Tab to the View and back into the tree: it shows the selection.
    crate::app::tests::code(&mut app, KeyCode::Tab);
    render(&mut app, 120, 16);
    assert_eq!(app.tree_offset, wheeled, "a key in the View");
    crate::app::tests::code(&mut app, KeyCode::Tab);
    render(&mut app, 120, 16);
    assert_eq!(app.tree_offset, 0, "Tab into the tree follows");
    // A list: wheeled; Help in and out; still where wheeled; a key in the
    // View follows its link again.
    app.select(Selection::Dir("src/zopfli".into()));
    render(&mut app, 120, 16);
    click_on(&mut app, &Hit::Link(0), t + ms(1000));
    render(&mut app, 120, 16);
    let view = spot(&app, &Hit::Pane(Focus::View));
    event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
    event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
    key(&mut app, '?');
    crate::app::tests::code(&mut app, KeyCode::Esc);
    render(&mut app, 120, 16);
    assert_eq!(app.scroll, 6);
    crate::app::tests::code(&mut app, KeyCode::Home);
    render(&mut app, 120, 16);
    // The first link is the list's fourth row (under the one-row Next
    // line, a blank row and the roll-up).
    assert_eq!(app.scroll, 3, "a key in the View follows the link");
}

/// Checks N-C1-5 / N-C2-4 / N-C3-4, N-C2-3 / N-C3-6: a double click on
/// ▸ opens it once; a click that slipped two cells along a key presses
/// it and says nothing about selecting text.
#[test]
fn a_double_click_on_a_marker_and_a_slipped_click() {
    let mut app = app("mmarker");
    let t = Instant::now();
    render(&mut app, 120, 30);
    let unit = Selection::Unit("u-lib".into());
    let fold = spot(&app, &Hit::Fold(unit.clone()));
    click(&mut app, fold, t);
    render(&mut app, 120, 30);
    click(&mut app, fold, t + ms(150));
    assert!(app.expansion.is_open(&unit), "opened once");
    // A slipped click on Tab, read now (a key clears older notices).
    let mut app = crate::app::tests::app("mslip");
    render(&mut app, 120, 30);
    let (r, _) = app
        .hits
        .iter()
        .find(|(_, h)| *h == Hit::Hint("Tab"))
        .cloned()
        .unwrap();
    let focus = app.focus;
    let now = Instant::now();
    event(&mut app, LEFT, (r.x + 1, r.y), now);
    event(&mut app, UP, (r.x + r.width - 1, r.y), now);
    assert_ne!(app.focus, focus, "pressed");
    assert!(app.notice.as_ref().is_none_or(|n| n.text != DRAG_HINT));
}

/// Check N-C3-5: the mouse is in use while a press is down and for a
/// moment after any mouse event — the loop reads its last reports away
/// then, and only then (a key-driven quit or edit drains nothing).
#[test]
fn the_mouse_is_busy_only_around_its_events() {
    let mut app = app("mbusy");
    let t = Instant::now();
    render(&mut app, 120, 30);
    assert!(!app.mouse_busy(t));
    event(&mut app, LEFT, (40, 5), t);
    assert!(app.mouse_busy(t + ms(5000)), "a press is down");
    event(&mut app, UP, (40, 5), t + ms(10));
    assert!(app.mouse_busy(t + ms(400)));
    assert!(!app.mouse_busy(t + ms(600)));
    // After the loop stopped reading with the mouse on (a stopped
    // command's wait), reports may still come (review N2-1).
    app.mouse_may_report(t + ms(5000));
    assert!(app.mouse_busy(t + ms(5400)));
    app.mouse = false;
    assert!(!app.mouse_busy(t + ms(20)));
}

/// Check N-C2-5: a menu's footer never moves its items, even on a frame
/// with no room for it below (it is cut).
#[test]
fn a_menu_footer_is_cut_before_its_items_move() {
    let mut app = app("mfooter2");
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    for h in [10, 11, 14] {
        app.mode = Mode::Normal;
        app.open_menu();
        render(&mut app, 50, h);
        let items = |app: &App| -> Vec<(Rect, Hit)> {
            app.hits
                .iter()
                .filter(|(_, h)| matches!(h, Hit::MenuItem(_)))
                .cloned()
                .collect()
        };
        let before = items(&app);
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        m.focus = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
        crate::app::tests::code(&mut app, KeyCode::Enter);
        render(&mut app, 50, h);
        assert_eq!(items(&app), before, "at 50x{h}");
    }
}

/// Checks' test gaps: a menu item acts on its release (a press alone, or
/// dragged off, chooses nothing); the activity row is outside the checks
/// and the diff; `]f`, `g`, `t` and the wheel over the panes above the
/// details do what they say; a click in a dialog on `↑↓` says what
/// moves there.
#[test]
fn the_rest_of_the_gestures() {
    let mut app = app("mrest");
    let t = Instant::now();
    app.select(Selection::Unit("u-lib".into()));
    app.open_menu();
    render(&mut app, 120, 30);
    let item = spot(&app, &Hit::MenuItem(0));
    event(&mut app, LEFT, item, t);
    assert!(matches!(app.mode, Mode::Menu(_)), "a press alone");
    event(&mut app, UP, (item.0, item.1 + 3), t + ms(50));
    assert!(matches!(app.mode, Mode::Menu(_)), "dragged off");
    // The activity row under the checks: outside them.
    app.mode = Mode::Verdict {
        selected: 0,
        scroll: 0,
        follow: false,
    };
    running(&mut app);
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Activity("c"), t + ms(1000));
    assert!(matches!(app.mode, Mode::Normal), "closed, no details");
    // `]f` goes to the next pair; `g` re-reads; `[Try again t]` offers
    // the command again.
    app.running = false;
    app.focus = Focus::View;
    app.code_open = true;
    render(&mut app, 120, 30);
    app.layout.pair_rows = vec![0, 7];
    click_on(&mut app, &Hit::Hint("]f"), t + ms(2000));
    assert_eq!(app.scroll, 7);
    render(&mut app, 160, 30);
    assert_eq!(
        click_on(&mut app, &Hit::Hint("g"), t + ms(3000)),
        Command::Reload
    );
    app.try_again = app.run.as_ref().map(|r| r.pending.clone());
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Activity("t"), t + ms(4000));
    assert!(matches!(&app.mode, Mode::Dialog(c) if matches!(c.purpose, Purpose::Act(_))));
    // In the dialog, `↑↓`: the wheel or the keys, no rows.
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("↑↓"), t + ms(5000));
    assert!(app
        .notice
        .as_ref()
        .is_some_and(|n| n.text == "turn the wheel to scroll; ↑↓ are keys"));
    // The wheel over the panes above the details scrolls the pane.
    let mut app = app_of("targets/zopfli", "mrest2");
    app.expansion.set(&Selection::Dir("src".into()), true);
    app.rebuild_rows();
    key(&mut app, 'c');
    render(&mut app, 120, 30);
    let details = match app.mode {
        Mode::Details { scroll } => scroll,
        _ => panic!(),
    };
    // A tree row above the details.
    let files = (5, 2);
    event(&mut app, MouseEventKind::ScrollDown, files, t);
    assert_eq!(app.tree_offset, 3, "the tree scrolled");
    assert!(matches!(app.mode, Mode::Details { scroll } if scroll == details));
}

// ----- the check of the second fix pass (§R8) ----------------------------

/// Check N2-9 / p8: the key alone drops a held press — a click on the
/// dialog's `Enter press` held while `→` moves the focus to Run never
/// runs it (the same screen and dialog: only the key guards this).
/// And N2-4: that hint presses the focused button as a click on it
/// would — never within the settle time.
#[test]
fn the_dialogs_enter_hint_is_a_click_on_the_focused_button() {
    let mut app = app("menterhint");
    let t = Instant::now();
    let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.now = t;
    app.ask(scan.clone());
    let when = ready(&mut app, 120, 30, t);
    let enter = spot(&app, &Hit::Hint("Enter"));
    event(&mut app, LEFT, enter, when);
    crate::app::tests::code(&mut app, KeyCode::Right);
    render(&mut app, 120, 30);
    assert_eq!(event(&mut app, UP, enter, when + ms(50)), Command::None);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.focus == 1));
    // Focus on Run by a key, then a click on `Enter press` within the
    // settle time of a fresh dialog: refused.
    let mut app = crate::app::tests::app("menterhint2");
    let t = Instant::now();
    app.now = t;
    app.ask(scan.clone());
    render(&mut app, 120, 30);
    app.arm(t + ms(10), false);
    app.arm(t + ms(320), false);
    render(&mut app, 120, 30);
    app.now = t + ms(350);
    app.on_key(KeyEvent::from(KeyCode::Right), t + ms(350));
    render(&mut app, 120, 30);
    let enter = spot(&app, &Hit::Hint("Enter"));
    assert_eq!(click(&mut app, enter, t + ms(420)), Command::None);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.click_refused));
    assert_eq!(
        click(&mut app, enter, t + CLICK_SETTLE + ms(100)),
        Command::Spawn(scan)
    );
}

/// Check N2-7: keys the details pass to the panes — Tab back into the
/// tree, which moves no selection — bring a wheeled tree back to it.
#[test]
fn a_key_through_the_details_follows_the_tree() {
    let mut app = app_of("targets/zopfli", "mfollow2");
    // The source folder open: a tree taller than the pane.
    app.expansion.set(&Selection::Dir("src".into()), true);
    app.rebuild_rows();
    let t = Instant::now();
    app.focus = Focus::View;
    key(&mut app, 'c');
    render(&mut app, 120, 30);
    for _ in 0..4 {
        event(&mut app, MouseEventKind::ScrollDown, (5, 2), t);
    }
    render(&mut app, 120, 30);
    assert!(app.tree_offset > 0);
    crate::app::tests::code(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Files);
    render(&mut app, 120, 30);
    let cursor = app.cursor().unwrap();
    assert!(
        cursor >= app.tree_offset && cursor < app.tree_offset + app.layout.tree_page,
        "the selection is in view"
    );
    assert!(matches!(app.mode, Mode::Details { .. }));
}

/// Checks N2-8b, N2-9: "· or click" only with the mouse on and once a
/// click would answer; "Too soon — click again" in the waiting colour.
#[test]
fn the_ready_line_invites_a_click_only_when_one_answers() {
    let mut app = app("mready");
    let t = Instant::now();
    let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.ask(scan);
    // The dialog's state line, and the colour of its first letter.
    let state = |app: &mut App| -> (String, Color) {
        let buffer = render(app, 120, 30);
        for y in 0..30u16 {
            let row: Vec<String> = (0..120u16)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect();
            let line = row.concat();
            for word in ["ready:", "Too soon —"] {
                if let Some(byte) = line.find(word) {
                    let x = line[..byte].chars().count() as u16;
                    return (line.trim().to_string(), buffer[(x, y)].fg);
                }
            }
        }
        panic!("no state line")
    };
    render(&mut app, 120, 30);
    app.arm(t, false);
    app.arm(t + ms(400), false);
    // Not settled yet, however slowly this test runs: on a loaded
    // machine the renders above alone could outlast the settle time,
    // and the line would already invite a click.
    if let Mode::Dialog(c) = &mut app.mode {
        c.dialog.opened = Instant::now() + CLICK_SETTLE * 60;
    }
    let (line, fg) = state(&mut app);
    assert!(
        line.contains("ready") && !line.contains("or click"),
        "{line}"
    );
    assert_eq!(Some(fg), good().fg);
    if let Mode::Dialog(c) = &mut app.mode {
        c.dialog.opened = Instant::now().checked_sub(CLICK_SETTLE * 2).unwrap();
    }
    let (line, _) = state(&mut app);
    assert!(line.contains("· or click"), "{line}");
    app.mouse = false;
    let (line, _) = state(&mut app);
    assert!(!line.contains("or click"), "the mouse off: {line}");
    app.mouse = true;
    if let Mode::Dialog(c) = &mut app.mode {
        c.dialog.click_refused = true;
    }
    let (line, fg) = state(&mut app);
    assert!(line.contains("Too soon — click again"), "{line}");
    assert_eq!(Some(fg), attention().fg);
    // Under the chat's dialog rules a click is invited too (review
    // USE-8).
    if let Mode::Dialog(c) = &mut app.mode {
        c.dialog.click_refused = false;
        c.dialog.chat_rules = true;
    }
    let (line, _) = state(&mut app);
    assert!(line.contains("· or click"), "chat rules: {line}");
}
