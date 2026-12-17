//! What a measurement says on the Speed view: measurable today, the unit's
//! header, rows from other computers, the short forms, a measured row's
//! numbers, the Next line while measuring, and Measure greyed in perf's words.

use super::*;

/// "Measurable today" is perf's own selection (§3.2, build note 24): a
/// unit whose plan `replaces` changed since its verdict — which stays
/// green and fresh — is left out, its Measure greyed in perf's words,
/// and the program as it stands is judged against that.
#[test]
fn measurable_today_follows_every_condition_of_perfs_selection() {
    use harness_core::perf::results::{self as res, LeftOut};
    let app = app_of("targets/zopfli", "speed-measurable");
    let app = write_speed_results(&app, false);
    let id = "u001-katajainen";
    let root = app.config.target.clone();
    assert_eq!(app.speed.measurable, [id]);
    assert!(
        app.speed.program_rows[0].out_of_date.is_empty(),
        "{:?}",
        app.speed.program_rows[0].out_of_date
    );
    // The plan's replaces edited after verify.
    let plan = root.join("migration/plan.toml");
    let text = std::fs::read_to_string(&plan).unwrap();
    let edited = text.replace(
        r#"replaces = ["src/zopfli/katajainen.c"]"#,
        r#"replaces = ["src/zopfli/katajainen.c", "src/zopfli/util.c"]"#,
    );
    assert_ne!(edited, text);
    std::fs::write(&plan, edited).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    assert!(app.snapshot.unit(id).unwrap().report.fresh_green());
    assert!(
        app.speed.measurable.is_empty(),
        "{:?}",
        app.speed.measurable
    );
    // Held by the row, left out now.
    assert_eq!(
        app.speed.program_rows[0].out_of_date,
        ["u001-katajainen is left out now"]
    );
    app.select(Selection::Unit(id.into()));
    let this = app
        .menu_items()
        .into_iter()
        .find(|i| i.label == "Measure this piece's speed")
        .expect("on a verified piece");
    if cfg!(target_os = "macos") {
        assert_eq!(
            this.greyed.as_deref(),
            Some("u001-katajainen's replaced files changed since verify — Re-check it")
        );
    }
    // A row that left it out for that reason is current: nothing was
    // verified since.
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    for r in &mut program.as_it_stands {
        let held = r.inputs.units.take().unwrap();
        r.inputs.units = Some(Vec::new());
        r.inputs.left_out.as_mut().unwrap().push(LeftOut {
            id: id.into(),
            crate_digest: held[0].crate_digest.clone(),
            reason: "replaces-changed".into(),
        });
    }
    res::write_program(&path, &program).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    for r in &app.speed.program_rows {
        assert!(r.out_of_date.is_empty(), "{:?}", r.out_of_date);
    }
}

/// A unit's header (§3.11, build note 16): line 1 the short form without
/// its interval or "· parallel"; line 2 the interval the headline gives
/// (the × one at 2× and more), "parallel" whenever the row uses several
/// cores — even where the short form had no room for it —, the count.
#[test]
fn the_unit_header_carries_the_interval_and_parallel() {
    use harness_core::perf::results as res;
    let app = app_of("targets/zopfli", "speed-header");
    let app = write_speed_golden(&app);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let id = "u001-katajainen";
    let path = res::unit_path(&perf, id);
    // The other side `f` times the C's cycles, on four cores.
    let header = |f: f64| {
        let mut file = res::read_unit(&path, id).unwrap().unwrap();
        file.rows.retain(|r| r.workload == LONG_WORKLOAD);
        let c = file.rows[0].c.clone().unwrap();
        for (o, c) in file.rows[0].other.iter_mut().flatten().zip(&c) {
            let cycles = (c.cycles.unwrap() as f64 * f) as u64;
            o.cycles = Some(cycles);
            o.p_cycles = Some(cycles);
            o.cpu_us = Some(cycles / 3_200);
            o.wall_us = Some(cycles / 3_200 / 4);
        }
        res::write_unit(&path, &file).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        let (a, b) = app.speed.unit_header(id).unwrap();
        assert!(a.chars().count() <= 54 && b.chars().count() <= 54);
        (
            app.speed.unit(id).unwrap().rows[0].words.short.clone(),
            a,
            b,
        )
    };
    let (short, a, b) = header(1.062);
    assert_eq!(short, "slower 6.2 % · parallel");
    assert_eq!(a, format!("Speed: slower 6.2 % on {LONG_WORKLOAD}"));
    assert_eq!(b, "(5.6–6.8 %) · parallel · 1 of 1 workload");
    let (short, a, b) = header(3.7);
    assert_eq!(short, "3.7× as slow · parallel");
    assert_eq!(a, format!("Speed: 3.7× as slow on {LONG_WORKLOAD}"));
    assert!(
        b.starts_with('(') && b.ends_with("×) · parallel · 1 of 1 workload"),
        "{b}"
    );
    // No room for "· parallel" in a close call's short form: the
    // header's second line still says it.
    let (short, a, b) = header(1.021);
    assert!(short.starts_with("close call: ≈"), "{short}");
    assert!(!short.contains("parallel"), "{short}");
    assert!(a.starts_with("Speed: close call: ≈"), "{a}");
    assert!(
        b.starts_with('(') && b.ends_with("%) · parallel · 1 of 1 workload"),
        "{b}"
    );
}

