//! The fixes from the newcomer walk (docs/COCKPIT-WRAPPER-DESIGN.md §9.8,
//! "As built (d)"): what a person new to the cockpit hesitated over, each
//! numbered fix's screen or words. The rest of the fixes are checked where
//! their screens already are (the Speed, budget, map, project, Space and
//! word tests).

use super::*;
use crate::menu::Action;

const U: &str = "u001-katajainen";

/// Fixes 1 and 17: a Speed row shows the C's time it was compared with;
/// with the keys in the View, moving to a row opens its full sentence
/// right under it — in sight on a short screen, where the sentence at the
/// end of the View fell below the pane.
#[test]
fn a_speed_rows_full_words_open_under_it() {
    let mut app = write_speed_results(&app_of("targets/zopfli", "newcomer-speed-row"), false);
    app.select(Selection::Speed);
    let screen = text(&render(&mut app, 160, 30));
    assert!(
        screen.contains("CPU 1.29 s against 1.22 s · 12.4 MB · slower 6.2 % (5.6–6.8 %)"),
        "{screen}"
    );
    assert!(screen.contains("Move to a row (Tab, then ↓)") || screen.contains("↓ more"));
    let at = app
        .links
        .iter()
        .rposition(|s| *s == Selection::Unit(U.into()))
        .expect("u001's row");
    app.focus = Focus::View;
    app.link = Some(at);
    app.view_follow = true;
    let screen = text(&render(&mut app, 160, 30));
    assert!(
        screen.contains(&format!("{U} on ")),
        "the full sentence:\n{screen}"
    );
    assert!(screen.contains("measured on "), "{screen}");
}

/// Fix 4: a piece the plan set aside says so in the same words on its row,
/// its step line and its card, with the plan's reason.
#[test]
fn a_piece_set_aside_says_why_in_one_set_of_words() {
    let base = app_of("targets/zopfli", "newcomer-set-aside");
    let plan = base.config.target.join("migration/plan.toml");
    let text_was = std::fs::read_to_string(&plan).unwrap();
    let from = "id = \"u-cache\"\nstatus = \"pending\"";
    assert!(text_was.contains(from), "{text_was}");
    std::fs::write(
        &plan,
        text_was.replace(from, "id = \"u-cache\"\nstatus = \"blocked\""),
    )
    .unwrap();
    let mut app = crate::app::tests::app_of_path(&base.config.target);
    app.select(Selection::Unit("u-cache".into()));
    let why = crate::files::set_aside_reason(&app.snapshot, "u-cache");
    assert_eq!(why, "the plan no longer makes it a piece");
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("⊘ u-cache"), "{screen}");
    assert!(screen.contains("set aside"), "{screen}");
    assert!(!screen.contains("blocked"), "{screen}");
    assert!(!screen.contains("holds main"), "{screen}");
    assert!(
        app.journey()
            .long()
            .ends_with(&format!("this piece is set aside — {why}")),
        "{}",
        app.journey().long()
    );
    let card = crate::explain::explain(&app, &Selection::Unit("u-cache".into())).card;
    assert!(
        card.contains(&format!("Now: it is set aside — {why}.")),
        "{card:#?}"
    );
}

/// Fix 11: the end state says what is true, and the pieces that stay in C.
#[test]
fn the_end_state_says_every_piece_that_can_move_is_in_rust() {
    let app = app_of("targets/zopfli", "newcomer-done");
    let stay = crate::explain::piece_counts(&app).2;
    let done = app.tool_done();
    assert!(
        done.starts_with("Nothing to do — every piece that can move is in Rust and checked"),
        "{done}"
    );
    match stay {
        0 => assert!(!done.contains("stay"), "{done}"),
        1 => assert!(
            done.ends_with("; 1 stays in C (i on it says why)"),
            "{done}"
        ),
        n => assert!(
            done.ends_with(&format!("; {n} stay in C (i on each says why)")),
            "{done}"
        ),
    }
}

/// Fix 14: Space on a step that is a choice opens the menu, said first.
#[test]
fn space_on_a_choice_says_so_first() {
    let mut app = write_speed_results(&app_of("targets/zopfli", "newcomer-choice"), false);
    app.select(Selection::Unit(U.into()));
    let next = app.pane_next(&app.selection.clone()).unwrap();
    assert!(next.choice, "a choice: {next:?}");
    key(&mut app, ' ');
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu: {:?}", app.mode)
    };
    let first = m.note.first().cloned().unwrap_or_default();
    assert!(
        first == crate::app::SPACE_CHOICE || first == crate::app::SPACE_CHOICES,
        "{first}"
    );
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains(&first), "{screen}");
}

