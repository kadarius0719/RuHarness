//! A piece that owns exported variables (the cmark run of 2026-12-08): a
//! green try judged before the plan gave the piece its variable is not
//! offered for Accept, an accepted piece's check made before it is out of
//! date in words, and the piece's card names its shared variables.

use super::*;
use crate::app::attempt_tags;
use crate::files::{acceptable, unit_state, UnitState};
use crate::model::short_id;
use harness_core::attempts;
use harness_core::ledger::Ledger;
use harness_core::verdict::Verdict;

/// The variable the plan gives `u-lib` in these tests.
const VAR: &str = "lib_initbuf";

/// `u-lib` of the read_scalefactors copy at `app` owns [`VAR`] from now on
/// (the plan after Scan and Plan again); the app re-reads.
fn plan_gains_the_variable(app: &mut App) {
    let plan = app.config.target.join("migration/plan.toml");
    let text = std::fs::read_to_string(&plan).unwrap();
    let gained = text.replacen(
        "depends_on = []",
        &format!("variables = [\"{VAR}\"]\nvariable_interface = [\"int {VAR}\"]\ndepends_on = []"),
        1,
    );
    assert_ne!(gained, text);
    std::fs::write(&plan, gained).unwrap();
    assert!(app.reload(true));
}

/// Every stored verdict of `u-lib`'s tries records `variables`.
fn tries_judged_with(app: &mut App, variables: &[&str]) {
    let ledger = Ledger::new(&app.config.target);
    let dir = ledger.unit_dir("u-lib").join("attempts");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path().join("attempt-verdict.json");
        let mut v = Verdict::load(&path).unwrap();
        v.inputs.variables = variables.iter().map(|s| s.to_string()).collect();
        v.store(&path).unwrap();
    }
    assert!(app.reload(true));
}

fn u_lib(app: &App) -> &UnitView {
    app.snapshot.unit("u-lib").expect("u-lib")
}

/// The accepted piece: its last check judged its Rust before the plan
/// listed the variable, so it is out of date — said as the plan's doing,
/// with Re-check as the way out; the same check recording the variable is
/// fresh again.
#[test]
fn an_accepted_pieces_check_from_before_the_variable_is_out_of_date() {
    let mut app = app("sharedvar-accepted");
    assert!(u_lib(&app).report.fresh_green());
    plan_gains_the_variable(&mut app);
    let u = u_lib(&app);
    assert_eq!(u.report.verdict.stale, ["exports"]);
    let state = unit_state(u);
    assert_eq!(
        state,
        UnitState::Attention(Cause::ExportsChanged { gained: true })
    );
    let UnitState::Attention(cause) = state else {
        unreachable!()
    };
    assert_eq!(
        cause.words("migration"),
        "the plan now lists a shared variable its last check never looked at — Re-check it"
    );
    assert_eq!(
        cause.short(),
        "the plan now lists a shared variable its last check never looked at — Re-check \
         with the judge"
    );
    assert_eq!(
        crate::next::cause_action(&cause),
        Some(crate::menu::Action::Act(Act::Verify))
    );
    // Lost rather than gained: said the other way round.
    assert_eq!(
        Cause::ExportsChanged { gained: false }.lead(),
        "the plan no longer lists a shared variable its last check expected"
    );
    // The check made with the variable: fresh again.
    let path = Ledger::new(&app.config.target).verdict_latest_path("u-lib");
    let mut v = Verdict::load(&path).unwrap();
    v.inputs.variables = vec![VAR.into()];
    v.store(&path).unwrap();
    assert!(app.reload(true));
    assert!(u_lib(&app).report.verdict.stale.is_empty());
}

