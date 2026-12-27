//! The whole program on many real inputs in the cockpit (docs/topics/
//! judge.md "Many real inputs"): the Inputs row in each state, its card,
//! the act's dialog and command, the status line while it runs and as it
//! ends, and the tool row's Next step — every screen at 80 columns.

use super::*;
use crate::menu::Action;
use crate::spawn::ChildMsg;
use harness_core::inputs_check::{self as ic, Counts, Difference, Named, Part, Report};
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

/// The zopfli copy (its whole-program check on, one piece in Rust).
fn zopfli(tag: &str) -> App {
    app_of("targets/zopfli", tag)
}

/// The zopfli features at `target` made to run the program one way only:
/// every scenario that runs it on a file does so with `-c`, as the
/// whole-program check does (a report run that way is then up to date
/// with them).
pub(crate) fn one_way_features(target: &std::path::Path) {
    let ledger = harness_core::ledger::Ledger::new(target);
    let path = harness_core::features::features_path(&ledger);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out = String::new();
    for l in text.lines() {
        if l.starts_with("args = [") && l.contains("{input}") {
            out.push_str("args = [\"-c\", \"{input}\"]");
        } else {
            out.push_str(l);
        }
        out.push('\n');
    }
    std::fs::write(&path, out).unwrap();
}

/// zopfli with features that run the program one way only.
fn zopfli_one_way(tag: &str) -> App {
    let app = zopfli(tag);
    one_way_features(&app.config.target);
    app
}

/// A report of the check over `app`'s pieces in Rust now: 831 runs, every
/// one the same, run each way the features on disk describe, made here just
/// now; `f` changes it before it is written. The app re-read.
pub(crate) fn with_report(app: &App, f: impl FnOnce(&mut Report)) -> App {
    let ctx = harness_core::config::TargetContext::open(&app.config.target, None).unwrap();
    let features = harness_core::features::FeatureSnapshot::load(&ctx);
    let scenarios = match &features {
        harness_core::features::FeatureSnapshot::Valid { features, .. } => {
            features.scenarios.as_slice()
        }
        _ => &[],
    };
    let mut r = Report {
        schema: ic::SCHEMA_NAME.into(),
        schema_version: ic::SCHEMA_VERSION,
        // Since the copy was adopted: made on this computer.
        ran_at: harness_core::ledger::now_utc(),
        programs: ic::Programs {
            c: "blake3:c".into(),
            mixed: Some("blake3:m".into()),
        },
        pieces: ic::pieces_now(&ctx)
            .into_iter()
            .map(|(unit, rust)| ic::Piece {
                unit,
                rust,
                in_use: "rust".into(),
            })
            .collect(),
        mixed_link: None,
        run_timeout_secs: ic::RUN_TIMEOUT_SECS,
        // The ways a check run now would run: `-c`, then each way the
        // person's features describe (one way without features).
        shapes: ic::shapes(&["-c".into()], scenarios).0,
        shapes_left_out: 0,
        counts: Counts {
            inputs_found: 831,
            inputs_run: 831,
            runs: 831,
            identical: 831,
            identical_both_error: 12,
            ..Counts::default()
        },
        differences: Vec::new(),
        named: None,
        no_library: Vec::new(),
        plan_pieces: None,
        stay_c: 0,
    };
    f(&mut r);
    let path = ic::report_path(&harness_core::ledger::Ledger::new(&app.config.target));
    std::fs::write(&path, r.to_bytes().unwrap()).unwrap();
    crate::app::tests::app_of_path(&app.config.target)
}

/// The day of `app`'s report, as the screens say it.
pub(super) fn day(app: &App) -> String {
    match &app.snapshot.inputs.today {
        ic::Today::Read(read) => format!("{} UTC", &read.report.ran_at[..10]),
        other => panic!("{other:?}"),
    }
}

/// The piece of zopfli that holds `main`.
pub(super) const START: &str = "u-zopfli_bin";

/// zopfli with that piece accepted.
pub(super) fn start_in_rust(tag: &str) -> App {
    let app = zopfli(tag);
    let root = app.config.target.clone();
    let ledger = harness_core::ledger::Ledger::new(&root);
    let plan = ledger.plan_path();
    harness_core::plan::set_oracle_table_if_absent(
        &plan,
        START,
        &harness_core::program::oracle_entries(START, &["src/zopfli/zopfli_bin.c".to_string()]),
    )
    .unwrap();
    harness_core::plan::set_status(&plan, START, harness_core::plan::UnitStatus::Verified).unwrap();
    let dir = ledger
        .unit_dir(START)
        .join(harness_core::program::crate_name(START));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/logic.rs"), "// the program's start\n").unwrap();
    crate::app::tests::app_of_path(&root)
}

