//! Space does the next step, from anywhere (docs/COCKPIT-WRAPPER-DESIGN.md
//! §9.8, point 1): the rule itself walked over every fixture, row kind and
//! state the suite builds — every Next line carries a step Space can do, or
//! only reports a command running or an answer awaited — then the screens:
//! an act, a choice, a step on another row, a row with nothing to do, a
//! finished tool, a command running, the chat, a dialog, a click on the
//! line, the suffix and the hint bar, and the tool row walking the speed
//! journey in order.

use super::*;
use crate::app::tests::dialog_argv;
use crate::app::SpaceStep;
use crate::menu::Action;
use crate::next::{Advice, SPACE_SUFFIX, TOOL_DONE};

/// The Next sentences that only report — a command running (a harness
/// command writing a piece's records, a measurement), an answer awaited in
/// a file, the chat answering, a step outside the cockpit (the command
/// line while the chat is off, a crate changed outside the harness) — and
/// so carry no step: Space says why there is nothing to do now.
const REPORTS: &[&str] = &[
    "is being accepted — nothing to do",
    "is being re-checked — nothing to do",
    "records — nothing to do",
    "nothing to do — wait a few seconds for it to finish",
    "measuring speed — ",
    "the chat is answering",
    "waiting for your answer: ",
    "a try has not finished — it may still be running elsewhere",
    "(the chat is off)",
    "the chat does that, and it is unavailable",
    "harness override",
    "change its Rust as said below",
];

/// The words of a step that needs the chat while it is off.
const CHAT_NEEDED: &str = "needs the chat, and the chat is off";

fn is_report(text: &str) -> bool {
    REPORTS.iter().any(|r| text.contains(r))
}

/// Every row of `app`'s tool screen the suite can select: the tool row,
/// the groups, each piece with its Rust and tries, each feature, Speed,
/// each folder, file and the first function of each file.
pub(super) fn rows_of(app: &App) -> Vec<Selection> {
    let mut rows = vec![
        Selection::Project,
        Selection::Units,
        Selection::Features,
        Selection::Speed,
    ];
    if app.project.is_some() {
        rows.push(Selection::ProjectHome);
    }
    for u in &app.snapshot.units {
        let id = u.unit.id.clone();
        rows.push(Selection::Unit(id.clone()));
        if u.crate_dir.is_some() {
            rows.push(Selection::Crate(id.clone()));
        }
        for a in &u.attempts {
            rows.push(Selection::Attempt(id.clone(), a.record.id.clone()));
        }
    }
    for f in &app.features.features {
        rows.push(Selection::Feature(f.id.clone()));
    }
    let mut dirs = std::collections::BTreeSet::new();
    for f in &app.files.files {
        if let Some((d, _)) = f.path.rsplit_once('/') {
            dirs.insert(d.to_string());
        }
        rows.push(Selection::File(f.path.clone()));
        if let Some(func) = f.functions.first() {
            rows.push(Selection::Function(f.path.clone(), func.name.clone()));
        }
    }
    rows.extend(dirs.into_iter().map(Selection::Dir));
    rows
}

/// What the screen shows that Space changed: the overlay, the focus, the
/// chat's input, the screen (tool or Project view).
fn fingerprint(app: &App) -> (String, Focus, String, bool) {
    let mode = match &app.mode {
        Mode::Normal => "normal".to_string(),
        other => format!("{:?}", std::mem::discriminant(other)),
    };
    (
        mode,
        app.focus,
        app.chat.input.text.clone(),
        app.in_project_view(),
    )
}

