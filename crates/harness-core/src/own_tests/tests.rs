//! The expected texts are written by hand from what the tool should say.

use super::*;

/// A file holding one suite with `more` lines after its name and command.
fn one(more: &str) -> String {
    format!("[[suite]]\nname = \"play\"\nrun = \"sh t.sh {{program}}\"\n{more}\n")
}

/// Where and why `text` is refused.
fn refused(text: &str) -> (usize, usize, String) {
    match parse(text) {
        Err(r) => (r.line, r.column, r.message),
        Ok(suites) => panic!("read {text:?} as {suites:?}"),
    }
}

#[test]
fn a_suite_reads_as_written_and_what_is_left_out_is_filled_in() {
    let suites = parse(
        "[[suite]]\nname = \"play\"\nfirst = [\"make -C tests datagen\"]\n\
         run = \"sh tests/playTests.sh\"\nprogram = \"my tool\"\n\
         env = { TOOL_BIN = \"{program}\", PATH = \"/bin\" }\nminutes = 240\n\n\
         [[suite]]\nname = \"short\"\nrun = \"{program} --selftest\"\n",
    )
    .expect("reads");
    assert_eq!(
        suites[0],
        Suite {
            name: "play".into(),
            first: vec!["make -C tests datagen".into()],
            run: "sh tests/playTests.sh".into(),
            program: Some("my tool".into()),
            env: BTreeMap::from([
                ("PATH".to_string(), "/bin".to_string()),
                ("TOOL_BIN".to_string(), "{program}".to_string()),
            ]),
            minutes: 240,
        }
    );
    assert_eq!(
        suites[1],
        Suite {
            name: "short".into(),
            first: vec![],
            run: "{program} --selftest".into(),
            program: None,
            env: BTreeMap::new(),
            minutes: 30,
        }
    );
    // `{program}` in a line of `first` alone is enough.
    let text = "[[suite]]\nname = \"a\"\nrun = \"sh t.sh\"\nfirst = [\"ln -s {program} t\"]\n";
    assert_eq!(parse(text).expect("reads").len(), 1);
}

#[test]
fn the_starter_reads_as_no_suite_and_as_one_once_its_comments_are_taken_off() {
    assert_eq!(parse(STARTER).expect("the starter reads"), []);
    let on: String = STARTER
        .lines()
        .skip_while(|l| *l != "# [[suite]]")
        .map(|l| format!("{}\n", l.trim_start_matches("# ")))
        .collect();
    let suites = parse(&on).expect("the example reads");
    assert_eq!(suites[0].name, "cli");
    assert_eq!(suites[0].run, "sh tests/run.sh {program}");
    assert_eq!(suites[0].first, ["make -C tests helper"]);
    assert_eq!(suites[0].env["WORDCOUNT"], "{program}");
}

