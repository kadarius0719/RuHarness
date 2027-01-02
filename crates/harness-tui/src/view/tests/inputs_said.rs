//! What the cockpit says of a report on real inputs that is not simply up to
//! date and in agreement: one from elsewhere, one of something older, one of a
//! program an accepted piece's C was (or may have been) in, one with no run,
//! one that cannot be read. Each state on the row, the card, the Next lines,
//! the start screen and the end screen, in the words of `harness state status`
//! ([`harness_core::status::real_inputs_said`]); drawn at 80 columns, and
//! printed with `RUHARNESS_SHOW_DRAWINGS=1`.

use super::inputs::{card, day, differ, fg, joined, row, start_in_rust, with_report};
use super::make_faster::U;
use super::*;
use crate::inputs::{NotYet, Row, Tone, CHECK_NEXT};
use crate::menu::Action;
use crate::start::StationState;
use harness_core::adopt::Made;
use harness_core::inputs_check::{
    self as ic, Counts, FilesSince, Piece, Report, ReportToday, Since, State,
};
use harness_core::status::{Said, Worth};
use std::os::unix::process::ExitStatusExt;
use std::time::Instant;

/// Long before any copy was adopted.
const LONG_AGO: &str = "2020-01-01T00:00:00Z";

fn zopfli(tag: &str) -> App {
    app_of("targets/zopfli", tag)
}

/// `app` with a record that cannot be read in the report's place.
fn unreadable(app: &App) -> App {
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    std::fs::write(ic::report_path(&ledger), "not a report\n").unwrap();
    crate::app::tests::app_of_path(&app.config.target)
}

fn no_run(r: &mut Report) {
    r.counts = Counts::default();
}

fn in_c(r: &mut Report) {
    r.pieces.iter_mut().find(|p| p.unit == U).unwrap().in_use = "c".into();
}

/// One state as the person meets it.
struct Seen<'a> {
    row: Row,
    word: &'a str,
    /// What the card says of the report, but for its first letter, a capital
    /// there; then the lines after it.
    card: &'a str,
    /// The row's own Next step.
    next: &'a str,
    action: Action,
    /// `Now: …` on the card behind `i`.
    now: &'a str,
}

/// `text`, its first letter a capital.
fn capital(text: &str) -> String {
    let mut text = text.to_string();
    text[..1].make_ascii_uppercase();
    text
}

/// `app` shows `want`: on the row (in the colour of a row that wants a look),
/// on the card, on the Next line and behind `i`; and what it says of the
/// report is the status's own.
fn seen(app: &mut App, what: &str, want: &Seen) {
    let read = app.snapshot.inputs.clone();
    assert_eq!(read.row(), want.row, "{what}");
    let ctx = harness_core::config::TargetContext::open(&app.config.target, None).unwrap();
    let plan = harness_core::Plan::load(&harness_core::ledger::Ledger::of(&ctx).plan_path());
    let lines = harness_core::status::whole_check_lines(
        &ctx,
        &harness_core::deps::Lookup::new(&plan.unwrap()),
    );
    let words = read.said.as_ref().map(Said::words).unwrap();
    assert!(
        lines[0].starts_with(&format!("real inputs: {words}")),
        "{what}: {lines:#?}"
    );

    // Whole at 80 columns, its dash included.
    let label = format!("Inputs — {}", want.word);
    let (line, colour) = row(app, want.word);
    assert!(line.contains(&label), "{what}: {line}");
    assert_eq!(colour, fg(attention()), "{what}");

    let all = joined(&card(app));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        let screen = text(&render(app, 80, 40));
        eprintln!("===== Inputs, {what} =====\n{screen}");
    }
    // The first thing said after what the check is.
    let first = format!("{} {}", crate::inputs::INTRO, capital(want.card));
    assert!(all.contains(&first), "{what}: {first}\n{all}");
    let next = format!("Next: {}", capital(want.next));
    assert!(all.contains(&next), "{what}: {all}");
    assert_eq!(super::words::banned_word(&all), None, "{what}: {all}");
    let advice = app.inputs_advice();
    assert_eq!(advice.text, want.next, "{what}");
    assert_eq!(advice.action, Some(want.action.clone()), "{what}");

    let said = crate::explain::explain(app, &Selection::Inputs);
    assert!(
        said.card.contains(&format!("Now: {}.", want.now)),
        "{what}: {said:#?}"
    );
    for hint in std::iter::once(&said.hint).chain(&said.shorter) {
        assert!(!hint.contains('…'), "{what}: {hint}");
        assert!(
            hint.chars().count() <= crate::explain::HINT_MAX,
            "{what}: {hint}"
        );
    }
    // None of these counts as done.
    assert_eq!(app.inputs_done_words(), None, "{what}");
}

fn check() -> Action {
    Action::Act(Act::CheckInputs)
}

