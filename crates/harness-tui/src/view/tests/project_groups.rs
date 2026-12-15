//! The Project view's groups (2026-12-14, the cJSON map): the likely
//! programs open first; the project's own tests, examples and benchmarks
//! one folded row each, opened and folded with the tree's keys; a group's
//! card counts what is in it; a row inside one says it can be left alone;
//! a map with no likely program opens its first group and says the project
//! looks like a library. Every screen drawn at 80 columns.

use super::*;
use crate::project::tests::write_map;
use crate::project::Group;

/// Prints a drawing when `RUHARNESS_SHOW_DRAWINGS` is set.
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// A small library with its tests, like cJSON's map: `test.c` at the top
/// uses the library and links; `tests/` holds a test that links, one that
/// did not link and a file that did not compile (a test framework's test
/// data); `fuzzing/` a program and a fuzzer; `examples/` one program; a
/// library sits in `tests/` too. `top` adds the top-level program and
/// `source` is the configuration's source.
pub(super) fn groups_map(source: &str, top: bool) -> String {
    let (program, closure) = if top {
        (
            r#"{"id": "t-test", "index": "p5", "path": "test.c", "kind": "main", "kind_guess": "tool"}"#,
            r#"{"program": "t-test", "files": ["cJSON.c", "test.c"], "questions": [], "duplicates": [], "linked": "ok"}"#,
        )
    } else {
        ("", "")
    };
    // In the map's order (by id): the top-level program comes last.
    let (program, closure) = if top {
        (
            format!(",\n        {program}"),
            format!(",\n        {closure}"),
        )
    } else {
        (String::new(), String::new())
    };
    format!(
        r#"{{
      "root_hash": "blake3:aa", "inputs_hash": "blake3:bb",
      "configuration": {{"name": "make", "from": "make", "source": "{source}"}},
      "files": [
        {{"path": "tests/unity/expect/sample.c", "compiled": {{"reason": "missing-header", "header": "funky.h",
          "at": "tests/unity/expect/sample.c:29"}}}}
      ],
      "programs": [
        {{"id": "t-afl", "index": "p1", "path": "fuzzing/afl.c", "kind": "main", "kind_guess": "test"}},
        {{"id": "t-all_tests", "index": "p2", "path": "tests/unity/all_tests.c", "kind": "main", "kind_guess": "test"}},
        {{"id": "t-demo", "index": "p3", "path": "examples/demo.c", "kind": "main", "kind_guess": "example"}},
        {{"id": "t-parse", "index": "p4", "path": "tests/parse.c", "kind": "main", "kind_guess": "test"}},
        {{"id": "t-reader", "path": "fuzzing/reader.c", "kind": "fuzz", "kind_guess": "test"}}{program}
      ],
      "programs_not_compiled": ["tests/unity/expect/sample.c"],
      "closures": [
        {{"program": "t-afl", "files": ["cJSON.c", "fuzzing/afl.c"], "questions": [], "duplicates": [], "linked": "ok"}},
        {{"program": "t-all_tests", "files": ["tests/unity/all_tests.c"], "questions": [], "duplicates": [],
          "linked": {{"missing": ["TEST_run"], "doubled": []}}}},
        {{"program": "t-demo", "files": ["cJSON.c", "examples/demo.c"], "questions": [], "duplicates": [], "linked": "ok"}},
        {{"program": "t-parse", "files": ["tests/parse.c"], "questions": [], "duplicates": [], "linked": "ok"}}{closure}
      ],
      "libraries": [{{"id": "l-production", "files": ["tests/unity/prod.c"], "needs_from_outside": []}}]
    }}"#
    )
}

fn cockpit_on(tag: &str, map: &str) -> (crate::testutil::TmpDir, std::path::PathBuf, App) {
    let (tmp, root) = super::project::project(tag);
    write_map(&root, map);
    let app = super::project::cockpit(&root);
    (tmp, root, app)
}

/// The rows' selections now.
fn rows(app: &App) -> Vec<Selection> {
    super::space::project_rows(app)
}

/// The right pane's lines at `width` columns, from its first, trimmed.
fn pane(screen: &str) -> Vec<String> {
    screen
        .lines()
        .skip(1)
        .map(|l| l.split('│').nth(3).unwrap_or("").trim_end().to_string())
        .collect()
}

