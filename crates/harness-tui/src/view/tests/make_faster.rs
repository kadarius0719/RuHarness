//! Make it faster in the cockpit (docs/SPEED-BUDGET-DESIGN.md §4, step 2):
//! the act on a slower piece and each greyed reason, the chat's speed call
//! and its confirm, the Next lines of the path after it in their order, a
//! speed try that came back red or blocked, an earlier Rust of the piece and
//! Go back, the tree's label and the cards.
//!
//! The zopfli copy's `u001-katajainen` is 6.2 % slower on big-text
//! ([`write_speed_results`]); its crate matches no recorded try, so the
//! tests make `a-ef81` the try its Rust came from in the read model
//! ([`model_made`]) — what harness-core's `try_in_use` finds on a project
//! whose Rust a model wrote.

use super::*;
use crate::app::faster::{Faster, FASTER_FAILED, FASTER_HAND_EDITED, MAKE_FASTER};
use crate::menu::Action;
use crate::model::{InUse, NoInUse, ProvenanceView};
use harness_core::attempts::{self, AttemptRecord};
use serde_json::json;

pub(super) const U: &str = "u001-katajainen";
/// The try its Rust came from (in the read model).
const IN_USE: &str = "a-ef81857896e5";
/// A speed try over it.
pub(super) const FASTER: &str = "a-26dc00000001";
/// The chat's model.
const MODEL: &str = "claude-opus-5-5";

/// The piece's index.
fn at(app: &App) -> usize {
    app.snapshot
        .units
        .iter()
        .position(|u| u.unit.id == U)
        .unwrap()
}

/// Make `IN_USE` the try the piece's Rust came from, as harness-core finds
/// it for a model's Rust (see the module docs).
fn model_made(app: &mut App) {
    let i = at(app);
    let u = &mut app.snapshot.units[i];
    u.in_use = Some(Ok(InUse {
        found: IN_USE.into(),
        sharing: vec![IN_USE.into()],
    }));
    u.provenance = ProvenanceView::Pipeline(IN_USE.into());
}

/// The zopfli copy, u001 slower, its Rust a model's, the chat ready.
pub(super) fn slower(tag: &str) -> App {
    let mut app = write_speed_results(&app_of("targets/zopfli", tag), false);
    ready(&mut app);
    app
}

/// The read model made again from disk, then [`model_made`] and the chat
/// ready.
pub(super) fn reread(app: &App) -> App {
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    ready(&mut app);
    app
}

fn ready(app: &mut App) {
    model_made(app);
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    app.chat.model = Some(MODEL.into());
}

/// A try of u001 over `IN_USE` written to disk (a copy of it): `id`,
/// `outcome`, a speed try or a hand-noted one, accepted or not, bound to
/// today's inputs. The app is read again.
pub(super) fn add_try(app: &App, id: &str, outcome: &str, speed: bool, promoted: bool) -> App {
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let from = attempts::attempt_dir(&ledger, U, IN_USE);
    let to = attempts::attempt_dir(&ledger, U, id);
    copy(&from, &to);
    let mut r = AttemptRecord::load(&to).unwrap();
    // Bound to today's inputs, as the one in use is.
    let ctx = harness_core::TargetContext::open(&app.config.target, None).unwrap();
    let facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    let unit = app.snapshot.unit(U).unwrap().unit.clone();
    let (source, driver) = attempts::current_binding(&ctx, &facts, &unit).unwrap();
    r.id = id.into();
    r.unit_source = source;
    r.driver = driver;
    r.outcome = outcome.into();
    if let Some(t) = r.turns.last_mut() {
        t.result = match outcome {
            "red" => "oracle".into(),
            "in-progress" => "green".into(),
            other => other.into(),
        };
        t.kind = "steer".into();
    }
    if outcome == "in-progress" {
        r.turns.clear();
    }
    r.candidate_digest = format!("blake3:{}", "1".repeat(64));
    r.promoted = promoted;
    r.seeded_from = Some(IN_USE.into());
    r.steer_note = Some(if speed {
        "Speed. u001-katajainen is 6.2 % slower on big-text.".into()
    } else {
        "keep the loop tight".into()
    });
    r.note_by = speed.then(|| attempts::NOTE_BY_SPEED.into());
    r.requester = Some(attempts::REQUESTER_CHAT.into());
    r.schema_version = attempts::schema_version_for(r.requester.as_deref());
    r.store(&to).unwrap();
    // The one in use is accepted, and bound like the new one.
    let mut used = AttemptRecord::load(&from).unwrap();
    used.promoted = true;
    used.unit_source = r.unit_source.clone();
    used.driver = r.driver.clone();
    used.store(&from).unwrap();
    reread(app)
}

/// The try `id` removed from disk; the app read again.
pub(super) fn drop_try(app: &App, id: &str) -> App {
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    std::fs::remove_dir_all(attempts::attempt_dir(&ledger, U, id)).unwrap();
    reread(app)
}

fn copy(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (f, t) = (e.path(), to.join(e.file_name()));
        if f.is_dir() {
            copy(&f, &t);
        } else {
            std::fs::copy(&f, &t).unwrap();
        }
    }
}

/// The piece's menu items, `(label)` when greyed.
fn labels(app: &mut App) -> Vec<String> {
    app.select(Selection::Unit(U.into()));
    app.menu_items()
        .iter()
        .map(|i| match &i.greyed {
            Some(_) => format!("({})", i.label),
            None => i.label.clone(),
        })
        .collect()
}

/// The piece's Make it faster item.
fn faster_item(app: &mut App) -> Option<crate::menu::Item> {
    app.select(Selection::Unit(U.into()));
    app.menu_items()
        .into_iter()
        .find(|i| i.action == Action::MakeFaster)
}

