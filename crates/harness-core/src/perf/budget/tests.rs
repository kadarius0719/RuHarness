use super::super::results::{Compilers, Computer, CrateDigest, LeftOut, RowInputs, Run};
use super::*;

fn digest(c: char) -> String {
    format!("blake3:{}", c.to_string().repeat(64))
}

/// A run of one side: `cycles` (and CPU time from them), with
/// performance-core counts `p_share` of the cycles and `p_ins` of the
/// instructions.
fn run(cycles: f64, p_share: f64, p_ins: f64) -> Run {
    let c = cycles.round() as u64;
    Run {
        instructions: Some(4_000_000_000),
        cycles: Some(c),
        cpu_us: Some((cycles / 3_200.0) as u64),
        wall_us: Some((cycles / 3_200.0) as u64 + 5_000),
        memory: Some(12_400_000),
        p_instructions: Some((4_000_000_000.0 * p_ins) as u64),
        p_cycles: Some((cycles * p_share) as u64),
        load: Some(250),
        end: "exit 0".into(),
        ..Run::default()
    }
}

/// A measured row on `workload`: the other side `k` times the C, 15 runs,
/// the C's runs spread by 0.1 % a run, so the interval is about ±0.7 %
/// around the estimate.
fn measured(workload: &str, k: f64) -> Row {
    let c: Vec<Run> = (0..15)
        .map(|i| run(3.2e9 * (1.0 + 0.001 * i as f64), 1.0, 1.0))
        .collect();
    let o: Vec<Run> = c
        .iter()
        .map(|r| run(r.cycles.unwrap() as f64 * k, 1.0, 1.0))
        .collect();
    row(workload, c, o, "macos-v6-pnorm")
}

fn row(workload: &str, c: Vec<Run>, o: Vec<Run>, metric: &str) -> Row {
    Row {
        workload: workload.into(),
        outcome: "measured".into(),
        short: Some(false),
        runs: Some(c.len() as u32),
        platform_metrics: Some(metric.into()),
        inputs: RowInputs {
            workload: digest('a'),
            program: digest('b'),
            crates: None,
            replaces: None,
            program_name: "tool".into(),
            units: None,
            left_out: None,
            recipe: super::super::PERF_RECIPE.into(),
            launcher: super::super::PERF_LAUNCHER.into(),
            computer: Computer {
                os: "15.6".into(),
                build: "24G84".into(),
                arch: "arm64".into(),
                cpu: "Apple M3".into(),
                two_kinds: true,
                fast_cores: 8,
            },
            compilers: Compilers {
                cc: "cc".into(),
                rustc: Some("rustc 1.94.1".into()),
            },
        },
        c: Some(c),
        other: Some(o),
        std: Some(true),
        fat_lto: None,
        profile: None,
        step1: None,
        failed_run: None,
        setup: None,
        first_difference: None,
        found_before: None,
        last_try: None,
    }
}

/// `measured(workload, k)` as `unit`'s row, its crate `d`.
fn unit_row(unit: &str, workload: &str, k: f64, d: char) -> Row {
    let mut r = measured(workload, k);
    r.inputs.crates = Some(vec![CrateDigest {
        id: unit.into(),
        digest: digest(d),
    }]);
    r
}

fn now(row: &Row) -> RowNow<'_> {
    RowNow {
        row,
        out_of_date: Vec::new(),
    }
}

fn stale(row: &Row) -> RowNow<'_> {
    RowNow {
        row,
        out_of_date: vec!["u-a's Rust changed since".into()],
    }
}

fn band_of(ends: &[(f64, f64)], share: bool) -> Band {
    Band {
        figure: Figure {
            estimate: (ends[0].0 + ends[0].1) / 2.0,
            low: ends[0].0,
            high: ends[0].1,
        },
        ends: ends.to_vec(),
        runs: 15,
        slow_cores: share.then_some((12, 30)),
    }
}

fn budget(percent: Option<u32>) -> Budget {
    Budget {
        percent,
        accepted: Vec::new(),
    }
}

fn accepted(unit: &str, d: char, high: &[(&str, u32)]) -> Accepted {
    Accepted {
        unit: unit.into(),
        crate_digest: digest(d),
        on: "2026-11-30".into(),
        high: high.iter().map(|(w, n)| (w.to_string(), *n)).collect(),
    }
}

// ---- The smallest budget and the reader ---------------------------------