/// A report from elsewhere, of both kinds: what it found, a difference or
/// none, is not shown, and the way out is the check here.
#[test]
fn a_report_from_elsewhere_is_told_without_its_result() {
    let again = format!("{CHECK_NEXT}, on this computer");
    let shown = |app: &mut App, what: &str, from: &str| {
        seen(
            app,
            what,
            &Seen {
                row: Row::Elsewhere,
                word: "run again",
                card: &format!(
                    "a report {from}. What it found is not shown, and does not count. Check the \
                     real inputs here, on this computer. Your own inputs go in"
                ),
                next: &again,
                action: check(),
                now: &format!("a report {from}: check the real inputs here"),
            },
        );
        let all = joined(&card(app));
        for result in ["831", "agree", "differ", "samples/a.txt", "one way"] {
            assert!(!all.contains(result), "{what}: {result}: {all}");
        }
        assert!(app.snapshot.inputs.fresh().is_none());
        assert_eq!(app.snapshot.inputs.more_ways, None);
    };
    let not_known = "not known to have been made on this computer";
    let app = zopfli("said-elsewhere");
    let mut one = with_report(&app, |r| r.ran_at = LONG_AGO.into());
    shown(&mut one, "from elsewhere, agreeing", not_known);
    assert_eq!(
        one.snapshot.inputs.again.as_deref(),
        Some("its report is not known to have been made on this computer, so it is made again")
    );
    let mut one = with_report(&app, |r| {
        r.ran_at = LONG_AGO.into();
        differ(r);
    });
    shown(&mut one, "from elsewhere, differing", not_known);

    // It lay in the project when the person adopted it.
    for differs in [false, true] {
        let _ = with_report(&app, |r| {
            if differs {
                differ(r);
            }
        });
        let root =
            crate::testutil::brought_here(&app.config.target, &format!("said-came-{differs}"));
        let mut one = crate::app::tests::app_of_path(&root);
        shown(&mut one, "came with the project", "came with this project");
        assert_eq!(
            one.snapshot.inputs.again.as_deref(),
            (!differs).then_some("its report came with this project, so it is made again here")
        );
    }
}

/// What makes a report old, each with the status's words for it.
type Older = (&'static str, fn(&mut Report), &'static str);

const OLDER: [Older; 4] = [
    (
        "changed",
        |r| r.pieces[0].rust = "blake3:older".into(),
        "the Rust of 1 piece changed",
    ),
    ("came", |r| r.pieces.clear(), "1 piece came into Rust"),
    (
        "left",
        |r| {
            r.pieces.push(Piece {
                unit: "u-gone".into(),
                rust: "blake3:gone".into(),
                in_use: "rust".into(),
            });
        },
        "1 piece left Rust",
    ),
    // Of a program with the start in Rust too: two pieces.
    ("order", |r| r.pieces.reverse(), "the plan's order changed"),
];

/// The app each of [`OLDER`] is of.
fn older_app(kind: &str, tag: &str) -> App {
    match kind {
        "order" => start_in_rust(tag),
        _ => zopfli(tag),
    }
}

/// An old report that found nothing tells its day and what is different since,
/// never its outcome; one with a difference tells it as past.
#[test]
fn an_old_report_is_told_as_the_status_tells_it() {
    let again = format!("{CHECK_NEXT} again");
    for (kind, older, words) in OLDER {
        let app = older_app(kind, &format!("said-old-{kind}"));
        let mut one = with_report(&app, older);
        let now = format!("its last result ({}) is from before {words}", day(&one));
        seen(
            &mut one,
            &format!("old, {kind}"),
            &Seen {
                row: Row::RunAgain,
                word: "run again",
                card: &format!("{now}. Check the real inputs again. Your own inputs go in"),
                next: &again,
                action: check(),
                now: &now,
            },
        );
        let all = joined(&card(&mut one));
        assert!(!all.contains("agree") && !all.contains("831"), "{all}");

        let mut one = with_report(&app, |r| {
            differ(r);
            older(r);
        });
        let now = format!(
            "3 of 831 runs differed (831 files, 3 of them the judge's own samples, in 5 forms) \
             ({}); since then {words}",
            day(&one)
        );
        seen(
            &mut one,
            &format!("old, {kind}, with a difference"),
            &Seen {
                row: Row::Differed,
                word: "differed",
                card: &format!("{now}. Check the real inputs again. Your own inputs go in"),
                next: &again,
                action: check(),
                now: &now,
            },
        );
        // The differences are of a program that is no more.
        let all = joined(&card(&mut one));
        assert!(!all.contains("samples/a.txt"), "{all}");
        assert!(!all.contains("goes away"), "{all}");
    }
    // A program that did not link then.
    let mut one = with_report(&zopfli("said-old-nolink"), |r| {
        r.counts = Counts::default();
        r.mixed_link = Some("ld: symbol not found".into());
        r.pieces[0].rust = "blake3:older".into();
    });
    let now = format!(
        "the program did not link ({}); since then the Rust of 1 piece changed",
        day(&one)
    );
    seen(
        &mut one,
        "old, did not link",
        &Seen {
            row: Row::Differed,
            word: "differed",
            card: &format!("{now}. Check the real inputs again."),
            next: &again,
            action: check(),
            now: &now,
        },
    );
}

