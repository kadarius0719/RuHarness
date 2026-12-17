//! A piece whose Rust behaves differently from its C: the fact with its
//! outputs to compare, kept through an Accept, and the program as it stands
//! naming its pieces.

use super::*;

/// A unit row that behaves differently: its fact, its next step, the
/// change by provenance; the outputs compared from the kept files —
/// never from files that do not match what the row recorded.
#[test]
fn a_difference_is_a_fact_with_its_outputs_to_compare() {
    use harness_core::perf::results::{self as res, Difference, KeptFile};
    let app = app_of("targets/zopfli", "speed-differs");
    let mut app = write_speed_results(&app, false);
    // The slower row first: its next step, by provenance (zopfli's u001
    // records no attempt: commit, edit, verify).
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 200, 50));
    // No lead-in naming a folder to commit: the way to change it alone.
    assert!(
        !screen.contains("The harness times the Rust in use")
            && !screen.contains("note these numbers"),
        "{screen}"
    );
    assert!(
        screen.contains(
            "Next: Its Rust is slower than the C (6.2 % on big-text) — accept it as it is, \
                 or change it as said below"
        ),
        "{screen}"
    );
    assert!(
        screen.contains("Commit the piece's Rust first (git) — replacing it deletes it"),
        "{screen}"
    );
    // Now its row prints differently, both outputs kept.
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let id = "u001-katajainen";
    let path = res::unit_path(&perf, id);
    let mut file = res::read_unit(&path, id).unwrap().unwrap();
    let kept_dir =
        harness_core::perf::kept_outputs_dir(&harness_core::ledger::Ledger::new(&root), Some(id));
    std::fs::create_dir_all(&kept_dir).unwrap();
    let outputs = [
        ("big-text.c.stdout", &b"line one\nline two\n"[..]),
        ("big-text.c.stderr", &b""[..]),
        ("big-text.other.stdout", &b"line one\nline 2\n"[..]),
        ("big-text.other.stderr", &b""[..]),
    ];
    let mut kept = Vec::new();
    for (name, bytes) in outputs {
        std::fs::write(kept_dir.join(name), bytes).unwrap();
        kept.push(KeptFile {
            name: name.into(),
            size: bytes.len() as u64,
            blake3: harness_core::hash::bytes_hash(bytes),
        });
    }
    let r = &mut file.rows[0];
    r.outcome = "behaves-differently".into();
    r.c = None;
    r.other = None;
    r.runs = None;
    r.short = None;
    r.platform_metrics = None;
    r.std = None;
    r.first_difference = Some(Difference {
        stream: "stdout".into(),
        c_len: 18,
        other_len: 16,
        offset: 14,
        c_end: "exit 0".into(),
        other_end: "exit 0".into(),
        over_cap: false,
        kept,
    });
    res::write_unit(&path, &file).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    app.select(Selection::Unit(id.into()));
    let screen = text(&render(&mut app, 200, 50));
    assert!(
        screen.contains(
            "With u001-katajainen's Rust the program prints differently (stdout, byte 15) on \
                 big-text — verify does not run this workload"
        ),
        "{screen}"
    );
    assert!(
        screen.contains("Compare the outputs; then change the piece's Rust (below)"),
        "{screen}"
    );
    assert!(
        screen.contains(
            "Next: With its Rust the program behaves differently on big-text — Compare \
                 the outputs"
        ),
        "{screen}"
    );
    assert!(
        !screen.contains("The harness times the Rust in use"),
        "{screen}"
    );
    let items = app.menu_items();
    let compare = items
        .iter()
        .find(|i| i.label == "Compare the outputs (big-text)")
        .expect("offered")
        .clone();
    let crate::menu::Action::CompareOutputs(side, workload) = compare.action else {
        panic!()
    };
    let Ok(Mode::Diff { lines, title, .. }) = app.compare_outputs(&side, &workload) else {
        panic!("the comparison")
    };
    assert_eq!(title, "the C and u001-katajainen's Rust on big-text");
    assert!(lines.iter().any(|l| l == "-line two"), "{lines:?}");
    assert!(lines.iter().any(|l| l == "+line 2"), "{lines:?}");
    assert!(
        lines[2].contains("first difference at byte 15"),
        "{lines:?}"
    );
    // A kept file that changed since: not compared.
    std::fs::write(
        kept_dir.join("big-text.other.stdout"),
        b"line one\nline 3\n",
    )
    .unwrap();
    assert_eq!(
        app.compare_outputs(&side, &workload).err().as_deref(),
        Some("the two outputs are not on this computer — measure again")
    );
}