/// A report of an older version of the tool that named the start, while
/// another piece had no library of its own: the name may be the wrong one.
/// The cockpit does not repeat it, says why, and offers the check again, no
/// piece; and so once that report is out of date.
#[test]
fn a_name_that_may_be_wrong_in_an_older_report_is_not_repeated() {
    let base = start_in_rust("in-old-name");
    let names_the_start = |r: &mut Report| {
        differ(r);
        r.named.as_mut().unwrap().goes_away_with = vec![START.into()];
    };
    let other_is_c = |r: &mut Report| {
        let other = r.pieces.iter_mut().find(|p| p.unit != START).unwrap();
        other.in_use = "c".into();
    };
    let doubt = "An older version of the tool made this check, and the piece it named as behind \
                 the first difference may be the wrong one. Run the check again.";

    let mut app = with_report(&base, |r| {
        names_the_start(r);
        other_is_c(r);
    });
    let all = joined(&card(&mut app));
    assert!(all.contains("3 of 831 runs differ ("), "{all}");
    assert!(all.contains(doubt), "{all}");
    assert!(!all.contains("goes away"), "{all}");
    assert!(!all.contains(START), "{all}");
    assert!(
        all.contains("Next: Check the whole program on real inputs again"),
        "{all}"
    );
    assert!(!all.contains("since then"), "{all}");
    let next = app.advice(&Selection::Inputs).unwrap();
    assert_eq!(next.action, Some(Action::Act(crate::app::Act::CheckInputs)));
    app.select(Selection::Inputs);
    assert!(!app
        .menu_items()
        .iter()
        .any(|i| matches!(i.action, Action::OpenUnit(_))));

    // Out of date too: what it said is told without the name.
    let mut app = with_report(&base, |r| {
        names_the_start(r);
        other_is_c(r);
        r.pieces[0].rust = "blake3:older".into();
    });
    let all = joined(&card(&mut app));
    assert!(all.contains("3 of 831 runs differed ("), "{all}");
    assert!(
        all.contains("; since then the Rust of 1 piece changed."),
        "{all}"
    );
    assert!(!all.contains("goes away"), "{all}");

    // Every other piece Rust: the start is named as ever.
    let mut app = with_report(&base, names_the_start);
    let all = joined(&card(&mut app));
    assert!(
        all.contains("The first one goes away when u-zopfli_bin is C again."),
        "{all}"
    );
    assert!(!all.contains("older version"), "{all}");
    let next = app.advice(&Selection::Inputs).unwrap();
    assert_eq!(next.action, Some(Action::OpenUnit(START.into())));
}

/// The program finished (the piece holding `main` accepted): the command's
/// report lists that piece too — the program as it stands is then the one
/// cargo builds — and the row reads such a report as up to date. Seen on
/// a real project (2026-12-14): the row said "run again" for ever, because
/// the cockpit listed the pieces a mixed build links, which leaves the
/// program's start out.
#[test]
fn a_finished_programs_report_is_up_to_date() {
    let start = START;
    let app = start_in_rust("inputs-finished");
    let root = app.config.target.clone();
    let ledger = harness_core::ledger::Ledger::new(&root);
    let mut app = with_report(&app, |_| {});
    let ctx = harness_core::config::TargetContext::open(&root, None).unwrap();
    let features = harness_core::features::FeatureSnapshot::load(&ctx);
    let read = crate::inputs::read(&ctx, &ledger, &features);
    let report = read.fresh().expect("the report is up to date");
    assert!(
        report.pieces.iter().any(|p| p.unit == start),
        "the report lists the program's start"
    );
    // Run every way its features describe: every run agreed.
    assert_eq!(read.word(), "all agree");
    let (line, _) = row(&mut app, "— all agree");
    assert!(line.contains("Inputs — all agree"), "{line}");
}

