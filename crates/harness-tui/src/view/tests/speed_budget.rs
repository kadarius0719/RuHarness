//! The speed budget in the cockpit (docs/SPEED-BUDGET-DESIGN.md §2, §3;
//! the cockpit's step of 2026-12-01): the budget's line under the Speed
//! view's heading, each reading at the end of the program's rows, `·
//! accepted` on a piece's rows, the Next lines in their order of urgency,
//! the picker, the Accept dialog, the greyed reasons, the busy guard, the
//! cards and the chat's brief.

use super::*;
use crate::menu::Action;
use harness_core::perf::budget::{self as b, Budget};
use harness_core::perf::results as res;

const U: &str = "u001-katajainen";

/// The perf folder of `app`'s target.
fn perf_dir(app: &App) -> std::path::PathBuf {
    harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target))
}

/// `app` re-read with the budget file `file`.
pub(super) fn with_budget(app: &App, file: &Budget) -> App {
    b::write_budget(&b::budget_path(&perf_dir(app)), file).unwrap();
    crate::app::tests::app_of_path(&app.config.target)
}

/// A budget of `percent`, nothing accepted.
fn percent(p: Option<u32>) -> Budget {
    Budget {
        percent: p,
        accepted: Vec::new(),
    }
}

/// The zopfli copy with u001 6.2 % (5.6–6.8 %) slower on big-text, the
/// program as it stands the same.
fn slower(tag: &str) -> App {
    write_speed_results(&app_of("targets/zopfli", tag), false)
}

/// [`slower`] without the program as it stands's rows: u001's row is the
/// program's (one piece measured).
fn one_piece(tag: &str) -> App {
    let app = slower(tag);
    let path = res::program_path(&perf_dir(&app));
    let mut program = res::read_program(&path).unwrap().unwrap();
    program.as_it_stands.clear();
    res::write_program(&path, &program).unwrap();
    crate::app::tests::app_of_path(&app.config.target)
}

/// The Speed View's lines, at `width` columns of View pane, and the buffer.
fn speed_lines(app: &mut App, width: u16) -> (Vec<String>, Buffer) {
    app.select(Selection::Speed);
    // The Files pane takes about a third: a screen this wide leaves the
    // View `width` columns or more.
    let buffer = render(app, width + 26 + 2, 60);
    let lines = text(&buffer)
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim_end().to_string())
        .collect();
    (lines, buffer)
}

/// The line of workload `w` after the heading `heading`.
fn row_after(lines: &[String], heading: &str, w: &str) -> String {
    let at = lines
        .iter()
        .position(|l| l.trim() == heading || l.starts_with(&format!("{heading} ·")))
        .unwrap_or_else(|| panic!("{heading}: {lines:#?}"));
    lines[at..]
        .iter()
        .find(|l| l.starts_with(&format!("  {w} ")))
        .unwrap_or_else(|| panic!("{w}: {lines:#?}"))
        .clone()
}

/// The colour of the cells holding `needle` on the screen.
fn colour_of(buffer: &Buffer, needle: &str) -> Option<ratatui::style::Color> {
    (0..buffer.area.height).find_map(|y| {
        runs(buffer, y)
            .into_iter()
            .find(|r| r.text.contains(needle))
            .map(|r| r.fg)
    })
}

/// The Speed row's Next line.
fn speed_next(app: &App) -> String {
    app.advice(&Selection::Speed).unwrap().line()
}

