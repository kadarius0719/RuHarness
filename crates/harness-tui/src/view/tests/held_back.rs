//! What holds the write of the finished program back
//! ([`harness_core::status::holds_the_write_back`]), as the cockpit reads and
//! says it: a check on real inputs that compared nothing, and a finding of the
//! project's own tests. Both records are written here, no check is run.

use super::inputs::with_report;
use harness_core::inputs_check::{self as ic, Report};
use harness_core::ledger::Ledger;
use harness_core::own_tests as ot;
use harness_core::status::HeldBack;

/// The finding, as `harness export` says it.
pub(crate) const FOUND: &str = "1 suite of the project's own tests passed with the C and did not \
                                pass with the Rust";

/// Every run skipped: nothing was compared.
pub(crate) fn all_skipped(r: &mut Report) {
    r.counts.identical = 0;
    r.counts.identical_both_error = 0;
    r.counts.skipped.insert("c-timed-out".into(), r.counts.runs);
}

/// A record of one suite, `cli`, that came to `outcome` with the pieces of
/// `root` as they are now, and the file that names it when `in_file`.
pub(crate) fn write_own_tests(root: &std::path::Path, outcome: &str, in_file: bool) {
    let ctx = harness_core::config::TargetContext::open(root, None).unwrap();
    let ledger = Ledger::of(&ctx);
    let accepted: Vec<_> = ic::pieces_now(&ctx)
        .into_iter()
        .map(|(unit, rust)| serde_json::json!({"unit": unit, "rust": rust, "in_use": "rust"}))
        .collect();
    let report = serde_json::json!({
        "schema": ot::SCHEMA_NAME, "schema_version": ot::SCHEMA_VERSION, "tool": null,
        "suites": [{
            "suite": {"name": "cli", "first": [], "run": "sh t.sh {program}",
                      "program": null, "env": {}, "minutes": 30},
            "ran_at": harness_core::ledger::now_utc(), "outcome": outcome,
            "program": "p", "pieces": accepted.len(), "accepted": accepted, "runs": []
        }]
    });
    let path = ot::report_path(&ledger);
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(&path, report.to_string()).unwrap();
    if in_file {
        std::fs::write(
            dir.join(ot::SUITES_FILE),
            "schema_version = 1\n\n[[suite]]\nname = \"cli\"\nrun = \"sh t.sh {program}\"\n",
        )
        .unwrap();
    }
}