/// The rule on the row `sel` of `app` (left as it was found): its Next
/// line carries a step Space does, or only reports. `Err` names the row
/// and the sentence.
fn check_row(app: &mut App, sel: &Selection, label: &str) -> Result<(), String> {
    app.mode = Mode::Normal;
    app.focus = Focus::Files;
    app.notice = None;
    app.select(sel.clone());
    let Some(next) = app.pane_next(sel) else {
        // Only the tool row (and its Pieces) with nothing matched may have
        // no line; Space then says the tool is done.
        if matches!(sel, Selection::Project | Selection::Units) {
            return Ok(());
        }
        return Err(format!("{label} {sel:?}: no Next line"));
    };
    if !next.has_step() && !next.is_done() {
        if is_report(&next.text) {
            return Ok(());
        }
        // The person picks the program: Space only says so, and changes
        // nothing (the cold walk on cJSON, 2026-12-14).
        if next.text == crate::app::PICK_PROGRAM {
            let before = fingerprint(app);
            let command = app.space();
            let said = app.notice.as_ref().map(|n| n.text.clone());
            let unchanged = command == Command::None && fingerprint(app) == before;
            app.mode = Mode::Normal;
            app.select(sel.clone());
            return if unchanged && said.as_deref() == Some(crate::app::PICK_PROGRAM) {
                Ok(())
            } else {
                Err(format!(
                    "{label} {sel:?}: Space on the pick line did more (said {said:?})"
                ))
            };
        }
        // A step that needs the chat, while it is off: Space says the
        // sentence, and changes nothing (the cold walk of 2026-12-15).
        if next.text.contains(CHAT_NEEDED) {
            let before = fingerprint(app);
            let command = app.space();
            let said = app.notice.as_ref().map(|n| n.text.clone());
            let unchanged = command == Command::None && fingerprint(app) == before;
            app.mode = Mode::Normal;
            app.select(sel.clone());
            return if unchanged && said.as_deref() == Some(next.text.as_str()) {
                Ok(())
            } else {
                Err(format!(
                    "{label} {sel:?}: Space on a chat-off line did more (said {said:?})"
                ))
            };
        }
        return Err(format!("{label} {sel:?}: no step: {:?}", next.text));
    }
    let before = fingerprint(app);
    let back = app.back.clone();
    let command = app.space();
    let after = fingerprint(app);
    let notice = app.notice.as_ref().map(|n| n.text.clone());
    let ok = command != Command::None
        || after != before
        // The tool done: said, from its line or from the row reached (a
        // piece "below" a feature that has nothing left to do).
        || notice.as_deref().is_some_and(|n| n.starts_with(TOOL_DONE))
        // An act the row offers that cannot run now says why (its greyed
        // reason, "{label}: {why}"): Space found it.
        || notice.as_deref().is_some_and(|n| n.contains(": "))
        // The row reached needs the chat, which is off: its sentence, said.
        || notice.as_deref().is_some_and(|n| n.contains(CHAT_NEEDED))
        // The row reached only reports (a command running, a crate changed
        // outside the harness): Space says why there is nothing to do now.
        || notice.is_some()
            && app
                .pane_next(&app.selection.clone())
                .is_some_and(|a| is_report(&a.text) || is_report(&a.text.to_lowercase()));
    app.mode = Mode::Normal;
    app.back = back;
    app.select(sel.clone());
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{label} {sel:?}: Space did nothing for {:?} (notice {notice:?})",
            next.text
        ))
    }
}

/// Every row of `app`, `label` naming the fixture.
fn walk(app: &mut App, label: &str, failures: &mut Vec<String>) {
    for sel in rows_of(app) {
        if let Err(e) = check_row(app, &sel, label) {
            failures.push(e);
        }
    }
}

/// The piece states a row can carry, each forced on every piece in turn.
fn states() -> Vec<UnitState> {
    use crate::files::Busy;
    vec![
        UnitState::Blocked,
        UnitState::Busy(Busy::Rechecking),
        UnitState::Busy(Busy::Writing),
        UnitState::Attention(Cause::Contradiction),
        UnitState::Attention(Cause::StaleVerdict),
        UnitState::Attention(Cause::CalleeChanged(vec!["u-hash".into()])),
        UnitState::Attention(Cause::SourceChanged),
        UnitState::Attention(Cause::ChangedOutside),
        UnitState::Attention(Cause::NoEvidence),
        UnitState::Failing,
        UnitState::MovesLast,
        UnitState::NoTestPossible,
        UnitState::Waiting,
        UnitState::ChatAnswering,
        UnitState::RustGreen,
        UnitState::RustTried,
        UnitState::TestProgramReady,
        UnitState::TestProgramStale,
        UnitState::NoTestProgram,
        UnitState::Migrated(Origin::Pipeline),
        UnitState::OriginUnknown,
    ]
}

/// The other pieces of zopfli out of the way (blocked), the features
/// file's question set aside: the tool row reaches the speed journey.
pub(super) fn only_u001(app: &mut App) {
    for (u, info) in app.snapshot.units.iter().zip(app.files.units.iter_mut()) {
        if u.unit.id != super::make_faster::U {
            info.state = UnitState::Blocked;
        }
    }
    app.features.no_single_main = true;
}