/// A unit whose only rows are set-up rows ("not measured") is counted
/// among those that could be, never as measured (§3.11 summary).
#[test]
fn a_unit_with_only_set_up_rows_is_not_counted_as_measured() {
    use harness_core::perf::results as res;
    let app = app_of("targets/zopfli", "speed-set-up-only");
    let mut app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let id = "u001-katajainen";
    let path = res::unit_path(&perf, id);
    let mut file = res::read_unit(&path, id).unwrap().unwrap();
    let mut set_up = file.rows[0].clone();
    set_up.outcome = "not-verified".into();
    set_up.short = None;
    set_up.runs = None;
    set_up.platform_metrics = None;
    set_up.c = None;
    set_up.other = None;
    set_up.std = None;
    set_up.setup = Some(res::SetupFacts {
        reason: Some("not-fresh".into()),
        ..res::SetupFacts::default()
    });
    file.rows = vec![set_up];
    res::write_unit(&path, &file).unwrap();
    app = crate::app::tests::app_of_path(&root);
    assert_eq!(app.speed.label(), "Speed (0 of 1)");
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Speed: 0 of 1 piece measured — 1 not measured — see Speed"),
        "{screen}"
    );
}

/// Unit rows with no C-alone rows (a first `--unit` measure): the view
/// says the C alone is not measured yet, never "Nothing measured yet"
/// above the rows it lists.
#[test]
fn units_measured_alone_say_the_c_is_not_measured_yet() {
    let app = app_of("targets/zopfli", "speed-units-only");
    let app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    std::fs::remove_file(harness_core::perf::results::program_path(
        &harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root)),
    ))
    .unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    app.select(Selection::Speed);
    let screen = text(&render(&mut app, 80, 40));
    assert!(!screen.contains("Nothing measured yet"), "{screen}");
    assert!(screen.contains("The original C"), "{screen}");
    assert!(
        screen.contains("not measured yet — Measure speed on this row measures"),
        "{screen}"
    );
    // The Rust's own CPU time, then its answer; the memory left out
    // for want of room.
    assert!(
        screen.contains("big-text    CPU 1.29 s · slower 6.2 % (5.6–6.8 %)"),
        "{screen}"
    );
}

/// Rows from different computers and compilers: the header points to
/// the rows once, and each row names its own (§3.11, build note 28).
#[test]
fn rows_from_other_computers_name_their_own() {
    use harness_core::perf::results as res;
    let app = app_of("targets/zopfli", "speed-computers");
    let app = write_speed_golden(&app);
    let root = app.config.target.clone();
    let path = res::program_path(&harness_core::perf::perf_dir(
        &harness_core::ledger::Ledger::new(&root),
    ));
    let mut program = res::read_program(&path).unwrap().unwrap();
    for r in &mut program.c_alone {
        r.inputs.computer.cpu = "Apple M1".into();
    }
    res::write_program(&path, &program).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    assert_eq!(app.speed.header.len(), 1);
    let header = &app.speed.header[0];
    assert!(
        header.starts_with("measured on 2 kinds of computer with 2 compilers — see each row"),
        "{header}"
    );
    assert_eq!(header.matches("see each row").count(), 1, "{header}");
    assert!(app
        .speed
        .row(&crate::speed::SideKey::C, "big-text")
        .unwrap()
        .measured_on
        .starts_with("measured on Apple M1, 15.6 24G84, with Apple clang"));
    app.select(Selection::Speed);
    app.focus = Focus::View;
    app.link = Some(0);
    let screen = text(&render(&mut app, 120, 60));
    assert!(
        screen.contains("measured on Apple M1, 15.6 24G84, with Apple clang version 17.0.0"),
        "{screen}"
    );
}