/// The View pane's lines at `width` columns of View, for the selection.
fn view_lines(app: &mut App, width: u16) -> Vec<String> {
    let buffer = render(app, width + 26 + 2, 70);
    text(&buffer)
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim_end().to_string())
        .collect()
}

/// The piece's Next line.
fn piece_next(app: &App) -> crate::next::Advice {
    app.unit_advice(at(app)).unwrap()
}

/// Offered on the piece that is surely slower, a model item, not greyed;
/// choosing it types the plain sentence into the chat's input; the View's
/// guidance names it, at 54 columns and wide.
#[test]
fn the_act_is_offered_and_asks_in_a_plain_sentence() {
    let mut app = slower("faster-offered");
    let it = faster_item(&mut app).expect("offered");
    assert_eq!(it.label, MAKE_FASTER);
    assert!(it.model);
    assert_eq!(it.greyed, None);
    assert_eq!(
        app.faster(app.snapshot.unit(U).unwrap()),
        Faster::Ready {
            from: IN_USE.into()
        }
    );
    app.chat_faster_item();
    assert_eq!(app.chat.input.take(), "Make u001-katajainen faster.");
    assert_eq!(app.focus, crate::app::Focus::Chat);
    // The piece's Next line names the act in place of "change it as said
    // below"; the View's guidance under its Speed lines likewise.
    assert_eq!(
        piece_next(&app).line(),
        "Next: Its Rust is slower than the C (6.2 % on big-text) — accept it as it is, or \
         Make it faster — ask in chat"
    );
    app.focus = crate::app::Focus::View;
    app.select(Selection::Unit(U.into()));
    for width in [54, 120] {
        let flat = view_lines(&mut app, width).join(" ");
        let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
        // Raised, nothing waiting: its two choices, in one sentence.
        assert!(
            flat.contains(
                "Make it faster — ask in chat, or Accept its speed as it is: both are on this \
                 piece's menu."
            ),
            "{width}: {flat}"
        );
        for gone in [
            "note about speed",
            "The harness times the Rust in use",
            "note these numbers",
            "/perf/",
            "a model changes its Rust from these numbers",
        ] {
            assert!(!flat.contains(gone), "{width}: {gone}: {flat}");
        }
    }
    // A piece that is not slower: not offered.
    let mut fast = slower("faster-not-offered");
    let i = at(&fast);
    fast.speed.units.retain(|u| u.id != U);
    assert!(faster_item(&mut fast).is_none());
    assert_eq!(fast.faster(&fast.snapshot.units[i]), Faster::NotOffered);
}

/// Each greyed reason, with its way out: rows out of date, a question
/// open, the chat not connected, another command's lock, a hand edit, a try
/// that cannot be continued (its files gone, or judged against an older
/// test program or C).
#[test]
fn each_greyed_reason_says_its_way_out() {
    let base = slower("faster-greyed");
    let grey = |app: &mut App| faster_item(app).expect("offered").greyed;
    // Rows out of date: measure first.
    let mut app = reread(&base);
    for u in &mut app.speed.units {
        for r in &mut u.rows {
            r.out_of_date = vec!["the workloads file changed since".into()];
        }
    }
    assert_eq!(
        grey(&mut app).as_deref(),
        Some("its speed measurement is out of date — Measure this piece's speed first")
    );
    // A question open on it: a speed try waiting.
    let mut app = add_try(&base, FASTER, "in-progress", true, false);
    assert!(!app.snapshot.unit(U).unwrap().waiting.is_empty());
    assert_eq!(
        grey(&mut app).as_deref(),
        Some(
            "a question is open on it — answer it first (open its waiting try), or drop the \
             waiting try"
        )
    );
    let base = drop_try(&app, FASTER);
    // The chat off, or not connected.
    let mut app = reread(&base);
    app.chat_on = false;
    // No command on screen (fix 18 of the newcomer walk).
    let off = grey(&mut app).unwrap();
    assert_eq!(off, crate::app::faster::CHAT_OFF_WAY, "{off}");
    app.chat_on = true;
    app.chat.bins = Err("no `claude` on PATH".into());
    assert_eq!(grey(&mut app).as_deref(), Some("no `claude` on PATH"));
    // Another command holds the lock: the busy words.
    let mut app = reread(&base);
    app.holder = Some(harness_core::ledger::Holder {
        pid: std::process::id(),
        command: "verify u-x".into(),
        started: String::new(),
    });
    let busy = grey(&mut app).unwrap();
    assert!(
        busy.starts_with("busy: ") && busy.ends_with("— wait for it to finish"),
        "{busy}"
    );
    // Its Rust edited by hand: the hand edit's way.
    let mut app = reread(&base);
    let i = at(&app);
    app.snapshot.units[i].in_use = Some(Err(NoInUse::HandEdited("a-0000000000aa".into())));
    assert_eq!(grey(&mut app).as_deref(), Some(FASTER_HAND_EDITED));
    // The try cannot be continued: judged against an older test program,
    // or its C; its files gone.
    for (source_changed, what) in [
        (false, "an older test program"),
        (true, "an older version of its C"),
    ] {
        app.snapshot.units[i].in_use = Some(Err(NoInUse::Unbound {
            id: IN_USE.into(),
            source_changed,
        }));
        assert_eq!(
            grey(&mut app),
            Some(format!(
                "the try its Rust came from (a-ef81) was judged against {what} — it cannot be \
                 continued; a new try of the piece is needed first: run harness migrate \
                 u001-katajainen --no-promote"
            ))
        );
    }
    // a-82a6 kept no Rust (its answer was cut off).
    app.snapshot.units[i].in_use = Some(Ok(InUse {
        found: "a-82a651aef9fa".into(),
        sharing: vec!["a-82a651aef9fa".into()],
    }));
    assert_eq!(
        grey(&mut app).as_deref(),
        Some(
            "the try its Rust came from (a-82a6) cannot be continued: its files are gone — a \
             new try of the piece is needed first: run harness migrate u001-katajainen \
             --no-promote"
        )
    );
    // The menu at 54 columns: the act under the model separator; greyed,
    // choosing it types nothing.
    let mut app = reread(&base);
    app.focus = crate::app::Focus::View;
    app.select(Selection::Unit(U.into()));
    app.open_menu();
    let screen = text(&render(&mut app, 54 + 28, 40));
    assert!(screen.contains("Uses a model"), "{screen}");
    assert!(screen.contains("Make it faster — ask in chat"), "{screen}");
    app.mode = crate::app::Mode::Normal;
    app.chat_on = false;
    let it = faster_item(&mut app).unwrap();
    assert_eq!(app.choose(&it), crate::app::Command::None);
    assert!(
        app.chat.input.take().is_empty(),
        "a greyed item types nothing"
    );
}