/// Every fixture, row kind and state the suite builds for the walk, each
/// handed to `visit` with its label (also the words' scan, `words.rs`).
pub(super) fn each_fixture(tag: &str, mut visit: impl FnMut(&mut App, &str)) {
    // The small project: every piece in Rust; then each state forced.
    let mut app = crate::app::tests::app(tag);
    visit(&mut app, "read_scalefactors");
    for state in states() {
        let mut app = app_of("targets/zopfli", &format!("{tag}-states"));
        for (u, info) in app
            .snapshot
            .units
            .iter_mut()
            .zip(app.files.units.iter_mut())
        {
            info.state = state.clone();
            // The state as the read model makes it: its C changed since the
            // plan in its report too.
            if state == UnitState::Attention(Cause::SourceChanged) {
                u.report.source_fresh = false;
            }
        }
        visit(&mut app, &format!("zopfli all {state:?}"));
    }
    // zopfli as it is, with its speed measured, slower, a budget.
    let mut app = app_of("targets/zopfli", &format!("{tag}-zopfli"));
    visit(&mut app, "zopfli");
    let mut app = write_speed_results(&app_of("targets/zopfli", &format!("{tag}-speed")), false);
    visit(&mut app, "zopfli speed");
    let mut app = write_speed_results(&app_of("targets/zopfli", &format!("{tag}-stale")), true);
    visit(&mut app, "zopfli speed out of date");
    let slow = super::make_faster::slower(&format!("{tag}-slower"));
    for p in [None, Some(2), Some(10)] {
        let mut app = super::speed_budget::with_budget(
            &slow,
            &harness_core::perf::budget::Budget {
                percent: p,
                accepted: Vec::new(),
            },
        );
        visit(&mut app, &format!("slower, budget {p:?}"));
        only_u001(&mut app);
        visit(&mut app, &format!("slower alone, budget {p:?}"));
    }
    // The round after Make it faster: a faster try waiting, a red one,
    // callers out of date, the piece's Rust changed.
    let mut app =
        super::make_faster::add_try(&slow, super::make_faster::FASTER, "green", true, false);
    visit(&mut app, "a faster try");
    let mut app =
        super::make_faster::add_try(&slow, super::make_faster::FASTER, "red", true, false);
    visit(&mut app, "a red faster try");
    for behind in [false, true] {
        let mut app = super::make_faster::slower(&format!("{tag}-callers-{behind}"));
        super::make_faster::callers_out_of_date(&mut app, behind);
        visit(&mut app, &format!("callers, behind {behind}"));
    }
    let mut app = super::make_faster::changed_rust(&slow);
    visit(&mut app, "its Rust changed");
    only_u001(&mut app);
    visit(&mut app, "its Rust changed, alone");
    // Each speed group and each features group.
    for group in [
        crate::speed::Group::NoFile,
        crate::speed::Group::NoWorkload,
        crate::speed::Group::FileError("bad".into()),
        crate::speed::Group::NotYetRun,
        crate::speed::Group::COnly,
    ] {
        let mut app = crate::app::tests::app(&format!("{tag}-speed-groups"));
        app.speed.group = group.clone();
        visit(&mut app, &format!("speed {group:?}"));
    }
    let mut app = zopfli_with_features(&format!("{tag}-features"), FEATURES_TOML);
    visit(&mut app, "features, not mapped");
    write_current_map(&app);
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    visit(&mut app, "features, mapped");
    // The chat on and ready: its items are the steps.
    let mut app = super::make_faster::slower(&format!("{tag}-chat"));
    super::project::with_chat(&mut app);
    visit(&mut app, "the chat on");
}

/// The rule itself (§9.8): over every fixture, row kind and state the
/// suite builds, every Next line has a step Space can do — an act whose
/// dialog opens (or whose greyed reason is said), a menu on its
/// recommended item, a row to go to whose own line then has one — or is
/// one of the sentences that only report ([`REPORTS`]).
#[test]
fn every_next_line_has_a_step_space_can_do() {
    let mut failures = Vec::new();
    each_fixture("space-walk", |app, label| walk(app, label, &mut failures));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The Project view's screens the walk reads, before a map, with a guess,
/// with the chat on, a stated map with a decision, a tool: each handed to
/// `visit` with its label.
pub(super) fn each_project_screen(tag: &str, mut visit: impl FnMut(&mut App, &str)) {
    let (_tmp, root) = super::project::project(tag);
    let mut app = super::project::cockpit(&root);
    visit(&mut app, "no map");
    super::project::guessed_map(&root);
    app.reload_project();
    visit(&mut app, "a guess");
    super::project::with_chat(&mut app);
    visit(&mut app, "a guess, the chat on");
    crate::project::tests::write_map(&root, &crate::project::tests::map_text("stated", false));
    app.reload_project();
    visit(&mut app, "a decision");
    let dir = harness_core::config::tool_dir(&root, "t-unlzg");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("harness.toml"), "schema_version = 2\n").unwrap();
    app.reload_project();
    visit(&mut app, "a tool");
    // The project's tests and examples: their rows folded, then opened.
    for (source, label) in [("guessed", "groups, a guess"), ("stated", "groups")] {
        crate::project::tests::write_map(&root, &super::project_groups::groups_map(source, true));
        app.reload_project();
        visit(&mut app, &format!("{label}, folded"));
        for g in [
            crate::project::Group::Tests,
            crate::project::Group::Examples,
        ] {
            app.expansion.set(&Selection::ProjectGroup(g), true);
        }
        app.rebuild_rows();
        visit(&mut app, &format!("{label}, opened"));
    }
}