/// Three runs of 831 could not be compared: they are never counted as
/// agreeing, on the row, on its line, on the card or in the finished words.
#[test]
fn runs_that_could_not_be_compared_are_not_said_to_agree() {
    let base = super::space::finished("inputs-skipped");
    let mut app = with_report(&base, |r| {
        r.counts.identical = 828;
        r.counts.skipped.insert("c-timed-out".into(), 3);
    });
    let read = app.snapshot.inputs.clone();
    assert!(read.fresh().is_some());
    assert_eq!(read.word(), "agree");
    let (line, _) = row(&mut app, "Inputs — agree");
    assert!(!line.contains("all"), "{line}");
    assert_eq!(read.state_words(), "828 of 831 runs agree");
    assert_eq!(
        app.inputs_done_words().as_deref(),
        Some("828 of 831 real-input runs agree with the C")
    );
}

/// When no run could be compared the card blames the C program only where
/// that is why each was skipped; the line after it gives the reasons.
#[test]
fn no_run_compared_blames_the_c_program_only_for_its_own_skips() {
    let base = super::space::finished("inputs-none-compared");
    let words = |skips: &[(&str, u64)]| {
        let mut app = with_report(&base, |r| {
            r.counts.identical = 0;
            r.counts.identical_both_error = 0;
            r.counts.skipped = skips.iter().map(|(why, n)| (why.to_string(), *n)).collect();
        });
        assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::NoneCompared);
        app.select(Selection::Inputs);
        app.focus = Focus::View;
        let head = format!(
            "No run could be compared ({}); the pieces' Rust is the same since. ",
            day(&app)
        );
        let all = joined(&card(&mut app));
        let (_, after) = all.split_once(&head).unwrap_or_else(|| panic!("{all}"));
        after.to_string()
    };
    let blamed = "The C program gave no steady answer on any of them. 831 skipped: ";
    let all = words(&[("c-crashed", 800), ("c-timed-out", 31)]);
    assert!(all.starts_with(blamed), "{all}");
    for (skips, reasons) in [
        (
            &[("input-unreadable", 831)][..],
            "831 skipped: the input could not be read.",
        ),
        (
            &[("c-crashed", 800), ("file-unusable", 31)],
            "31 a file to stand beside the input could not be used.",
        ),
    ] {
        let all = words(skips);
        assert!(all.starts_with("831 skipped: "), "{all}");
        assert!(all.contains(reasons), "{all}");
        assert!(!all.contains("steady"), "{all}");
    }
}

/// Three runs of 831 differ, the first gone when u001-katajainen is C.
pub(super) fn differ(r: &mut Report) {
    r.counts.identical = 828;
    r.counts.different = 3;
    for (i, input) in ["samples/a.txt", "samples/b.txt", "test/big.txt"]
        .iter()
        .enumerate()
    {
        r.differences.push(Difference {
            shape: 0,
            args: r.shapes[0].args.clone(),
            input: (*input).into(),
            parts: vec![Part {
                what: "stdout".into(),
                offset: Some(1204 + i as u64),
                c: "\\x1f\\x8b".into(),
                rust: "\\x1f\\x8c".into(),
            }],
        });
    }
    r.named = Some(Named {
        tried: vec![],
        goes_away_with: vec![super::make_faster::U.into()],
        not_tried: 0,
    });
}

/// The tree's Inputs row at 80 columns, and the colour of its state words.
pub(super) fn row(app: &mut App, words: &str) -> (String, Option<Color>) {
    app.select(Selection::Project);
    let buffer = render(app, 80, 40);
    let screen = text(&buffer);
    let line = screen
        .lines()
        // A word too long for the pane at 80 columns stands whole, without its
        // dash (`Inputs… check here`).
        .find(|l| l.contains("Inputs —") || l.contains("Inputs…"))
        .unwrap_or_else(|| panic!("no Inputs row:\n{screen}"))
        .to_string();
    let fg = (0..buffer.area.height).find_map(|y| {
        runs(&buffer, y)
            .into_iter()
            .find(|r| r.text.contains(words))
            .map(|r| r.fg)
    });
    (line, fg)
}

/// The View pane at 80 columns with the Inputs row selected: its lines.
pub(super) fn card(app: &mut App) -> Vec<String> {
    app.select(Selection::Inputs);
    app.focus = Focus::View;
    let screen = text(&render(app, 80, 40));
    screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim_end().to_string())
        .collect()
}

