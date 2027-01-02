//! Ways out: every Next line has a step Space can do (a difference with
//! nothing to compare, a test program's hand-off, a try that has not
//! finished), an answer cut short says what to do, and the card's
//! terminal command carries the cockpit's own provider. Each drawn at 80
//! columns; `RUHARNESS_SHOW_DRAWINGS=1` prints them.

use super::*;

/// The card's command for a terminal carries the provider the cockpit
/// was started with (its first `--provider`, as Modify passes it), so a
/// person with a model provider of their own can paste it and have
/// their model answer; started without one (the hand-off), it stays as
/// it was.
#[test]
fn the_cards_command_carries_the_cockpits_own_provider() {
    let show = |what: &str, screen: &str| {
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── {what} ──\n{screen}");
        }
    };
    let mut app = app_of("targets/zopfli", "chat-off-provider");
    app.chat_on = false;
    let sel = Selection::Unit("u-cache".into());
    app.select(sel.clone());
    // The default: the hand-off, no provider named.
    assert_eq!(app.config.providers, ["external"]);
    assert_eq!(
        app.advice(&sel).unwrap().terminal.as_deref(),
        Some("harness gen-driver u-cache")
    );
    // Started with --provider my-gateway (and the hand-off after it).
    app.config.providers = vec!["my-gateway".into(), "external".into()];
    assert_eq!(
        app.advice(&sel).unwrap().terminal.as_deref(),
        Some("harness gen-driver u-cache --provider my-gateway")
    );
    assert_eq!(
        app.command_line_way("migrate", "u-cache"),
        "harness migrate u-cache --no-promote --provider my-gateway"
    );
    let screen = text(&render(&mut app, 80, 30));
    assert!(!screen.contains("--provider"), "{screen}");
    let card = crate::explain::explain(&app, &sel).card;
    assert!(
        card.contains(&format!(
            "{}harness gen-driver u-cache --provider my-gateway",
            crate::explain::TERMINAL_LEAD
        )),
        "{card:#?}"
    );
    crate::app::tests::key(&mut app, 'i');
    let shown = text(&render(&mut app, 80, 30));
    show(
        "chat off, started with a provider: the piece's card",
        &shown,
    );
    assert!(shown.contains("my-gateway"), "{shown}");
}

/// zopfli, its piece [`DIFFERS`] behaving differently on a workload whose
/// outputs were not kept; how its Rust was made is not recorded.
pub(super) fn differs_with_nothing_to_compare(tag: &str) -> App {
    use harness_core::perf::results as res;
    let app = app_of("targets/zopfli", tag);
    let app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let id = DIFFERS;
    let path = res::unit_path(&perf, id);
    let mut file = res::read_unit(&path, id).unwrap().unwrap();
    let r = &mut file.rows[0];
    r.outcome = "behaves-differently".into();
    r.c = None;
    r.other = None;
    r.runs = None;
    r.short = None;
    r.platform_metrics = None;
    r.std = None;
    r.first_difference = Some(res::Difference {
        stream: "stdout".into(),
        c_len: 18,
        other_len: 16,
        offset: 14,
        c_end: "exit 0".into(),
        other_end: "exit 0".into(),
        over_cap: false,
        kept: Vec::new(),
    });
    res::write_unit(&path, &file).unwrap();
    crate::app::tests::app_of_path(&root)
}

/// The piece of [`differs_with_nothing_to_compare`].
const DIFFERS: &str = "u001-katajainen";