/// Fix 15: the budget picker says where the program is now, when measured.
#[test]
fn the_budget_picker_says_where_the_program_is_now() {
    let mut app = write_speed_results(&app_of("targets/zopfli", "newcomer-picker"), false);
    // The program as it stands slower: u001's own row stands for it.
    let row = app.speed.units[0].rows[0].clone();
    assert_eq!(row.words.answer, "slower");
    app.speed.program_rows = vec![row];
    app.open_budget_picker();
    let Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(
        m.note,
        [
            "The program is 6.2 % slower than the C now (on big-text).",
            "How much slower than the C may the Rust be?",
        ]
    );
}

/// Fix 16: a piece slower than the C, not accepted, within the budget says
/// so on its card.
#[test]
fn a_slower_piece_within_the_budget_says_so() {
    let app = write_speed_results(&app_of("targets/zopfli", "newcomer-within"), false);
    let app = super::speed_budget::with_budget(
        &app,
        &harness_core::perf::budget::Budget {
            percent: Some(10),
            accepted: Vec::new(),
        },
    );
    let line = crate::explain::within_budget_words(&app, U);
    // Within only when the program's every reading is within.
    let within = app.speed.assessment.as_ref().is_some_and(|a| {
        !a.workloads.is_empty()
            && a.workloads
                .iter()
                .all(|w| w.reading == harness_core::perf::budget::Reading::Within)
    });
    if within {
        assert_eq!(
            line.as_deref(),
            Some("Its speed: 6.2 % slower on big-text — within your budget of 10 %")
        );
        let card = crate::explain::explain(&app, &Selection::Unit(U.into())).card;
        assert!(
            card.iter()
                .any(|l| l.starts_with("Its speed: 6.2 % slower")),
            "{card:#?}"
        );
    } else {
        assert_eq!(line, None);
    }
}

/// Fix 19: going back to an earlier Rust says Go back on the button and in
/// the result line, and names the try by its short id.
#[test]
fn going_back_is_named_go_back() {
    let mut app = app("newcomer-go-back");
    let unit = app.snapshot.units[0].clone();
    let Some(earlier) = unit.attempts.iter().find(|a| unit.earlier_rust(a)) else {
        // The fixture has no earlier Rust: nothing to go back to.
        return;
    };
    let short = crate::model::short_id(&earlier.record.id);
    let p = app
        .act_argv(
            Act::Accept,
            Some(&unit.unit.id),
            Some(&earlier.record.id),
            None,
        )
        .expect("offered");
    assert_eq!(p.label, format!("Go back to {short}"));
    app.ask(p);
    let Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(c.dialog.buttons[1].label, "Go back");
    code(&mut app, KeyCode::Esc);
    let notice = app
        .notice
        .as_ref()
        .map(|n| n.text.clone())
        .unwrap_or_default();
    assert_eq!(notice, format!("Go back to {short}: not run"));
}

/// An earlier Rust, or a changed one, that does what waits for the person's
/// yes is not put in place: its item is greyed with the reason, which holds
/// the way out, and no Next step offers it.
#[test]
fn a_rust_that_waits_for_a_yes_is_not_gone_back_to() {
    let base = write_speed_results(&app_of("targets/zopfli", "newcomer-waits"), false);
    let faster = super::make_faster::FASTER;
    for (promoted, label) in [(true, "Go back to"), (false, "Accept")] {
        let app = super::make_faster::add_try(&base, faster, "green", true, promoted);
        let accept = |app: &crate::app::App| {
            app.act_argv(Act::Accept, Some(U), Some(faster), None)
                .map(|p| p.label)
        };
        let offered = accept(&app).expect("offered");
        assert!(offered.starts_with(label), "{offered}");
        let changed = |app: &App| app.snapshot.unit(U).unwrap().changed_try().is_some();
        assert_eq!(changed(&app), !promoted);

        // Its C reads a variable, as a scan records it, and so does this
        // try's Rust; the Rust in use does not.
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let facts_were = std::fs::read(ledger.facts_path()).unwrap();
        let mut facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
        facts.refs.push(harness_core::facts::RefRecord {
            from: "ZopfliLengthLimitedCodeLengths".into(),
            file: "src/zopfli/katajainen.c".into(),
            to: "getenv".into(),
            refkind: "call".into(),
            resolved: false,
        });
        facts.store(&ledger.facts_path()).unwrap();
        let dir = harness_core::attempts::attempt_dir(&ledger, U, faster);
        let rust = "extern \"C\" {\n    fn getenv(name: *const i8) -> *mut i8;\n}\n";
        std::fs::write(dir.join("candidate/src/reads.rs"), rust).unwrap();
        let mut app = super::make_faster::reread(&app);
        let why = accept(&app).expect_err("it waits");
        let short = crate::model::short_id(faster);
        assert!(
            why.starts_with(&format!(
                "try {short} cannot be accepted: its Rust reads the program's environment \
                 (`getenv` at reads.rs:2), as its C does (getenv), and you have not allowed it. `harness allow {U} environment"
            )),
            "{why}"
        );
        assert!(!changed(&app));
        app.select(Selection::Attempt(U.into(), faster.into()));
        let greyed = (app.menu_items().into_iter())
            .find(|i| i.action == Action::Act(Act::Accept))
            .and_then(|i| i.greyed);
        assert_eq!(greyed, Some(why));
        std::fs::write(ledger.facts_path(), facts_were).unwrap();
    }
}