/// A file beside the inputs is something the check was made of too: a
/// difference found with it as it was is told as past.
#[test]
fn a_difference_is_past_once_a_file_beside_the_inputs_changed() {
    let app = zopfli("said-files");
    let root = app.config.target.clone();
    std::fs::create_dir_all(root.join("tests")).unwrap();
    std::fs::write(root.join("tests/small.dict"), "one").unwrap();
    let ledger = harness_core::ledger::Ledger::new(&root);
    std::fs::write(
        harness_core::features::features_path(&ledger),
        "schema_version = 1\n[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n\
         [[scenario]]\nfeature = \"gzip\"\nid = \"dict\"\nargs = [\"-c\", \"{input}\"]\n\
         input = \"sample:text\"\nfiles = [\"tests/small.dict\"]\n",
    )
    .unwrap();
    let app = with_report(&app, differ);
    assert_eq!(app.snapshot.inputs.row(), Row::Differ);
    std::fs::write(root.join("tests/small.dict"), "two").unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    let now = format!(
        "3 of 831 runs differed (831 files, 3 of them the judge's own samples, in 2 forms) ({}); \
         since then 1 file to stand beside the inputs changed",
        day(&app)
    );
    seen(
        &mut app,
        "old, a file beside the inputs, with a difference",
        &Seen {
            row: Row::Differed,
            word: "differed",
            card: &format!("{now}. Check the real inputs again."),
            next: &format!("{CHECK_NEXT} again"),
            action: check(),
            now: &now,
        },
    );
}

/// An accepted piece's C in the program that agreed: named wherever the
/// cockpit says that the runs agree, in no good colour, and its Next step
/// opens the piece. Where the record leaves it open: the check again.
#[test]
fn a_piece_whose_c_was_in_the_program_is_named_wherever_it_agrees() {
    let of = "831 runs: 831 files, 3 of them the judge's own samples, in 5 forms, all agree";
    let mut one = with_report(&zopfli("said-c"), in_c);
    let last = format!(
        "{of} ({}), without the Rust of {U}; the pieces' Rust is the same since.",
        day(&one)
    );
    seen(
        &mut one,
        "a piece's C in the program",
        &Seen {
            row: Row::PieceInC,
            word: "less Rust",
            card: &format!(
                "{last} Every piece whose Rust was left out is accepted, and its C was in that \
                 program instead. Re-check each one, then check the real inputs again."
            ),
            next: &format!("open {U} — its C was in the program that was compared"),
            action: Action::OpenUnit(U.into()),
            now: &format!("831 runs agree, without the Rust of {U}"),
        },
    );
    assert_eq!(
        one.inputs_agree_words(),
        Some(format!(
            "831 real-input runs agree with the C, without the Rust of {U}"
        ))
    );
    assert_eq!(one.snapshot.inputs.again, None);

    let mut one = with_report(&start_in_rust("said-perhaps"), in_c);
    let last = format!(
        "{of} ({}), perhaps without the Rust of {U}; the pieces' Rust is the same since.",
        day(&one)
    );
    seen(
        &mut one,
        "perhaps a piece's C in the program",
        &Seen {
            row: Row::Perhaps,
            word: "run again",
            card: &format!(
                "{last} An older version of the tool made this check, and its record leaves that \
                 open. Check the real inputs again."
            ),
            next: &format!("{CHECK_NEXT} again"),
            action: check(),
            now: &format!("831 runs agree, perhaps without the Rust of {U}"),
        },
    );
    assert_eq!(
        one.snapshot.inputs.again,
        Some(format!(
            "its report is of a program perhaps without the Rust of {U}, so it is made again"
        ))
    );
}

/// The program run one way only, and a piece's C in it: both are said.
#[test]
fn one_way_and_a_piece_in_c_are_both_said() {
    let app = crate::app::tests::app_of_without_features("targets/zopfli", "said-c-one-way");
    let mut app = with_report(&app, in_c);
    let tail = format!("run one way only, without the Rust of {U}");
    assert_eq!(app.snapshot.inputs.word(), "less Rust");
    assert_eq!(
        app.snapshot.inputs.state_words(),
        format!("831 runs agree, {tail}")
    );
    let all = joined(&card(&mut app));
    assert!(
        all.contains("But the program was run one way only, with -c."),
        "{all}"
    );
    let ways = "To add ways, state your features on the Features row.";
    assert!(all.contains(ways), "{all}");
    // The status line after such a check.
    let pending = app.act_argv(Act::CheckInputs, None, None, None).unwrap();
    app.on_spawned(&pending);
    app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
        r#"{"k":"inputs-check","runs":831,"identical":831,"identical_both_error":0,"skipped":0,"different":0,"linked":true,"path":"x"}"#,
    )));
    app.on_child_exit(std::process::ExitStatus::from_raw(0));
    app.load_now();
    let last = app.last.clone().unwrap_or_default();
    assert!(
        last.starts_with(&format!("Check on real inputs — 831 runs agree, {tail}")),
        "{last}"
    );
}

