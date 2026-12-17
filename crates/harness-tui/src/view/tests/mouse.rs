//! The mouse (§7): where every click lands, double and triple clicks, a click
//! that never runs an unarmed dialog, the wheel, the hint bar's and the
//! activity row's buttons, a drag, and Help's Mouse on/off.

use super::*;

/// The hit-record API (Build B's mouse): each drawn tree row, the panes,
/// the dialog and its buttons are recorded at the cells they occupy.
#[test]
fn clickable_regions_are_recorded() {
    let mut app = app("ghits");
    render(&mut app, 120, 30);
    let row = app
        .hits
        .iter()
        .find(|(_, h)| *h == Hit::Row(Selection::Unit("u-lib".into())))
        .map(|(r, _)| *r)
        .expect("the piece row");
    let buffer = render(&mut app, 120, 30);
    let line: String = (row.x..row.x + row.width)
        .map(|x| buffer[(x, row.y)].symbol())
        .collect();
    assert!(line.contains("u-lib"), "{line}");
    assert!(app.hits.iter().any(|(_, h)| *h == Hit::Pane(Focus::View)));
    assert!(app.hits.iter().any(|(_, h)| *h == Hit::Hint("q")));
    app.running = true;
    key(&mut app, 'q');
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit));
    let buffer = render(&mut app, 120, 30);
    let (b, _) = app
        .hits
        .iter()
        .find(|(_, h)| *h == Hit::Button(2))
        .expect("the third button");
    let label: String = (b.x..b.x + b.width)
        .map(|x| buffer[(x, b.y)].symbol())
        .collect();
    assert_eq!(label, "[ Stop it and quit  x ]");
    arm(&mut app);
    assert_eq!(key(&mut app, 'x'), Command::CancelAndQuit);
}

/// The text the buffer shows inside `r`.
fn under(buffer: &Buffer, r: Rect) -> String {
    (r.y..r.y + r.height)
        .flat_map(|y| (r.x..r.x + r.width).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect()
}

/// Review TEST-B-1: every clickable region is where its thing is drawn —
/// on a scrolled tree, a scrolled list, the activity row while a command
/// runs, Help, a menu and a dialog — never a region the frame moved.
#[test]
fn every_hit_is_where_it_is_drawn() {
    let check = |app: &App, buffer: &Buffer| {
        let mut seen = 0;
        for (i, (r, h)) in app.hits.iter().enumerate() {
            // Only where it is on top: an overlay may cover it.
            let mid = ratatui::layout::Position::new(r.x + r.width / 2, r.y);
            if app.hits[i + 1..]
                .iter()
                .any(|(o, oh)| o.contains(mid) && !matches!(oh, Hit::Fold(_)))
            {
                continue;
            }
            let text = under(buffer, *r);
            let want: Option<String> = match h {
                Hit::Row(sel) => Some(node_name(app, sel).chars().take(4).collect()),
                Hit::Code => Some("C source".into()),
                Hit::Fold(_) => Some(
                    if text.starts_with('▾') {
                        "▾"
                    } else {
                        "▸"
                    }
                    .into(),
                ),
                Hit::Link(i) => app.links.get(*i).map(|sel| {
                    let name = node_name(app, sel);
                    name.rsplit('/')
                        .next()
                        .unwrap_or(&name)
                        .chars()
                        .take(4)
                        .collect()
                }),
                Hit::Activity(k) | Hit::Hint(k) if *k != "m" || text.contains('m') => {
                    Some((*k).into())
                }
                Hit::Hint("m") => Some("Mouse".into()),
                Hit::MenuItem(i) => match &app.mode {
                    Mode::Menu(m) => Some(m.items[*i].label.chars().take(8).collect()),
                    _ => None,
                },
                Hit::Button(i) => match &app.mode {
                    Mode::Dialog(c) => Some(format!(
                        "[ {}  {} ]",
                        c.dialog.buttons[*i].label, c.dialog.buttons[*i].key
                    )),
                    _ => None,
                },
                _ => None,
            };
            if let Some(want) = want {
                assert!(
                    text.contains(&want),
                    "{h:?} at {r:?} shows {text:?}, not {want:?}"
                );
                seen += 1;
            }
        }
        seen
    };
    // A scrolled tree (the source folder open: taller than the pane),
    // and a scrolled list.
    let mut app = app_of("targets/zopfli", "mwhere");
    app.expansion.set(&Selection::Dir("src".into()), true);
    app.rebuild_rows();
    let t = Instant::now();
    render(&mut app, 120, 16);
    let files = spot(&app, &Hit::Pane(Focus::Files));
    event(&mut app, MouseEventKind::ScrollDown, files, t);
    event(&mut app, MouseEventKind::ScrollDown, files, t);
    let buffer = render(&mut app, 120, 16);
    assert!(app.tree_offset > 0);
    assert!(check(&app, &buffer) > 5);
    app.select(Selection::Dir("src/zopfli".into()));
    render(&mut app, 120, 16);
    let view = spot(&app, &Hit::Pane(Focus::View));
    event(&mut app, MouseEventKind::ScrollDown, view, t);
    let buffer = render(&mut app, 120, 16);
    assert!(app.scroll > 0);
    assert!(check(&app, &buffer) > 5);
    // A unit's View: its code heading.
    app.select(Selection::Unit("u-cache".into()));
    let buffer = render(&mut app, 120, 40);
    assert!(drawn(&app, &Hit::Code));
    assert!(check(&app, &buffer) > 5);
    // The activity row while running, Help, a menu, a dialog.
    let mut app = crate::app::tests::app("mwhere2");
    running(&mut app);
    let buffer = render(&mut app, 120, 30);
    assert!(drawn(&app, &Hit::Activity("x")) && drawn(&app, &Hit::Activity("c")));
    check(&app, &buffer);
    key(&mut app, '?');
    key(&mut app, 'j'); // past the first page
    let buffer = render(&mut app, 120, 30);
    let (r, _) = app
        .hits
        .iter()
        .rev()
        .find(|(_, h)| *h == Hit::Hint("m"))
        .unwrap();
    assert!(under(&buffer, *r).contains("Mouse: on"), "Help's line");
    check(&app, &buffer);
    app.mode = Mode::Normal;
    app.select(Selection::Unit("u-lib".into()));
    app.open_menu();
    let buffer = render(&mut app, 120, 30);
    assert!(check(&app, &buffer) >= 3);
    app.mode = Mode::Normal;
    key(&mut app, 'q');
    let buffer = render(&mut app, 120, 30);
    assert_eq!(
        app.hits
            .iter()
            .filter(|(_, h)| matches!(h, Hit::Button(_)))
            .count(),
        3
    );
    check(&app, &buffer);
}

/// §7: a left click focuses the pane and selects the row; a click on a
/// View link chooses it; a single click opens nothing.
#[test]
fn a_click_selects_the_row_and_focuses_its_pane() {
    let mut app = app("mclick");
    let t = Instant::now();
    app.focus = Focus::View;
    render(&mut app, 120, 30);
    let unit = Hit::Row(Selection::Unit("u-lib".into()));
    assert_eq!(click_on(&mut app, &unit, t), Command::None);
    assert_eq!(app.selection, Selection::Unit("u-lib".into()));
    assert_eq!(app.focus, Focus::Files);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Pane(Focus::View), t + ms(1000));
    assert_eq!(app.focus, Focus::View);
    assert_eq!(app.selection, Selection::Unit("u-lib".into()));
    // A directory's View lists its files: a click chooses one.
    app.select(Selection::Dir("test_case/src".into()));
    app.focus = Focus::Files;
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Link(0), t + ms(2000));
    assert_eq!(app.focus, Focus::View);
    assert_eq!(app.link, Some(0));
    assert_eq!(
        app.selection,
        Selection::Dir("test_case/src".into()),
        "a link is chosen, not followed"
    );
}