/// Fix 20: a try that is not the one in use shows no speed or acceptance
/// lines of the piece's.
#[test]
fn a_try_not_in_use_shows_no_speed_of_the_pieces() {
    let base = write_speed_results(&app_of("targets/zopfli", "newcomer-try-speed"), false);
    let mut app =
        super::make_faster::add_try(&base, super::make_faster::FASTER, "green", true, false);
    app.select(Selection::Unit(U.into()));
    let piece = text(&render(&mut app, 160, 60));
    assert!(piece.contains("Speed: slower 6.2 % on big-text"), "{piece}");
    app.select(Selection::Attempt(
        U.into(),
        super::make_faster::FASTER.into(),
    ));
    let tried = text(&render(&mut app, 160, 60));
    assert!(
        !tried.contains("Speed: slower 6.2 % on big-text"),
        "{tried}"
    );
    assert!(!tried.contains("Its speed:"), "{tried}");
}

/// Fix 8: a piece's tries newest first — by when each was made, a try made
/// from another before it — and the one in use marked `in use`.
#[test]
fn a_pieces_tries_are_newest_first() {
    let base = write_speed_results(&app_of("targets/zopfli", "newcomer-tries"), false);
    let app = super::make_faster::add_try(&base, super::make_faster::FASTER, "green", true, false);
    let u = app.snapshot.unit(U).unwrap();
    let order: Vec<&str> = u
        .tries_newest_first()
        .iter()
        .map(|a| a.record.id.as_str())
        .collect();
    assert_eq!(
        order.first(),
        Some(&super::make_faster::FASTER),
        "{order:?}"
    );
    let in_use: Vec<String> = u
        .attempts
        .iter()
        .filter(|a| crate::app::attempt_tags(u, a).iter().any(|t| t == "in use"))
        .map(|a| a.record.id.clone())
        .collect();
    assert_eq!(in_use.len(), 1, "{in_use:?}");
}

/// Fix 23: the Log's plain view says each check once and folds a
/// measurement's timed runs into one line; the raw view keeps every line.
#[test]
fn the_plain_log_says_each_check_once() {
    use crate::runlog::{Event, Kind, Tone};
    let ev = |words: &str| Event {
        t: std::time::SystemTime::UNIX_EPOCH,
        k: Kind::Command,
        piece: None,
        words: words.into(),
        raw: None,
        tone: Tone::Plain,
        raw_only: false,
    };
    let events = [
        ev("[check] symbol-set ✓ 1 exported symbol(s) match"),
        ev("verify: [PASS] symbol-set — 1 exported symbol(s) match"),
        ev("perf: the program as it stands on hc12-big — timed run 1 of 30…"),
        ev("perf: the program as it stands on hc12-big — timed run 3 of 30…"),
        ev("perf: the program as it stands on hc12-big — timed run 5 of 30…"),
        ev("perf: the program as it stands on hc9-big — timed run 1 of 30…"),
        ev("verify: u-lib GREEN — status set to verified"),
    ];
    let plain: Vec<&str> = plain_log(events.iter())
        .iter()
        .map(|e| e.words.as_str())
        .collect();
    assert_eq!(
        plain,
        [
            "[check] symbol-set ✓ 1 exported symbol(s) match",
            "perf: the program as it stands on hc12-big — timed run 5 of 30…",
            "perf: the program as it stands on hc9-big — timed run 1 of 30…",
            "verify: u-lib GREEN — status set to verified",
        ]
    );
}

/// Fix 18: with the chat off, Make it faster is greyed with the way to turn
/// the chat on and no command; `i` on an act in a menu shows that act's
/// card.
#[test]
fn make_faster_with_the_chat_off_and_its_card() {
    let mut app = super::make_faster::slower("newcomer-faster-off");
    app.chat_on = false;
    app.select(Selection::Unit(U.into()));
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!("{:?}", app.mode)
    };
    let Some(at) = m.items.iter().position(|i| i.action == Action::MakeFaster) else {
        // Not offered on this fixture's piece (its Rust no model's).
        return;
    };
    let it = m.items[at].clone();
    let why = it.greyed.clone().expect("greyed with the chat off");
    assert!(!why.contains("harness "), "{why}");
    assert!(why.starts_with("the chat is off"), "{why}");
    let line = menu_line(&it).unwrap();
    assert!(line.starts_with(&it.about), "{line}");
    assert!(line.ends_with(&why), "{line}");
    m.focus = at;
    key(&mut app, 'i');
    let Mode::Explain { title, .. } = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(title, &it.label);
}
