//! The hint bar and the hint line: whole entries, the keys that work in the
//! open mode, what the selected row is; and dialogs: their words shown whole
//! and filtered, never armed on a terminal too small to show them.

use super::*;

/// Fix check 2, finding 7: a dialog of more rows than a u16 counts is
/// as high as the screen allows — never a wrapped count.
#[test]
fn a_dialog_of_many_rows_fills_the_screen() {
    for rows in [65_532, 65_535, 70_000, 600_000] {
        assert_eq!(dialog_height(rows, 30), 28, "{rows}");
    }
    assert_eq!(dialog_height(3, 30), 7);
}

/// §9.5: menus stay narrow — a greyed item shows its label only, as
/// wide as the longest label; its reason is on the hint line while it
/// is focused (and in the menu's "Why not:" after Enter on it).
#[test]
fn a_menus_greyed_reason_is_on_the_hint_line() {
    let mut app = app_of("targets/zopfli", "menu-narrow");
    app.chat_on = false;
    app.select(Selection::Unit("u-cache".into()));
    app.open_menu();
    let reason = crate::app::faster::CHAT_OFF_WAY;
    let screen = text(&render(&mut app, 200, 40));
    assert!(!screen.contains(reason), "{screen}");
    // The menu is as wide as its longest label, well under 100 columns.
    let widest = screen
        .lines()
        .filter_map(|l| l.find("┌ u-cache ─").map(|at| (at, l)))
        .map(|(at, l)| l[at..].chars().take_while(|c| *c != '┐').count() + 1)
        .next()
        .unwrap();
    assert!(widest <= 80, "{widest}\n{screen}");
    let Mode::Menu(m) = &mut app.mode else {
        panic!()
    };
    m.focus = m
        .items
        .iter()
        .position(|i| i.greyed.as_deref() == Some(reason))
        .unwrap();
    let it = m.items[m.focus].clone();
    let screen = text(&render(&mut app, 200, 40));
    // What it does, then why not (fix 18 of the newcomer walk), or —
    // where the two rows cannot hold both — `label: why`, never cut.
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = format!("{}: {reason}", it.label);
    assert!(
        flat.contains(&format!("Not now: {reason}")) || flat.contains(&short),
        "{screen}"
    );
}

/// §5.1: a dialog's words are shown whole — wrapped, never cut — and
/// it arms only once they were scrolled to their end; its command is
/// behind `c` (the owner's rule, 2026-12-15), and shown it is whole
/// too, wrapped and scrolled to its end.
#[test]
fn a_long_argv_must_be_seen_to_its_end() {
    let mut app = app("glong");
    attempt(&mut app, PROVENANCE);
    let note: String = (0..60).map(|i| format!("word{i} ")).collect();
    key(&mut app, 'm');
    app.on_paste(note.trim_end());
    app.on_key(KeyEvent::from(KeyCode::Enter), Instant::now());
    let screen = text(&render(&mut app, 80, 12));
    assert!(screen.contains("↓ more below"), "{screen}");
    assert!(!screen.contains("Command:"), "{screen}");
    let Mode::Dialog(c) = &app.mode else { panic!() };
    assert!(!c.dialog.seen);
    for _ in 0..40 {
        key(&mut app, 'j');
    }
    let screen = text(&render(&mut app, 80, 12));
    assert!(screen.contains("Can take minutes."), "{screen}");
    let Mode::Dialog(c) = &app.mode else { panic!() };
    assert!(c.dialog.seen);
    // The command shown: the note's last word is in it, at its end.
    key(&mut app, 'c');
    for _ in 0..60 {
        key(&mut app, 'j');
    }
    let screen = text(&render(&mut app, 80, 12));
    assert!(screen.contains("--steer="), "{screen}");
    assert!(screen.contains("word59"), "{screen}");
    assert!(screen.contains("c hide command"), "{screen}");
}

/// Every untrusted string passes the display filter: a control
/// character in a file name never reaches the terminal.
#[test]
fn a_control_character_in_a_file_name_is_filtered() {
    let mut app = app("gctrl");
    let bad = app.config.target.join("test_case/src/bad\u{1b}[31mname.c");
    std::fs::write(&bad, "int bad(void) { return 0; }\n").unwrap();
    assert!(app.reload(true));
    let screen = text(&render(&mut app, 120, 30));
    assert!(!screen.contains('\u{1b}'));
    assert!(screen.contains("bad?[31mname.c"), "{screen}");
}

/// §8: the hint bar drops whole entries, never cuts one; `? help` and
/// `q quit` are always last and never dropped.
#[test]
fn the_hint_bar_drops_whole_entries() {
    let mut app = app("ghints");
    for width in [40u16, 60, 80, 100, 120] {
        let screen = text(&render(&mut app, width, 24));
        let bar = screen.lines().last().unwrap();
        assert!(bar.ends_with("? help   q quit"), "{width}: {bar}");
        for (k, v) in hints(&app) {
            let entry = format!("{k} {v}");
            assert!(
                bar.contains(&entry) || !bar.contains(&format!(" {k} ")) || k == "Enter",
                "{width}: {bar}"
            );
        }
    }
}

