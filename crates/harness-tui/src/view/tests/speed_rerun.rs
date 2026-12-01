//! A measurement again, read as a comparison (the person, 2026-11-29,
//! after measuring twice: "we need to update the TUI so it can show new
//! comparisons as they come in"): while it runs, a row it has not reached
//! yet is from before ("· earlier"), the row it is on says how far it is,
//! a row it replaced says what it was when the two compare; the `was`
//! parts stay after it ends, until the next measurement starts.

use super::*;
use crate::spawn::ChildMsg;
use crate::speed::{RowMark, SideKey};
use harness_core::perf::results::{self as res, Row};
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

const U: &str = "u001-katajainen";

/// The workloads added beside big-text and many-small.
const MORE: [&str; 4] = ["w-same", "w-moved", "w-steady", "w-later"];

fn unit_path(app: &App) -> std::path::PathBuf {
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
    res::unit_path(&perf, U)
}

fn read_rows(app: &App) -> Vec<Row> {
    res::read_unit(&unit_path(app), U).unwrap().unwrap().rows
}

fn write_rows(app: &App, rows: Vec<Row>) {
    let mut file = res::UnitResults::new(U);
    file.rows = rows;
    res::write_unit(&unit_path(app), &file).unwrap();
}

/// [`write_speed_results`] with four more workloads, u001 slower by 6.2 %
/// on each (big-text's row, copied with each workload's digest today) —
/// except w-moved, whose row recorded another workload's digest.
fn rerun_app(tag: &str) -> App {
    let app = write_speed_results(&app_of("targets/zopfli", tag), false);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let path = perf.join("workloads.toml");
    let mut toml = std::fs::read_to_string(&path).unwrap();
    for w in MORE {
        toml.push_str(&format!(
            "[[workload]]\nid = \"{w}\"\nargs = [\"-c\", \"{{input}}\"]\ninput = \"bench/big.txt\"\n"
        ));
    }
    std::fs::write(&path, toml).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    let mut rows = read_rows(&app);
    let big = rows[0].clone();
    assert_eq!(big.workload, "big-text");
    for w in MORE {
        let mut r = big.clone();
        r.workload = w.into();
        r.inputs.workload = match &app.snapshot.perf.inputs[w] {
            crate::perfread::InputNow::Digest(d) if w != "w-moved" => d.clone(),
            _ => format!("blake3:{}", "e".repeat(64)),
        };
        rows.push(r);
    }
    write_rows(&app, rows);
    crate::app::tests::app_of_path(&root)
}

/// u001's row on `w` with its Rust's runs scaled by `f` (and its memory
/// set to `memory`), the workload digest `digest` when given.
fn changed(row: &Row, f: f64, memory: u64, digest: Option<&str>) -> Row {
    let mut r = row.clone();
    for run in r.other.as_mut().unwrap() {
        let scale = |v: Option<u64>| v.map(|v| (v as f64 * f) as u64);
        run.cycles = scale(run.cycles);
        run.p_cycles = scale(run.p_cycles);
        run.cpu_us = scale(run.cpu_us);
        run.wall_us = scale(run.wall_us);
        run.memory = Some(memory);
    }
    if let Some(d) = digest {
        r.inputs.workload = d.into();
    }
    r
}

/// The Speed View's lines at 160 columns (the View pane alone).
fn speed_screen(app: &mut App) -> Vec<String> {
    app.select(Selection::Speed);
    text(&render(app, 160, 80))
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim_end().to_string())
        .collect()
}

/// The line of workload `w` under u001's heading.
fn unit_line(lines: &[String], w: &str) -> String {
    let at = lines
        .iter()
        .position(|l| l.trim() == U)
        .unwrap_or_else(|| panic!("{lines:#?}"));
    lines[at..]
        .iter()
        .find(|l| l.starts_with(&format!("  {w} ")))
        .unwrap_or_else(|| panic!("{w}: {lines:#?}"))
        .trim_end()
        .to_string()
}

/// The C alone's line on `w`.
fn c_line(lines: &[String], w: &str) -> String {
    let at = lines
        .iter()
        .position(|l| l.trim() == "The original C")
        .unwrap_or_else(|| panic!("{lines:#?}"));
    lines[at..]
        .iter()
        .find(|l| l.starts_with(&format!("  {w} ")))
        .unwrap_or_else(|| panic!("{w}: {lines:#?}"))
        .trim_end()
        .to_string()
}

