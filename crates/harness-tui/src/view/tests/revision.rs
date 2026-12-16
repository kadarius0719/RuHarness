//! Ask for a revision of this Rust (2026-12-15): on a finished piece whose
//! Rust in use holds something worth knowing that a revision can be asked
//! for (state kept per thread; memory kept only on a piece with the memory
//! grant, never alone elsewhere), its menu offers a
//! model item that asks in chat, as Make it faster does; the chat's `harness_steer`
//! with `worth_knowing: true` becomes `migrate <piece>
//! --steer-worth-knowing`, confirmed in words that say what is asked, of
//! which model, and that the Rust in use stays until the new try is
//! accepted. With the chat off it is greyed with the way to turn it on.
//! Drawn at 80 columns; `RUHARNESS_SHOW_DRAWINGS=1` prints the drawings.

use super::*;
use crate::app::faster::{CHAT_OFF_WAY, FASTER_HAND_EDITED};
use crate::app::revision::{Revision, REVISE};
use crate::menu::Action;
use crate::model::{InUse, NoInUse, ProvenanceView};
use harness_core::worth_knowing::notes;
use serde_json::json;

const U: &str = "u001-katajainen";
/// The try its Rust came from (in the read model, as Make it faster's
/// tests make it).
const IN_USE: &str = "a-ef81857896e5";
const MODEL: &str = "claude-opus-5-5";

fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

fn at(app: &App) -> usize {
    app.snapshot
        .units
        .iter()
        .position(|u| u.unit.id == U)
        .unwrap()
}

/// zopfli, its finished piece's Rust a model's and holding memory it never
/// gives back and state per thread (or nothing, `noted` false); the chat on
/// and ready.
fn noted(tag: &str, noted: bool) -> App {
    noted_with(
        tag,
        if noted {
            "thread_local! {}\n\nfn a() { Box::leak(Box::new(1)); }\n"
        } else {
            ""
        },
    )
}

/// zopfli, its finished piece's Rust a model's and holding what `logic`
/// holds, the piece without the memory grant (its C calls `malloc`, so the
/// read model gives it the grant: taken away here, as for a piece whose C
/// does not); the chat on and ready.
fn noted_with(tag: &str, logic: &str) -> App {
    noted_granted(tag, logic, false)
}

/// The same, the piece with the memory grant or without.
fn noted_granted(tag: &str, logic: &str, grant: bool) -> App {
    let mut app = app_of("targets/zopfli", tag);
    let i = at(&app);
    let u = &mut app.snapshot.units[i];
    u.in_use = Some(Ok(InUse {
        found: IN_USE.into(),
        sharing: vec![IN_USE.into()],
    }));
    u.provenance = ProvenanceView::Pipeline(IN_USE.into());
    u.worth_knowing = notes(&[("logic.rs".to_string(), logic.to_string())]);
    u.memory_grant = grant;
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    app.chat.model = Some(MODEL.into());
    app
}

fn revise_item(app: &mut App) -> Option<crate::menu::Item> {
    app.select(Selection::Unit(U.into()));
    app.menu_items()
        .into_iter()
        .find(|i| i.action == Action::Revise)
}

/// Offered only on a piece whose Rust holds something worth knowing, a
/// model item; choosing it types a plain sentence into the chat.
#[test]
fn the_revision_is_offered_and_asks_in_a_plain_sentence() {
    let mut app = noted("revise-offered", true);
    let it = revise_item(&mut app).expect("offered");
    assert_eq!(it.label, REVISE);
    assert_eq!(it.label, "Ask for a revision of this Rust — ask in chat");
    assert!(it.model);
    assert_eq!(it.greyed, None);
    assert_eq!(
        app.revision(app.snapshot.unit(U).unwrap()),
        Revision::Ready {
            from: IN_USE.into()
        }
    );
    // The menu at 80 columns.
    app.focus = crate::app::Focus::Files;
    app.open_menu();
    let screen = text(&render(&mut app, 80, 30));
    show("the piece's menu, chat on", &screen);
    assert!(
        screen.contains("Ask for a revision of this Rust"),
        "{screen}"
    );
    code(&mut app, KeyCode::Esc);
    app.chat_revise_item();
    assert_eq!(
        app.chat.input.take(),
        "Ask for a revision of u001-katajainen's Rust, from what is worth knowing of it."
    );
    assert_eq!(app.focus, crate::app::Focus::Chat);
    // Nothing worth knowing: not offered.
    let mut clean = noted("revise-clean", false);
    assert!(revise_item(&mut clean).is_none());
}

