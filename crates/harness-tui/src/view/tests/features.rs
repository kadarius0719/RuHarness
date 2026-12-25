//! The Features view: the chat's proposal, the committed zopfli's features
//! and map, scenarios that leave files or cannot run, an incomplete map that
//! makes no negative claim, and the menu, the dialog and a file with an error.

use super::*;

/// A proposal as harness-mcp writes it: its header, then the chat's
/// text, a one-line why above each scenario but the last.
const PROPOSED: &str =
    "# The chat's proposal for your features file, written by m on 2026-10-20.\n\n\
schema_version = 1\n\n[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n\n\
[[feature]]\nid = \"help\"\nname = \"Show the help\"\n\n\
# Compresses English text to gzip.\n[[scenario]]\nfeature = \"gzip\"\nid = \"text\"\n\
args = [\"-c\", \"{input}\"]\ninput = \"sample:text\"\n\n\
# Compresses nothing at all.\n[[scenario]]\nfeature = \"gzip\"\nid = \"empty\"\n\
args = [\"-c\", \"{input}\"]\ninput = \"sample:empty\"\n\n\
[[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n";

/// The person saw only the chat's summary and asked where the draft
/// was: the Features view shows the proposal under its Next line —
/// its counts and file, one line per scenario (the chat's why, else its
/// arguments), and what Enter opens; the hint line says the same.
#[test]
fn the_features_view_shows_the_chats_proposal() {
    let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "proposed");
    app.select(Selection::Features);
    let none = text(&render(&mut app, 120, 40));
    assert!(!none.contains("The chat's proposal"), "{none}");
    assert_eq!(
        app.proposal_hint(crate::app::features_edit::DraftKind::Features),
        None
    );
    propose(&app, false, PROPOSED);
    let buffer = render(&mut app, 120, 40);
    golden("features-proposed.txt", &app, &buffer);
    // Too long for this View: the file's end kept.
    assert!(text(&buffer).contains("3 scenarios) — …atures/features.proposed.toml│"));
    let screen = text(&render(&mut app, 160, 40));
    for line in [
        "The chat's proposal (2 features, 3 scenarios) — migration/features/features.proposed.toml",
        "  gzip/text: Compresses English text to gzip.",
        "  gzip/empty: Compresses nothing at all.",
        "  help/flag: -h",
        "Enter: Write your features file — opens it in your editor to change and save",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    // Under the Next line.
    let next = screen.find("Next:").unwrap();
    assert!(screen.find("The chat's proposal").unwrap() > next);
    assert_eq!(
        app.proposal_hint(crate::app::features_edit::DraftKind::Features)
            .as_deref(),
        Some("The chat proposed 2 features; Write your features file opens them as your draft.")
    );
    // A proposal that does not read: said, with the way out.
    propose(
        &app,
        false,
        "schema_version = 1\n[[scenario]]\nfeature = \"x\"\n",
    );
    let broken = text(&render(&mut app, 160, 40));
    assert!(
        broken.contains("The chat's proposal does not read:") && broken.contains("propose again"),
        "{broken}"
    );
    assert!(
        !broken.contains("Enter: Write your features file —"),
        "{broken}"
    );
    assert_eq!(
        app.proposal_hint(crate::app::features_edit::DraftKind::Features),
        None
    );
    // Not UTF-8: the same, in the opening's words.
    propose(&app, false, "\u{FFFD}");
    let path = crate::app::features_edit::DraftKind::Features
        .proposed_path(&app.config)
        .unwrap();
    std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("not UTF-8 text"), "{screen}");
}

