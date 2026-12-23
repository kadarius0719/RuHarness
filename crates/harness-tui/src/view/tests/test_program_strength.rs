//! How strong a piece's test program is, on its card (`i`): how many small
//! bugs planted in copies of its C it caught, the ones it missed by file and
//! line, or why that could not be measured — read from the record of the
//! test program in place only; and the way to have it measured again, once
//! its check no longer counts. Drawn at 80 columns; set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use crate::app::tests::{app, app_of_path, code, key};
use crate::app::App;
use crate::explain::strength_words;
use crate::tree::Selection;
use crate::view::tests::{render, text};
use harness_core::driver::{DriverValidation, MutationStats, Survivor};
use harness_core::ledger::Ledger;
use ratatui::crossterm::event::KeyCode;

/// The read_scalefactors piece, its test program validated (23 of 23).
const PIECE: &str = "u-lib";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The piece's card (`i`) at 80 columns.
fn card_at_80(app: &mut App) -> String {
    app.select(Selection::Unit(PIECE.into()));
    key(app, 'i');
    let screen = text(&render(app, 80, 50));
    code(app, KeyCode::Esc);
    screen
}

/// A popup's words (between its borders), joined with one space.
fn words(screen: &str) -> String {
    screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A missed bug at `file` line `line`.
fn missed(file: &str, line: u32) -> Survivor {
    Survivor {
        file: file.into(),
        line,
        function: "f".into(),
        operator: "ror".into(),
        ..Survivor::default()
    }
}

/// Counts with `killed` of `compiled` caught and `survivors` missed.
fn stats(killed: u32, compiled: u32, survivors: Vec<Survivor>) -> MutationStats {
    MutationStats {
        sites: 40,
        sampled: compiled,
        compiled,
        equivalent: 0,
        killed,
        survivors,
        ..MutationStats::default()
    }
}

/// The app with the piece's counts set to `m`, as a read would give them.
fn with_strength(tag: &str, m: Option<MutationStats>) -> App {
    let mut app = app(tag);
    let at = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == PIECE)
        .unwrap();
    app.snapshot.units[at].test_program_strength = m;
    app
}

/// The piece's validation record rewritten by `f`; the app re-read.
fn record_changed(app: &App, f: impl FnOnce(&mut DriverValidation)) -> App {
    let path = Ledger::new(&app.config.target).driver_validation_path(PIECE);
    let mut v = DriverValidation::load(&path).unwrap();
    f(&mut v);
    v.store(&path).unwrap();
    app_of_path(&app.config.target)
}

/// None of the project's own words for these numbers reach the screen.
fn no_inner_words(line: &str) {
    for w in [
        "mutant",
        "mutation",
        "kill",
        "driver",
        "validation",
        "survivor",
        "TCE",
    ] {
        assert!(
            !line.to_lowercase().contains(&w.to_lowercase()),
            "{w}: {line}"
        );
    }
}

/// The real record of the test program in place: read once with the
/// project, every planted bug caught, said on the card under the test
/// program's line — and not on the piece's row.
#[test]
fn the_card_says_its_test_program_caught_every_planted_bug() {
    let mut app = app("strength-all");
    let u = app.snapshot.unit(PIECE).unwrap();
    assert_eq!(u.driver, crate::model::DriverState::Validated);
    let m = u
        .test_program_strength
        .clone()
        .expect("read with the project");
    assert_eq!((m.killed, m.compiled), (23, 23));
    let line = strength_words(&m).unwrap();
    assert_eq!(
        line,
        "Its test program caught all 23 small bugs planted in copies of the C."
    );
    no_inner_words(&line);
    let screen = card_at_80(&mut app);
    show("card, every planted bug caught", &screen);
    let all = words(&screen);
    assert!(all.contains(&line), "{all}");
    // Right after the line that names the test program.
    let at_program = all.find("Its test program migration").unwrap();
    let at_line = all.find(&line).unwrap();
    assert!(at_program < at_line, "{all}");
    // Only on the card: not on the tree's row, nor on the View.
    app.select(Selection::Unit(PIECE.into()));
    let view = text(&render(&mut app, 80, 50));
    assert!(!view.contains("small bugs"), "{view}");
}