/// In every state of the row, no line of its card speaks of Space but the Next
/// line, which says what Space does; and the card says to state features only
/// where that is why the program was run one way and the Features row takes
/// them, as its menu does: there is a scan, and it found one file with `main`.
/// Where it takes none the card gives neither the reason nor the step, the one
/// way is no longer in the colour that wants a look, and the row's own Next
/// step does not ask for features either.
#[test]
fn only_the_next_line_speaks_of_space_and_features_are_asked_for_only_where_taken() {
    let mut app = with_report(
        &crate::app::tests::app_of_without_features("targets/zopfli", "said-space"),
        |_| {},
    );
    let read = app.snapshot.inputs.clone();
    let ic::Today::Read(mut base) = read.today.clone() else {
        panic!("{:?}", read.today);
    };
    // Of a program with its start in Rust, as a finished one is.
    base.report.pieces.push(Piece {
        unit: super::inputs::START.into(),
        rust: "blake3:start".into(),
        in_use: "rust".into(),
    });
    let ctx = harness_core::config::TargetContext::open(&app.config.target, None).unwrap();
    let none = harness_core::features::FeatureSnapshot::None;
    let mut reads = Vec::new();
    for today in [ic::Today::None, ic::Today::Unreadable] {
        reads.push(read.clone().with_today(today, None, "migration", &none));
    }
    for (today, start) in every_report(&base) {
        let today = ic::Today::Read(Box::new(today));
        reads.push(read.clone().with_today(today, start, "migration", &none));
    }
    // Features stated since that describe more ways.
    let path = harness_core::features::features_path(&harness_core::ledger::Ledger::of(&ctx));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, super::inputs_one_way::zopfli_features()).unwrap();
    let stated = harness_core::features::FeatureSnapshot::load(&ctx);
    let mut more = read.clone();
    more.features_stated = true;
    reads.push(more.with_today(read.today.clone(), None, "migration", &stated));
    // While the check cannot run, for either reason.
    for mut one in reads.clone() {
        one.whole_program_on = false;
        reads.push(one.clone());
        (one.whole_program_on, one.in_rust) = (true, 0);
        reads.push(one);
    }
    // The Features row takes features; the scan found no one `main`; there is
    // no scan.
    let facts = app.snapshot.facts.clone();
    assert!(facts.is_some());
    const TAKEN: [(&str, bool, bool); 3] = [
        ("taken", false, true),
        ("no one main", true, true),
        ("no scan", false, false),
    ];
    // Drawn once for each: the row, whether features are wanted, and how the
    // Features row takes them.
    let mut met: Vec<(Row, bool, &str)> = Vec::new();
    for read in reads {
        for (how, no_single_main, scanned) in TAKEN {
            app.snapshot.inputs = read.clone();
            app.features.no_single_main = no_single_main;
            app.snapshot.facts = facts.clone().filter(|_| scanned);
            let taken = how == "taken";
            assert_eq!(app.takes_features(), taken, "{how}");
            let state = read.row();
            let what = format!("{state:?}, {how}");
            let lines = crate::inputs::card(&read, &app.inputs_card_context());
            for l in &lines {
                assert!(!l.text.contains("Space"), "{what}: {}", l.text);
            }
            let says = |words: &str| lines.iter().any(|l| l.text.contains(words));
            let for_want = read.one_way() == Some(crate::inputs::OneWay::NoFeatures);
            for words in [
                "you have stated no features yet",
                "To add ways, state your features on the Features row.",
            ] {
                assert_eq!(says(words), for_want && taken, "{what}: {words}");
            }
            let one_way = (lines.iter())
                .find(|l| l.text.starts_with("But the program was run one way only"))
                .map(|l| l.tone);
            let tone = match for_want && taken {
                true => Tone::Attention,
                false => Tone::Plain,
            };
            assert_eq!(one_way, read.one_way().map(|_| tone), "{what}");
            // The row's own Next step asks for features by the same condition.
            let next = app.inputs_advice();
            assert_eq!(
                next.text.contains("state your features"),
                state == Row::Agree && for_want && taken,
                "{what}: {next:?}"
            );
            if state == Row::Agree && for_want && !taken {
                let nothing = "nothing to do — check again after a change, from its menu";
                assert_eq!((next.text.as_str(), next.idle), (nothing, true), "{what}");
                assert_eq!(next.at, None, "{what}");
            }
            if met.contains(&(state, for_want, how)) {
                continue;
            }
            met.push((state, for_want, how));
            // Drawn whole, with the Next line: Space is said there, once at
            // most, and not at all while a command runs.
            let all = joined(&card(&mut app));
            let (next, rest) = all.split_once(crate::inputs::INTRO).unwrap();
            assert!(next.matches("Space").count() <= 1, "{what}: {next}");
            assert!(!rest.contains("Space"), "{what}: {rest}");
            app.running = true;
            let all = joined(&card(&mut app));
            app.running = false;
            assert!(all.contains(crate::inputs::INTRO), "{what}: {all}");
            assert!(!all.contains("Space"), "{what}: {all}");
            // The Features row's menu offers to write them where the card says
            // to state them.
            if for_want {
                app.select(Selection::Features);
                let offered = (app.menu_items().iter()).any(|i| i.action == Action::EditFeatures);
                assert_eq!(offered, taken, "{what}");
            }
        }
    }
    // Every state of the row was walked.
    for row in [
        Row::NotRun,
        Row::NotYet(NotYet::NoPiece),
        Row::NotYet(NotYet::WholeProgramOff),
        Row::Agree,
        Row::PieceInC,
        Row::Perhaps,
        Row::NoneCompared,
        Row::NoRun,
        Row::Differ,
        Row::NoLink,
        Row::RunAgain,
        Row::Differed,
        Row::Elsewhere,
        Row::Unreadable,
        Row::MoreWays,
    ] {
        assert!(met.iter().any(|(r, ..)| *r == row), "{row:?}: {met:?}");
    }
    for row in [Row::Agree, Row::PieceInC, Row::Perhaps] {
        for (how, ..) in TAKEN {
            assert!(met.contains(&(row, true, how)), "{met:?}");
        }
    }
}