/// A unit row that behaves differently on a workload whose outputs were
/// not kept (nothing to Compare): the Next line offers the cockpit's own
/// way to change its Rust, on the try in use — Modify a model's Rust
/// with a note (Space goes to that try and opens the note), Hand edit
/// the person's own; a Rust whose making is not recorded only says so.
#[test]
fn a_difference_with_nothing_to_compare_offers_to_change_the_rust() {
    let id = DIFFERS;
    let mut app = differs_with_nothing_to_compare("speed-differs-change");
    let unit = Selection::Unit(id.into());
    app.select(unit.clone());
    // Its Rust's making not recorded (the fixture): the line says so,
    // as before — the card says the command line's way.
    let next = app.advice(&unit).unwrap();
    assert_eq!(
        next.text,
        "with its Rust the program behaves differently on a workload — change its Rust as \
         said below"
    );
    assert!(!next.has_step());
    // A model's Rust (the pipeline's try a-ef81857896e5 in use): Modify
    // it with a note, on that try.
    let try_id = "a-ef81857896e5";
    let u = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == id)
        .unwrap();
    app.snapshot.units[u].provenance = crate::model::ProvenanceView::Pipeline(try_id.into());
    let next = app.advice(&unit).unwrap();
    assert_eq!(
        next.text,
        "with its Rust the program behaves differently on a workload — Modify a-ef81 with a \
         note to change its Rust"
    );
    assert_eq!(next.action, Some(crate::menu::Action::Modify));
    let at = Selection::Attempt(id.into(), try_id.into());
    assert_eq!(next.at.as_ref(), Some(&at));
    // The try's own row says the same, and Space takes it there.
    assert_eq!(app.advice(&at).unwrap().text, next.text);
    let screen = text(&render(&mut app, 80, 30));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── a difference, nothing to compare: the piece, 80 columns ──\n{screen}");
    }
    assert!(
        screen.contains("Next: With its Rust the program behaves differently on"),
        "{screen}"
    );
    app.focus = Focus::Files;
    app.space();
    assert_eq!(app.selection, at);
    match &app.mode {
        Mode::Note { unit, attempt, .. } => {
            assert_eq!(unit, id);
            assert_eq!(attempt, try_id);
        }
        other => panic!(
            "the note of Modify: {other:?} ({:?})",
            app.notice.as_ref().map(|n| &n.text)
        ),
    }
    let note = text(&render(&mut app, 80, 30));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── Space: Modify's note, 80 columns ──\n{note}");
    }
    app.mode = Mode::Normal;
    // The person's own Rust (a hand edit in use, in the two files a
    // hand edit stages): Hand edit it.
    app.select(unit.clone());
    let dir = app.snapshot.units[u].crate_dir.clone().unwrap();
    for f in ["src/logic.rs", "src/ffi.rs"] {
        std::fs::write(dir.join(f), "").unwrap();
    }
    app.snapshot.units[u].provenance = crate::model::ProvenanceView::Human {
        attempt: try_id.into(),
        origin: try_id.into(),
    };
    let next = app.advice(&unit).unwrap();
    assert_eq!(
        next.text,
        "with its Rust the program behaves differently on a workload — Hand edit its Rust to \
         change it"
    );
    assert_eq!(next.action, Some(crate::menu::Action::HandEdit));
    assert_eq!(next.at.as_ref(), Some(&at));
}

