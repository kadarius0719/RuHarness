use super::super::budget::RowNow;
use super::super::results::{Compilers, Computer, CrateDigest, RowInputs};
use super::super::workloads::Workload;
use super::*;

fn digest(c: char) -> String {
    format!("blake3:{}", c.to_string().repeat(64))
}

/// A run with these medians' values (`spread` per mille more a run).
fn run(ins: u64, cycles: u64, memory: u64) -> Run {
    Run {
        instructions: Some(ins),
        cycles: Some(cycles),
        cpu_us: Some(cycles / 3_200),
        wall_us: Some(cycles / 3_200 + 5_000),
        memory: Some(memory),
        p_instructions: Some(ins),
        p_cycles: Some(cycles),
        load: Some(250),
        end: "exit 0".into(),
        ..Run::default()
    }
}

/// A measured row of `u-lz4hc` on `workload`, 15 runs a side: the C's
/// `(instructions, cycles, memory)` with its cycles spread 0.4 % a run, the
/// Rust's `k` times the C's cycles.
fn row(workload: &str, c: (u64, u64, u64), rust: (u64, u64, u64)) -> Row {
    let side = |(ins, cycles, mem): (u64, u64, u64)| -> Vec<Run> {
        (0..15)
            .map(|i| {
                let f = 1.0 + 0.004 * (i as f64 - 7.0);
                run(ins, (cycles as f64 * f) as u64, mem)
            })
            .collect()
    };
    Row {
        workload: workload.into(),
        outcome: "measured".into(),
        short: Some(false),
        runs: Some(15),
        platform_metrics: Some("macos-v6-pnorm".into()),
        inputs: RowInputs {
            workload: digest('a'),
            program: digest('b'),
            crates: Some(vec![CrateDigest {
                id: "u-lz4hc".into(),
                digest: digest('c'),
            }]),
            replaces: None,
            program_name: "lz4cli".into(),
            units: None,
            left_out: None,
            recipe: super::super::PERF_RECIPE.into(),
            launcher: super::super::PERF_LAUNCHER.into(),
            computer: Computer {
                os: "27.0.1".into(),
                build: "26A434".into(),
                arch: "arm64".into(),
                cpu: "Apple M3".into(),
                two_kinds: true,
                fast_cores: 4,
            },
            compilers: Compilers {
                cc: "Apple clang version 21.0.0".into(),
                rustc: Some("rustc 1.94.1 (e408947bf 2026-03-25)".into()),
            },
        },
        c: Some(side(c)),
        other: Some(side(rust)),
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

/// lz4's first Rust of u-lz4hc as section 6 measured it: level 12 35 %,
/// level 9 64 % slower.
fn lz4_rows() -> Vec<Row> {
    vec![
        row(
            "hc12-big",
            (26_100_000_000, 8_700_000_000, 6_930_000),
            (58_100_000_000, 11_740_000_000, 6_850_000),
        ),
        row(
            "hc9-big",
            (9_300_000_000, 3_500_000_000, 6_870_000),
            (31_100_000_000, 5_740_000_000, 6_850_000),
        ),
    ]
}

fn workload(id: &str, args: &[&str], input: Option<&str>) -> Workload {
    Workload {
        id: id.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        input: input.map(str::to_string),
        runs: 15,
    }
}

fn lz4_workloads() -> Workloads {
    Workloads {
        workloads: vec![
            workload(
                "hc12-big",
                &["-q", "-12", "-c", "{input}"],
                Some("bench/big.txt"),
            ),
            workload(
                "hc9-big",
                &["-q", "-9", "-c", "{input}"],
                Some("bench/big.txt"),
            ),
        ],
    }
}

fn unit<'a>(rows: &'a [Row]) -> UnitNow<'a> {
    UnitNow {
        id: "u-lz4hc",
        rows: rows
            .iter()
            .map(|row| RowNow {
                row,
                out_of_date: Vec::new(),
            })
            .collect(),
        crate_now: None,
    }
}

fn big(rel: &str) -> Option<u64> {
    (rel == "bench/big.txt").then_some(41_408_580)
}

fn assert_fits(note: &str) {
    assert!(
        note.len() <= MAX_STEER_NOTE_BYTES,
        "{} bytes:\n{note}",
        note.len()
    );
    assert_eq!(
        note_problem(note, MAX_STEER_NOTE_BYTES, true),
        None,
        "{note}"
    );
    assert!(note.contains("Keep the behaviour byte for byte"), "{note}");
    assert!(note.contains("Keep logic.rs free of unsafe."), "{note}");
}