#[test]
fn the_smallest_budget_is_the_time_margin() {
    assert_eq!(MIN_BUDGET_PERCENT as f64, TIME_MARGIN);
    assert_eq!(
        check_percent(1).unwrap_err(),
        "the smallest budget is 2 %: under that, Speed already reads the Rust as about as fast \
         as the C"
    );
    assert_eq!(check_percent(2), Ok(2));
    assert_eq!(check_percent(1000), Ok(1000));
    assert!(check_percent(1001)
        .unwrap_err()
        .contains("the largest budget is 1000 %"));
    assert!(check_percent(-5).is_err());
}

#[test]
fn the_file_round_trips_in_its_one_shape() {
    let mut b = Budget {
        percent: Some(20),
        accepted: Vec::new(),
    };
    b.accept(accepted(
        "u-lz4hc",
        'c',
        &[("hc9-big", 20), ("hc12-big", 11)],
    ));
    b.accept(accepted("u-a", 'd', &[("w", 5)]));
    let text = render(&b);
    assert_eq!(
        text,
        format!(
            "schema_version = 1\npercent = 20\n\n[[accepted]]\nunit = \"u-a\"\ncrate = \"{}\"\n\
             on = \"2026-11-30\"\n[accepted.high]\nw = 5\n\n[[accepted]]\nunit = \"u-lz4hc\"\n\
             crate = \"{}\"\non = \"2026-11-30\"\n[accepted.high]\nhc12-big = 11\nhc9-big = 20\n",
            digest('d'),
            digest('c')
        )
    );
    assert_eq!(parse(&text).unwrap(), b);
    // Re-accepting replaces; undoing removes.
    b.accept(accepted("u-a", 'e', &[("w", 7)]));
    assert_eq!(b.accepted.len(), 2);
    assert_eq!(b.accepted("u-a").unwrap().crate_digest, digest('e'));
    assert!(b.unaccept("u-a"));
    assert!(!b.unaccept("u-a"));
    // No budget, nothing accepted: only the version.
    assert_eq!(render(&Budget::default()), "schema_version = 1\n");
    assert!(Budget::default().is_empty());

    let dir = std::env::temp_dir().join(format!("ruharness-budget-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = budget_path(&dir);
    assert_eq!(read_budget(&path).unwrap(), None, "no file: no budget");
    write_budget(&path, &b).unwrap();
    assert_eq!(read_budget(&path).unwrap(), Some(b.clone()));
    // A link is refused.
    let link = dir.join("link.toml");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(read_budget(&link).is_err());
    // A newer file asks for a newer harness.
    std::fs::write(&path, "schema_version = 2\nnew = 1\n").unwrap();
    assert!(matches!(
        read_budget(&path),
        Err(Error::SchemaTooNew { found: 2, .. })
    ));
    // A broken rule names the file and the way out.
    std::fs::write(&path, "schema_version = 1\npercent = 1\n").unwrap();
    let e = read_budget(&path).unwrap_err().to_string();
    assert!(
        e.contains("budget.toml: percent 1: the smallest budget is 2 %"),
        "{e}"
    );
    assert!(e.contains("remove it to start again"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_reader_refuses_each_broken_rule_in_a_sentence() {
    let d = digest('c');
    let entry = |body: &str| format!("schema_version = 1\n[[accepted]]\n{body}");
    let good =
        format!("unit = \"u-a\"\ncrate = \"{d}\"\non = \"2026-11-30\"\n[accepted.high]\nw = 5\n");
    assert!(parse(&entry(&good)).is_ok());
    let cases: Vec<(String, &str)> = vec![
        ("percent = 20\n".into(), "`schema_version = 1` is missing"),
        (
            "schema_version = \"1\"\n".into(),
            "schema_version must be 1",
        ),
        (
            "schema_version = 1\nbudget = 20\n".into(),
            "unknown key \"budget\"",
        ),
        (
            "schema_version = 1\npercent = 2.5\n".into(),
            "percent must be a whole number",
        ),
        (
            "schema_version = 1\npercent = 1\n".into(),
            "the smallest budget is 2 %",
        ),
        (
            "schema_version = 1\naccepted = 3\n".into(),
            "[[accepted]] tables",
        ),
        ("not toml [".into(), "not valid TOML"),
        (
            entry(&good.replace("unit = \"u-a\"", "unit = \"../x\"")),
            "is not a piece's id",
        ),
        (
            entry(&good.replace("unit = \"u-a\"\n", "")),
            "`unit` is missing",
        ),
        (
            entry(&good.replace("unit = \"u-a\"", "unit = 3")),
            "`unit` must be a string",
        ),
        (
            entry(&good.replace(&d, "blake3:zz")),
            "`crate` must be the digest",
        ),
        (
            entry(&good.replace("2026-11-30", "30/11/2026")),
            "`on` must be a date",
        ),
        (
            entry(&good.replace("w = 5", "w = 1")),
            "the percent on w must be 2 to 100000",
        ),
        (
            entry(&good.replace("w = 5", "w = \"5\"")),
            "must be a whole number",
        ),
        (
            entry(&good.replace("w = 5", "\"W!\" = 5")),
            "is not a workload id",
        ),
        (
            entry(&good.replace("w = 5\n", "")),
            "`high` names no workload",
        ),
        (
            entry(&format!("{good}extra = 1\n").replace(
                "[accepted.high]\nw = 5\nextra = 1\n",
                "extra = 1\n[accepted.high]\nw = 5\n",
            )),
            "unknown key \"extra\"",
        ),
        (
            format!("{}[[accepted]]\n{good}", entry(&good)),
            "the piece \"u-a\" is accepted twice",
        ),
    ];
    for (text, says) in cases {
        match parse(&text) {
            Err(ParseError::Rule(why)) => assert!(why.contains(says), "{text:?}: {why}"),
            other => panic!("{text:?}: {other:?}"),
        }
    }
    assert_eq!(
        parse("schema_version = 3\n"),
        Err(ParseError::TooNew(3)),
        "a newer file first, whatever its keys"
    );
}

// ---- The readings -------------------------------------------------------

#[test]
fn a_reading_at_and_around_the_budget() {
    let b = 10.0;
    let read = |lo: f64, hi: f64| read_band(&band_of(&[(lo, hi)], false), b);
    assert_eq!(read(10.01, 12.0), Reading::Over, "the low end just above");
    assert_eq!(
        read(10.0, 12.0),
        Reading::NotSure,
        "the low end on the budget"
    );
    assert_eq!(read(8.0, 10.0), Reading::Within, "the high end exactly at");
    assert_eq!(
        read(8.0, 10.01),
        Reading::NotSure,
        "the high end just above"
    );
    assert_eq!(read(9.0, 11.0), Reading::NotSure, "straddling");
    assert_eq!(read(-3.0, 4.0), Reading::Within, "an interval holding 0");
}

#[test]
fn a_share_rule_reading_needs_both_measures() {
    let b = 10.0;
    let read = |ends: &[(f64, f64)]| read_band(&band_of(ends, true), b);
    assert_eq!(read(&[(11.0, 12.0), (10.5, 13.0)]), Reading::Over);
    assert_eq!(read(&[(11.0, 12.0), (9.0, 13.0)]), Reading::NotSure);
    assert_eq!(read(&[(8.0, 9.0), (9.0, 10.0)]), Reading::Within);
    assert_eq!(read(&[(8.0, 9.0), (9.0, 10.5)]), Reading::NotSure);
    assert_eq!(
        read(&[(11.0, 12.0), (8.0, 9.5)]),
        Reading::NotJudged(Unjudged::Disagree { slow: 12, of: 30 })
    );
    // On a row: raw and normalised cycles from the same runs.
    let share = |k: f64, m: f64| {
        let c: Vec<Run> = (0..15)
            .map(|i| run(3.2e9 * (1.0 + 0.001 * i as f64), 0.4, 0.4))
            .collect();
        let o: Vec<Run> = c
            .iter()
            .map(|r| run(r.cycles.unwrap() as f64 * k, 0.4, 0.4 * m))
            .collect();
        row("w", c, o, "macos-v6-share")
    };
    // Both measures 20 % slower.
    assert_eq!(judge(&share(1.2, 1.0), b, &[]).reading, Reading::Over);
    // Raw 20 % slower, normalised about the same: they disagree.
    assert_eq!(
        judge(&share(1.2, 1.2), b, &[]).reading,
        Reading::NotJudged(Unjudged::Disagree { slow: 30, of: 30 })
    );
    // No normalised value at all: slow cores.
    let mut none = share(1.2, 1.0);
    for r in none.c.iter_mut().flatten() {
        r.p_cycles = Some(0);
    }
    assert_eq!(
        judge(&none, b, &[]).reading,
        Reading::NotJudged(Unjudged::SlowCores { slow: 30, of: 30 })
    );
}

#[test]
fn a_row_with_no_usable_interval_or_out_of_date_is_not_judged() {
    let r = measured("w", 1.2);
    assert_eq!(judge(&r, 10.0, &[]).reading, Reading::Over);
    let why = vec!["the C changed".to_string()];
    assert_eq!(
        judge(&r, 10.0, &why).reading,
        Reading::NotJudged(Unjudged::OutOfDate(why.clone())),
        "a stale row is never judged"
    );
    let mut short = r.clone();
    short.short = Some(true);
    assert_eq!(
        judge(&short, 10.0, &[]).reading,
        Reading::NotJudged(Unjudged::ShortRun)
    );
    let mut few = r.clone();
    for run in few.other.iter_mut().flatten() {
        run.cycles = None;
        run.p_cycles = None;
    }
    few.platform_metrics = Some("macos-v6-cycles".into());
    assert_eq!(
        judge(&few, 10.0, &[]).reading,
        Reading::NotJudged(Unjudged::TooFew)
    );
    let mut differs = r.clone();
    differs.outcome = "behaves-differently".into();
    assert_eq!(
        judge(&differs, 10.0, &[]).reading,
        Reading::NotJudged(Unjudged::Outcome("behaves-differently".into()))
    );
    assert_eq!(
        Unjudged::Outcome("behaves-differently".into()).words(),
        "it behaves differently from the C"
    );
}

#[test]
fn a_shown_end_never_sits_on_the_budget_from_the_wrong_side() {
    let f = |estimate, low, high| Figure {
        estimate,
        low,
        high,
    };
    assert_eq!(
        figure_words(&f(11.0, 10.004, 12.0), 10.0),
        "11 %, 10.01–12 %"
    );
    assert_eq!(figure_words(&f(9.0, 8.0, 9.996), 10.0), "9.0 %, 8.0–9.99 %");
    assert_eq!(figure_words(&f(9.0, 8.0, 10.0), 10.0), "9.0 %, 8.0–10 %");
    assert_eq!(figure_words(&f(19.0, 17.2, 20.4), 10.0), "19 %, 17–20 %");
    assert_eq!(
        figure_words(&f(270.0, 250.0, 290.0), 150.0),
        "3.7× as slow, 3.5–3.9×"
    );
    assert_eq!(
        figure_words(&f(260.0, 149.99, 290.0), 150.0),
        "3.6× as slow, 2.49–3.9×"
    );
    assert_eq!(
        figure_words(&f(-10.0, -12.0, -8.1), 10.0),
        "10 % faster, 8.1–12 % less time"
    );
    assert_eq!(
        figure_words(&f(0.5, -3.0, 4.0), 10.0),
        "0.5 %, -3.0 to 4.0 %"
    );
    // A row's own answer against the same boundary (the cockpit's Speed
    // rows): the low end just above the budget never shows on it.
    assert_eq!(
        slower_row_words(10.8, 10.04, 11.4, 10.0),
        "slower 11 % (10.04–11 %)"
    );
    // The high end exactly at the budget is within it: shown on it.
    assert_eq!(
        slower_row_words(9.0, 8.0, 10.0, 10.0),
        "slower 9.0 % (8.0–10 %)"
    );
    // The high end just under it never shows on it either.
    assert_eq!(
        slower_row_words(9.0, 8.0, 9.996, 10.0),
        "slower 9.0 % (8.0–9.99 %)"
    );
    // Both ends straddling it, each a hair away: each on its own side.
    assert_eq!(
        slower_row_words(10.0, 9.97, 10.02, 10.0),
        "slower 10 % (9.97–10.02 %)"
    );
    // The estimate a hair past it: on its own side too.
    assert_eq!(
        slower_row_words(10.3, 10.04, 10.45, 10.0),
        "slower 10.30 % (10.04–10.45 %)"
    );
    // Far from the budget: the row's own words, the 2 % line still kept.
    assert_eq!(
        slower_row_words(6.2, 5.6, 6.8, 10.0),
        "slower 6.2 % (5.6–6.8 %)"
    );
    assert_eq!(
        slower_row_words(3.0, 2.04, 4.0, 10.0),
        "slower 3.0 % (2.04–4.0 %)"
    );
    // From 100 % slower: the ratio, never on the budget from the wrong side.
    assert_eq!(slower_row_words(140.0, 130.0, 150.0, 10.0), "2.4× as slow");
    assert_eq!(
        slower_row_words(200.3, 190.0, 210.0, 200.0),
        "3.01× as slow"
    );
    // Over 100 %, the budget too reads "N× as slow".
    assert_eq!(amount(200), "3× as slow");
    assert_eq!(amount(250), "3.5× as slow");
    assert_eq!(amount(100), "100 %");
    assert_eq!(
        budget_line(Some(250)),
        "budget: up to 3.5× as slow as the C"
    );
    assert_eq!(
        budget_line(Some(20)),
        "budget: up to 20 % slower than the C"
    );
    assert_eq!(
        budget_line(None),
        "no speed budget set — every slower piece is shown"
    );
}

// ---- The whole program --------------------------------------------------

fn program<'a>(
    workloads: &[&'a str],
    as_it_stands: Vec<RowNow<'a>>,
    units: Vec<UnitNow<'a>>,
) -> ProgramNow<'a> {
    ProgramNow {
        workloads: workloads.to_vec(),
        as_it_stands,
        units,
        measurable: None,
    }
}

#[test]
fn over_the_budget_names_who_costs_it_and_raises_it() {
    let stands = measured("w", 1.2);
    let a = unit_row("u-a", "w", 1.2, 'a');
    let b = unit_row("u-b", "w", 1.01, 'b');
    let da = digest('a');
    let p = program(
        &["w"],
        vec![now(&stands)],
        vec![
            UnitNow {
                id: "u-a",
                rows: vec![now(&a)],
                crate_now: Some(&da),
            },
            UnitNow {
                id: "u-b",
                rows: vec![now(&b)],
                crate_now: None,
            },
        ],
    );
    let got = assess(&p, &budget(Some(10)));
    assert_eq!(got.workloads.len(), 1);
    let w = &got.workloads[0];
    assert_eq!(w.reading, Reading::Over);
    assert_eq!(w.source, Source::AsItStands);
    assert_eq!(w.costs.len(), 1, "u-b is not surely slower: {:?}", w.costs);
    assert_eq!(w.costs[0].unit, "u-a");
    let line = reading_line(w, 10, None);
    assert!(
        line.starts_with("w: over your budget of 10 % (20 %, "),
        "{line}"
    );
    assert!(line.ends_with(" — u-a costs it"), "{line}");
    assert_eq!(got.units.len(), 1);
    assert_eq!(got.units[0].standing, Standing::Raised);
    assert_eq!(got.units[0].raised_for, Some(RaisedFor::CostsBudget));
    assert_eq!(
        unit_line(&got.units[0], Some(10)),
        "u-a: costs your budget of 10 % (20 % on w) and not accepted — make it faster, or \
         accept it as it is"
    );
    assert_eq!(
        next_line(&got, None).unwrap(),
        "next: harness perf accept u-a, or make it faster: harness migrate u-a --steer-speed"
    );
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: over your budget of 10 % (20 % on w) — see harness perf show"
    );

    // Accepted: the same reading, said in the ordinary words, and nothing
    // raised.
    let mut bud = budget(Some(10));
    bud.accept(accepted("u-a", 'a', &[("w", 21)]));
    let got = assess(&p, &bud);
    let line = reading_line(&got.workloads[0], 10, None);
    assert!(line.ends_with(" — by a piece you accepted (u-a)"), "{line}");
    assert_eq!(got.units[0].standing, Standing::Accepted);
    assert_eq!(
        unit_line(&got.units[0], Some(10)),
        "u-a: accepted as it is on 2026-11-30 (asked again above 21 % on w)"
    );
    assert_eq!(next_line(&got, None), None);
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: over your budget of 10 % (20 % on w), by pieces you accepted — see harness perf \
         show"
    );

    // Within a larger budget: nothing raised, nothing named.
    let got = assess(&p, &budget(Some(30)));
    assert_eq!(got.workloads[0].reading, Reading::Within);
    assert!(got.units.is_empty());
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: within your budget of 30 %"
    );
    assert!(reading_line(&got.workloads[0], 30, None).starts_with("w: within your budget (20 %, "));
}

#[test]
fn over_with_no_piece_slower_alone_is_how_they_work_together() {
    let stands = measured("w", 1.2);
    let a = unit_row("u-a", "w", 1.0, 'a');
    let p = program(
        &["w"],
        vec![now(&stands)],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    let got = assess(&p, &budget(Some(10)));
    let line = reading_line(&got.workloads[0], 10, None);
    assert!(
        line.ends_with(" — no piece is slower alone — it is how they work together"),
        "{line}"
    );
    assert!(got.units.is_empty());
}

#[test]
fn an_acceptance_counts_only_for_the_rust_accepted() {
    let a = unit_row("u-a", "w", 1.2, 'a');
    let changed = digest('z');
    let p = program(
        &["w"],
        vec![],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: Some(&changed),
        }],
    );
    let mut bud = budget(None);
    bud.accept(accepted("u-a", 'a', &[("w", 21)]));
    let got = assess(&p, &bud);
    assert_eq!(got.units[0].standing, Standing::Lapsed);
    assert_eq!(
        unit_line(&got.units[0], None),
        "u-a: its Rust changed since you accepted it — measure it, then accept it again or make \
         it faster"
    );
    assert_eq!(
        next_line(&got, None).unwrap(),
        "next: harness perf run --unit u-a — or say how much slower is acceptable: harness perf \
         budget <percent>"
    );
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: u-a's Rust changed since you accepted it — see harness perf show"
    );
    // Without today's digest, the one its rows record decides.
    let p = program(
        &["w"],
        vec![],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    assert_eq!(assess(&p, &bud).units[0].standing, Standing::Accepted);
}