/// Some missed: how many caught of how many, and the missed ones by file
/// and line, one file named once.
#[test]
fn the_card_names_the_missed_bugs() {
    let m = stats(
        11,
        13,
        vec![missed("src/blocks.c", 114), missed("src/blocks.c", 230)],
    );
    let line = strength_words(&m).unwrap();
    assert_eq!(
        line,
        "Its test program caught 11 of 13 small bugs planted in copies of the C. It missed: \
         src/blocks.c line 114, line 230."
    );
    no_inner_words(&line);
    let mut app = with_strength("strength-missed", Some(m));
    let screen = card_at_80(&mut app);
    show("card, two missed", &screen);
    assert!(words(&screen).contains(&line), "{screen}");
}

/// More than three missed: three named, then how many more.
#[test]
fn the_card_names_three_missed_bugs_and_counts_the_rest() {
    let m = stats(
        15,
        20,
        vec![
            missed("src/a.c", 3),
            missed("src/a.c", 9),
            missed("src/b.c", 1),
            missed("src/b.c", 40),
            missed("src/c.c", 7),
        ],
    );
    let line = strength_words(&m).unwrap();
    assert_eq!(
        line,
        "Its test program caught 15 of 20 small bugs planted in copies of the C. It missed: \
         src/a.c line 3, line 9, src/b.c line 1, and 2 more."
    );
    let mut app = with_strength("strength-many", Some(m));
    let screen = card_at_80(&mut app);
    show("card, five missed", &screen);
    assert!(words(&screen).contains(&line), "{screen}");
    // One bug, missed: said in the singular.
    assert_eq!(
        strength_words(&stats(0, 1, vec![missed("src/a.c", 3)])).unwrap(),
        "Its test program caught 0 of 1 small bug planted in a copy of the C. It missed: \
         src/a.c line 3."
    );
    assert_eq!(
        strength_words(&stats(1, 1, vec![])).unwrap(),
        "Its test program caught the one small bug planted in a copy of the C."
    );
}

/// Every bug that was planted was caught, and a header of the piece's own
/// got none: the sentence says what it does not know, and names the header.
#[test]
fn the_card_says_which_code_got_no_bug() {
    let left = harness_core::driver::HeaderLeftOut {
        file: "src/big.h".into(),
        why: "the harness could not read it".into(),
    };
    let m = MutationStats {
        headers_left_out: vec![left],
        ..stats(24, 24, vec![])
    };
    let line = strength_words(&m).unwrap();
    assert_eq!(
        line,
        "Its test program caught all 24 small bugs planted in copies of the C. Its code in \
         src/big.h got no bug, so how well that code is tested is not known."
    );
    no_inner_words(&line);
    let screen = card_at_80(&mut with_strength("strength-left-out", Some(m)));
    show("card, a header left out", &screen);
    assert!(words(&screen).contains(&line), "{screen}");
    // Measured again where nothing can be: the harness's own fault, said.
    let (m, _) = harness_core::driver::not_measurable(
        "the strength of its test program could not be measured: the only code of the piece a \
         bug can be planted in is in src/a.h (why), where the harness could not plant one",
    );
    assert_eq!(
        strength_words(&m).unwrap(),
        "How strong its test program is could not be measured: the only code of the piece a bug \
         can be planted in is in src/a.h (why), where the harness could not plant one."
    );
}