/// Review USE-B-1: a click on a row's ▸/▾ opens or folds it (and
/// selects it) — the mouse reaches every node.
#[test]
fn a_click_on_the_marker_opens_and_folds() {
    let mut app = app("mfold");
    let t = Instant::now();
    render(&mut app, 120, 30);
    let unit = Selection::Unit("u-lib".into());
    let fold = Hit::Fold(unit.clone());
    let rows = app.rows.len();
    assert!(!app.expansion.is_open(&unit));
    click_on(&mut app, &fold, t);
    assert!(app.expansion.is_open(&unit));
    assert_eq!(app.selection, unit);
    assert!(app.rows.len() > rows, "its crate and tries show");
    render(&mut app, 120, 30);
    click_on(&mut app, &fold, t + ms(1000));
    assert!(!app.expansion.is_open(&unit));
    assert_eq!(app.rows.len(), rows);
    // The hint bar's ←→ does the same to the selection.
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("←→"), t + ms(2000));
    assert!(app.expansion.is_open(&unit));
}

/// §7: a double click is `Enter` — two presses on the same row within
/// 400 ms, the first known to have been read on time; never slower,
/// never on two rows, never with a key between them.
#[test]
fn a_double_click_is_enter_on_the_row() {
    let mut app = app("mdouble");
    let t = Instant::now();
    render(&mut app, 120, 30);
    let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
    let units = spot(&app, &Hit::Row(Selection::Units));
    let normal = |app: &App| matches!(app.mode, Mode::Normal);
    // Too slow.
    click(&mut app, unit, t);
    render(&mut app, 120, 30);
    click(&mut app, unit, t + DOUBLE_CLICK + ms(1));
    assert!(normal(&app), "slower than the window");
    // Two rows.
    render(&mut app, 120, 30);
    click(&mut app, units, t + ms(2000));
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(2100));
    assert!(normal(&app), "two rows");
    // The first press may have waited in the queue (a stall): the two
    // may have been far apart.
    render(&mut app, 120, 30);
    app.on_event(
        TermEvent::Mouse(mouse(LEFT, unit)),
        t + ms(3000),
        DOUBLE_CLICK,
    );
    event(&mut app, UP, unit, t + ms(3010));
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(3100));
    assert!(normal(&app), "across a stall");
    // A key between the two presses.
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(4000));
    crate::app::tests::code(&mut app, KeyCode::Right);
    crate::app::tests::code(&mut app, KeyCode::Left);
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(4100));
    assert!(normal(&app), "a key between");
    // A double click on the row: its menu, as Enter.
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(5000));
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(5000) + DOUBLE_CLICK);
    assert!(matches!(app.mode, Mode::Menu(_)), "{:?}", app.mode);
    assert_eq!(app.selection, Selection::Unit("u-lib".into()));
    // A double click on a View link follows it.
    app.mode = Mode::Normal;
    app.select(Selection::Dir("test_case/src".into()));
    render(&mut app, 120, 30);
    let target = app.links[0].clone();
    let link = spot(&app, &Hit::Link(0));
    click(&mut app, link, t + ms(7000));
    render(&mut app, 120, 30);
    click(&mut app, link, t + ms(7100));
    assert_eq!(app.selection, target);
    // Two presses on an empty part of a pane: nothing.
    app.focus = Focus::Files;
    render(&mut app, 120, 30);
    let empty = (5, 20);
    click(&mut app, empty, t + ms(9000));
    render(&mut app, 120, 30);
    click(&mut app, empty, t + ms(9100));
    assert!(normal(&app));
    // A paste between the two presses.
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(11000));
    app.on_event(TermEvent::Paste("p".into()), t + ms(11050), Duration::ZERO);
    render(&mut app, 120, 30);
    click(&mut app, unit, t + ms(11100));
    assert!(normal(&app), "a paste between");
}