fn message(app: &mut App, text: &str) {
    let line = serde_json::json!({"k": "message", "text": text}).to_string();
    app.on_child_msg(ChildMsg::Event {
        event: crate::events::parse_line(&line),
        line,
    });
}

fn start(app: &mut App, unit: Option<&str>) {
    let p = app.act_argv(Act::Measure, unit, None, None).unwrap();
    app.on_spawned(&p);
}

#[test]
fn a_measurement_again_reads_as_a_comparison() {
    let mut app = rerun_app("speed-rerun");
    let before = speed_screen(&mut app);
    let row = unit_line(&before, "w-same");
    assert!(row.ends_with("slower 6.2 % (5.6–6.8 %)"), "{row}");
    assert!(!row.contains("earlier"), "{row}");
    // A whole measurement starts: every row it will measure is from before.
    start(&mut app, None);
    let lines = speed_screen(&mut app);
    for w in ["big-text", "w-same", "w-steady", "w-later"] {
        let l = unit_line(&lines, w);
        assert!(l.ends_with("slower 6.2 % (5.6–6.8 %) · earlier"), "{l}");
    }
    assert!(
        c_line(&lines, "big-text").ends_with(" · earlier"),
        "the C alone too: {lines:#?}"
    );
    // The row it is on, with the progress its lines give.
    message(&mut app, "perf: keep the computer quiet while it measures");
    message(
        &mut app,
        "perf: u001-katajainen on w-later — timed run 5 of 30…",
    );
    let lines = speed_screen(&mut app);
    assert_eq!(
        unit_line(&lines, "w-later"),
        "  w-later     measuring — timed run 5 of 30"
    );
    // The answer's own line does not move it.
    message(
        &mut app,
        "perf: u001-katajainen on w-later — about as fast as the C (within 2 %)",
    );
    assert!(unit_line(&speed_screen(&mut app), "w-later").contains("measuring — timed run 5"));
    // Three rows replaced: faster on w-same (its earlier row compares);
    // faster on w-moved (its earlier row recorded another workload: no
    // `was`); w-steady measured again with the same answer (no `was`).
    let rows = read_rows(&app);
    let find = |w: &str| rows.iter().find(|r| r.workload == w).unwrap().clone();
    let today = |w: &str| match &app.snapshot.perf.inputs[w] {
        crate::perfread::InputNow::Digest(d) => d.clone(),
        other => panic!("{other:?}"),
    };
    let mut new_rows: Vec<Row> = rows
        .iter()
        .filter(|r| !["w-same", "w-moved", "w-steady"].contains(&r.workload.as_str()))
        .cloned()
        .collect();
    new_rows.push(changed(&find("w-same"), 0.88, 12_400_000, None));
    new_rows.push(changed(
        &find("w-moved"),
        0.88,
        12_400_000,
        Some(&today("w-moved")),
    ));
    new_rows.push(changed(&find("w-steady"), 1.0, 13_500_000, None));
    write_rows(&app, new_rows);
    assert!(app.reload(false));
    let lines = speed_screen(&mut app);
    let same = unit_line(&lines, "w-same");
    assert!(
        same.starts_with("  w-same      CPU ")
            && same.contains("· faster ")
            && same.ends_with(" · was slower 6.2 %"),
        "{same}"
    );
    let moved = unit_line(&lines, "w-moved");
    assert!(moved.contains("· faster "), "{moved}");
    assert!(
        !moved.contains("was") && !moved.contains("earlier"),
        "{moved}"
    );
    let steady = unit_line(&lines, "w-steady");
    assert!(
        steady.ends_with("13.5 MB · slower 6.2 % (5.6–6.8 %)"),
        "{steady}"
    );
    assert!(!steady.contains("was"), "{steady}");
    // Not reached yet: still from before; the one it is on, still on.
    assert!(unit_line(&lines, "big-text").ends_with(" · earlier"));
    assert!(unit_line(&lines, "w-later").contains("measuring"));
    // The run ends (cancelled before the rest): the `was` stays; nothing
    // is "earlier" or "measuring" any more.
    let _ = app.on_child_exit(ExitStatus::from_raw(0));
    let lines = speed_screen(&mut app);
    assert!(unit_line(&lines, "w-same").ends_with(" · was slower 6.2 %"));
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("· earlier") || l.contains("measuring —")),
        "{lines:#?}"
    );
    assert!(unit_line(&lines, "big-text").ends_with("slower 6.2 % (5.6–6.8 %)"));
    // The next measurement starts: the `was` parts go, the rows are from
    // before again.
    start(&mut app, None);
    let lines = speed_screen(&mut app);
    let same = unit_line(&lines, "w-same");
    assert!(
        same.contains("· faster ") && same.ends_with(" · earlier"),
        "{same}"
    );
    assert!(!lines.iter().any(|l| l.contains(" · was ")), "{lines:#?}");
}