/// Nothing could be planted, or every planted bug built the same machine
/// code: the strength could not be measured, and why.
#[test]
fn the_card_says_when_the_strength_could_not_be_measured() {
    let none = MutationStats {
        sites: 0,
        sampled: 0,
        compiled: 0,
        equivalent: 0,
        killed: 0,
        survivors: vec![],
        ..MutationStats::default()
    };
    let line = strength_words(&none).unwrap();
    assert_eq!(
        line,
        "How strong its test program is could not be measured: its C has no place where a \
         small bug could be planted."
    );
    no_inner_words(&line);
    let mut app = with_strength("strength-nothing", Some(none));
    let screen = card_at_80(&mut app);
    show("card, nothing to plant", &screen);
    assert!(words(&screen).contains(&line), "{screen}");
    let same = MutationStats {
        sites: 12,
        sampled: 3,
        compiled: 0,
        equivalent: 3,
        killed: 0,
        survivors: vec![],
        ..MutationStats::default()
    };
    let line = strength_words(&same).unwrap();
    assert_eq!(
        line,
        "How strong its test program is could not be measured: every small bug planted in \
         copies of its C built the very same machine code as the C, so no test could tell \
         them apart."
    );
    no_inner_words(&line);
    let mut app = with_strength("strength-same", Some(same));
    let screen = card_at_80(&mut app);
    show("card, every planted bug the same machine code", &screen);
    assert!(words(&screen).contains(&line), "{screen}");
}

/// A record from before the counts existed, a record of another test
/// program (out of date), and no counts at all: nothing said.
#[test]
fn an_old_or_out_of_date_record_says_nothing() {
    // Before the counts: the record has none.
    let mut old = record_changed(&app("strength-old"), |v| v.mutation = None);
    let u = old.snapshot.unit(PIECE).unwrap();
    assert_eq!(u.driver, crate::model::DriverState::Validated);
    assert_eq!(u.test_program_strength, None);
    let screen = card_at_80(&mut old);
    show("card, a record from before the counts", &screen);
    let all = words(&screen);
    assert!(all.contains("Its test program migration"), "{all}");
    assert!(!all.contains("small bug"), "{all}");
    assert!(!all.contains("could not be measured"), "{all}");
    // The record is of another test program: not the one in place, so
    // its counts are not said (the test program reads out of date).
    let stale = record_changed(&app("strength-stale"), |v| {
        v.inputs.driver = "blake3:another".into()
    });
    let u = stale.snapshot.unit(PIECE).unwrap();
    assert_eq!(u.driver, crate::model::DriverState::Stale);
    assert_eq!(u.test_program_strength, None);
    // A record that failed: no counts either.
    let red = record_changed(&app("strength-red"), |v| v.green = false);
    assert_eq!(
        red.snapshot.unit(PIECE).unwrap().test_program_strength,
        None
    );
}

/// A record measured before 2026-12-19 (24 bugs drawn whatever was thrown
/// out, none planted in `#if` code) is read as it is: its count still
/// counts, the card says what it is and how to measure it again. A record
/// measured today's way says nothing more.
#[test]
fn a_count_made_the_old_way_is_said_as_such() {
    let mut app = app("strength-old-way");
    let u = app.snapshot.unit(PIECE).unwrap();
    assert_eq!(u.driver, crate::model::DriverState::Validated);
    assert!(u.test_program_strength.is_some());
    assert!(u.test_program_measured_the_old_way);
    let old = crate::explain::old_measure_words(PIECE);
    assert_eq!(
        old,
        "That was counted before bugs were also planted inside #if blocks and drawn until 24 \
         changed the machine code; it still counts. `harness gen-driver u-lib \
         --measure-again`, run in a terminal, measures it again."
    );
    let screen = card_at_80(&mut app);
    show("card, counted the old way", &screen);
    let all = words(&screen);
    let at_count = all.find("Its test program caught all 23").unwrap();
    let at_old = all.find(&old).unwrap_or_else(|| panic!("{all}"));
    assert!(at_count < at_old, "{all}");
    let mut new = record_changed(&app, |v| {
        v.inputs.toolchain.insert(
            0,
            harness_core::driver::PLANTED_IN_IF_CODE_TOOLCHAIN_ENTRY.to_string(),
        )
    });
    let u = new.snapshot.unit(PIECE).unwrap();
    assert!(u.test_program_strength.is_some());
    assert!(!u.test_program_measured_the_old_way);
    let all = words(&card_at_80(&mut new));
    assert!(all.contains("Its test program caught all 23"), "{all}");
    assert!(!all.contains("#if"), "{all}");
}