#[test]
fn an_accepted_piece_is_raised_again_only_past_what_was_accepted_plus_the_line() {
    let a = unit_row("u-a", "w", 1.2, 'a');
    let low = band(&a).unwrap().low();
    let p = program(
        &["w"],
        vec![],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    // At the edge: the low end no more than high + 2.
    let edge = (low - TIME_MARGIN).ceil() as u32;
    let mut bud = budget(None);
    bud.accept(accepted("u-a", 'a', &[("w", edge)]));
    assert_eq!(assess(&p, &bud).units[0].standing, Standing::Accepted);
    // One under: surely above what was accepted plus the line.
    bud.accept(accepted("u-a", 'a', &[("w", edge - 1)]));
    let got = assess(&p, &bud);
    assert_eq!(got.units[0].standing, Standing::SlowerThanAccepted);
    assert_eq!(
        unit_line(&got.units[0], None),
        format!(
            "u-a: slower than when you accepted it on w ({} % then, 20 % now)",
            edge - 1
        )
    );
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: u-a is slower than when you accepted it — see harness perf show"
    );
    // A workload the entry does not list, surely slower there.
    let a2 = unit_row("u-a", "w2", 1.1, 'a');
    let p = program(
        &["w", "w2"],
        vec![],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a), now(&a2)],
            crate_now: None,
        }],
    );
    bud.accept(accepted("u-a", 'a', &[("w", 30)]));
    let got = assess(&p, &bud);
    assert_eq!(got.units[0].standing, Standing::SlowerThanAccepted);
    assert_eq!(
        unit_line(&got.units[0], None),
        "u-a: slower on w2, which you did not accept (10 % now)"
    );
}

