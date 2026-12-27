//! Tries and test programs the chat answers, or that wait for their answer:
//! the answer file they name, the drop an earlier chat left, a piece the chat
//! answers or that is being accepted, and the command line's way when the
//! chat is off.

use super::*;

/// With the chat off, the test-program step says in words that it needs
/// the chat, that the chat is off and the way out; the command for a
/// terminal is on the `i` card only, never on the line or the menu;
/// Space says the same sentence (the cold walk of 2026-12-15).
#[test]
fn with_the_chat_off_the_command_line_way_is_named() {
    let show = |what: &str, screen: &str| {
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── {what} ──\n{screen}");
        }
    };
    let mut app = app_of("targets/zopfli", "chat-off-way");
    app.chat_on = false;
    let sel = Selection::Unit("u-cache".into());
    app.select(sel.clone());
    let next = app.advice(&sel).unwrap();
    let words = "Make the test program — it needs the chat, and the chat is off — to use it, \
                     quit (q) and start the cockpit again without --no-chat";
    assert_eq!(next.text, words);
    assert_eq!(next.action, None);
    assert_eq!(next.terminal.as_deref(), Some("harness gen-driver u-cache"));
    let screen = text(&render(&mut app, 80, 30));
    show("chat off: the piece's Next line at 80 columns", &screen);
    assert!(!screen.contains("harness gen-driver"), "{screen}");
    // The card: the sentence, then the command in one place.
    let card = crate::explain::explain(&app, &sel).card;
    let at = card
        .iter()
        .position(|l| l.starts_with("Next: Make the test program"))
        .expect("the Next line on the card");
    assert_eq!(
        card[at + 1],
        format!(
            "{}harness gen-driver u-cache",
            crate::explain::TERMINAL_LEAD
        ),
        "{card:#?}"
    );
    crate::app::tests::key(&mut app, 'i');
    let shown = text(&render(&mut app, 80, 30));
    show("chat off: the piece's card at 80 columns", &shown);
    assert!(shown.contains("harness gen-driver u-cache"), "{shown}");
    app.mode = Mode::Normal;
    app.notice = None;
    // Space: the same sentence, nothing run.
    let command = app.space();
    assert_eq!(command, crate::app::Command::None);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    assert_eq!(app.notice.as_ref().map(|n| n.text.as_str()), Some(words));
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    let make = m
        .items
        .iter()
        .find(|i| i.label == "Make the test program — ask in chat")
        .unwrap();
    assert_eq!(
        make.greyed.as_deref(),
        Some(crate::app::faster::CHAT_OFF_WAY)
    );
}

