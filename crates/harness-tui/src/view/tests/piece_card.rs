//! A piece's card: its summary in groups, what the build left out, files and
//! copied tables, the names in columns, a piece with no test program or one
//! no test program can check, and how to change its Rust.

use super::*;

#[test]
fn a_units_view_leads_with_its_summary_and_folds_its_code() {
    let mut app = app_of("targets/zopfli", "unitsum");
    app.select(Selection::Unit("u-cache".into()));
    let buffer = render(&mut app, 80, 30);
    golden("unit-80x30.txt", &app, &buffer);
    let screen = text(&buffer);
    let view: Vec<String> = screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim_end().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(view[0], "Step 6 of 8: Test program", "{screen}");
    let view = &view[1..];
    assert_eq!(
        view.first().map(String::as_str),
        Some("◇ u-cache no test program"),
        "{screen}"
    );
    assert!(view[1].starts_with("Next: "), "{screen}");
    assert_eq!(
        view.last().map(String::as_str),
        Some(CODE_FOLDED),
        "{screen}"
    );
    for words in [
        "This piece",
        "  5 exported functions in 1 file — src/zopfli/cache.c",
        "Where it stands",
        "  No Rust yet",
        "  5 of your features run it",
        "  Tries: none yet",
        "Functions (5)  lines of C",
        "  ZopfliCacheToSublen   22",
        "ZopfliSublenToCache   32",
    ] {
        assert!(screen.contains(words), "{words}:\n{screen}");
    }
    assert!(
        !screen.contains("void ZopfliCacheToSublen"),
        "folded: {screen}"
    );
    // Enter in the View opens it (the heading is its one row to act on);
    // Files' → into the View does too. The heading says the way that
    // works from where the keys are: Tab, then Enter, as it promises.
    crate::app::tests::code(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::View);
    let screen = text(&render(&mut app, 80, 30));
    assert!(screen.contains(CODE_FOLDED_IN_VIEW), "{screen}");
    assert!(hints(&app).contains(&("Enter", "open the code")));
    crate::app::tests::code(&mut app, KeyCode::Enter);
    assert!(app.code_open && matches!(app.mode, Mode::Normal));
    let screen = text(&render(&mut app, 80, 30));
    assert!(screen.contains("▾ C source"), "{screen}");
    assert!(screen.contains("void ZopfliCacheToSublen"), "{screen}");
    // Open, Enter is the menu again; another unit starts folded.
    crate::app::tests::code(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Menu(_)));
    app.mode = Mode::Normal;
    app.focus = Focus::Files;
    app.select(Selection::Unit("u-hash".into()));
    assert!(!app.code_open);
    // Nothing under it (no Rust, no tries: no ▸, item 18): → goes
    // straight into its View, the code open.
    crate::app::tests::code(&mut app, KeyCode::Right);
    assert!(app.code_open && app.focus == Focus::View);
    // A file's View keeps its code: there is nothing else to say.
    app.select(Selection::File("src/zopfli/cache.h".into()));
    let screen = text(&render(&mut app, 80, 30));
    assert!(!screen.contains(CODE_FOLDED), "{screen}");
}