/// The real drive (E2E-1): a click, then a quick double click on the
/// same row — a triple click — opened the menu and closed it again. A
/// quick press right after the double click (which opened the menu) is
/// swallowed: a triple click, even a quadruple one, is a double click.
/// The window runs from the double click: a swallowed press never
/// extends it (review N-C1-3).
#[test]
fn a_triple_click_is_a_double_click() {
    let mut app = app("mtriple");
    let t = Instant::now();
    render(&mut app, 120, 30);
    let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
    for i in 0..4 {
        click(&mut app, unit, t + ms(150 * i));
        render(&mut app, 120, 30);
        if i >= 1 {
            assert!(
                matches!(app.mode, Mode::Menu(_)),
                "press {i}: {:?}",
                app.mode
            );
        }
    }
    // The window of the double click (at 150 ms) is over: a click outside
    // the menu closes it.
    click(&mut app, unit, t + ms(150) + DOUBLE_CLICK + ms(1));
    assert!(matches!(app.mode, Mode::Normal));
}

/// Review USE-B-3: a double click that dismisses a menu or Help only
/// dismisses it — the second press never opens the menu under it.
#[test]
fn a_double_click_to_dismiss_only_dismisses() {
    let mut app = app("mdismiss");
    let t = Instant::now();
    // 40 rows: the map with its groups apart stays below the unit's
    // row (as built (e) of §9.8).
    render(&mut app, 120, 40);
    // The unit's row, left of the menu and of Help.
    let unit = (3, spot(&app, &Hit::Row(Selection::Unit("u-lib".into()))).1);
    for open in [
        |a: &mut App| {
            a.open_menu();
        },
        |a: &mut App| {
            key(a, '?');
        },
    ] {
        open(&mut app);
        render(&mut app, 120, 40);
        click(&mut app, unit, t);
        render(&mut app, 120, 40);
        click(&mut app, unit, t + ms(150));
        assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    }
}

/// Mutation-checked rule (§7, §12.1): a click never runs an unarmed
/// dialog. A press on a button before arming, before a frame showed it
/// armed, or within a second of it opening is dropped ("Too soon") and
/// restarts the quiet time; a press dragged off the button does
/// nothing; a ready button answers its release.
#[test]
fn a_click_never_runs_an_unarmed_dialog() {
    let mut app = app("mbutton");
    let t0 = Instant::now();
    let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.now = t0;
    app.ask(scan.clone());
    render(&mut app, 120, 30);
    app.arm(t0, false);
    let (cancel, run) = (spot(&app, &Hit::Button(0)), spot(&app, &Hit::Button(1)));
    for (i, at) in [run, cancel].into_iter().enumerate() {
        let now = t0 + ms(100 * (i as u64 + 1));
        assert_eq!(click(&mut app, at, now), Command::None);
        let Mode::Dialog(c) = &app.mode else {
            panic!("an unarmed click closed the dialog")
        };
        assert!(c.dialog.too_soon && !c.dialog.armed);
        assert_eq!(
            c.dialog.quiet_since,
            now + ms(20),
            "the release restarted it"
        );
    }
    // Armed, but no frame has shown it armed yet.
    app.arm(t0 + ms(600), false);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.armed));
    assert_eq!(click(&mut app, run, t0 + CLICK_SETTLE), Command::None);
    // Shown armed, but within a second of opening.
    render(&mut app, 120, 30);
    assert_eq!(
        click(&mut app, run, t0 + CLICK_SETTLE - ms(30)),
        Command::None
    );
    // A press on Run dragged off: nothing.
    let later = t0 + CLICK_SETTLE + ms(100);
    event(&mut app, LEFT, run, later);
    assert_eq!(
        event(&mut app, UP, (run.0, run.1 - 3), later),
        Command::None
    );
    assert!(matches!(app.mode, Mode::Dialog(_)));
    // Ready: its release runs it.
    assert_eq!(event(&mut app, LEFT, run, later + ms(500)), Command::None);
    assert_eq!(
        event(&mut app, UP, run, later + ms(550)),
        Command::Spawn(scan)
    );
    // The quit dialog: its third button, once ready.
    let mut app = crate::app::tests::app("mquitclick");
    app.running = true;
    let t = Instant::now();
    app.now = t;
    key(&mut app, 'q');
    render(&mut app, 120, 30);
    let stop = spot(&app, &Hit::Button(2));
    assert_eq!(click(&mut app, stop, t), Command::None);
    assert!(matches!(app.mode, Mode::Dialog(_)));
    let when = ready(&mut app, 120, 30, t);
    assert_eq!(click(&mut app, stop, when), Command::CancelAndQuit);
}