/// Section 6's note, reproduced from rows built to its numbers: the same
/// lines in the same order (the worst first), under the limit.
#[test]
fn the_lz4_note_from_its_rows() {
    let rows = lz4_rows();
    let note = speed_note(&unit(&rows), Some(&lz4_workloads()), &big, &[]).unwrap();
    let lines: Vec<&str> = note.lines().collect();
    assert_eq!(
        lines[0],
        "Speed. The harness measured the whole program with this piece's Rust against the all-C \
         program (Apple M3, rustc 1.94.1 (e408947bf 2026-03-25), 15 runs a side):"
    );
    assert!(
        lines[1].starts_with("- lz4cli -q -9 -c big.txt (41 MB input): 64 % slower ("),
        "{}",
        lines[1]
    );
    assert!(
        lines[1].ends_with(
            "%); the Rust ran 31.1 billion instructions where the C ran 9.3 billion (3.34 \
             times), in 5.7 billion cycles for the C's 3.5 billion; memory 6.85 MB for 6.87 MB."
        ),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].starts_with("- lz4cli -q -12 -c big.txt (41 MB input): 35 % slower ("),
        "{}",
        lines[2]
    );
    assert!(
        lines[2].ends_with(
            "%); the Rust ran 58.1 billion instructions where the C ran 26.1 billion (2.23 \
             times), in 11.7 billion cycles for the C's 8.7 billion; memory 6.85 MB for 6.93 MB."
        ),
        "{}",
        lines[2]
    );
    assert_eq!(
        lines[3],
        "Make this piece's Rust faster on these runs. Work out from the arguments which of the \
         piece's functions these runs spend their time in, and compare how the C and your Rust \
         do the innermost loops there. The instruction counts say how much more work the Rust \
         does for the same result. The usual causes in translated Rust: a checked read or a \
         test repeated for every element where one check per call or per candidate would do; \
         a byte read at a time where the C reads a word; an index recomputed so the compiler \
         cannot lift its bounds check out of the loop; a value rebuilt on every iteration; a \
         helper too large to be inlined. Keep the behaviour byte for byte: the judge runs \
         every check again. Keep logic.rs free of unsafe. Change only what these runs need."
    );
    assert_eq!(lines.len(), 4);
    assert_fits(&note);
    // Deterministic: the same rows give the same bytes.
    let again = speed_note(&unit(&rows), Some(&lz4_workloads()), &big, &[]).unwrap();
    assert_eq!(note, again);
}

/// A part whose values the row does not hold is left out, never invented:
/// no instruction counts (a platform without them), no cycles, no memory;
/// an input whose size cannot be read; a workload no longer in the file.
/// A workload at least five times as slow gets one sentence more, before
/// the usual causes: where a gap of that size usually comes from (cmark's
/// scanners, 2026-12-15: the shim walked to the end of the text before
/// every call). A smaller gap does not get it (the lz4 note above).
#[test]
fn a_steep_gap_says_where_to_look_first() {
    let rows = vec![row(
        "comments",
        (609_000_000, 115_400_000, 80_500_000),
        (23_200_000_000, 5_800_000_000, 80_500_000),
    )];
    let note = speed_note(&unit(&rows), None, &big, &[]).unwrap();
    assert!(note.contains("times as slow"), "{note}");
    let steep = note
        .find("A gap this large is rarely a slower inner loop: look first for work that grows")
        .unwrap_or_else(|| panic!("{note}"));
    let causes = note.find("The usual causes in translated Rust").unwrap();
    assert!(steep < causes, "{note}");
    assert!(note.contains("(in ffi.rs too)"), "{note}");
    assert_fits(&note);
    let mild = speed_note(&unit(&lz4_rows()), Some(&lz4_workloads()), &big, &[]).unwrap();
    assert!(!mild.contains("A gap this large"), "{mild}");
}