/// A piece's card says, one line each, what the build said against the
/// scan: functions left out because this build does not compile them, or
/// a build that names its functions differently, so nothing was left out.
/// With neither, the card says nothing about it.
#[test]
fn a_units_summary_says_what_the_build_left_out() {
    let app = app_of("targets/zopfli", "unitbuilt");
    let summary = |unit: &UnitView| -> String {
        unit_summary(&app, unit, 300)
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut unit = app
        .snapshot
        .units
        .iter()
        .find(|u| u.unit.id == "u-cache")
        .expect("u-cache")
        .clone();
    let plain = summary(&unit);
    assert!(!plain.contains("Left out:"), "{plain}");
    assert!(
        !plain.contains("names its functions differently"),
        "{plain}"
    );

    unit.unit.not_built = vec!["ZopfliOld".into(), "ZopfliOlder".into()];
    let left_out = summary(&unit);
    assert!(
        left_out.contains(
            "Left out: 2 functions in the source that this build does not compile — ZopfliOld, ZopfliOlder"
        ),
        "{left_out}"
    );
    assert!(
        !left_out.contains("names its functions differently"),
        "{left_out}"
    );

    unit.unit.not_built.clear();
    unit.unit.build_only = vec!["zopfli_renamed".into()];
    let renamed = summary(&unit);
    assert!(
        renamed.contains(
            "The build names its functions differently from the source (1 name the scan does not know) — nothing was left out"
        ),
        "{renamed}"
    );
    assert!(!renamed.contains("Left out:"), "{renamed}");
    assert!(!plain.contains("Built under other names"), "{plain}");

    // A rename the plan step made certain: one row in words.
    unit.unit.build_only.clear();
    let all: Vec<(String, String)> = unit
        .unit
        .symbols
        .iter()
        .map(|s| (s.clone(), format!("LZ4_{s}")))
        .collect();
    let first = all[0].0.clone();
    unit.unit.link_names = all.into_iter().collect();
    let built = summary(&unit);
    assert!(
        built.contains(&format!(
            "Built under other names: LZ4_ in front of each ({first} is LZ4_{first})"
        )),
        "{built}"
    );
    assert!(
        !built.contains("names its functions differently"),
        "{built}"
    );
    unit.unit.link_names = [(first.clone(), format!("NS_{first}"))]
        .into_iter()
        .collect();
    if unit.unit.symbols.len() > 1 {
        assert!(
            summary(&unit).contains(&format!(
                "Built under other names: NS_ in front of 1 of them ({first} is NS_{first})"
            )),
            "{}",
            summary(&unit)
        );
    }
}

/// A piece whose C opens files says so under This piece, and under
/// Where it stands what its test program does with files; a piece that
/// stays C says why, in the refusal's own words, and nothing of files
/// (DECISIONS 2026-11-28). Without either, the card says nothing of it.
#[test]
fn a_file_piece_and_a_piece_that_stays_c_say_so_on_the_card() {
    let app = app_of("targets/zopfli", "filecard");
    let mut unit = app
        .snapshot
        .units
        .iter()
        .find(|u| u.unit.id == "u-cache")
        .expect("u-cache")
        .clone();
    use crate::model::DriverState;
    let opens = "Reads and writes files — its Rust may too, as its C does";
    let (old, new) = (TEST_PROGRAM_NO_FILES, TEST_PROGRAM_FILES);
    let plain = summary_text(&app, &unit, 300).join("\n");
    assert!(
        !plain.contains(opens) && !plain.contains(old) && !plain.contains(new),
        "{plain}"
    );

    // What the person allowed it, with what the checks see of it; not while
    // it waits for the yes, which the line under its state says.
    let mut allowed = unit.clone();
    allowed.report.permissions = vec!["reads the program's environment (getenv), which".into()];
    let card = summary_text(&app, &allowed, 300).join("\n");
    assert!(
        card.contains("Reads the program's environment (getenv)"),
        "{card}"
    );
    allowed.cannot_move = Some("u-cache stays in C until you allow".into());
    let card = summary_text(&app, &allowed, 300).join("\n");
    assert!(!card.contains("Reads the program's environment"), "{card}");
    // In Rust already, it is not said to stay in C: the line of what stands
    // for it is.
    assert!(card.contains("stays in C until you allow"), "{card}");
    for status in [
        harness_core::UnitStatus::Verified,
        harness_core::UnitStatus::Merged,
    ] {
        allowed.unit.status = status;
        let card = summary_text(&app, &allowed, 300).join("\n");
        assert!(!card.contains("stays in C"), "{card}");
        assert!(card.contains("Reads the program's environment"), "{card}");
    }

    // A file piece with no test program yet: the file line, no line
    // about a test program it does not have.
    unit.file_grant = true;
    unit.driver = DriverState::None;
    let none = summary_text(&app, &unit, 300).join("\n");
    assert!(
        none.contains(opens) && !none.contains(old) && !none.contains(new),
        "{none}"
    );

    // With a test program made before test programs could open files.
    unit.driver = DriverState::Validated;
    let lines = summary_text(&app, &unit, 300);
    let at = |needle: &str| lines.iter().position(|l| l.contains(needle));
    let (piece, stands) = (at("This piece").unwrap(), at("Where it stands").unwrap());
    let opens_at = at(opens).expect("the file line");
    let checked_at = at(old).expect("the check line");
    assert!(piece < opens_at && opens_at < stands, "{lines:?}");
    assert!(stands < checked_at, "{lines:?}");
    assert!(at(new).is_none(), "{lines:?}");

    // With one whose check compared the files its runs left.
    unit.test_program_files = true;
    let with = summary_text(&app, &unit, 300).join("\n");
    assert!(with.contains(new) && !with.contains(old), "{with}");
    let checked = new;

    let why = "u-cache stays in C for now: its C starts or signals other programs \
                   (popen), which the harness cannot yet move — nothing else is affected";
    unit.cannot_move = Some(why.into());
    let stays = summary_text(&app, &unit, 300).join("\n");
    assert!(stays.contains(why), "{stays}");
    assert!(
        !stays.contains(opens) && !stays.contains(checked),
        "{stays}"
    );
}

/// A piece whose Rust in use holds tables the harness copied from its
/// C says so in one line under Where it stands, drawn at 80 columns:
/// how many, and how many values, thousands separated; one table in the
/// singular. A piece without them says nothing of tables.
#[test]
fn a_piece_with_copied_tables_says_so_where_it_stands() {
    let mut app = app_of("targets/zopfli", "tablescard");
    let id = app.snapshot.units[0].unit.id.clone();
    app.select(Selection::Unit(id));
    app.focus = Focus::View;
    let plain = text(&render(&mut app, 80, 60));
    assert!(!plain.contains("Tables:"), "{plain}");

    app.snapshot.units[0].tables = Some(crate::model::TablesInUse {
        tables: 2,
        values: 22_345,
    });
    // The View's column of each row (right of the tree's border), its
    // wrapped rows read as one text.
    let view_text = |screen: &str| -> String {
        screen
            .lines()
            .filter_map(|r| r.rsplit_once("││").map(|(_, v)| v))
            .map(|v| v.trim_end_matches('│').trim())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let screen = text(&render(&mut app, 80, 60));
    let view = view_text(&screen);
    let line = view
        .find("Tables: 2 copied from the C by the harness (22,345 values)")
        .unwrap_or_else(|| panic!("{screen}"));
    let stands = view.find("Where it stands").expect("the heading");
    let tries = view.find("Tries:").expect("the tries line");
    assert!(stands < line && line < tries, "{screen}");
    assert!(!screen.contains("tables.rs"), "{screen}");
    assert!(screen.lines().all(|r| r.chars().count() <= 80));

    app.snapshot.units[0].tables = Some(crate::model::TablesInUse {
        tables: 1,
        values: 520,
    });
    let screen = text(&render(&mut app, 80, 60));
    assert!(
        view_text(&screen)
            .contains("Tables: 1 table copied from the C by the harness (520 values)"),
        "{screen}"
    );
}

/// The count is read from the harness's own file, as it writes it.
#[test]
fn the_tables_count_is_read_from_the_crates_file() {
    // The shape of harness-scan's `tables_rs` (format 1), cut short.
    let file = "// RuHarness tables, format 1. Copied from this piece's C by the harness, \
                    value for value.\n// Not written by a model and not for editing: the \
                    harness writes this file itself.\n#![allow(dead_code)]\n\n\
                    /// C: `static const unsigned char a[600]` (src/t.c:1)\n\
                    pub(crate) static A: [u8; 600] = [\n    0, 1,\n];\n\n\
                    /// C: `static const int b[601]` (src/t.c:2)\n\
                    pub(crate) static B: [i32; 601] = [\n    0x0, -1,\n];\n";
    let dir = std::env::temp_dir().join(format!(
        "harness-tui-tables-{}-{}",
        std::process::id(),
        harness_core::hash::random_hex(4)
    ));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    assert_eq!(crate::model::tables_in(&dir), None);
    std::fs::write(dir.join("src/tables.rs"), file).unwrap();
    assert_eq!(
        crate::model::tables_in(&dir),
        Some(crate::model::TablesInUse {
            tables: 2,
            values: 1201
        })
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(with_commas(0), "0");
    assert_eq!(with_commas(999), "999");
    assert_eq!(with_commas(1000), "1,000");
    assert_eq!(with_commas(1_234_567), "1,234,567");
}

/// A piece's card is groups under titles, in order — This piece, Where
/// it stands, Functions — and without a verdict no Checks group.
#[test]
fn a_units_summary_comes_in_groups() {
    let mut app = app_of("targets/zopfli", "unitgroups");
    app.select(Selection::Unit("u-cache".into()));
    let unit = app
        .snapshot
        .units
        .iter()
        .find(|u| u.unit.id == "u-cache")
        .expect("u-cache")
        .clone();
    assert!(app.shown_verdict().is_none());
    let lines = summary_text(&app, &unit, 80);
    assert_eq!(
        summary_groups(&lines),
        ["This piece", "Where it stands", "Functions (5)  lines of C"],
        "{lines:#?}"
    );
    // The lead, unchanged, is first; then its blank, then This piece.
    let lead: Vec<String> = unit_lead(&app, &unit, 80)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert!(lead[0].starts_with("◇ u-cache"), "{lead:#?}");
    assert!(lead.iter().any(|l| l.starts_with("Next: ")), "{lead:#?}");
    assert_eq!(lines[..lead.len()], lead[..], "{lines:#?}");
    let piece = lines.iter().position(|l| l == "This piece").unwrap();
    assert_eq!(piece, lead.len() + 1, "{lines:#?}");
    assert_eq!(
        lines[piece + 1],
        "  5 exported functions in 1 file — src/zopfli/cache.c"
    );
    // The names left the first row: they are under Functions only.
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("ZopfliInitCache"))
            .count(),
        1,
        "{lines:#?}"
    );
}

/// With a verdict, its checks are a group of their own between Where it
/// stands and Functions.
#[test]
fn a_checked_units_summary_has_its_checks_group() {
    let mut app = app("unitchecks");
    app.select(Selection::Unit("u-lib".into()));
    assert!(app.shown_verdict().is_some());
    let unit = app
        .snapshot
        .units
        .iter()
        .find(|u| u.unit.id == "u-lib")
        .expect("u-lib")
        .clone();
    let lines = summary_text(&app, &unit, 80);
    let groups = summary_groups(&lines);
    assert_eq!(groups.len(), 4, "{lines:#?}");
    assert_eq!(groups[..2], ["This piece", "Where it stands"], "{lines:#?}");
    assert!(groups[2].starts_with("Checks"), "{lines:#?}");
    assert_eq!(groups[3], "Functions (1)  lines of C", "{lines:#?}");
}

/// A piece with no exported functions has no Functions group (and no
/// sizes, its pairs unread: no "lines of C" either).
#[test]
fn a_units_summary_without_functions_has_no_functions_group() {
    let app = app_of("targets/zopfli", "unitnofns");
    let mut unit = app
        .snapshot
        .units
        .iter()
        .find(|u| u.unit.id == "u-cache")
        .expect("u-cache")
        .clone();
    let lines = summary_text(&app, &unit, 80);
    assert!(
        summary_groups(&lines).contains(&"Functions (5)".to_string()),
        "unread pairs: names, no sizes: {lines:#?}"
    );
    unit.unit.symbols.clear();
    let lines = summary_text(&app, &unit, 80);
    assert_eq!(
        summary_groups(&lines),
        ["This piece", "Where it stands"],
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"  0 exported functions in 1 file — src/zopfli/cache.c".to_string()),
        "{lines:#?}"
    );
}

