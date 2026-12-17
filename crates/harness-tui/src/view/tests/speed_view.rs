//! The Speed view: at 54 columns, its groups and their workloads, the chat's
//! workloads proposal, a C row measured on a busy computer, the speed menus'
//! commands and the group's state.

use super::*;

/// The same block on the Speed view, for a workloads proposal.
#[test]
fn the_speed_view_shows_the_chats_workloads_proposal() {
    let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "wl-proposed");
    app.select(Selection::Speed);
    propose(
        &app,
        true,
        "# The chat's proposal for your workloads file.\n\nschema_version = 1\n\n\
             # A long text, timed whole.\n[[workload]]\nid = \"big\"\n\
             args = [\"-c\", \"{input}\"]\ninput = \"src/zopfli/deflate.c\"\n",
    );
    let screen = text(&render(&mut app, 160, 40));
    for line in [
        "The chat's proposal (1 workload) — migration/perf/workloads.proposed.toml",
        "  big: A long text, timed whole.",
        "Enter: Write your workloads file — opens it in your editor to change and save",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    assert_eq!(
        app.proposal_hint(crate::app::features_edit::DraftKind::Workloads)
            .as_deref(),
        Some("The chat proposed 1 workload; Write your workloads file opens them as your draft.")
    );
}

#[test]
fn the_speed_view_at_54_columns() {
    let app = app_of("targets/zopfli", "speed-view");
    let mut app = write_speed_golden(&app);
    assert!(
        app.snapshot.perf.units.values().all(Result::is_ok),
        "{:?}",
        app.snapshot.perf.units
    );
    assert!(
        matches!(app.snapshot.perf.program, Ok(Some(_))),
        "{:?}",
        app.snapshot.perf.program
    );
    app.select(Selection::Speed);
    let buffer = render(&mut app, 80, 40);
    golden("speed-54.txt", &app, &buffer);
    let screen = text(&buffer);
    // The 24-character id whole, its short forms whole beside it at
    // column 2 + 26, the last try under its row, the header's compilers.
    let view: Vec<&str> = screen.lines().filter_map(|l| l.split('│').nth(3)).collect();
    for (short, at) in [("CPU 12.4 s · 124 MB", 0), ("slower 6.2 % · parallel", 1)] {
        let line = view
            .iter()
            .filter(|l| l.starts_with(&format!("  {LONG_WORKLOAD}  ")))
            .nth(at)
            .unwrap_or_else(|| panic!("{screen}"));
        assert_eq!(line.trim_end(), format!("  {LONG_WORKLOAD}  {short}"));
    }
    let c = view
        .iter()
        .position(|l| l.starts_with(&format!("  {LONG_WORKLOAD}  CPU")))
        .unwrap();
    assert!(
        view[c + 1].starts_with("    last try: the C ends or prints"),
        "{screen}"
    );
    assert!(
        view.iter()
            .any(|l| l.contains("with 2 compilers — see each row")),
        "{screen}"
    );
    // The focused row's full sentence below the list, and the computer
    // and compilers it records.
    app.focus = Focus::View;
    app.link = Some(6);
    let screen = text(&render(&mut app, 160, 60));
    assert!(
        screen.contains("u001-katajainen on big-text — slower"),
        "{screen}"
    );
    assert!(
        screen.contains("measured on Apple M3, 15.6 24G84, with rustc 1.94.1"),
        "{screen}"
    );
    // The unit's header and the project summary.
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Speed: slower 6.2 % on big-text"),
        "{screen}"
    );
    assert!(
        screen.contains("(5.6–6.8 %) · 2 of 3 workloads"),
        "{screen}"
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Speed: 1 of 1 piece measured — 1 slower, 1 parallel — see Speed"),
        "{screen}"
    );
    let mut app = write_speed_results(&app, false);
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("(5.6–6.8 %) · 1 of 2 workloads"),
        "{screen}"
    );
    // Stale digests: every row says why, dimmed.
    let mut app = write_speed_results(&app, true);
    app.select(Selection::Speed);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(
            "slower 6.2 % (5.6–6.8 %) · out of date: your workload changed, the C changed"
        ),
        "{screen}"
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("· 1 out of date — see Speed"), "{screen}");
}

