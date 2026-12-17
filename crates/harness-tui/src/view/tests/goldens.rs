//! The goldens of the main screens and the colours they are drawn in: the
//! colour rules' allow-list and the decoration they catch, the designed
//! themes' title bands, three screens in four themes; then 120 and 80
//! columns, every glyph, a menu with a greyed item, the activity panel, the
//! details, and a dialog before and after arming.

use super::*;

#[test]
fn the_section_allow_list_says_no_to_rows_and_the_journey() {
    for ok in [
        "Pieces (11)",
        "Features (7)",
        "Speed",
        "Speed (C only)",
        "Programs (3) · 1 accepted",
        "Checks",
        "This piece",
        "Where it stands",
        "Functions (34)",
        "Helpers (10)",
        "── uses a model ──",
    ] {
        assert!(section_allowed(ok), "{ok}");
    }
    for no in [
        "Features (none yet)",
        "Speed — not set up",
        "Step 6 of 8: Test program",
        "◂ Back to the project view",
        "▸ C source (12 lines)",
        "About: u-cache",
        "Needs attention:",
        "Scenarios",
    ] {
        assert!(!section_allowed(no), "{no}");
    }
}

/// The rules' check catches a state colour with no mark or word, and a
/// second accent.
#[test]
fn the_colour_rules_catch_decoration() {
    let paint = |text: &str, role: Role| {
        let mut b = Buffer::empty(Rect::new(0, 0, 30, 2));
        b.set_string(0, 0, text, Theme::Dark.style(role));
        b
    };
    let fails = |b: Buffer| {
        std::panic::catch_unwind(|| assert_colour_rules("t", Palette::of(Theme::Dark), &b)).is_err()
    };
    assert!(!fails(paint("✓ passed", Role::Good)));
    assert!(!fails(paint("⚠ u-lib", Role::Attention)));
    assert!(fails(paint("Speed", Role::Good)));
    assert!(fails(paint("Project: hello", Role::Attention)));
    let mut b = paint("Next step:", Role::Accent);
    assert!(!fails(b.clone()));
    b.set_string(0, 1, "Open", Theme::Dark.style(Role::Accent));
    assert!(!fails(b.clone()));
    b.set_string(12, 0, "Settings", Theme::Dark.style(Role::Accent));
    assert!(fails(b.clone()));
    // The journey line's current stage is its own accent, once.
    let mut j = paint("Next:", Role::Accent);
    j.set_string(0, 1, "Test program ○", Theme::Dark.style(Role::Accent));
    assert!(!fails(j.clone()));
    j.set_string(16, 1, "Rust ○", Theme::Dark.style(Role::Accent));
    assert!(fails(j));
}

/// The first screen, a unit's View and the Project view, in each theme
/// (four, the terminal's own first),
/// with their styles (the text goldens hold the words; these hold the
/// colours): the rules hold in every theme, and a change of colour is a
/// reviewed diff.
#[test]
fn the_designed_themes_draw_title_bands_and_a_gap() {
    for theme in Theme::ALL {
        let mut app = app_of("targets/zopfli", "theme-bands");
        app.palette = Palette::of(theme);
        let buffer = render(&mut app, 80, 30);
        let files = files_width(&app, 80);
        let (corner, view_corner) = (&buffer[(0, 0)], &buffer[(files + 1, 0)]);
        if matches!(theme, Theme::Dark | Theme::Light) {
            let panel = theme.bg(Role::Panel).unwrap();
            // The focused pane (Files): its band in the section colour,
            // reversed, across its width.
            assert_eq!(corner.symbol(), " ", "{}", theme.name());
            assert!(corner.modifier.contains(Modifier::REVERSED));
            assert_eq!(corner.fg, theme.fg(Role::Section).unwrap());
            // The View's band on the panel; one blank column before it.
            assert_eq!(view_corner.symbol(), " ");
            assert_eq!(view_corner.bg, panel, "{}", theme.name());
            let gap = &buffer[(files, 5)];
            assert_eq!((gap.symbol(), gap.bg), (" ", Color::Reset));
            assert_eq!(buffer[(files + 1, 5)].symbol(), "│");
        } else {
            // Unchanged: the plain frame, the panes side by side.
            assert_eq!(corner.symbol(), "┌", "{}", theme.name());
            assert_eq!(buffer[(files, 0)].symbol(), "┌");
            assert_eq!(corner.bg, Color::Reset);
        }
    }
}