/// The budget's line under the heading, with and without a budget, at 54
/// columns and wide; each reading at the end of the program's rows, the
/// over one alone in the attention colour.
#[test]
fn the_budget_line_and_each_reading_on_the_programs_rows() {
    let mut app = slower("budget-readings");
    for width in [54, 120] {
        let (lines, _) = speed_lines(&mut app, width);
        let at = lines
            .iter()
            .position(|l| l == "Speed — your workloads, the C against the Rust in use")
            .unwrap_or_else(|| panic!("{lines:#?}"));
        assert_eq!(lines[at + 1], "Budget: not set", "{lines:#?}");
        // No budget: no reading on the rows.
        let row = row_after(
            &lines,
            "As it stands (1 of 2 pieces — 1 left out)",
            "big-text",
        );
        assert!(!row.contains("budget"), "{row}");
    }
    // Over: 5.6–6.8 % against 2 %.
    let mut app = with_budget(&app, &percent(Some(2)));
    for width in [54, 120] {
        let (lines, buffer) = speed_lines(&mut app, width);
        assert!(
            lines.contains(&"Budget: up to 2 % slower than the C".to_string()),
            "{lines:#?}"
        );
        let row = row_after(
            &lines,
            "As it stands (1 of 2 pieces — 1 left out)",
            "big-text",
        );
        // At 54 columns the interval goes before the reading does.
        let want = if width == 54 {
            "  big-text    slower 6.2 % · over your budget"
        } else {
            // The C's time it was compared with follows the Rust's (fix 1).
            "  big-text    CPU 1.29 s against 1.22 s · 12.4 MB · slower 6.2 % (5.6–6.8 %) · over \
             your budget"
        };
        assert_eq!(row, want, "{width}");
        assert_eq!(
            colour_of(&buffer, "· over your budget"),
            attention().fg,
            "the attention colour"
        );
        // A row that is not judged (too short to time) says nothing more.
        let short = row_after(
            &lines,
            "As it stands (1 of 2 pieces — 1 left out)",
            "many-small",
        );
        assert!(!short.contains("budget"), "{short}");
        assert!(!short.contains("not sure"), "{short}");
    }
    // Within: 6.8 ≤ 10.
    let mut app = with_budget(&app, &percent(Some(10)));
    let (lines, buffer) = speed_lines(&mut app, 54);
    let row = row_after(
        &lines,
        "As it stands (1 of 2 pieces — 1 left out)",
        "big-text",
    );
    assert!(row.ends_with("· within your budget"), "{row}");
    assert_ne!(colour_of(&buffer, "· within your budget"), attention().fg);
    // Not sure: 6 % lies inside 5.6–6.8.
    let mut app = with_budget(&app, &percent(Some(6)));
    let (lines, buffer) = speed_lines(&mut app, 54);
    let row = row_after(
        &lines,
        "As it stands (1 of 2 pieces — 1 left out)",
        "big-text",
    );
    assert!(row.ends_with("· not sure"), "{row}");
    assert_ne!(colour_of(&buffer, "· not sure"), attention().fg);
    // A narrow pane drops the row's small print, never the reading.
    let mut app = with_budget(&app, &percent(Some(2)));
    let side = crate::speed::SideKey::AsItStands;
    let big = &app.speed.program_rows[0];
    let tail = budget_tail(&app.speed, &side, big);
    for (width, want) in [
        (46, "  big-text    slower 6.2 % · over your budget"),
        (40, "  big-text    over your budget"),
    ] {
        let line = &speed_row_lines(big, &crate::speed::RowMark::None, 12, width, &tail)[0];
        let got: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(got.trim_end(), want, "{width}");
    }
    // The focused row's full words carry the reading in core's words: the
    // C's two rows are links 0 and 1, the program as it stands's 2 and 3,
    // u001's heading 4 and its rows 5 and 6.
    app.select(Selection::Speed);
    app.focus = Focus::View;
    app.link = Some(2);
    let screen = text(&render(&mut app, 200, 60));
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(&format!(
            "The program on big-text: over your budget of 2 % (6.2 %, 5.6–6.8 %; without \
             u-zopfli_bin) — {U} costs it"
        )),
        "{screen}"
    );
    app.link = Some(5);
    let screen = text(&render(&mut app, 200, 60));
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(&format!(
            "{U}: costs your budget of 2 % (6.2 % on big-text)"
        )),
        "{screen}"
    );
}

/// `· accepted` on a piece's rows while its acceptance counts; the
/// heading says when it no longer holds, in the attention colour.
#[test]
fn an_accepted_piece_reads_accepted_and_a_lapsed_one_says_so() {
    let app = slower("budget-accepted");
    let entry = app.speed.accept_preview(U).unwrap();
    assert_eq!(entry.high["big-text"], 7, "{entry:?}");
    let accepted = |high: u32, digest: Option<&str>| Budget {
        percent: None,
        accepted: vec![b::Accepted {
            on: "2026-12-01".into(),
            high: [("big-text".to_string(), high)].into_iter().collect(),
            crate_digest: digest.map_or(entry.crate_digest.clone(), str::to_string),
            ..entry.clone()
        }],
    };
    let mut app = with_budget(&app, &accepted(7, None));
    let (lines, _) = speed_lines(&mut app, 54);
    let row = row_after(&lines, U, "big-text");
    assert!(
        row.ends_with("slower 6.2 % (5.6–6.8 %) · accepted"),
        "{row}"
    );
    assert!(lines.iter().any(|l| l == U), "{lines:#?}");
    // Slower than accepted (2 % then): still `· accepted`, the heading says it.
    let mut app = with_budget(&app, &accepted(2, None));
    let (lines, buffer) = speed_lines(&mut app, 54);
    assert!(
        lines.contains(&format!("{U} · slower than when you accepted it")),
        "{lines:#?}"
    );
    assert_eq!(
        colour_of(&buffer, "· slower than when you accepted it"),
        attention().fg
    );
    // Its Rust changed since: lapsed, not `· accepted`.
    let other = format!("blake3:{}", "c".repeat(64));
    let mut app = with_budget(&app, &accepted(7, Some(&other)));
    let (lines, buffer) = speed_lines(&mut app, 54);
    assert!(
        lines.contains(&format!("{U} · its Rust changed since you accepted it")),
        "{lines:#?}"
    );
    assert_eq!(
        colour_of(&buffer, "· its Rust changed since you accepted it"),
        attention().fg
    );
    let row = row_after(&lines, U, "big-text");
    assert!(!row.contains("accepted"), "{row}");
}