#[test]
fn a_stale_program_row_is_not_judged_and_a_piece_over_alone_is_raised() {
    let stands = measured("w", 1.2);
    let a = unit_row("u-a", "w", 1.13, 'a');
    let p = program(
        &["w"],
        vec![stale(&stands)],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    let got = assess(&p, &budget(Some(10)));
    assert!(matches!(
        got.workloads[0].reading,
        Reading::NotJudged(Unjudged::OutOfDate(_))
    ));
    assert_eq!(
        reading_line(&got.workloads[0], 10, Some("t-x")),
        "w: not judged against your budget — out of date: u-a's Rust changed since; measure the \
         program as it stands: harness perf run --as-it-stands-only --tool t-x"
    );
    assert_eq!(got.units[0].standing, Standing::Raised);
    assert_eq!(got.units[0].raised_for, Some(RaisedFor::OverAlone));
    assert_eq!(
        unit_line(&got.units[0], Some(10)),
        "u-a: over your budget of 10 % on its own (13 % on w) and not accepted — make it faster, \
         or accept it as it is"
    );
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: u-a is slower than the C and not accepted — see harness perf show"
    );
    // Under the budget alone: not raised; the program still not judged.
    let got = assess(&p, &budget(Some(20)));
    assert!(got.units.is_empty());
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: not judged against your budget of 20 % — see harness perf show"
    );
}