/// Every short form, at its longest, whole beside a 24-character
/// workload id within 54 columns; a last-try line wrapped whole under
/// its row, never cut mid-word.
#[test]
fn short_forms_fit_beside_the_longest_workload_id() {
    let app = app_of("targets/zopfli", "speed-widths");
    let app = write_speed_golden(&app);
    let mut row = app
        .speed
        .row(&crate::speed::SideKey::C, LONG_WORKLOAD)
        .unwrap()
        .clone();
    let column = LONG_WORKLOAD.len() + 2;
    for short in [
        "slower 12 % (10.1–14.6 %)",
        "faster 12 % (10.1–14.6 %)",
        "close call: ≈9.9 % slower",
        "probably slower ≈9.9 %",
        "about as fast · parallel",
        "slower 9.9 % · parallel",
        "can't tell: slow cores",
        "short run: can't tell",
        "too short · Rust 99× CPU",
        "no clear diff ±99 %",
        "CPU 12.4 s · 124 MB",
    ] {
        row.words.short = short.into();
        row.words.wide = short.into();
        let lines = speed_row_lines(&row, &speed::RowMark::None, column, 54, &[]);
        let first: String = lines[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(first, format!("  {LONG_WORKLOAD}  {short}"));
        assert!(width_of(&first) <= 54, "{first}");
        // The last try: whole, in rows of at most 54 columns.
        let rest: Vec<String> = lines[1..]
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(rest.iter().all(|l| width_of(l) <= 54), "{rest:?}");
        let joined = rest.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        assert_eq!(
            joined,
            "last try: the C ends or prints differently from one run to the next"
        );
    }
}

/// A measured row shows its own numbers in the C row's form, then its
/// answer: lz4's three rows as the person saw them (2026-11-29), with
/// and without memory, and in a narrow pane memory goes first, then the
/// CPU time, never the answer. An out-of-date row keeps its short form.
#[test]
fn a_measured_row_shows_its_numbers_beside_its_answer() {
    let app = app_of("targets/zopfli", "speed-numbers");
    let app = write_speed_golden(&app);
    let mut row = app
        .speed
        .row(&crate::speed::SideKey::C, "big-text")
        .unwrap()
        .clone();
    row.words.details.clear();
    row.workload = "hc12-big".into();
    let line = |row: &crate::speed::SpeedRow, width: usize| -> String {
        speed_row_lines(row, &speed::RowMark::None, "hc12-big".len() + 2, width, &[])[0]
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect()
    };
    let set = |row: &mut crate::speed::SpeedRow, numbers: &[&str], wide: &str, short: &str| {
        row.words.numbers = numbers.iter().map(|s| s.to_string()).collect();
        row.words.wide = wide.into();
        row.words.short = short.into();
    };
    set(
        &mut row,
        &["CPU 3.13 s", "7.10 MB"],
        "slower 35 % (34–36 %)",
        "slower 35 % (34–36 %)",
    );
    assert_eq!(
        line(&row, 80),
        "  hc12-big  CPU 3.13 s · 7.10 MB · slower 35 % (34–36 %)"
    );
    assert_eq!(
        line(&row, 46),
        "  hc12-big  CPU 3.13 s · slower 35 % (34–36 %)"
    );
    assert_eq!(line(&row, 45), "  hc12-big  slower 35 % (34–36 %)");
    set(
        &mut row,
        &["CPU 2.31 s", "6.93 MB"],
        "about as fast (0.4 % less time)",
        "about as fast",
    );
    assert_eq!(
        line(&row, 80),
        "  hc12-big  CPU 2.31 s · 6.93 MB · about as fast (0.4 % less time)"
    );
    assert_eq!(line(&row, 30), "  hc12-big  about as fast");
    row.workload = "hc9-big".into();
    set(
        &mut row,
        &["CPU 1.25 s"],
        "can't tell: ±2.2 %",
        "can't tell: ±2.2 %",
    );
    assert_eq!(
        line(&row, 80),
        "  hc9-big   CPU 1.25 s · can't tell: ±2.2 %"
    );
    // Out of date: today's words, the numbers left out.
    row.out_of_date = vec!["your workload changed".into()];
    assert_eq!(
        line(&row, 80),
        "  hc9-big   can't tell: ±2.2 % · out of date: your workload changed"
    );
    // The whole Speed view, from the stored rows: u001's slower row
    // gives the Rust's own CPU time and memory.
    let mut app = write_speed_results(&app, false);
    app.select(Selection::Speed);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen
            .contains("big-text    CPU 1.29 s against 1.22 s · 12.4 MB · slower 6.2 % (5.6–6.8 %)"),
        "{screen}"
    );
    // The C row as before.
    assert!(
        screen.contains("big-text    CPU 1.22 s · 12.4 MB"),
        "{screen}"
    );
}