/// Review USE-3: the hint bar lists the keys that work in the open
/// overlay; `? help` and `q quit` only in the panes.
#[test]
fn the_hint_bar_follows_the_mode() {
    let mut app = app("ghintmode");
    let bar = |app: &mut App| {
        text(&render(app, 120, 24))
            .lines()
            .last()
            .unwrap()
            .to_string()
    };
    assert!(bar(&mut app).ends_with("? help   q quit"));
    app.open_menu();
    assert_eq!(bar(&mut app).trim(), "↑↓ move   Enter choose   Esc close");
    crate::app::tests::code(&mut app, KeyCode::Esc);
    attempt(&mut app, PROVENANCE);
    key(&mut app, 'm');
    assert_eq!(bar(&mut app).trim(), "Enter continue   Esc cancel");
    crate::app::tests::code(&mut app, KeyCode::Esc);
    key(&mut app, 'a');
    // Esc where arming never moves it (review N-C1-2), not first — under
    // the panes' `x cancel` (N2-6).
    assert_eq!(
        bar(&mut app).trim(),
        "↑↓ scroll   Esc cancel   i what it does   c show command"
    );
    arm(&mut app);
    assert_eq!(
        bar(&mut app).trim(),
        "↑↓ scroll   Esc cancel   i what it does   c show command   ←→ button   Enter press"
    );
    // Shown, the key says it hides it.
    key(&mut app, 'c');
    assert_eq!(
        bar(&mut app).trim(),
        "↑↓ scroll   Esc cancel   i what it does   c hide command   ←→ button   Enter press"
    );
}

/// Second fix pass, NEW-6 (hints): with links in the View but none
/// chosen, Enter opens the actions — the bar says so.
#[test]
fn the_view_hints_follow_the_link() {
    let mut app = app("glinkhint");
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    crate::app::tests::code(&mut app, KeyCode::Tab);
    let bar = |app: &mut App| {
        text(&render(app, 160, 24))
            .lines()
            .last()
            .unwrap()
            .to_string()
    };
    assert!(bar(&mut app).contains("Enter actions"), "{}", bar(&mut app));
    crate::app::tests::code(&mut app, KeyCode::Down);
    assert!(
        bar(&mut app).contains("Enter go there"),
        "{}",
        bar(&mut app)
    );
}

/// Review SAFE-5: a terminal too small to show a dialog whole never
/// lets it arm.
#[test]
fn a_dialog_on_a_tiny_terminal_never_arms() {
    let mut app = app("gtiny");
    attempt(&mut app, PROVENANCE);
    key(&mut app, 'a');
    // Even scrolled to its end, a dialog too small to show its command
    // never counts as seen.
    for (w, h) in [(18u16, 30u16), (120, 5), (120, 4)] {
        if let Mode::Dialog(c) = &mut app.mode {
            c.dialog.scroll = usize::MAX / 2;
        }
        render(&mut app, w, h);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert!(!c.dialog.seen, "{w}x{h}");
    }
    render(&mut app, 120, 30);
    let Mode::Dialog(c) = &app.mode else { panic!() };
    assert!(c.dialog.seen);
    // Its words survive the small frames (review NEW-1).
    assert!(
        c.body
            .iter()
            .any(|b| b.contains("runs the judge on it once more")),
        "{:?}",
        c.body
    );
}

/// Second fix pass, NEW-9: a title too long for the border is shown
/// whole in the dialog.
#[test]
fn a_long_title_is_shown_whole() {
    let mut app = app("glongtitle");
    attempt(&mut app, PROVENANCE);
    key(&mut app, 'a');
    if let Mode::Dialog(c) = &mut app.mode {
        c.title = format!(
            "Replace {}'s verified crate with a-13c941dfff95?",
            "u".repeat(60)
        );
    }
    let screen = text(&render(&mut app, 120, 30));
    assert!(screen.contains("with a-13c941dfff95?"), "{screen}");
}

/// Activity's how-to line is said only while the tree has the keys:
/// "Ready." under a menu, a dialog or with the View focused.
#[test]
fn the_ready_line_says_the_trees_keys_only_in_the_tree() {
    let mut app = crate::app::tests::app("ready-line");
    let screen = text(&render(&mut app, 120, 30));
    assert!(row_with(&screen, "Ready").starts_with(&format!(" {READY_FIRST}")));
    app.open_menu();
    let screen = text(&render(&mut app, 120, 30));
    // A menu open: the line says what its highlighted item does (§9.8).
    let Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let line = menu_line(&m.items[m.focus]).expect("every item has a line");
    assert!(!screen.contains(READY_FIRST), "{screen}");
    assert!(
        row_with(&screen, &line).starts_with(&format!(" {line}")),
        "{screen}"
    );
    // With the View focused, the line says what the selected row is
    // (§9.5): the tree's how-to would not be true there.
    app.mode = Mode::Normal;
    crate::app::tests::code(&mut app, KeyCode::Tab);
    let screen = text(&render(&mut app, 120, 30));
    assert!(!screen.contains("Ready"), "{screen}");
    assert!(screen.contains(" harness-tui-ready-line-"), "{screen}");
}