/// The column layout: read down each column, every cell as wide as the
/// widest, counts right-aligned in the label role (a 0 leaves its place
/// empty), three spaces between columns, one column when narrow, a cell
/// wider than the pane clipped; nothing for nothing.
#[test]
fn the_names_are_laid_out_in_columns() {
    let rows = |lines: &[Line<'static>]| -> Vec<String> {
        lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect()
    };
    assert!(columns(&[], 80).is_empty());
    // Sized: five cells, room for two columns (11 + 3 + 11 = 25 of 28).
    let sized = [
        ("alpha", Some(22)),
        ("b", Some(5)),
        ("gamma", Some(19)),
        ("d", Some(0)),
        ("epsilon", Some(132)),
    ];
    let lines = columns(&sized, 30);
    assert_eq!(
        rows(&lines),
        [
            "  alpha    22   d",
            "  b         5   epsilon 132",
            "  gamma    19",
        ]
    );
    // The counts in the label role, the names and padding plain.
    for line in &lines {
        for span in &line.spans {
            let is_count =
                span.content.chars().all(|c| c.is_ascii_digit()) && !span.content.is_empty();
            let want = if is_count {
                label_role()
            } else {
                Style::default()
            };
            assert_eq!(span.style, want, "{span:?}");
        }
    }
    assert_eq!(lines[1].spans.len(), 6, "{:?}", lines[1]);
    // Unsized, uniform cells: one row of three.
    let three = [("a", None), ("bbb", None), ("cc", None)];
    assert_eq!(rows(&columns(&three, 20)), ["  a     bbb   cc"]);
    // Narrow: one column, still in order.
    assert_eq!(rows(&columns(&three, 6)), ["  a", "  bbb", "  cc"]);
    // Wider than the pane: clipped, never wrapped.
    assert_eq!(rows(&columns(&[("abcdefghij", None)], 6)), ["  abcd"]);
    assert_eq!(rows(&columns(&sized, 6)).len(), 5);
    for row in rows(&columns(&sized, 6)) {
        assert!(width_of(&row) <= 6, "{row:?}");
    }
}