/// Memory alone: nothing a revision can be asked for, so the item is not
/// listed at all (nothing to refuse), while the Worth knowing line stays;
/// the chat's ask is refused with why. State per thread alone: offered.
#[test]
fn memory_alone_offers_no_revision() {
    let mut memory = noted_with("revise-memory", "fn a() { Box::leak(Box::new(1)); }\n");
    assert!(revise_item(&mut memory).is_none());
    assert_eq!(
        memory.revision(memory.snapshot.unit(U).unwrap()),
        Revision::NotOffered
    );
    memory.focus = crate::app::Focus::Files;
    memory.open_menu();
    let screen = text(&render(&mut memory, 80, 30));
    show("the piece's menu, memory alone", &screen);
    assert!(!screen.contains("Ask for a revision"), "{screen}");
    code(&mut memory, KeyCode::Esc);
    memory.focus = crate::app::Focus::View;
    let screen = text(&render(&mut memory, 80, 40));
    assert!(screen.contains("Worth knowing:"), "{screen}");
    assert_eq!(
        memory
            .chat_request(
                1,
                "r1",
                "harness_steer",
                &json!({"unit": U, "worth_knowing": true}),
                Some(MODEL)
            )
            .map(|r| r.words),
        Err(
            "u001-katajainen's Rust keeps some memory, and the tool asks for no revision of that \
             yet (under its rules the Rust cannot give memory back the way C does): there is no \
             revision to ask for"
                .to_string()
        )
    );
    let mut threads = noted_with("revise-threads", "thread_local! {}\n");
    let it = revise_item(&mut threads).expect("offered");
    assert_eq!(it.greyed, None);
    // Its dialog says nothing of memory.
    let r = threads
        .chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL),
        )
        .expect("accepted");
    let (_, body) = threads.dialog_words(&r.pending);
    assert_eq!(
        body[0],
        "A new try of u001-katajainen from a-ef81, asked to change what the judge cannot see: \
         it keeps some state per thread. With several threads at work at once, the revision \
         can run slower. The harness writes the note to the model; the outputs must stay the \
         same."
    );
}

/// What a revision changed, in the details (`c`) after it ends, the
/// caution whole when it no longer keeps memory: drawn at 80 columns.
#[test]
fn the_caution_reads_whole_in_the_details() {
    use std::os::unix::process::ExitStatusExt;
    let mut app = noted("revise-caution", true);
    let r = app
        .chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL),
        )
        .expect("accepted");
    let words = format!(
        "migrate: {}",
        harness_core::worth_knowing::revision_words(
            &app.snapshot.unit(U).unwrap().worth_knowing,
            &[],
            false
        )
        .unwrap()
    );
    app.on_spawned(&r.pending);
    app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
        &serde_json::to_string(&json!({"k": "message", "text": words})).unwrap(),
    )));
    app.on_child_exit(std::process::ExitStatus::from_raw(0));
    app.mode = Mode::Normal;
    code(&mut app, KeyCode::Char('c'));
    let screen = text(&render(&mut app, 80, 30));
    show(
        "the details after a revision that gives memory back",
        &screen,
    );
    let all = screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ");
    let all = all.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        all.contains(
            "migrate: the revision no longer keeps some memory; it no longer keeps state per \
             thread. Careful: the judge does not check what happens when the program's C side \
             frees memory this Rust handed it, and a revision that gives memory back has broken \
             exactly there."
        ),
        "{screen}"
    );
}