/// The person's dead end on u-buffer: a green try judged before the plan
/// gave the piece its variable reads as made for an older plan — not
/// "accept it", Accept and "change with a note" refused with the existing
/// sentences, its row tagged `of an older plan`, the Next line back to
/// asking for its Rust. The same try judged with the variable is
/// acceptable as before.
#[test]
fn a_green_try_from_before_the_variable_is_not_offered_for_accept() {
    let mut app = app("sharedvar-try");
    // A pending piece whose green tries wait for Accept.
    let root = app.config.target.clone();
    std::fs::remove_file(root.join("migration/units/u-lib/oracle-latest.json")).unwrap();
    std::fs::remove_dir_all(root.join("migration/units/u-lib/u_lib_rs")).unwrap();
    let plan = root.join("migration/plan.toml");
    let planned = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(
        &plan,
        planned.replace("status = \"verified\"", "status = \"pending\""),
    )
    .unwrap();
    for e in std::fs::read_dir(root.join("migration/units/u-lib/attempts")).unwrap() {
        let f = e.unwrap().path().join("attempt.json");
        let s = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, s.replace("\"promoted\": true", "\"promoted\": false")).unwrap();
    }
    crate::app::asks::tests::test_program_checked_today(&root, "u-lib");
    assert!(app.reload(true));
    assert_eq!(unit_state(u_lib(&app)), UnitState::RustGreen);
    let green = acceptable(u_lib(&app)).expect("a green try").to_string();
    let before = u_lib(&app)
        .attempts
        .iter()
        .find(|a| a.record.id == green)
        .unwrap();
    assert!(attempt_tags(u_lib(&app), before)
        .iter()
        .all(|t| !t.starts_with("of ")));

    plan_gains_the_variable(&mut app);
    let u = u_lib(&app);
    assert_eq!(acceptable(u), None);
    assert_eq!(unit_state(u), UnitState::RustTried);
    let a = u.attempts.iter().find(|a| a.record.id == green).unwrap();
    assert!(!a.bound && a.older_plan);
    let tags = attempt_tags(u, a);
    assert!(tags.contains(&"of an older plan".to_string()), "{tags:?}");
    assert!(!tags.contains(&"of older C".to_string()), "{tags:?}");
    // Its order: with the older tries, after any made for today's plan.
    assert!(u.attempts.iter().all(|a| !a.bound));
    let next = app.advice(&Selection::Unit("u-lib".into())).unwrap();
    // The chat is off in this fixture: the Next line says its Rust needs
    // the chat, in words, never an Accept; the command is on the card.
    assert_eq!(
        next.text,
        format!(
            "Tried, none accepted — migrating it needs the chat, and {}",
            crate::app::faster::CHAT_OFF_WAY
        )
    );
    assert_eq!(
        next.terminal.as_deref(),
        Some("harness migrate u-lib --no-promote")
    );
    let short = attempts::attempt_dir(&Ledger::new(&root), "u-lib", &green);
    assert!(short.is_dir());
    let accept = app
        .act_argv(Act::Accept, Some("u-lib"), Some(&green), None)
        .expect_err("refused");
    assert_eq!(
        accept,
        format!(
            "try {} was made for an older version of its C or plan — a new try is needed",
            short_id(&green)
        )
    );
    let modify = app
        .act_argv(Act::Modify, Some("u-lib"), Some(&green), Some("a note"))
        .expect_err("refused");
    assert_eq!(
        modify,
        format!(
            "try {} was made for an older version of its C or plan — it cannot be changed with \
             a note",
            short_id(&green)
        )
    );
    // Its card says why the tag.
    app.select(Selection::Attempt("u-lib".into(), green.clone()));
    let screen = text(&render(&mut app, 200, 50));
    assert!(screen.contains("of an older plan"), "{screen}");
    // The piece's own card counts such a try apart from a green one Accept
    // can take ("1 green" beside "No Rust yet" read as a contradiction in
    // the first real plan run, 2026-12-09).
    app.select(Selection::Unit("u-lib".into()));
    let card = text(&render(&mut app, 200, 50));
    assert!(
        card.contains(
            "Tries: 3 — 2 green of an older plan, 1 red (listed under its row in the tree)"
        ),
        "{card}"
    );
    // At 80 columns the line wraps, nothing cut.
    let narrow = text(&render(&mut app, 80, 40));
    assert!(
        narrow.contains("Tries: 3 — 2 green of an older plan, 1 red (listed"),
        "{narrow}"
    );

    // The same tries judged with the variable: acceptable as before.
    tries_judged_with(&mut app, &[VAR]);
    let u = u_lib(&app);
    assert_eq!(acceptable(u), Some(green.as_str()));
    assert_eq!(unit_state(u), UnitState::RustGreen);
    assert!(app
        .act_argv(Act::Accept, Some("u-lib"), Some(&green), None)
        .is_ok());
    app.select(Selection::Unit("u-lib".into()));
    let card = text(&render(&mut app, 200, 50));
    assert!(card.contains("Tries: 3 — 2 green, 1 red (listed"), "{card}");
    // A try with no stored verdict keeps the old rule: bound by its C and
    // test program alone.
    std::fs::remove_file(short.join("attempt-verdict.json")).unwrap();
    tries_judged_with_none_but(&mut app, &green);
    let a = u_lib(&app)
        .attempts
        .iter()
        .find(|a| a.record.id == green)
        .unwrap();
    assert!(a.bound && !a.older_plan);
}