/// The committed zopfli (the dogfood): its features, its map, u001
/// verified on them.
#[test]
fn the_committed_zopfli_features_are_mapped_and_hold() {
    let mut app = crate::app::tests::app_of("targets/zopfli", "feat-dogfood");
    app.select(Selection::Features);
    let screen = text(&render(&mut app, 160, 40));
    if harness_core::features::platform() != "macos-aarch64" {
        // The committed map was made on macOS (aarch64).
        assert!(screen.contains("made on another platform"), "{screen}");
        return;
    }
    assert!(app.features.map.current());
    for line in [
        "◉ Compress to gzip  holds so far · 1 of 10 pieces",
        "◉ Compress to raw deflate  holds so far · 1 of 9 pieces",
        "◌ Show the help  still all C",
        "◌ Report a missing file  still all C",
        "Your features ran 108 of the 111 functions the map watches.",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    // The selected feature's mark, said in words (pass 1 of the
    // 2026-10-18 critique).
    let id_of = |app: &App, name: &str| {
        app.features
            .features
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.id.clone())
            .unwrap()
    };
    let help = id_of(&app, "Show the help");
    app.select(Selection::Feature(help));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("◌ still all C: none of the pieces it runs is in Rust yet"),
        "{screen}"
    );
    let gzip = id_of(&app, "Compress to gzip");
    app.select(Selection::Feature(gzip));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(
            "◉ runs Rust now: 1 of its 10 pieces is in Rust, and each passed this feature's \
                 checks"
        ),
        "{screen}"
    );
    // Nothing to do on it: the tool's step, naming its piece.
    assert!(screen.contains("Next: Open u-cache, "), "{screen}");
    // The summary: counts only, no dense parenthetical.
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Features: 7 — 5 hold so far, 2 still all C\u{20}"),
        "{screen}"
    );
    assert!(!screen.contains("watched functions"), "{screen}");
    assert!(!screen.contains("swapped in)"), "{screen}");
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("the judge says green, up to date\u{20}"),
        "no marker on a verdict that covers today's features: {screen}"
    );
    assert!(!screen.contains("your features:"), "{screen}");
    assert!(
        screen.contains("5 of your features run it · all passed — see Features"),
        "{screen}"
    );
    // Review C7: a narrow View keeps the result, right after the id.
    app.select(Selection::Feature("gzip".into()));
    let screen = text(&render(&mut app, 80, 40));
    assert!(screen.contains("u001-katajainen  ✓ passed"), "{screen}");
    // Review C8: a unit still in C is not "not re-checked".
    app.select(Selection::Unit("u-zopfli_bin".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("of your features run it · still C"),
        "{screen}"
    );
    assert!(!screen.contains("not re-checked"), "{screen}");
    let path = harness_core::features::features_path(&harness_core::ledger::Ledger::new(
        &app.config.target,
    ));
    let text_now = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text_now.replace("\"--i1\"", "\"--i2\"")).unwrap();
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    assert!(!app.features.map.current());
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 200, 40));
    assert!(
        screen.contains("your features: not checked since you changed them — Re-check it"),
        "{screen}"
    );
    // Review C14: its feature checks ran an earlier features file.
    assert!(
        screen.contains("(from an earlier features file)"),
        "{screen}"
    );
    // Review C6: what the last map says, said as the last map's.
    app.select(Selection::Features);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("In the last map, your features ran 108 of the 111 functions"),
        "{screen}"
    );
    assert!(!screen.contains("functions no feature ran"), "{screen}");
}

/// A scenario that prints nothing to stdout "compares little" — unless
/// its C run left files in its folder, which are compared too
/// (2026-11-29).
#[test]
fn a_scenario_that_leaves_files_does_not_compare_little() {
    let mut app = zopfli_with_features("feat-files-left", FEATURES_TOML);
    let read = crate::load::read(&app.config.target).unwrap();
    let now = read.map_now.expect("today's inputs");
    let record = |s: &str, files_left: u64| harness_core::features::ScenarioRecord {
        feature: if s == "text" { "gzip" } else { "help" }.into(),
        scenario: s.into(),
        end: "exit 0".into(),
        stdout_bytes: 0,
        stderr_bytes: 0,
        stderr_head: String::new(),
        stable: true,
        probe_agrees: true,
        noted: "complete".into(),
        reason: None,
        functions: vec![("src/zopfli/zopfli_bin.c".into(), "main".into())],
        files_left,
    };
    let screen_of = |app: &mut App, files_left: u64| {
        let map = harness_core::features::FeatureMap {
            schema: harness_core::features::MAP_SCHEMA_NAME.into(),
            schema_version: 1,
            inputs: now.clone(),
            unwatched: vec![],
            unwatched_reasons: Vec::new(),
            scenarios: vec![record("text", files_left), record("flag", 0)],
        };
        std::fs::write(
            harness_core::features::map_path(&harness_core::ledger::Ledger::new(
                &app.config.target,
            )),
            map.to_bytes().unwrap(),
        )
        .unwrap();
        *app = crate::app::tests::app_of_path(&app.config.target);
        app.select(Selection::Feature("gzip".into()));
        text(&render(app, 160, 40))
    };
    let screen = screen_of(&mut app, 0);
    assert!(screen.contains("it compares little"), "{screen}");
    let screen = screen_of(&mut app, 2);
    assert!(!screen.contains("compares little"), "{screen}");
}