#[test]
fn every_mistake_in_the_file_is_refused_with_what_to_write_instead() {
    // (the file, line, column, what is said)
    let long = "x".repeat(4097);
    let cases: Vec<(String, usize, usize, &str)> = vec![
        (
            "schema_version = 2\nnew_key = 1\n".into(),
            1,
            18,
            "this file is of version 2, and this harness reads version 1: use a newer harness",
        ),
        (
            "schema_version = \"1\"\n".into(),
            1,
            18,
            "write `schema_version = 1`, or leave the line out",
        ),
        (
            "minutes = 3\n".into(),
            1,
            1,
            "unknown key \"minutes\": everything goes inside a [[suite]]",
        ),
        (
            "[suite]\nname = \"a\"\n".into(),
            1,
            1,
            "write each suite under a line [[suite]], with two brackets on each side",
        ),
        (
            "suite = [1]\n".into(),
            1,
            10,
            "write each suite under a line [[suite]], with two brackets on each side",
        ),
        (
            (0..9)
                .map(|i| format!("[[suite]]\nname = \"s{i}\"\nrun = \"{{program}}\"\n"))
                .collect(),
            25,
            1,
            "9 suites, and one file may hold 8: put two commands into one with `&&`, or leave \
             one out",
        ),
        (
            one("timeout = 3"),
            4,
            1,
            "suite \"play\": unknown key \"timeout\": a suite has name, first, run, program, env \
             and minutes",
        ),
        (
            "[[suite]]\nrun = \"{program}\"\n".into(),
            1,
            1,
            "suite number 1: it has no name: write name = \"...\" (letters, digits, - and _, at \
             most 32, beginning with a letter or a digit)",
        ),
        (
            "[[suite]]\nname = \"../up\"\nrun = \"{program}\"\n".into(),
            2,
            8,
            "suite number 1: its name must be a plain one in quotes: letters, digits, - and _, \
             at most 32, beginning with a letter or a digit",
        ),
        (
            format!("{}{}", one(""), one("").replace("play", "PLAY")),
            6,
            8,
            "suite \"PLAY\": another suite is already called \"play\": give each a name of its \
             own (small and large letters count as the same)",
        ),
        (
            "[[suite]]\nname = \"play\"\n".into(),
            1,
            1,
            "suite \"play\": it has no command: write run = \"...\", the line that runs your tests",
        ),
        (
            "[[suite]]\nname = \"play\"\nrun = [\"sh\", \"{program}\"]\n".into(),
            3,
            7,
            "suite \"play\": `run` must be one line in quotes",
        ),
        (
            "[[suite]]\nname = \"play\"\nrun = \"  \"\n".into(),
            3,
            7,
            "suite \"play\": `run` is empty: write the command as you type it in the project",
        ),
        (
            "[[suite]]\nname = \"play\"\nrun = \"a\\nb {program}\"\n".into(),
            3,
            7,
            "suite \"play\": `run` holds a line break or a control character: write one line \
             (`&&` between two commands), or put it in a script of your project and name the \
             script here",
        ),
        (
            format!("[[suite]]\nname = \"play\"\nrun = \"{long}\"\n"),
            3,
            7,
            "suite \"play\": `run` is over 4096 bytes: put it in a script of your project and \
             name the script here",
        ),
        (
            one("first = \"make\""),
            4,
            9,
            "suite \"play\": `first` must be a list of lines in quotes: first = [\"...\"]",
        ),
        (
            one("first = [1]"),
            4,
            10,
            "suite \"play\": `first` must be a list of lines in quotes: first = [\"...\"]",
        ),
        (
            one("first = [\"\"]"),
            4,
            10,
            "suite \"play\": a line of `first` is empty: write the command as you type it in the \
             project",
        ),
        (
            one("first = [\"a\",\"a\",\"a\",\"a\",\"a\",\"a\",\"a\",\"a\",\"a\"]"),
            4,
            9,
            "suite \"play\": `first` has 9 lines, and it may have 8: put two into one with `&&`",
        ),
        (
            one("program = \"bin/tool\""),
            4,
            11,
            "suite \"play\": `program` must be a plain file name in quotes, no folder in it: \
             letters, digits, spaces and . _ + -, at most 64, beginning with a letter, a digit \
             or _",
        ),
        (
            one("env = [\"A=1\"]"),
            4,
            7,
            "suite \"play\": `env` must be written env = { NAME = \"value\" }",
        ),
        (
            one("env = { HOME = \"/x\" }"),
            4,
            9,
            "suite \"play\": `env` may not set HOME: each run has a HOME folder of its own, \
             which it may write; leave the entry out",
        ),
        (
            one("env = { TMPDIR = \"/x\" }"),
            4,
            9,
            "suite \"play\": `env` may not set TMPDIR: each run has a TMPDIR folder of its own, \
             which it may write; leave the entry out",
        ),
        (
            one("env = { \"A-B\" = \"x\" }"),
            4,
            9,
            "suite \"play\": `env` cannot set \"A-B\": a name is letters, digits and _, at most \
             32, not beginning with a digit",
        ),
        (
            one("env = { A = 1 }"),
            4,
            13,
            "suite \"play\": `env`: the value of A must be in quotes",
        ),
        (
            one("env = { A = \"x\\ny\" }"),
            4,
            13,
            "suite \"play\": `env`: the value of A must be one line of at most 4096 bytes",
        ),
        (
            one("minutes = 0"),
            4,
            11,
            "suite \"play\": `minutes` must be a whole number from 1 to 240, no quotes",
        ),
        (
            one("minutes = 241"),
            4,
            11,
            "suite \"play\": `minutes` must be a whole number from 1 to 240, no quotes",
        ),
        (
            one("minutes = \"30\""),
            4,
            11,
            "suite \"play\": `minutes` must be a whole number from 1 to 240, no quotes",
        ),
        (
            "[[suite]]\nname = \"play\"\nrun = \"make test\"\n".into(),
            3,
            7,
            "suite \"play\": {program} stands nowhere in it, so the tests would not be given the \
             program to test: write {program} where your command takes the program's path (in \
             `run`, in a line of `first`, or in an `env` value your tests read)",
        ),
    ];
    for (text, line, column, message) in cases {
        assert_eq!(
            refused(&text),
            (line, column, message.to_string()),
            "{text}"
        );
    }
    // `env` over its cap, and a TOML that is none.
    let many: Vec<String> = (0..33).map(|i| format!("A{i} = \"x\"")).collect();
    let (line, _, message) = refused(&one(&format!("env = {{ {} }}", many.join(", "))));
    assert_eq!(
        (line, message.as_str()),
        (4, "suite \"play\": `env` may set at most 32 names")
    );
    let (line, _, message) = refused("[[suite]\n");
    assert_eq!(line, 1);
    assert!(message.starts_with("not valid TOML: "), "{message}");
}