/// A behaves-differently fact is kept through an Accept (§3.11 [m25]):
/// it clears only when a re-measure ends measured or too-short; after
/// the unit's crate changed it stays, "found before the unit's Rust
/// changed", with its next step and the outputs still to compare — and
/// a later measure that ended another way keeps it as found before.
#[test]
fn a_difference_is_kept_through_an_accept() {
    use harness_core::perf::results::{self as res, Difference, KeptFile};
    let app = app_of("targets/zopfli", "speed-differs-accept");
    let app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let id = "u001-katajainen";
    let path = res::unit_path(&perf, id);
    let mut file = res::read_unit(&path, id).unwrap().unwrap();
    let kept_dir =
        harness_core::perf::kept_outputs_dir(&harness_core::ledger::Ledger::new(&root), Some(id));
    std::fs::create_dir_all(&kept_dir).unwrap();
    let mut kept = Vec::new();
    for (name, bytes) in [
        ("big-text.c.stdout", &b"line one\nline two\n"[..]),
        ("big-text.other.stdout", &b"line one\nline 2\n"[..]),
    ] {
        std::fs::write(kept_dir.join(name), bytes).unwrap();
        kept.push(KeptFile {
            name: name.into(),
            size: bytes.len() as u64,
            blake3: harness_core::hash::bytes_hash(bytes),
        });
    }
    let difference = Difference {
        stream: "stdout".into(),
        c_len: 18,
        other_len: 16,
        offset: 14,
        c_end: "exit 0".into(),
        other_end: "exit 0".into(),
        over_cap: false,
        kept,
    };
    let r = &mut file.rows[0];
    r.outcome = "behaves-differently".into();
    r.c = None;
    r.other = None;
    r.runs = None;
    r.short = None;
    r.platform_metrics = None;
    r.std = None;
    r.first_difference = Some(difference.clone());
    // The state an Accept leaves: today's crate is not the one the row
    // measured (the verdict stays green and fresh).
    for c in r.inputs.crates.iter_mut().flatten() {
        c.digest = format!("blake3:{}", "e".repeat(64));
    }
    res::write_unit(&path, &file).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    let unit = app.snapshot.unit(id).unwrap().clone();
    let fact = "With u001-katajainen's Rust the program prints differently (stdout, byte 15) on \
                    big-text — verify does not run this workload";
    let next = "Compare the outputs; then change the piece's Rust (below) and measure this \
                    piece again";
    let advice = app.speed.advice(&unit, true);
    assert_eq!(
        advice.differences,
        [format!(
            "{fact} — found before the piece's Rust changed — measure this piece again to \
                 check"
        )]
    );
    assert_eq!(advice.next.as_deref(), Some(next));
    app.select(Selection::Unit(id.into()));
    let screen = text(&render(&mut app, 300, 50));
    assert!(
        screen.contains("found before the piece's Rust changed"),
        "{screen}"
    );
    assert!(
        app.menu_items()
            .iter()
            .any(|i| i.label == "Compare the outputs (big-text)"),
        "the outputs are still there to compare"
    );
    // A later measure that ended another way (a set-up row): kept as
    // found before.
    let mut file = res::read_unit(&path, id).unwrap().unwrap();
    let today = file.rows[1].inputs.crates.clone();
    let r = &mut file.rows[0];
    r.outcome = "not-verified".into();
    r.first_difference = None;
    r.found_before = Some(difference);
    r.setup = Some(res::SetupFacts {
        reason: Some("not-fresh".into()),
        ..res::SetupFacts::default()
    });
    r.inputs.crates = today;
    res::write_unit(&path, &file).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(
        app.speed.advice(&unit, true).differences,
        [format!(
            "{fact} — found before; the last measure ended another way — measure again to \
                 check"
        )]
    );
}

/// The program as it stands printing differently: on its heading and
/// in the summary, with which unit to measure alone.
#[test]
fn a_difference_as_it_stands_names_its_units() {
    use harness_core::perf::results::{self as res, Difference};
    let app = app_of("targets/zopfli", "speed-differs-ais");
    let mut app = write_speed_results(&app, false);
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    let r = &mut program.as_it_stands[0];
    r.outcome = "behaves-differently".into();
    r.c = None;
    r.other = None;
    r.runs = None;
    r.short = None;
    r.platform_metrics = None;
    r.std = None;
    r.first_difference = Some(Difference {
        stream: "exit".into(),
        c_len: 0,
        other_len: 0,
        offset: 0,
        c_end: "exit 0".into(),
        other_end: "exit 1".into(),
        over_cap: false,
        kept: Vec::new(),
    });
    res::write_program(&path, &program).unwrap();
    app = crate::app::tests::app_of_path(&app.config.target);
    let diffs = app.speed.program_differences();
    assert_eq!(
        diffs,
        [(
            "With the program as it stands (u001-katajainen) the program exits differently \
                 (exit 1 where the C has exit 0) on big-text"
                .to_string(),
            "no piece's Rust differs alone — it is how they work together".to_string()
        )]
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 200, 50));
    assert!(
        screen.contains("Speed: With the program as it stands (u001-katajainen) the program exits"),
        "{screen}"
    );
    // The help says what perf compares.
    let (rows, _) = help_rows(1000, true, None, "", false);
    let help: String = rows
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
                + "\n"
        })
        .collect();
    assert!(
        help.contains("Speed stops even a fork; the judge's check allows a fork but not"),
        "{help}"
    );
}