/// Greyed with its way out: the chat off (how to turn it on, no command
/// line), a hand edit (a model changes only a model's Rust).
#[test]
fn greyed_it_says_why_and_the_way_out() {
    let mut off = noted("revise-off", true);
    off.chat_on = false;
    let it = revise_item(&mut off).unwrap();
    assert_eq!(it.greyed.as_deref(), Some(CHAT_OFF_WAY));
    off.focus = crate::app::Focus::Files;
    off.open_menu();
    // The greyed item focused: its reason on the menu's line.
    if let Mode::Menu(m) = &mut off.mode {
        m.focus = m
            .items
            .iter()
            .position(|i| i.action == Action::Revise)
            .unwrap();
    }
    let screen = text(&render(&mut off, 80, 30));
    show("the piece's menu, chat off, the revision focused", &screen);
    assert!(screen.contains("the chat is off"), "{screen}");
    assert!(!screen.contains("--steer"), "{screen}");
    let mut hand = noted("revise-hand", true);
    let i = at(&hand);
    hand.snapshot.units[i].in_use = Some(Err(NoInUse::HandEdited("a-0000000000aa".into())));
    assert_eq!(
        revise_item(&mut hand).unwrap().greyed.as_deref(),
        Some(FASTER_HAND_EDITED)
    );
}

/// The chat's call: `--steer-worth-knowing` from the try in use, the chat
/// answering its turns; the confirmation in words (what is asked, which
/// model, the Rust in use unchanged until accepted), its command behind
/// `c`; its card; the refused shapes.
#[test]
fn the_chats_call_and_its_confirmation() {
    let mut app = noted("revise-ask", true);
    let ask = |app: &App, input: serde_json::Value| {
        app.chat_request(1, "r1", "harness_steer", &input, Some(MODEL))
    };
    let r = ask(&app, json!({"unit": U, "worth_knowing": true})).expect("accepted");
    assert_eq!(r.pending.act, crate::app::Act::Revise);
    assert_eq!(
        r.words,
        "Ask for a revision of u001-katajainen's Rust from a-ef81 — a model call, answered here \
         in chat"
    );
    let root = app.config.target.display().to_string();
    assert_eq!(
        crate::app::tests::strs(&r.pending.argv),
        [
            crate::app::tests::HARNESS,
            "--json",
            "migrate",
            U,
            &format!("--target={root}"),
            "--no-promote",
            "--provider=external",
            &format!("--model={MODEL}"),
            &format!("--from={IN_USE}"),
            "--steer-worth-knowing",
            "--requester=chat",
        ]
    );
    let (title, body) = app.dialog_words(&r.pending);
    assert_eq!(
        title,
        "The chat asks: Ask for a revision of u001-katajainen's Rust?"
    );
    assert_eq!(
        body,
        [
            "A new try of u001-katajainen from a-ef81, asked to change what the judge cannot \
             see: it keeps some state per thread. The memory it keeps is left as it is. With \
             several threads at work at once, the revision can run slower. The harness writes \
             the note to the model; the outputs must stay the same.",
            "Writes: a new try under migration/units/u001-katajainen/attempts/. The Rust in \
             use stays as it is until you accept the new try.",
            &format!("Asked in chat by {MODEL}; it answers the model's turns here, up to 4."),
        ]
    );
    let (_, card) = app.act_explained(&r.pending);
    assert!(
        card.iter().any(|l| l.contains(
            "Memory the Rust keeps is not asked about: the model is told to leave it as it is"
        )),
        "{card:#?}"
    );
    for start in [
        "What the model is told: each way this piece's Rust differs from the C",
        "What guards it: the judge runs every check again",
        "What it costs: one model call",
        "What comes after: a green try waits under the piece's row",
    ] {
        assert!(
            card.iter().any(|l| l.starts_with(start)),
            "{start}: {card:#?}"
        );
    }
    // On screen at 80 columns: the words, the command only behind `c`.
    app.ask(r.pending.clone());
    let screen = text(&render(&mut app, 80, 30));
    show("the revision's confirmation", &screen);
    assert!(screen.contains("Ask for a revision of"), "{screen}");
    assert!(screen.contains("c show command"), "{screen}");
    assert!(!screen.contains("--steer-worth-knowing"), "{screen}");
    let words = screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        words.contains("it keeps some state per thread. The memory it keeps is left as it is."),
        "{screen}"
    );
    key(&mut app, 'c');
    let screen = text(&render(&mut app, 80, 30));
    show("the revision's confirmation, its command shown", &screen);
    assert!(screen.contains("--steer-worth-knowing"), "{screen}");
    app.mode = Mode::Normal;
    // Its card (`i`), at 80 columns: memory is said to be left alone.
    app.ask(r.pending.clone());
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 40));
    show("the revision's card", &screen);
    let words = screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        words.contains("Memory the Rust keeps is not asked about"),
        "{screen}"
    );
    app.mode = Mode::Normal;
    // Refused shapes, in words.
    for (input, words) in [
        (
            json!({"unit": U, "worth_knowing": true, "speed": true}),
            "give one of `steer` (your note), `speed: true` and `worth_knowing: true` (the \
             harness writes those notes), not both",
        ),
        (
            json!({"unit": U, "worth_knowing": true, "from": "a-d6b377fb9257"}),
            "a-d6b377fb9257 is not the try u001-katajainen's Rust in use came from \
             (a-ef81857896e5) — leave `from` out, and the harness finds it",
        ),
        (
            json!({"unit": "u-cache", "worth_knowing": true}),
            "u-cache has no Rust in use — accept a try first",
        ),
    ] {
        assert_eq!(
            ask(&app, input.clone()).map(|r| r.words),
            Err(words.to_string()),
            "{input}"
        );
    }
    let clean = noted("revise-ask-clean", false);
    assert_eq!(
        ask(&clean, json!({"unit": U, "worth_knowing": true})).map(|r| r.words),
        Err(
            "nothing worth knowing in u001-katajainen's Rust: there is no revision to ask for"
                .to_string()
        )
    );
}