#[test]
fn the_programs_path_stays_one_word_wherever_it_stands_in_a_line() {
    let path = "/t/my tool's $x";
    for (line, wanted) in [
        ("t.sh {program}", "t.sh '/t/my tool'\\''s $x'"),
        ("t.sh \"{program}\" x", "t.sh \"/t/my tool's \\$x\" x"),
        ("t.sh '{program}' x", "t.sh '/t/my tool'\\''s $x' x"),
        ("P={program} sh t", "P='/t/my tool'\\''s $x' sh t"),
        (
            "echo 'a' \"b\" {program}",
            "echo 'a' \"b\" '/t/my tool'\\''s $x'",
        ),
        ("echo \\\" {program}", "echo \\\" '/t/my tool'\\''s $x'"),
        ("echo no", "echo no"),
    ] {
        assert_eq!(line_with(line, path), wanted, "{line}");
    }
}

fn ended(code: i32) -> Ended {
    Ended::Ended { code }
}

fn unprepared() -> Ended {
    Ended::CouldNotBePrepared {
        line: "make helper".into(),
        code: 2,
    }
}

fn unprepared_in_time() -> Ended {
    Ended::NotPreparedInTime {
        line: "make helper".into(),
    }
}

/// What every combination of endings in the three places comes to, by hand. A
/// row is the ending with the C and the one with the stand-in; its six letters
/// are for the ending as the program stands, in the order of `endings`.
#[test]
fn the_runs_come_to_a_pass_only_when_all_three_carry_it() {
    // 0; not 0; out of time; a `first` line failed; one out of time; not
    // started.
    let endings = [
        ended(0),
        ended(3),
        Ended::OutOfTime,
        unprepared(),
        unprepared_in_time(),
        Ended::CouldNotBeStarted,
    ];
    let table: [[&str; 6]; 6] = [
        // With the C: 0. Then with the stand-in, in the same order.
        ["BBBBBB", "PRRRRX", "WWWWWW", "NNNNNN", "NNNNNN", "XXXXXX"],
        // Not 0.
        ["CCCCCC", "CCCCCC", "CCCCCC", "CCCCCC", "CCCCCC", "CCCCCC"],
        // Out of time.
        ["TTTTTT", "TTTTTT", "TTTTTT", "TTTTTT", "TTTTTT", "TTTTTT"],
        // A `first` line failed.
        ["NNNNNN", "NNNNNN", "NNNNNN", "NNNNNN", "NNNNNN", "NNNNNN"],
        // A `first` line out of time.
        ["NNNNNN", "NNNNNN", "NNNNNN", "NNNNNN", "NNNNNN", "NNNNNN"],
        // Not started.
        ["XXXXXX", "XXXXXX", "XXXXXX", "XXXXXX", "XXXXXX", "XXXXXX"],
    ];
    let named = |letter: char| match letter {
        'P' => Outcome::Passes,
        'R' => Outcome::RustDoesNotPass,
        'C' => Outcome::CDoesNotPass,
        'B' => Outcome::StandInPasses,
        'W' => Outcome::StandInOutOfTime,
        'N' => Outcome::NotPrepared,
        'T' => Outcome::OutOfTime,
        _ => Outcome::NotStarted,
    };
    let mut passes = Vec::new();
    for (c, rows) in endings.iter().zip(table) {
        for (stand_in, row) in endings.iter().zip(rows) {
            for (last, letter) in endings.iter().zip(row.chars()) {
                let outcome = judge(&[c, stand_in, last], true);
                assert_eq!(
                    outcome,
                    Some(named(letter)),
                    "{c:?}, {stand_in:?}, {last:?}"
                );
                if outcome == Some(Outcome::Passes) {
                    passes.push((c.clone(), stand_in.clone(), last.clone()));
                }
                // With no Rust in the program, the third run says nothing.
                let without = match named(letter) {
                    Outcome::Passes | Outcome::RustDoesNotPass => Outcome::NothingInRust,
                    Outcome::NotStarted if *c == ended(0) && *stand_in == ended(3) => {
                        Outcome::NothingInRust
                    }
                    other => other,
                };
                assert_eq!(judge(&[c, stand_in, last], false), Some(without));
            }
            // Before the third run: it is made only when the first two are
            // worth it, and only with Rust in the program.
            let so_far = [c, stand_in];
            let worth_it = *c == ended(0) && *stand_in == ended(3);
            assert_eq!(judge(&so_far, true).is_none(), worth_it, "{so_far:?}");
            assert!(judge(&so_far, false).is_some(), "{so_far:?}");
        }
        assert_eq!(judge(&[c], true).is_none(), *c == ended(0), "{c:?}");
    }
    assert_eq!(judge(&[], true), None);
    assert_eq!(passes, [(ended(0), ended(3), ended(0))]);
}