/// Review C5/C6/C10/C12/C14 and fix check N5: an incomplete map makes no
/// negative claim, a crashed scenario is no check, Help says the rest.
#[test]
fn an_incomplete_map_makes_no_negative_claim() {
    let mut app = zopfli_with_features("feat-incomplete", FEATURES_TOML);
    let read = crate::load::read(&app.config.target).unwrap();
    let now = read.map_now.expect("today's inputs");
    let record = |f: &str, s: &str, end: &str, noted: &str, funcs: Vec<(&str, &str)>| {
        harness_core::features::ScenarioRecord {
            feature: f.into(),
            scenario: s.into(),
            end: end.into(),
            stdout_bytes: 1,
            stderr_bytes: 0,
            stderr_head: String::new(),
            stable: true,
            probe_agrees: true,
            noted: noted.into(),
            reason: (noted != "complete").then(|| "none written".to_string()),
            functions: funcs
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
            files_left: 0,
        }
    };
    let map = harness_core::features::FeatureMap {
        schema: harness_core::features::MAP_SCHEMA_NAME.into(),
        schema_version: 1,
        inputs: now,
        unwatched: vec![],
        unwatched_reasons: Vec::new(),
        scenarios: vec![
            record("gzip", "text", "exit 0", "unavailable", vec![]),
            record(
                "help",
                "flag",
                "signal 11",
                "complete",
                vec![("src/zopfli/zopfli_bin.c", "main")],
            ),
        ],
    };
    std::fs::write(
        harness_core::features::map_path(&harness_core::ledger::Ledger::new(&app.config.target)),
        map.to_bytes().unwrap(),
    )
    .unwrap();
    app = crate::app::tests::app_of_path(&app.config.target);
    assert!(app.features.map.current() && !app.features.complete);
    app.select(Selection::Features);
    let screen = text(&render(&mut app, 160, 40));
    assert!(!screen.contains("functions no feature ran"), "{screen}");
    assert!(
        screen.contains("its pieces not known (map incomplete)"),
        "{screen}"
    );
    app.select(Selection::Feature("gzip".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("(not known — the map has no usable notes for it)"),
        "{screen}"
    );
    assert!(!screen.contains("Only this feature runs"), "{screen}");
    app.select(Selection::Feature("help".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("it did not exit (signal 11) — it cannot be a check"),
        "{screen}"
    );
    assert!(!screen.contains("compares little"), "{screen}");
    app.select(Selection::Function(
        "src/zopfli/katajainen.c".into(),
        "ZopfliLengthLimitedCodeLengths".into(),
    ));
    let screen = text(&render(&mut app, 160, 40));
    assert!(!screen.contains("Run by none"), "{screen}");
    let (help, _) = help_rows(160, false, None, "", false);
    // Wrapped lines, read as one text.
    let help: String = help
        .iter()
        .map(|l| l.to_string())
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for words in [
        "see its pieces: they differ",
        harness_core::features::SkipReason::CSideUnstable.words(),
        "[[scenario]] table per",
    ] {
        assert!(help.contains(words), "{words}\n{help}");
    }
}

#[test]
fn features_start_with_a_map_then_a_re_check() {
    let mut app = zopfli_with_features("feat-next", FEATURES_TOML);
    let next = app.next_step().expect("a next step");
    assert!(next.text.starts_with("Map the features"), "{}", next.text);
    assert_eq!(
        next.action,
        Some(crate::menu::Action::Act(crate::app::Act::MapFeatures))
    );
    let mut items = app.menu_items();
    let map = items
        .iter()
        .find(|i| i.label == "Map the features")
        .expect("the project menu offers it");
    assert!(map.greyed.is_none(), "{:?}", map.greyed);
    let argv = crate::app::tests::strs(&map.pending.as_ref().unwrap().argv);
    assert_eq!(
        argv,
        [
            crate::app::tests::HARNESS,
            "--json",
            "features",
            "map",
            &format!("--target={}", app.config.target.display())
        ]
    );
    // The menu puts it first, with the Next step as its reason.
    assert_eq!(
        crate::menu::recommend(&mut items, Some(&next)).as_deref(),
        Some("Map the features")
    );
    assert_eq!(items[0].label, "Map the features");
    // Mapped: u001 has Rust, and its verdict predates the features.
    write_current_map(&app);
    app = crate::app::tests::app_of_path(&app.config.target);
    assert!(app.features.map.current());
    // The tool's Next step: every piece behind, in one Re-check.
    let next = app.next_step().expect("a next step");
    assert_eq!(next.text, "Re-check the 1 piece not yet checked");
    let behind = Some(crate::menu::Action::Act(crate::app::Act::RecheckBehind));
    assert_eq!(next.action, behind);
    assert_eq!(app.behind_pieces(), ["u001-katajainen"]);
    // Its item, on the tool's row and the Features row, recommended.
    let label = "Re-check the 1 piece not yet checked";
    for sel in [Selection::Project, Selection::Features] {
        app.select(sel.clone());
        let next = app.advice(&sel).expect("a next step");
        assert_eq!(next.action, behind, "{sel:?}: {}", next.text);
        let mut items = app.menu_items();
        let it = items
            .iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("{sel:?}: {items:#?}"));
        assert!(it.greyed.is_none(), "{:?}", it.greyed);
        let pending = it.pending.as_ref().unwrap();
        assert_eq!(pending.label, "Re-check 1 piece");
        assert_eq!(
            crate::app::tests::strs(&pending.argv),
            [
                crate::app::tests::HARNESS,
                "--json",
                "verify",
                "--behind",
                &format!("--target={}", app.config.target.display())
            ]
        );
        assert_eq!(
            crate::menu::recommend(&mut items, Some(&next)).as_deref(),
            Some("Re-check the 1 piece not yet checked")
        );
        assert_eq!(items[0].label, label);
    }
    // Not on a feature's own row.
    app.select(Selection::Feature("help".into()));
    assert!(!app.menu_items().iter().any(|i| i.label == label));
    // Enter on the tool's row: the menu opens on it; Enter again opens
    // its dialog.
    app.select(Selection::Project);
    crate::app::tests::code(&mut app, KeyCode::Enter);
    let crate::app::Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(m.items[m.focus].label, label);
    crate::app::tests::code(&mut app, KeyCode::Enter);
    let crate::app::Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(c.title, "Re-check the 1 piece not yet checked?");
    assert!(
        matches!(&c.purpose, crate::app::Purpose::Act(p) if p.act == crate::app::Act::RecheckBehind)
    );
    crate::app::tests::code(&mut app, KeyCode::Esc);
    app.mode = crate::app::Mode::Normal;
    // The unit's screen: the marker on its verdict line, the features line.
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 220, 40));
    assert!(
        screen.contains("your features: not checked on this piece yet"),
        "{screen}"
    );
    assert!(
        screen.contains("1 of your features runs it · 1 not re-checked"),
        "{screen}"
    );
    // The Features view: gzip needs a re-check; help is all C.
    app.select(Selection::Features);
    let screen = text(&render(&mut app, 160, 40));
    // Every unit with Rust counts: help needs the re-check too (§8.2 F3).
    assert!(
        screen.contains("↻ Compress to gzip  needs a re-check"),
        "{screen}"
    );
    assert!(
        screen.contains("2 pieces · 1 not re-checked · 1 still C"),
        "{screen}"
    );
    assert!(
        screen.contains("↻ Show the help  needs a re-check"),
        "{screen}"
    );
    assert!(screen.contains("1 piece · 1 still C"), "{screen}");
    assert!(screen.contains("Your features ran 2 of the"), "{screen}");
    // Review C3: help touches only a C unit, yet needs the re-check of
    // u001 — its View names it, a link; the summary counts it.
    app.select(Selection::Feature("help".into()));
    let mut links = Vec::new();
    let lines = feature_view(&app, "help", 160, &mut links);
    let screen: String = lines.iter().map(|l| format!("{l}\n")).collect();
    // The re-check said once, in the Next step (the whole-journey
    // check, item 12); the unit below is its link.
    assert!(
        screen.contains("Next: Open u001-katajainen below, then Re-check"),
        "{screen}"
    );
    assert_eq!(screen.matches("Re-check").count(), 1, "{screen}");
    assert_eq!(
        screen.matches("re-check").count(),
        1,
        "the state line: {screen}"
    );
    assert!(
        links
            .iter()
            .any(|(_, sel)| *sel == Selection::Unit("u001-katajainen".into())),
        "{links:?}"
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Features: 2 — 2 need a re-check"),
        "{screen}"
    );
    assert!(screen.contains("1 piece not re-checked"), "{screen}");

    // §8.4/§8.5: the acts' cards (`i` in their dialogs, §9.5) say what
    // the features do.
    let words = |app: &App, act, unit, attempt| {
        let p = app.act_argv(act, unit, attempt, None).expect("pending");
        app.act_words(&p).1.join("\n")
    };
    let recheck = words(&app, crate::app::Act::Verify, Some("u001-katajainen"), None);
    assert!(
        recheck.contains("It also runs your 2 feature scenarios"),
        "{recheck}"
    );
    assert!(
        recheck.contains("1 of your features runs it · 1 not re-checked"),
        "{recheck}"
    );
    let migrate = {
        let p = app
            .act_argv(
                crate::app::Act::Modify,
                Some("u001-katajainen"),
                Some("a-d6b377fb9257"),
                Some("keep it"),
            )
            .expect("pending");
        app.act_words(&p).1.join("\n")
    };
    assert!(
        migrate.contains("Each judged turn also runs your 2 feature scenarios."),
        "{migrate}"
    );
    let accept = words(
        &app,
        crate::app::Act::Accept,
        Some("u001-katajainen"),
        Some("a-ef81857896e5"),
    );
    assert!(
        accept.contains("Your features that run it: Compress to gzip."),
        "{accept}"
    );
    let scan = words(&app, crate::app::Act::Scan, None, None);
    assert!(
        scan.contains("A change in the C makes the features map out of date."),
        "{scan}"
    );
}