/// Review SAFE-B-2: the second press of a slow double click on a menu
/// item never presses the button of the dialog that item opened, even
/// with the dialog armed and drawn under the pointer — until a second
/// after it opened.
#[test]
fn a_slow_double_click_never_presses_the_dialog_it_opened() {
    let mut app = app("mslow");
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
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.title.starts_with("Find risky patterns")));
    render(&mut app, 120, 30);
    app.arm(t + ms(30), false);
    app.arm(t + ms(350), false);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.armed));
    render(&mut app, 120, 30);
    let run = spot(&app, &Hit::Button(1));
    // Two refused clicks close together are no double click that could
    // swallow the next, allowed one (review PROC-B-2).
    for late in [450, 500, 700, 950, 1000] {
        assert_eq!(
            click(&mut app, run, t + ms(late)),
            Command::None,
            "at {late} ms"
        );
        assert!(matches!(app.mode, Mode::Dialog(_)));
    }
    render(&mut app, 120, 30);
    assert!(matches!(
        click(&mut app, run, t + CLICK_SETTLE + ms(100)),
        Command::Spawn(_)
    ));
}

/// Verification NEW-1: the same mechanism stopped a running command — a
/// slow double click on "Cancel the running command" landed on the
/// Cancel dialog's `[Stop it x]`. Every size the verifier swept, and a
/// second press at any time within the settle time.
#[test]
fn a_slow_double_click_on_cancel_never_stops_the_command() {
    let mut app = app("mcancel");
    running(&mut app);
    attempt(&mut app, PROVENANCE);
    let t0 = Instant::now();
    for (i, (w, h)) in [(80, 24), (100, 25), (120, 30), (160, 41)]
        .into_iter()
        .enumerate()
    {
        let t = t0 + Duration::from_secs(10 * i as u64);
        app.mode = Mode::Normal;
        app.open_menu();
        render(&mut app, w, h);
        let Mode::Menu(m) = &app.mode else { panic!() };
        let cancel = m
            .items
            .iter()
            .position(|i| i.label.starts_with("Cancel the running"))
            .unwrap();
        let at = spot(&app, &Hit::MenuItem(cancel));
        click(&mut app, at, t);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
        render(&mut app, w, h);
        app.arm(t + ms(30), false);
        app.arm(t + ms(340), false);
        render(&mut app, w, h);
        let stop = spot(&app, &Hit::Button(1));
        // Within the window of the click that opened it: swallowed; after
        // a pause, refused while it settles.
        for late in [380, 450, 950] {
            for spot in [at, stop] {
                assert_eq!(
                    click(&mut app, spot, t + ms(late)),
                    Command::None,
                    "{w}x{h}"
                );
            }
        }
        assert!(matches!(app.mode, Mode::Dialog(_)), "{w}x{h}");
    }
}

/// Reviews SAFE-B-1, SAFE-B-8: the activity row's buttons answer only in
/// the panes. Under a dialog they do nothing (never its letter: `x` on
/// an armed quit dialog is "Stop it and quit"); under a note they never
/// type; under a menu they are outside it.
#[test]
fn activity_buttons_answer_only_in_the_panes() {
    let mut app = app("mactivity");
    let t = Instant::now();
    running(&mut app);
    app.now = t;
    key(&mut app, 'q');
    let when = ready(&mut app, 120, 30, t);
    assert_eq!(click_on(&mut app, &Hit::Activity("x"), when), Command::None);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit));
    app.mode = Mode::Normal;
    key(&mut app, 'x');
    let when = ready(&mut app, 120, 30, when);
    assert_eq!(click_on(&mut app, &Hit::Activity("x"), when), Command::None);
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
    // A note being typed.
    app.mode = Mode::Note {
        input: "tighten".into(),
        unit: "u-lib".into(),
        attempt: PROVENANCE.into(),
    };
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Activity("c"), when + ms(1000));
    assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "tighten"));
    // A menu: outside it.
    app.mode = Mode::Normal;
    app.open_menu();
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Activity("c"), when + ms(2000));
    assert!(matches!(app.mode, Mode::Normal), "closed, no details");
    // The panes: the button's key.
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Activity("c"), when + ms(3000));
    assert!(matches!(app.mode, Mode::Details { .. }));
}