fn run(given: Given, ended: Ended, seconds: f64) -> RunReport {
    RunReport {
        given,
        ended,
        seconds,
        log: log_rel("play", given),
        log_bytes: 12,
        log_cut: false,
    }
}

fn piece(unit: &str, in_use: &str) -> Piece {
    Piece {
        unit: unit.into(),
        rust: "blake3:00".into(),
        in_use: in_use.into(),
    }
}

fn counted(in_rust: usize, of: usize, stay_c: usize) -> Pieces {
    Pieces {
        in_rust,
        of,
        stay_c,
    }
}

/// A suite's report of `runs`, one of two pieces in Rust.
fn suite_report(outcome: Outcome, runs: Vec<RunReport>) -> SuiteReport {
    SuiteReport {
        suite: parse(&one("")).expect("reads").remove(0),
        ran_at: "2026-12-25T10:00:00Z".into(),
        outcome,
        program: "tool".into(),
        pieces: 2,
        stay_c: 0,
        accepted: vec![piece("u-a", "rust")],
        runs,
    }
}

const REL: &str = "migration/tools/t-main";

fn said(report: &SuiteReport, last: &[&str]) -> Vec<String> {
    let last: Vec<String> = last.iter().map(|l| l.to_string()).collect();
    verdict_lines(report, REL, &last)
}

#[test]
fn a_pass_is_said_with_what_it_counts_and_what_it_leaves_out() {
    let runs = vec![
        run(Given::C, ended(0), 12.34),
        run(Given::StandIn, ended(1), 0.2),
        run(Given::AsItStands, ended(0), 63.4),
    ];
    let mut report = suite_report(Outcome::Passes, runs);
    assert_eq!(
        said(&report, &[]),
        [
            "PASSES. Your command passes with the program as it stands (1 of 2 pieces in Rust), \
             in 1 min 03 s; with the program all in C it took 12.3 s. It does not pass with the \
             stand-in, a program that only fails, so your tests do notice the program they are \
             given"
        ]
    );
    report.accepted.push(piece("u-b", "c"));
    assert_eq!(
        said(&report, &[])[1],
        "u-b: accepted, but the Rust does not build now, so the C was used and this pass says \
         nothing of that Rust (verify to see why)"
    );
}