/// "Measure this piece's speed" marks that piece's rows only: the C
/// alone's rows stay as they are.
#[test]
fn a_piece_only_measurement_marks_only_that_pieces_rows() {
    let mut app = rerun_app("speed-rerun-piece");
    start(&mut app, Some(U));
    let lines = speed_screen(&mut app);
    for w in ["big-text", "w-same", "w-later"] {
        assert!(unit_line(&lines, w).ends_with(" · earlier"), "{lines:#?}");
    }
    let c = c_line(&lines, "big-text");
    assert!(!c.contains("earlier"), "{c}");
    // Another piece's line names no row of this one.
    let rerun = app.speed_rerun.as_ref().unwrap();
    assert!(rerun
        .planned
        .iter()
        .all(|(side, _)| *side == SideKey::Unit(U.into())));
}

/// In a narrow pane the memory goes first, then the CPU time, then the
/// `was` part — never the answer; "earlier" stays as long as the answer
/// fits with it.
#[test]
fn a_narrow_pane_drops_memory_then_cpu_then_was() {
    let app = write_speed_golden(&app_of("targets/zopfli", "speed-rerun-narrow"));
    let mut row = app.speed.row(&SideKey::C, "big-text").unwrap().clone();
    row.words.details.clear();
    row.workload = "hc9-big".into();
    row.out_of_date.clear();
    row.words.numbers = vec!["CPU 1.64 s".into(), "6.87 MB".into()];
    row.words.wide = "slower 32 % (31–33 %)".into();
    row.words.short = "slower 32 % (31–33 %)".into();
    let line = |mark: &RowMark, width: usize| -> String {
        speed_row_lines(&row, mark, "hc9-big".len() + 2, width, &[])[0]
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect()
    };
    let was = RowMark::Was("slower 63 %".into());
    let full = "  hc9-big  CPU 1.64 s · 6.87 MB · slower 32 % (31–33 %) · was slower 63 %";
    assert_eq!(line(&was, 120), full);
    assert_eq!(line(&was, width_of(full)), full);
    let no_memory = "  hc9-big  CPU 1.64 s · slower 32 % (31–33 %) · was slower 63 %";
    assert_eq!(line(&was, width_of(full) - 1), no_memory);
    let no_cpu = "  hc9-big  slower 32 % (31–33 %) · was slower 63 %";
    assert_eq!(line(&was, width_of(no_memory) - 1), no_cpu);
    // Then the `was` goes, and the numbers come back as they fit.
    assert_eq!(
        line(&was, width_of(no_cpu) - 1),
        "  hc9-big  CPU 1.64 s · slower 32 % (31–33 %)"
    );
    let answer = "  hc9-big  slower 32 % (31–33 %)";
    assert_eq!(line(&was, width_of(answer) + 2), answer);
    // Earlier: kept while the answer fits with it.
    let e = RowMark::Earlier;
    let full = "  hc9-big  CPU 1.64 s · 6.87 MB · slower 32 % (31–33 %) · earlier";
    assert_eq!(line(&e, width_of(full)), full);
    assert_eq!(
        line(&e, width_of(full) - 1),
        "  hc9-big  CPU 1.64 s · slower 32 % (31–33 %) · earlier"
    );
    let answer = "  hc9-big  slower 32 % (31–33 %) · earlier";
    assert_eq!(line(&e, width_of(answer)), answer);
    assert_eq!(
        line(&e, width_of(answer) - 1),
        "  hc9-big  slower 32 % (31–33 %)"
    );
    // The row being measured: its progress in place of the answer.
    assert_eq!(
        line(&RowMark::Measuring(Some("timed run 5 of 30".into())), 80),
        "  hc9-big  measuring — timed run 5 of 30"
    );
    assert_eq!(line(&RowMark::Measuring(None), 80), "  hc9-big  measuring");
}

/// The legend names both marks.
#[test]
fn the_help_names_earlier_and_was() {
    let words: Vec<&str> = HELP_SPEED_WORDS.iter().map(|(w, _)| *w).collect();
    assert!(words.contains(&"earlier"), "{words:?}");
    assert!(words.iter().any(|w| w.starts_with("was ")), "{words:?}");
}