#[test]
fn three_screens_in_four_themes() {
    for theme in Theme::ALL {
        let mut first = app_of("targets/zopfli", "theme-first");
        let mut unit = app_of("targets/zopfli", "theme-unit");
        unit.select(Selection::Unit("u-cache".into()));
        let (_tmp, root) = project::project("theme-project");
        let mut proj = project::cockpit(&root);
        // A dialog, armed, over its backdrop, on its panel (§9.4).
        let mut dialog = app("theme-dialog");
        dialog.select(Selection::Unit("u-lib".into()));
        let mut p = dialog
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        p.argv[4] = OsString::from("--target=/work/read_scalefactors_lib");
        dialog.ask(p);
        arm(&mut dialog);
        for (screen, app, w, h) in [
            ("first", &mut first, 80, 30),
            ("unit", &mut unit, 80, 30),
            ("project", &mut proj, 120, 30),
            ("dialog", &mut dialog, 100, 24),
        ] {
            app.palette = Palette::of(theme);
            let buffer = render(app, w, h);
            let name = format!("styles/{screen}-{}.txt", theme.name());
            assert_colour_rules(&name, app.palette, &buffer);
            let got = styled(&buffer).replace(&app.config.target.display().to_string(), "<target>");
            let got = mask_scratch(&got);
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/golden")
                .join(&name);
            if std::env::var("RUHARNESS_UPDATE_TUI_GOLDENS").as_deref() == Ok("1") {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &got).unwrap();
                continue;
            }
            let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
                panic!("missing {name}: render it with RUHARNESS_UPDATE_TUI_GOLDENS=1")
            });
            assert!(
                want == got,
                "{name} differs (RUHARNESS_UPDATE_TUI_GOLDENS=1 to re-render and review):\n{got}"
            );
        }
    }
    theme::set(Palette::default());
}

/// Golden 1: 120 columns, an owned file selected: the tree with its
/// states in words, the View's pairs side by side with cut marks, the
/// checks in words, the two activity rows, the hint bar.
#[test]
fn the_checks_say_an_unconfigured_whole_program_check_did_not_run() {
    let mut app = app("notrun");
    app.select(Selection::File(LIB_C.into()));
    let screen = text(&render(&mut app, 120, 40));
    let strip = row_with(&screen, "Checks ");
    assert!(strip.contains("– whole program not run"), "{strip}");
    assert!(!screen.contains("✓ whole program"), "{screen}");
    // The checks overlay: marked as not run, with the CLI's reason.
    app.mode = Mode::Verdict {
        selected: 0,
        scroll: 0,
        follow: false,
    };
    let screen = text(&render(&mut app, 160, 40));
    let row = row_with(&screen, "– whole program");
    // The plain name, then what it proves in the words' column (as
    // built (f) of §9.8); the record's name in the selected check's
    // detail; the check's day in the title.
    assert!(!row.contains("(whole-program)"), "{row}");
    assert!(
        screen.contains("The whole program, with this Rust inside, prints and ends as"),
        "{screen}"
    );
    assert!(screen.contains("in the judge's record ("), "{screen}");
    assert!(screen.contains(" The checks · 20"), "{screen}");
    assert!(
        screen.contains("not run: not configured for this target (add"),
        "{screen}"
    );
}