/// A read of the project knows what holds the write back: from the record of the
/// project's own tests as it is on disk, and from a report on real inputs only
/// where it tells how the program does here and now.
#[test]
fn a_read_knows_what_holds_the_write_back() {
    let base = super::inputs::start_in_rust("held-read");
    let root = base.config.target.clone();
    let app = with_report(&base, |_| {});
    assert_eq!(app.snapshot.held_back(), []);
    assert!(!app.snapshot.own_tests.can_run);
    let nothing = HeldBack::NothingCompared("no run could be compared");
    let app = with_report(&base, all_skipped);
    assert_eq!(app.snapshot.held_back(), std::slice::from_ref(&nothing));
    // Out of date, it tells nothing of the program as it is.
    let app = with_report(&base, |r| {
        all_skipped(r);
        r.pieces[0].rust = "blake3:older".into();
    });
    assert_eq!(app.snapshot.held_back(), []);

    write_own_tests(&root, "passes", true);
    let app = with_report(&base, |_| {});
    assert_eq!(app.snapshot.held_back(), []);
    assert!(app.snapshot.own_tests.can_run);
    write_own_tests(&root, "rust-does-not-pass", true);
    let app = with_report(&base, all_skipped);
    assert_eq!(
        app.snapshot.held_back(),
        [nothing, HeldBack::OwnTests(FOUND.into())]
    );
    // With no report on real inputs at all.
    let report = ic::report_path(&Ledger::new(&root));
    std::fs::rename(&report, report.with_extension("aside")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(app.snapshot.held_back(), [HeldBack::OwnTests(FOUND.into())]);
}

/// The write dialog in every state of the check on real inputs, with the
/// project's own tests clean and with a finding: one line more where a state has
/// something to say, in the words of the Inputs row; none where a report of the
/// program as it is agrees. Drawn at 80 columns, its buttons whole.
#[test]
fn the_write_dialog_says_what_the_checks_say() {
    use crate::app::rust_program_acts::{BUILT_FIRST, REPLACED};
    use crate::inputs::Row;
    let root = crate::testutil::scratch_target("targets/zopfli", "held-dialog");
    super::rust_program::accept_start(&root);
    let base = crate::app::tests::app_of_path(&root);
    let old = |r: &mut Report| r.pieces[0].rust = "blake3:older".into();
    type Change<'a> = &'a dyn Fn(&mut Report);
    let states: [(Row, Option<Change>, &str); 13] = [
        (Row::NotRun, None, "Real inputs: not checked yet."),
        (Row::Agree, Some(&|_| {}), ""),
        (
            Row::MoreWays,
            Some(&|r| {
                r.shapes.truncate(1);
            }),
            "",
        ),
        (
            Row::Perhaps,
            Some(&|r| {
                r.pieces
                    .iter_mut()
                    .find(|p| p.unit == super::make_faster::U)
                    .unwrap()
                    .in_use = "c".into();
            }),
            "Real inputs: 831 runs agree, perhaps without the Rust of u001-katajainen.",
        ),
        (
            Row::NoneCompared,
            Some(&all_skipped),
            "Real inputs: no run could be compared; the Inputs row says why.",
        ),
        (
            Row::NoRun,
            Some(&|r| r.counts = Default::default()),
            "Real inputs: no run was made.",
        ),
        (
            Row::Differ,
            Some(&super::inputs::differ),
            "Real inputs: 3 of 831 runs differ.",
        ),
        (
            Row::NoLink,
            Some(&|r| {
                r.counts = Default::default();
                r.mixed_link = Some("ld: no".into());
            }),
            "Real inputs: the program with your Rust pieces does not link.",
        ),
        (
            Row::RunAgain,
            Some(&old),
            "is from before the Rust of 1 piece changed.",
        ),
        (
            Row::Differed,
            Some(&|r| {
                super::inputs::differ(r);
                old(r);
            }),
            "since then the Rust of 1 piece changed.",
        ),
        (
            Row::Elsewhere,
            Some(&|r| r.ran_at = "2020-01-01T00:00:00Z".into()),
            "a report not known to have been made on this computer: check the real inputs here.",
        ),
        (
            Row::Unreadable,
            Some(&|r| r.schema_version = 9_999),
            "Real inputs: its record could not be read",
        ),
        (
            Row::NotYet(crate::inputs::NotYet::WholeProgramOff),
            None,
            "Real inputs: not set up yet: the whole-program check is off.",
        ),
    ];
    let report = ic::report_path(&Ledger::new(&root));
    for outcome in ["passes", "rust-does-not-pass"] {
        write_own_tests(&root, outcome, true);
        for (row, change, words) in &states {
            let what = format!("{row:?}, own tests: {outcome}");
            let mut app = match change {
                Some(change) => with_report(&base, change),
                None => {
                    if report.exists() {
                        std::fs::rename(&report, report.with_extension("aside")).unwrap();
                    }
                    crate::app::tests::app_of_path(&root)
                }
            };
            if matches!(row, Row::NotYet(_)) {
                app.snapshot.inputs.whole_program_on = false;
            }
            super::rust_program::all_in_rust(&mut app);
            app.home = root.parent().map(std::path::Path::to_path_buf);
            assert_eq!(app.snapshot.inputs.row(), *row, "{what}");
            let p = app
                .act_argv(crate::app::Act::WriteProgram, None, None, None)
                .unwrap();
            let (_, lines) = app.dialog_words(&p);
            let found = outcome == "rust-does-not-pass";
            let said = app.write_checks_words().join(" ");
            assert_eq!(
                said.is_empty(),
                words.is_empty() && !found,
                "{what}: {said}"
            );
            assert!(said.contains(words), "{what}: {said}");
            assert_eq!(
                said.ends_with(&format!("{FOUND}.")),
                found,
                "{what}: {said}"
            );
            assert!(!said.contains(".."), "{what}: {said}");
            let mut want = vec![lines[0].clone()];
            want.extend((!said.is_empty()).then(|| said.clone()));
            want.push(BUILT_FIRST.into());
            assert_eq!(lines, want, "{what}");
            app.ask(p);
            let screen = super::text(&super::render(&mut app, 80, 24));
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("===== the write dialog: {what} =====\n{screen}");
            }
            let all = super::rust_program::words(&screen);
            assert!(all.contains(&said), "{what}: {screen}");
            assert!(screen.contains("[ Write it  y ]"), "{what}: {screen}");
            // "Its record could not be read" is the Inputs row's own.
            let never = super::rust_program::NEVER.iter();
            for w in never.filter(|_| *row != Row::Unreadable) {
                assert!(!screen.contains(w), "{what}: {w}: {screen}");
            }
        }
    }

    // Over an earlier write, and with the sandbox's line: nothing is lost of the
    // three lines there are.
    let mut app = with_report(&base, all_skipped);
    super::rust_program::all_in_rust(&mut app);
    super::rust_program::write_marker(&super::rust_program::beside(&root), "p");
    let mut p = app
        .act_argv(crate::app::Act::WriteProgram, None, None, None)
        .unwrap();
    let said = format!("Real inputs: no run could be compared; the Inputs row says why. {FOUND}.");
    let (_, lines) = app.dialog_words(&p);
    assert_eq!(
        lines[1..],
        [said.clone(), format!("{BUILT_FIRST} {REPLACED}")]
    );
    p.argv.push("--allow-unsandboxed".into());
    let (_, lines) = app.dialog_words(&p);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[1], format!("{said} {BUILT_FIRST} {REPLACED}"));
    assert!(app.write_card_lines(&p).ends_with(&[
        "Real inputs: no run could be compared; the Inputs row says why.".to_string(),
        format!("{FOUND}.")
    ]));
}