/// §7.2 step 3 and §8.5: the editor dialog's button names the editor;
/// the menu focuses what the Features row's state asks for.
#[test]
fn the_features_menu_and_its_dialog_say_what_opens() {
    let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "feat-openlabel");
    app.select(Selection::Features);
    app.open_menu();
    let crate::app::Mode::Menu(menu) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert!(
        menu.items[menu.focus]
            .label
            .starts_with("Write your features file"),
        "{:?}",
        menu.items[menu.focus]
    );
    app.mode = crate::app::Mode::Normal;
    app.start_features_edit();
    let crate::app::Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let name = crate::app::features_edit::editor_name(&app.features_editor());
    assert!(
        c.dialog
            .buttons
            .iter()
            .any(|b| b.label == format!("Open {name}")),
        "{:?}",
        c.dialog.buttons
    );
    // With an error, Edit is focused.
    let mut app = zopfli_with_features("feat-focus-error", "schema_version = 1\nnope = 1\n");
    app.select(Selection::Features);
    app.open_menu();
    let crate::app::Mode::Menu(menu) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert!(
        menu.items[menu.focus]
            .label
            .starts_with("Edit the features file"),
        "{:?}",
        menu.items[menu.focus]
    );
}

#[test]
fn a_features_file_with_an_error_is_a_row_and_a_sentence_not_a_failure() {
    let mut app = zopfli_with_features("feat-invalid", "schema_version = 1\nnope = 1\n");
    assert!(matches!(app.features.group, featmap::Group::Invalid(_)));
    let (glyph, _) = app.node_label(&Selection::Features);
    assert_eq!(glyph, "⚠");
    app.select(Selection::Features);
    let screen = text(&render(&mut app, 140, 30));
    assert!(screen.contains("Features (error)"), "{screen}");
    assert!(screen.contains("unknown key \"nope\""), "{screen}");
    assert!(screen.contains("Re-checks and"), "{screen}");
    assert!(
        !app.menu_items()
            .iter()
            .any(|i| i.label == "Map the features"),
        "nothing to map"
    );
}