#[test]
fn a_finding_names_both_logs_both_times_and_the_way_to_the_piece() {
    let with = |last: Ended| {
        suite_report(
            Outcome::RustDoesNotPass,
            vec![
                run(Given::C, ended(0), 2.0),
                run(Given::StandIn, ended(1), 0.2),
                run(Given::AsItStands, last, 3.0),
            ],
        )
    };
    let to_the_piece = "to find the piece: put the input that test uses in \
                        migration/tools/t-main/inputs/ and run `harness inputs check --tool \
                        t-main`. A test that does not end the same way every time can do this \
                        too: run this again to see";
    let whole = "its whole log: migration/tools/t-main/own-tests/logs/play/as-it-stands.log";
    let beside = "the same command's log with the C, to lay beside it: \
                  migration/tools/t-main/own-tests/logs/play/c.log";
    assert_eq!(
        said(&with(ended(1)), &["case 3", "wanted 7, got 8"]),
        [
            "A FINDING. Your command passes with the program all in C, in 2.0 s, and does not \
             pass with the program as it stands (1 of 2 pieces in Rust): there it ended with 1, \
             after 3.0 s",
            "the last 2 lines of its log:",
            "  | case 3",
            "  | wanted 7, got 8",
            whole,
            beside,
            to_the_piece,
        ]
    );
    assert_eq!(
        said(&with(Ended::OutOfTime), &[]),
        [
            "A FINDING. Your command passes with the program all in C, in 2.0 s, and does not \
             pass with the program as it stands (1 of 2 pieces in Rust): there it had not ended \
             when the run's 30 minutes were up and was stopped",
            "the run printed nothing",
            whole,
            beside,
            "if it may only need longer, raise `minutes` for this suite in \
             migration/tools/t-main/own-tests/suites.toml (at most 240)",
            to_the_piece,
        ]
    );
    assert_eq!(
        said(&with(unprepared()), &["x"])[0],
        "A FINDING. Your command passes with the program all in C, in 2.0 s, and does not pass \
         with the program as it stands (1 of 2 pieces in Rust): there the line `make helper` \
         ended with 2, so your command was not run"
    );
    let late = said(&with(unprepared_in_time()), &["x"]);
    assert_eq!(
        late[0],
        "A FINDING. Your command passes with the program all in C, in 2.0 s, and does not pass \
         with the program as it stands (1 of 2 pieces in Rust): there the line `make helper` had \
         not ended when the run's 30 minutes were up and was stopped, so your command was not run"
    );
    assert_eq!(
        late[5],
        "if it may only need longer, raise `minutes` for this suite in \
         migration/tools/t-main/own-tests/suites.toml (at most 240)"
    );
}