/// Each Next line of the Speed row in its order of urgency, each built to
/// be the most urgent in turn; and the tool row's.
#[test]
fn the_speed_rows_next_lines_in_their_order() {
    use crate::app::Act;
    // No budget, a raised piece: open it, to make it faster or accept it.
    let app = slower("budget-next");
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        format!("Next: {U}'s Rust is slower than the C — make it faster or accept it")
    );
    assert_eq!(next.action, Some(Action::OpenUnit(U.into())));
    assert_eq!(
        app.speed_tool_advice().map(|a| a.line()),
        Some(next.line()),
        "the tool row raises it too"
    );
    // Over the budget: the worst workload, the budget, who costs it.
    let app = with_budget(&app, &percent(Some(2)));
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        format!(
            "Next: The program is 6.2 % slower than the C on big-text — over your budget of 2 %; \
             {U} costs it"
        )
    );
    assert_eq!(next.action, Some(Action::OpenUnit(U.into())));
    // Its menu offers the jump, first.
    let mut app = app;
    app.select(Selection::Speed);
    let items = app.menu_items();
    let mut items2 = items.clone();
    crate::menu::recommend(&mut items2, Some(&next));
    assert_eq!(items2[0].label, format!("Open piece {U}"), "{items:?}");
    // Not sure, one piece's row the program's: 31 runs of it.
    let app = with_budget(&one_piece("budget-not-sure"), &percent(Some(6)));
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        format!(
            "Next: Not sure the program is within your budget of 6 % on big-text — Measure {U}'s \
             speed again with 31 runs"
        )
    );
    assert_eq!(next.action, Some(Action::Act(Act::MeasureMore)));
    let mut app = app;
    app.select(Selection::Speed);
    let items = app.menu_items();
    let more = items
        .iter()
        .find(|i| i.label == format!("Measure {U}'s speed again with 31 runs (big-text)"))
        .unwrap_or_else(|| panic!("{items:?}"));
    if cfg!(target_os = "macos") {
        let argv = crate::app::tests::strs(&more.pending.as_ref().unwrap().argv);
        assert_eq!(
            argv[argv.len() - 3..],
            [
                format!("--unit={U}"),
                "--workload=big-text".into(),
                "--runs=31".into()
            ]
        );
    }
    // The program as it stands not sure: its own 31 runs, in the words.
    let app = with_budget(&slower("budget-not-sure-2"), &percent(Some(6)));
    assert_eq!(
        speed_next(&app),
        "Next: Not sure the program is within your budget of 6 % on big-text — Measure the \
         program as it stands again with 31 runs"
    );
    // Not judged: the rows out of date.
    let app = write_speed_results(&app_of("targets/zopfli", "budget-stale"), true);
    let app = with_budget(&app, &percent(Some(10)));
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        "Next: Not judged against your budget — Measure speed"
    );
    assert_eq!(next.action, Some(Action::Act(Act::Measure)));
    // Within: nothing is raised, on the Speed row or the tool row.
    let app = with_budget(&app_of_slower_again("budget-within"), &percent(Some(10)));
    // Nothing to do on the Speed row: its line is the tool's step (§9.8).
    assert_eq!(
        app.advice(&Selection::Speed).unwrap().text,
        app.next_step().unwrap().text,
        "{}",
        speed_next(&app)
    );
    assert_eq!(app.speed_tool_advice(), None, "within: nothing raised");
    let unit = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == U)
        .unwrap();
    assert_eq!(
        app.unit_advice(unit).unwrap().line(),
        "Next: In Rust and checked — nothing to do"
    );
}