/// Fix pass, item 3: an attempt the command line left waiting is the
/// unit's state, and its Next names the answer file — never a new try.
#[test]
fn a_unit_whose_try_waits_says_so_and_names_its_answer_file() {
    let mut app = app("waiting-try");
    let target = app.config.target.clone();
    let edit = |rel: &str, f: &dyn Fn(String) -> String| {
        let p = target.join(rel);
        std::fs::write(&p, f(std::fs::read_to_string(&p).unwrap())).unwrap();
    };
    edit("migration/plan.toml", &|s| {
        s.replace("status = \"verified\"", "status = \"pending\"")
    });
    std::fs::remove_dir_all(target.join("migration/units/u-lib/u_lib_rs")).unwrap();
    std::fs::remove_file(target.join("migration/units/u-lib/oracle-latest.json")).unwrap();
    let rec = target.join(format!(
        "migration/units/u-lib/attempts/{PROVENANCE}/attempt.json"
    ));
    edit(&rec.to_string_lossy(), &|s| {
        // Asked after the try that was accepted once.
        s.replace(
            "\"outcome\": \"green\"",
            "\"outcome\": \"in-progress\", \"step\": 2",
        )
    });
    let traces = target.join("migration/units/u-lib/traces");
    std::fs::create_dir_all(&traces).unwrap();
    std::fs::write(traces.join("0badcafe.request.json"), "{}").unwrap();
    crate::app::asks::tests::test_program_checked_today(&target, "u-lib");
    assert!(app.reload(true));
    assert_eq!(app.files.units[0].state, UnitState::Waiting);
    app.select(Selection::Unit("u-lib".into()));
    let next = app.advice(&app.selection.clone()).unwrap();
    // The facts, no command's name: the answer is written in its file,
    // or the try dropped and asked again here (Space: its dialog).
    assert_eq!(next.text, crate::next::COMMAND_LINE_WAITS_NEXT);
    assert!(
        next.card
            .as_deref()
            .is_some_and(|c| c.contains("0badcafe.response.json")),
        "{:?}",
        next.card
    );
    assert_eq!(next.action, Some(crate::menu::Action::Act(Act::DropTry)));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("⚑ u-lib waiting for your answer"),
        "{screen}"
    );
    // At 80 columns: the line, no command's name on it.
    let narrow = text(&render(&mut app, 80, 30));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── a try the command line left waiting, 80 columns ──\n{narrow}");
    }
    assert!(
        narrow.contains("Next: A try started on the command line"),
        "{narrow}"
    );
    assert!(!narrow.contains("migrate command"), "{narrow}");
    // The card: the line, then where the answer goes and the command
    // to run again there.
    let card = crate::explain::explain(&app, &app.selection.clone()).card;
    let at = card
        .iter()
        .position(|l| l.starts_with("Next: A try started on the command line"))
        .expect("the Next line on the card");
    assert_eq!(
        card[at + 1],
        "Its answer goes in migration/units/u-lib/traces/0badcafe.response.json: write it \
             there, then run the same migrate command again in the terminal where it was started."
    );
    crate::app::tests::key(&mut app, 'i');
    let shown = text(&render(&mut app, 80, 30));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── its card, 80 columns ──\n{shown}");
    }
    app.mode = Mode::Normal;
    // Space: the Drop dialog, never a silent deletion.
    app.space();
    let Mode::Dialog(c) = &app.mode else {
        panic!("the Drop dialog: {:?}", app.mode)
    };
    assert_eq!(c.title, "Drop u-lib's waiting try?");
    let dialog = text(&render(&mut app, 80, 30));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── Space: the Drop dialog, 80 columns ──\n{dialog}");
    }
    app.mode = Mode::Normal;
    assert!(app
        .next_step()
        .unwrap()
        .text
        .starts_with("u-lib waits for your answer"));
}

/// The same try as a chat asked for it: its record carries the chat's
/// label and its request waits under the chat's own traces folder.
fn chat_left_try(app: &App, unit: &str, id: &str) {
    waiting_try(app, unit, id, false);
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let dir = harness_core::attempts::attempt_dir(&ledger, unit, id);
    let mut record = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
    record.requester = Some(harness_core::attempts::REQUESTER_CHAT.into());
    record.schema_version = harness_core::attempts::schema_version_for(Some("chat"));
    record.store(&dir).unwrap();
    let traces = ledger.unit_dir(unit).join("traces");
    let chat = traces.join(harness_core::attempts::CHAT_TRACES);
    std::fs::create_dir_all(&chat).unwrap();
    // Posed after its record was written, as a try's question is: an
    // older request is not the try's (`harness_core::waiting`).
    std::fs::remove_file(traces.join("0badf00d.request.json")).unwrap();
    std::fs::write(chat.join("0badf00d.request.json"), "{}").unwrap();
}

/// The person's screen of 2026-12-11 (u-houdini_html_u after a run
/// whose chat ended its reply first, the cockpit started again): a try
/// a chat asked for and left has no answer the person could write, so
/// its Next step names no file and no command — it offers the try's
/// Drop dialog, and Space opens it. Read at 80 columns.
#[test]
fn a_try_an_earlier_chat_left_offers_its_drop_not_a_file() {
    let mut app = app_of("targets/zopfli", "chat-left-try");
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    let id = "a-0000000000e1";
    chat_left_try(&app, "u-cache", id);
    assert!(app.reload(true));
    let unit = Selection::Unit("u-cache".into());
    app.select(unit.clone());
    let next = app.advice(&unit).unwrap();
    assert_eq!(next.text, crate::next::LEFT_BY_A_CHAT_NEXT);
    assert_eq!(next.action, Some(crate::menu::Action::Act(Act::DropTry)));
    let screen = text(&render(&mut app, 80, 40));
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = flat.replace("│ │", "").replace("││", "");
    assert!(
        flat.contains("Next: Drop the try an earlier chat left unfinished"),
        "{screen}"
    );
    assert!(!screen.contains("response.json"), "{screen}");
    assert!(!screen.contains("migrate command"), "{screen}");
    // The try's own row says the same.
    let sel = Selection::Attempt("u-cache".into(), id.into());
    assert_eq!(
        app.advice(&sel).unwrap().text,
        crate::next::LEFT_BY_A_CHAT_NEXT
    );
    // Space on the piece opens the Drop dialog of that try.
    app.select(unit);
    app.space();
    let Mode::Dialog(c) = &app.mode else {
        panic!("the Drop dialog")
    };
    assert_eq!(c.title, "Drop u-cache's waiting try?");
}

