//! A program that builds as it is (the review of 2026-12-16): when nothing
//! says how the project is built and the first map built the program with
//! no settings at all, its Next step is Accept at once — the build question
//! is not asked, and the project is not mapped a second time (Accept states
//! the build as adding nothing, in the build dialog's own form, and its own
//! map made again is the map under that statement). The line, the card and
//! the Accept dialog say honestly that it was built with no settings of the
//! project's own. A program that does not link keeps the build step. Each
//! state drawn at 80 columns; `RUHARNESS_SHOW_DRAWINGS=1` prints them.

use super::project::{cockpit, project};
use super::*;
use crate::app::tests::{arm, dialog_argv, strs, HARNESS};
use crate::app::typed_ask::BUILD_STEP;
use crate::app::{ACCEPT_AS_IT_BUILDS, AS_IT_BUILDS, AS_IT_BUILDS_WRITES};
use crate::menu::Action;
use std::path::Path;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The map the first `project map` writes on a project nothing states:
/// the bare guess (no flags, no `compile_commands.json`); t-lzg links, and
/// every other program file outside the folded groups compiled.
/// With `held`, t-unlzg is there too and asks for a file; with `links`
/// false, t-lzg does not link.
pub(super) fn bare_guess(root: &Path, held: bool, links: bool) {
    bare_guess_with(root, held, links, false);
}

/// [`bare_guess`], with `broken`: tools/broken.c, a program file, did not
/// compile with no settings.
fn bare_guess_with(root: &Path, held: bool, links: bool, broken: bool) {
    let text = crate::project::tests::map_text("guessed", false).replacen(
        "\"name\": \"make\", \"from\": \"make\"",
        "\"name\": \"guessed\", \"from\": \"stated\", \"flags\": []",
        1,
    );
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["build_evidence"] = serde_json::json!({"build_files": ["src/Makefile"]});
    if !held {
        let keep = |list: &mut serde_json::Value, key: &str| {
            let kept: Vec<serde_json::Value> = list
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e[key] != "t-unlzg")
                .cloned()
                .collect();
            *list = serde_json::Value::Array(kept);
        };
        keep(&mut v["programs"], "id");
        keep(&mut v["closures"], "program");
    }
    if !links {
        v["closures"][0]["linked"] = serde_json::json!({"missing": ["lzg_encode"], "doubled": []});
    }
    if !broken {
        v["programs_not_compiled"] = serde_json::json!([]);
    }
    crate::project::tests::write_map(root, &serde_json::to_string_pretty(&v).unwrap());
}

/// The project view at 80 columns.
fn screen80(app: &mut App) -> String {
    text(&render(app, 80, 24))
}