/// [`slower`] under another tag (a fresh copy).
fn app_of_slower_again(tag: &str) -> App {
    slower(tag)
}

/// Accepted: the tool row stops raising it; with no budget the Speed row
/// asks for one; over only by the accepted piece, said, not raised.
#[test]
fn an_accepted_piece_is_no_longer_raised() {
    let app = slower("budget-no-raise");
    let mut entry = app.speed.accept_preview(U).unwrap();
    entry.on = "2026-12-01".into();
    let file = |p: Option<u32>| Budget {
        percent: p,
        accepted: vec![entry.clone()],
    };
    let app = with_budget(&app, &file(None));
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        "Next: Say how much slower is acceptable — Set the speed budget"
    );
    assert_eq!(next.action, Some(Action::BudgetPicker));
    assert_eq!(
        app.speed_tool_advice().map(|a| a.line()),
        Some("Next: Speed: Say how much slower is acceptable — Set the speed budget".to_string()),
        "the tool row no longer raises the piece"
    );
    let unit = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == U)
        .unwrap();
    assert_eq!(
        app.unit_advice(unit).unwrap().line(),
        "Next: In Rust and checked — nothing to do"
    );
    // The Speed row's menu recommends the picker.
    let mut app = app;
    app.select(Selection::Speed);
    let mut items = app.menu_items();
    crate::menu::recommend(&mut items, Some(&next));
    assert_eq!(items[0].label, "Set the speed budget…");
    // Over the budget only by it: ordinary words, no call to act.
    let app = with_budget(&app, &file(Some(2)));
    // Nothing to do on the Speed row: its line is the tool's step
    // (docs/COCKPIT-WRAPPER-DESIGN.md §9.8); the budget's line says why.
    assert_eq!(
        app.over_by_accepted().as_deref(),
        Some(format!("over your budget of 2 % by a piece you accepted ({U})").as_str())
    );
    assert_eq!(
        app.advice(&Selection::Speed).unwrap().text,
        app.next_step().unwrap().text,
        "{}",
        speed_next(&app)
    );
    assert_eq!(app.speed_tool_advice(), None);
    let mut app = app;
    let (_, buffer) = speed_lines(&mut app, 54);
    assert_ne!(colour_of(&buffer, "· over your budget"), attention().fg);
}

/// A piece's own Next line: raised, slower than accepted, lapsed.
#[test]
fn a_pieces_own_next_line() {
    use crate::app::Act;
    let app = slower("budget-piece-next");
    let unit = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == U)
        .unwrap();
    let next = app.unit_advice(unit).unwrap();
    assert_eq!(
        next.line(),
        "Next: Its Rust is slower than the C (6.2 % on big-text) — accept it as it is, or \
         change it as said below"
    );
    assert_eq!(next.action, Some(Action::Act(Act::AcceptSpeed)));
    let entry = app.speed.accept_preview(U).unwrap();
    let mut worse = entry.clone();
    worse.on = "2026-12-01".into();
    worse.high.insert("big-text".into(), 2);
    let app = with_budget(
        &app,
        &Budget {
            percent: None,
            accepted: vec![worse.clone()],
        },
    );
    assert_eq!(
        app.unit_advice(unit).unwrap().line(),
        "Next: Slower than when you accepted it on big-text (2 % then, 6.2 % now) — accept it \
         again as it is, or change it as said below"
    );
    let mut lapsed = worse;
    lapsed.crate_digest = format!("blake3:{}", "c".repeat(64));
    let app = with_budget(
        &app,
        &Budget {
            percent: None,
            accepted: vec![lapsed],
        },
    );
    let next = app.unit_advice(unit).unwrap();
    assert_eq!(
        next.line(),
        "Next: Its Rust changed since you accepted it — Measure this piece's speed, then accept \
         it again or change it"
    );
    assert_eq!(next.action, Some(Action::Act(Act::Measure)));
}