/// A piece in Rust whose test program's check does not count any more, and
/// measuring it again is what clears it: the piece's Next line and the tool
/// row say so whole at 80 columns, Space opens the act's dialog, and the
/// command asks no model.
#[test]
fn a_check_that_no_longer_counts_is_measured_again_from_here() {
    use crate::app::{Act, Mode, Purpose};
    use crate::menu::Action;
    let mut app = record_changed(&app("strength-again"), |v| {
        v.inputs.unit_source = "blake3:other".into()
    });
    app.select(Selection::Unit(PIECE.into()));
    let next = app.unit_advice(0).expect("a Next line");
    assert_eq!(
        next.text,
        "Measure its test program again — no model is asked"
    );
    assert_eq!(next.action, Some(Action::Act(Act::MeasureTestProgram)));
    let screen = text(&render(&mut app, 80, 24));
    show("the piece's row, its test program out of date", &screen);
    let all = words(&screen);
    assert!(all.contains("needs attention"), "{screen}");
    for line in screen.lines() {
        assert!(!line.contains("--measure-again"), "{screen}");
    }
    app.select(Selection::Project);
    let tool = app.next_step().expect("a Next step");
    assert_eq!(
        tool.text,
        "u-lib needs attention: its test program is out of date — Measure it again"
    );
    let screen = text(&render(&mut app, 80, 24));
    show("the tool row, one test program out of date", &screen);
    // Space on the piece asks once, saying what it runs and writes.
    app.select(Selection::Unit(PIECE.into()));
    render(&mut app, 80, 24);
    key(&mut app, ' ');
    let Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode);
    };
    let Purpose::Act(p) = &c.purpose else {
        panic!("{:?}", c.purpose);
    };
    assert_eq!(p.act, Act::MeasureTestProgram);
    assert!(!p.act.model());
    let argv: Vec<String> = (p.argv.iter())
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(argv[2..5], ["gen-driver", PIECE, "--measure-again"]);
    let screen = text(&render(&mut app, 80, 24));
    show("its dialog", &screen);
    let all = words(&screen);
    assert!(all.contains("Measure u-lib's test program again?"), "{all}");
    assert!(all.contains("asks no model and changes no code"), "{all}");
    code(&mut app, KeyCode::Esc);
}