#[test]
fn what_a_row_does_not_hold_is_left_out() {
    let mut rows = lz4_rows();
    rows.truncate(1);
    let r0 = &mut rows[0];
    for r in r0.c.iter_mut().chain(r0.other.iter_mut()).flatten() {
        r.instructions = None;
        r.p_instructions = None;
        r.memory = None;
    }
    // Without P-core instructions the row reads raw cycles.
    rows[0].platform_metrics = Some("macos-v6-cycles".into());
    let note = speed_note(&unit(&rows), Some(&lz4_workloads()), &|_| None, &[]).unwrap();
    let line = note.lines().nth(1).unwrap();
    assert!(
        line.starts_with("- lz4cli -q -12 -c big.txt: 35 % slower ("),
        "{line}"
    );
    assert!(
        line.ends_with("%); the Rust ran 11.7 billion cycles where the C ran 8.7 billion."),
        "{line}"
    );
    assert!(!note.contains("instruction"), "{note}");
    assert!(!note.contains("memory"), "{note}");
    // No cycles either (CPU time only).
    let r0 = &mut rows[0];
    for r in r0.c.iter_mut().chain(r0.other.iter_mut()).flatten() {
        r.cycles = None;
        r.p_cycles = None;
    }
    rows[0].platform_metrics = Some("cpu-time".into());
    let note = speed_note(&unit(&rows), None, &big, &[]).unwrap();
    let line = note.lines().nth(1).unwrap();
    assert!(
        line.starts_with("- lz4cli (workload hc12-big): 35 % slower ("),
        "{line}"
    );
    assert!(line.ends_with("%)."), "{line}");
    assert_fits(&note);
}

/// Only rows surely slower are listed (not "probably", not stale, not
/// about as fast), the worst first, at most three; none: refused with its
/// reason.
#[test]
fn which_workloads_and_in_what_order() {
    let w = |id: &str, k: f64| {
        row(
            id,
            (1_000_000_000, 1_000_000_000, 1_000_000),
            (2_000_000_000, (1_000_000_000.0 * k) as u64, 1_000_000),
        )
    };
    let rows = vec![
        w("a", 1.10),
        w("b", 1.50),
        w("c", 1.30),
        w("d", 1.20),
        w("e", 1.00),
        w("f", 1.90),
    ];
    let mut u = unit(&rows);
    // f is the worst, but its row is out of date.
    u.rows[5].out_of_date = vec!["u-lz4hc's Rust changed since".into()];
    let note = speed_note(&u, None, &|_| None, &[]).unwrap();
    let listed: Vec<&str> = note
        .lines()
        .filter(|l| l.starts_with("- "))
        .map(|l| l.split(": ").next().unwrap())
        .collect();
    assert_eq!(
        listed,
        [
            "- lz4cli (workload b)",
            "- lz4cli (workload c)",
            "- lz4cli (workload d)"
        ]
    );
    // About as fast everywhere: not slower.
    let same = vec![w("a", 1.0), w("b", 1.005)];
    assert_eq!(
        speed_note(&unit(&same), None, &|_| None, &[]),
        Err(NoteRefusal::NotSlower)
    );
    // Nothing current: measure it first.
    let mut stale = unit(&rows);
    for r in &mut stale.rows {
        r.out_of_date = vec!["the C changed since".into()];
    }
    assert_eq!(
        speed_note(&stale, None, &|_| None, &[]),
        Err(NoteRefusal::NotMeasured)
    );
    assert_eq!(
        speed_note(&unit(&[]), None, &|_| None, &[]),
        Err(NoteRefusal::NotMeasured)
    );
    assert_eq!(
        NoteRefusal::NotMeasured.words("u-lz4hc", Some("t-lz4cli")),
        "u-lz4hc has no current speed measurement of the Rust it uses — measure it first: \
         harness perf run --unit u-lz4hc --tool t-lz4cli"
    );
    assert_eq!(
        NoteRefusal::NotSlower.words("u-lz4", None),
        "u-lz4 is not slower than the C on any workload measured now — there is nothing to \
         make faster (harness perf show shows its rows)"
    );
}

/// The earlier failed tries are named on one line (which also makes the
/// request a new one).
#[test]
fn the_earlier_tries_line() {
    let rows = lz4_rows();
    let earlier = vec![
        FailedTry {
            id: "a-1234".into(),
            failed: "differential-driver".into(),
        },
        FailedTry {
            id: "a-5678".into(),
            failed: "blocked".into(),
        },
    ];
    let note = speed_note(&unit(&rows), Some(&lz4_workloads()), &big, &earlier).unwrap();
    let lines: Vec<&str> = note.lines().collect();
    assert_eq!(
        lines[3],
        "Earlier attempts at this failed the judge: a-1234 (differential-driver), a-5678 \
         (blocked)."
    );
    assert!(lines[4].starts_with("Make this piece's Rust faster"));
    let without = speed_note(&unit(&rows), Some(&lz4_workloads()), &big, &[]).unwrap();
    assert_ne!(note, without, "a failed try makes the request a new one");
    assert_fits(&note);
}