/// A piece whose test program the model, asked about today's C,
/// answered none can check stays C: its
/// row, its short word, its card, its Next line, its menu (Make the
/// test program still offered, Migrate greyed saying why); not counted
/// among the pieces that can move, never the tool's next step, and the
/// tool reads as done once every other piece is in Rust. Asked about
/// other C, or with a test program written since, it is an ordinary
/// piece again.
#[test]
fn a_piece_no_test_program_can_check_stays_c() {
    use crate::app::asks::tests::{test_program_blocked, write_test_program};
    let mut app = app_of("targets/zopfli", "no-test-possible");
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    test_program_blocked(&mut app, "u-cache", None);
    let i = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-cache")
        .unwrap();
    let state = app.files.units[i].state.clone();
    assert_eq!(state, UnitState::NoTestPossible);
    assert_eq!(state.glyph(), "·");
    assert_eq!(state.word(), "stays C (no test found)");
    assert_eq!(state.short_word(), "stays C");
    let sel = Selection::Unit("u-cache".into());
    app.select(sel.clone());
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("· u-cache stays C (no test found)"),
        "{screen}"
    );
    // Nothing to do on it: the line is the tool's step (§9.8); why it
    // stays C is the line above.
    assert!(
        screen.contains("Next: Run the plan — 8 pieces, one after another — press Space"),
        "{screen}"
    );
    let card = crate::explain::explain(&app, &sel).card;
    assert_eq!(
        card[1],
        "Now: it stays in C — asked for its test program, the model answered that none can \
             check this piece.",
        "{card:#?}"
    );
    assert_eq!(
        card[2], "Nothing else is affected: the program runs it in C as before.",
        "{card:#?}"
    );
    assert!(
        card[3].starts_with("To ask again: Make the test program")
            && card[3].contains("asked in the chat before, gives its recorded answer back at no")
            && card[3].contains("first put on the command line is asked anew"),
        "{card:#?}"
    );
    // With a model connected directly, asking again is a new call.
    let hand_off = std::mem::replace(&mut app.config.providers, vec!["anthropic".into()]);
    let card = crate::explain::explain(&app, &sel).card;
    assert_eq!(
        card[3],
        "To ask again: Make the test program — a new call to the model, also when nothing changed.",
        "{card:#?}"
    );
    app.config.providers = hand_off;
    // So it is when the try that said so was a direct model's, whoever made
    // an earlier one.
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let said_so = app.snapshot.units[i].driver_attempts[0].clone();
    let mut earlier = said_so.clone();
    earlier.id = "d-0000000000aa".into();
    earlier.outcome = "failed".into();
    let mut newest = said_so.clone();
    newest.provider = "anthropic".into();
    newest.provider_kind = "anthropic".into();
    let store = |r: &harness_core::attempts::AttemptRecord| {
        let dir = harness_core::attempts::driver_attempt_dir(&ledger, &r.unit, &r.id);
        std::fs::create_dir_all(&dir).unwrap();
        r.store(&dir).unwrap();
        dir
    };
    let earlier_dir = store(&earlier);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(earlier_dir.join("attempt.json"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    store(&newest);
    assert!(app.reload(true));
    assert_eq!(app.snapshot.units[i].driver_attempts.len(), 2);
    let card = crate::explain::explain(&app, &sel).card;
    assert!(card[3].contains("a new call to the model"), "{card:#?}");
    store(&said_so);
    assert!(app.reload(true));
    let card = crate::explain::explain(&app, &sel).card;
    assert!(card[3].contains("at no cost"), "{card:#?}");
    // With the model's recorded reason read, the card gives it, in the
    // model's words, before what follows from it.
    app.snapshot.units[i].no_test_reason = Some("it prints only speeds".into());
    let card = crate::explain::explain(&app, &sel).card;
    assert_eq!(
        card[2], "The model's reason: it prints only speeds",
        "{card:#?}"
    );
    assert_eq!(
        card[3], "Nothing else is affected: the program runs it in C as before.",
        "{card:#?}"
    );
    app.snapshot.units[i].no_test_reason = None;
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    let make = m
        .items
        .iter()
        .find(|i| i.label == "Make the test program — ask in chat")
        .expect("Make the test program listed");
    assert_eq!(make.greyed, None);
    let migrate = m
        .items
        .iter()
        .find(|i| i.label == "Migrate — ask in chat")
        .expect("Migrate listed");
    assert_eq!(
        migrate.greyed.as_deref(),
        Some("it stays in C: no test program can check it")
    );
    app.mode = Mode::Normal;
    // Two stay C (main's piece and this one): 9 can move, 1 done.
    assert_eq!(crate::explain::piece_counts(&app), (9, 1, 2));
    // With the chat on, the plan run takes the 8 others (never it);
    // by hand, the count says the same.
    let chat = app.chat_on;
    app.chat_on = true;
    let next = app.next_step().expect("a Next step");
    assert_eq!(next.text, "Run the plan — 8 pieces, one after another");
    app.chat_on = false;
    let next = app.next_step().expect("a Next step");
    assert!(!next.text.contains("u-cache"), "{}", next.text);
    assert!(next.text.ends_with("(1 of 9 in Rust)"), "{}", next.text);
    app.chat_on = chat;
    // Every other piece in Rust: done as far as this version goes.
    for info in app.files.units.iter_mut() {
        if !info.state.stays_c() {
            info.state = UnitState::Migrated(crate::files::Origin::Pipeline);
        }
    }
    app.speed.group = crate::speed::Group::NotYetRun;
    let next = app.next_step().expect("a Next step");
    assert!(!next.text.contains("u-cache"), "{}", next.text);
    // Only the finish: the check on real inputs, never features or
    // speed (the cold walk of 2026-12-15).
    assert!(
        next.text == "Done as far as this version goes — 2 pieces stay C"
            || next.text == crate::inputs::CHECK_NEXT,
        "{}",
        next.text
    );
    // Asked about other C: an ordinary piece.
    let mut other = app_of("targets/zopfli", "no-test-other-c");
    test_program_blocked(&mut other, "u-cache", Some("blake3:other"));
    assert_eq!(other.files.units[i].state, UnitState::NoTestProgram);
    // A test program written since: an ordinary piece again.
    write_test_program(&mut app, "u-cache");
    assert_eq!(app.files.units[i].state, UnitState::TestProgramStale);
}

/// A piece handed a stream whose test program was checked before test
/// programs could make streams, drawn at 80 columns: its row and card
/// say its test program is out of date, and its Next step makes it
/// again — also once a try at its Rust was made with the old one.
#[test]
fn a_stream_pieces_old_test_program_reads_out_of_date_at_80_columns() {
    let mut app = app_of("targets/zopfli", "stream-old-80");
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    crate::app::asks::tests::stream_piece_with_old_test_program(&mut app, "u-cache");
    app.select(Selection::Unit("u-cache".into()));
    // At 80 columns: the card's title and state line say it, the Next
    // line (its last words wrapped) leads to the test program, and the
    // status line under the panes says it too. The Files pane has no
    // room for the row's word beside the name.
    let screen = text(&render(&mut app, 80, 30));
    for words in [
        "u-cache · test program out of date",
        "◇ u-cache test program out of date",
        "Step 6 of 8: Test program",
        "Next: Make the test program again — ask in chat —",
        "u-cache: one piece of the program; test program out of date.",
    ] {
        assert!(screen.contains(words), "{words}: {screen}");
    }
    assert!(!screen.contains("Migrate"), "{screen}");
    // Wider, the row's whole word.
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("◇ u-cache test program out of date "),
        "{screen}"
    );
    // A try at its Rust made with the old test program: still its test
    // program first, never Migrate (which the chat would refuse).
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let dir = harness_core::attempts::attempt_dir(&ledger, "u-cache", "a-0123456789ab");
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = crate::app::asks::tests::finished_rust_try("u-cache", "a-0123456789ab");
    r.outcome = "red".into();
    r.store(&dir).unwrap();
    app.reload(true);
    let i = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-cache")
        .unwrap();
    assert_eq!(app.files.units[i].state, UnitState::RustTried);
    let screen = text(&render(&mut app, 80, 30));
    assert!(
        screen.contains("Next: Make the test program again — ask in chat —"),
        "{screen}"
    );
    assert!(screen.contains("◐ u-cache Rust tried"), "{screen}");
    assert!(!screen.contains("migrate it again"), "{screen}");
    // Accepted once, then red on a re-check (the check refuses its old
    // test program): its test program first too.
    app.files.units[i].state = UnitState::Failing;
    let screen = text(&render(&mut app, 80, 30));
    assert!(
        screen.contains("Next: Make the test program again — ask in chat —"),
        "{screen}"
    );
    assert!(!screen.contains("migrate it again"), "{screen}");
}