#[test]
fn golden_120_columns() {
    let mut app = app("g120");
    app.select(Selection::File(LIB_C.into()));
    let buffer = render(&mut app, 120, 40);
    golden("wide.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(row_with(&screen, "✓ lib.c").contains("done"));
    assert!(screen.contains("⇄"));
    assert!(screen.contains("›"), "a cut code line ends with a dim ›");
    assert!(screen.contains("same outputs as C"));
    // Once the selection moved, the status line says what the row is
    // (§9.5; before that, how to start).
    assert!(row_with(&screen, "lib.c is the C of the piece u-lib")
        .starts_with(" lib.c is the C of the piece u-lib; "));
    assert!(screen.lines().last().is_some_and(|l| l.ends_with("q quit")));
}

/// Golden 2: 80 columns — one layout, the Files pane 24 wide, the pairs
/// stacked (the View is under 78 columns); below 80, one pane at a time.
#[test]
fn golden_80_columns_and_below() {
    let mut app = app("g80");
    app.select(Selection::Unit("u-lib".into()));
    // Its code opened below its summary (→ in the View).
    app.focus = Focus::View;
    crate::app::tests::code(&mut app, KeyCode::Right);
    assert!(app.code_open);
    app.focus = Focus::Files;
    let buffer = render(&mut app, 80, 30);
    golden("narrow.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(
        screen.lines().any(|l| l.contains("│C    ")),
        "stacked:\n{screen}"
    );
    assert!(!screen.contains(" ⇄ "));
    // --layout split forbids stacking; below 80 columns, one pane.
    app.config.layout = LayoutMode::Split;
    assert!(text(&render(&mut app, 80, 30)).contains(" ⇄ "));
    let narrow = text(&render(&mut app, 70, 30));
    assert!(
        narrow.contains(" Files ") && !narrow.contains("⇄"),
        "{narrow}"
    );
    crate::app::tests::code(&mut app, KeyCode::Tab);
    let narrow = text(&render(&mut app, 70, 30));
    assert!(
        !narrow.contains(" Files ") && narrow.contains("u-lib"),
        "{narrow}"
    );
    // Activity stays at every width (the View has the keys: what the
    // row is, never the tree's how-to).
    assert!(
        narrow.contains("\n u-lib: one piece of the program; done.\n")
            && !narrow.contains("Ready —"),
        "{narrow}"
    );
}

/// Golden 3: a tree showing every glyph, each with its word.
#[test]
fn golden_every_glyph() {
    let mut app = app_of("targets/zopfli", "gglyph");
    let states = [
        UnitState::Blocked,
        UnitState::Attention(Cause::ChangedOutside),
        UnitState::Failing,
        UnitState::Migrated(Origin::Pipeline),
        UnitState::Migrated(Origin::Steered),
        UnitState::OriginUnknown,
        UnitState::RustGreen,
        UnitState::RustTried,
        UnitState::TestProgramReady,
        UnitState::NoTestProgram,
        UnitState::Other("in-progress".into()),
    ];
    for (i, s) in states.into_iter().enumerate() {
        app.files.units[i].state = s;
    }
    // A blocked unit owns no file (§2.3: ⊘ on unit rows only): its file
    // is nobody's, as `files::build` leaves it (review USE-7).
    for f in app.files.files.iter_mut().filter(|f| f.owner == Some(0)) {
        f.owner = None;
        f.state = FileState::NotInPlan;
    }
    let extra = [
        ("src/zopfli/gone.c", FileState::Missing),
        ("src/zopfli/edited.c", FileState::Changed),
        ("src/zopfli/fresh.c", FileState::New),
        ("src/zopfli/statics.c", FileState::NoExports),
        ("src/zopfli/loose.c", FileState::NotInPlan),
    ];
    for (path, state) in extra {
        app.files.files.push(FileInfo {
            path: path.into(),
            state,
            owner: None,
            functions: vec![FunctionInfo {
                name: "f".into(),
                line: 1,
                in_unit: false,
            }],
        });
    }
    app.files.files.sort_by(|a, b| a.path.cmp(&b.path));
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
    // The directory's View lists every file with its glyph and word; the
    // units group's View every unit.
    app.select(Selection::Dir("src/zopfli".into()));
    let buffer = render(&mut app, 120, 50);
    golden("glyphs.txt", &app, &buffer);
    app.select(Selection::Units);
    let screen = format!("{}{}", text(&buffer), text(&render(&mut app, 120, 50)));
    for (glyph, word) in [
        ("⊘", "set aside"),
        ("⚠", "needs attention"),
        ("✗", "failing"),
        ("✓", "done"),
        ("✓?", "Rust green — accept it"),
        ("◐", "Rust tried"),
        ("◇", "test program ready"),
        ("◇", "no test program"),
        ("?", "missing"),
        ("!", "changed since scan"),
        ("+", "not scanned yet"),
        ("·", "header"),
        ("–", "no exported functions"),
        ("○", "not in the plan"),
    ] {
        assert!(
            screen
                .lines()
                .any(|l| l.contains(&format!("{glyph} ")) && l.contains(word)),
            "{glyph} {word} missing:\n{screen}"
        );
    }
}

/// Golden 4: a menu with a greyed item, and its reason in the footer
/// once Enter is pressed on it.
#[test]
fn golden_menu_with_a_greyed_item() {
    let mut app = app("gmenu");
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!()
    };
    m.focus = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
    app.on_key(KeyEvent::from(KeyCode::Enter), Instant::now());
    let buffer = render(&mut app, 120, 30);
    golden("menu.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(
        screen.contains("Why not: 1 file changed or new since the scan — scan first"),
        "{screen}"
    );
    assert!(screen.contains("Next: 1 file changed since the scan"));
}