/// The picker: every budget with its words, the current one marked and
/// highlighted; Enter runs `perf budget N`; Enter on the current one and
/// Esc change nothing; its What is this? card.
#[test]
fn the_budget_picker() {
    use crate::app::{Command, Mode};
    let mut app = with_budget(&slower("budget-picker"), &percent(Some(10)));
    app.select(Selection::Speed);
    let items = app.menu_items();
    let set = items
        .iter()
        .find(|i| i.label == "Set the speed budget…")
        .unwrap_or_else(|| panic!("{items:?}"))
        .clone();
    assert_eq!(set.greyed, None);
    assert_eq!(app.choose(&set), Command::None);
    let Mode::Menu(m) = app.mode.clone() else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(m.title.as_deref(), Some("Set the speed budget"));
    let labels: Vec<&str> = m.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "2 %        the Rust may be up to 2 % slower than the C",
            "5 %        the Rust may be up to 5 % slower than the C",
            "10 %       the Rust may be up to 10 % slower than the C  ← now",
            "20 %       the Rust may be up to 20 % slower than the C",
            "50 %       the Rust may be up to 50 % slower than the C",
            "100 %      the Rust may take up to twice the C's time",
            "No budget  every slower piece asks for a decision until you accept it",
            "What is this?",
        ]
    );
    assert_eq!(m.focus, 2, "the current one highlighted");
    // The screen shows it.
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains("Set the speed budget"), "{screen}");
    assert!(
        screen.contains("How much slower than the C may the Rust be?"),
        "{screen}"
    );
    // Enter on 20 %: its command runs.
    let twenty = m.items[3].clone();
    let Command::Spawn(p) = app.choose(&twenty) else {
        panic!("20 % did not run: {:?}", app.notice)
    };
    let target = format!("--target={}", app.config.target.display());
    assert_eq!(
        crate::app::tests::strs(&p.argv),
        [
            crate::app::tests::HARNESS,
            "--json",
            "perf",
            "budget",
            "20",
            &target
        ]
    );
    assert_eq!(p.label, "Set the speed budget to 20 %");
    // No budget: `none`.
    let none = m.items[6].pending.clone().unwrap();
    assert_eq!(crate::app::tests::strs(&none.argv)[4], "none");
    // Enter on the current one changes nothing.
    app.mode = Mode::Menu(m.clone());
    let current = m.items[2].clone();
    app.mode = Mode::Normal;
    assert_eq!(app.choose(&current), Command::None);
    assert!(
        app.notice
            .as_ref()
            .is_some_and(|n| n.text == "The speed budget stays 10 %"),
        "{:?}",
        app.notice
    );
    // Esc changes nothing.
    app.mode = Mode::Menu(m.clone());
    assert_eq!(
        app.on_key(KeyEvent::from(KeyCode::Esc), Instant::now()),
        Command::None
    );
    assert_eq!(app.mode, Mode::Normal);
    // Its card.
    let what = m.items.last().unwrap().clone();
    app.choose(&what);
    let Mode::Explain { title, lines, .. } = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(title, "Set the speed budget");
    assert!(lines[0].contains("how much slower than the C"), "{lines:?}");
    assert!(lines.len() <= 8, "{lines:?}");
}