/// A try with no question found (it may still be running elsewhere):
/// Space goes to it and opens its menu, which offers to drop it (and
/// Retry, when it may be asked again); a test program's try, which has
/// no row, opens the piece's menu, which offers the same.
#[test]
fn a_try_that_has_not_finished_leads_to_its_menu() {
    let show = |what: &str, screen: &str| {
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── {what} ──\n{screen}");
        }
    };
    let mut app = app_of("targets/zopfli", "try-unfinished");
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    let id = "a-000000000001";
    waiting_try(&app, "u-cache", id, false);
    let traces = harness_core::ledger::Ledger::new(&app.config.target)
        .unit_dir("u-cache")
        .join("traces");
    std::fs::remove_file(traces.join("0badf00d.request.json")).unwrap();
    assert!(app.reload(true));
    let unit = Selection::Unit("u-cache".into());
    app.select(unit.clone());
    let next = app.advice(&unit).unwrap();
    assert_eq!(
        next.text,
        "try a-0000 has not finished — it may still be running elsewhere; its menu offers to \
         drop it"
    );
    let at = Selection::Attempt("u-cache".into(), id.into());
    assert_eq!(next.at.as_ref(), Some(&at));
    assert!(next.choice);
    // The judge could say nothing of its answer: kept, never offered to be
    // dropped, and the card says why.
    let (id, answer) = keep_answer(&app, "u-cache", id, "the C alone\nprints otherwise");
    let at = Selection::Attempt("u-cache".into(), id.clone());
    let dir = traces.parent().unwrap().join("attempts").join(&id);
    assert!(app.reload(true));
    let kept = app.advice(&unit).unwrap();
    assert_eq!(
        kept.text,
        "its Rust is kept, not judged yet: `i` says what stands in the way; once that is done, \
         `harness migrate u-cache --provider ollama-openai --model llama3.2-1b-32k` in a \
         terminal judges it, and asks a model only if the judge says no to it"
    );
    assert_eq!(kept.card.as_deref(), Some("the C alone prints otherwise"));
    // Of C that was changed since, it waits for nothing: the piece reads as
    // one whose next try asks anew.
    let mut record = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
    let today = std::mem::replace(&mut record.unit_source, "blake3:older".into());
    record.store(&dir).unwrap();
    assert!(app.reload(true));
    let of_u_cache = |app: &App| {
        let i = (app.snapshot.units.iter()).position(|u| u.unit.id == "u-cache");
        app.files.units[i.unwrap()].state.clone()
    };
    assert_eq!(of_u_cache(&app), crate::files::UnitState::RustTried);
    app.select(at.clone());
    let screen = text(&render(&mut app, 120, 40));
    assert!(
        screen.contains("not judged, and its C changed since"),
        "{screen}"
    );
    app.select(unit.clone());
    record.unit_source = today;
    record.store(&dir).unwrap();
    assert!(app.reload(true));
    assert_eq!(of_u_cache(&app), crate::files::UnitState::Kept);
    // The model answered and nobody judged it (its run was cut short while it
    // did): never offered to be dropped, which would throw the answer away.
    let note = dir.join(harness_core::not_judged::NOT_JUDGED_FILE);
    let aside = dir.join("aside.json");
    std::fs::rename(&note, &aside).unwrap();
    // The same of a model that is connected, whose answers are in a folder of
    // the try's own.
    let mut record = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
    let own = harness_core::waiting::traces_dir(&app.config.ledger(), &record);
    std::fs::create_dir_all(own.join(&id)).unwrap();
    for ext in ["request", "response"] {
        let name = format!("{}.{ext}.json", answer.request);
        std::fs::copy(own.join(&name), own.join(&id).join(&name)).unwrap();
    }
    for kind in ["openai", harness_core::attempts::EXTERNAL_KIND] {
        record.provider_kind = kind.into();
        record.store(&dir).unwrap();
        assert!(app.reload(true));
        let unjudged = app.advice(&unit).unwrap();
        assert_eq!(
            unjudged.text,
            format!(
            "try {} has an answer nobody judged yet — unless it still runs elsewhere, `harness \
             migrate u-cache --provider ollama-openai --model llama3.2-1b-32k` in a terminal \
             judges it, and asks a model only if the judge says no to it",
            &id[..6]
        )
        );
        assert_eq!(unjudged.at.as_ref(), Some(&at));
    }
    std::fs::rename(&aside, &note).unwrap();
    assert!(app.reload(true));
    // Judged since: the note is moved away, and no screen shows its reason.
    record.turns.push(harness_core::attempts::Turn {
        kind: "translate".into(),
        result: "oracle".into(),
        request_key: answer.request.clone(),
        response_hash: answer.response_hash.clone(),
        input_tokens: None,
        output_tokens: None,
    });
    record.store(&dir).unwrap();
    let ledger = app.config.ledger();
    harness_core::not_judged::settle(&ledger, "u-cache", &dir, &answer, false).unwrap();
    assert!(app.reload(true));
    let judged = app.advice(&unit).unwrap();
    assert!(
        judged.text == next.text.replace("a-0000", &id[..6])
            && judged.card.is_none_or(|c| !c.contains("prints otherwise")),
        "{}",
        judged.text
    );
    show(
        "an unfinished try: the piece, 80 columns",
        &text(&render(&mut app, 80, 30)),
    );
    app.focus = Focus::Files;
    app.space();
    assert_eq!(app.selection, at);
    let Mode::Menu(m) = &app.mode else {
        panic!("its menu: {:?}", app.mode)
    };
    let labels: Vec<&str> = m.items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels.contains(&"Drop the waiting try"), "{labels:?}");
    show(
        "Space: the try's menu, 80 columns",
        &text(&render(&mut app, 80, 30)),
    );
    app.mode = Mode::Normal;
    // A test program's try: no row of its own — the piece's menu.
    let mut app = app_of("targets/zopfli", "driver-unfinished");
    waiting_try(&app, "u-cache", "d-000000000001", true);
    let traces = harness_core::ledger::Ledger::new(&app.config.target)
        .unit_dir("u-cache")
        .join("driver-traces");
    std::fs::remove_file(traces.join("0badf00d.request.json")).unwrap();
    assert!(app.reload(true));
    app.select(unit.clone());
    let next = app.advice(&unit).unwrap();
    assert_eq!(
        next.text,
        "a try has not finished — it may still be running elsewhere; the piece's menu offers \
         to drop it"
    );
    app.focus = Focus::Files;
    app.space();
    let Mode::Menu(m) = &app.mode else {
        panic!("the piece's menu: {:?}", app.mode)
    };
    assert!(
        m.items
            .iter()
            .any(|i| i.action == crate::menu::Action::Act(Act::DropTry)),
        "{:?}",
        m.items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
}