/// Re-read after the other tries' verdicts go back to judging without
/// the variable; `keep` has none stored.
fn tries_judged_with_none_but(app: &mut App, keep: &str) {
    let ledger = Ledger::new(&app.config.target);
    let dir = ledger.unit_dir("u-lib").join("attempts");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap().path();
        if entry.ends_with(keep) {
            continue;
        }
        let path = entry.join("attempt-verdict.json");
        let mut v = Verdict::load(&path).unwrap();
        v.inputs.variables.clear();
        v.store(&path).unwrap();
    }
    assert!(app.reload(true));
}

/// The card's first line counts the shared variables beside the functions
/// (singular and plural), and a group beneath names each, as Functions
/// does; a piece with none keeps its words.
#[test]
fn the_card_names_the_shared_variables() {
    let app = app_of("targets/zopfli", "sharedvar-card");
    let mut unit = app.snapshot.unit("u-cache").expect("u-cache").clone();
    let lines = summary_text(&app, &unit, 80);
    assert!(
        lines.contains(&"  5 exported functions in 1 file — src/zopfli/cache.c".to_string()),
        "{lines:#?}"
    );
    assert!(
        !lines.iter().any(|l| l.contains("shared variable")),
        "{lines:#?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("Shared variables")),
        "{lines:#?}"
    );

    unit.unit.variables = vec!["cache_empty".into()];
    let lines = summary_text(&app, &unit, 80);
    assert!(
        lines.contains(
            &"  5 exported functions and 1 shared variable in 1 file — src/zopfli/cache.c"
                .to_string()
        ),
        "{lines:#?}"
    );
    let groups = summary_groups(&lines);
    assert_eq!(
        groups.last().map(String::as_str),
        Some("Shared variables (1)  a variable other files use"),
        "{lines:#?}"
    );
    let at = lines
        .iter()
        .position(|l| l.starts_with("Shared variables"))
        .unwrap();
    assert_eq!(lines[at + 1], "  cache_empty", "{lines:#?}");

    unit.unit.variables = vec!["cache_empty".into(), "cache_base".into()];
    let lines = summary_text(&app, &unit, 80);
    assert!(
        lines.contains(
            &"  5 exported functions and 2 shared variables in 1 file — src/zopfli/cache.c"
                .to_string()
        ),
        "{lines:#?}"
    );
    let groups = summary_groups(&lines);
    assert_eq!(
        groups.last().map(String::as_str),
        Some("Shared variables (2)  variables other files use"),
        "{lines:#?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("cache_empty") && l.contains("cache_base")),
        "{lines:#?}"
    );
}