/// At 80 columns the line under the panes says of a report from elsewhere, and
/// of an old one that found nothing, where to read how it stands: its card says
/// no more than that.
#[test]
fn at_80_columns_the_hint_says_how_the_last_check_stands() {
    let app = zopfli("said-hint");
    let from_elsewhere = with_report(&app, |r| r.ran_at = LONG_AGO.into());
    let old = with_report(&app, OLDER[0].1);
    for (mut one, state) in [(from_elsewhere, Row::Elsewhere), (old, Row::RunAgain)] {
        assert_eq!(one.snapshot.inputs.row(), state);
        one.select(Selection::Inputs);
        let screen = text(&render(&mut one, 80, 40));
        assert!(
            screen.contains("Real inputs: i says how the last check stands."),
            "{state:?}: {screen}"
        );
        assert!(!screen.contains("came to"), "{state:?}: {screen}");
        for result in ["831", "agree"] {
            let said = crate::explain::explain(&one, &Selection::Inputs);
            let now = said.card.iter().find(|l| l.starts_with("Now: ")).unwrap();
            assert!(!now.contains(result), "{state:?}: {now}");
        }
    }
}

/// While the check cannot run, for either reason, the line under the panes of a
/// window too narrow for the reason says that the card has it, with a report
/// there or without: never that the card says how the last check stands.
#[test]
fn a_narrow_hint_says_not_yet_where_the_check_cannot_run() {
    let app = zopfli("said-hint-notyet");
    for mut one in [with_report(&app, |r| r.ran_at = LONG_AGO.into()), app] {
        for why in [NotYet::NoPiece, NotYet::WholeProgramOff] {
            match why {
                NotYet::NoPiece => one.snapshot.inputs.in_rust = 0,
                NotYet::WholeProgramOff => {
                    one.snapshot.inputs.in_rust = 1;
                    one.snapshot.inputs.whole_program_on = false;
                }
            }
            let read = &one.snapshot.inputs;
            let what = format!("{why:?}, a report: {}", read.said.is_some());
            assert_eq!(read.row(), Row::NotYet(why), "{what}");
            let state = read.state_words();
            one.select(Selection::Inputs);
            one.focus = Focus::Files;
            for (width, words) in [
                (80, format!("Real inputs: {state}.")),
                (50, "Real inputs: not yet; i says why.".into()),
            ] {
                let screen = text(&render(&mut one, width, 40));
                assert!(screen.contains(&words), "{what}, {width}: {screen}");
                assert!(!screen.contains("last check stands"), "{what}: {screen}");
            }
            let said = crate::explain::explain(&one, &Selection::Inputs);
            assert!(said.card.contains(&format!("Now: {state}.")), "{said:#?}");
        }
    }
}

/// A report with no run, and one that cannot be read: neither is a check that
/// was not made, and neither agrees.
#[test]
fn no_run_and_a_record_that_cannot_be_read() {
    let mut one = with_report(&zopfli("said-norun"), no_run);
    let last = format!(
        "no run was made ({}); the pieces' Rust is the same since. Your own inputs go in",
        day(&one)
    );
    seen(
        &mut one,
        "no run",
        &Seen {
            row: Row::NoRun,
            word: "run again",
            card: &last,
            next: &format!("{CHECK_NEXT} again"),
            action: check(),
            now: "no run was made",
        },
    );
    assert!(!joined(&card(&mut one)).contains("agree"));
    assert_eq!(
        crate::inputs::ending_words(0, 0, 0, true),
        "no run was made"
    );

    let mut one = unreadable(&zopfli("said-unreadable"));
    seen(
        &mut one,
        "cannot be read",
        &Seen {
            row: Row::Unreadable,
            word: "run again",
            card: "its record could not be read. Check the real inputs again: that writes a new \
                   record in its place. Your own inputs go in",
            next: CHECK_NEXT,
            action: check(),
            now: "its record could not be read",
        },
    );
    assert!(!joined(&card(&mut one)).contains("Not checked yet"));
}