/// The words of a popup on `screen` (on each row, the widest stretch
/// between borders), one space apart.
fn popup_words(screen: &str) -> String {
    screen
        .lines()
        .map(|l| l.split('│').max_by_key(|s| s.chars().count()).unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every row of `screen` within 80 columns.
fn fits_80(screen: &str) {
    for l in screen.lines() {
        assert!(l.chars().count() <= 80, "{l}");
    }
}

/// A piece with the memory grant whose Rust only keeps memory: the
/// revision is offered, not greyed; its dialog asks about the memory and
/// says what that costs, nothing said of leaving it; its card says how
/// the memory is then taken and given back, and that a memory checker
/// runs. Drawn at 80 columns.
#[test]
fn with_the_memory_grant_memory_alone_can_be_asked_for() {
    let mut app = noted_granted(
        "revise-granted-memory",
        "fn a() { Box::leak(Box::new(1)); }\n",
        true,
    );
    let it = revise_item(&mut app).expect("offered");
    assert_eq!(it.greyed, None);
    assert_eq!(
        app.revision(app.snapshot.unit(U).unwrap()),
        Revision::Ready {
            from: IN_USE.into()
        }
    );
    let r = app
        .chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL),
        )
        .expect("accepted");
    let (_, body) = app.dialog_words(&r.pending);
    assert_eq!(
        body[0],
        "A new try of u001-katajainen from a-ef81, asked to change what the judge cannot see: \
         it keeps some memory until the program ends. The compiler cannot check each release; \
         a memory checker run does, as far as the test program reaches. The harness writes the \
         note to the model; the outputs must stay the same."
    );
    assert!(!body[0].contains("left as it is"), "{body:?}");
    app.ask(r.pending.clone());
    let screen = text(&render(&mut app, 80, 30));
    show(
        "the revision's confirmation, memory alone, the grant",
        &screen,
    );
    fits_80(&screen);
    let words = popup_words(&screen);
    assert!(
        words.contains("it keeps some memory until the program ends. The compiler cannot check"),
        "{screen}"
    );
    assert!(!words.contains("left as it is"), "{screen}");
    assert!(screen.contains("c show command"), "{screen}");
    // Its card (`i`).
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 40));
    show("the revision's card, the grant", &screen);
    fits_80(&screen);
    let words = popup_words(&screen);
    for said in [
        "Memory the Rust keeps is asked about too: memory that crosses to the C side is then \
         taken from C's own allocator and given back to it, through a module the tool writes, \
         and the judge then also runs the test program under a memory checker with the new \
         Rust linked.",
        "Worth weighing the compiler cannot check that each release is right; the judge runs \
         the test program under a memory checker with the new Rust linked, which sees what \
         that program does and no more.",
    ] {
        assert!(words.contains(said), "{said}\n{screen}");
    }
    assert!(!words.contains("not asked about"), "{screen}");
    for internal in [
        "cmem",
        "[MEMORY]",
        "AddressSanitizer",
        "sanitizers",
        "--steer",
    ] {
        assert!(!screen.contains(internal), "{internal}: {screen}");
    }
}