/// Review §R5, ENG-B-5, TEST-B-5: a button is clickable only where it is
/// drawn whole — the dialog's and the activity row's — and a dialog's
/// only on a frame big enough to show it.
#[test]
fn only_whole_buttons_on_a_usable_dialog_are_clickable() {
    let mut app = app("mclip");
    app.running = true;
    key(&mut app, 'q');
    // The narrowest frame that shows the third button whole.
    let whole = (40..=90)
        .find(|w| {
            render(&mut app, *w, 30);
            drawn(&app, &Hit::Button(2))
        })
        .unwrap();
    let buffer = render(&mut app, whole, 30);
    let (r, _) = app.hits.iter().find(|(_, h)| *h == Hit::Button(2)).unwrap();
    assert_eq!(under(&buffer, *r), "[ Stop it and quit  x ]");
    render(&mut app, whole - 1, 30);
    assert!(!drawn(&app, &Hit::Button(2)), "one column less cuts it");
    assert!(drawn(&app, &Hit::Button(1)));
    // Too small to show it: no button at all, armed or not.
    arm(&mut app);
    render(&mut app, 22, 7);
    assert!(!app.hits.iter().any(|(_, h)| matches!(h, Hit::Button(_))));
    let Mode::Dialog(c) = &mut app.mode else {
        panic!()
    };
    assert!(!c.dialog.usable);
    c.dialog.shown_armed = true;
    assert!(!c
        .dialog
        .press_button(1, Instant::now() + CLICK_SETTLE, Duration::ZERO));
    // The activity row's buttons, cut by a narrow frame.
    let mut app = crate::app::tests::app("mclip2");
    running(&mut app);
    for w in 16..40 {
        let buffer = render(&mut app, w, 12);
        for (r, h) in &app.hits {
            if let Hit::Activity(_) = h {
                assert!(r.x + r.width <= w, "{h:?} past the frame at {w}");
                assert!(under(&buffer, *r).ends_with(']'), "{h:?} cut at {w}");
            }
        }
    }
}

/// §7: a click outside a menu closes it (and does nothing else); inside
/// it, on no item, nothing; on an item, what `Enter` on it does. A click
/// outside a dialog, or on its words, does nothing; inside Help, the
/// checks or the diff, nothing — outside, they close; a note is never
/// closed by a click.
#[test]
fn outside_a_menu_closes_it_outside_a_dialog_nothing() {
    let mut app = app("moutside");
    let t = Instant::now();
    app.select(Selection::Unit("u-lib".into()));
    app.open_menu();
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Dialog, t);
    assert!(matches!(app.mode, Mode::Menu(_)), "inside the menu");
    click(&mut app, (0, 29), t + ms(500));
    assert!(matches!(app.mode, Mode::Menu(_)), "the hint bar's ↑↓");
    click(&mut app, (0, 0), t + ms(1000));
    assert!(matches!(app.mode, Mode::Normal));
    assert_eq!(app.selection, Selection::Unit("u-lib".into()));
    // An item: as Enter on it (a greyed one says why, and stays).
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    app.select(Selection::Project);
    app.open_menu();
    render(&mut app, 120, 30);
    let Mode::Menu(m) = &app.mode else { panic!() };
    let greyed = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
    let scan = m
        .items
        .iter()
        .position(|i| i.label == "Scan the project")
        .unwrap();
    click_on(&mut app, &Hit::MenuItem(greyed), t + ms(2000));
    assert!(matches!(&app.mode, Mode::Menu(m) if m.focus == greyed && m.footer.is_some()));
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::MenuItem(scan), t + ms(3000));
    assert!(
        matches!(&app.mode, Mode::Dialog(c) if c.title == "Scan the project?"),
        "{:?}",
        app.mode
    );
    render(&mut app, 120, 30);
    for at in [(0, 0), (119, 28), spot(&app, &Hit::Dialog)] {
        assert_eq!(click(&mut app, at, t + ms(4000)), Command::None);
        assert!(
            matches!(app.mode, Mode::Dialog(_)),
            "a click at {at:?} closed it"
        );
    }
    // Help: inside nothing, outside closes.
    app.mode = Mode::Help { scroll: 0 };
    render(&mut app, 120, 30);
    click(&mut app, (60, 15), t + ms(5000));
    assert!(matches!(app.mode, Mode::Help { .. }), "inside Help");
    click(&mut app, (0, 0), t + ms(6000));
    assert!(matches!(app.mode, Mode::Normal));
    // A note: never closed by a click.
    app.mode = Mode::Note {
        input: "keep".into(),
        unit: "u-lib".into(),
        attempt: PROVENANCE.into(),
    };
    render(&mut app, 120, 30);
    for at in [(0, 0), (60, 15)] {
        click(&mut app, at, t + ms(7000));
        assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "keep"));
    }
}

/// Review USE-B-7: a greyed item's "Why not" grows the menu downward —
/// the items stay under the pointer.
#[test]
fn a_menu_footer_never_moves_its_items() {
    let mut app = app("mfooter");
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    app.open_menu();
    render(&mut app, 100, 24);
    let items = |app: &App| -> Vec<(Rect, Hit)> {
        app.hits
            .iter()
            .filter(|(_, h)| matches!(h, Hit::MenuItem(_)))
            .cloned()
            .collect()
    };
    let before = items(&app);
    let Mode::Menu(m) = &app.mode else { panic!() };
    let greyed = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
    click_on(&mut app, &Hit::MenuItem(greyed), Instant::now());
    render(&mut app, 100, 24);
    assert!(matches!(&app.mode, Mode::Menu(m) if m.footer.is_some()));
    assert_eq!(items(&app), before);
}