/// Joined, single-spaced.
pub(super) fn joined(lines: &[String]) -> String {
    lines
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The style's foreground.
pub(super) fn fg(style: ratatui::style::Style) -> Option<Color> {
    Some(style.fg.unwrap_or(Color::Reset))
}

/// The row in five of its states at 80 columns (the rest: `inputs_said`), each in its colour; never a
/// word of the command's own.
#[test]
fn the_row_says_its_state_in_its_colour() {
    // Not run: the whole-program check on, a piece in Rust, no report.
    let mut app = zopfli("in-row-notrun");
    let (line, colour) = row(&mut app, "— not run");
    assert!(line.contains("Inputs — not run"), "{line}");
    assert_eq!(colour, fg(label_role()));
    // Not yet: the small project has no whole-program check.
    let mut app = crate::app::tests::app("in-row-notyet");
    let (line, _) = row(&mut app, "— not yet");
    assert!(line.contains("Inputs — not yet"), "{line}");
    // Every run agreed, run one way: the good colour.
    let mut app = with_report(&zopfli_one_way("in-row-agree"), |_| {});
    let (line, colour) = row(&mut app, "— one way");
    assert!(line.contains("Inputs — one way"), "{line}");
    assert_eq!(colour, fg(good()));
    // Differ: the failing colour.
    let mut app = with_report(&zopfli("in-row-differ"), differ);
    let (line, colour) = row(&mut app, "— differ");
    assert!(line.contains("Inputs — differ"), "{line}");
    assert_eq!(colour, fg(bad()));
    // Run again: a piece's Rust changed since (another digest recorded).
    let mut app = with_report(&zopfli("in-row-again"), |r| {
        r.pieces[0].rust = "blake3:older".into()
    });
    let (line, colour) = row(&mut app, "— run again");
    assert!(line.contains("Inputs — run again"), "{line}");
    assert_eq!(colour, fg(attention()));
    for w in ["inputs check", "whole_mixed", "verdict"] {
        assert!(!line.contains(w), "{line}");
    }
}

/// The card in each state, at 80 columns: its words, its Next line, its
/// way out; nothing wider than the pane.
#[test]
fn the_card_in_each_state() {
    // Not run.
    let mut app = zopfli("in-card-notrun");
    let lines = card(&mut app);
    let all = joined(&lines);
    assert!(
        all.contains("Next: Check the whole program on real inputs — press Space"),
        "{all}"
    );
    assert!(all.contains("The whole program, as C and with your Rust pieces in it"));
    assert!(all.contains("Not checked yet."), "{all}");
    assert!(all.contains("Your own inputs go in"), "{all}");
    // No piece in Rust: a project with none.
    let mut app = zopfli("in-card-nopiece");
    app.snapshot.inputs.in_rust = 0;
    let all = joined(&card(&mut app));
    assert!(
        all.contains("Nothing to compare yet: no piece is in Rust."),
        "{all}"
    );
    assert!(!all.contains("Next: Check the whole program"), "{all}");
    // The whole-program check off: the way to turn it on.
    let mut app = crate::app::tests::app("in-card-off");
    let all = joined(&card(&mut app));
    assert!(all.contains("the whole-program check is off"), "{all}");
    assert!(all.contains("[oracle.whole_program] args = [...]"), "{all}");
    assert!(!all.contains("Next: Check the whole program"), "{all}");
    // Every run agreed, run one way.
    let mut app = with_report(&zopfli_one_way("in-card-agree"), |_| {});
    let lines = card(&mut app);
    let all = joined(&lines);
    assert!(
        all.contains(&format!(
            "831 runs: 831 files, 3 of them the judge's own samples, in 1 form, all \
             agree ({}); the pieces' Rust is the same since. But the program was run one way \
             only, with -c.",
            day(&app)
        )),
        "{all}"
    );
    // Every run agreed, run each way the features describe. Nothing to do
    // on it: the tool's step, never "Nothing to do — … — press Space" (the
    // cold walk of 2026-12-15); checking again stays in its menu. (The
    // one-way copy above changed its features, so its tool's step is to
    // map them again.)
    let mut app = with_report(&zopfli("in-card-agree-all"), |_| {});
    let all = joined(&card(&mut app));
    assert!(
        all.contains(&format!(
            "831 runs: 831 files, 3 of them the judge's own samples, in 5 forms, \
             all agree ({}); the pieces' Rust is the same since. 12 of the runs that agree \
             ended with an error on both sides. Ways it was run:",
            day(&app)
        )),
        "{all}"
    );
    assert!(all.contains("Next: Open u-cache, "), "{all}");
    assert!(!all.contains("Nothing to do"), "{all}");
    app.select(Selection::Inputs);
    assert!(
        app.menu_items()
            .iter()
            .any(|i| i.action == Action::Act(crate::app::Act::CheckInputs) && i.greyed.is_none()),
        "check again offered in the menu"
    );
    // Differ: three, the first's piece named, Next opens it.
    let mut app = with_report(&zopfli("in-card-differ"), differ);
    let lines = card(&mut app);
    let all = joined(&lines);
    assert!(
        all.contains(&format!(
            "3 of 831 runs differ (831 files, 3 of them the judge's own samples, in \
             5 forms) ({}); the pieces' Rust is the same since. 1. ",
            day(&app)
        )),
        "{all}"
    );
    assert!(all.contains("samples/a.txt"), "{all}");
    assert!(
        all.contains("The first one goes away when u001-katajainen is C again."),
        "{all}"
    );
    assert!(all.contains("Next: Open u001-katajainen"), "{all}");
    let next = app.advice(&Selection::Inputs).unwrap();
    assert_eq!(
        next.action,
        Some(Action::OpenUnit(super::make_faster::U.into()))
    );
    // Differ, and no piece could be named: why, and what to do; no piece is
    // offered, on the Next line or in the menu.
    let mut app = with_report(&zopfli("in-card-unnamed"), |r| {
        differ(r);
        r.named = None;
        r.no_library = vec![super::make_faster::U.into()];
    });
    let lines = card(&mut app);
    let all = joined(&lines);
    assert!(all.contains("3 of 831 runs differ ("), "{all}");
    assert!(
        all.contains(
            "Which piece is behind the first difference could not be found: u001-katajainen's \
             Rust did not build as a library of its own, so the trial programs that look for it \
             would hold u001-katajainen's C. Verify u001-katajainen, or run the check again."
        ),
        "{all}"
    );
    assert!(!all.contains("goes away"), "{all}");
    assert!(!all.contains("Open u"), "{all}");
    assert_eq!(app.advice(&Selection::Inputs).unwrap().action, None);
    app.select(Selection::Inputs);
    let items = app.menu_items();
    assert!(!items
        .iter()
        .any(|i| matches!(i.action, Action::OpenUnit(_))));
    assert!(items
        .iter()
        .any(|i| i.action == Action::Act(crate::app::Act::CheckInputs) && i.greyed.is_none()));
    // It does not link: the linker's words, bounded.
    let mut app = with_report(&zopfli("in-card-nolink"), |r| {
        r.counts = Counts::default();
        r.mixed_link = Some(
            (0..20)
                .map(|i| format!("Undefined symbols: _missing_{i}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    });
    let all = joined(&card(&mut app));
    assert!(
        all.contains(&format!(
            "The program did not link ({}); the pieces' Rust is the same since. \
             What the linker said:",
            day(&app)
        )),
        "{all}"
    );
    assert!(
        all.contains("_missing_0") && !all.contains("_missing_19"),
        "{all}"
    );
    // Out of date.
    let mut app = with_report(&zopfli("in-card-again"), |r| {
        r.pieces[0].rust = "blake3:older".into()
    });
    let all = joined(&card(&mut app));
    assert!(
        all.contains(&format!(
            "Its last result ({}) is from before the Rust of 1 piece changed. Check \
             the real inputs again.",
            day(&app)
        )),
        "{all}"
    );
    // What an older program came to is not said.
    assert!(!all.contains("agree"), "{all}");
    assert!(
        all.contains("Next: Check the whole program on real inputs again"),
        "{all}"
    );
    for w in [
        "inputs check",
        "whole_mixed",
        "verdict",
        "inputs-check.json",
    ] {
        assert!(!all.contains(w), "{w}: {all}");
    }
}

/// Space on the row opens the act's dialog: its title, its three lines,
/// its command whole (the target, --json).
#[test]
fn the_dialog_and_its_command() {
    let mut app = zopfli("in-dialog");
    app.select(Selection::Inputs);
    app.focus = Focus::View;
    key(&mut app, ' ');
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(&argv[1..4], ["--json", "inputs", "check"], "{argv:?}");
    assert!(argv.iter().any(|a| a.starts_with("--target=")), "{argv:?}");
    let screen = text(&render(&mut app, 80, 30));
    assert!(
        screen.contains("Check the whole program on real inputs?"),
        "{screen}"
    );
    let all = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        all.contains("Builds the program twice: all C, and with your 1 Rust piece in it."),
        "{screen}"
    );
    assert!(
        all.contains("and compares everything they print and write."),
        "{screen}"
    );
    assert!(all.contains("changes no piece."), "{screen}");
    // As it is before it is drawn: the box breaks this one's lines.
    let lines = app.inputs_dialog_lines().join(" ");
    assert!(
        lines.contains(
            "real-inputs.json, a list of the C's functions seen to run in the runs it watched; \
             changes no piece."
        ),
        "{lines}"
    );
    // Greyed with the way out where it cannot run.
    let mut off = crate::app::tests::app("in-dialog-off");
    off.select(Selection::Inputs);
    let item = off
        .menu_items()
        .into_iter()
        .find(|i| i.action == Action::Act(Act::CheckInputs))
        .unwrap();
    assert!(
        item.greyed
            .as_deref()
            .unwrap_or_default()
            .contains("how to turn it on"),
        "{item:?}"
    );
}

/// While it runs: the progress in runs; its endings — every run the same,
/// or some differing (a result in the failing colour, never a failed
/// command); the project read again after.
#[test]
fn the_status_line_while_it_runs_and_as_it_ends() {
    for (exit, counts, ending) in [
        (
            0,
            r#"{"k":"inputs-check","runs":831,"identical":831,"identical_both_error":0,"skipped":0,"different":0,"linked":true,"path":"x"}"#,
            "Last: Check on real inputs — 831 runs agree",
        ),
        (
            10,
            r#"{"k":"inputs-check","runs":831,"identical":828,"identical_both_error":0,"skipped":0,"different":3,"linked":true,"path":"x"}"#,
            "Last: Check on real inputs — 3 of 831 runs differ",
        ),
    ] {
        let mut app = zopfli(&format!("in-status-{exit}"));
        let pending = app.act_argv(Act::CheckInputs, None, None, None).unwrap();
        app.on_spawned(&pending);
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(
            r#"{"k":"message","text":"inputs check: building the C program…"}"#,
        )));
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(
            r#"{"k":"inputs-progress","done":412,"of":831}"#,
        )));
        let screen = text(&render(&mut app, 80, 30));
        let line = screen
            .lines()
            .find(|l| l.contains("Check on real inputs:"))
            .unwrap_or_else(|| panic!("{screen}"));
        assert!(line.contains("412 of 831 runs"), "{line}");
        assert!(!screen.contains("inputs check"), "{screen}");
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(counts)));
        app.on_child_exit(ExitStatus::from_raw(exit << 8));
        let last = app.last.clone().unwrap_or_default();
        assert!(
            format!("Last: {last}").starts_with(ending),
            "{exit}: {last}"
        );
        assert!(!last.contains("failed"), "{last}");
        assert_eq!(app.last_bad, exit == 10);
        let buffer = render(&mut app, 80, 30);
        let colour = (0..buffer.area.height).find_map(|y| {
            runs(&buffer, y)
                .into_iter()
                .find(|r| r.text.contains("Check on real inputs —"))
                .map(|r| r.fg)
        });
        let want = if exit == 10 { bad() } else { status() };
        assert_eq!(colour, Some(want.fg.unwrap_or(Color::Reset)), "{exit}");
        let details = app.run.as_ref().and_then(|r| r.exit.clone()).unwrap();
        assert!(!details.contains("failed"), "{details}");
    }
}