/// The rightmost pane's (or box's) text, frames and padding taken out, one
/// line: a sentence wrapped over rows reads whole.
fn flat(screen: &str) -> String {
    screen
        .lines()
        .filter_map(|l| l.split('│').rfind(|p| !p.trim().is_empty()))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The open dialog's box at 80 columns, cut to its frame.
fn dialog_box(app: &mut App) -> String {
    let screen = screen80(app);
    let lines: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let top = lines
        .iter()
        .position(|l| l.contains(&'┌') && l.iter().collect::<String>().contains("Accept"))
        .unwrap_or_else(|| panic!("no dialog:\n{screen}"));
    let left = lines[top].iter().position(|c| *c == '┌').unwrap();
    let right = lines[top].iter().rposition(|c| *c == '┐').unwrap();
    let bottom = lines[top..]
        .iter()
        .position(|l| l.get(left) == Some(&'└'))
        .unwrap()
        + top;
    lines[top..=bottom]
        .iter()
        .map(|l| l[left..=right].iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// From no map to the accept: Map (one map), then — the program building
/// as it is — the Next step is Accept at once, its line saying it built
/// with no settings of the project's own; Space opens Accept's dialog,
/// which says the trade-off and what is written, and `y` runs `project
/// accept` alone. The cockpit runs one map and one accept: no build
/// question, no second map. Drawn at 80 columns.
#[test]
fn a_program_that_builds_as_it_is_is_accepted_at_once() {
    let (_tmp, root) = project("as-it-builds");
    let mut app = cockpit(&root);
    let mut spawned: Vec<crate::app::Act> = Vec::new();
    let mut run = |app: &mut App, cmd: Command| match cmd {
        Command::Spawn(p) => spawned.push(p.act),
        Command::Accept(a) => spawned.push(a.act),
        other => panic!("nothing ran: {other:?} {:?} {:?}", app.mode, app.notice),
    };
    // Press 1 and 2: Map the project, confirmed.
    key(&mut app, ' ');
    arm(&mut app);
    let cmd = key(&mut app, 'y');
    run(&mut app, cmd);
    app.mode = Mode::Normal;
    bare_guess(&root, false, true);
    app.reload_project();
    let next = app.project_next().expect("a Next step");
    assert_eq!(
        next.text,
        format!("Accept t-lzg — {AS_IT_BUILDS}"),
        "{next:?}"
    );
    assert_eq!(
        next.action,
        Some(Action::AcceptProgram {
            id: "t-lzg".into(),
            run_name: false
        })
    );
    let screen = screen80(&mut app);
    show(
        "a fresh map whose program builds as it is, at 80 columns",
        &screen,
    );
    let words = flat(&screen);
    let line = "Next: Accept t-lzg — it builds without your project's settings — press Space";
    assert!(words.contains(line), "{screen}");
    // The whole line fits 80 columns.
    assert!(line.chars().count() <= 80, "{line}");
    for never in ["config.toml", "migration/", "harness project", "--flags"] {
        assert!(!screen.contains(never), "{never}:\n{screen}");
    }
    // Press 3: Space goes to the program and opens Accept's dialog.
    key(&mut app, ' ');
    assert_eq!(app.selection, Selection::Program("t-lzg".into()));
    let argv = dialog_argv(&app);
    assert_eq!(
        argv,
        [
            HARNESS,
            "project",
            "accept",
            "t-lzg",
            "--target",
            root.to_str().unwrap()
        ]
    );
    let shown = dialog_box(&mut app);
    show("Accept's dialog for a program that builds as it is", &shown);
    let (title, body) = match &app.mode {
        Mode::Dialog(c) => match &c.purpose {
            crate::app::Purpose::Act(p) => app.project_dialog_words(p),
            other => panic!("not an act: {other:?}"),
        },
        other => panic!("no dialog: {other:?}"),
    };
    assert_eq!(title, "Accept t-lzg?");
    // After what follows by itself, before how long and what it writes.
    let then = body
        .iter()
        .position(|l| l == crate::app::setup::ACCEPT_THEN)
        .expect("what follows");
    assert_eq!(body[then + 1], ACCEPT_AS_IT_BUILDS, "{body:?}");
    assert!(
        body.iter().any(
            |l| l.starts_with("It writes: ") && l.ends_with(&format!("{AS_IT_BUILDS_WRITES}."))
        ),
        "{body:?}"
    );
    let box_words = flat(&shown);
    assert!(
        box_words.contains("It was built without your project's settings (no -D or -I flags)"),
        "{shown}"
    );
    for l in shown.lines() {
        assert!(l.chars().count() <= 80, "{l}");
    }
    // Press 4: y runs the accept.
    arm(&mut app);
    let cmd = key(&mut app, 'y');
    let Command::Accept(p) = &cmd else {
        panic!("no spawn: {cmd:?}")
    };
    assert_eq!(strs(&p.argv)[..4], [HARNESS, "project", "accept", "t-lzg"]);
    run(&mut app, cmd);
    // One map and one accept: the build question was never asked.
    assert_eq!(
        spawned,
        [crate::app::Act::ProjectMap, crate::app::Act::ProjectAccept]
    );
}

/// The program's card (`i`): its state, then the trade-off in one plain
/// clause with the way out; the build step stays in its menu, after
/// Accept, which is not greyed. Drawn at 80 columns.
#[test]
fn its_card_and_menu_say_it_builds_as_it_is() {
    let (_tmp, root) = project("as-it-builds-card");
    bare_guess(&root, false, true);
    let mut app = cockpit(&root);
    app.select(Selection::Program("t-lzg".into()));
    let explained = crate::explain::explain(&app, &app.selection.clone());
    assert!(
        explained.card.iter().any(|l| l == ACCEPT_AS_IT_BUILDS),
        "{:?}",
        explained.card
    );
    key(&mut app, 'i');
    let screen = screen80(&mut app);
    show("the card of a program that builds as it is", &screen);
    assert!(
        flat(&screen).contains("It was built without your project's settings (no -D or -I flags)"),
        "{screen}"
    );
    app.mode = Mode::Normal;
    let items = app.project_menu_items();
    let accept = items
        .iter()
        .find(|i| i.label == "Accept this program")
        .expect("Accept");
    assert_eq!(accept.greyed, None);
    assert!(
        items.iter().any(|i| i.label == format!("{BUILD_STEP}…")),
        "{:?}",
        items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
    code(&mut app, KeyCode::Enter);
    let screen = screen80(&mut app);
    show("the menu of a program that builds as it is", &screen);
    let Mode::Menu(m) = &app.mode else {
        panic!("no menu: {:?}", app.mode)
    };
    assert_eq!(m.items[0].label, "Accept this program");
}

/// A program that does not link: the build step, as before, and Accept
/// greyed with why.
#[test]
fn a_program_that_does_not_link_keeps_the_build_step() {
    let (_tmp, root) = project("as-it-builds-no-link");
    bare_guess(&root, false, false);
    let mut app = cockpit(&root);
    let next = app.project_next().expect("a Next step");
    assert_eq!(next.action, Some(Action::WriteBuildConfig), "{next:?}");
    assert!(next.text.starts_with(BUILD_STEP), "{next:?}");
    app.select(Selection::Program("t-lzg".into()));
    let row = app.project_row_advice(&app.selection.clone()).unwrap();
    assert_eq!(row.action, Some(Action::WriteBuildConfig), "{row:?}");
    let screen = screen80(&mut app);
    show("a fresh map whose program does not link", &screen);
    assert!(
        flat(&screen).contains("Next: Say how the project is built"),
        "{screen}"
    );
    let accept = app
        .project_menu_items()
        .into_iter()
        .find(|i| i.label == "Accept this program")
        .expect("Accept");
    assert!(accept.greyed.is_some());
}

/// A program beside one that asks for a file: the project's Next step stays
/// the build (the other's question depends on it); the program that links
/// says Accept on its own row, the one that asks keeps the build step.
#[test]
fn beside_a_program_that_asks_the_build_step_stays_the_projects() {
    let (_tmp, root) = project("as-it-builds-held");
    bare_guess(&root, true, true);
    let mut app = cockpit(&root);
    app.select(Selection::Program("l-checksum".into()));
    let next = app.project_next().expect("a Next step");
    assert_eq!(next.action, Some(Action::WriteBuildConfig), "{next:?}");
    app.select(Selection::Program("t-lzg".into()));
    let lzg = app.project_next().unwrap();
    assert_eq!(lzg.text, format!("Accept t-lzg — {AS_IT_BUILDS}"));
    app.select(Selection::Program("t-unlzg".into()));
    let unlzg = app.project_row_advice(&app.selection.clone()).unwrap();
    assert_eq!(unlzg.action, Some(Action::WriteBuildConfig), "{unlzg:?}");
}

/// Beside a program file that did not compile with no settings, the build
/// likely needs some: the project's Next step stays the build question,
/// while the program that links still says Accept on its own row (the
/// person who picks it there reads the trade-off).
#[test]
fn beside_a_program_that_did_not_compile_the_build_step_stays_the_projects() {
    let (_tmp, root) = project("as-it-builds-broken");
    bare_guess_with(&root, false, true, true);
    let mut app = cockpit(&root);
    app.select(Selection::Program("l-checksum".into()));
    let next = app.project_next().expect("a Next step");
    assert_eq!(next.action, Some(Action::WriteBuildConfig), "{next:?}");
    let screen = screen80(&mut app);
    show(
        "a program that links beside one that did not compile, the cursor elsewhere",
        &screen,
    );
    assert!(
        flat(&screen).contains("Next: Say how the project is built"),
        "{screen}"
    );
    app.select(Selection::Program("t-lzg".into()));
    assert_eq!(
        app.project_next().unwrap().text,
        format!("Accept t-lzg — {AS_IT_BUILDS}")
    );
}

/// Once anything states the build — a statement written, or a draft of one
/// kept — the program waits for the map as before; a guess that came from
/// a `compile_commands.json` (its files compiled with its flags) or a
/// project's own configuration is no bare guess.
#[test]
fn a_statement_or_another_guess_keeps_the_old_rule() {
    let (_tmp, root) = project("as-it-builds-stated");
    bare_guess(&root, false, true);
    let mut app = cockpit(&root);
    std::fs::write(
        root.join("migration/map/config.toml"),
        harness_oracle::projectmap::config::statement("make", &["-DX".to_string()]),
    )
    .unwrap();
    app.reload_project();
    let next = app.project_next().unwrap();
    assert!(!next.text.contains(AS_IT_BUILDS), "{next:?}");
    std::fs::remove_file(root.join("migration/map/config.toml")).unwrap();
    app.reload_project();
    assert!(app.project_next().unwrap().text.contains(AS_IT_BUILDS));
    // The guess from compile_commands.json: its flags were the entries'.
    let path = root.join("migration/map/project-map.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen("\"from\": \"stated\"", "\"from\": \"compile_commands\"", 1),
    )
    .unwrap();
    app.reload_project();
    let next = app.project_next().unwrap();
    assert!(!next.text.contains(AS_IT_BUILDS), "{next:?}");
    assert_eq!(next.action, Some(Action::WriteBuildConfig));
}