/// While the check cannot run, a report that asks for it is told, and the row
/// offers what turns the check on.
#[test]
fn a_report_is_told_while_the_check_is_off() {
    let mut app = with_report(&zopfli("said-off"), |r| r.ran_at = LONG_AGO.into());
    app.snapshot.inputs.whole_program_on = false;
    assert_eq!(app.snapshot.inputs.word(), "not yet");
    let all = joined(&card(&mut app));
    assert!(
        all.contains(
            "A report not known to have been made on this computer. Not set up yet: the \
             whole-program check is off"
        ),
        "{all}"
    );
    assert!(!all.contains("agree"), "{all}");
}

/// A state, as a change to a report (`None`: a record that cannot be read).
type Changed = (&'static str, Option<fn(&mut Report)>);

/// The states whose step is the check, each of a report of the finished
/// program.
pub(super) const ASKS_AGAIN: [Changed; 5] = [
    ("elsewhere", Some(|r| r.ran_at = LONG_AGO.into())),
    ("old", Some(|r| r.pieces[0].rust = "blake3:older".into())),
    (
        "differed",
        Some(|r| {
            differ(r);
            r.pieces[0].rust = "blake3:older".into();
        }),
    ),
    ("perhaps", Some(in_c)),
    ("unreadable", None),
];

pub(super) fn changed(app: &App, change: Option<fn(&mut Report)>) -> App {
    match change {
        Some(change) => with_report(app, change),
        None => unreadable(app),
    }
}

/// The tool row once nothing else is left: the check, never a line that says
/// the tool is done; with a piece's C in the program the finished line names
/// the piece.
#[test]
fn the_tool_rows_step_is_the_check_again() {
    let base = super::space::finished_without_report("said-tool");
    for (what, change) in ASKS_AGAIN.iter().filter(|(what, _)| *what != "perhaps") {
        let mut app = changed(&base, *change);
        super::space::only_u001(&mut app);
        let next = app.next_step().unwrap();
        assert_eq!(next.text, CHECK_NEXT, "{what}");
        assert_eq!(next.action, Some(check()), "{what}");
        assert!(!app.tool_done().contains("agree"), "{what}");
    }
    let mut app = with_report(&base, in_c);
    super::space::only_u001(&mut app);
    let named = format!("; 831 real-input runs agree with the C, without the Rust of {U}");
    let next = app.next_step().unwrap();
    assert!(next.text.ends_with(&named), "{next:?}");
    assert!(app.tool_done().ends_with(&named), "{}", app.tool_done());
}

/// The start screen of a finished program that is not written: "real inputs"
/// is where it stands, not done.
#[test]
fn the_start_screen_stands_at_the_real_inputs() {
    let root = crate::testutil::scratch_target("targets/zopfli", "said-start");
    super::rust_program::accept_start(&root);
    let base = crate::app::tests::app_of_path(&root);
    for (what, change) in ASKS_AGAIN {
        let mut app = changed(&base, change);
        super::rust_program::all_in_rust(&mut app);
        let mut app = super::start_screen::up(app);
        let s = super::start_screen::screen(&mut app, &format!("start, {what}"));
        let model = app.start_model(Instant::now());
        assert_eq!(model.stations[3].state, StationState::Here, "{what}: {s}");
        assert_eq!(model.stations[4].state, StationState::Ahead, "{what}: {s}");
        let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains("Check the whole program on real inputs"),
            "{what}: {s}"
        );
        assert!(!s.contains("agree"), "{what}: {s}");
    }
}

/// The end screen of a program written to its folder: only a check that
/// counts is on it as done; else its action is the check, and Space never says
/// that nothing is left to do.
#[test]
fn the_end_screen_counts_only_a_check_that_stands() {
    let base = super::start_screen::written("said-end");
    let ended = |change: Option<fn(&mut Report)>| {
        let mut app = changed(&base, change);
        super::rust_program::all_in_rust(&mut app);
        super::start_screen::up(app)
    };
    for (what, change) in ASKS_AGAIN {
        let mut app = ended(change);
        let s = super::start_screen::screen(&mut app, &format!("end, {what}"));
        assert!(s.contains("is in Rust ✓"), "{what}: {s}");
        assert!(!s.contains("Real inputs"), "{what}: {s}");
        assert!(!s.contains("agree"), "{what}: {s}");
        let model = app.start_model(Instant::now());
        assert_eq!(model.stations[3].state, StationState::Ahead, "{what}");
        assert_eq!(
            model.action.as_deref(),
            Some("Next: Check the whole program on real inputs — press Space"),
            "{what}"
        );
        key(&mut app, ' ');
        assert!(
            matches!(app.mode, Mode::Dialog(_)),
            "{what}: {:?}",
            app.mode
        );
        assert_eq!(app.start.note, None, "{what}");
    }
    // Differences found here: their station is where it stopped, and Space
    // leads to them.
    let mut app = ended(Some(differ));
    let s = super::start_screen::screen(&mut app, "end, differ");
    assert!(!s.contains("Real inputs"), "{s}");
    let model = app.start_model(Instant::now());
    assert_eq!(model.stations[3].state, StationState::Trouble);
    assert_eq!(
        model.action.as_deref(),
        Some("Next: 3 runs differ on real inputs — open them — press Space")
    );
    key(&mut app, ' ');
    assert!(!app.start.up);
    assert_eq!(app.selection, Selection::Inputs);
    // One that stands: done, and said.
    let mut app = ended(Some(|_| {}));
    let s = super::start_screen::screen(&mut app, "end, agreeing");
    assert!(s.contains("831 real-input runs agree with the C"), "{s}");
    let model = app.start_model(Instant::now());
    assert_eq!(model.stations[3].state, StationState::Done);
    assert_eq!(model.action, None);
}