/// A unit with no test program says "No Rust yet" and leads to its test
/// program (§9.4): its Next step, its menu's first item, Migrate greyed
/// saying why; the project's Next step opens it. Once it has one, the
/// Next step is its Rust.
#[test]
fn a_unit_with_no_test_program_leads_to_it() {
    let mut app = app_of("targets/zopfli", "planned-next");
    app.chat_on = true;
    app.chat.bins = Ok(crate::chat::runtime::Binaries {
        claude: "/bin/sh".into(),
        mcp: "/bin/sh".into(),
    });
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("◇ u-cache no test program "), "{screen}");
    assert!(screen.contains("No Rust yet"), "{screen}");
    assert!(
        screen.contains("Next: Make the test program — ask in chat — press Space"),
        "{screen}"
    );
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    assert_eq!(m.items[0].label, "Make the test program — ask in chat");
    assert_eq!(m.items[0].greyed, None);
    let migrate = m
        .items
        .iter()
        .find(|i| i.label == "Migrate — ask in chat")
        .expect("Migrate listed");
    assert_eq!(
        migrate.greyed.as_deref(),
        Some("it has no test program yet — Make the test program first")
    );
    app.mode = Mode::Normal;
    // With the chat on, the tool row offers the plan run; the piece by
    // hand with it off (docs/RUN-THE-PLAN-DESIGN.md).
    let next = app.next_step().expect("a Next step");
    assert_eq!(next.text, "Run the plan — 10 pieces, one after another");
    app.chat_on = false;
    let next = app.next_step().expect("a Next step");
    assert_eq!(
        next.text, "Open u-cache, the next piece to move (1 of 10 in Rust)",
        "{}",
        next.text
    );
    assert_eq!(
        next.action,
        Some(crate::menu::Action::OpenUnit("u-cache".into()))
    );
    app.chat_on = true;
    crate::app::asks::tests::give_test_program(&mut app, "u-cache");
    app.select(Selection::Unit("u-cache".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("◈ u-cache test program ready "), "{screen}");
    assert!(
        screen.contains("Next: No Rust yet — ask the chat to migrate it"),
        "{screen}"
    );
    assert!(!screen.contains("No crate yet"), "{screen}");
    assert!(!screen.contains("no crate"), "{screen}");
    // Its code opens with no Rust column beside it: the C alone.
    app.code_open = true;
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("C  ZopfliCacheToSublen (cache.c:87)"),
        "{screen}"
    );
    assert!(!screen.contains("│ no Rust yet"), "{screen}");
    assert!(!screen.contains("⇄"), "{screen}");
    assert!(!screen.contains(" │ ~"), "{screen}");
    app.chat_on = false;
    let next = app.next_step().expect("a Next step");
    assert_eq!(
        next.text,
        "Migrate u-cache, the next piece to move (1 of 10 in Rust) — the chat writes its Rust"
    );
    app.chat_on = true;
    assert_eq!(next.action, Some(crate::menu::Action::Migrate));
    // A unit that calls other units moves like any other
    // (docs/BEYOND-LEAVES-DESIGN.md §5): its stage words, its test
    // program recommended, nothing greyed for what it calls.
    app.select(Selection::Unit("u-lz77".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("◇ u-lz77 no test program "), "{screen}");
    assert!(!screen.contains("u-lz77 stays C"), "{screen}");
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    assert_eq!(m.items[0].label, "Make the test program — ask in chat");
    assert_eq!(m.items[0].greyed, None);
    app.mode = Mode::Normal;
    // The piece holding main moves last: said, and nothing recommended
    // in its menu while other pieces are still C.
    app.select(Selection::Unit("u-zopfli_bin".into()));
    let screen = text(&render(&mut app, 160, 40));
    // Said plainly (fix 22 of the newcomer walk).
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(
            "It holds the program's start: it moves last, when every other piece is in Rust."
        ),
        "{screen}"
    );
    assert!(
        screen.contains("· u-zopfli_bin moves last (the program's start)"),
        "{screen}"
    );
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    assert!(m.reason.is_none());
    for (label, why) in [
        (
            "Make the test program — ask in chat",
            crate::files::NO_TEST_PROGRAM_FOR_START,
        ),
        (
            "Migrate — ask in chat",
            "it moves last: 9 pieces are still C",
        ),
    ] {
        let it = m.items.iter().find(|i| i.label == label).expect(label);
        assert_eq!(it.greyed.as_deref(), Some(why), "{label}");
    }
}