/// The screens of the person's run (u-lz4frame, both kinds of try):
/// while the cockpit's chat answers a piece's open hand-off, every
/// place that names the piece says the chat is answering — the tree
/// row, the View's title, the state line, the Next step, the hint line
/// and the chat's About line — and the View names no answer file and no
/// command; once the chat's turn is over (or a Stop is ending it), the
/// question is the person's again and today's words come back.
#[test]
fn a_piece_the_chat_answers_says_so_everywhere() {
    for (driver, id) in [(false, "a-0000000000c1"), (true, "d-0000000000c1")] {
        let tag = if driver {
            "chat-answers-d"
        } else {
            "chat-answers-a"
        };
        let tmp = crate::testutil::TmpDir::new(tag);
        let mut app = app_of("targets/zopfli", tag);
        waiting_try(&app, "u-cache", id, driver);
        assert!(app.reload(true));
        app.chat_on = true;
        app.chat_column = true;
        app.chat.test_live(&tmp.0, "claude-opus-5-5");
        let gen = app.chat.gen;
        app.asks.table.insert(
            id.into(),
            crate::app::asks::HandOff {
                key: "0badf00d".into(),
                gen,
                act: "Make u-cache's test program".into(),
                turn: Some(1),
                unit: "u-cache".into(),
            },
        );
        app.select(Selection::Unit("u-cache".into()));
        let kind = if driver { "test program" } else { "Rust" };
        // The chat is in its turn: the chat's words, everywhere.
        assert!(app.chat_answering("u-cache"), "{kind}");
        let screen = text(&render(&mut app, 200, 50));
        for want in [
            "⚑ u-cache",
            "u-cache · the chat is answering",
            "⚑ u-cache the chat is answering",
            "Next: The chat is answering — nothing to do; Ctrl-C in the chat stops it",
            "the chat is answering its question.",
            "About: the piece u-cache (the chat is answering)",
        ] {
            assert!(screen.contains(want), "{kind}: {want}:\n{screen}");
        }
        assert!(
            !screen.contains("waiting for your answer"),
            "{kind}:\n{screen}"
        );
        // The View alone (the chat's own column folded: its greeting
        // names "migrate this" as an example).
        app.chat_column = false;
        let alone = text(&render(&mut app, 200, 50));
        app.chat_column = true;
        assert!(!alone.contains("Chat —"), "{kind}:\n{alone}");
        let view = app.pane_next(&app.selection).unwrap().text;
        for never in [".response.json", "gen-driver", "migrate"] {
            assert!(!view.contains(never), "{kind}: {never}: {view}");
            assert!(!alone.contains(never), "{kind}: {never}:\n{alone}");
        }
        // The project's Next step never sends the person to it, nor to
        // a new try beside it.
        let root = app.next_step().unwrap().text;
        assert!(
            root.starts_with("the chat is answering u-cache's question — nothing to do"),
            "{kind}: {root}"
        );
        // The try's own row says the same (a test program's try has no
        // row of its own in the tree).
        let (_, word) = app.node_label(&Selection::Attempt("u-cache".into(), id.into()));
        if !driver {
            assert!(word.starts_with("the chat is answering"), "{word}");
        }
        // A Stop on its way: no longer the chat's to promise.
        app.chat.stop();
        assert!(!app.chat_answering("u-cache"), "{kind}: stopping");
        // The turn over, the question still open: the person's again,
        // with today's words.
        app.chat.turn = false;
        assert!(!app.chat_answering("u-cache"), "{kind}: turn over");
        let screen = text(&render(&mut app, 200, 50));
        assert!(
            !screen.contains("the chat is answering"),
            "{kind}:\n{screen}"
        );
        assert!(
            screen.contains("⚑ u-cache waiting for your answer"),
            "{kind}:\n{screen}"
        );
        assert!(
            screen.contains("a try stopped to wait for your answer."),
            "{kind}:\n{screen}"
        );
        assert!(
            screen.contains("About: the piece u-cache (waiting for your answer)"),
            "{kind}:\n{screen}"
        );
        let advice = app.pane_next(&app.selection).unwrap();
        let next = advice.text;
        let command = if driver { "gen-driver" } else { "migrate" };
        assert_eq!(next, crate::next::COMMAND_LINE_WAITS_NEXT, "{kind}");
        assert!(
            advice
                .card
                .is_some_and(|c| c.contains("0badf00d.response.json")
                    && c.contains(&format!("the same {command} command again"))),
            "{kind}"
        );
        let (_, word) = app.node_label(&Selection::Attempt("u-cache".into(), id.into()));
        if !driver {
            assert!(word.starts_with("waiting for your answer"), "{word}");
        }
        let root = app.next_step().unwrap().text;
        assert!(
            root.starts_with("u-cache waits for your answer"),
            "{kind}: {root}"
        );
    }
}