/// The chat's call: `speed: true` (with no note) maps onto the exact
/// command, under a title in the screen's words; the refused shapes say
/// why; the note's own form still works.
#[test]
fn the_chats_speed_call_and_its_confirm() {
    let app = slower("faster-ask");
    let ask =
        |input: serde_json::Value| app.chat_request(1, "r1", "harness_steer", &input, Some(MODEL));
    let r = ask(json!({"unit": U, "speed": true})).expect("accepted");
    assert_eq!(r.pending.act, crate::app::Act::MakeFaster);
    assert_eq!(
        r.words,
        "Make u001-katajainen faster from a-ef81 — a model call, answered here in chat"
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
            "--steer-speed",
            "--requester=chat",
        ]
    );
    assert!(
        r.pending.chat.as_ref().unwrap().grant,
        "the chat answers its turns"
    );
    // The confirm the person reads.
    let (title, body) = app.dialog_words(&r.pending);
    assert_eq!(
        title,
        "The chat asks: Make u001-katajainen faster from a-ef81?"
    );
    assert_eq!(
        body,
        [
            "A new try of u001-katajainen from a-ef81, changed with a note the harness writes \
             from the Speed measurement: the measured numbers, nothing else.",
            "Writes: a new try under migration/units/u001-katajainen/attempts/.",
            &format!("Asked in chat by {MODEL}; it answers the model's turns here, up to 4."),
        ]
    );
    // Its card (`i`): what the model is told, what guards it, what it
    // costs, what comes after.
    let (_, card) = app.act_explained(&r.pending);
    for start in [
        "What the model is told: the numbers Speed measured",
        "What guards it: the judge runs every check again",
        "What it costs: one model call",
        "What comes after: accept the faster try, re-check the pieces that call it",
    ] {
        assert!(
            card.iter().any(|l| l.starts_with(start)),
            "{start}: {card:#?}"
        );
    }
    // The try in use named, by its short id too.
    let r = ask(json!({"unit": U, "speed": true, "from": "a-ef8185"})).unwrap();
    assert!(crate::app::tests::strs(&r.pending.argv).contains(&format!("--from={IN_USE}")));
    // Refused shapes, in words.
    for (input, words) in [
        (
            json!({"unit": U}),
            "give `steer` (your note, with `from`) or `speed: true` (the harness writes the \
             note from the Speed measurement)",
        ),
        (
            json!({"unit": U, "speed": false}),
            "give `steer` (your note, with `from`) or `speed: true` (the harness writes the \
             note from the Speed measurement)",
        ),
        (
            json!({"unit": U, "speed": true, "steer": "go faster"}),
            "give `steer` (your note) or `speed: true` (the harness writes the note from the \
             Speed measurement), not both",
        ),
        (
            json!({"unit": U, "speed": true, "from": "a-d6b377fb9257"}),
            "a-d6b377fb9257 is not the try u001-katajainen's Rust in use came from \
             (a-ef81857896e5) — leave `from` out, and the harness finds it",
        ),
        (
            json!({"unit": "u-cache", "speed": true}),
            "u-cache has no Rust in use — accept a try first, then measure its speed",
        ),
    ] {
        assert_eq!(
            ask(input.clone()).map(|r| r.words),
            Err(words.to_string()),
            "{input}"
        );
    }
    // Greyed for the piece's own reason: refused with it.
    let mut hand = reread(&app);
    let i = at(&hand);
    hand.snapshot.units[i].in_use = Some(Err(NoInUse::HandEdited("a-0000000000aa".into())));
    assert_eq!(
        hand.chat_request(
            1,
            "r1",
            "harness_steer",
            &json!({"unit": U, "speed": true}),
            Some(MODEL)
        )
        .map(|r| r.words),
        Err(FASTER_HAND_EDITED.to_string())
    );
    // A note of the chat's own: Modify, as before.
    let r = ask(json!({"unit": U, "from": IN_USE, "steer": "keep the loop"})).unwrap();
    assert_eq!(r.pending.act, crate::app::Act::Modify);
}