#[test]
fn what_cannot_judge_the_rust_says_so_and_what_to_do() {
    let c_only = |outcome, how| suite_report(outcome, vec![run(Given::C, how, 1.0)]);
    assert_eq!(
        said(&c_only(Outcome::CDoesNotPass, ended(2)), &["no such file"]),
        [
            "CANNOT JUDGE THE RUST. Your command does not pass here with the program all in C \
             (it ended with 2), so it was not run with the Rust and says nothing of it",
            "the last line of its log:",
            "  | no such file",
            "its whole log: migration/tools/t-main/own-tests/logs/play/c.log",
            "what to check: does the command pass when you type it in the top folder of the \
             project? Then it may need what a run here has not: the network, a terminal, a file \
             of your home folder, or a place to write outside the copy, such as /tmp (tests that \
             write to $TMPDIR instead work)",
            "a helper the tests need can be built by a line of `first` in \
             migration/tools/t-main/own-tests/suites.toml",
        ]
    );
    assert_eq!(
        said(&c_only(Outcome::OutOfTime, Ended::OutOfTime), &[]),
        [
            "OUT OF TIME. With the program all in C your command had not ended when the run's 30 minutes were up \
             and was stopped, with every process it had started. It was not run with the Rust, \
             and nothing is said of it",
            "the run printed nothing",
            "its whole log: migration/tools/t-main/own-tests/logs/play/c.log",
            "raise `minutes` for this suite in migration/tools/t-main/own-tests/suites.toml (at \
             most 240), or give a shorter command",
        ]
    );
    assert_eq!(
        said(&c_only(Outcome::NotPrepared, unprepared()), &["x"]),
        [
            "COULD NOT BE PREPARED. With the program all in C, the line `make helper` ended with \
             2, so your command was not run, and nothing is said of the Rust",
            "the last line of its log:",
            "  | x",
            "its whole log: migration/tools/t-main/own-tests/logs/play/c.log",
            "mend that line of `first` in migration/tools/t-main/own-tests/suites.toml, then run \
             this again",
        ]
    );
    let late = said(&c_only(Outcome::NotPrepared, unprepared_in_time()), &["x"]);
    assert_eq!(
        (&*late[0], &*late[4]),
        (
            "COULD NOT BE PREPARED. With the program all in C, the line `make helper` had not \
             ended when the run's 30 minutes were up and was stopped, so your command was not run, and nothing is \
             said of the Rust",
            "mend that line of `first` in migration/tools/t-main/own-tests/suites.toml, or raise \
             `minutes` for this suite (at most 240), then run this again"
        )
    );
    assert_eq!(
        said(&c_only(Outcome::NotStarted, Ended::CouldNotBeStarted), &[])[0],
        "COULD NOT BE STARTED. With the program all in C the confinement did not start your \
         command, so nothing is said of the Rust"
    );
    let two = |outcome, how| {
        suite_report(
            outcome,
            vec![run(Given::C, ended(0), 1.0), run(Given::StandIn, how, 1.0)],
        )
    };
    assert_eq!(
        said(&two(Outcome::StandInPasses, ended(0)), &[]),
        [
            "SAYS NOTHING OF THE RUST. Your command passes with the stand-in, a program that \
             only fails, as with the C, so a pass would not show that your tests use the program \
             they are given. It was not run with the Rust",
            "what to check: does {program} stand where your test command takes the program's \
             path, in migration/tools/t-main/own-tests/suites.toml? The tests may build and run \
             a program of their own instead",
            "its log with the stand-in: \
             migration/tools/t-main/own-tests/logs/play/stand-in.log",
        ]
    );
    let unready = said(&two(Outcome::NotPrepared, unprepared()), &["x"]);
    assert_eq!(
        unready[0],
        "COULD NOT BE PREPARED. With the stand-in, a program that only fails, the line `make \
         helper` ended with 2, so your command was not run, and nothing is said of the Rust"
    );
    assert_eq!(
        unready[4],
        "that line ended with 0 with the C, so it seems to use the program under test: write it \
         into `run`, before your command and joined to it with `&&`, in \
         migration/tools/t-main/own-tests/suites.toml"
    );
    let late = said(&two(Outcome::NotPrepared, unprepared_in_time()), &["x"]);
    assert_eq!(
        (&*late[0], &*late[4]),
        (
            "COULD NOT BE PREPARED. With the stand-in, a program that only fails, the line `make \
             helper` had not ended when the run's 30 minutes were up and was stopped, so your command was not run, \
             and nothing is said of the Rust",
            "that line ended with 0 with the C, so it seems to wait for the program under test: \
             give it a limit of its own and write it into `run`, before your command and joined \
             to it with `&&`, in migration/tools/t-main/own-tests/suites.toml"
        )
    );
    assert_eq!(
        said(
            &two(Outcome::StandInOutOfTime, Ended::OutOfTime),
            &["waiting"]
        ),
        [
            "CANNOT SAY WHETHER YOUR TESTS NOTICE THE PROGRAM. With the stand-in, a program that \
             only fails, your command had not ended when the run's 30 minutes were up and was stopped; with the \
             program all in C it took 1.0 s. A command that waits for the program cannot be told \
             from one that ignores it and is slow, so it was not run with the Rust, and nothing \
             is said of it",
            "the last line of its log:",
            "  | waiting",
            "its whole log: migration/tools/t-main/own-tests/logs/play/stand-in.log",
            "what to do: a test that waits without end for a program that fails needs a limit of \
             its own, or is left out of this command. If the command only needs longer, raise \
             `minutes` for this suite in migration/tools/t-main/own-tests/suites.toml (at most \
             240)",
        ]
    );
    let mut none = two(Outcome::NothingInRust, ended(1));
    none.accepted.clear();
    assert_eq!(
        said(&none, &[]),
        [
            "READY, NOTHING MORE TO COMPARE YET. Your command passes with the program all in C, \
             in 1.0 s, and does not pass with the stand-in, a program that only fails, so your \
             tests do notice the program they are given",
            "no piece is in Rust yet: run `harness own-tests run --tool t-main` again once you \
             have accepted one",
        ]
    );
    none.accepted.push(piece("u-a", "c"));
    assert_eq!(
        said(&none, &[])[1],
        "no piece's Rust builds now, so the program as it stands is the same C: verify the piece \
         to see why"
    );
}