#[test]
fn one_piece_in_rust_is_the_program_and_left_out_pieces_are_said() {
    let a = unit_row("u-a", "w", 1.05, 'a');
    let mut p = program(
        &["w"],
        vec![],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    let got = assess(&p, &budget(Some(10)));
    assert_eq!(got.workloads[0].source, Source::OnePiece("u-a".into()));
    assert_eq!(got.workloads[0].reading, Reading::Within);
    assert_eq!(
        reading_line(&got.workloads[0], 10, None),
        "w: within your budget (5.0 %, 4.6–5.4 %; u-a alone)"
    );
    // Two pieces measurable today, one measured: no program row.
    let two = ["u-a".to_string(), "u-b".to_string()];
    p.measurable = Some(&two);
    let got = assess(&p, &budget(Some(10)));
    assert_eq!(got.workloads[0].source, Source::Missing);
    assert_eq!(
        got.workloads[0].reading,
        Reading::NotJudged(Unjudged::NotMeasured)
    );
    // One measurable: u-a alone, the other left out.
    let one = ["u-a".to_string()];
    p.measurable = Some(&one);
    assert_eq!(
        assess(&p, &budget(Some(10))).workloads[0].source,
        Source::OnePiece("u-a".into())
    );
    // The program as it stands leaving a measurable piece out.
    let mut stands = measured("w", 1.05);
    stands.inputs.left_out = Some(vec![LeftOut {
        id: "u-b".into(),
        crate_digest: digest('b'),
        reason: "not-fresh".into(),
    }]);
    let p = program(&["w"], vec![now(&stands)], vec![]);
    let got = assess(&p, &budget(Some(10)));
    assert_eq!(got.workloads[0].left_out, vec!["u-b".to_string()]);
    assert!(
        reading_line(&got.workloads[0], 10, None).ends_with("; without u-b)"),
        "{}",
        reading_line(&got.workloads[0], 10, None)
    );
}

#[test]
fn not_sure_offers_31_runs() {
    let mut w = WorkloadReading {
        workload: "hc9-big".into(),
        reading: Reading::NotSure,
        band: Some(band_of(&[(19.2, 22.4)], false)),
        source: Source::AsItStands,
        left_out: Vec::new(),
        costs: Vec::new(),
    };
    w.band.as_mut().unwrap().figure.estimate = 21.0;
    assert_eq!(
        reading_line(&w, 20, None),
        "hc9-big: not sure it is within your budget of 20 % (21 %, 19–22 %) — measure again \
         with 31 runs: harness perf run --as-it-stands-only --workload hc9-big --runs 31"
    );
}

#[test]
fn with_no_budget_every_surely_slower_piece_not_accepted_is_raised() {
    let a = unit_row("u-a", "w", 1.13, 'a');
    let b = unit_row("u-b", "w", 1.01, 'b');
    let p = program(
        &["w"],
        vec![],
        vec![
            UnitNow {
                id: "u-a",
                rows: vec![now(&a)],
                crate_now: None,
            },
            UnitNow {
                id: "u-b",
                rows: vec![now(&b)],
                crate_now: None,
            },
        ],
    );
    let got = assess(&p, &budget(None));
    assert!(got.workloads.is_empty(), "no budget: no program reading");
    assert_eq!(got.units.len(), 1);
    assert_eq!(
        lines(&got, None),
        vec![
            "no speed budget set — every slower piece is shown".to_string(),
            "u-a: slower than the C (13 % on w) and not accepted — make it faster, or accept it \
             as it is"
                .to_string(),
            "next: harness perf accept u-a, or make it faster: harness migrate u-a \
             --steer-speed — or say how much slower is acceptable: harness perf budget <percent>"
                .to_string(),
        ]
    );
    // Accepted: no longer raised; status says it is accepted.
    let mut bud = budget(None);
    bud.accept(accept_entry(&p.units[0], "2026-11-30").unwrap());
    let got = assess(&p, &bud);
    assert_eq!(got.units[0].standing, Standing::Accepted);
    assert_eq!(
        status_line(&got, None).unwrap(),
        "speed: u-a accepted as it is — see harness perf show"
    );
    // Nothing set, nothing raised: no status line.
    let p = program(&["w"], vec![], vec![p.units[1].clone()]);
    assert_eq!(status_line(&assess(&p, &budget(None)), None), None);
}

#[test]
fn accepting_records_the_high_ends_rounded_up() {
    let a = unit_row("u-a", "w", 1.13, 'a');
    let a2 = unit_row("u-a", "w2", 1.0, 'a');
    let u = UnitNow {
        id: "u-a",
        rows: vec![now(&a), now(&a2)],
        crate_now: None,
    };
    let e = accept_entry(&u, "2026-11-30").unwrap();
    let high_w = band(&a).unwrap().high();
    assert_eq!(e.high["w"], high_w.ceil() as u32);
    assert_eq!(e.high["w2"], 2, "at least 2");
    assert_eq!(e.crate_digest, digest('a'));
    assert_eq!(
        accepted_words(&e),
        format!(
            "accepted u-a as it is (asked again above {} % on w, 2 % on w2) — it will not be \
             raised again unless its Rust changes or it measures clearly worse (beyond the \
             run-to-run noise)",
            high_w.ceil()
        )
    );
    // Not surely slower anywhere.
    let u = UnitNow {
        id: "u-a",
        rows: vec![now(&a2)],
        crate_now: None,
    };
    assert_eq!(
        accept_entry(&u, "2026-11-30"),
        Err(AcceptRefusal::NotSlower)
    );
    // No current row.
    let u = UnitNow {
        id: "u-a",
        rows: vec![stale(&a)],
        crate_now: None,
    };
    assert_eq!(
        accept_entry(&u, "2026-11-30"),
        Err(AcceptRefusal::NotMeasured)
    );
}

// ---- The cockpit's short forms ------------------------------------------

/// The cockpit's words beside the command line's long forms: the budget's
/// heading, a reading's short word and its line without a command, a
/// unit's standing without its id or next step, an entry's highs.
#[test]
fn the_cockpits_short_forms_name_no_command() {
    assert_eq!(
        budget_heading(Some(10)),
        "Budget: up to 10 % slower than the C"
    );
    assert_eq!(
        budget_heading(Some(200)),
        "Budget: up to 3× as slow as the C"
    );
    assert_eq!(budget_heading(None), "Budget: not set");
    assert_eq!(Reading::Over.short(), Some("over your budget"));
    assert_eq!(Reading::Within.short(), Some("within your budget"));
    assert_eq!(Reading::NotSure.short(), Some("not sure"));
    assert_eq!(Reading::NotJudged(Unjudged::NotMeasured).short(), None);

    // Over: the same words as the line, which carry no command.
    let stands = measured("w", 1.2);
    let a = unit_row("u-a", "w", 1.2, 'a');
    let p = program(
        &["w"],
        vec![now(&stands)],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    let got = assess(&p, &budget(Some(10)));
    let w = &got.workloads[0];
    assert_eq!(reading_words(w, 10), reading_line(w, 10, Some("t-x")));
    assert!(!w.over_by_accepted());
    assert_eq!(
        standing_words(&got.units[0], Some(10), true),
        "costs your budget of 10 % (20 % on w)"
    );
    let mut bud = budget(Some(10));
    bud.accept(accepted("u-a", 'a', &[("w", 21)]));
    let got = assess(&p, &bud);
    assert!(got.workloads[0].over_by_accepted());
    assert_eq!(
        standing_words(&got.units[0], Some(10), true),
        "accepted as it is on 2026-11-30 (asked again above 21 % on w)"
    );
    assert_eq!(
        accepted_highs(got.units[0].entry.as_ref().unwrap()),
        "21 % on w"
    );

    // Not judged and not sure: the reading without the command.
    let p = program(
        &["w"],
        vec![stale(&stands)],
        vec![UnitNow {
            id: "u-a",
            rows: vec![now(&a)],
            crate_now: None,
        }],
    );
    let got = assess(&p, &budget(Some(10)));
    assert_eq!(
        reading_words(&got.workloads[0], 10),
        "w: not judged against your budget — out of date: u-a's Rust changed since"
    );
    let line = reading_line(&got.workloads[0], 10, Some("t-x"));
    assert!(
        line.starts_with(&reading_words(&got.workloads[0], 10)),
        "{line}"
    );
    assert!(line.contains("harness perf run"), "{line}");
    let mut w = WorkloadReading {
        workload: "hc9-big".into(),
        reading: Reading::NotSure,
        band: Some(band_of(&[(19.2, 22.4)], false)),
        source: Source::AsItStands,
        left_out: Vec::new(),
        costs: Vec::new(),
    };
    w.band.as_mut().unwrap().figure.estimate = 21.0;
    assert_eq!(
        reading_words(&w, 20),
        "hc9-big: not sure it is within your budget of 20 % (21 %, 19–22 %)"
    );

    // A raised unit's one-line form names its worst workload only.
    let u = UnitStanding {
        unit: "u-a".into(),
        standing: Standing::Raised,
        raised_for: Some(RaisedFor::Slower),
        on: vec![("w1".into(), 15.0), ("w2".into(), 36.4)],
        worse: Vec::new(),
        entry: None,
    };
    assert_eq!(
        standing_words(&u, None, true),
        "slower than the C (36 % on w2)"
    );
    assert_eq!(
        standing_words(&u, None, false),
        "slower than the C (15 % on w1, 36 % on w2)"
    );
    let lapsed = UnitStanding {
        standing: Standing::Lapsed,
        ..u
    };
    assert_eq!(
        standing_words(&lapsed, None, true),
        "its Rust changed since you accepted it"
    );
}