/// A test program's hand-off this cockpit posed, waiting for the answer
/// the person writes in its file: Space asks for the test program
/// again, on that piece (its menu's item, which types the request into
/// the chat).
#[test]
fn a_test_programs_hand_off_here_is_asked_again_with_space() {
    let tmp = crate::testutil::TmpDir::new("driver-awaits-here");
    let mut app = app_of("targets/zopfli", "driver-awaits-here");
    let id = "d-000000000001";
    waiting_try(&app, "u-cache", id, true);
    assert!(app.reload(true));
    app.chat_on = true;
    app.chat.test_live(&tmp.0, "claude-opus-5-5");
    app.chat.turn = false;
    let file = harness_core::ledger::Ledger::new(&app.config.target)
        .unit_dir("u-cache")
        .join("driver-traces/0badf00d.response.json");
    app.awaiting.push(crate::app::Awaiting {
        attempt: Some(id.into()),
        path: file,
        argv: Vec::new(),
        label: "Make the test program".into(),
        resume_hint: String::new(),
        response_present: false,
    });
    let unit = Selection::Unit("u-cache".into());
    app.select(unit.clone());
    let next = app.advice(&unit).unwrap();
    assert!(
        next.text.starts_with("waiting for your answer: ")
            && next
                .text
                .contains("write the reply there, then Make the test program again"),
        "{}",
        next.text
    );
    assert_eq!(next.action, Some(crate::menu::Action::GenDriver));
    let screen = text(&render(&mut app, 80, 30));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── a test program's hand-off posed here, 80 columns ──\n{screen}");
    }
    app.focus = Focus::Files;
    app.space();
    assert_eq!(app.chat.input.text, "Make the test program for u-cache");
    assert_eq!(app.focus, Focus::Chat);
}