/// The tool row's Next step: below every piece's work, the check when it
/// has not run (or must run again); the differences when it found some;
/// the finished words say the runs agreed.
#[test]
fn the_tool_rows_next_step_in_three_states() {
    // Not run: the check, Space opens its dialog.
    let mut app = super::space::finished_without_report("in-tool-notrun");
    let next = app.next_step().unwrap();
    assert_eq!(next.text, crate::inputs::CHECK_NEXT);
    assert_eq!(next.action, Some(Action::Act(Act::CheckInputs)));
    app.select(Selection::Project);
    key(&mut app, ' ');
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    // Differ: the row that shows them; Space stops there.
    let base = super::space::finished_without_report("in-tool-differ");
    let mut app = with_report(&base, differ);
    super::space::only_u001(&mut app);
    let next = app.next_step().unwrap();
    assert_eq!(next.text, "3 runs differ on real inputs — open them");
    app.select(Selection::Project);
    key(&mut app, ' ');
    assert_eq!(app.selection, Selection::Inputs);
    assert!(!matches!(app.mode, Mode::Dialog(_) | Mode::Menu(_)));
    // Agree: done, and says so.
    let mut app = super::space::finished("in-tool-agree");
    let next = app.next_step().unwrap();
    assert!(next.is_done(), "{next:?}");
    assert!(
        next.text
            .ends_with("; 831 real-input runs agree with the C"),
        "{next:?}"
    );
    app.select(Selection::Project);
    // The words wrap at 80 columns: read without the pane's border.
    let all = joined(&card_of_project(&mut app)).replace(" │", "");
    assert!(
        all.contains("831 real-input runs agree with the C"),
        "{all}"
    );
}