/// The right pane's words joined, a wrapped sentence whole.
fn words(screen: &str) -> String {
    pane(screen)
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

const TESTS: Selection = Selection::ProjectGroup(Group::Tests);
const EXAMPLES: Selection = Selection::ProjectGroup(Group::Examples);

/// The likely program first, the groups folded under it, the selection on
/// the program; the title says the truth in the new shape; ↓ reaches a
/// group and its card counts what is in it; → and Enter open it, ← and
/// Enter fold it; ← on a row inside goes up to the group; a click on the
/// group's mark opens it.
#[test]
fn the_likely_program_first_and_the_groups_folded() {
    let (_tmp, _root, mut app) = cockpit_on("groups", &groups_map("guessed", true));
    assert_eq!(app.selection, Selection::Program("t-test".into()));
    assert_eq!(
        rows(&app),
        [Selection::Program("t-test".into()), TESTS, EXAMPLES]
    );
    let screen = text(&render(&mut app, 80, 24));
    show(
        "(a) a project with a likely program and folded groups",
        &screen,
    );
    for words in [
        " liblzg · 1 program · 6 in tests · 1 in examples ",
        "│Programs (1)",
        "│✓ t-test",
        "│▸ Tests (6) ",
        "│▸ Examples (1) ",
    ] {
        assert!(screen.contains(words), "{words}\n{screen}");
    }
    // Nothing inside a folded group shows.
    for gone in ["t-parse", "sample.c", "t-demo", "l-production"] {
        assert!(!screen.contains(gone), "{gone}\n{screen}");
    }

    // The group's card: what is in it, counted, and that it can be left
    // alone.
    code(&mut app, KeyCode::Down);
    assert_eq!(app.selection, TESTS);
    let screen = text(&render(&mut app, 80, 24));
    show("(c) a folded group's card", &screen);
    let said = words(&screen);
    for line in [
        "Tests (6)",
        "5 programs in test folders (fuzzing/ and tests/): 2 link, 1 did not compile, 1 did not \
         link, 1 is a fuzzer. It holds 1 library too.",
        "These are the project's own tests, not the program to move.",
        "Enter opens the list.",
    ] {
        assert!(said.contains(line), "{line}\n{screen}");
    }
    // No "Enter:" line from the project's step: Enter opens the list here.
    assert!(!said.contains("Enter: "), "{said}");

    // → opens it: its rows indented under it, as they look elsewhere.
    code(&mut app, KeyCode::Right);
    assert!(app.expansion.is_open(&TESTS));
    assert_eq!(
        rows(&app),
        [
            Selection::Program("t-test".into()),
            TESTS,
            Selection::Program("t-afl".into()),
            Selection::Program("t-all_tests".into()),
            Selection::Program("t-parse".into()),
            Selection::Program("t-reader".into()),
            Selection::NotCompiled("tests/unity/expect/sample.c".into()),
            Selection::Program("l-production".into()),
            EXAMPLES,
        ]
    );
    let screen = text(&render(&mut app, 80, 24));
    show("(b) a group opened", &screen);
    for words in [
        "│▾ Tests (6) ",
        "│  ✓ t-afl        links│",
        // The name whole before the state (the owner's rule, 2026-12-15):
        // its mark says it did not link.
        "│  ✗ t-all_tests       │",
        "Enter folds the list.",
    ] {
        assert!(screen.contains(words), "{words}\n{screen}");
    }
    // Wider, every name whole, its mark and state as on any row.
    let screen = text(&render(&mut app, 140, 24));
    for words in [
        "│  ✗ t-all_tests ",
        "│  · t-reader ",
        "│  ✗ sample.c ",
        "│  ✓ l-production ",
    ] {
        assert!(screen.contains(words), "{words}\n{screen}");
    }
    // ↓ walks into it; ← from a row inside goes up to the group; ← folds.
    code(&mut app, KeyCode::Down);
    assert_eq!(app.selection, Selection::Program("t-afl".into()));
    code(&mut app, KeyCode::Left);
    assert_eq!(app.selection, TESTS);
    code(&mut app, KeyCode::Left);
    assert!(!app.expansion.is_open(&TESTS));
    // Enter opens and folds it, never a menu.
    code(&mut app, KeyCode::Enter);
    assert!(app.expansion.is_open(&TESTS));
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    code(&mut app, KeyCode::Enter);
    assert!(!app.expansion.is_open(&TESTS));
    // A click on its mark opens it.
    render(&mut app, 80, 24);
    let t = Instant::now();
    super::click_on(&mut app, &Hit::Fold(EXAMPLES), t);
    assert!(app.expansion.is_open(&EXAMPLES));
    assert_eq!(app.selection, EXAMPLES);
    assert!(rows(&app).contains(&Selection::Program("t-demo".into())));
}

/// A row inside a group: its card begins with where it sits and that it
/// can be left alone, then keeps its own advice.
#[test]
fn a_row_inside_a_group_says_it_can_be_left_alone() {
    let (_tmp, _root, mut app) = cockpit_on("groups-red", &groups_map("guessed", true));
    let red = Selection::NotCompiled("tests/unity/expect/sample.c".into());
    app.select(red.clone());
    assert!(
        app.expansion.is_open(&TESTS),
        "selecting a row opens its group"
    );
    let screen = text(&render(&mut app, 80, 30));
    show("(e) a red file's card inside the tests group", &screen);
    let lines = pane(&screen);
    let first = lines
        .iter()
        .position(|l| l.starts_with("It sits in"))
        .expect("the line");
    let said = words(&screen);
    for line in [
        "It sits in a test folder (tests/); leave it alone unless it is the program you want to \
         move.",
        "It asks for funky.h (tests/unity/expect/sample.c, line 29), which is not in the \
         project",
        "What to do",
    ] {
        assert!(said.contains(line), "{line}\n{screen}");
    }
    // It comes first on the card: before the file's own head line.
    let head = lines
        .iter()
        .position(|l| l.contains("✗ did not compile"))
        .expect("the head");
    assert!(first < head, "{screen}");
    // The `i` card says it too.
    let card = crate::explain::explain(&app, &red);
    assert!(
        card.card[1].starts_with("It sits in a test folder (tests/)"),
        "{:?}",
        card.card
    );
    // A likely program's card has no such line.
    app.select(Selection::Program("t-test".into()));
    let said = words(&text(&render(&mut app, 80, 30)));
    assert!(!said.contains("It sits in"), "{said}");
    // An example: the word is the group's.
    app.select(Selection::Program("t-demo".into()));
    let said = words(&text(&render(&mut app, 120, 30)));
    assert!(
        said.contains("It sits in an example folder (examples/); leave it alone"),
        "{said}"
    );
}

/// No program outside the test and example folders: the first group starts
/// open and selected, and its card says the project looks like a library.
#[test]
fn no_likely_program_opens_the_first_group() {
    let (_tmp, _root, mut app) = cockpit_on("groups-library", &groups_map("guessed", false));
    assert_eq!(app.selection, TESTS);
    assert!(app.expansion.is_open(&TESTS));
    assert!(!app.expansion.is_open(&EXAMPLES));
    let screen = text(&render(&mut app, 80, 30));
    show("(d) a project with no likely program", &screen);
    assert!(
        screen.contains(" liblzg · 0 programs · 6 in tests · 1 in examples "),
        "{screen}"
    );
    assert!(!screen.contains("Programs ("), "{screen}");
    let said = words(&screen);
    for line in [
        "No program outside the test and example folders: this looks like a library. To move a \
         library, pick a small program that uses it; one of its tests will do.",
        "Enter folds the list.",
    ] {
        assert!(said.contains(line), "{line}\n{screen}");
    }
    // Folded by the person, it stays folded across a re-read.
    code(&mut app, KeyCode::Enter);
    app.reload_project();
    assert!(!app.expansion.is_open(&TESTS));
}

/// Space does what the Next line says, and the line never picks a program
/// for the person (the cold walk on cJSON, 2026-12-14: Next said "Accept
/// t-afl" — a fuzzing driver in the tests — while the project's own
/// program was selected, and Space unfolded the tests to accept it). The
/// cursor on a program that can be accepted: Accept it. Elsewhere, with
/// exactly one such program outside the folded groups: that one, Space
/// going to it. A folded group is never opened by Space.
#[test]
fn space_accepts_the_selected_program_or_the_one_outside_the_groups() {
    let (_tmp, _root, mut app) = cockpit_on("groups-next", &groups_map("stated", true));
    // 1. On the program: its Accept, and Space opens its dialog.
    assert_eq!(app.selection, Selection::Program("t-test".into()));
    let next = app.pane_next(&app.selection).unwrap();
    assert_eq!(next.text, "Accept t-test");
    assert_eq!(
        next.action,
        Some(crate::menu::Action::AcceptProgram {
            id: "t-test".into(),
            run_name: false
        })
    );
    let screen = text(&render(&mut app, 80, 24));
    show("(e) the project's own program selected", &screen);
    assert!(
        screen.contains("│Next: Accept t-test — press Space"),
        "{screen}"
    );
    app.space();
    assert!(
        matches!(&app.mode, Mode::Dialog(c) if c.title == "Accept t-test?"),
        "{:?}",
        app.mode
    );
    assert!(!app.expansion.is_open(&TESTS));
    app.mode = Mode::Normal;
    // 2. On the folded group: the one program outside the groups, and Space
    // goes there and opens its Accept; the group stays folded.
    app.select(TESTS);
    let next = app.pane_next(&TESTS).unwrap();
    assert_eq!(next.text, "Accept t-test");
    assert_eq!(next.at, Some(Selection::Program("t-test".into())));
    let screen = text(&render(&mut app, 80, 24));
    show("(g) the tests' row selected: the program outside", &screen);
    app.space();
    assert_eq!(app.selection, Selection::Program("t-test".into()));
    assert!(!app.expansion.is_open(&TESTS));
    assert!(
        matches!(&app.mode, Mode::Dialog(c) if c.title == "Accept t-test?"),
        "{:?}",
        app.mode
    );
    app.mode = Mode::Normal;
    // 3. The person opened the tests and chose one: that one.
    app.expansion.set(&TESTS, true);
    app.rebuild_rows();
    app.select(Selection::Program("t-afl".into()));
    assert_eq!(app.pane_next(&app.selection).unwrap().text, "Accept t-afl");
    app.space();
    assert!(
        matches!(&app.mode, Mode::Dialog(c) if c.title == "Accept t-afl?"),
        "{:?}",
        app.mode
    );
    app.mode = Mode::Normal;
    // A row that cannot be accepted (a fuzzer) leads to the one outside.
    app.select(Selection::Program("t-reader".into()));
    let next = app.pane_next(&app.selection).unwrap();
    assert_eq!(next.text, "Accept t-test");
    assert_eq!(next.at, Some(Selection::Program("t-test".into())));
}

/// More than one program outside the folded groups, the cursor on neither:
/// the Next line says to pick one, Space only says so (nothing opens,
/// nothing moves), and no program inside a group is ever proposed.
#[test]
fn with_two_programs_the_person_picks() {
    // t-demo sits at the top too: two programs outside the groups.
    let map = groups_map("stated", true)
        .replace("\"path\": \"examples/demo.c\"", "\"path\": \"demo.c\"")
        .replace("\"kind_guess\": \"example\"", "\"kind_guess\": \"tool\"");
    let (_tmp, _root, mut app) = cockpit_on("groups-pick", &map);
    app.select(TESTS);
    let next = app.pane_next(&TESTS).unwrap();
    assert_eq!(next.text, crate::app::PICK_PROGRAM);
    assert_eq!((next.action.clone(), next.at.clone()), (None, None));
    let screen = text(&render(&mut app, 80, 24));
    show("(f) two programs: the person picks", &screen);
    assert!(
        words(&screen).contains("Next: Pick the program to move: ↑↓ to choose, then Space"),
        "{screen}"
    );
    assert!(!screen.contains("press Space"), "{screen}");
    // The step line agrees: the Accept stage.
    assert_eq!(app.journey().current().map(|(i, _)| i), Some(3));
    app.space();
    assert_eq!(app.selection, TESTS);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    assert!(!app.expansion.is_open(&TESTS));
    let said = app
        .notice
        .as_ref()
        .map(|n| n.text.clone())
        .unwrap_or_default();
    assert_eq!(said, crate::app::PICK_PROGRAM);
    // On one of them: its Accept.
    app.select(Selection::Program("t-demo".into()));
    assert_eq!(app.pane_next(&app.selection).unwrap().text, "Accept t-demo");
}

/// The help's long page says what the folded rows are and their keys, read
/// at 80 columns.
#[test]
fn the_help_says_what_the_folded_rows_are() {
    let (_tmp, _root, mut app) = cockpit_on("groups-help", &groups_map("guessed", true));
    code(&mut app, KeyCode::Char('?'));
    code(&mut app, KeyCode::Char('j'));
    let screen = text(&render(&mut app, 80, 60));
    show("the help's long page", &screen);
    let flat: String = screen
        .lines()
        .map(|l| l.trim_matches(|c| c == '│' || c == ' ').to_string())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        flat.contains(
            "▸ Tests, Examples, Benchmarks: the programs in the project's test, example and"
        ),
        "{screen}"
    );
    assert!(
        flat.contains("Enter or → opens one, ← folds it."),
        "{screen}"
    );
}