/// Accept its speed as it is: its dialog's three lines and command;
/// greyed with the way out when the piece has no current measured row;
/// Stop accepting its speed on an accepted piece.
#[test]
fn the_accept_dialog_and_its_greyed_reason() {
    use crate::app::{Act, Mode};
    let mut app = slower("budget-accept");
    app.select(Selection::Unit(U.into()));
    let items = app.menu_items();
    let accept = items
        .iter()
        .find(|i| i.label == "Accept its speed as it is")
        .unwrap_or_else(|| panic!("{items:?}"))
        .clone();
    assert_eq!(accept.greyed, None);
    assert!(!items.iter().any(|i| i.label == "Stop accepting its speed"));
    let p = accept.pending.clone().unwrap();
    let target = format!("--target={}", app.config.target.display());
    assert_eq!(
        crate::app::tests::strs(&p.argv),
        [
            crate::app::tests::HARNESS,
            "--json",
            "perf",
            "accept",
            U,
            &target
        ]
    );
    let (title, body) = app.dialog_words(&p);
    assert_eq!(title, format!("Accept {U}'s speed as it is?"));
    assert_eq!(
        body,
        [
            // What is measured, then what is recorded (fix 2).
            "Today: 6.2 % slower on big-text.",
            "It is asked about again only if it measures clearly worse than 7 %, or its Rust \
             changes.",
            "To undo it: Stop accepting its speed, on its menu.",
        ]
    );
    // On screen: the three lines, then the command.
    app.ask(p.clone());
    assert!(matches!(app.mode, Mode::Dialog(_)));
    let screen = text(&render(&mut app, 120, 40));
    // Each line whole, or its first 60 columns where the box wraps it.
    for line in &body {
        let head: String = line.chars().take(60).collect();
        assert!(screen.contains(&head), "{line}\n{screen}");
    }
    // The command only behind `c`.
    assert!(!screen.contains("perf accept"), "{screen}");
    key(&mut app, 'c');
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains("perf accept u001-katajainen"), "{screen}");
    // Its card (`i`): what accepting is, at length.
    let (_, card) = app.act_explained(&p);
    assert!(
        card[0].starts_with("Accepting a piece's speed says its Rust is fast enough"),
        "{card:?}"
    );
    app.mode = Mode::Normal;
    // No current measured row: greyed, with the way out.
    let mut stale = write_speed_results(&app_of("targets/zopfli", "budget-accept-stale"), true);
    stale.select(Selection::Unit(U.into()));
    let items = stale.menu_items();
    // Not raised while its rows are out of date: not offered at all; the
    // argv says why it would be greyed.
    assert!(
        !items.iter().any(|i| i.label == "Accept its speed as it is"),
        "{items:?}"
    );
    assert_eq!(
        stale
            .act_argv(Act::AcceptSpeed, Some(U), None, None)
            .unwrap_err(),
        "Measure this piece's speed first"
    );
    // Lapsed with its rows out of date: offered, greyed with the way out.
    let entry = app.speed.accept_preview(U).unwrap();
    let mut lapsed = entry.clone();
    lapsed.on = "2026-12-01".into();
    lapsed.crate_digest = format!("blake3:{}", "c".repeat(64));
    let mut stale = with_budget(
        &stale,
        &Budget {
            percent: None,
            accepted: vec![lapsed],
        },
    );
    stale.select(Selection::Unit(U.into()));
    let items = stale.menu_items();
    let it = items
        .iter()
        .find(|i| i.label == "Accept its speed as it is")
        .unwrap_or_else(|| panic!("{items:?}"));
    assert_eq!(
        it.greyed.as_deref(),
        Some("Measure this piece's speed first")
    );
    // An accepted piece: Stop accepting its speed, `--undo`.
    let mut ok = entry;
    ok.on = "2026-12-01".into();
    let mut app = with_budget(
        &app,
        &Budget {
            percent: None,
            accepted: vec![ok],
        },
    );
    app.select(Selection::Unit(U.into()));
    let items = app.menu_items();
    assert!(!items.iter().any(|i| i.label == "Accept its speed as it is"));
    let stop = items
        .iter()
        .find(|i| i.label == "Stop accepting its speed")
        .unwrap_or_else(|| panic!("{items:?}"));
    let p = stop.pending.clone().unwrap();
    assert_eq!(
        crate::app::tests::strs(&p.argv)[2..],
        ["perf", "accept", U, "--undo", &target]
    );
    let (title, body) = app.dialog_words(&p);
    assert_eq!(title, format!("Stop accepting {U}'s speed?"));
    assert!(body.len() <= 3, "{body:?}");
    // No budget: the old sentence.
    assert_eq!(
        body[0],
        "Removes its acceptance: it needs a decision again while it is slower than the C."
    );
    // The piece's View and card say it is accepted.
    let screen = text(&render(&mut app, 200, 60));
    assert!(
        screen.contains(
            "Its speed: accepted as it is on 2026-12-01 (asked again above 7 % on big-text)"
        ),
        "{screen}"
    );
    // With a budget, what will really happen (fix 16 of the newcomer
    // walk).
    let budgeted = with_budget(
        &app,
        &Budget {
            percent: Some(20),
            accepted: b::read_budget(&b::budget_path(&perf_dir(&app)))
                .unwrap()
                .unwrap()
                .accepted,
        },
    );
    let (_, body) = budgeted.dialog_words(&p);
    assert_eq!(
        body[0],
        "Removes its acceptance. It is asked about again only if the program goes over your \
         budget of 20 %."
    );
    assert!(
        !screen.contains("The harness times the Rust in use."),
        "accepted: nothing asks to change it\n{screen}"
    );
    let card = crate::explain::explain(&app, &Selection::Unit(U.into())).card;
    assert!(
        card.iter()
            .any(|l| l.starts_with("Its speed: accepted as it is on 2026-12-01")),
        "{card:?}"
    );
}