/// While a measurement runs, the Next line says what is happening and
/// how far it is, in the count the tree's Speed row gives.
#[test]
fn the_next_line_while_measuring_says_how_far_it_is() {
    let app = app_of("targets/zopfli", "speed-measuring");
    let mut app = write_speed_results(&app, false);
    assert_eq!(app.speed.label(), "Speed (1 of 1)");
    app.speed.measuring = true;
    app.select(Selection::Speed);
    let speed_next = |app: &App| app.advice(&Selection::Speed).unwrap().text;
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.text,
        "measuring speed — 1 of 1 piece measured; rows appear as each finishes"
    );
    assert_eq!(next.action, None);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(
            "Next: Measuring speed — 1 of 1 piece measured; rows appear as each finishes"
        ),
        "{screen}"
    );
    assert!(!screen.contains("Nothing to do"), "{screen}");
    app.speed.group = crate::speed::Group::Units { measured: 2, of: 8 };
    assert_eq!(
        speed_next(&app),
        "measuring speed — 2 of 8 pieces measured; rows appear as each finishes"
    );
    app.speed.group = crate::speed::Group::NotYetRun;
    assert_eq!(
        speed_next(&app),
        "measuring speed — rows appear as each finishes"
    );
    // Done: the usual words again.
    app.speed.measuring = false;
    app.speed.group = crate::speed::Group::Units { measured: 1, of: 1 };
    assert!(!speed_next(&app).starts_with("measuring speed"));
}

/// Help's glossary has an entry for each can't-tell short form, each
/// with its own next step (more runs only where they can settle it).
#[test]
fn the_glossary_names_each_kind_of_cant_tell() {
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
    for (short, next) in [
        ("can't tell: ±", "measure again with 31 runs"),
        ("can't tell: slow cores", "may have been busy"),
        ("can't tell: too few", "measure again"),
        (
            "short run: can't tell",
            "use a bigger input; more runs will not settle it",
        ),
        ("no clear diff ±", "31 runs found no difference"),
    ] {
        let line = help
            .lines()
            .find(|l| l.trim_start().starts_with(short))
            .unwrap_or_else(|| panic!("{short}: {help}"));
        assert!(line.contains(next), "{line}");
    }
    assert!(help.contains("at least 95 % sure"), "{help}");
    assert!(!help.contains("surely"), "{help}");
}

/// A unit the program as it stands left out with its crate's digest
/// (its own link failed) is judged by that crate — hashed even with no
/// results file of its own, as after an as-it-stands-only measure.
#[test]
fn a_unit_left_out_is_judged_by_its_own_crate() {
    use harness_core::perf::results::{self as res, LeftOut};
    let app = app_of("targets/zopfli", "speed-left-out");
    let app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    let id = "u001-katajainen";
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    for r in &mut program.as_it_stands {
        let held = r.inputs.units.take().unwrap();
        r.inputs.units = Some(Vec::new());
        r.inputs.left_out.as_mut().unwrap().push(LeftOut {
            id: id.into(),
            crate_digest: held[0].crate_digest.clone(),
            reason: "does-not-link".into(),
        });
    }
    res::write_program(&path, &program).unwrap();
    std::fs::remove_file(res::unit_path(&perf, id)).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert!(app.snapshot.perf.crates.contains_key(id));
    for r in &app.speed.program_rows {
        assert!(r.out_of_date.is_empty(), "{:?}", r.out_of_date);
    }
}