/// The card never calls the program the Rust program: it says how much of the
/// program that was compared was Rust, in the status's words, whatever it has
/// to say of the runs; and of a report that is out of date it says none of it.
#[test]
fn the_card_says_how_much_of_the_program_was_rust() {
    let with_one_in_c = |r: &mut Report| {
        r.plan_pieces = Some(r.pieces.len());
        r.stay_c = 1;
    };
    // Run every way, run one way, and with more ways to run since.
    let every_way = zopfli("in-card-stays-c");
    let one_way = zopfli_one_way("in-card-stays-c-one");
    let more = |r: &mut Report| r.shapes.truncate(1);
    for (app, change) in [
        (&every_way, None),
        (&one_way, None),
        (&every_way, Some(&more)),
    ] {
        for skipped in [0, 3] {
            let mut app = with_report(app, |r| {
                change.inspect(|change| change(r));
                with_one_in_c(r);
                if skipped > 0 {
                    r.counts.identical -= skipped;
                    r.counts.skipped.insert("c-timed-out".into(), skipped);
                }
            });
            let all = joined(&card(&mut app));
            assert!(!all.contains("Rust program"), "{all}");
            let agree = match skipped {
                0 => "all agree",
                _ => "828 agree, 3 could not be compared",
            };
            let words = format!(
                ", {agree} ({}; 1 of 1 piece in Rust; 1 more stayed C); the pieces' Rust is the \
                 same since.",
                day(&app)
            );
            assert!(all.contains(&words), "{words}\n{all}");
        }
    }
    let mut app = with_report(&every_way, |r| {
        with_one_in_c(r);
        r.pieces[0].rust = "blake3:older".into();
    });
    let all = joined(&card(&mut app));
    assert!(!all.contains("stayed C"), "{all}");
    assert!(!all.contains("agree"), "{all}");
}