/// While another command holds the writer lock, the budget's acts are
/// greyed with the busy words, and nothing opens.
#[test]
fn the_budget_acts_wait_while_busy() {
    use crate::app::Command;
    let mut app = slower("budget-busy");
    let busy = harness_core::ledger::Holder {
        pid: std::process::id(),
        command: "perf run --target=x".into(),
        started: String::new(),
    };
    app.holder = Some(busy.clone());
    app.select(Selection::Speed);
    let items = app.menu_items();
    let set = items
        .iter()
        .find(|i| i.label == "Set the speed budget…")
        .unwrap()
        .clone();
    assert_eq!(
        set.greyed.as_deref(),
        Some("busy: measuring speed — wait for it to finish")
    );
    assert_eq!(app.choose(&set), Command::None);
    assert!(!matches!(app.mode, crate::app::Mode::Menu(_)));
    let picker = app.budget_picker();
    assert!(
        picker.items[..7]
            .iter()
            .filter(|i| !i.label.ends_with(crate::app::budget_acts::NOW_MARK))
            .all(|i| i.greyed.as_deref() == Some("busy: measuring speed — wait for it to finish")),
        "{:?}",
        picker.items
    );
    app.select(Selection::Unit(U.into()));
    let items = app.menu_items();
    let accept = items
        .iter()
        .find(|i| i.label == "Accept its speed as it is")
        .unwrap();
    assert_eq!(
        accept.greyed.as_deref(),
        Some("busy: measuring speed — wait for it to finish")
    );
    // The busy words of the budget's own commands.
    assert_eq!(
        crate::files::Busy::running_words("perf budget 10 --target=x"),
        "setting the speed budget"
    );
    assert_eq!(
        crate::files::Busy::running_words("perf accept u-a --target=x"),
        "recording a piece's accepted speed"
    );
}

/// The Speed row's card says what the budget is, in two plain sentences,
/// and the budget set now.
#[test]
fn the_speed_cards_say_what_the_budget_is() {
    let app = with_budget(&slower("budget-cards"), &percent(Some(10)));
    let card = crate::explain::explain(&app, &Selection::Speed).card;
    assert!(
        card.iter()
            .any(|l| l.starts_with("The speed budget: how much slower than the C the Rust may be")),
        "{card:?}"
    );
    assert!(
        card.iter()
            .any(|l| l.starts_with("A slower piece can also be accepted as it is")),
        "{card:?}"
    );
    assert!(
        card.iter().any(|l| l
            == "Now: 1 of the 1 pieces in Rust measured; budget: up to 10 % slower than the C."),
        "{card:?}"
    );
    assert!(
        card.iter().any(|l| l.starts_with("The workloads file: ")),
        "nothing cut: {card:?}"
    );
    assert!(card.len() <= 8, "{card:?}");
}

/// The chat's brief: Speed measures the Rust in use, so a try is accepted
/// first; the Speed read's budget is what the screen shows.
#[test]
fn the_chat_brief_knows_the_budget() {
    let flat = crate::chat::BRIEF
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for words in [
        "It measures only the Rust a piece uses now, so a new try is accepted first and measured \
         after: never tell the person to measure a try before accepting it.",
        "The Speed read's budget fields (speed.budget) are what the cockpit's screen shows: \
         report the reading in the same words",
        "never a judgement of your own",
    ] {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains(&words), "the brief lacks: {words}");
    }
}

/// `app`'s big-text rows with the Rust's runs scaled so the interval's low
/// end lies just above 10 % (as the first live run's `hc12-big`, shown
/// `slower 11 % (10–11 %)` against a budget of 10 %): the program as it
/// stands's row, and u001's own. The app read again.
fn just_past_ten(app: &App) -> App {
    let perf = perf_dir(app);
    let unit_path = res::unit_path(&perf, U);
    let mut unit = res::read_unit(&unit_path, U).unwrap().unwrap();
    let row = unit
        .rows
        .iter_mut()
        .find(|r| r.workload == "big-text")
        .unwrap();
    let base = row.c.clone().unwrap();
    let scaled = |s: f64| -> Vec<res::Run> {
        base.iter()
            .map(|r| {
                let cycles = (r.cycles.unwrap() as f64 * (1.0 + s)) as u64;
                res::Run {
                    cycles: Some(cycles),
                    p_cycles: Some(cycles),
                    cpu_us: Some(cycles / 3_200),
                    wall_us: Some(cycles / 3_200 + 5_000),
                    ..r.clone()
                }
            })
            .collect()
    };
    let values = |runs: &[res::Run]| -> Vec<Option<f64>> {
        runs.iter().map(|r| r.cycles.map(|v| v as f64)).collect()
    };
    let low = |runs: &[res::Run]| {
        harness_core::perf::stats::hodges_lehmann(&values(&base), &values(runs))
            .unwrap()
            .percent_interval()
            .0
    };
    let other = (0..5_000)
        .map(|i| scaled(0.09 + i as f64 * 0.00001))
        .find(|runs| (10.001..10.04).contains(&low(runs)))
        .expect("a factor with its low end just past 10 %");
    row.other = Some(other.clone());
    res::write_unit(&unit_path, &unit).unwrap();
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    for r in program
        .as_it_stands
        .iter_mut()
        .filter(|r| r.workload == "big-text")
    {
        // The same C runs (the helper writes both alike).
        assert_eq!(values(r.c.as_deref().unwrap()), values(&base));
        r.other = Some(other.clone());
    }
    res::write_program(&path, &program).unwrap();
    crate::app::tests::app_of_path(&app.config.target)
}