/// The inputs the cockpit hashes (§3.11): never while a perf run holds
/// the lock — the holder read inside `Snapshot::load` —, "can't check"
/// past the load's budget, and perf's own words for an input it refuses
/// (the target still opens).
#[test]
fn the_cockpit_hashes_no_input_while_measuring_and_says_what_it_cannot_check() {
    use crate::perfread::InputNow;
    use crate::speed::SideKey;
    let app = app_of("targets/zopfli", "speed-inputs");
    let app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    let lock = harness_core::ledger::Ledger::new(&root).lock_path();
    let holder = |command: &str| {
        format!(
            "{{\"pid\":{},\"command\":\"{command}\",\"started\":\"2026-09-25T00:00:00Z\"}}\n",
            std::process::id()
        )
    };
    let big = |app: &App| app.speed.row(&SideKey::C, "big-text").unwrap().clone();
    std::fs::write(
        &lock,
        holder(&format!("{} --target .", harness_core::perf::PERF_RUN_LOCK)),
    )
    .unwrap();
    std::fs::write(root.join("bench/big.txt"), "changed while measuring").unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    assert!(app.snapshot.perf.measuring);
    assert_eq!(
        app.snapshot.perf.inputs["big-text"],
        InputNow::WhileMeasuring
    );
    assert!(
        matches!(app.snapshot.perf.inputs["many-small"], InputNow::Digest(_)),
        "unchanged: its cached digest"
    );
    assert_eq!(big(&app).out_of_date, ["can't check while measuring"]);
    assert_eq!(big(&app).out_of_date_tokens, ["measuring"]);
    app.select(Selection::Speed);
    // Said once, on the Next line.
    let wide = text(&render(&mut app, 200, 40));
    assert!(wide.contains("Next: Measuring speed — "), "{wide}");
    assert_eq!(wide.matches("rows appear as each").count(), 1, "{wide}");
    let screen = text(&render(&mut app, 80, 40));
    assert!(
        !screen.contains("The harness is measuring speed now"),
        "{screen}"
    );
    // The summary says what runs in the screen's words, never the
    // command.
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 120, 60));
    let busy: Vec<&str> = screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim())
        .filter(|l| l.starts_with("Busy:"))
        .collect();
    assert_eq!(busy, ["Busy: measuring speed"], "{screen}");
    assert!(
        !screen.contains('`') && !screen.contains("perf run"),
        "{screen}"
    );
    // Another writer is no perf run: the input is hashed.
    std::fs::write(&lock, holder("verify u001-katajainen")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert!(!app.snapshot.perf.measuring);
    assert_eq!(big(&app).out_of_date_tokens, ["workload"]);
    std::fs::remove_file(&lock).unwrap();
    // Past the load's budget: "can't check", the row's digest kept.
    let mut snapshot = app.snapshot.clone();
    snapshot
        .perf
        .inputs
        .insert("big-text".into(), InputNow::TooLarge);
    let model = crate::speed::build(&snapshot);
    let row = model.row(&SideKey::C, "big-text").unwrap();
    assert_eq!(
        row.out_of_date,
        ["can't check: inputs too large to hash here"]
    );
    assert_eq!(row.out_of_date_tokens, ["too-large"]);
    // An input perf refuses (over 64 MiB): its words, unread; the
    // target opens.
    std::fs::File::create(root.join("bench/huge.bin"))
        .unwrap()
        .set_len(harness_core::perf::workloads::MAX_INPUT_BYTES + 1)
        .unwrap();
    let workloads =
        harness_core::perf::workloads::workloads_path(&harness_core::ledger::Ledger::new(&root));
    let text = std::fs::read_to_string(&workloads).unwrap();
    std::fs::write(&workloads, text.replace("bench/big.txt", "bench/huge.bin")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(
        big(&app).out_of_date,
        ["bench/huge.bin is over 64 MiB — use a smaller input"]
    );
    assert_eq!(big(&app).out_of_date_tokens, ["input-unusable"]);
}

/// Day one (§3.6): the C alone measured before a plan is judged as any
/// row is; without facts only the C (and the units the program as it
/// stands holds) go unchecked, and the header says so.
#[test]
fn the_c_alone_is_judged_before_a_plan() {
    use crate::speed::SideKey;
    let app = app_of("targets/zopfli", "speed-day-one");
    let app = write_speed_results(&app, false);
    let root = app.config.target.clone();
    std::fs::remove_file(root.join("migration/plan.toml")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(
        app.snapshot.note.as_deref(),
        Some(crate::model::no_plan("migration").as_str())
    );
    let big = |app: &App| app.speed.row(&SideKey::C, "big-text").unwrap().clone();
    assert!(
        big(&app).out_of_date.is_empty(),
        "{:?}",
        big(&app).out_of_date
    );
    std::fs::write(root.join("bench/big.txt"), "another input").unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(big(&app).out_of_date, ["your workload changed"]);
    // Without facts: the C cannot be hashed here; the rest is judged.
    std::fs::remove_file(root.join("migration/facts.jsonl")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(big(&app).out_of_date_tokens, ["workload"]);
    assert!(
        app.speed
            .header
            .iter()
            // The program as it stands is stored too: its held units
            // are not checked either, said in the same line.
            .any(|h| h
                == "the C and the pieces the program as it stands holds are not checked \
                        here: not scanned — Scan the project"),
        "{:?}",
        app.speed.header
    );
}

/// Measure is greyed in the words `perf run` refuses with: the
/// workloads file's state (§3.1), an interrupted Accept (§3.2), and the
/// program as it stands's 31 runs with one measurable unit (§3.10).
#[test]
fn measure_is_greyed_with_perfs_own_words() {
    use harness_core::perf::results as res;
    use harness_core::perf::workloads::{self as wl, WorkloadsState};
    if !cfg!(target_os = "macos") {
        return; // greyed "macOS only" first.
    }
    let greyed = |app: &mut App, sel: Selection, label: &str| -> Option<String> {
        app.select(sel);
        app.menu_items()
            .into_iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("{label}"))
            .greyed
    };
    let mut app = app_of("targets/zopfli", "speed-greyed");
    let root = app.config.target.clone();
    assert_eq!(
        greyed(&mut app, Selection::Speed, "Measure speed"),
        WorkloadsState::NoFile.cockpit_blocker("migration")
    );
    let dir = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("workloads.toml"), wl::STARTER).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    assert_eq!(
        greyed(&mut app, Selection::Speed, "Measure speed"),
        WorkloadsState::NoWorkload.blocker("migration")
    );
    std::fs::write(
        dir.join("workloads.toml"),
        "schema_version = 1\n[[workload]]\nid = \"w\"\nruns = 99\n",
    )
    .unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    let words = greyed(&mut app, Selection::Speed, "Measure speed").unwrap();
    assert_eq!(
        Some(words.clone()),
        wl::load(&harness_core::ledger::Ledger::new(&root))
            .unwrap()
            .cockpit_blocker("migration")
    );
    assert!(
        words.contains("workloads.toml line 4, column")
            && words.ends_with("— fix it, or Edit the workloads file"),
        "{words}"
    );
    // An interrupted Accept: perf's own words for it.
    write_speed_results(&app, false);
    let id = "u001-katajainen";
    let marker = root
        .join("migration/units")
        .join(id)
        .join(".promote-a-1234");
    std::fs::create_dir_all(&marker).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    assert_eq!(
        greyed(
            &mut app,
            Selection::Unit(id.into()),
            "Measure this piece's speed"
        )
        .as_deref(),
        Some(
            "an Accept of a-1234 was interrupted — Re-check with the judge to finish or undo \
                 it; Measure does not"
        )
    );
    std::fs::remove_dir(&marker).unwrap();
    // The program as it stands asks for 31 runs, but only one unit is
    // measurable: perf would build everything, then refuse.
    let path = res::program_path(&dir);
    let mut program = res::read_program(&path).unwrap().unwrap();
    for (i, r) in program.as_it_stands[0]
        .other
        .as_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        let f = if i % 2 == 0 { 0.88 } else { 1.14 };
        r.cycles = Some((3.9e9 * f) as u64);
        r.p_cycles = r.cycles;
    }
    res::write_program(&path, &program).unwrap();
    let mut app = crate::app::tests::app_of_path(&root);
    assert_eq!(app.speed.measurable, [id]);
    assert_eq!(
        app.speed.more_runs(&crate::speed::SideKey::AsItStands),
        ["big-text"]
    );
    assert_eq!(
        greyed(
            &mut app,
            Selection::Speed,
            "Measure the program as it stands again with 31 runs"
        )
        .as_deref(),
        Some(
            "the program as it stands needs two verified pieces — with one, that piece's own \
                 row measures the same program"
        )
    );
}