/// The hint line (§9.5): the first screen's how-to until the first
/// move; then what the selected row is, in the longest form that fits;
/// a focused greyed menu item's reason; under a `Last:` line, the row
/// below it.
#[test]
fn the_hint_line_says_what_the_selected_row_is() {
    let mut app = crate::app::tests::app("hint-line");
    let screen = text(&render(&mut app, 120, 30));
    assert!(screen.contains(READY_FIRST), "{screen}");
    crate::app::tests::code(&mut app, KeyCode::Down);
    let said = crate::explain::hint(&app, &app.selection);
    assert!(app.moved);
    let screen = text(&render(&mut app, 160, 30));
    assert_eq!(row_with(&screen, &said).trim(), said, "{screen}");
    assert!(!screen.contains(READY_FIRST), "{screen}");
    // The card of a unit's Rust, drawn like a dialog without buttons.
    app.select(Selection::Crate("u-lib".into()));
    crate::app::tests::key(&mut app, 'i');
    let buffer = render(&mut app, 120, 30);
    golden("explain-card.txt", &app, &buffer);
    assert!(text(&buffer).contains(" u-lib's Rust "));
    crate::app::tests::key(&mut app, 'i');
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 30));
    // The key bar and the help name `i`.
    assert!(screen.contains(" i what is this? "), "{screen}");
    app.mode = Mode::Help { scroll: 0 };
    let help = text(&render(&mut app, 160, 40));
    assert!(help.contains("i  what is this row"), "{help}");
    app.mode = Mode::Normal;
    // A narrow line takes a shorter form of the sentence, whole.
    app.select(Selection::Unit("u-lib".into()));
    let short = crate::explain::hint_in(&app, &app.selection, 79);
    assert!(short.chars().count() <= 79, "{short}");
    let screen = text(&render(&mut app, 80, 30));
    assert!(screen.contains(&format!(" {short}")), "{screen}");
    // A greyed item, focused in a menu: its reason, on the hint line.
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    app.select(Selection::Project);
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!()
    };
    m.focus = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
    let it = m.items[m.focus].clone();
    let screen = text(&render(&mut app, 160, 30));
    // What it does, then why not (fix 18), or `label: why` when the
    // two rows cannot hold both.
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    let why = it.greyed.clone().unwrap();
    let reason = format!("{}: {why}", it.label);
    assert!(
        flat.contains(&format!("Not now: {why}")) || flat.contains(&reason),
        "{screen}"
    );
    // Under a `Last:` line, the hint takes the row below it (a notice
    // goes first).
    app.mode = Mode::Normal;
    app.notice = None;
    app.last = Some("Re-check u-lib — GREEN — all 8 checks passed (41 s)".into());
    let screen = text(&render(&mut app, 160, 30));
    let said = crate::explain::hint(&app, &app.selection);
    let last = row_with(&screen, "Ready. Last: Re-check u-lib");
    let rows: Vec<&str> = screen.lines().collect();
    let at = rows.iter().position(|r| *r == last).unwrap();
    assert_eq!(rows[at + 1].trim(), said, "{screen}");
}

/// The whole-journey check, items 17 and 18: at 100 columns the key
/// bar keeps `i what is this?`; Fold is offered only on a row with rows
/// under it; a piece shows ▸ only when its Rust or its tries are there.
#[test]
fn the_key_bar_keeps_i_and_only_rows_with_children_fold() {
    let mut app = app("keys-100");
    let screen = text(&render(&mut app, 100, 30));
    assert!(screen.contains(" i what is this? "), "{screen}");
    let folds = |app: &App| {
        app.menu_items()
            .iter()
            .any(|i| i.label == "Fold" || i.label == "Unfold")
    };
    app.select(Selection::Features);
    assert!(!folds(&app), "Features (none yet) has nothing to fold");
    app.select(Selection::Units);
    assert!(folds(&app));
    let app = app_of("targets/zopfli", "fold-marks");
    let expandable = |id: &str| {
        app.rows
            .iter()
            .find(|r| r.selection() == Some(&Selection::Unit(id.into())))
            .map(|r| r.expandable)
            .unwrap()
    };
    assert!(!expandable("u-cache"), "no Rust, no tries: no ▸");
    assert!(expandable("u001-katajainen"));
}