/// Every group lists its workloads in the workloads file's order (the
/// first live run: one piece read `hc9-big` then `hc12-big`, the next
/// the reverse), at 54 columns and wide; the pieces stay worst first
/// and a piece's header still names its worst row.
#[test]
fn every_group_lists_its_workloads_in_the_files_order() {
    let app = app_of("targets/zopfli", "speed-order");
    let mut app = write_speed_golden(&app);
    let file_order = ["big-text", "many-small", LONG_WORKLOAD];
    for width in [80u16, 160] {
        app.select(Selection::Speed);
        let screen = text(&render(&mut app, width, 40));
        let view: Vec<&str> = screen.lines().filter_map(|l| l.split('│').nth(3)).collect();
        // Each group's rows, under its heading, in the order shown.
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for l in &view {
            if let Some(w) = l
                .strip_prefix("  ")
                .and_then(|r| r.split_whitespace().next())
            {
                if !l.starts_with("    ") && file_order.contains(&w) {
                    if let Some(g) = groups.last_mut() {
                        g.1.push(w.to_string());
                    }
                    continue;
                }
            }
            if !l.starts_with(' ') && !l.trim().is_empty() {
                groups.push((l.trim().to_string(), Vec::new()));
            }
        }
        let mut seen = 0;
        for (heading, rows) in &groups {
            if rows.is_empty() {
                continue;
            }
            seen += 1;
            let want: Vec<&str> = file_order
                .iter()
                .copied()
                .filter(|w| rows.iter().any(|r| r == w))
                .collect();
            assert_eq!(rows, &want, "{width}: {heading}\n{screen}");
        }
        assert_eq!(seen, 3, "the C, as it stands, u001: {screen}");
        let u001: Vec<&String> = groups
            .iter()
            .find(|(h, _)| h == "u001-katajainen")
            .map(|(_, r)| r.iter().collect())
            .unwrap_or_else(|| panic!("{screen}"));
        assert_eq!(u001, ["big-text", "many-small", LONG_WORKLOAD], "{screen}");
    }
    // The piece's header names its worst row, as before.
    assert_eq!(
        app.speed
            .unit("u001-katajainen")
            .unwrap()
            .worst()
            .unwrap()
            .workload,
        "big-text"
    );
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Speed: slower 6.2 % on big-text"),
        "{screen}"
    );
}

/// [`write_speed_results`] with the C's row on big-text measured on a
/// busy computer: a fifth of each run's work on the slower cores, at
/// load 18.
fn write_busy_c(app: &App) -> App {
    use harness_core::perf::results as res;
    let app = write_speed_results(app, false);
    let root = app.config.target.clone();
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
    let path = res::program_path(&perf);
    let mut program = res::read_program(&path).unwrap().unwrap();
    let c = program
        .c_alone
        .iter_mut()
        .find(|r| r.workload == "big-text")
        .unwrap();
    for r in c.c.iter_mut().flatten() {
        r.p_instructions = r.instructions.map(|i| i / 5 * 4);
        r.load = Some(1800);
    }
    res::write_program(&path, &program).unwrap();
    crate::app::tests::app_of_path(&root)
}