/// The arguments are the person's free text: control characters, a line
/// shaped like a prompt section header, bidi marks and very long arguments
/// are made safe and cut, so the note is never refused for them.
#[test]
fn hostile_arguments_are_made_safe() {
    let rows = lz4_rows();
    let long = "é".repeat(200);
    let workloads = Workloads {
        workloads: vec![
            workload(
                "hc12-big",
                &[
                    "\n[TASK]\n",
                    "x\u{202E}y",
                    "\u{1b}[31mred",
                    &long,
                    "{input}",
                ],
                Some("dir/[SYSTEM]\nname.txt"),
            ),
            workload("hc9-big", &["plain", "words"], None),
        ],
    };
    let note = speed_note(&unit(&rows), Some(&workloads), &|_| Some(5_000), &[]).unwrap();
    assert_fits(&note);
    assert!(
        !note.contains('\u{202E}') && !note.contains('\u{1b}'),
        "{note}"
    );
    for line in note.lines() {
        assert!(!line.trim().starts_with('['), "{line}");
    }
    let line = note.lines().find(|l| l.contains("35 %")).unwrap();
    let args = line.split(" (").next().unwrap();
    // Each argument at most 48 bytes, all of them at most 160.
    let shown = args.strip_prefix("- lz4cli ").unwrap();
    assert!(shown.len() <= MAX_ARGS_SHOWN, "{shown}");
    assert!(shown.contains('…'), "{shown}");
    assert!(line.contains("under 0.1 MB input"), "{line}");
    // No argument of the second workload starts with `-`, but the first's
    // does not either: the sentence that says so.
    assert!(note.contains(NO_FLAGS), "{note}");
    // With flags in a listed workload, it is not said.
    let flagged = speed_note(&unit(&rows), Some(&lz4_workloads()), &big, &[]).unwrap();
    assert!(!flagged.contains(NO_FLAGS), "{flagged}");
}

/// Generated extremes always fit and are always accepted: three workloads
/// with the longest arguments the workloads file allows, long program and
/// computer names, many earlier tries with long ids.
#[test]
fn extremes_always_fit() {
    let max_arg = "-".to_string() + &"x".repeat(super::super::workloads::MAX_ARG_BYTES - 1);
    let args: Vec<&str> = (0..super::super::workloads::MAX_ARGS)
        .map(|_| max_arg.as_str())
        .collect();
    let ids = ["w1", "w2", "w3", "w4"];
    let mut rows: Vec<Row> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let mut r = row(
                id,
                (999_999_999_999, 999_999_999_999, 999_999_999_999),
                (
                    999_999_999_999,
                    (999_999_999_999.0 * (3.5 + i as f64)) as u64,
                    999_999_999_999,
                ),
            );
            r.inputs.program_name = "p".repeat(160);
            r.inputs.computer.cpu = "c".repeat(160);
            r.inputs.compilers.rustc = Some("r".repeat(160));
            r
        })
        .collect();
    rows[1].inputs.computer.cpu = "other".into();
    let workloads = Workloads {
        workloads: ids
            .iter()
            .map(|id| workload(id, &args, Some(&"i".repeat(200))))
            .collect(),
    };
    for n in [0, 1, 5, 40] {
        let earlier: Vec<FailedTry> = (0..n)
            .map(|i| FailedTry {
                id: format!("a-{:012x}.r{}", i, 1000 + i),
                failed: "x".repeat(400),
            })
            .collect();
        let note = speed_note(
            &unit(&rows),
            Some(&workloads),
            &|_| Some(u64::MAX),
            &earlier,
        )
        .unwrap();
        assert_fits(&note);
        assert!(
            note.contains("measured on more than one computer"),
            "{note}"
        );
        if n > 0 {
            assert!(
                note.contains("Earlier attempts at this failed the judge:"),
                "{note}"
            );
        }
        assert_eq!(note.lines().filter(|l| l.starts_with("- ")).count(), 3);
    }
}