/// §7: the wheel scrolls an open menu (clamped: it never wraps) or
/// dialog (restarting its quiet time), else the pane under the pointer
/// — the tree and a list without moving what is chosen, until the next
/// key there; sideways over the View's code; one check a notch.
#[test]
fn the_wheel_scrolls_menus_dialogs_and_the_pane_under_it() {
    let mut app = app_of("targets/zopfli", "mwheel");
    app.expansion.set(&Selection::Dir("src".into()), true);
    app.rebuild_rows();
    let t = Instant::now();
    render(&mut app, 120, 16);
    let files = spot(&app, &Hit::Pane(Focus::Files));
    let before = app.selection.clone();
    assert!(
        app.rows.len() > app.layout.tree_page,
        "the tree must scroll"
    );
    event(&mut app, MouseEventKind::ScrollDown, files, t);
    assert_eq!(app.tree_offset, 3);
    assert_eq!(app.selection, before, "the wheel never selects");
    render(&mut app, 120, 16);
    assert_eq!(app.tree_offset, 3, "not snapped back to the selection");
    event(&mut app, MouseEventKind::ScrollUp, files, t);
    event(&mut app, MouseEventKind::ScrollUp, files, t);
    assert_eq!(app.tree_offset, 0, "clamped");
    event(&mut app, MouseEventKind::ScrollDown, files, t);
    // A key in the View, or the wheel in an overlay — with the focus in
    // the tree too — leaves it (review USE-B-13, ENG-B-4); a key in the
    // tree follows the selection.
    app.focus = Focus::View;
    crate::app::tests::code(&mut app, KeyCode::Down);
    key(&mut app, 'c');
    app.focus = Focus::Files;
    render(&mut app, 120, 16);
    let details = spot(&app, &Hit::Overlay);
    event(&mut app, MouseEventKind::ScrollDown, details, t);
    assert!(matches!(app.mode, Mode::Details { .. }));
    app.mode = Mode::Normal;
    render(&mut app, 120, 16);
    assert_eq!(app.tree_offset, 3, "still where the wheel left it");
    app.focus = Focus::Files;
    crate::app::tests::code(&mut app, KeyCode::Home);
    render(&mut app, 120, 16);
    assert_eq!(
        app.tree_offset, 0,
        "a key in the tree follows the selection again"
    );
    // A list: the chosen link stays chosen, and stays where wheeled.
    app.select(Selection::Dir("src/zopfli".into()));
    render(&mut app, 120, 16);
    click_on(&mut app, &Hit::Link(0), t + ms(1000));
    render(&mut app, 120, 16);
    let view = spot(&app, &Hit::Pane(Focus::View));
    event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
    event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
    render(&mut app, 120, 16);
    assert_eq!(app.link, Some(0), "still chosen");
    assert_eq!(app.scroll, 6, "not snapped back to the link");
    // A unit's View: its rows, and sideways, the focus kept.
    app.select(Selection::Unit(app.snapshot.units[0].unit.id.clone()));
    app.focus = Focus::Files;
    render(&mut app, 120, 16);
    let view = spot(&app, &Hit::Pane(Focus::View));
    event(&mut app, MouseEventKind::ScrollDown, view, t);
    assert_eq!(app.scroll, 3.min(app.layout.total_rows.saturating_sub(1)));
    assert!(app.code_cols > 16, "code wider than a notch");
    event(&mut app, MouseEventKind::ScrollRight, view, t);
    assert_eq!(app.hscroll, 8);
    event(&mut app, MouseEventKind::ScrollLeft, files, t);
    assert_eq!(app.hscroll, 8, "not over the View");
    assert_eq!(app.focus, Focus::Files);
    // A menu: one item a notch, never wrapping.
    app.open_menu();
    render(&mut app, 120, 16);
    let n = match &app.mode {
        Mode::Menu(m) => m.items.len(),
        _ => panic!(),
    };
    for _ in 0..n + 2 {
        event(&mut app, MouseEventKind::ScrollDown, files, t);
    }
    assert!(matches!(&app.mode, Mode::Menu(m) if m.focus == n - 1));
    event(&mut app, MouseEventKind::ScrollUp, (0, 0), t);
    assert!(matches!(&app.mode, Mode::Menu(m) if m.focus == n - 2));
    // The checks: one a notch.
    app.mode = Mode::Verdict {
        selected: 0,
        scroll: 0,
        follow: false,
    };
    event(&mut app, MouseEventKind::ScrollDown, (0, 0), t);
    assert!(matches!(app.mode, Mode::Verdict { selected: 1, .. }));
    // A dialog: it scrolls wherever the pointer is, and the wheel is
    // input — the quiet time restarts.
    app.mode = Mode::Normal;
    let p = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.ask(p);
    render(&mut app, 120, 16);
    event(&mut app, MouseEventKind::ScrollDown, (0, 0), t + ms(500));
    let Mode::Dialog(c) = &app.mode else { panic!() };
    assert_eq!(c.dialog.scroll, 3);
    assert_eq!(c.dialog.quiet_since, t + ms(500));
    assert!(!c.dialog.armed);
    // A note: the wheel does nothing.
    app.mode = Mode::Note {
        input: "n".into(),
        unit: "u".into(),
        attempt: "a".into(),
    };
    event(&mut app, MouseEventKind::ScrollDown, (0, 0), t);
    assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "n"));
}

