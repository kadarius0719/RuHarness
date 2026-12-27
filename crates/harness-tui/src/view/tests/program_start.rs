//! The piece holding the program's `main` (DECISIONS 2026-12-13, "The
//! program's start in Rust"): it moves last (A), then it is ready with no
//! test program (B), then it is done (C). Its row, its card, its Next step
//! and its menu drawn at 80 columns in each, and the finished tool's line.
//! Set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;
use crate::files::UnitState;
use crate::menu::Action;

/// zopfli's piece holding `main`.
const MAIN: &str = "u-zopfli_bin";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The View pane's words (right of the Files pane), its lines joined with
/// one space: what a reader reads across the wraps.
fn view_words(screen: &str) -> String {
    screen
        .lines()
        .filter_map(|l| l.split_once("││").map(|(_, v)| v.trim_end_matches('│')))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A popup's words (between its borders), its lines joined with one space.
fn popup_words(screen: &str) -> String {
    screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The chat on, and usable (as the suite's other chat screens set it).
fn chat_on(app: &mut App) {
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
}

/// The index of the piece holding `main`.
fn main_at(app: &App) -> usize {
    app.snapshot
        .units
        .iter()
        .position(|u| u.unit.id == MAIN)
        .unwrap()
}

/// The tree's rows again, after a test set the states by hand.
fn rows_again(app: &mut App) {
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
}

/// Every piece but the start accepted in Rust (done, as the tree has it,
/// and verified, as the plan has it), and nothing left in the start's way:
/// B — its state from the one rule.
fn others_done(app: &mut App) {
    let m = main_at(app);
    for (i, u) in app.snapshot.units.iter_mut().enumerate() {
        if i == m {
            continue;
        }
        u.report.status = "verified".into();
        u.unit.status = harness_core::plan::UnitStatus::Verified;
        app.files.units[i].state = UnitState::Migrated(crate::files::Origin::Pipeline);
    }
    app.snapshot.units[m].program = Some(crate::model::ProgramStart::default());
    app.files.units[m].state = crate::files::unit_state(&app.snapshot.units[m]);
    assert_eq!(app.files.units[m].state, UnitState::LastReady);
    rows_again(app);
}

/// The menu's items on the start: (label, greyed reason).
fn menu_of(app: &mut App) -> Vec<(String, Option<String>)> {
    app.select(Selection::Unit(MAIN.into()));
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    let items = m
        .items
        .iter()
        .map(|i| (i.label.clone(), i.greyed.clone()))
        .collect();
    app.mode = Mode::Normal;
    items
}

/// The greyed reason of the item `label` among `items`.
fn item<'a>(items: &'a [(String, Option<String>)], label: &str) -> &'a Option<String> {
    &items
        .iter()
        .find(|(l, _)| l == label)
        .unwrap_or_else(|| panic!("{label} in {items:?}"))
        .1
}

/// The screen at 80 columns, with the card (`i`) open over it.
fn card_at_80(app: &mut App) -> String {
    key(app, 'i');
    let screen = text(&render(app, 80, 30));
    code(app, KeyCode::Esc);
    screen
}

/// A: every other piece is still C. Its row says it moves last (`last` in
/// the narrow Files pane at 80 columns, nothing cut that was not before);
/// its card names the pieces still C; its Next says how many are to go;
/// Migrate and the test program greyed, each with its reason.
#[test]
fn a_the_start_moves_last_while_pieces_are_still_c() {
    let mut app = app_of("targets/zopfli", "start-a");
    chat_on(&mut app);
    let m = main_at(&app);
    assert_eq!(app.files.units[m].state, UnitState::MovesLast);
    app.select(Selection::Unit(MAIN.into()));
    let wide = text(&render(&mut app, 160, 40));
    show("A, 160 columns", &wide);
    assert!(
        wide.contains("· u-zopfli_bin moves last (the program's start)"),
        "{wide}"
    );
    let screen = text(&render(&mut app, 80, 30));
    show("A, row and View at 80 columns", &screen);
    // The Files pane at 80 columns: the short word, the name not cut
    // under six letters.
    assert!(
        screen.contains("· u-zop") && screen.contains(" last"),
        "{screen}"
    );
    let flat = view_words(&screen);
    assert!(
        flat.contains(
            "It holds the program's start: it moves last, when every other piece is in Rust."
        ),
        "{screen}"
    );
    assert!(flat.contains("Still C: u-"), "{screen}");
    assert!(flat.contains("and 4 more."), "{screen}");
    assert!(
        flat.contains("Next: It moves last — 9 pieces to go before it; next: run the plan"),
        "{screen}"
    );
    for forbidden in [
        "stays C (the program",
        "in this version",
        "test program would",
    ] {
        assert!(
            !wide.contains(forbidden) && !screen.contains(forbidden),
            "{forbidden}"
        );
    }
    let card = card_at_80(&mut app);
    show("A, the card at 80 columns", &card);
    let flat = popup_words(&card);
    assert!(flat.contains("moves last"), "{card}");
    assert!(
        !card.contains("│ │It holds the program's start"),
        "said once, on Now: {card}"
    );
    assert!(!flat.contains("stays C (the program"), "{card}");
    // The menu.
    let items = menu_of(&mut app);
    assert_eq!(
        item(&items, "Migrate — ask in chat").as_deref(),
        Some("it moves last: 9 pieces are still C")
    );
    assert_eq!(
        item(&items, "Make the test program — ask in chat").as_deref(),
        Some(crate::files::NO_TEST_PROGRAM_FOR_START)
    );
    app.select(Selection::Unit(MAIN.into()));
    app.open_menu();
    let menu = text(&render(&mut app, 80, 30));
    show("A, the menu at 80 columns", &menu);
    app.mode = Mode::Normal;
    // The tool's Next never names it; the plan run does not take it while
    // another piece stays C for good.
    let next = app.next_step().expect("a Next step");
    assert!(!next.text.contains(MAIN), "{}", next.text);
}

/// A with the whole-program check not set up and every other piece in
/// Rust: the card says the core's own sentence, which names the way out,
/// the Next says so, and the tool's Next leads to it.
#[test]
fn a_the_start_waits_for_its_judge() {
    let mut app = app_of("targets/zopfli", "start-a-off");
    chat_on(&mut app);
    others_done(&mut app);
    let m = main_at(&app);
    let off = "u-zopfli_bin cannot move yet: it is judged as the whole program, and the \
               whole-program check is not configured for this target (add \
               [oracle.whole_program] args = [...] to harness.toml)";
    app.snapshot.units[m].program = Some(crate::model::ProgramStart {
        still_c: Vec::new(),
        check_off: Some(off.into()),
    });
    app.files.units[m].state = crate::files::unit_state(&app.snapshot.units[m]);
    assert_eq!(app.files.units[m].state, UnitState::MovesLast);
    rows_again(&mut app);
    app.select(Selection::Unit(MAIN.into()));
    let screen = text(&render(&mut app, 80, 30));
    show("A (check off), 80 columns", &screen);
    let flat = view_words(&screen);
    assert!(flat.contains(crate::model::JUDGE_OFF_LINE), "{screen}");
    assert!(!flat.contains("harness.toml"), "{screen}");
    assert!(
        flat.contains(
            "Next: It moves last — the whole-program check is not set up yet; its card says how"
        ),
        "{screen}"
    );
    assert!(!flat.contains("press Space"), "{screen}");
    let items = menu_of(&mut app);
    assert_eq!(
        item(&items, "Migrate — ask in chat").as_deref(),
        Some(crate::model::JUDGE_OFF)
    );
    // The chat's ask is refused in the core's own words, which name the
    // file to change.
    assert!(off.contains("harness.toml"));
    let next = app.next_step().expect("a Next step");
    assert_eq!(
        next.text,
        "u-zopfli_bin can move now, but its judge, the whole-program check, is not set up — \
         open it to see how"
    );
    assert_eq!(next.action, Some(Action::OpenUnit(MAIN.into())));
}

/// A with the check off in a tool the project map made (opened from the
/// Project view): the tool's Next, the piece's Next and its card lead to
/// the run dialog, by its name; its menu offers it; Space opens it. No
/// command or file named on screen.
#[test]
fn a_mapped_tools_start_leads_to_the_run_dialog() {
    let mut app = app_of("targets/zopfli", "start-a-off-run-dialog");
    chat_on(&mut app);
    others_done(&mut app);
    // Opened from a project: a map there, and the tool's configuration
    // read with its whole-program check off.
    let map = app
        .config
        .target
        .join(harness_core::ledger::PROJECT_MAP_FILE);
    std::fs::create_dir_all(map.parent().unwrap()).unwrap();
    std::fs::write(&map, "{}").unwrap();
    app.config.tool = Some("t-zopfli".into());
    let mut p = crate::app::ProjectState::read(&app.config.target);
    p.shown = false;
    p.runs.insert(
        "t-zopfli".into(),
        crate::app::typed_ask::ToolRun {
            flags: None,
            run_name: "zopfli".into(),
            picks: Vec::new(),
        },
    );
    app.project = Some(p);
    let m = main_at(&app);
    app.snapshot.units[m].program = Some(crate::model::ProgramStart {
        still_c: Vec::new(),
        check_off: Some("not configured for this target".into()),
    });
    app.files.units[m].state = crate::files::unit_state(&app.snapshot.units[m]);
    rows_again(&mut app);
    let next = app.next_step().expect("a Next step");
    assert_eq!(
        next.text,
        "Say how t-zopfli is run — u-zopfli_bin can move now, but its judge, the whole-program \
         check, is not set up"
    );
    assert_eq!(next.action, Some(Action::RunWith("t-zopfli".into())));
    app.select(Selection::Unit(MAIN.into()));
    let screen = text(&render(&mut app, 80, 30));
    show("A (check off, a project's tool), 80 columns", &screen);
    let flat = view_words(&screen);
    for want in [
        "Next: Say how t-zopfli is run — its judge, the whole-program check, is not set up yet \
         — press Space",
        &crate::model::judge_off_line_mapped("t-zopfli", true),
    ] {
        assert!(flat.contains(want), "{want}\n{screen}");
    }
    for never in ["harness project", "harness.toml", "--run-with"] {
        assert!(!flat.contains(never), "{never}\n{screen}");
    }
    let items = menu_of(&mut app);
    assert_eq!(item(&items, "Say how t-zopfli is run…"), &None);
    app.mode = Mode::Normal;
    app.space();
    assert!(
        matches!(&app.mode, Mode::Typed(t) if t.asked == crate::app::typed_ask::Asked::RunWith("t-zopfli".into())),
        "{:?}",
        app.mode
    );
    // While the project cannot be read (the fixture's tool has no folder to
    // read, so the failure is handed in) Space reads it again: the line
    // names the menu alone, on the View and on the card, and the item is
    // there.
    app.mode = Mode::Normal;
    app.on_loaded(Err("a mistake".into()), crate::app::LoadWhy::Tick);
    let screen = text(&render(&mut app, 80, 40));
    show("A, while the project cannot be read", &screen);
    let line = crate::model::judge_off_line_mapped("t-zopfli", false);
    assert!(line.ends_with("Say how t-zopfli is run: it is in this piece's menu."));
    assert!(view_words(&screen).contains(&line), "{screen}");
    let card = crate::explain::explain(&app, &Selection::Unit(MAIN.into())).card;
    let (next, rest) = card.split_last().unwrap();
    assert_eq!(next, "Next: Read the project again — press Space");
    assert!(rest.contains(&line), "{rest:#?}");
    assert!(!rest.iter().any(|l| l.contains("Space")), "{rest:#?}");
    let items = menu_of(&mut app);
    assert_eq!(item(&items, "Say how t-zopfli is run…"), &None);
}

/// A with the whole-program check off on a mapped tool: the core's sentence
/// now names the command that turns it on (`project accept … --run-with`),
/// never a hand edit; the card says it in its own plain words, whole at 80
/// columns, and never the command's internals.
#[test]
fn a_mapped_tools_start_waits_for_its_judge_and_names_the_command() {
    let mut app = app_of("targets/zopfli", "start-a-off-mapped");
    chat_on(&mut app);
    others_done(&mut app);
    let m = main_at(&app);
    let off = format!(
        "{MAIN} cannot move yet: it is judged as the whole program, and the whole-program check \
         is not configured for this target ({})",
        harness_core::program::whole_program_way_out(Some("t-zopfli"), "unused")
    );
    assert!(
        off.ends_with(
            "(turn it on by saying how the program is run: `harness project accept t-zopfli \
             --run-with=<flags>`, or `--run-with=\"\"` when it takes only the file)"
        ),
        "{off}"
    );
    assert!(!off.contains("harness.toml"), "{off}");
    app.snapshot.units[m].program = Some(crate::model::ProgramStart {
        still_c: Vec::new(),
        check_off: Some(off),
    });
    app.files.units[m].state = crate::files::unit_state(&app.snapshot.units[m]);
    rows_again(&mut app);
    app.select(Selection::Unit(MAIN.into()));
    let card = card_at_80(&mut app);
    show(
        "A (check off, a mapped tool), the card at 80 columns",
        &card,
    );
    let flat = popup_words(&card);
    // The line whole, under its label, its way out to the last word.
    let (label, rest) = crate::model::JUDGE_OFF_LINE
        .split_once(": ")
        .expect("a label");
    assert!(flat.contains(label), "{card}");
    assert!(flat.contains(rest), "{card}");
    assert!(!flat.contains("harness.toml"), "{card}");
    assert!(!flat.contains("[oracle"), "{card}");
}

/// B: every other piece accepted in Rust. Its row says it is ready, the
/// last piece; its card that it has no test program; its Next and its menu
/// are Migrate's, as for a piece whose test program is ready; the test
/// program item greyed with its reason; the tool's Next names it.
#[test]
fn b_the_start_is_ready_the_last_piece() {
    let mut app = app_of("targets/zopfli", "start-b");
    chat_on(&mut app);
    others_done(&mut app);
    app.select(Selection::Unit(MAIN.into()));
    let wide = text(&render(&mut app, 160, 40));
    show("B, 160 columns", &wide);
    assert!(
        wide.contains("◈ u-zopfli_bin ready — the last piece"),
        "{wide}"
    );
    let screen = text(&render(&mut app, 80, 30));
    show("B, row and View at 80 columns", &screen);
    assert!(
        screen.contains("◈ u-zop") && screen.contains(" ready"),
        "{screen}"
    );
    let flat = view_words(&screen);
    assert!(
        flat.contains(
            "It holds the program's start, the last piece. It has no test program: its Rust is \
             checked as the whole program against the C program."
        ),
        "{screen}"
    );
    assert!(
        flat.contains("No Rust yet — ask the chat to migrate it"),
        "{screen}"
    );
    // Its journey: no test-program step marked done.
    assert!(!wide.contains("Test program ✓"), "{wide}");
    assert!(wide.contains("No test program · Rust ○"), "{wide}");
    let card = card_at_80(&mut app);
    show("B, the card at 80 columns", &card);
    let flat = popup_words(&card);
    assert!(flat.contains("the last piece"), "{card}");
    assert!(
        !flat.contains("test program and Rust are checked"),
        "{card}"
    );
    assert!(!flat.contains("Make the test program"), "{card}");
    let items = menu_of(&mut app);
    assert_eq!(item(&items, "Migrate — ask in chat"), &None);
    assert_eq!(
        item(&items, "Make the test program — ask in chat").as_deref(),
        Some(crate::files::NO_TEST_PROGRAM_FOR_START)
    );
    let next = app.pane_next(&Selection::Unit(MAIN.into())).unwrap();
    assert_eq!(next.action, Some(Action::Migrate));
    // The tool's Next names it like any piece that can move.
    app.chat_on = false;
    let next = app.next_step().expect("a Next step");
    assert!(
        next.text.starts_with("Migrate u-zopfli_bin, "),
        "{}",
        next.text
    );
    assert_eq!(next.action, Some(Action::Migrate));
    // A red try: its advice is the chat again, never a test program.
    chat_on(&mut app);
    let m = main_at(&app);
    app.files.units[m].state = UnitState::RustTried;
    let next = app.pane_next(&Selection::Unit(MAIN.into())).unwrap();
    assert!(
        next.text.contains("ask the chat to migrate it again"),
        "{}",
        next.text
    );
    assert!(!next.text.contains("test program"), "{}", next.text);
    app.files.units[m].state = UnitState::Failing;
    let next = app.pane_next(&Selection::Unit(MAIN.into())).unwrap();
    assert!(
        next.text.contains("ask the chat to migrate it again"),
        "{}",
        next.text
    );
    assert!(!next.text.contains("test program"), "{}", next.text);
    let items = menu_of(&mut app);
    assert_eq!(
        item(&items, "Make the test program — ask in chat").as_deref(),
        Some(crate::files::NO_TEST_PROGRAM_FOR_START)
    );
}

/// C: accepted. Its row is done like any piece's, its card says nothing
/// about a test program; the finished tool says the program builds with
/// cargo alone, with the real-inputs words after it when they apply.
#[test]
fn c_the_start_is_done_and_the_program_builds_with_cargo_alone() {
    let mut app = app_of("targets/zopfli", "start-c");
    others_done(&mut app);
    let m = main_at(&app);
    app.snapshot.units[m].report.status = "verified".into();
    app.snapshot.units[m].unit.status = harness_core::plan::UnitStatus::Verified;
    app.files.units[m].state = UnitState::Migrated(crate::files::Origin::Pipeline);
    rows_again(&mut app);
    app.select(Selection::Unit(MAIN.into()));
    let screen = text(&render(&mut app, 80, 30));
    show("C, row and View at 80 columns", &screen);
    assert!(
        screen.contains("✓ u-zop") && screen.contains(" done"),
        "{screen}"
    );
    let card = card_at_80(&mut app);
    show("C, the card at 80 columns", &card);
    assert!(!card.contains("test program"), "{card}");
    assert!(app.builds_with_cargo_alone());
    // The finished line, as the tool's Next says it once nothing else
    // asks for a step.
    let done = crate::app::ALL_IN_RUST_WORDS;
    assert_eq!(
        done,
        "Done — every piece is in Rust; the program builds with cargo alone"
    );
    app.speed.group = crate::speed::Group::NotYetRun;
    let next = app.next_step().expect("a Next step");
    show("C, the tool's Next", &next.text);
    assert!(
        next.text.starts_with(done)
            || next.text.starts_with("Write your")
            || next.text.starts_with("Speed: ")
            || next.text.contains("real inputs")
            || next.text.contains("Re-check"),
        "{}",
        next.text
    );
    // One piece set aside: not all in Rust — the old words.
    app.files.units[0].state = UnitState::Blocked;
    assert!(!app.builds_with_cargo_alone());
}

/// A unit the plan keeps although its file left the project (zstd's
/// `u-parent-race`), or although other pieces hold its C now, is no piece:
/// the start does not wait for it, no count holds it, it stops nobody from
/// finishing the program, and its hint and its card say why it is there.
#[test]
fn a_unit_whose_file_left_the_project_is_no_piece() {
    const GONE: &str = "u-parent-race";
    const HELD: &str = "u-old_cache";
    let base = app_of("targets/zopfli", "start-left-the-project");
    let pieces = base.snapshot.units.len();
    let plan = base.config.target.join("migration/plan.toml");
    let text_was = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(
        &plan,
        format!(
            "{text_was}\n[[unit]]\nid = \"{GONE}\"\nstatus = \"blocked\" # planner: files no \
             longer present in facts\nfiles = [\"tests/parent-race.c\"]\nsource_hash = \
             \"blake3:00\"\nsymbols = [\"race\"]\ninterface = [\"int race(void)\"]\n\
             depends_on = []\ntest_strategy = \"\"\ndone_criteria = \"\"\n\n[[unit]]\nid = \
             \"{HELD}\"\nstatus = \"blocked\" # planner: its files are other pieces now\nfiles = \
             [\"src/zopfli/cache.c\"]\nsymbols = []\n"
        ),
    )
    .unwrap();
    let mut app = crate::app::tests::app_of_path(&base.config.target);
    assert_eq!(app.snapshot.units.len(), pieces + 2);
    assert_eq!(app.snapshot.piece_count(), pieces);
    let m = main_at(&app);
    let still_c = |app: &App, i: usize| {
        app.snapshot.units[i]
            .program_start()
            .unwrap()
            .still_c
            .clone()
    };
    assert_eq!(still_c(&app, m), still_c(&base, main_at(&base)));

    // Named, with why: the hint, the card, the start screen's list.
    let why = "its file is no longer among the program's files";
    let said = crate::explain::explain(&app, &Selection::Unit(GONE.into()));
    assert_eq!(
        said.hint,
        format!("{GONE} is no piece of the program any more: {why}.")
    );
    assert!(
        said.card[0].starts_with("No piece of the program any more: it was 1 function in "),
        "{:#?}",
        said.card
    );
    assert_eq!(said.card[1], format!("Now: it is set aside — {why}."));
    assert_eq!(
        said.card[2],
        "What to know: to have it back, put its C back; the program's files are those in \
         src/zopfli (`source_dir` in harness.toml), which does not hold it: once it does, run \
         `harness scan` and `harness plan`."
    );
    let listed = app.start_pieces_card();
    assert!(
        listed.contains(&format!(
            "{GONE} — left as it is: set aside: {why}, so it is no piece of the program"
        )),
        "{listed:#?}"
    );
    let held = "its C now belongs to another piece: u-cache";
    let said = crate::explain::explain(&app, &Selection::Unit(HELD.into()));
    assert_eq!(said.card[1], format!("Now: it is set aside — {held}."));
    assert!(
        listed.contains(&format!(
            "{HELD} — left as it is: set aside: {held}, so it is no piece of the program"
        )),
        "{listed:#?}"
    );
    app.select(Selection::Units);
    let screen = text(&render(&mut app, 160, 60));
    assert!(screen.contains(&format!("Pieces ({pieces})")), "{screen}");
    app.select(Selection::Project);
    let words = view_words(&text(&render(&mut app, 160, 60)));
    let line = words.split(&format!("Pieces ({pieces}): ")).nth(1);
    assert!(line.is_some_and(|l| !l.contains("set aside")), "{words}");

    // Every piece of the program in Rust: finished, on every screen.
    for (i, u) in app.snapshot.units.iter_mut().enumerate() {
        if u.unit.id != GONE && u.unit.id != HELD {
            u.report.status = "verified".into();
            u.unit.status = harness_core::plan::UnitStatus::Verified;
            app.files.units[i].state = UnitState::Migrated(crate::files::Origin::Pipeline);
        }
    }
    let gone = app.snapshot.units.len() - 2;
    assert_eq!(app.files.units[gone].state, UnitState::Blocked);
    // Counted as `state status` counts them.
    let in_rust = app.snapshot.inputs.in_rust;
    let counted = |stay_c| harness_core::build_to::Pieces {
        in_rust,
        of: pieces,
        stay_c,
    };
    assert_eq!(app.snapshot.counted(), counted(0));
    assert!(!app.tool_done().contains("in C"), "{}", app.tool_done());
    assert!(app.builds_with_cargo_alone());
    assert_eq!(app.program_missing(), None);
    let model = app.start_model(std::time::Instant::now());
    assert!(!format!("{model:?}").contains("Needs you"), "{model:?}");
    assert_eq!(model.cells.len(), pieces);
    assert!(
        !model.cells.iter().any(|c| *c != crate::start::Cell::Done),
        "{:?}",
        model.cells
    );
    assert!(
        !format!("{model:?}").contains(&format!("of {}", pieces + 2)),
        "{model:?}"
    );

    // Set aside while its C is still the project's: as before.
    app.snapshot.units[gone].report.no_piece = None;
    assert!(!app.builds_with_cargo_alone());
    assert_eq!(
        app.program_missing(),
        Some(format!(
            "{GONE} is set aside, so the program cannot be finished in this version."
        ))
    );
    assert_eq!(app.snapshot.piece_count(), pieces + 1);
    assert_eq!(app.snapshot.counted(), counted(1));
    // Nor is every piece said to be in Rust, by the finished line or by a
    // row with nothing to do: both count the one set aside.
    app.snapshot.inputs.whole_program_on = false;
    assert_eq!(
        app.next_step().expect("a Next step").text,
        "Done as far as this version goes — 1 piece stays C"
    );
    assert_eq!(
        app.tool_done(),
        "Nothing to do — every piece that can move is in Rust and checked; 1 stays in C (i on \
         it says why)"
    );
    // And no command can move it: its card says what a person can do.
    let u = &mut app.snapshot.units[gone];
    u.report.stands_still = Some("gone.c stays in the program, but …".into());
    u.report.way_on = Some("move what the program still needs of it".into());
    assert_eq!(
        app.program_missing(),
        Some(format!(
            "{GONE} is set aside and holds the program back; its card says what to do."
        ))
    );
    let said = crate::explain::explain(&app, &Selection::Unit(GONE.into()));
    assert_eq!(
        said.card[1..3],
        [
            "Now: it is set aside — gone.c stays in the program, but ….".to_string(),
            "What to know: move what the program still needs of it.".to_string(),
        ]
    );
    let listed = app.start_pieces_card();
    assert!(
        listed.contains(&format!(
            "{GONE} — left as it is: set aside: gone.c stays in the program, but …; move what \
             the program still needs of it"
        )),
        "{listed:#?}"
    );
}

/// The finished line itself, with and without the real-inputs words, and
/// the start that cannot move after a piece that stays C for good: drawn
/// at 80 columns on the tool row.
#[test]
fn the_finished_line_with_and_without_real_inputs() {
    let mut app = app_of("targets/zopfli", "start-finished");
    let m = main_at(&app);
    others_done(&mut app);
    app.files.units[m].state = UnitState::Migrated(crate::files::Origin::Pipeline);
    let line = app.finished_words(0);
    assert_eq!(line, crate::app::ALL_IN_RUST_WORDS);
    assert_eq!(crate::app::finished_line(&line, None, None), line);
    let with = crate::app::finished_line(&line, Some("831 real-input runs agree with the C"), None);
    assert_eq!(
        with,
        "Done — every piece is in Rust; the program builds with cargo alone; 831 real-input \
         runs agree with the C"
    );
    // Another piece stays C for good: the start cannot move after it, and
    // the finished line keeps its words, the start counted.
    let cache = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-cache")
        .unwrap();
    app.files.units[cache].state = UnitState::NoTestPossible;
    app.snapshot.units[m].program = Some(crate::model::ProgramStart {
        still_c: vec!["u-cache".into()],
        check_off: None,
    });
    app.files.units[m].state = crate::files::unit_state(&app.snapshot.units[m]);
    assert_eq!(app.files.units[m].state, UnitState::MovesLast);
    assert_eq!(
        app.finished_words(2),
        "Done as far as this version goes — 2 pieces stay C"
    );
    rows_again(&mut app);
    app.select(Selection::Unit(MAIN.into()));
    let screen = text(&render(&mut app, 80, 30));
    show("A after a piece that stays C for good, 80 columns", &screen);
    let flat = view_words(&screen);
    assert!(flat.contains("Still C: u-cache."), "{screen}");
    assert!(
        flat.contains(
            "Next: It moves last — it waits for u-cache, which stays C for now (its card says why)"
        ),
        "{screen}"
    );
}

/// The Make-the-plan dialog says the piece holding main moves last.
#[test]
fn the_plan_dialog_says_the_start_moves_last() {
    let target = crate::testutil::scratch_target("targets/zopfli", "start-plan-dialog");
    std::fs::remove_file(target.join("migration/plan.toml")).unwrap();
    let mut app = crate::app::tests::app_of_path(&target);
    assert!(!app.plan_made());
    let p = crate::app::Pending {
        stdin: None,
        act: Act::Plan,
        argv: Vec::new(),
        label: Act::Plan.label().into(),
        unit: None,
        attempt: None,
        cleanup: None,
        expect_attempt: None,
        note: None,
        shown_digest: None,
        chat: None,
    };
    let (title, body) = app.act_words(&p);
    let all = body.join(" ");
    assert_eq!(title, "Make the plan?");
    assert!(
        all.contains("move together, and the piece holding main moves last."),
        "{all}"
    );
    assert!(!all.contains("in this version"), "{all}");
    app.ask(p);
    let screen = text(&render(&mut app, 80, 30));
    show("the Make-the-plan dialog at 80 columns", &screen);
    let flat = popup_words(&screen);
    assert!(
        flat.contains("move together, and the piece holding main moves last."),
        "{screen}"
    );
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 30));
    show("the Make-the-plan dialog's card at 80 columns", &screen);
    let flat = popup_words(&screen);
    assert!(
        flat.contains("the piece holding main moves last."),
        "{screen}"
    );
}