/// A model's answer cut short at its reply limit: the command line's
/// sentence (the setting, the file, a value to try) is kept for its try
/// when it ends here; the bottom line says it in plain words and that
/// the card says what to do; the try's card and the piece's card say
/// the sentence; the try's Next line offers Retry.
#[test]
fn an_answer_cut_short_says_what_to_raise_on_the_card() {
    use std::os::unix::process::ExitStatusExt;
    let show = |what: &str, screen: &str| {
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── {what} ──\n{screen}");
        }
    };
    let mut app = app_of("targets/zopfli", "cut-short");
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    let id = "a-00000000c0de";
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let seed = app
        .snapshot
        .unit("u001-katajainen")
        .and_then(|u| u.attempts.first())
        .expect("u001's try")
        .record
        .clone();
    let record = harness_core::attempts::AttemptRecord {
        id: id.into(),
        unit: "u-cache".into(),
        outcome: "truncated".into(),
        provider: "anthropic".into(),
        provider_kind: "anthropic".into(),
        promoted: false,
        seeded_from: None,
        steer_note: None,
        requester: None,
        ..seed
    };
    let dir = harness_core::attempts::attempt_dir(&ledger, "u-cache", id);
    std::fs::create_dir_all(&dir).unwrap();
    record.store(&dir).unwrap();
    // The command that made it, as the cockpit reads it.
    let said = format!(
        "migrate: {} at the reply limit of 8,192 tokens (max_tokens): set max_tokens = 16384 under [llm] (or \
         [llm.migrate], for this stage alone) in harness.toml and run again, or answer \
         through the hand-off (--provider external), which has no such limit",
        harness_core::config::REPLY_CUT_SHORT
    );
    let p = crate::app::Pending {
        act: Act::Retry,
        argv: vec!["harness".into(), "--json".into(), "migrate".into()],
        label: "Retry a-0000".into(),
        unit: Some("u-cache".into()),
        attempt: None,
        cleanup: None,
        expect_attempt: None,
        note: None,
        shown_digest: None,
        chat: None,
        stdin: None,
        accept: None,
    };
    app.on_spawned(&p);
    for line in [
        format!(r#"{{"k":"message","text":"migrate: u-cache attempt {id} -> TRUNCATED"}}"#),
        serde_json::json!({"k": "message", "text": said}).to_string(),
        format!(
            r#"{{"k":"attempt","unit":"u-cache","id":"{id}","outcome":"truncated","provider":"anthropic","model":"m","promoted":false,"promotion":"not promoted: not green"}}"#
        ),
        r#"{"k":"result","exit":3}"#.to_string(),
    ] {
        app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
            &line,
        )));
    }
    let _ = app.on_child_exit(std::process::ExitStatus::from_raw(3 << 8));
    assert!(app.reload(true));
    let last = app.last.clone().unwrap_or_default();
    assert!(
        last.starts_with(
            "Retry a-0000 — the model's answer was cut short; the piece's card (i) says what to \
             do ("
        ),
        "{last}"
    );
    let sentence = said
        .strip_prefix("migrate: t")
        .map(|rest| format!("T{rest}"))
        .unwrap();
    assert_eq!(app.cut_short.get(id), Some(&sentence));
    // The bottom line, at 80 columns: plain words, no setting's name.
    let unit = Selection::Unit("u-cache".into());
    app.select(unit.clone());
    app.notice = None;
    let screen = text(&render(&mut app, 80, 30));
    show("an answer cut short: the bottom line, 80 columns", &screen);
    assert!(!screen.contains("max_tokens"), "{screen}");
    // The try: its Next line, and its card with the sentence.
    let at = Selection::Attempt("u-cache".into(), id.into());
    let next = app.advice(&at).unwrap();
    assert_eq!(
        next.text,
        "the model's answer was cut short — its card (i) says what to do; then Retry it"
    );
    assert_eq!(next.action, Some(crate::menu::Action::Act(Act::Retry)));
    let card = crate::explain::explain(&app, &at).card;
    assert!(card.contains(&sentence), "{card:#?}");
    app.select(at.clone());
    crate::app::tests::key(&mut app, 'i');
    show(
        "an answer cut short: the try's card, 80 columns",
        &text(&render(&mut app, 80, 30)),
    );
    app.mode = Mode::Normal;
    // The piece's card: its last try, in the sentence.
    let card = crate::explain::explain(&app, &unit).card;
    assert!(
        card.contains(&format!(
            "Its last try (a-0000): {}",
            said.strip_prefix("migrate: ").unwrap()
        )),
        "{card:#?}"
    );
    app.select(unit.clone());
    crate::app::tests::key(&mut app, 'i');
    show(
        "an answer cut short: the piece's card, 80 columns",
        &text(&render(&mut app, 80, 30)),
    );
    app.mode = Mode::Normal;
    // Not kept (a try another session made): the words, then where
    // the setting is.
    app.cut_short.clear();
    let card = crate::explain::explain(&app, &unit).card;
    assert!(
        card.contains(&format!(
            "Its last try (a-0000): {}.",
            crate::app::CUT_SHORT_WORDS
        )),
        "{card:#?}"
    );
    assert_eq!(
        app.cut_short_card(&record, false),
        "Its length limit is the setting max_tokens under [llm] (or [llm.migrate], for this \
         stage alone) in harness.toml: raise it, then ask again."
    );
    // The same of an answer that was handed off: no limit was real, so none
    // is to be raised. The card and the Next line name the one way that
    // touches this piece alone: the try's own command with --retry; never a
    // setting, never Modify (there is no Rust to start from).
    let handed_off = harness_core::attempts::AttemptRecord {
        provider: "external".into(),
        provider_kind: "external".into(),
        model: "m".into(),
        ..record
    };
    handed_off.store(&dir).unwrap();
    assert!(app.reload(true));
    // The command line's own sentence is a terminal's: not shown here.
    app.cut_short.insert(id.into(), "Not this.".into());
    let again = "run `harness migrate u-cache --retry --provider external --model m` in a terminal";
    let anew = format!(
        "It stops before its end, or whoever wrote it says so. No reply limit cut it: a \
         handed-off answer has none. To ask again, {again}: the cut answer is put aside, kept \
         with its try, and no other piece's question changes."
    );
    for selected in [&at, &unit] {
        let card = crate::explain::explain(&app, selected).card;
        assert!(card.contains(&anew), "{card:#?}");
        assert!(
            !card
                .iter()
                .any(|l| l.contains("raise it") || l.contains("max_tokens") || l == "Not this."),
            "{card:#?}"
        );
    }
    let next = app.advice(&at).unwrap();
    assert_eq!(
        next.text,
        format!("the model's answer was cut short — {again}")
    );
    assert_eq!(next.action, None);
    app.select(at.clone());
    crate::app::tests::key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 30));
    show(
        "a handed-off answer cut short: its card, 80 columns",
        &screen,
    );
    app.mode = Mode::Normal;

    // An answer an older harness cut off for its count is whole: the card
    // says so, with the count and where it is.
    // What is done with it: judged, whatever the words of its question and
    // the test program are by now; asked anew once the piece's C is another.
    let traces = harness_core::waiting::traces_dir(&ledger, &handed_off);
    std::fs::create_dir_all(&traces).unwrap();
    let judged =
        format!("To have it judged, {again}, which asks a model only if the judge says no to it.");
    let asked_anew = format!(
        "What it was asked about has changed since, so this answer is not judged any more, and \
         stays where it is. To ask the question of today, {again}."
    );
    let now = app.snapshot.unit("u-cache").unwrap();
    let now = now.attempts.iter().find(|a| a.record.id == id).unwrap();
    assert!(!now.bound, "the try is another piece's, of another C");
    let ctx = harness_core::TargetContext::load(&app.config.target).unwrap();
    let facts = harness_core::facts::Facts::load(&ledger.facts_path()).unwrap();
    let plan = harness_core::Plan::load(&ledger.plan_path()).unwrap();
    let piece = plan.units.iter().find(|u| u.id == "u-cache").unwrap();
    let lookup = harness_core::deps::Lookup::new(&plan);
    let now = harness_core::test_program::Now::read(&ctx, &facts, &lookup, piece).unwrap();
    let another = String::from("another");
    for (what, driver, source, then) in [
        ("judged", &now.driver, &now.unit_source, &judged),
        ("another test program", &another, &now.unit_source, &judged),
        (
            "another C",
            &now.driver,
            &handed_off.unit_source,
            &asked_anew,
        ),
    ] {
        let request = harness_core::traits::CompletionRequest {
            model: "m".into(),
            system: "words of an earlier day".into(),
            user: "translate".into(),
            max_tokens: 16_384,
        };
        let key = harness_core::traces::request_key(&request).unwrap();
        let reply = "src/logic.rs\n```rust\nfn a() {}\n```\n";
        let write = |ext: &str, text: String| {
            std::fs::write(traces.join(format!("{key}.{ext}.json")), text).unwrap();
        };
        write("request", serde_json::to_string(&request).unwrap());
        let answer = serde_json::json!({
            "text": reply, "input_tokens": 9, "output_tokens": 21_000, "stop_reason": "end_turn",
        });
        write("response", answer.to_string());
        let mut counted = handed_off.clone();
        counted.unit_source = source.clone();
        counted.driver = driver.clone();
        counted.turns.truncate(1);
        counted.turns[0].request_key = key.clone();
        counted.turns[0].response_hash = harness_core::hash::bytes_hash(reply.as_bytes());
        counted.store(&dir).unwrap();
        assert!(app.reload(true));
        let card = crate::explain::explain(&app, &at).card;
        let whole = format!(
            "An earlier harness cut it off, for its count of 21000 tokens at a limit of 16384, \
             and never judged it. The answer itself looks whole: it is in \
             migration/units/u-cache/traces/{key}.response.json. {then}"
        );
        assert!(card.contains(&whole), "{what}: {card:#?}");
        show(&format!("an answer cut off for its count: {what}"), &whole);
    }
}