#[test]
fn a_unit_no_feature_reaches_says_so_only_from_a_current_complete_map() {
    let mut app = zopfli_with_features("feat-none-runs", FEATURES_TOML);
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Which features run it: not known"),
        "{screen}"
    );
    write_current_map(&app);
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("None of your features runs this piece's functions"),
        "{screen}"
    );
}

/// The whole-journey check, item 3: before any Re-check, a scenario
/// whose input file is missing is named with its own reason, never
/// "differs between runs".
#[test]
fn a_scenario_that_cannot_run_is_named_with_its_reason() {
    let text = format!(
        "{FEATURES_TOML}[[scenario]]\nfeature = \"gzip\"\nid = \"small\"\n\
             args = [\"-c\", \"{{input}}\"]\ninput = \"tests/small.txt\"\n"
    );
    let mut app = zopfli_with_features("feat-input-missing", &text);
    app.select(Selection::Feature("gzip".into()));
    let mut links = Vec::new();
    let lines = feature_view(&app, "gzip", 160, &mut links);
    let screen: String = lines.iter().map(|l| format!("{l}\n")).collect();
    assert!(
        screen.contains(
            "Scenario small: its input tests/small.txt is not here — put the file back or \
                 change the scenario."
        ),
        "{screen}"
    );
    assert!(!screen.contains("differs between runs"), "{screen}");
}