/// A program that gave the C program one output whatever its input: the
/// card says so right after that the runs agree, at 80 columns; a report that
/// does not know (written before it was recorded) or found the outputs
/// different says nothing of it.
#[test]
fn a_program_that_reads_no_input_is_said_on_the_card() {
    let mut app = with_report(&zopfli_one_way("in-card-one-output"), |r| {
        r.shapes[0].one_result = Some(true);
        r.counts.identical_both_error = 0;
    });
    let all = joined(&card(&mut app));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        let screen = text(&render(&mut app, 80, 40));
        eprintln!("===== Inputs, one output on every input =====\n{screen}");
    }
    assert!(
        all.contains(&format!(
            "in 1 form, all agree; every input gave the same output: this program does not seem \
             to read its input, so these runs show one behaviour, not 831 ({}); the pieces' Rust \
             is the same since. But the program was run one way only, with -c.",
            day(&app)
        )),
        "{all}"
    );
    for one_result in [None, Some(false)] {
        let mut app = with_report(&zopfli_one_way("in-card-not-one"), |r| {
            r.shapes[0].one_result = one_result;
        });
        let all = joined(&card(&mut app));
        assert!(all.contains("in 1 form, all agree ("), "{all}");
        assert!(!all.contains("same output"), "{all}");
    }
}

/// The Project view's lines at 80 columns.
fn card_of_project(app: &mut App) -> Vec<String> {
    app.select(Selection::Project);
    let screen = text(&render(app, 80, 40));
    screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.to_string())
        .collect()
}