/// The words of a question changed before anybody answered it: the older try
/// waits for nothing, and says so on its row and in the piece's list of them;
/// the piece waits on the newer one alone.
#[test]
fn a_question_that_was_replaced_is_not_waited_for() {
    let mut app = app_of("targets/zopfli", "try-replaced");
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    let id = "a-000000000001";
    waiting_try(&app, "u-cache", id, false);
    let (older, answer) = keep_answer(&app, "u-cache", id, "x");
    let ledger = app.config.ledger();
    let dir = harness_core::attempts::attempt_dir(&ledger, "u-cache", &older);
    std::fs::remove_file(dir.join(harness_core::not_judged::NOT_JUDGED_FILE)).unwrap();
    let mut record = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
    let traces = harness_core::waiting::traces_dir(&ledger, &record);
    std::fs::remove_file(traces.join(format!("{}.response.json", answer.request))).unwrap();
    (record.step, record.began) = (1, 1);
    record.store(&dir).unwrap();
    assert!(app.reload(true));
    let waits = |app: &App| {
        let unit = app.snapshot.unit("u-cache").unwrap();
        let ids = unit.waiting.iter().map(|w| w.record.id.clone());
        ids.collect::<Vec<_>>()
    };
    assert_eq!(waits(&app), vec![older.clone()]);

    let newer = "a-ffffffffffff";
    (record.id, record.step, record.began) = (newer.into(), 2, 2);
    record.awaiting = Some("0badf00d".into());
    let dir = harness_core::attempts::attempt_dir(&ledger, "u-cache", newer);
    std::fs::create_dir_all(&dir).unwrap();
    record.store(&dir).unwrap();
    assert!(app.reload(true));
    assert_eq!(waits(&app), [newer]);
    let words = "its question was replaced by a newer one; an answer to it would still be judged";
    let at = Selection::Attempt("u-cache".into(), older.clone());
    let next = app.advice(&at).unwrap();
    assert_eq!((next.text.as_str(), next.action), (words, None));
    app.select(at);
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains(&format!("– {}", &older[..6])), "{screen}");
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 200, 60));
    assert!(
        screen.contains("1 unfinished, 1 that nothing waits for"),
        "{screen}"
    );
}