/// The person's run (u-lz4io, an Accept over accepted Rust): for the
/// seconds a live Accept holds the ledger and the piece's verdict and
/// status disagree, the piece is being accepted — its row, the View's
/// header and its card say so, nothing says it needs attention, the
/// harness's own command is not on screen, the tool's Next line sends
/// the person nowhere, and the acts that change it wait, saying why.
#[test]
fn a_piece_being_accepted_is_no_false_alarm() {
    let mut app = app_of("targets/zopfli", "busy-accept");
    let id = "u001-katajainen";
    let (before, before_done, _) = crate::explain::piece_counts(&app);
    use crate::menu::Action;
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    // Mid-Accept: the verdict written, the status not yet.
    let plan = ledger.plan_path();
    let saved = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(
        &plan,
        saved.replacen("status = \"verified\"", "status = \"pending\"", 1),
    )
    .unwrap();
    std::fs::write(
        ledger.lock_path(),
        format!(
            "{{\"pid\":{},\"command\":\"promote {id} a-75060e53adfc\",\
                 \"started\":\"2026-11-29T00:00:00Z\"}}\n",
            std::process::id()
        ),
    )
    .unwrap();
    assert!(app.reload(true));
    app.refresh_holder();
    let u = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == id)
        .unwrap();
    assert!(app.snapshot.units[u].report.write_in_flight.is_some());
    assert_eq!(
        app.files.units[u].state,
        UnitState::Busy(files::Busy::Accepting {
            attempt: "a-75060e53adfc".into()
        })
    );
    // Not counted as needing attention, nor done; it can move.
    assert_eq!(app.files.rollup("").attention, 0);
    assert_eq!(app.files.rollup("").migrated, 0);
    let (pieces, done, _) = crate::explain::piece_counts(&app);
    assert_eq!((pieces, done), (before, before_done - 1));
    // The tool's Next line: what is happening, nowhere to go.
    let next = app.next_step().unwrap();
    assert_eq!(next.text, format!("{id} is being accepted — nothing to do"));
    assert_eq!(next.action, None);
    app.select(Selection::Unit(id.into()));
    let screen = text(&render(&mut app, 200, 50));
    for want in [
        format!("… {id}"),
        format!(
            "… {id} being accepted — try a-7506 is checked before it becomes this piece's Rust"
        ),
        "Next: Nothing to do — wait a few seconds for it to finish".into(),
    ] {
        assert!(screen.contains(&want), "{want}:\n{screen}");
    }
    for never in ["⚠", "needs attention", "promote", "being written by"] {
        assert!(!screen.contains(never), "{never}:\n{screen}");
    }
    // The tree's row word.
    let (_, word) = app.node_label(&Selection::Unit(id.into()));
    assert_eq!(word, "being accepted");
    // The tool's summary: its Next line on screen, no alarm.
    app.select(Selection::Project);
    let summary = text(&render(&mut app, 200, 50));
    assert!(
        summary.contains(&format!("{id} is being accepted — nothing to do")),
        "{summary}"
    );
    assert!(!summary.contains("needs attention"), "{summary}");
    assert!(!summary.contains("⚠"), "{summary}");
    assert!(!summary.contains("promote"), "{summary}");
    // Its card.
    let card = crate::explain::explain(&app, &Selection::Unit(id.into())).card;
    assert!(
        card.contains(
            &"Now: it is being accepted — its new Rust is in place and the check result is \
                  being written; this takes a few seconds."
                .to_string()
        ),
        "{card:#?}"
    );
    assert!(!card.iter().any(|l| l.contains("promote")), "{card:#?}");
    // Its menu: what would change it waits, in the state's own words.
    app.select(Selection::Unit(id.into()));
    let items = app.menu_items();
    let recheck = items
        .iter()
        .find(|i| i.action == Action::Act(Act::Verify))
        .expect("Re-check is offered");
    assert_eq!(
        recheck.greyed.as_deref(),
        Some("it is being accepted — wait for that to finish")
    );
    for it in items.iter().filter(|i| {
        matches!(
            i.action,
            Action::Act(_) | Action::Migrate | Action::GenDriver | Action::ChooseAttempt(_)
        )
    }) {
        assert_eq!(
            it.greyed.as_deref(),
            Some("it is being accepted — wait for that to finish"),
            "{}",
            it.label
        );
    }
    // Once it is done (the lock gone, the status written): itself again.
    std::fs::remove_file(ledger.lock_path()).unwrap();
    std::fs::write(&plan, &saved).unwrap();
    assert!(app.reload(true));
    assert!(matches!(
        app.files.units[u].state,
        UnitState::Migrated(_) | UnitState::OriginUnknown
    ));
}