/// How strong its test program is could not be measured, by the harness's
/// fault: every list shows the piece as one that needs attention, its menu
/// tries again, and nothing waits for it, since the person cannot clear it:
/// it counts as in Rust and the next step is not about it.
#[test]
fn a_piece_that_could_not_be_measured_asks_for_attention_and_holds_nothing_up() {
    use crate::app::{Act, Mode};
    let first = app("strength-not-measured");
    let before = first.next_step();
    let (stats, _) = harness_core::driver::not_measurable(
        "the strength of its test program could not be measured: the harness could not read \
         src/a.c",
    );
    let mut app = record_changed(&first, |v| v.mutation = Some(stats));
    let info = &app.files.units[0];
    assert!(info.not_measured && info.state.in_rust(), "{info:?}");
    assert_eq!(app.next_step(), before);
    let label = ("⚠", "needs attention".to_string());
    assert_eq!(app.node_label(&Selection::Unit(PIECE.into())), label);
    let file = app.snapshot.units[0].unit.files[0].clone();
    assert_eq!(app.node_label(&Selection::File(file)), label);
    assert_eq!(crate::explain::piece_counts(&app).1, 1);

    app.select(Selection::Project);
    let screen = text(&render(&mut app, 100, 50));
    show("the summary, one test program not measured", &screen);
    let all = words(&screen);
    assert!(all.contains("Needs attention:"), "{screen}");
    assert!(
        all.contains("how strong its test program is could not be measured, by a fault"),
        "{screen}"
    );
    app.select(Selection::Unit(PIECE.into()));
    let screen = text(&render(&mut app, 100, 30));
    show("its row and its lines", &screen);
    assert!(
        words(&screen).contains("needs attention: how strong its test program is"),
        "{screen}"
    );
    let card = words(&card_at_80(&mut app));
    assert!(
        card.contains("How strong its test program is could not be measured: the harness could")
            && card.contains("Measure its test program again, on its menu, tries once more"),
        "{card}"
    );

    // Its menu has the act.
    app.select(Selection::Unit(PIECE.into()));
    app.open_menu();
    let Mode::Menu(menu) = &app.mode else {
        panic!("{:?}", app.mode);
    };
    assert!(
        (menu.items.iter())
            .any(|i| i.label.contains(Act::MeasureTestProgram.label()) && i.greyed.is_none()),
        "{:?}",
        menu.items
    );
    code(&mut app, KeyCode::Esc);
    // What a measure that can be made would do is said before it is.
    let p = app
        .act_argv(Act::MeasureTestProgram, Some(PIECE), None, None)
        .unwrap();
    let card = app.act_words(&p).1.join(" ");
    assert!(
        card.contains("nothing changes. If it can and the test program does not pass, its check"),
        "{card}"
    );
    let dialog = app.dialog_words(&p).1.join(" ");
    assert!(
        dialog.ends_with("and it does not pass, its check stops counting."),
        "{dialog}"
    );
    app.ask(p);
    show("its dialog", &text(&render(&mut app, 80, 24)));
}

/// The runs of its newest measure did not end in time: its card says so, with
/// the command that measures again, its menu has it, and the piece stays as it
/// was, in Rust and with every act.
#[test]
fn a_measure_that_did_not_end_is_said_and_holds_nothing_up() {
    use crate::app::{Act, Mode};
    let first = app("measure-not-ended");
    let ledger = Ledger::new(&first.config.target);
    let record = DriverValidation::load(&ledger.driver_validation_path(PIECE)).unwrap();
    let seen = harness_core::did_not_end::DidNotEnd {
        check: "determinism".into(),
        of: 2,
        not_ended: 1,
        secs: 60,
        not_started: 0,
        compiler: false,
    };
    let before = (
        first.files.units[0].state.clone(),
        first.next_step(),
        first.snapshot.units[0].no_new_rust(),
    );
    harness_core::did_not_end::Note::keep(&ledger, PIECE, &record.inputs, &seen, 60).unwrap();
    let mut app = app_of_path(&first.config.target);
    let after = (
        app.files.units[0].state.clone(),
        app.next_step(),
        app.snapshot.units[0].no_new_rust(),
    );
    assert_eq!(after, before);
    let card = words(&card_at_80(&mut app));
    assert!(
        card.contains("About its test program in its last measure (")
            && card
                .contains("1 of 2 runs did not end within 60 seconds, which a busy machine does")
            && card.contains("its earlier check still counts; measure it again:")
            && card.contains("--measure-again"),
        "{card}"
    );
    app.select(Selection::Unit(PIECE.into()));
    app.open_menu();
    let Mode::Menu(menu) = &app.mode else {
        panic!("{:?}", app.mode);
    };
    assert!(
        (menu.items.iter())
            .any(|i| i.label.contains(Act::MeasureTestProgram.label()) && i.greyed.is_none()),
        "{:?}",
        menu.items
    );
}