/// Each way the write of a finished program is held back, on the tool row, on
/// Space and on the start screen's end. Before the write the step is the write,
/// though something holds it back, and its dialog opens; never the check again, which
/// stays on the Inputs row. Once the program is written the line is an end, and
/// says it beside "Done", as the end screen does, with no tick and no good
/// colour of its own.
#[test]
fn the_tool_row_leads_past_what_holds_the_write_back() {
    use crate::app::{Act, Mode, Purpose};
    use crate::inputs::Row as Inputs;
    use crate::menu::Action;
    use crate::start::{Mood, Row, State, StationState};
    use crate::tree::Selection;
    use std::time::Instant;
    const NONE: &str = "no real-input run could be compared";
    type Change = fn(&mut Report);
    let no_run: Change = |r| r.counts = Default::default();
    let cases: [(&str, Change, bool, String); 4] = [
        ("none", all_skipped, false, NONE.into()),
        ("no-run", no_run, false, "no real-input run was made".into()),
        ("own", |_| {}, true, FOUND.into()),
        ("both", all_skipped, true, format!("{NONE}; {FOUND}")),
    ];
    for (name, change, own, why) in cases {
        let app_of = |app: &crate::app::App| {
            let mut app = with_report(app, change);
            super::rust_program::all_in_rust(&mut app);
            app.home = app.config.target.parent().map(std::path::Path::to_path_buf);
            app
        };
        // Not written yet, and written before a piece's Rust changed.
        let root = crate::testutil::scratch_target("targets/zopfli", &format!("held-row-{name}"));
        super::rust_program::accept_start(&root);
        if own {
            write_own_tests(&root, "rust-does-not-pass", true);
        }
        let base = crate::app::tests::app_of_path(&root);
        let folder = super::rust_program::beside(&root);
        for how in ["to a folder", "again"] {
            if how == "again" {
                super::rust_program::write_marker(&folder, "zopfli_bin");
                super::rust_program::write_record(&root, &folder, "zopfli_bin", true, 0);
            }
            let mut app = app_of(&base);
            app.select(Selection::Project);
            let next = app.next_step().unwrap();
            assert_eq!(
                next.text,
                format!("Write the Rust program {how}, though {why}")
            );
            assert_eq!(next.action, Some(Action::Act(Act::WriteProgram)), "{name}");
            // Its menu puts the write first, and gives no finding as the reason.
            app.open_menu();
            let Mode::Menu(menu) = &app.mode else {
                panic!("{name}: {:?}", app.mode)
            };
            assert_eq!(menu.items[0].action, Action::Act(Act::WriteProgram));
            let screen = super::text(&super::render(&mut app, 80, 30));
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("===== the tool row's menu: {name}, {how} =====\n{screen}");
            }
            let line = screen.lines().find(|l| l.contains("recommended:"));
            let line = line.unwrap_or_else(|| panic!("{name}: {screen}"));
            assert!(
                line.contains(
                    "↳ recommended: left to do; its dialog says first what the checks found"
                ),
                "{name}: {line}"
            );
            app.mode = Mode::Normal;
            super::key(&mut app, ' ');
            let Mode::Dialog(d) = &app.mode else {
                panic!("{name}: {:?}", app.mode)
            };
            assert!(
                matches!(&d.purpose, Purpose::Act(p) if p.act == Act::WriteProgram),
                "{name}: {:?}",
                d.purpose
            );
            // The start screen on it: the write is where the program stands, or,
            // written before, its end.
            app.mode = Mode::Normal;
            let mut app = super::start_screen::up(app);
            let model = app.start_model(Instant::now());
            let drawn = format!("the write, held back: {name}, {how}");
            let screen = super::start_screen::screen(&mut app, &drawn);
            // The end's one line of what is next keeps the step where the rest is
            // cut; what speaks against it has a row above.
            let shown = match how {
                "again" => "Next: Write the Rust program again, though",
                _ => next.text.as_str(),
            };
            assert!(
                super::rust_program::words(&screen).contains(shown),
                "{name}: {screen}"
            );
            assert_ne!(model.stations[3].state, StationState::Here, "{name}");
            if how == "to a folder" {
                assert_eq!(model.stations[4].state, StationState::Here, "{name}");
            }
            super::key(&mut app, ' ');
            assert!(
                matches!(app.mode, Mode::Dialog(_)),
                "{name}: {:?}",
                app.mode
            );
        }
        // Checking again is the Inputs row's own step.
        let app = app_of(&base);
        if app.snapshot.inputs.row() != Inputs::Agree {
            let next = app.advice(&Selection::Inputs).unwrap();
            assert_eq!(next.action, Some(Action::Act(Act::CheckInputs)), "{name}");
        }

        // Written by hand.
        super::rust_program::write_record(&root, &folder, "zopfli_bin", false, 0);
        let mut app = app_of(&base);
        app.select(Selection::Project);
        let next = app.next_step().unwrap();
        let shown = app.shown_path(&folder, usize::MAX);
        let end = format!("Done, but {why} — your program is in Rust, in {shown}");
        assert_eq!(next.text, end);
        assert!(next.is_done() && !next.has_step(), "{next:?}");
        assert_eq!(app.tool_done(), end);
        let mut app = super::start_screen::up(app);
        let s = super::start_screen::screen(&mut app, &format!("the end, held back: {name}"));
        let model = app.start_model(Instant::now());
        assert_eq!(model.action, None, "{name}");
        assert_eq!(model.mood, Mood::Still, "{name}");
        for held in app.snapshot.held_back() {
            let (label, words) = match held {
                HeldBack::NothingCompared(words) => ("Real inputs", words.to_string()),
                HeldBack::OwnTests(words) => ("Own tests", words),
            };
            let row = Row::Fact {
                label: label.into(),
                value: words,
                state: State::Attention,
            };
            assert!(model.rows.contains(&row), "{name}: {:?}", model.rows);
            assert!(s.contains(label), "{name}: {s}");
        }
        super::key(&mut app, ' ');
        let note = app.start.note.clone().unwrap();
        assert!(note.contains(&why) && !note.contains("Nothing"), "{note}");
    }
}

/// A program of which a piece stays C is never written: its last line says what
/// the checks came to all the same, and Space no longer goes round between the
/// tool row and the check.
#[test]
fn a_tool_with_a_piece_in_c_ends_with_what_the_checks_came_to() {
    let base = super::space::finished_without_report("held-stays");
    write_own_tests(&base.config.target, "rust-does-not-pass", true);
    let mut app = with_report(&base, all_skipped);
    super::space::only_u001(&mut app);
    let next = app.next_step().unwrap();
    let words = format!("; no real-input run could be compared; {FOUND}");
    assert!(next.is_done() && !next.has_step(), "{next:?}");
    assert!(next.text.ends_with(&words), "{next:?}");
    assert!(app.tool_done().ends_with(&words), "{}", app.tool_done());
}