/// The whole-journey check, item 2: a current map that is incomplete
/// only because a scenario cannot run says what the others ran, and the
/// way out — never "not known — map the features" right after a map.
#[test]
fn a_scenario_that_cannot_run_leaves_what_the_others_ran() {
    let app = zopfli_with_features("feat-cannot-run", FEATURES_TOML);
    write_map_with(&app, |m| {
        m.scenarios[1] = harness_core::features::ScenarioRecord::input_unusable(
            "help",
            "flag",
            harness_core::perf::workloads::InputUnusable::Missing,
        );
    });
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    assert!(!app.features.complete);
    assert!(app.features.complete_but_cannot_run);
    let line = unit_features_line(&app, "u001-katajainen").unwrap();
    assert_eq!(
        line,
        "1 of your features runs it · 1 not re-checked — fix the scenario that cannot run (Features)"
    );
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(!screen.contains("not known — map the features"), "{screen}");
    assert!(
        screen.contains("one that cannot run might — fix the scenario that cannot run"),
        "{screen}"
    );
    // A scenario not mapped at all is still not known.
    write_map_with(&app, |m| {
        m.scenarios.pop();
    });
    let app = crate::app::tests::app_of_path(&app.config.target);
    assert!(!app.features.complete_but_cannot_run);
    assert_eq!(
        unit_features_line(&app, "u-cache").as_deref(),
        Some("Which features run it: not known — map the features.")
    );
}

/// Scenarios that give one input three ways: each is shown as a person types
/// it, in the feature's View and over a judge's check, none as another.
#[test]
fn an_input_on_standard_input_is_shown_as_it_is_typed() {
    let on = |id: &str, stdin: &str| {
        format!(
            "[[scenario]]\nfeature = \"gzip\"\nid = \"{id}\"\nargs = [\"-c\"]\n\
             input = \"sample:text\"\nstdin = \"{stdin}\"\n"
        )
    };
    let text = format!(
        "{FEATURES_TOML}{}{}env = {{ LEVEL = \"9\" }}\n",
        on("filed", "file"),
        on("piped", "pipe")
    );
    let mut app = zopfli_with_features("feat-stdin", &text);
    let command = |id: &str| feature_command(&app, &format!("feature:gzip/{id}"));
    assert_eq!(
        ["text", "filed", "piped"].map(|id| command(id).expect("a scenario")),
        [
            "Compress to gzip: zopfli -c sample_text.txt",
            "Compress to gzip: zopfli -c < sample_text.txt",
            "Compress to gzip: cat sample_text.txt | LEVEL=9 zopfli -c",
        ]
    );
    app.select(Selection::Feature("gzip".into()));
    app.focus = Focus::View;
    let screen = super::text(&render(&mut app, 80, 40));
    let words = screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim())
        .collect::<Vec<_>>()
        .join(" ");
    for line in [
        "text · zopfli -c sample_text.txt (the sample: about 30 000 bytes",
        "filed · zopfli -c < sample_text.txt (the sample: about 30 000 bytes",
        "piped · cat sample_text.txt | LEVEL=9 zopfli -c (the sample: about 30 000 bytes",
    ] {
        assert!(words.contains(line), "{line}\n{screen}");
    }
}