/// Review TEST-B-3: every mouse event restarts an open dialog's quiet
/// time through the loop's step — a release, a click outside, the
/// sideways wheel, a right click.
#[test]
fn every_mouse_event_restarts_the_quiet_time() {
    let mut app = app("mquiet");
    let t = Instant::now();
    let p = app.act_argv(Act::Scan, None, None, None).unwrap();
    app.ask(p);
    render(&mut app, 120, 30);
    for (i, kind) in [
        UP,
        LEFT,
        MouseEventKind::ScrollLeft,
        MouseEventKind::Down(MouseButton::Right),
    ]
    .into_iter()
    .enumerate()
    {
        let now = t + ms(100 * (i as u64 + 1));
        app.on_event(TermEvent::Mouse(mouse(kind, (0, 0))), now, Duration::ZERO);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert_eq!(c.dialog.quiet_since, now, "{kind:?}");
    }
}

/// §7: hint-bar entries and the activity buttons do what their key does
/// — Quit is asked first, running or not (review SAFE-B-4) — and a
/// double click on one presses it once.
#[test]
fn hints_and_buttons_press_their_keys() {
    let mut app = app("mhints");
    let t = Instant::now();
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("?"), t);
    assert!(matches!(app.mode, Mode::Help { .. }));
    // A quick press anywhere right after the click that opened it is
    // part of that gesture — not a click outside Help.
    render(&mut app, 120, 30);
    click(&mut app, (0, 0), t + ms(150));
    assert!(matches!(app.mode, Mode::Help { .. }), "swallowed");
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("any other key"), t + ms(1000));
    assert!(matches!(app.mode, Mode::Normal), "Help closed");
    // Nothing running: Quit asks, and its Quit quits once ready.
    render(&mut app, 120, 30);
    app.now = t + ms(2000);
    assert_eq!(
        click_on(&mut app, &Hit::Hint("q"), t + ms(2000)),
        Command::None
    );
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.kind == Kind::QuitIdle));
    let when = ready(&mut app, 120, 30, t + ms(2020));
    assert_eq!(click_on(&mut app, &Hit::Button(1), when), Command::Quit);
    // Running: the quit dialog.
    app.mode = Mode::Normal;
    running(&mut app);
    render(&mut app, 120, 30);
    assert_eq!(
        click_on(&mut app, &Hit::Hint("q"), when + ms(1000)),
        Command::None
    );
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.kind == Kind::Quit));
    app.mode = Mode::Normal;
    render(&mut app, 120, 30);
    // `[Details c]`, double-clicked: open (a second `c` would close it).
    let details = spot(&app, &Hit::Activity("c"));
    // A triple click too (verification: a third press pressed it again).
    for i in 0..3 {
        click(&mut app, details, when + ms(3000 + 100 * i));
        render(&mut app, 120, 30);
        assert!(
            matches!(app.mode, Mode::Details { .. }),
            "{i}: {:?}",
            app.mode
        );
    }
    // `c/Esc close` closes them.
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("c/Esc"), when + ms(4000));
    assert!(matches!(app.mode, Mode::Normal));
    // `Enter actions`, double-clicked: the menu opens, and stays (the
    // second press never lands on its `Esc close`; review TEST-B-2).
    app.running = false;
    render(&mut app, 120, 30);
    let enter = spot(&app, &Hit::Hint("Enter"));
    click(&mut app, enter, when + ms(5000));
    render(&mut app, 120, 30);
    click(&mut app, enter, when + ms(5100));
    assert!(matches!(app.mode, Mode::Menu(_)), "{:?}", app.mode);
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("Esc"), when + ms(6000));
    assert!(matches!(app.mode, Mode::Normal));
    // Tab; ]f; ↑↓ says what moves.
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("Tab"), when + ms(7000));
    assert_eq!(app.focus, Focus::View);
    render(&mut app, 120, 30);
    click_on(&mut app, &Hit::Hint("↑↓"), when + ms(8000));
    assert!(app
        .notice
        .as_ref()
        .is_some_and(|n| n.text.contains("wheel")));
    app.select(Selection::Unit("u-lib".into()));
    app.focus = Focus::View;
    // Its code open below its summary.
    app.code_open = true;
    render(&mut app, 120, 12);
    let rows = app.layout.pair_rows.clone();
    click_on(&mut app, &Hit::Hint("]f"), when + ms(9000));
    assert_eq!(
        Some(app.scroll),
        rows.iter().copied().find(|r| *r > 0).or(Some(0))
    );
    // The checks' PgDn.
    app.mode = Mode::Verdict {
        selected: 0,
        scroll: 0,
        follow: false,
    };
    render(&mut app, 120, 12);
    click_on(&mut app, &Hit::Hint("PgDn"), when + ms(10000));
    assert!(matches!(app.mode, Mode::Verdict { scroll, .. } if scroll > 0));
}