/// A piece with the memory grant whose Rust keeps memory and state per
/// thread: both asked, each with its cost in a few words, nothing left as
/// it is; the card names both costs, the greyed item's card too. Drawn at
/// 80 columns.
#[test]
fn with_the_memory_grant_both_kinds_are_asked_for() {
    let mut app = noted_granted(
        "revise-granted-both",
        "thread_local! {}\n\nfn a() { Box::leak(Box::new(1)); }\n",
        true,
    );
    assert_eq!(revise_item(&mut app).expect("offered").greyed, None);
    let r = app
        .chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL),
        )
        .expect("accepted");
    let (_, body) = app.dialog_words(&r.pending);
    assert_eq!(
        body[0],
        "A new try of u001-katajainen from a-ef81, asked to change what the judge cannot see: \
         it keeps some memory until the program ends; keeps some state per thread. The \
         compiler cannot check each release; a memory checker run does, as far as the test \
         program reaches. With several threads at work at once, the revision can run slower. \
         The harness writes the note to the model; the outputs must stay the same."
    );
    app.ask(r.pending.clone());
    let screen = text(&render(&mut app, 80, 30));
    show(
        "the revision's confirmation, both kinds, the grant",
        &screen,
    );
    fits_80(&screen);
    assert!(!popup_words(&screen).contains("left as it is"), "{screen}");
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 40));
    show("the revision's card, both kinds, the grant", &screen);
    fits_80(&screen);
    let words = popup_words(&screen);
    assert!(
        words.contains("Memory the Rust keeps is asked about too"),
        "{screen}"
    );
    assert!(
        words.contains(
            "Worth weighing the compiler cannot check that each release is right; the judge \
             runs the test program under a memory checker with the new Rust linked, which sees \
             what that program does and no more. Worth weighing one copy shared by every \
             thread sits behind a lock, so a program that works on several threads at once can \
             run slower with it."
        ),
        "{screen}"
    );
    // The greyed item's card follows the piece's grant too.
    app.mode = Mode::Normal;
    app.chat_on = false;
    app.focus = crate::app::Focus::Files;
    app.select(Selection::Unit(U.into()));
    app.open_menu();
    if let Mode::Menu(m) = &mut app.mode {
        m.focus = m
            .items
            .iter()
            .position(|i| i.action == Action::Revise)
            .unwrap();
    }
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 40));
    show("the greyed revision's card, the grant", &screen);
    fits_80(&screen);
    assert!(
        popup_words(&screen).contains("Memory the Rust keeps is asked about too"),
        "{screen}"
    );
}