/// That record is a note, never a pass: no act that makes, accepts or
/// changes the piece's Rust is offered on it, and each says why; a real
/// measure that did not pass, made since, takes the note's place.
#[test]
fn a_piece_that_could_not_be_measured_keeps_its_rust_as_it_is() {
    use crate::app::Act;
    let mut app = app("strength-note");
    let id = app.snapshot.units[0].attempts[0].record.id.clone();
    let tries = |app: &App| {
        [Act::Accept, Act::Modify, Act::Retry]
            .map(|act| app.act_argv(act, Some(PIECE), Some(&id), Some("n")))
            .map(|r| r.err())
    };
    app.select(Selection::Unit(PIECE.into()));
    // (Retry has a refusal of its own on this try.)
    assert_eq!(tries(&app)[..2], [None, None]);
    let seed = |app: &App| {
        let unit = &app.snapshot.units[0];
        app.seed_in_use(unit, unit.in_use.as_ref().expect("its Rust is in use"))
    };
    assert!(seed(&app).is_ok());
    assert!(app.hand_edit_target().is_ok());
    let (nothing, _) = harness_core::driver::not_measurable("why");
    let mut app = record_changed(&app, |v| v.mutation = Some(nothing));
    app.select(Selection::Unit(PIECE.into()));
    let refused = |app: &App, why: &str| {
        let why = Some(why.to_string());
        assert_eq!(tries(app), [why.clone(), why.clone(), why.clone()]);
        assert_eq!(app.hand_edit_target().err(), why);
        assert_eq!(seed(app).err(), why, "Make it faster, and a revision");
    };
    refused(
        &app,
        "how strong its test program is could not be measured, so its Rust stays as it is — \
         Measure its test program again first",
    );
    assert!(app.snapshot.units[0].changed_try().is_none());

    let ledger = Ledger::new(&app.config.target);
    let mut red = DriverValidation::load(&ledger.driver_validation_path(PIECE)).unwrap();
    red.green = false;
    (red.inputs.toolchain).push(harness_core::memory_checker::COMPARED_ENTRY.to_string());
    red.mutation = Some(stats(1, 24, vec![]));
    red.store(&ledger.driver_measure_path(PIECE)).unwrap();
    let mut app = app_of_path(&app.config.target);
    assert!(!app.files.units[0].not_measured);
    app.select(Selection::Unit(PIECE.into()));
    refused(
        &app,
        "its test program is out of date, so its Rust stays as it is — see its card (i) first",
    );
    let next = app.unit_advice(0).expect("a Next line");
    assert_eq!(
        next.text,
        "press i: its card says what to do about its test program"
    );
    // The check of other C than today's: measuring it clears it.
    let mut app = record_changed(&crate::app::tests::app("strength-note-other"), |v| {
        v.inputs.unit_source = "blake3:other".into()
    });
    app.select(Selection::Unit(PIECE.into()));
    refused(
        &app,
        "its test program is out of date, so its Rust stays as it is — Measure its test program \
         again first",
    );
}

/// The same for a plan written as version 2, which one that holds a part of
/// a file too large for one question is: the cockpit reads and offers what
/// it does for version 1.
#[test]
fn a_plan_with_parts_of_a_cut_file_offers_the_measure_too() {
    let first = app("strength-plan-two");
    let path = Ledger::new(&first.config.target).plan_path();
    let plan = std::fs::read_to_string(&path).unwrap();
    assert_eq!(plan.matches("schema_version = 1").count(), 1);
    let text = plan.replace("schema_version = 1", "schema_version = 2");
    std::fs::write(&path, text).unwrap();
    let app = record_changed(&first, |v| v.inputs.unit_source = "blake3:other".into());
    let next = app.unit_advice(0).expect("a Next line");
    assert_eq!(
        next.action,
        Some(crate::menu::Action::Act(
            crate::app::Act::MeasureTestProgram
        ))
    );
}