/// The path after it, each line the most urgent in its turn: the faster
/// try waiting (the piece's and the tool row's), the callers to re-check,
/// its speed measured again, the program as it stands measured again.
#[test]
fn the_next_lines_after_it_in_their_order() {
    use crate::app::Act;
    let base = slower("faster-next");
    // 1. A green speed try waiting over the Rust in use.
    let mut app = add_try(&base, FASTER, "green", true, false);
    let next = piece_next(&app);
    assert_eq!(
        next.line(),
        "Next: Accept the faster try a-26dc — the judge found the same behaviour"
    );
    assert_eq!(next.action, Some(Action::ChooseAttempt(U.into())));
    let tool = app.next_step().unwrap();
    assert_eq!(
        tool.line(),
        "Next: Accept u001-katajainen's faster try a-26dc — the judge found the same behaviour"
    );
    assert_eq!(tool.action, Some(Action::OpenUnit(U.into())));
    // Its menu opens on it, and the item opens the faster try first (the
    // one in use is not offered: it is the piece's Rust).
    app.select(Selection::Unit(U.into()));
    let mut items = app.menu_items();
    crate::menu::recommend(&mut items, Some(&next));
    assert_eq!(items[0].label, "Accept its try a-26dc (opens it first)");
    app.choose(&items[0]);
    assert_eq!(app.selection, Selection::Attempt(U.into(), FASTER.into()));
    // On the try itself: the replace-accept, recommended.
    let next = app.advice(&app.selection.clone()).unwrap();
    assert_eq!(
        next.line(),
        "Next: The judge found the same behaviour — look over its code below, then Accept the \
         faster try"
    );
    assert_eq!(next.action, Some(Action::Act(Act::Accept)));
    let mut items = app.menu_items();
    crate::menu::recommend(&mut items, Some(&next));
    assert_eq!(items[0].label, "Accept a-26dc in place of the Rust in use");
    // A hand-noted one: "changed".
    let app = add_try(&base, FASTER, "green", false, false);
    assert_eq!(
        piece_next(&app).line(),
        "Next: Accept the changed try a-26dc — the judge found the same behaviour"
    );
    // 2. Accepted: the pieces that call it are out of date because of it.
    let mut app = drop_try(&base, FASTER);
    let tree = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-tree")
        .unwrap();
    app.files.units[tree].state = UnitState::Attention(Cause::CalleeChanged(vec![U.into()]));
    let next = piece_next(&app);
    assert_eq!(next.line(), "Next: Re-check the 1 piece that calls it");
    assert_eq!(next.action, Some(Action::OpenUnit("u-tree".into())));
    app.select(Selection::Unit(U.into()));
    let mut items = app.menu_items();
    crate::menu::recommend(&mut items, Some(&next));
    assert_eq!(items[0].label, "Open piece u-tree");
    let zlib = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-lz77")
        .unwrap();
    app.files.units[zlib].state =
        UnitState::Attention(Cause::CalleeChanged(vec!["u-hash".into(), U.into()]));
    assert_eq!(
        piece_next(&app).line(),
        "Next: Re-check the 2 pieces that call it"
    );
    // 3. Then its rows out of date because its Rust changed (on disk: the
    // digest its rows and the program's recorded is not its crate's now).
    let app = changed_rust(&base);
    let next = piece_next(&app);
    assert_eq!(
        next.line(),
        "Next: Measure this piece's speed — its Rust changed"
    );
    assert_eq!(next.action, Some(Action::Act(Act::Measure)));
    // 4. On the Speed row: the program as it stands, out of date because a
    // piece's Rust changed, no budget set — one piece measurable here, so
    // Measure speed; with two, the program as it stands.
    let mut app = app;
    let next = app.advice(&Selection::Speed).unwrap();
    // Which piece changed, named (fix 9 of the newcomer walk).
    assert_eq!(
        next.line(),
        "Next: Measure speed — it was last measured before u001-katajainen's Rust changed"
    );
    assert_eq!(next.action, Some(Action::Act(Act::Measure)));
    app.speed.measurable.push("u-tree".into());
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        "Next: Measure the program as it stands — it was last measured before \
         u001-katajainen's Rust changed"
    );
    assert_eq!(next.action, Some(Action::Act(Act::MeasureProgram)));
    // With a budget, the budget's own line asks instead: one line, not two.
    let path = harness_core::perf::budget::budget_path(&harness_core::perf::perf_dir(
        &harness_core::ledger::Ledger::new(&app.config.target),
    ));
    harness_core::perf::budget::write_budget(
        &path,
        &harness_core::perf::budget::Budget {
            percent: Some(10),
            accepted: Vec::new(),
        },
    )
    .unwrap();
    let app = reread(&app);
    assert_eq!(app.program_changed_advice(), None);
    assert!(
        app.advice(&Selection::Speed)
            .unwrap()
            .text
            .starts_with("not judged against your budget"),
        "{:?}",
        app.advice(&Selection::Speed)
    );
}

/// u001's rows (its own and the program as it stands's) recorded another
/// digest of its Rust than its crate's now.
pub(super) fn changed_rust(app: &App) -> App {
    use harness_core::perf::results as res;
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
    let other = format!("blake3:{}", "2".repeat(64));
    let path = res::unit_path(&perf, U);
    let mut file = res::read_unit(&path, U).unwrap().unwrap();
    for r in &mut file.rows {
        if let Some(c) = r.inputs.crates.as_mut() {
            for d in c {
                d.digest = other.clone();
            }
        }
    }
    res::write_unit(&path, &file).unwrap();
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    for r in &mut program.as_it_stands {
        if let Some(units) = r.inputs.units.as_mut() {
            for u in units {
                u.crate_digest = other.clone();
            }
        }
    }
    res::write_program(&path, &program).unwrap();
    let app = reread(app);
    let mine = format!("{U}'s Rust changed since");
    assert!(
        app.speed
            .unit(U)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.out_of_date.contains(&mine)),
        "{:?}",
        app.speed
            .unit(U)
            .unwrap()
            .rows
            .iter()
            .map(|r| &r.out_of_date)
            .collect::<Vec<_>>()
    );
    app
}