/// The files beside an input stand after the typed line: two runs that differ
/// only in them are two lines, and one that is not there is named.
#[test]
fn the_files_beside_an_input_are_shown_with_the_run() {
    let with = |id: &str, files: &str| {
        format!(
            "[[scenario]]\nfeature = \"gzip\"\nid = \"{id}\"\nargs = [\"-c\", \"{{input}}\"]\n\
             input = \"sample:empty\"\nfiles = [{files}]\n"
        )
    };
    let text = format!(
        "{FEATURES_TOML}{}{}",
        with("one", "\"harness.toml\""),
        with("two", "\"tests/gone.dict\", \"sample:rand\"")
    );
    let mut app = zopfli_with_features("feat-files", &text);
    let command = |id: &str| feature_command(&app, &format!("feature:gzip/{id}"));
    assert_eq!(
        ["one", "two"].map(|id| command(id).expect("a scenario")),
        [
            "Compress to gzip: zopfli -c sample_empty (with harness.toml in its folder)",
            "Compress to gzip: zopfli -c sample_empty (with tests/gone.dict and the sample \
             sample_rand.bin in its folder)",
        ]
    );
    app.select(Selection::Feature("gzip".into()));
    app.focus = Focus::View;
    let screen = super::text(&render(&mut app, 80, 50));
    let words = screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim())
        .collect::<Vec<_>>()
        .join(" ");
    for line in [
        "one · zopfli -c sample_empty (the sample: an empty file; with harness.toml in its folder)",
        "two · zopfli -c sample_empty (the sample: an empty file; with tests/gone.dict and the \
         sample sample_rand.bin in its folder)",
        "⚑ its file tests/gone.dict is not here — put the file back or change the scenario",
    ] {
        assert!(words.contains(line), "{line}\n{screen}");
    }
}

/// The window of the checks names the file that a scenario could not be run
/// for, while it is still so; else it says the kind of thing it was.
#[test]
fn the_checks_name_the_file_a_scenario_could_not_run_for() {
    let text = format!(
        "{FEATURES_TOML}[[scenario]]\nfeature = \"gzip\"\nid = \"dict\"\nargs = [\"x.dict\"]\n\
         files = [\"tests/x.dict\"]\n"
    );
    let app = zopfli_with_features("feat-checks-file", &text);
    let root = app.config.target.clone();
    let path = root.join("migration/units/u001-katajainen/oracle-latest.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["inputs"]["features_skipped"] = serde_json::json!(["gzip/dict: file-unusable"]);
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    let shown = || {
        let mut app = crate::app::tests::app_of_path(&root);
        app.select(Selection::Unit("u001-katajainen".into()));
        key(&mut app, 'v');
        super::text(&render(&mut app, 160, 70))
    };
    let screen = shown();
    let at = |screen: &str, words: &str| screen.find(words).unwrap_or_else(|| panic!("{screen}"));
    let heading = at(&screen, "Your scenarios that could not run");
    let named = "gzip/dict: its file tests/x.dict is not here — put the file back or change the \
                 scenario";
    assert!(at(&screen, named) > heading, "{screen}");
    // It is there again: the record does not say which it was.
    std::fs::create_dir_all(root.join("tests")).unwrap();
    std::fs::write(root.join("tests/x.dict"), "one").unwrap();
    at(
        &shown(),
        "gzip/dict: a file it puts in the program's folder cannot be used — put the file back or \
         change the scenario",
    );
}