/// The whole-journey check, item 7: a test program waiting for its
/// answer is a waiting piece — the mark, the words, its answer file
/// and the command to run again — at the test program's stage.
#[test]
fn a_test_program_waiting_for_its_answer_shows() {
    let mut app = app_of("targets/zopfli", "driver-waits");
    waiting_try(&app, "u-cache", "d-000000000001", true);
    assert!(app.reload(true));
    let u = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-cache")
        .unwrap();
    assert_eq!(app.files.units[u].state, UnitState::Waiting);
    assert_eq!(
        crate::journey::unit_stage(&app.snapshot.units[u], &app.files.units[u].state),
        Some(6)
    );
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("⚑ u-cache"), "{screen}");
    assert!(screen.contains("waiting for your answer"), "{screen}");
    assert!(!screen.contains("◇ u-cache"), "{screen}");
    let next = app.advice(&app.selection).unwrap();
    assert_eq!(next.text, crate::next::COMMAND_LINE_WAITS_NEXT);
    assert!(
        next.card
            .as_deref()
            .is_some_and(|c| c.contains("driver-traces/0badf00d.response.json")
                && c.contains("the same gen-driver command")),
        "{:?}",
        next.card
    );
}

/// The whole-journey check, item 6: a Rust try that waits says the
/// piece's waiting sentence on its own row and card — never "it has not
/// finished", never "in 0 turns" — and the card ends with the pane's
/// Next line (item 12).
#[test]
fn a_waiting_try_says_its_answer_file() {
    let mut app = app_of("targets/zopfli", "try-waits");
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    let id = "a-000000000001";
    waiting_try(&app, "u-cache", id, false);
    assert!(app.reload(true));
    let sel = Selection::Attempt("u-cache".into(), id.into());
    app.select(sel.clone());
    let next = app.advice(&sel).unwrap();
    assert_eq!(next.text, crate::next::COMMAND_LINE_WAITS_NEXT);
    assert!(
        next.card
            .as_deref()
            .is_some_and(|c| c.contains("traces/0badf00d.response.json")),
        "{:?}",
        next.card
    );
    let card = crate::explain::explain(&app, &sel).card;
    assert!(!card.iter().any(|l| l.contains("0 turns")), "{card:?}");
    // The pane's Next line, then the card's own line under it.
    let line = app.pane_next(&sel).unwrap().line();
    assert!(card.iter().any(|l| l.starts_with(&line)), "{card:?}");
    assert!(
        card.last()
            .is_some_and(|l| l.contains("the same migrate command again")),
        "{card:?}"
    );
    let screen = text(&render(&mut app, 160, 40));
    assert!(!screen.contains("has not finished"), "{screen}");
}