/// A speed try that came back red or blocked: its row, its card, its View
/// and the piece's Next line say the faster version did not keep the
/// behaviour and the Rust in use is unchanged (blocked: with the model's
/// reason); one more round, or accept its speed as it is; nothing reads as
/// needing attention.
#[test]
fn a_red_or_blocked_speed_try() {
    let base = slower("faster-red");
    for outcome in ["red", "blocked"] {
        let mut app = add_try(&base, FASTER, outcome, true, false);
        let reason = "the loop is already as tight as the C's";
        if outcome == "blocked" {
            let i = at(&app);
            let a = app.snapshot.units[i]
                .attempts
                .iter_mut()
                .find(|a| a.record.id == FASTER)
                .unwrap();
            a.blocked_reason = Some(reason.into());
        }
        let next = piece_next(&app);
        assert_eq!(
            next.line(),
            format!(
                "Next: The faster version did not keep the behaviour — the Rust in use is \
                 unchanged — Make it faster again, or accept its speed as it is"
            ),
            "{outcome}"
        );
        assert_eq!(next.action, Some(Action::MakeFaster));
        // The piece is fine: no ⚠, not "needs attention" on the tool row.
        let i = at(&app);
        assert!(
            !matches!(app.files.units[i].state, UnitState::Attention(_)),
            "{outcome}"
        );
        let tool = app.next_step().map(|a| a.text).unwrap_or_default();
        assert!(!tool.contains("needs attention"), "{tool}");
        // The piece's menu: the act, first, and Accept its speed.
        let l = labels(&mut app);
        assert!(l.contains(&MAKE_FASTER.to_string()), "{l:?}");
        assert!(
            l.contains(&"Accept its speed as it is".to_string()),
            "{l:?}"
        );
        let mut items = app.menu_items();
        crate::menu::recommend(&mut items, Some(&next));
        assert_eq!(items[0].label, MAKE_FASTER);
        // The piece's View, at 54 columns and wide.
        app.focus = crate::app::Focus::View;
        for width in [54, 120] {
            app.select(Selection::Unit(U.into()));
            let flat = view_lines(&mut app, width).join(" ");
            let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(
                flat.contains(&format!("Its faster try a-26dc: {FASTER_FAILED}")),
                "{width}: {flat}"
            );
            assert_eq!(
                flat.contains(&format!("The model's reason: {reason}")),
                outcome == "blocked",
                "{flat}"
            );
        }
        // The try: its row in the tree, its View, its card, its menu.
        app.select(Selection::Attempt(U.into(), FASTER.into()));
        let next = app.advice(&app.selection.clone()).unwrap();
        assert_eq!(
            next.line(),
            format!(
                "Next: {} — Make it faster again, or accept its speed as it is",
                {
                    let mut c = FASTER_FAILED.chars();
                    c.next()
                        .unwrap()
                        .to_uppercase()
                        .chain(c)
                        .collect::<String>()
                }
            )
        );
        let flat = view_lines(&mut app, 120).join(" ");
        let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains(FASTER_FAILED), "{flat}");
        app.expansion.set(&Selection::Unit(U.into()), true);
        let screen = text(&render(&mut app, 200, 60));
        assert!(
            screen.contains(&format!(
                "{outcome} asked in chat from a-ef81, a speed round"
            )),
            "the tree's row: {screen}"
        );
        let card = crate::explain::explain(&app, &app.selection).card;
        assert!(
            card.iter().any(|l| l
                == "The faster version did not keep the behaviour — the Rust in use is \
                    unchanged."),
            "{card:#?}"
        );
        assert_eq!(
            card.iter()
                .any(|l| l == &format!("The model's reason: {reason}")),
            outcome == "blocked",
            "{card:#?}"
        );
        let items = app.menu_items();
        assert!(items.iter().any(|i| i.label == MAKE_FASTER), "{items:?}");
        assert!(
            items.iter().any(|i| i.label == "Accept its speed as it is"),
            "{items:?}"
        );
    }
}

/// An earlier Rust of the piece: accepted once, replaced since. Its card
/// says so and offers Go back (the replace-accept), whose dialog says what
/// it costs; the piece's Accept list holds it.
#[test]
fn an_earlier_rust_and_go_back() {
    const EARLIER: &str = "a-94c900000002";
    let mut app = add_try(&slower("faster-earlier"), EARLIER, "green", true, true);
    app.select(Selection::Attempt(U.into(), EARLIER.into()));
    let next = app.advice(&app.selection.clone()).unwrap();
    // Nothing to do on it: its line is the tool's step (§9.8).
    assert_eq!(next.text, app.next_step().unwrap().text, "{}", next.line());
    let item = app
        .menu_items()
        .into_iter()
        .find(|i| i.label == "Go back to a-94c9")
        .expect("Go back offered");
    assert_eq!(item.greyed, None);
    let p = item.pending.unwrap();
    let argv = crate::app::tests::strs(&p.argv);
    assert_eq!(argv[2..5], ["promote", U, EARLIER]);
    assert!(argv.contains(&"--replace".to_string()), "{argv:?}");
    let (title, body) = app.dialog_words(&p);
    assert_eq!(
        title,
        format!("Go back to {}?", crate::model::short_id(EARLIER))
    );
    assert!(
        body.contains(&crate::app::GO_BACK_COSTS.to_string()),
        "{body:#?}"
    );
    assert_eq!(
        crate::app::GO_BACK_COSTS,
        "It costs: every check runs again on it, the pieces that call it need a re-check \
         after, and its speed is measured again."
    );
    let card = crate::explain::explain(&app, &app.selection).card;
    assert!(
        card.iter().any(|l| l.starts_with("An earlier Rust of this piece: accepted once, replaced since. Go back to a-94c9 puts it in use again: every check runs again")),
        "{card:#?}"
    );
    // The piece's Accept list holds it.
    assert!(
        labels(&mut app).contains(&"Go back to a-94c9 (opens it first)".to_string()),
        "{:?}",
        labels(&mut app)
    );
    // The try in use is never an earlier Rust, though accepted too.
    let u = app.snapshot.unit(U).unwrap();
    assert!(!u.earlier_rust(u.attempt(IN_USE).unwrap()));
}