/// The report of a finished program in every state the status tells apart: what
/// the runs came to, the pieces whose C is marked in it, the program's start in
/// it or not, what is different since, and where it was made.
fn every_report(base: &ReportToday) -> Vec<(ReportToday, Option<&'static str>)> {
    type Change = fn(&mut Counts);
    let came_to: [Change; 9] = [
        |_| {},
        |c| (c.runs, c.identical) = (1, 1),
        |c| c.identical_both_error = 0,
        |c| (c.identical, c.different) = (828, 3),
        |c| (c.identical, c.different) = (0, 831),
        |c| {
            c.identical = 828;
            c.skipped.insert("c-timed-out".into(), 3);
        },
        |c| {
            (c.identical, c.different) = (827, 1);
            c.skipped.insert("c-varies".into(), 3);
        },
        |c| {
            c.identical = 0;
            c.skipped.insert("c-timed-out".into(), 831);
        },
        |c| *c = Counts::default(),
    ];
    let mut reports: Vec<Report> = Vec::new();
    for change in came_to {
        let mut r = base.report.clone();
        change(&mut r.counts);
        reports.push(r);
    }
    let mut no_link = base.report.clone();
    no_link.counts = Counts::default();
    no_link.mixed_link = Some("ld: symbol not found".into());
    reports.push(no_link);

    let same = Since::default();
    let files = FilesSince::default();
    let since = |changed, came, left| Since {
        changed,
        came,
        left,
        ..same
    };
    let order = Since {
        only_order: true,
        ..same
    };
    let gone = FilesSince { gone: 1, ..files };
    let today = [
        (same, files, Made::Here),
        (same, files, Made::CameWith),
        (same, files, Made::NotKnown),
        (order, files, Made::Here),
        (since(1, 0, 0), files, Made::Here),
        (since(0, 2, 0), files, Made::Here),
        (since(0, 0, 1), files, Made::Here),
        (since(1, 1, 1), gone, Made::Here),
        (same, gone, Made::Here),
    ];
    let mut all = Vec::new();
    for report in &reports {
        for in_c in [&[][..], &[U], &[U, "u-other"]] {
            for start in [None, Some(super::inputs::START)] {
                for (since, files, made) in today {
                    let mut read = base.clone();
                    read.report = report.clone();
                    read.report.pieces.push(Piece {
                        unit: "u-other".into(),
                        rust: "blake3:other".into(),
                        in_use: "rust".into(),
                    });
                    for p in &mut read.report.pieces {
                        if in_c.contains(&p.unit.as_str()) {
                            p.in_use = "c".into();
                        }
                    }
                    read.state = match (since.is_same(), files.is_same()) {
                        (true, true) => State::Fresh,
                        (true, false) => State::OtherFiles,
                        (false, _) => State::OutOfDate,
                    };
                    (read.since, read.files, read.made) = (since, files, made);
                    all.push((read, start));
                }
            }
        }
    }
    all
}