/// The sentences made again from a report count as it does, and its bytes name
/// the pieces that stayed C outside the count only when there were some.
#[test]
fn a_report_says_the_pieces_that_stay_c_outside_its_count() {
    let runs = vec![
        run(Given::C, ended(0), 1.0),
        run(Given::StandIn, ended(1), 1.0),
        run(Given::AsItStands, ended(0), 1.0),
    ];
    let mut suite = suite_report(Outcome::Passes, runs);
    suite.accepted.push(piece("u-b", "rust"));
    for (stay_c, words) in [
        (0, "(all 2 pieces in Rust)"),
        (1, "(2 of 2 pieces in Rust; 1 more stays C)"),
        (2, "(2 of 2 pieces in Rust; 2 more stay C)"),
    ] {
        suite.stay_c = stay_c;
        let first = format!("PASSES. Your command passes with the program as it stands {words}, ");
        assert!(said(&suite, &[])[0].starts_with(&first), "{stay_c}");
        let mut report = Report::new(None);
        report.put(suite.clone());
        let bytes = report.to_bytes().expect("bytes");
        let text = String::from_utf8(bytes).expect("text");
        assert_eq!(text.contains("\"stay_c\""), stay_c > 0, "{text}");
        let again: Report = serde_json::from_str(&text).expect("reads");
        assert_eq!(again, report);
    }
}

#[test]
fn each_run_is_told_as_it_starts_and_as_it_ends() {
    let mut suite = parse(&one("")).expect("reads").remove(0);
    assert_eq!(
        starting_words(&suite, Given::C, counted(1, 2, 0)),
        "running it with the program all in C (at most 30 minutes)…"
    );
    suite.minutes = 1;
    assert_eq!(
        starting_words(&suite, Given::AsItStands, counted(2, 2, 0)),
        "running it with the program as it stands (all 2 pieces in Rust) (at most 1 minute)…"
    );
    for (given, how, words) in [
        (
            Given::C,
            ended(0),
            "with the program all in C: passes (your command ended with 0), 1.0 s",
        ),
        (
            Given::StandIn,
            ended(1),
            "with the stand-in, a program that only fails: does not pass (your command ended \
             with 1), 1.0 s",
        ),
        (
            Given::AsItStands,
            Ended::OutOfTime,
            "with the program as it stands (1 of 2 pieces in Rust): had not ended when the run's 1 minute was up \
             and was stopped, 1.0 s",
        ),
        (
            Given::C,
            unprepared(),
            "with the program all in C: could not be prepared (the line `make helper` ended with \
             2), 1.0 s",
        ),
        (
            Given::StandIn,
            unprepared_in_time(),
            "with the stand-in, a program that only fails: could not be prepared (the line `make \
             helper` had not ended when the run's 1 minute was up, and was stopped), 1.0 s",
        ),
        (
            Given::C,
            Ended::CouldNotBeStarted,
            "with the program all in C: could not be started, 1.0 s",
        ),
    ] {
        assert_eq!(ended_words(&suite, &run(given, how, 1.0), counted(1, 2, 0)), words);
    }
    for (seconds, words) in [
        (0.04, "0.0 s"),
        (59.4, "59.4 s"),
        (59.6, "1 min 00 s"),
        (3725.0, "1 h 02 min"),
    ] {
        assert_eq!(time_words(seconds), words);
    }
}

#[test]
fn the_last_lines_of_a_log_are_fifteen_and_safe_to_show() {
    let log: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    let last = last_lines(log.as_bytes());
    assert_eq!(last.len(), 15);
    assert_eq!((&*last[0], &*last[14]), ("line 6", "line 20"));
    assert_eq!(last_lines(b""), Vec::<String>::new());
    assert_eq!(last_lines(b"\x1b[31mred\xff"), ["?[31mred\u{fffd}"]);
    let long = last_lines("é".repeat(400).as_bytes());
    assert_eq!(long[0], format!("{}…", "é".repeat(300)));
}