/// The tree: a speed try says so in the screen's words; a waiting one
/// reads like any waiting try.
#[test]
fn the_trees_label_of_a_speed_try() {
    for (outcome, word) in [
        ("green", "green asked in chat from a-ef81, a speed round"),
        // Waiting, it reads like any try in progress.
        (
            "in-progress",
            "in progress asked in chat from a-ef81, a speed round",
        ),
    ] {
        let mut app = add_try(
            &slower(&format!("faster-tree-{outcome}")),
            FASTER,
            outcome,
            true,
            false,
        );
        app.select(Selection::Attempt(U.into(), FASTER.into()));
        let screen = text(&render(&mut app, 200, 60));
        assert!(screen.contains(word), "{outcome}: {screen}");
        assert!(!screen.contains("a-ef81, with a note"), "{screen}");
    }
    // A hand-noted try says so (fix 7 of the newcomer walk).
    let mut app = add_try(&slower("faster-tree-steer"), FASTER, "green", false, false);
    app.select(Selection::Attempt(U.into(), FASTER.into()));
    assert!(
        text(&render(&mut app, 200, 60)).contains("green asked in chat from a-ef81, with a note")
    );
}

/// The cards: the speed try's, and the piece's with a faster try waiting
/// or a round that failed.
#[test]
fn the_cards_of_a_speed_try_and_its_piece() {
    let base = slower("faster-cards");
    let app = add_try(&base, FASTER, "green", true, false);
    let card = crate::explain::explain(&app, &Selection::Attempt(U.into(), FASTER.into())).card;
    assert!(
        card.contains(
            &"From a-ef81, a speed round: a model changed try a-ef81 to make it faster, \
              following a note the harness wrote from the Speed measurement."
                .to_string()
        ),
        "{card:#?}"
    );
    let card = crate::explain::explain(&app, &Selection::Unit(U.into())).card;
    assert!(
        card.iter().any(|l| l
            == "Its faster try a-26dc passed every check and waits for your Accept; then \
                re-check the pieces that call it and measure its speed again."),
        "{card:#?}"
    );
    assert_eq!(
        card.last().unwrap(),
        "Next: Accept the faster try a-26dc — the judge found the same behaviour — press Space"
    );
    let app = add_try(&base, FASTER, "red", true, false);
    let card = crate::explain::explain(&app, &Selection::Unit(U.into())).card;
    assert!(
        card.iter()
            .any(|l| l == &format!("Its faster try a-26dc: {FASTER_FAILED}.")),
        "{card:#?}"
    );
}

/// The piece's View in one flat line at `width` columns of View.
fn flat_view(app: &mut App, width: u16) -> String {
    app.focus = crate::app::Focus::View;
    app.select(Selection::Unit(U.into()));
    view_lines(app, width)
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Once a choice is made the piece says only that (the first live run):
/// a faster try waiting — only its line, in the View and on the card; its
/// speed accepted — only the accepted line; its rows out of date — only
/// the Next line. Raised with nothing waiting: one sentence. Never the
/// folder to commit. At 54 columns and wide.
#[test]
fn once_a_choice_is_made_the_piece_says_only_that() {
    let base = slower("faster-said-once");
    let guidance = crate::speed::FASTER_GUIDANCE;
    let gone = [
        "The harness times the Rust in use",
        "note these numbers",
        "measuring again replaces them",
        "a model changes its Rust from these numbers",
    ];
    // A faster try waiting: its line alone.
    let mut app = add_try(&base, FASTER, "green", true, false);
    for width in [54, 120] {
        let flat = flat_view(&mut app, width);
        assert!(
            flat.contains("Its faster try a-26dc passed every check — it waits for your Accept"),
            "{width}: {flat}"
        );
        assert!(!flat.contains("Its speed:"), "{width}: {flat}");
        assert!(!flat.contains(guidance), "{width}: {flat}");
        for g in gone {
            assert!(!flat.contains(g), "{width}: {g}: {flat}");
        }
    }
    let card = crate::explain::explain(&app, &Selection::Unit(U.into())).card;
    assert!(
        !card.iter().any(|l| l.starts_with("Its speed:")),
        "{card:#?}"
    );
    // Raised, nothing waiting: the one sentence, once.
    let mut app = drop_try(&app, FASTER);
    for width in [54, 120] {
        let flat = flat_view(&mut app, width);
        assert_eq!(flat.matches(guidance).count(), 1, "{width}: {flat}");
        for g in gone {
            assert!(!flat.contains(g), "{width}: {g}: {flat}");
        }
    }
    // Its speed accepted as it is: the accepted line alone.
    let entry = app.speed.accept_preview(U).unwrap();
    let path = harness_core::perf::budget::budget_path(&harness_core::perf::perf_dir(
        &harness_core::ledger::Ledger::new(&app.config.target),
    ));
    harness_core::perf::budget::write_budget(
        &path,
        &harness_core::perf::budget::Budget {
            percent: None,
            accepted: vec![harness_core::perf::budget::Accepted {
                on: "2026-12-01".into(),
                ..entry
            }],
        },
    )
    .unwrap();
    let mut app = reread(&app);
    for width in [54, 120] {
        let flat = flat_view(&mut app, width);
        assert!(
            flat.contains("Its speed: accepted as it is"),
            "{width}: {flat}"
        );
        assert!(!flat.contains(guidance), "{width}: {flat}");
    }
    std::fs::remove_file(&path).unwrap();
    // Its rows out of date (its Rust changed): only the Next line says
    // what to do.
    let mut app = changed_rust(&app);
    for width in [54, 120] {
        let flat = flat_view(&mut app, width);
        assert!(
            flat.contains("Next: Measure this piece's speed — its Rust changed"),
            "{width}: {flat}"
        );
        assert!(!flat.contains(guidance), "{width}: {flat}");
        assert!(!flat.contains("Its speed:"), "{width}: {flat}");
    }
}

/// u-tree and u-lz77 call u001, and need a re-check because its Rust
/// changed; with `behind`, both are among the pieces the one Re-check of
/// every piece behind takes (their Rust in use, their features behind on
/// the program as it stands).
pub(super) fn callers_out_of_date(app: &mut App, behind: bool) {
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    for id in ["u-tree", "u-lz77"] {
        let i = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == id)
            .unwrap();
        app.files.units[i].state = UnitState::Attention(Cause::CalleeChanged(vec![U.into()]));
        if !behind {
            continue;
        }
        let u = &mut app.snapshot.units[i];
        let name = format!("{}_rs", id.replace('-', "_"));
        u.unit.status = harness_core::plan::UnitStatus::Verified;
        u.unit
            .oracle
            .get_or_insert_with(Default::default)
            .insert("rust_crate".into(), toml::Value::String(name.clone()));
        std::fs::create_dir_all(ledger.unit_dir(id).join(&name)).unwrap();
        u.report.features = Some(harness_core::features::Coverage::Behind(vec![
            "program".into()
        ]));
    }
}