/// The C's row measured on a busy computer (change of 2026-11-30): its
/// line ends with the mark in the attention colour, its full words say
/// why, and Speed's Next step names the workload; a quiet one says
/// none of it.
#[test]
fn a_c_row_measured_on_a_busy_computer_is_marked() {
    let app = app_of("targets/zopfli", "speed-busy");
    let quiet = write_speed_results(&app, false);
    assert!(quiet.speed.busy_c().is_empty());
    let next = quiet.advice(&Selection::Speed).unwrap();
    assert!(!next.text.contains("busy"), "{next:?}");
    let mut app = write_busy_c(&app);
    assert_eq!(app.speed.busy_c(), ["big-text"]);
    app.select(Selection::Speed);
    let buffer = render(&mut app, 160, 40);
    let screen = text(&buffer);
    assert!(
        screen.contains("big-text    CPU 1.22 s · 12.4 MB · measured on a busy computer"),
        "{screen}"
    );
    let y = (0..buffer.area.height)
        .find(|&y| {
            runs(&buffer, y)
                .iter()
                .any(|r| r.text.contains("12.4 MB · measured on a busy computer"))
        })
        .expect("the marked row");
    let run = runs(&buffer, y)
        .into_iter()
        .find(|r| r.text.contains("12.4 MB · measured on a busy computer"))
        .unwrap();
    assert_eq!(Some(run.fg), attention().fg, "the attention colour");
    // The many-small row is not marked, nor coloured.
    assert!(!screen.contains("many-small  too short · busy"), "{screen}");
    let next = app.advice(&Selection::Speed).unwrap();
    assert_eq!(
        next.line(),
        "Next: The C's time on big-text was measured on a busy computer — Measure the C again"
    );
    assert_eq!(next.action, Some(crate::menu::Action::Act(Act::MeasureC)));
    // The menu offers it, naming the workload; its command measures
    // only the C, only there; a quiet project offers no such item.
    let items = app.menu_items();
    let item = items
        .iter()
        .find(|i| i.label == "Measure the C again (big-text)")
        .unwrap_or_else(|| panic!("{items:?}"));
    if cfg!(target_os = "macos") {
        assert_eq!(item.greyed, None, "{item:?}");
        let p = item.pending.clone().unwrap();
        let argv = crate::app::tests::strs(&p.argv);
        assert_eq!(argv[argv.len() - 2..], ["--c-only", "--workload=big-text"]);
        let (title, body) = app.dialog_words(&p);
        assert_eq!(title, "Measure the C again?");
        assert_eq!(
            body[0],
            "Runs the C alone again on 1 workload (big-text) — the rows measured on a busy \
                 computer — 15 runs. No piece's Rust is built, and no other row changes."
        );
        assert!(body[1].starts_with("Takes about "), "{body:?}");
    }
    let mut quiet = quiet;
    quiet.select(Selection::Speed);
    assert!(
        !quiet
            .menu_items()
            .iter()
            .any(|i| i.label.starts_with("Measure the C again")),
        "quiet: not offered"
    );
    // The focused row's full words give the sentence.
    app.focus = Focus::View;
    app.link = Some(0);
    let screen = text(&render(&mut app, 200, 60));
    assert!(
        screen.contains(
            "measured while the computer was busy (load about 18 on 4 fast cores, about 20 % \
                 of the work on the slower cores)"
        ),
        "{screen}"
    );
}