/// How to change a unit's Rust follows where it came from (§3.11).
#[test]
fn the_change_follows_the_provenance() {
    use crate::model::ProvenanceView as P;
    use crate::speed::change_words;
    let app = crate::app::tests::app("speed-change");
    let mut unit = app.snapshot.unit("u-lib").unwrap().clone();
    unit.provenance = P::Pipeline("a-13c941dfff95".into());
    assert_eq!(
        change_words(&unit, true, "migration"),
        "Modify a-13c9 with a note about speed (give these numbers), then Accept the new try \
             in place of the Rust in use, measure this piece again — and if it is not \
             faster, Go back to a-13c9"
    );
    // No provider: Modify is greyed, said in the cockpit's own words
    // (build note 30) — the very reason the greyed item gives.
    let mut no_provider = App::new(
        crate::app::Config {
            providers: Vec::new(),
            ..app.config.clone()
        },
        crate::load::read(&app.config.target).unwrap(),
    );
    no_provider.select(Selection::Attempt(
        "u-lib".into(),
        crate::app::tests::PROVENANCE.into(),
    ));
    let modify = no_provider
        .menu_items()
        .into_iter()
        .find(|i| i.label == "Modify with a note")
        .expect("Modify offered, greyed");
    assert_eq!(modify.greyed.as_deref(), Some(crate::model::NO_PROVIDER));
    assert_eq!(
        change_words(&unit, false, "migration"),
        format!(
            "Modify is greyed: {} — with one, Modify a-13c9 with a note about speed (give \
                 these numbers), then Accept the new try in place of the Rust in use, \
                 measure this piece again — and if it is not faster, Go back to a-13c9",
            crate::model::NO_PROVIDER
        )
    );
    // A steer's attempt and a chat's are a model's too: the same words.
    let modify = change_words(&unit, true, "migration");
    for made in [
        P::Steered("a-13c941dfff95".into()),
        P::Chat("a-13c941dfff95".into()),
    ] {
        unit.provenance = made.clone();
        assert_eq!(change_words(&unit, true, "migration"), modify, "{made:?}");
    }
    unit.provenance = P::Ambiguous(vec!["a-28d8aaaa".into(), "a-13c9bbbb".into()]);
    assert!(
        change_words(&unit, true, "migration").starts_with("Modify a-13c9 "),
        "the lowest id"
    );
    let dir = std::env::temp_dir().join(format!("speed-change-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/logic.rs"), "").unwrap();
    std::fs::write(dir.join("src/ffi.rs"), "").unwrap();
    unit.crate_dir = Some(dir.clone());
    // A recorded hand edit: the edit alone is never accepted, so the
    // words name Replace (and the way back to the attempt in use now) —
    // build note 22; tests/speed_change.rs runs each act.
    unit.provenance = P::Human {
        attempt: "a-77b2aaaa".into(),
        origin: "a-66c1bbbb".into(),
    };
    assert_eq!(
        change_words(&unit, true, "migration"),
        "Hand edit u-lib's Rust, then Accept the new try in place of the Rust in use \
             and measure this piece again — and if it is not faster, Go back to a-77b2"
    );
    // A crate without either file Hand edit opens: commit, edit, verify.
    for missing in ["src/ffi.rs", "src/logic.rs"] {
        std::fs::remove_file(dir.join(missing)).unwrap();
        assert!(
            change_words(&unit, true, "migration")
                .starts_with("Commit the piece's Rust first (git)"),
            "without {missing}"
        );
        std::fs::write(dir.join(missing), "").unwrap();
    }
    // Code the cockpit did not record, even with both files: there is
    // no attempt to Replace it back with.
    unit.provenance = P::None;
    assert!(
        change_words(&unit, true, "migration").starts_with("Commit the piece's Rust first (git)")
    );
    assert!(
        change_words(&unit, true, "migration").contains("run harness verify u-lib in a terminal")
    );
    // On a mapped tool the command carries its `--tool`.
    assert!(change_words(&unit, true, "migration/tools/t-lzg")
        .contains("run harness verify u-lib --tool t-lzg in a terminal"));
    let _ = std::fs::remove_dir_all(dir);
}