/// The whole-journey check, item 13: a greyed item's reason is never
/// cut — what row 1 cannot hold goes on in the notice row, even with a
/// `Last:` standing.
#[test]
fn a_greyed_reason_is_never_cut() {
    let mut app = app("greyed-long");
    app.last = Some("Scan the project — done (1 s)".into());
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!()
    };
    let long = "it waits for a long list of things to happen first, each one named here \
                    so that a person reading it knows the whole way through, then Make the end";
    m.items[0].greyed = Some(long.into());
    let buffer = render(&mut app, 100, 30);
    let screen = text(&buffer);
    let rows: Vec<&str> = screen.lines().collect();
    let n = rows.len();
    let both = format!("{} {}", rows[n - 3].trim(), rows[n - 2].trim());
    assert!(both.contains(long), "{screen}");
}

/// Golden 5: the activity panel while a command runs — the step in
/// words, the elapsed time, Cancel and Details; `x cancel` leads the
/// hint bar.
#[test]
fn golden_activity_while_running() {
    let mut app = app("grun");
    running(&mut app);
    let buffer = render(&mut app, 120, 20);
    let screen = text(&buffer);
    let row = row_with(&screen, "Re-check u-lib");
    assert!(
        row.contains("Checked: same outputs as C — passed · 41 s"),
        "{row}"
    );
    assert!(row.ends_with("[Cancel x] [Details c]"), "{row}");
    // The spinner frame depends on the clock: masked for the golden.
    let masked = Buffer::with_lines(
        screen
            .lines()
            .map(|l| SPINNER.iter().fold(l.to_string(), |l, f| l.replace(f, "*")))
            .collect::<Vec<_>>(),
    );
    golden("running.txt", &app, &masked);
    assert!(screen.lines().last().unwrap().starts_with(" x cancel"));
}

/// Golden 6: the details (`c`): the argv, every event line, the exit.
#[test]
fn golden_details() {
    let mut app = app("gdetails");
    running(&mut app);
    app.running = false;
    if let Some(run) = app.run.as_mut() {
        run.exit = Some("exit 0".into());
    }
    app.last = Some("Re-check u-lib — GREEN — all 8 checks passed (41 s)".into());
    key(&mut app, 'c');
    let buffer = render(&mut app, 120, 30);
    golden("details.txt", &app, &buffer);
    let screen = text(&buffer);
    assert!(screen.contains("$ /opt/ruharness/bin/harness --json verify u-lib"));
    assert!(screen.contains("exit 0"));
    assert!(screen.contains("Ready. Last: Re-check u-lib — GREEN"));
}

/// §5, §13: a dialog before and after arming — Run dim with "reading…",
/// then "ready: → then Enter, or y"; the argv whole.
#[test]
fn golden_dialog_before_and_after_arming() {
    let mut app = app("gdialog");
    app.select(Selection::Unit("u-lib".into()));
    let mut p = app
        .act_argv(Act::Verify, Some("u-lib"), None, None)
        .unwrap();
    // A fixed target path: the golden must not depend on the machine.
    p.argv[4] = OsString::from("--target=/work/read_scalefactors_lib");
    app.ask(p);
    let buffer = render(&mut app, 120, 30);
    golden("dialog-unarmed.txt", &app, &buffer);
    assert!(text(&buffer).contains("reading…"));
    assert!(text(&buffer).contains("Re-check u-lib with the judge?"));
    arm(&mut app);
    let buffer = render(&mut app, 120, 30);
    golden("dialog-armed.txt", &app, &buffer);
    assert!(text(&buffer).contains("ready: → then Enter, or y"));
}
