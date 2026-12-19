//! `harness --help`, the first thing a newcomer reads: the commands in the
//! order of a migration, one plain line each, no internal names.

use std::process::Command;

/// The commands in the order `harness --help` lists them, clap's own `help`
/// last. A command added later fails this test until it is placed here.
const ORDER: &[&str] = &[
    "doctor",
    "project",
    "scan",
    "plan",
    "run",
    "gen-driver",
    "migrate",
    "promote",
    "verify",
    "inputs",
    "export",
    "build",
    "state",
    "features",
    "perf",
    "override",
    "drop-try",
    "detect",
    "observe",
    "review",
    "bench",
    "sync-runtime",
    "help",
];

/// Words a newcomer cannot know, kept out of the command list.
const INTERNAL: &[&str] = &["docs/", "ledger", "oracle", "facts.jsonl", "plan.toml"];

/// The widest line of the list. `build`'s line, as decided, is 103 wide: the
/// one line let past it, until its words are shortened.
const WIDTH: usize = 100;
const WIDER: &[&str] = &["build"];

fn help(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The lines between `Commands:` and the blank line after them.
fn command_lines(text: &str) -> Vec<&str> {
    text.lines()
        .skip_while(|l| *l != "Commands:")
        .skip(1)
        .take_while(|l| !l.is_empty())
        .collect()
}

#[test]
fn the_command_list_is_in_the_order_of_a_migration_one_plain_line_each() {
    let text = help(&["--help"]);
    assert!(
        text.starts_with(
            "Move a C program to Rust piece by piece, each piece checked against the C\n"
        ),
        "{text}"
    );
    let lines = command_lines(&text);
    let names: Vec<&str> = lines
        .iter()
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    // Every command the binary has, in exactly this order: the list is
    // clap's own, so a command missing from ORDER shows up here.
    assert_eq!(names, ORDER, "{text}");
    for (line, name) in lines.iter().zip(&names) {
        assert!(
            line.chars().count() <= WIDTH || WIDER.contains(name),
            "wider than {WIDTH}: {line}"
        );
        for word in INTERNAL {
            assert!(!line.contains(word), "{word:?} in: {line}");
        }
    }
    // The closing paragraph: the order, where to read more, the statuses.
    assert!(
        text.contains("A migration goes in the order above, from doctor to export."),
        "{text}"
    );
    assert!(
        text.contains("Exit status: 0 done, 10 the judge said no"),
        "{text}"
    );
}

/// `-h` and `--help` print the same page at the top: the two options' long
/// help lives on each command's own `--help`, which keeps it.
#[test]
fn the_long_help_stays_on_each_commands_own_help() {
    let page = help(&["--help"]);
    assert_eq!(help(&["-h"]), page);
    assert!(!page.contains("fresh token"), "{page}");
    let scan = help(&["scan", "--help"]);
    // The plain line first, then today's words.
    assert!(
        scan.starts_with(
            "Read a program's C: its files, its functions, and what calls what\n\n\
             Scan the target and regenerate migration/facts.jsonl\n"
        ),
        "{scan}"
    );
    assert!(scan.contains("writes a fresh token"), "{scan}");
    assert!(scan.contains("`ruharness-events`"), "{scan}");
    // A command one level down has them too.
    let map = help(&["project", "map", "--help"]);
    assert!(map.contains("writes a fresh token"), "{map}");
}