/// Measured again and not passed: no act of the cockpit clears it, so the
/// line sends to the card, and the card says the commands whole.
#[test]
fn a_test_program_only_a_terminal_mends_says_so_on_the_card() {
    let mut app = record_changed(&app("strength-terminal"), |v| v.green = false);
    app.select(Selection::Unit(PIECE.into()));
    let next = app.unit_advice(0).expect("a Next line");
    assert_eq!(
        next.text,
        "press i: its card says what to do about its test program"
    );
    assert_eq!(next.action, None);
    let screen = text(&render(&mut app, 80, 24));
    show("the piece's row, a terminal only", &screen);
    let screen = card_at_80(&mut app);
    show("card, a terminal only", &screen);
    let all = words(&screen);
    assert!(
        all.contains("its test program is out of date: its last check did not pass")
            && all.contains("What to do, in a terminal: `harness gen-driver u-lib --promote")
            && all.contains("asks for a new one."),
        "{all}"
    );
}

/// A piece whose C is a part of a file that changed since the harness cut
/// it: the plan mends it while nobody worked on the parts; else its card
/// says what to do, whole.
#[test]
fn a_part_of_a_changed_file_says_what_mends_it() {
    let of = |kept: bool, scan_first: bool| harness_core::cut::PartOutOfDate {
        why: "its C is a part of src/big.c, and that file changed since it was cut".into(),
        way_out: "put it back as it was, or `harness plan --cut-again src/big.c` cuts it as it \
                  is now"
            .into(),
        kept,
        scan_first,
    };
    let mut app = app("part-out-of-date");
    let mut show_kept = |kept: bool, scan_first: bool| {
        app.snapshot.units[0].report.part_out_of_date = Some(of(kept, scan_first));
        app.files = crate::files::build(&app.snapshot, &app.walk);
        let next = app.unit_advice(0).expect("a Next line");
        let all = words(&card_at_80(&mut app));
        assert!(
            all.contains("its C is a part of src/big.c, and that file changed since it was cut"),
            "{all}"
        );
        assert_eq!(
            all.contains("What to do put it back as it was, or"),
            kept,
            "{all}"
        );
        next
    };
    let plan = crate::menu::Action::Act(crate::app::Act::Plan);
    let next = show_kept(false, false);
    assert_eq!(next.action, Some(plan));
    assert_eq!(next.text, "Refresh the plan: the parts are written again");
    let next = show_kept(true, false);
    assert_eq!(next.action, None);
    assert_eq!(next.text, "press i: its card says what to do about its C");
    // Work on it, and only what it is compiled with changed, the scan too.
    let scan = crate::menu::Action::Act(crate::app::Act::Scan);
    let next = show_kept(false, true);
    assert_eq!(next.action, Some(scan.clone()));
    assert_eq!(
        next.text,
        "Scan the project again, then refresh the plan: it checks the parts again"
    );

    // A part that is missing is changed since the scan too, and a scan would
    // stop at it: the project's Next line says what the part needs.
    let missing = harness_core::cut::PartOutOfDate {
        why: "its C is a part of src/big.c, and a part of that file is missing or was changed"
            .into(),
        way_out: "`harness plan` writes the parts again, from src/big.c itself".into(),
        kept: false,
        scan_first: false,
    };
    app.snapshot.facts_state.as_mut().expect("scanned").stale = 1;
    let next = app.next_step().expect("a Next line");
    assert_eq!(next.action, Some(scan));
    app.snapshot.units[0].report.part_out_of_date = Some(missing.clone());
    let next = app.next_step().expect("a Next line");
    assert_eq!(next.text, format!("{PIECE}: {}", missing.words()));
    let plan = crate::menu::Action::Act(crate::app::Act::Plan);
    assert_eq!(next.action, Some(plan.clone()));
    // The file's own row too.
    let file = app.snapshot.units[0].unit.files[0].clone();
    app.files = crate::files::build(&app.snapshot, &app.walk);
    let next = app.advice(&Selection::File(file)).expect("a Next line");
    assert_eq!(next.action, Some(plan));
}