/// After its faster try is accepted, the piece's Next line and its
/// recommended item are the one Re-check the person uses on the tool row
/// (every piece behind, and the features), worded from the piece; no
/// "Open piece …" per caller. The callers' own Next lines are their own.
#[test]
fn the_callers_are_re_checked_together_from_the_piece() {
    use crate::app::Act;
    let mut app = slower("faster-callers");
    callers_out_of_date(&mut app, true);
    let behind = app.behind_pieces();
    assert!(
        behind.contains(&"u-tree".to_string()) && behind.contains(&"u-lz77".to_string()),
        "{behind:?}"
    );
    let next = piece_next(&app);
    assert_eq!(next.line(), "Next: Re-check the 2 pieces that call it");
    assert_eq!(next.action, Some(Action::Act(Act::RecheckBehind)));
    app.select(Selection::Unit(U.into()));
    let mut items = app.menu_items();
    crate::menu::recommend(&mut items, Some(&next));
    // The tool row's label for it.
    let label = crate::menu::recheck_behind_label(behind.len());
    assert!(label.ends_with("pieces not yet checked"), "{label}");
    assert_eq!(items[0].label, label);
    assert_eq!(items[0].greyed, None);
    assert!(
        !items.iter().any(|i| i.label.starts_with("Open piece")),
        "{:#?}",
        items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
    // The same act as on the tool row: its dialog.
    let tool_items = {
        app.select(Selection::Project);
        app.menu_items()
    };
    let tool = tool_items.iter().find(|i| i.label == label).unwrap();
    assert_eq!(tool.action, items[0].action);
    // On screen, at 54 columns and wide.
    for width in [54, 120] {
        let flat = flat_view(&mut app, width);
        assert!(
            flat.contains("Next: Re-check the 2 pieces that call it"),
            "{width}: {flat}"
        );
        assert!(!flat.contains("then Re-check with the judge"), "{flat}");
    }
    // Without the act taking them (their Rust not accepted): each
    // caller opened, as before — Space goes to the first of them.
    let mut app = slower("faster-callers-alone");
    callers_out_of_date(&mut app, false);
    let next = piece_next(&app);
    assert_eq!(next.line(), "Next: Re-check the 2 pieces that call it");
    assert_eq!(next.action, Some(Action::OpenUnit("u-lz77".into())));
}

/// A piece whose Rust came from a faster try reads "(made faster)" — in
/// the tree, on its View and its card; a hand-noted try keeps "(steered)".
#[test]
fn a_piece_made_faster_says_so() {
    // The try `speed` made is the Rust in use (its candidate is the crate).
    let in_use = |speed: bool, tag: &str| -> App {
        let base = slower(tag);
        let crate_digest = base.snapshot.unit(U).unwrap().crate_digest.clone().unwrap();
        let app = add_try(&base, FASTER, "green", speed, true);
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let dir = attempts::attempt_dir(&ledger, U, FASTER);
        let mut r = AttemptRecord::load(&dir).unwrap();
        r.candidate_digest = crate_digest.clone();
        r.store(&dir).unwrap();
        crate::app::tests::app_of_path(&app.config.target)
    };
    let mut app = in_use(true, "faster-origin-speed");
    let i = at(&app);
    assert_eq!(
        app.snapshot.units[i].provenance,
        ProvenanceView::Steered(FASTER.into())
    );
    // The tree's row says `done`; where its Rust came from is the View's
    // (fix 7 of the newcomer walk).
    assert_eq!(app.files.units[i].state.word(), "done");
    for width in [54, 120] {
        let flat = flat_view(&mut app, width);
        assert!(
            flat.contains("from try a-26dc, made in a speed round"),
            "{width}: {flat}"
        );
        assert!(!flat.contains("changed with a note"), "{width}: {flat}");
    }
    let screen = text(&render(&mut app, 200, 60));
    assert!(!screen.contains("done (made faster)"), "{screen}");
    let card = crate::explain::explain(&app, &Selection::Unit(U.into())).card;
    assert!(
        card.iter().any(|l| l.contains("made in a speed round")),
        "{card:#?}"
    );
    // The speed try's own row: in use, and how it was made.
    let u = app.snapshot.unit(U).unwrap();
    let tags = crate::app::attempt_tags(u, u.attempt(FASTER).unwrap()).join(" ");
    assert!(tags.starts_with("in use "), "{tags}");
    assert!(tags.contains("from a-ef81, a speed round"), "{tags}");
    assert!(!tags.contains("with a note"), "{tags}");
    // A hand-noted try: `done` on the tree, its note in the View.
    let mut app = in_use(false, "faster-origin-steer");
    let i = at(&app);
    assert_eq!(app.files.units[i].state.word(), "done");
    let flat = flat_view(&mut app, 120);
    assert!(
        flat.contains("from try a-26dc, changed with a note"),
        "{flat}"
    );
}

/// A real project's piece, as text: its View at 54 columns and wide, its
/// menu and its Next line — read-only, for a person's check
/// (`RUHARNESS_SPEED_TARGET=<project> RUHARNESS_SPEED_TOOL=<tool>
/// RUHARNESS_SPEED_PIECE=<piece> cargo test -p harness-tui --lib
/// a_real_projects_piece -- --ignored --nocapture`, with
/// `RUHARNESS_ADOPTED` naming an adoption file that trusts the project).
#[test]
#[ignore = "reads a real project named by RUHARNESS_SPEED_TARGET"]
fn a_real_projects_piece() {
    let target = std::path::PathBuf::from(std::env::var("RUHARNESS_SPEED_TARGET").unwrap());
    let tool = std::env::var("RUHARNESS_SPEED_TOOL").ok();
    let piece = std::env::var("RUHARNESS_SPEED_PIECE").unwrap();
    let read = crate::load::read_tool(&target, tool.as_deref()).unwrap();
    let mut app = App::new(
        crate::app::Config {
            target,
            tool,
            harness: Some("/nonexistent/harness".into()),
            allow_unsandboxed: false,
            layout: crate::app::LayoutMode::Auto,
            providers: vec!["external".into()],
        },
        read,
    );
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    app.focus = crate::app::Focus::View;
    let u = app.snapshot.unit(&piece).expect("the piece");
    println!("---- in use: {:?}", u.in_use);
    println!(
        "---- tries: {:?}",
        u.attempts
            .iter()
            .map(|a| (
                a.record.id.clone(),
                a.record.outcome.clone(),
                a.record.note_by.clone(),
                a.record.seeded_from.clone(),
                a.record.promoted
            ))
            .collect::<Vec<_>>()
    );
    app.expansion.set(&Selection::Unit(piece.clone()), true);
    for width in [54u16, 120] {
        app.select(Selection::Unit(piece.clone()));
        println!("---- {piece}'s View, {width} columns ----");
        for l in view_lines(&mut app, width)
            .iter()
            .filter(|l| !l.trim().is_empty())
        {
            println!("{l}");
        }
    }
    app.select(Selection::Unit(piece.clone()));
    println!("---- {piece}'s menu ----");
    let next = app.advice(&app.selection.clone());
    let mut items = app.menu_items();
    let why = crate::menu::recommend(&mut items, next.as_ref());
    println!("recommended: {why:?}");
    for i in &items {
        match &i.greyed {
            Some(g) => println!("  ({}) — greyed: {g}", i.label),
            None => println!("  {}", i.label),
        }
    }
    let tries: Vec<String> = app
        .snapshot
        .unit(&piece)
        .unwrap()
        .attempts
        .iter()
        .map(|a| a.record.id.clone())
        .collect();
    for t in tries {
        let sel = Selection::Attempt(piece.clone(), t.clone());
        app.select(sel.clone());
        println!("---- try {t}: its row, Next, card and menu ----");
        let u = app.snapshot.unit(&piece).unwrap();
        println!(
            "row tags: {}",
            crate::app::attempt_tags(u, u.attempt(&t).unwrap()).join(" ")
        );
        println!("{:?}", app.advice(&sel).map(|a| a.line()));
        for l in crate::explain::explain(&app, &sel).card {
            println!("  card: {l}");
        }
        for i in app.menu_items() {
            match &i.greyed {
                Some(g) => println!("  ({}) — greyed: {g}", i.label),
                None => println!("  {}", i.label),
            }
        }
    }
    println!("---- the tool row's Next ----");
    println!("{:?}", app.next_step().map(|a| a.line()));
    println!("---- the Speed row's Next ----");
    println!("{:?}", app.advice(&Selection::Speed).map(|a| a.line()));
}

/// How strong the piece's test program is could not be measured: no line on
/// the screen sends the person to an act that is greyed for it; each says to
/// measure the test program first.
#[test]
fn a_slower_piece_that_could_not_be_measured_is_measured_first() {
    let mut app = slower("faster-note");
    let at = (app.snapshot.units.iter())
        .position(|u| u.unit.id == U)
        .unwrap();
    app.snapshot.units[at].report.test_program_unmeasured =
        Some(harness_core::test_program::Unmeasured {
            why: "why".into(),
            way_out: "way out".into(),
            in_part: false,
        });
    let next = app.standing_advice(U).expect("raised").text;
    assert!(
        next.ends_with("or Measure its test program again before you change it"),
        "{next}"
    );
    assert!(matches!(
        app.faster(&app.snapshot.units[at]),
        crate::app::faster::Faster::Greyed(_)
    ));
    let flat = flat_view(&mut app, 120);
    assert!(
        flat.contains("Its Rust stays as it is for now — Measure its test program again first"),
        "{flat}"
    );
    assert!(!flat.contains("Make it faster"), "{flat}");
}