/// A row's numbers never seem to contradict the reading after them (the
/// first live run): with a budget of 10 % and a low end of 10.0x, the row
/// shows `10.0x`, never `(10–11 %) · over your budget` — the program as it
/// stands's row, and one piece's row where it stands for the program — at
/// 54 columns and wide. Rows with no reading keep their own words.
#[test]
fn a_rows_interval_agrees_with_the_reading_after_it() {
    for (tag, heading) in [
        (
            "budget-rounding",
            "As it stands (1 of 2 pieces — 1 left out)",
        ),
        ("budget-rounding-one", U),
    ] {
        let app = if heading == U {
            one_piece(tag)
        } else {
            slower(tag)
        };
        let app = just_past_ten(&app);
        let mut app = with_budget(&app, &percent(Some(10)));
        for width in [54, 120] {
            let (lines, _) = speed_lines(&mut app, width);
            let row = row_after(&lines, heading, "big-text");
            assert!(row.ends_with("· over your budget"), "{width}: {row}");
            assert!(!row.contains("(10–"), "{width}: {row}");
            assert!(!row.contains("slower 10 %"), "{width}: {row}");
            if width == 120 {
                assert!(row.contains("slower 11 % (10.0"), "{width}: {row}");
            }
        }
        if heading == U {
            continue;
        }
        // u001's own row here has no reading (the program's row has it):
        // its own words, as before.
        let (lines, _) = speed_lines(&mut app, 120);
        let own = row_after(&lines, U, "big-text");
        assert!(own.contains("slower 11 % (10–11 %)"), "{own}");
        assert!(!own.contains("budget"), "{own}");
    }
}

/// A real project's Speed pane, as text, at 54 columns and wide: read-only,
/// for a person's check (`RUHARNESS_SPEED_TARGET=<project>
/// RUHARNESS_SPEED_TOOL=<tool> cargo test -p harness-tui --lib
/// a_real_projects_speed_pane -- --ignored --nocapture`, with
/// `RUHARNESS_ADOPTED` naming an adoption file that trusts the project).
#[test]
#[ignore = "reads a real project named by RUHARNESS_SPEED_TARGET"]
fn a_real_projects_speed_pane() {
    let target = std::path::PathBuf::from(std::env::var("RUHARNESS_SPEED_TARGET").unwrap());
    let tool = std::env::var("RUHARNESS_SPEED_TOOL").ok();
    let read = crate::load::read_tool(&target, tool.as_deref()).unwrap();
    let mut app = App::new(
        crate::app::Config {
            target,
            tool,
            harness: None,
            allow_unsandboxed: false,
            layout: crate::app::LayoutMode::Auto,
            providers: Vec::new(),
        },
        read,
    );
    for width in [54, 120] {
        let (lines, _) = speed_lines(&mut app, width);
        println!("---- the Speed pane, {width} columns ----");
        for l in lines.iter().filter(|l| !l.trim().is_empty()) {
            println!("{l}");
        }
    }
    println!("---- the tool row's Next ----");
    println!("{:?}", app.next_step().map(|a| a.line()));
    let ids: Vec<String> = app
        .speed
        .assessment
        .iter()
        .flat_map(|a| &a.units)
        .map(|u| u.unit.clone())
        .collect();
    for id in ids {
        let at = app.snapshot.units.iter().position(|x| x.unit.id == id);
        println!("---- {id}'s Next ----");
        println!(
            "{:?}",
            at.and_then(|i| app.unit_advice(i)).map(|a| a.line())
        );
    }
}