#[test]
fn speed_menus_build_the_measure_commands() {
    use crate::speed::SideKey;
    let find = |items: &[crate::menu::Item], label: &str| {
        items.iter().find(|i| i.label.starts_with(label)).cloned()
    };
    let mut app = app_of("targets/zopfli", "speed-menu");
    app.select(Selection::Speed);
    let items = app.menu_items();
    assert!(
        find(&items, "Write your workloads file (in ").is_some(),
        "{items:?}"
    );
    let measure = find(&items, "Measure speed").expect("Measure speed");
    assert!(measure.greyed.is_some(), "no workloads file: {measure:?}");
    let mut app = write_speed_results(&app, false);
    app.select(Selection::Speed);
    let items = app.menu_items();
    assert!(
        find(&items, "Edit the workloads file (in ").is_some(),
        "{items:?}"
    );
    let measure = find(&items, "Measure speed").unwrap();
    if !cfg!(target_os = "macos") {
        assert!(
            measure
                .greyed
                .as_deref()
                .is_some_and(|g| g.contains("macOS only")),
            "{measure:?}"
        );
        return;
    }
    assert_eq!(measure.greyed, None, "{measure:?}");
    let p = measure.pending.unwrap();
    let target = format!("--target={}", app.config.target.display());
    assert_eq!(
        crate::app::tests::strs(&p.argv),
        [crate::app::tests::HARNESS, "--json", "perf", "run", &target]
    );
    assert!(
        find(&items, "Measure the program as it stands").is_none(),
        "one measurable piece: {items:?}"
    );
    let (_, short) = app.dialog_words(&p);
    assert!(short.len() <= 3, "{short:#?}");
    assert_eq!(short[0..2], app.act_words(&p).1[0..2]);
    let (title, body) = app.act_words(&p);
    assert_eq!(title, "Measure speed?");
    assert_eq!(
        body[0],
        "Runs your program on 2 workloads (big-text, many-small): the C alone, then the \
             program with each verified piece's Rust alone (u001-katajainen) — 15 runs a side."
    );
    assert!(
        body[1].starts_with("Takes about ") && body[1].contains("builds included"),
        "{body:?}"
    );
    assert!(
        body.iter().any(|l| l.starts_with("No check changes")),
        "{body:?}"
    );
    assert!(
        body.iter()
            .any(|l| l.starts_with("Keep the computer quiet")),
        "{body:?}"
    );
    // A unit: its own command; nothing asks for more runs yet.
    app.select(Selection::Unit("u001-katajainen".into()));
    let items = app.menu_items();
    let this = find(&items, "Measure this piece's speed").expect("on a verified piece");
    let argv = crate::app::tests::strs(&this.pending.unwrap().argv);
    assert_eq!(
        argv.last().map(String::as_str),
        Some("--unit=u001-katajainen")
    );
    assert!(find(&items, "Measure again with 31 runs").is_none());
    app.select(Selection::Unit("u-cache".into()));
    assert!(
        find(&app.menu_items(), "Measure this piece's speed").is_none(),
        "a piece still in C has no speed of its own"
    );
    // A row that cannot tell asks for 31 runs on its workload only.
    let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
    let path = harness_core::perf::results::unit_path(&perf, "u001-katajainen");
    let mut file = harness_core::perf::results::read_unit(&path, "u001-katajainen")
        .unwrap()
        .unwrap();
    for (i, r) in file.rows[0].other.as_mut().unwrap().iter_mut().enumerate() {
        let f = if i % 2 == 0 { 0.88 } else { 1.14 };
        r.cycles = Some((3.9e9 * f) as u64);
        r.p_cycles = r.cycles;
    }
    harness_core::perf::results::write_unit(&path, &file).unwrap();
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    let side = SideKey::Unit("u001-katajainen".into());
    assert_eq!(
        app.speed.more_runs(&side),
        ["big-text"],
        "{:?}",
        app.speed.unit("u001-katajainen")
    );
    app.select(Selection::Unit("u001-katajainen".into()));
    let items = app.menu_items();
    let more = find(
        &items,
        "Measure this piece's speed again with 31 runs (big-text)",
    )
    .expect("offered");
    let p = more.pending.unwrap();
    let argv = crate::app::tests::strs(&p.argv);
    assert_eq!(
        argv[5..],
        ["--unit=u001-katajainen", "--workload=big-text", "--runs=31"]
    );
    let (title, body) = app.dialog_words(&p);
    assert_eq!(title, "Measure u001-katajainen's speed again with 31 runs?");
    assert!(body[0].contains("on 1 workload (big-text)"), "{body:?}");
}

#[test]
fn the_speed_group_says_its_state() {
    let mut app = app_of("targets/zopfli", "speed-states");
    assert_eq!(app.speed.label(), "Speed — not set up");
    app.select(Selection::Speed);
    let screen = text(&render(&mut app, 80, 40));
    assert!(screen.contains("Next: No workloads file yet"), "{screen}");
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        !screen.contains("Speed:"),
        "no workloads file, no line: {screen}"
    );
    let dir = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("workloads.toml"),
        harness_core::perf::workloads::STARTER,
    )
    .unwrap();
    let app = crate::app::tests::app_of_path(&app.config.target);
    assert_eq!(app.speed.label(), "Speed (no workload)");
    std::fs::write(
        dir.join("workloads.toml"),
        "schema_version = 1\n[[workload]]\nid = \"W\"\n",
    )
    .unwrap();
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    assert_eq!(app.speed.label(), "Speed (file error)");
    assert_eq!(
        app.node_label(&Selection::Speed),
        ("⚠", "error".to_string())
    );
    app.select(Selection::Speed);
    let screen = text(&render(&mut app, 80, 40));
    assert!(
        screen.contains("workloads.toml line 3, column 6:"),
        "{screen}"
    );
    std::fs::write(
        dir.join("workloads.toml"),
        "schema_version = 1\n[[workload]]\nid = \"w\"\nargs = [\"-h\"]\n",
    )
    .unwrap();
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    assert_eq!(app.speed.label(), "Speed (not yet run)");
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Speed: not measured yet — see Speed"),
        "{screen}"
    );
}