/// In every state of a report, and with one that cannot be read: the row is in
/// the good colour, the station done and the end screen's row shown when the
/// status gives its tick, and only then. One exception, the cockpit's own and
/// the stricter: features that describe more ways now ask for the check again.
/// The card's line is the status's words, but for its capital and its stop. And
/// the run of the plan passes over the check only where `harness run` does.
#[test]
fn what_counts_as_good_is_what_the_status_ticks() {
    let mut app = super::start_screen::written("said-walk");
    let ctx = harness_core::config::TargetContext::open(&app.config.target, None).unwrap();
    let features = harness_core::features::FeatureSnapshot::load(&ctx);
    let rel = ctx.ledger_rel();
    let read = app.snapshot.inputs.clone();
    let ic::Today::Read(base) = read.today.clone() else {
        panic!("{:?}", read.today);
    };
    let mut states = vec![(ic::Today::Unreadable, None)];
    for (report, start) in every_report(&base) {
        let mut fewer_ways = report.clone();
        fewer_ways.report.shapes.truncate(1);
        for r in [report, fewer_ways] {
            states.push((ic::Today::Read(Box::new(r)), start));
        }
    }
    let (mut ticked, mut more_ways) = (0, 0);
    let mut rows: Vec<Row> = Vec::new();
    for (today, start) in &states {
        let line = harness_core::status::real_inputs_line(today, *start, &rel, None).unwrap();
        let read = (read.clone()).with_today(today.clone(), *start, &rel, &features);
        app.snapshot.inputs = read.clone();
        let state = read.row();
        let what = format!("{state:?}: {line}");
        let tick = read.said.as_ref().map(|s| s.worth) == Some(Worth::Clean);
        let good_one = tick && read.more_ways.is_none();
        ticked += usize::from(good_one);
        more_ways += usize::from(tick && !good_one);
        assert_eq!(state == Row::MoreWays && tick, tick && !good_one, "{what}");

        let style = super::super::inputs_row_style(state);
        assert_eq!(style == good(), good_one, "{what}");
        let model = app.start_model(Instant::now());
        assert_eq!(
            model.stations[3].state == StationState::Done,
            good_one,
            "{what}"
        );
        assert_eq!(app.inputs_done_words().is_some(), good_one, "{what}");
        let card = crate::inputs::card(&read, &app.inputs_card_context());
        assert_eq!(
            card[0].tone == crate::inputs::Tone::Good,
            good_one,
            "{what}"
        );
        // The status's line, whole, up to the command or the path it ends with.
        let said = card[0].text.strip_suffix('.').unwrap();
        let words = line.strip_prefix("real inputs: ").unwrap();
        let after = [
            ": harness inputs check".to_string(),
            format!(": {rel}/{}", ic::REPORT_FILE),
        ];
        let words = (after.iter())
            .find_map(|a| words.strip_suffix(a.as_str()))
            .unwrap_or(words);
        assert_eq!(said, capital(words), "{what}");

        // The run of the plan passes over the check in these two states: never
        // where `harness run` would make it, and it makes it where that would
        // pass over it for more ways and for a report that compared nothing.
        let stands = harness_core::status::real_inputs_stand(today, *start).is_ok();
        let nothing = (read.fresh()).is_some_and(|r| ic::nothing_compared(r).is_some());
        assert_eq!(
            matches!(state, Row::Agree | Row::PieceInC),
            stands && read.more_ways.is_none() && !nothing,
            "{what}"
        );

        // Drawn, once for each state of the row.
        if !rows.contains(&state) {
            rows.push(state);
            app.start.up = false;
            let (drawn, colour) = row(&mut app, read.word());
            assert!(drawn.contains(&read.label()), "{what}: {drawn}");
            assert_eq!(colour == fg(good()), good_one, "{what}");
            let mut end = super::start_screen::up(app);
            let s = super::start_screen::screen(&mut end, &format!("end, {state:?}"));
            assert!(s.contains("is in Rust ✓"), "{what}: {s}");
            assert_eq!(s.contains("Real inputs   ✓"), good_one, "{what}: {s}");
            // What holds a write back is said there too, and not as good.
            assert_eq!(s.contains("Real inputs   ⚠"), nothing, "{what}: {s}");
            assert_eq!(
                s.contains("Real inputs"),
                good_one || nothing,
                "{what}: {s}"
            );
            app = end;
        }
    }
    // Each state a report can have was met, and none of this held for want of
    // a tick.
    for state in [
        Row::Agree,
        Row::PieceInC,
        Row::Perhaps,
        Row::NoneCompared,
        Row::NoRun,
        Row::Differ,
        Row::NoLink,
        Row::RunAgain,
        Row::Differed,
        Row::Elsewhere,
        Row::Unreadable,
        Row::MoreWays,
    ] {
        assert!(rows.contains(&state), "{state:?}: {rows:?}");
    }
    assert!(ticked > 0 && more_ways > 0, "{ticked} {more_ways}");
}

/// A tick withheld for a reason that has no row of its own: no piece is named,
/// nothing is good, and the card says the status's words.
#[test]
fn a_tick_withheld_for_another_reason_is_the_check_again() {
    let mut app = zopfli("said-other");
    app = with_report(&app, |_| {});
    let said = app.snapshot.inputs.said.as_mut().unwrap();
    assert_eq!(said.worth, Worth::Clean);
    said.worth = Worth::Other;
    let words = said.words();
    let read = app.snapshot.inputs.clone();
    assert_eq!(read.row(), Row::RunAgain);
    assert_eq!(read.state_words(), words);
    assert_eq!(app.inputs_agree_words(), None);
    assert_eq!(app.inputs_done_words(), None);
    let (_, colour) = row(&mut app, "— run again");
    assert_eq!(colour, fg(attention()));
    let all = joined(&card(&mut app));
    let shown = format!("{}. Check the real inputs again.", capital(&words));
    assert!(all.contains(&shown), "{all}");
    assert!(!all.contains("Re-check each"), "{all}");
    assert_eq!(app.inputs_advice().action, Some(check()));
}