/// The selectable rows of the Project view now.
pub(super) fn project_rows(app: &App) -> Vec<Selection> {
    app.rows
        .iter()
        .filter_map(|r| r.selection().cloned())
        .collect()
}

/// The Project view's line on every row, before a map, with a guess, a
/// stated map with a decision, tools: Space does its step from any row.
#[test]
fn the_project_views_next_line_has_a_step_from_every_row() {
    let mut failures = Vec::new();
    each_project_screen("space-walk", |app, label| {
        for sel in project_rows(app) {
            if let Err(e) = check_row(app, &sel, label) {
                failures.push(e);
            }
        }
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The View pane's text at `width` columns, for the selection.
fn screen(app: &mut App, width: u16) -> String {
    // Below 80 columns one pane shows at a time: the View, where the line is.
    if width < 80 {
        app.focus = Focus::View;
    }
    text(&render(app, width, 40))
}

/// The screen's lines joined, the frames and padding taken out, so a line
/// wrapped at 54 columns reads whole.
fn flat(screen: &str) -> String {
    screen
        .lines()
        .map(|l| {
            l.split('│')
                .rfind(|p| !p.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A piece that needs a re-check: Space opens Re-check's own dialog, its
/// command whole — what choosing the menu item does; nothing runs.
#[test]
fn space_on_a_row_with_an_act_opens_its_dialog() {
    for width in [54, 120] {
        let mut app = crate::app::tests::app(&format!("space-act-{width}"));
        let plan = app.config.target.join("migration/plan.toml");
        let plan_text = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            plan_text.replace("status = \"verified\"", "status = \"pending\""),
        )
        .unwrap();
        assert!(app.reload(true));
        app.select(Selection::Unit("u-lib".into()));
        let shown = screen(&mut app, width);
        assert!(
            flat(&shown).contains("Re-check with the judge — press Space"),
            "{width}: {shown}"
        );
        assert_eq!(key(&mut app, ' '), Command::None);
        let argv = dialog_argv(&app);
        assert!(argv.iter().any(|a| a == "verify"), "{argv:?}");
        assert!(argv.iter().any(|a| a == "u-lib"), "{argv:?}");
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        // Its command behind `c`, never in its words.
        let shown = screen(&mut app, width);
        assert!(!shown.contains("verify"), "{width}: {shown}");
        key(&mut app, 'c');
        let shown = screen(&mut app, width);
        assert!(shown.contains("verify"), "{width}: {shown}");
        // Esc: nothing ran.
        code(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
        assert!(!app.running);
    }
}

/// A piece slower than the C, no budget: accept it as it is, or Make it
/// faster — Space opens its menu, Accept its speed first and highlighted.
#[test]
fn space_on_a_choice_opens_the_menu_on_the_recommended_item() {
    for width in [54, 120] {
        let mut app = super::make_faster::slower(&format!("space-choice-{width}"));
        super::project::with_chat(&mut app);
        app.select(Selection::Unit(super::make_faster::U.into()));
        let next = app.pane_next(&app.selection.clone()).unwrap();
        assert!(next.choice, "{next:?}");
        assert_eq!(app.space_step(&next), SpaceStep::Menu);
        key(&mut app, ' ');
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu: {:?}", app.mode)
        };
        assert_eq!(m.items[0].label, "Accept its speed as it is");
        assert_eq!(m.focus, 0);
        assert!(m.reason.is_some());
        let shown = screen(&mut app, width);
        assert!(shown.contains("Accept its speed as it is"), "{shown}");
        assert!(shown.contains("↳ recommended:"), "{width}: {shown}");
    }
}

/// The Speed row's step lives on the piece (it is raised): Space goes to
/// the piece and opens its menu on the recommended item, in the same press;
/// Esc closes the menu, and Esc again comes back to the Speed row.
#[test]
fn space_goes_to_the_row_its_step_lives_on_and_esc_comes_back() {
    for width in [54, 120] {
        let mut app = super::make_faster::slower(&format!("space-go-{width}"));
        super::project::with_chat(&mut app);
        app.select(Selection::Speed);
        let shown = screen(&mut app, width);
        assert!(
            flat(&shown).contains("make it faster or accept it — press Space"),
            "{width}: {shown}"
        );
        key(&mut app, ' ');
        // Space reached another row: the tree has the keys, as after a
        // followed link.
        assert_eq!(app.focus, Focus::Files);
        assert_eq!(app.selection, Selection::Unit(super::make_faster::U.into()));
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu: {:?}", app.mode)
        };
        assert_eq!(m.items[0].label, "Accept its speed as it is");
        let shown = text(&render(&mut app, width, 40));
        assert!(shown.contains("↳ recommended:"), "{width}: {shown}");
        code(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
        // A second key, not a repeat of the first.
        app.on_key(
            KeyEvent::from(KeyCode::Esc),
            Instant::now() + std::time::Duration::from_secs(2),
        );
        assert_eq!(app.selection, Selection::Speed);
    }
}

/// A folder has nothing to do: its line says so and names the tool's next
/// step, which Space takes from the row it lives on.
#[test]
fn a_row_with_nothing_to_do_takes_the_tools_step() {
    for width in [54, 120] {
        let mut app = app_of("targets/zopfli", &format!("space-idle-{width}"));
        let tool = app.next_step().unwrap();
        let dir = app
            .files
            .files
            .iter()
            .find_map(|f| f.path.rsplit_once('/').map(|(d, _)| d.to_string()))
            .unwrap();
        app.select(Selection::Dir(dir.clone()));
        let next = app.pane_next(&app.selection.clone()).unwrap();
        // The tool's step itself, naming its piece — never "nothing to do
        // here" before it (the cold walk of 2026-12-15).
        assert_eq!(next.text, tool.text);
        assert!(next.text.starts_with("Open u-cache, "), "{}", next.text);
        let shown = screen(&mut app, width);
        assert!(
            flat(&shown).contains("Next: Open u-cache, "),
            "{width}: {shown}"
        );
        assert!(
            !flat(&shown).contains("Nothing to do here"),
            "{width}: {shown}"
        );
        assert!(flat(&shown).contains("— press Space"), "{width}: {shown}");
        key(&mut app, ' ');
        assert_ne!(app.selection, Selection::Dir(dir.clone()), "{:?}", tool);
        assert!(
            !matches!(app.mode, Mode::Normal) || app.notice.is_some(),
            "{:?} {:?}",
            app.mode,
            app.notice
        );
        // Esc back along the jump (after the menu or dialog it opened).
        app.mode = Mode::Normal;
        code(&mut app, KeyCode::Esc);
        assert_eq!(app.selection, Selection::Dir(dir));
    }
}

/// The model state of a finished tool: u001 in Rust, measured, its speed
/// accepted; the other pieces out of the way; no features question.
pub(super) fn finished(tag: &str) -> App {
    let app = finished_without_report(tag);
    // The whole program checked on real inputs since, every run the same.
    let mut app = super::inputs::with_report(&app, |_| {});
    only_u001(&mut app);
    app
}

/// [`finished`] before the whole program was checked on real inputs.
pub(super) fn finished_without_report(tag: &str) -> App {
    let slow = super::make_faster::slower(tag);
    let mut entry = slow.speed.accept_preview(super::make_faster::U).unwrap();
    entry.on = "2026-12-02".into();
    let mut app = super::speed_budget::with_budget(
        &slow,
        &harness_core::perf::budget::Budget {
            percent: Some(2),
            accepted: vec![entry],
        },
    );
    only_u001(&mut app);
    app
}

/// A finished tool: the tool row's line is done as far as this version
/// goes (its suffix only the real-inputs runs that agreed); Space says so; a row with nothing to do says the
/// tool is done.
#[test]
fn a_finished_tool_says_so_and_space_too() {
    for width in [54, 120] {
        let mut app = finished(&format!("space-done-{width}"));
        let tool = app.next_step().unwrap();
        assert!(tool.is_done(), "{tool:?}");
        app.select(Selection::Project);
        let shown = screen(&mut app, width);
        assert!(
            flat(&shown).contains("Next: Done as far as this version goes"),
            "{shown}"
        );
        assert!(!shown.contains("press Space"), "{width}: {shown}");
        key(&mut app, ' ');
        let done = app.tool_done();
        assert!(done.starts_with(TOOL_DONE), "{done}");
        assert_eq!(
            app.notice.as_ref().map(|n| n.text.as_str()),
            Some(done.as_str())
        );
        assert_eq!(app.selection, Selection::Project);
        app.select(Selection::Unit(super::make_faster::U.into()));
        let next = app.pane_next(&app.selection.clone()).unwrap();
        assert_eq!(next.text, done);
        let shown = screen(&mut app, width);
        assert!(
            flat(&shown).contains(&format!("Next: {TOOL_DONE}")),
            "{width}: {shown}"
        );
        app.notice = None;
        key(&mut app, ' ');
        assert_eq!(
            app.notice.as_ref().map(|n| n.text.as_str()),
            Some(done.as_str())
        );
    }
}

/// While a command runs: the busy words, nothing else; the line has no
/// suffix.
#[test]
fn while_a_command_runs_space_says_so() {
    for width in [54, 120] {
        let mut app = app_of("targets/zopfli", &format!("space-busy-{width}"));
        app.select(Selection::Project);
        app.running = true;
        let shown = screen(&mut app, width);
        assert!(!shown.contains("press Space"), "{width}: {shown}");
        key(&mut app, ' ');
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(app.selection, Selection::Project);
        assert_eq!(
            app.notice.as_ref().map(|n| n.text.as_str()),
            Some("a command is running (one at a time)")
        );
    }
}

/// In the chat pane Space is typed; in a dialog it keeps what it does
/// (it scrolls, nothing is pressed).
#[test]
fn space_types_in_the_chat_and_scrolls_a_dialog() {
    let mut app = super::make_faster::slower("space-chat");
    super::project::with_chat(&mut app);
    app.focus = Focus::Chat;
    key(&mut app, 'a');
    key(&mut app, ' ');
    key(&mut app, 'b');
    assert_eq!(app.chat.input.text, "a b");
    assert!(matches!(app.mode, Mode::Normal));
    // A dialog: Space scrolls it, the dialog stays.
    app.chat.input.take();
    app.focus = Focus::Files;
    app.select(Selection::Speed);
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    let measure = m
        .items
        .iter()
        .find(|i| i.action == Action::Act(crate::app::Act::Measure))
        .cloned()
        .unwrap();
    app.mode = Mode::Normal;
    app.choose(&measure);
    let before = dialog_argv(&app);
    for width in [54, 120] {
        render(&mut app, width, 40);
        key(&mut app, ' ');
        assert_eq!(dialog_argv(&app), before);
    }
    code(&mut app, KeyCode::Esc);
    assert!(!app.running);
}

/// A click on the Next line does what Space does.
#[test]
fn a_click_on_the_next_line_is_space() {
    for width in [54, 120] {
        let mut app = super::make_faster::slower(&format!("space-click-{width}"));
        super::project::with_chat(&mut app);
        app.select(Selection::Speed);
        screen(&mut app, width);
        let t = Instant::now();
        click_on(&mut app, &Hit::Next, t + ms(1000));
        assert_eq!(
            app.selection,
            Selection::Unit(super::make_faster::U.into()),
            "{width}"
        );
        assert!(matches!(app.mode, Mode::Menu(_)), "{width}: {:?}", app.mode);
    }
}

/// The suffix (plain, not bold) and the hint bar's first entry, at 54
/// columns and wide; the card ends with the same line.
#[test]
fn the_line_says_press_space_and_the_bar_names_it() {
    for width in [54u16, 120] {
        let mut app = app_of("targets/zopfli", &format!("space-suffix-{width}"));
        app.select(Selection::Project);
        screen(&mut app, width);
        let buffer = render(&mut app, width, 40);
        let shown = text(&buffer);
        assert!(flat(&shown).contains("— press Space"), "{width}: {shown}");
        let bar = shown.lines().last().unwrap();
        assert!(
            bar.trim_start().starts_with("Space next step"),
            "{width}: {bar}"
        );
        // The suffix is not bold; the sentence is.
        let (x, y) = (0..buffer.area.height)
            .find_map(|y| {
                let row: String = (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect();
                row.find("press Space")
                    .map(|i| (row[..i].chars().count() as u16, y))
            })
            .unwrap();
        assert!(
            !buffer[(x, y)]
                .style()
                .add_modifier
                .contains(ratatui::style::Modifier::BOLD),
            "{width}"
        );
        let card = crate::explain::explain(&app, &Selection::Project).card;
        assert!(card.last().unwrap().ends_with(SPACE_SUFFIX), "{card:#?}");
    }
}

/// The tool row walks the speed journey in order, Space from it at each
/// step: accept the faster try → re-check the pieces that call it →
/// measure the piece → measure the program → the budget's reading (make it
/// faster, or accept its speed) → done.
#[test]
fn the_tool_row_walks_the_speed_journey_in_order() {
    use super::make_faster::{add_try, callers_out_of_date, changed_rust, slower, FASTER, U};
    let base = slower("space-journey");
    let tool = |app: &mut App| -> Advice {
        app.mode = Mode::Normal;
        app.select(Selection::Project);
        app.next_step().unwrap()
    };
    // 1. Accept the faster try: Space goes to its try and opens Accept.
    let mut app = add_try(&base, FASTER, "green", true, false);
    only_u001(&mut app);
    let next = tool(&mut app);
    assert!(
        next.text.starts_with(&format!("Accept {U}'s faster try")),
        "{next:?}"
    );
    key(&mut app, ' ');
    assert_eq!(app.selection, Selection::Attempt(U.into(), FASTER.into()));
    let argv = dialog_argv(&app);
    assert!(argv.iter().any(|a| a == "promote"), "{argv:?}");
    assert!(argv.iter().any(|a| a == FASTER), "{argv:?}");
    // 2. Accepted: the pieces that call it, re-checked together.
    let mut app = super::make_faster::drop_try(&base, FASTER);
    callers_out_of_date(&mut app, true);
    let next = tool(&mut app);
    assert!(
        matches!(next.action, Some(Action::OpenUnit(_)))
            || next.action == Some(Action::Act(crate::app::Act::RecheckBehind)),
        "{next:?}"
    );
    key(&mut app, ' ');
    // The first caller (in plan order), re-checked: its dialog — or, in this
    // model state whose callers have no crate on disk (so no Re-check is
    // offered there), Space stops on it.
    match &app.mode {
        Mode::Dialog(_) => {
            let argv = dialog_argv(&app);
            assert!(argv.iter().any(|a| a == "verify"), "{argv:?}");
        }
        other => {
            assert!(
                matches!(app.selection, Selection::Unit(ref u) if u != U),
                "{other:?} {:?}",
                app.selection
            );
        }
    }
    // From here every piece is in Rust and checked: the tool row leads only
    // to the finish, never to speed (the cold walk of 2026-12-15) — each
    // speed step stays on its own row, and Space there does it.
    // 3. Its Rust changed since its speed was measured: the piece's row
    // measures it.
    let mut app = changed_rust(&base);
    only_u001(&mut app);
    let next = tool(&mut app);
    assert_eq!(next.text, crate::inputs::CHECK_NEXT, "{next:?}");
    app.select(Selection::Unit(U.into()));
    let own = app.advice(&app.selection.clone()).unwrap();
    assert_eq!(own.text, "Measure this piece's speed — its Rust changed");
    key(&mut app, ' ');
    let argv = dialog_argv(&app);
    assert!(argv.iter().any(|a| a.ends_with(U)), "{argv:?}");
    // 4. The piece measured, the program's rows out of date: the Speed
    // row measures it.
    let mut app = program_changed(&slower("space-journey-program"));
    only_u001(&mut app);
    app.speed.measurable.push("u-tree".into());
    let next = tool(&mut app);
    assert!(!next.text.contains("Measure"), "{next:?}");
    app.select(Selection::Speed);
    let own = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        own.text,
        "Measure the program as it stands — it was last measured before u001-katajainen's \
         Rust changed"
    );
    key(&mut app, ' ');
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    // 5. The budget's reading: slower than the C, not accepted — the
    // piece's own menu, accept its speed or make it faster.
    let mut app = slower("space-journey-raised");
    only_u001(&mut app);
    let next = tool(&mut app);
    assert_ne!(next.action, Some(Action::OpenUnit(U.into())), "{next:?}");
    app.select(Selection::Unit(U.into()));
    key(&mut app, ' ');
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu: {:?}", app.mode)
    };
    assert_eq!(m.items[0].label, "Accept its speed as it is");
    // 6. Its speed accepted: done.
    let mut app = finished("space-journey-done");
    let next = tool(&mut app);
    assert!(next.is_done(), "{next:?}");
    key(&mut app, ' ');
    assert_eq!(
        app.notice.as_ref().map(|n| n.text.clone()),
        Some(app.tool_done())
    );
}

/// `app`'s program-as-it-stands rows recorded another digest of u001's
/// Rust than its crate's now; its own rows are as measured.
fn program_changed(app: &App) -> App {
    use harness_core::perf::results as res;
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
    let other = format!("blake3:{}", "3".repeat(64));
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
    super::make_faster::reread(app)
}

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// A finished piece takes the tool's own next step, which names its piece
/// ("Open u-cache, the next piece to move (1 of 10 in Rust)"), and Space
/// does it — never "Nothing to do here" before an action; the last piece
/// to move is called so (the cold walk of 2026-12-15).
#[test]
fn a_finished_piece_takes_the_tools_step() {
    let mut app = app_of("targets/zopfli", "space-finished-piece");
    let tool = app.next_step().unwrap();
    assert_eq!(
        tool.text,
        "Open u-cache, the next piece to move (1 of 10 in Rust)"
    );
    let done = Selection::Unit("u001-katajainen".into());
    app.select(done.clone());
    let next = app.advice(&done).unwrap();
    assert_eq!(next.text, tool.text);
    assert_eq!(next.action, Some(Action::OpenUnit("u-cache".into())));
    let screen = text(&render(&mut app, 80, 30));
    show("a finished piece, at 80 columns", &screen);
    assert!(!screen.contains("Nothing to do here"), "{screen}");
    assert!(screen.contains("Step 6 of 8: Test program"), "{screen}");
    // Space: to u-cache.
    key(&mut app, ' ');
    assert_eq!(app.selection, Selection::Unit("u-cache".into()));
    // Its menu (the chat on): the piece's own next action first; no
    // Re-check (no Rust).
    app.mode = Mode::Normal;
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu: {:?}", app.mode)
    };
    assert!(
        m.items[0].label.starts_with("Make the test program"),
        "{:?}",
        m.items
    );
    assert!(
        !m.items.iter().any(|i| i.label == "Re-check with the judge"),
        "{:?}",
        m.items
    );
    let shown = text(&render(&mut app, 80, 30));
    show("u-cache's menu, at 80 columns", &shown);
    // The last piece to move.
    let mut app = app_of("targets/zopfli", "space-last-piece");
    let last = app
        .snapshot
        .units
        .iter()
        .zip(app.files.units.iter())
        .filter(|(_, i)| i.state.before_rust())
        .map(|(u, _)| u.unit.id.clone())
        .next_back()
        .unwrap();
    for (u, info) in app.snapshot.units.iter().zip(app.files.units.iter_mut()) {
        if info.state.before_rust() && u.unit.id != last {
            info.state = UnitState::Migrated(crate::files::Origin::Pipeline);
        }
    }
    let tool = app.next_step().unwrap();
    assert_eq!(
        tool.text,
        format!("Open {last}, the last piece to move (9 of 10 in Rust)")
    );
}

/// A try waiting for its Accept is the step shown on a piece whose own
/// stages are all done: "Step 8 of 8: Accept Rust", never "All 8 steps
/// done" beside a Next line that names something (the cold walk of
/// 2026-12-15).
#[test]
fn a_try_waiting_for_its_accept_is_the_step_shown() {
    use super::make_faster::{add_try, slower, FASTER, U};
    let mut app = add_try(&slower("space-step-accept"), FASTER, "green", true, false);
    only_u001(&mut app);
    app.select(Selection::Unit(U.into()));
    let next = app.advice(&app.selection.clone()).unwrap();
    assert!(next.text.starts_with("Accept the faster try "), "{next:?}");
    assert_eq!(app.journey().short(), "Step 8 of 8: Accept Rust");
    let screen = text(&render(&mut app, 80, 30));
    show("a try waiting, its step at 80 columns", &screen);
    assert!(!screen.contains("All 8 steps done"), "{screen}");
}

/// A changed try accepted: the cursor goes back to its piece's row, where
/// the next step is, not the try's row (the checker's walk of 2026-12-15).
#[test]
fn an_accepted_try_puts_the_cursor_on_its_piece() {
    use super::make_faster::{add_try, slower, FASTER, U};
    use std::os::unix::process::ExitStatusExt;
    let mut app = add_try(&slower("space-accept-cursor"), FASTER, "green", true, false);
    only_u001(&mut app);
    app.select(Selection::Attempt(U.into(), FASTER.into()));
    let pending = app
        .act_argv(crate::app::Act::Accept, Some(U), Some(FASTER), None)
        .unwrap();
    app.on_spawned(&pending);
    app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
        r#"{"k":"result","exit":0}"#,
    )));
    app.on_child_exit(std::process::ExitStatus::from_raw(0));
    assert_eq!(app.selection, Selection::Unit(U.into()));
    let screen = text(&render(&mut app, 80, 24));
    show("after the accept, at 80 columns", &screen);
    // A refused accept leaves the cursor where it was.
    let mut app = add_try(
        &slower("space-accept-refused"),
        FASTER,
        "green",
        true,
        false,
    );
    only_u001(&mut app);
    app.select(Selection::Attempt(U.into(), FASTER.into()));
    let pending = app
        .act_argv(crate::app::Act::Accept, Some(U), Some(FASTER), None)
        .unwrap();
    app.on_spawned(&pending);
    app.on_child_exit(std::process::ExitStatus::from_raw(1 << 8));
    assert_eq!(app.selection, Selection::Attempt(U.into(), FASTER.into()));
}