/// The same piece without the memory grant: the card says what it said
/// before the grant, one cost only. Drawn at 80 columns.
#[test]
fn without_the_memory_grant_the_card_is_unchanged() {
    let mut app = noted("revise-not-granted-card", true);
    let r = app
        .chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL),
        )
        .expect("accepted");
    app.ask(r.pending.clone());
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 40));
    show("the revision's card, no grant", &screen);
    fits_80(&screen);
    let words = popup_words(&screen);
    assert!(
        words.contains(
            "Memory the Rust keeps is not asked about: the model is told to leave it as it is, \
             since under the tool's rules the Rust cannot give memory back the way C does."
        ),
        "{screen}"
    );
    assert!(!words.contains("memory checker"), "{screen}");
    let (_, card) = app.act_explained(&r.pending);
    assert_eq!(
        card.iter()
            .filter(|l| l.starts_with("Worth weighing:"))
            .count(),
        1,
        "{card:#?}"
    );
}

/// A piece whose Rust gives memory back itself, through the harness's
/// module, and holds nothing else worth knowing: the item is listed greyed,
/// its reason on the menu's line in plain words, and the chat's ask is
/// refused as the command line refuses it. Beside state per thread, the
/// revision is offered and asks about that alone. Drawn at 80 columns.
#[test]
fn memory_given_back_alone_greys_the_revision() {
    use crate::app::revision::NOTHING_TO_REVISE;
    let mut app = noted_granted("revise-releases", "", true);
    let i = at(&app);
    app.snapshot.units[i].worth_knowing = super::worth_knowing::releases(false);
    let it = revise_item(&mut app).expect("listed");
    assert_eq!(it.greyed.as_deref(), Some(NOTHING_TO_REVISE));
    assert_eq!(
        NOTHING_TO_REVISE,
        "this Rust already gives memory back itself: there is nothing to revise"
    );
    assert_eq!(
        app.revision(app.snapshot.unit(U).unwrap()),
        Revision::Greyed(NOTHING_TO_REVISE.into())
    );
    app.focus = crate::app::Focus::Files;
    app.open_menu();
    if let Mode::Menu(m) = &mut app.mode {
        m.focus = m
            .items
            .iter()
            .position(|i| i.action == Action::Revise)
            .unwrap();
    }
    let screen = text(&render(&mut app, 80, 30));
    show(
        "the piece's menu, memory given back alone, the revision focused",
        &screen,
    );
    fits_80(&screen);
    let all = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        all.contains("this Rust already gives memory back itself: there is nothing to revise"),
        "{screen}"
    );
    assert!(!screen.contains("cmem"), "{screen}");
    code(&mut app, KeyCode::Esc);
    // Without the memory grant, the same.
    app.snapshot.units[i].memory_grant = false;
    assert_eq!(
        revise_item(&mut app).unwrap().greyed.as_deref(),
        Some(NOTHING_TO_REVISE)
    );
    app.snapshot.units[i].memory_grant = true;
    assert_eq!(
        app.chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL)
        )
        .map(|r| r.words),
        Err(
            "u001-katajainen's Rust gives memory back itself already: there is no revision to \
             ask for"
                .to_string()
        )
    );
    // No Rust in use: not listed, as before.
    app.snapshot.units[i].in_use = None;
    assert!(revise_item(&mut app).is_none());

    // Beside state per thread: offered, and the dialog asks about that
    // alone, nothing said of memory.
    let mut both = noted_granted("revise-releases-threads", "", true);
    let i = at(&both);
    both.snapshot.units[i].worth_knowing = super::worth_knowing::releases(true);
    assert_eq!(revise_item(&mut both).expect("offered").greyed, None);
    let r = both
        .chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "worth_knowing": true}),
            Some(MODEL),
        )
        .expect("accepted");
    let (_, body) = both.dialog_words(&r.pending);
    assert_eq!(
        body[0],
        "A new try of u001-katajainen from a-ef81, asked to change what the judge cannot see: \
         it keeps some state per thread. With several threads at work at once, the revision \
         can run slower. The harness writes the note to the model; the outputs must stay the \
         same."
    );
}