/// §7, reviews USE-B-10, SAFE-B-5, SAFE-B-6: a drag — a press and a
/// release outside what it pressed — says how to select text, unless
/// the press itself said something; a key pressed and dragged off does
/// nothing; Ctrl or Alt clicks are never an answer; mouse events outside
/// the frame are ignored.
#[test]
fn a_drag_says_how_to_select_text_and_presses_nothing() {
    let mut app = app("mdrag");
    let t = Instant::now();
    render(&mut app, 120, 30);
    let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
    let said = |app: &App| app.notice.as_ref().map(|n| n.text.clone());
    click(&mut app, unit, t);
    assert_ne!(said(&app).as_deref(), Some(DRAG_HINT));
    // A slip of one cell: a click.
    event(&mut app, LEFT, unit, t + ms(1000));
    event(&mut app, UP, (unit.0 + 1, unit.1 + 1), t + ms(1100));
    assert_ne!(said(&app).as_deref(), Some(DRAG_HINT));
    // Two cells along the row, or across the View's code: a drag.
    event(&mut app, LEFT, unit, t + ms(2000));
    event(&mut app, UP, (unit.0 + 2, unit.1), t + ms(2100));
    assert_eq!(said(&app).as_deref(), Some(DRAG_HINT));
    app.notice = None;
    event(&mut app, LEFT, (60, 7), t + ms(2500));
    event(&mut app, UP, (80, 9), t + ms(2600));
    assert_eq!(said(&app).as_deref(), Some(DRAG_HINT));
    // A key's words, from its release on it, are never covered.
    render(&mut app, 120, 30);
    let arrows = spot(&app, &Hit::Hint("↑↓"));
    event(&mut app, LEFT, arrows, t + ms(2800));
    event(&mut app, UP, (arrows.0 + 1, arrows.1), t + ms(2810));
    assert!(said(&app).is_some_and(|w| w.contains("wheel")));
    // A key pressed and dragged off: not pressed.
    render(&mut app, 120, 30);
    let help = spot(&app, &Hit::Hint("?"));
    event(&mut app, LEFT, help, t + ms(3000));
    event(&mut app, UP, (help.0, help.1 - 5), t + ms(3100));
    assert!(matches!(app.mode, Mode::Normal));
    // Ctrl or Alt: ignored.
    for modifiers in [KeyModifiers::ALT, KeyModifiers::CONTROL] {
        let ev = MouseEvent {
            kind: LEFT,
            column: help.0,
            row: help.1,
            modifiers,
        };
        app.on_event(TermEvent::Mouse(ev), t + ms(4000), Duration::ZERO);
        event(&mut app, UP, help, t + ms(4050));
        assert!(matches!(app.mode, Mode::Normal), "{modifiers:?}");
    }
    // Outside the frame: ignored — a press outside never pairs with a
    // release inside.
    app.open_menu();
    render(&mut app, 120, 30);
    click(&mut app, (120, 5), t + ms(5000));
    click(&mut app, (5, 30), t + ms(6000));
    assert!(
        matches!(app.mode, Mode::Menu(_)),
        "outside the frame: ignored"
    );
    event(&mut app, LEFT, (40, 5), t + ms(7000));
    event(&mut app, UP, (130, 5), t + ms(7100));
    event(&mut app, UP, (40, 9), t + ms(7200));
    assert_ne!(said(&app).as_deref(), Some(DRAG_HINT));
}

/// §7: Help's "Mouse on/off" (a key, `m`, and a click on its line);
/// with the mouse off every mouse event is ignored.
#[test]
fn help_turns_the_mouse_off_and_on() {
    let mut app = app("mtoggle");
    let t = Instant::now();
    key(&mut app, '?');
    key(&mut app, 'j'); // past the first page
    let screen = text(&render(&mut app, 120, 30));
    assert!(
        screen.contains("Mouse: on — click here, or press m, to turn it off"),
        "{screen}"
    );
    let (r, _) = app
        .hits
        .iter()
        .rev()
        .find(|(_, h)| *h == Hit::Hint("m"))
        .unwrap();
    let toggle = (r.x + 2, r.y);
    click(&mut app, toggle, t);
    assert!(!app.mouse);
    assert!(matches!(app.mode, Mode::Help { .. }), "Help stays open");
    render(&mut app, 120, 30);
    click(&mut app, toggle, t + ms(1000));
    assert!(!app.mouse, "a click with the mouse off is ignored");
    assert!(text(&render(&mut app, 120, 30)).contains("Mouse: off — press m to turn it on"));
    key(&mut app, 'm');
    assert!(app.mouse);
    key(&mut app, 'm');
    key(&mut app, 'z');
    assert!(matches!(app.mode, Mode::Normal));
    render(&mut app, 120, 30);
    let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
    click(&mut app, unit, t + ms(2000));
    assert_eq!(app.selection, Selection::Project, "the mouse is off");
}

/// The details sit over the lower half: the tree above answers clicks
/// and the wheel as without them; the wheel over them scrolls them.
/// Below 80 columns they leave the activity rows and the hint bar, so a
/// click closes them (review USE-B-4).
#[test]
fn the_details_leave_the_panes_above_them_alive() {
    let mut app = app("mdetails");
    let t = Instant::now();
    running(&mut app);
    key(&mut app, 'c');
    render(&mut app, 120, 30);
    let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
    let over = spot(&app, &Hit::Overlay);
    click(&mut app, over, t);
    assert_eq!(app.selection, Selection::Project, "a click on the details");
    click(&mut app, unit, t + ms(1000));
    assert_eq!(app.selection, Selection::Unit("u-lib".into()));
    assert!(matches!(app.mode, Mode::Details { .. }));
    app.mode = Mode::Details { scroll: 0 };
    event(&mut app, MouseEventKind::ScrollDown, over, t + ms(2000));
    assert!(
        matches!(app.mode, Mode::Details { scroll: 3 }),
        "{:?}",
        app.mode
    );
    // Below 80 columns.
    let buffer = render(&mut app, 70, 24);
    assert!(text(&buffer)
        .lines()
        .last()
        .unwrap()
        .contains("c/Esc close"));
    click_on(&mut app, &Hit::Hint("c/Esc"), t + ms(3000));
    assert!(matches!(app.mode, Mode::Normal));
}