#[test]
fn the_report_is_written_field_by_field_and_keeps_the_other_suites() {
    let mut report = Report::new(Some("t-main"));
    let mut suite = suite_report(
        Outcome::NotPrepared,
        vec![
            run(Given::C, ended(0), 1.5),
            run(Given::StandIn, unprepared(), 0.1),
        ],
    );
    suite.suite.env.insert("T".into(), "{program}".into());
    report.put(suite.clone());
    let wanted = r#"{
  "schema": "ruharness-own-tests",
  "schema_version": 1,
  "tool": "t-main",
  "suites": [
    {
      "suite": {
        "name": "play",
        "first": [],
        "run": "sh t.sh {program}",
        "program": null,
        "env": {
          "T": "{program}"
        },
        "minutes": 30
      },
      "ran_at": "2026-12-25T10:00:00Z",
      "outcome": "not-prepared",
      "program": "tool",
      "pieces": 2,
      "accepted": [
        {
          "unit": "u-a",
          "rust": "blake3:00",
          "in_use": "rust"
        }
      ],
      "runs": [
        {
          "given": "c",
          "ended": {
            "how": "ended",
            "code": 0
          },
          "seconds": 1.5,
          "log": "logs/play/c.log",
          "log_bytes": 12,
          "log_cut": false
        },
        {
          "given": "stand-in",
          "ended": {
            "how": "could-not-be-prepared",
            "line": "make helper",
            "code": 2
          },
          "seconds": 0.1,
          "log": "logs/play/stand-in.log",
          "log_bytes": 12,
          "log_cut": false
        }
      ]
    }
  ]
}
"#;
    assert_eq!(
        String::from_utf8(report.to_bytes().expect("bytes")).expect("text"),
        wanted
    );
    // Another suite is added; the same one again takes its own place.
    let mut other = suite.clone();
    other.suite.name = "other".into();
    report.put(other);
    suite.outcome = Outcome::Passes;
    report.put(suite);
    let names: Vec<(&str, Outcome)> = report
        .suites
        .iter()
        .map(|s| (s.suite.name.as_str(), s.outcome))
        .collect();
    assert_eq!(
        names,
        [("play", Outcome::Passes), ("other", Outcome::NotPrepared)]
    );
    for (outcome, word) in [
        (Outcome::Passes, "passes"),
        (Outcome::RustDoesNotPass, "rust-does-not-pass"),
        (Outcome::NothingInRust, "nothing-in-rust"),
        (Outcome::CDoesNotPass, "c-does-not-pass"),
        (Outcome::StandInPasses, "stand-in-passes"),
        (Outcome::StandInOutOfTime, "stand-in-out-of-time"),
        (Outcome::NotPrepared, "not-prepared"),
        (Outcome::OutOfTime, "out-of-time"),
        (Outcome::NotStarted, "not-started"),
    ] {
        assert_eq!(serde_json::to_value(outcome).expect("json"), word);
    }
    assert_eq!(
        serde_json::to_value(unprepared_in_time()).expect("json"),
        serde_json::json!({ "how": "not-prepared-in-time", "line": "make helper" })
    );
}

#[test]
fn what_is_about_to_run_is_shown_as_the_file_has_it_and_safe_to_show() {
    let text = "[[suite]]\nname = \"play\"\nfirst = [\"make helper\", \"echo a\\tb\"]\n\
                run = \"sh t.sh {program} \u{202e}x\"\nprogram = \"word count\"\n\
                env = { TOOL = \"{program}\", A = \"x\\ty\" }\n";
    let suite = parse(text).expect("reads").remove(0);
    assert_eq!(
        what_it_runs(&suite),
        [
            "this is what it runs:",
            "  first: make helper",
            "  first: echo a?b",
            "  run: sh t.sh {program} ?x",
            "  program: word count",
            "  env: A = x?y",
            "  env: TOOL = {program}",
        ]
    );
}

#[test]
fn a_report_that_cannot_be_read_is_never_written_over() {
    let dir = std::env::temp_dir().join(format!("ruharness-own-tests-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join(REPORT_FILE);
    assert_eq!(
        Report::load(&path, Some("t")).expect("none yet"),
        Report::new(Some("t"))
    );
    let mut report = Report::new(Some("t"));
    report.put(suite_report(Outcome::Passes, vec![]));
    std::fs::write(&path, report.to_bytes().expect("bytes")).expect("written");
    assert_eq!(Report::load(&path, Some("t")).expect("reads"), report);
    std::fs::write(
        &path,
        "{\"schema\":\"ruharness-own-tests\",\"schema_version\":2}",
    )
    .expect("written");
    assert!(matches!(
        Report::load(&path, None),
        Err(Error::SchemaTooNew { found: 2, .. })
    ));
    for text in [
        "",
        "{}",
        "{\"schema\":\"ruharness-own-tests\",\"schema_version\":1}",
    ] {
        std::fs::write(&path, text).expect("written");
        let words = Report::load(&path, None).expect_err("refused").to_string();
        assert!(
            words.ends_with(
                "report.json is not a report this harness can read, and it holds the results of \
                 your suites: move it away, then run this again"
            ),
            "{words}"
        );
    }
    std::fs::remove_dir_all(&dir).expect("removed");
}
