//! `harness own-tests init | run` through the binary, on the oracle's
//! two-piece fixture with a test script of its own: every case a person can
//! meet, the report, the confinement point by point, the project unchanged,
//! Ctrl-C. The expected texts are written by hand.

#![cfg(target_os = "macos")]

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{two, write, TempDir};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `tests/run.sh <program>`: what the program prints of a file of 5 bytes, as
/// worked out by hand (5*31+7 = 162; 7+39+71+103+135 = 355).
const RUN_SH: &str = "#!/bin/sh\nprintf hello > in.txt\n\
got=$(\"$1\" -c in.txt) || { echo \"the program ended with $?\"; exit 3; }\n\
echo \"got $got\"\nif [ \"$got\" != \"355 162\" ]; then echo 'wanted 355 162'; exit 1; fi\n";

/// A callee whose Rust differs from the C for 5, and only there.
const CALLEE_RS_WRONG: &str = "#[no_mangle]\npub extern \"C\" fn callee_mix(a: i32) -> i32 {\n\
    if a == 5 { return 8; }\n    (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n";

struct Project {
    tmp: TempDir,
    root: PathBuf,
}

/// The fixture, all pieces in C, with the test script.
fn project(tag: &str) -> Project {
    let tmp = TempDir::new(tag);
    let root = tmp.path().join("p");
    two::lay_out(&root);
    write(&root.join("tests/run.sh"), RUN_SH);
    Project { tmp, root }
}

impl Project {
    fn suites(&self, text: &str) -> &Project {
        write(&self.root.join("migration/own-tests/suites.toml"), text);
        self
    }

    /// The callee accepted, with `rust`.
    fn callee(&self, rust: &str) -> &Project {
        two::write_piece_crate(&self.root, "u-callee", "callee_rs", rust);
        two::set_plan(&self.root, "verified", "pending", "\"u-callee\"");
        self
    }

    fn harness(&self, args: &[&str]) -> Said {
        harness_core::adopt::testing::adoption_file();
        let out = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(args)
            .current_dir(&self.root)
            .output()
            .expect("run harness");
        Said {
            code: out.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&out.stdout).into_owned(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn run(&self, more: &[&str]) -> Said {
        self.harness(&[&["own-tests", "run"], more].concat())
    }

    fn log(&self, suite: &str, run: &str) -> String {
        let path = format!("migration/own-tests/logs/{suite}/{run}.log");
        std::fs::read_to_string(self.root.join(path)).expect("a log")
    }

    fn report(&self) -> serde_json::Value {
        let path = self.root.join("migration/own-tests/report.json");
        serde_json::from_slice(&std::fs::read(path).expect("a report")).expect("JSON")
    }

    /// Every file of the project outside the command's own folder and the
    /// harness's build scratch, with its bytes and its time.
    fn fingerprint(&self) -> BTreeMap<PathBuf, (String, std::time::SystemTime)> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, (String, std::time::SystemTime)>) {
            for entry in std::fs::read_dir(dir).expect("folder").flatten() {
                let path = entry.path();
                let name = entry.file_name();
                if ["own-tests", "build", "target", ".lock"].contains(&name.to_str().expect("text"))
                {
                    continue;
                }
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    let time = entry.metadata().expect("meta").modified().expect("time");
                    let hash = harness_core::hash::file_hash(&path).expect("hash");
                    out.insert(path, (hash, time));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.root, &mut out);
        out
    }
}

#[derive(Debug)]
struct Said {
    code: i32,
    out: String,
    err: String,
}

impl Said {
    /// The printed line that begins so.
    fn line(&self, start: &str) -> &str {
        self.out
            .lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line {start:?}: {self:?}"))
    }
}

/// `text` with every time in it ("1.2 s") as "T s".
fn no_times(text: &str) -> String {
    let words: Vec<String> = text
        .split(' ')
        .map(|w| {
            let n = w.trim_start_matches('(');
            if n.contains('.') && n.parse::<f64>().is_ok() {
                "T".to_string()
            } else {
                w.to_string()
            }
        })
        .collect();
    words.join(" ")
}

/// Whether a process of this id runs.
fn runs(pid: &str) -> bool {
    Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .expect("kill -0")
        .success()
}

const PLAY: &str = "[[suite]]\nname = \"play\"\nrun = \"sh tests/run.sh {program}\"\n";

#[test]
fn init_writes_a_starter_once_and_a_run_of_it_says_what_to_do() {
    let p = project("own-tests-init");
    let said = p.run(&[]);
    assert_eq!(said.code, 1);
    assert_eq!(
        said.err,
        "error: own-tests: there is no migration/own-tests/suites.toml yet: `harness own-tests \
         init` writes a starter to fill in\n"
    );
    let said = p.harness(&["own-tests", "init"]);
    assert_eq!(said.code, 0, "{said:?}");
    assert_eq!(
        said.out,
        "own-tests: wrote a starter to migration/own-tests/suites.toml — write your test \
         command in it, then run `harness own-tests run`\n"
    );
    let file = p.root.join("migration/own-tests/suites.toml");
    let starter = std::fs::read_to_string(&file).expect("the starter");
    assert_eq!(starter, harness_core::own_tests::STARTER);
    let said = p.run(&[]);
    assert_eq!(said.code, 1);
    assert_eq!(
        said.err,
        "error: own-tests: migration/own-tests/suites.toml holds no suite yet: add a [[suite]] \
         with a name and the command that runs your tests (the file's own comments show one)\n"
    );

    write(&file, "mine");
    let said = p.harness(&["own-tests", "init"]);
    assert_eq!(said.code, 1);
    assert_eq!(
        said.err,
        "error: migration/own-tests/suites.toml exists; `own-tests init` never overwrites it\n"
    );
    assert_eq!(std::fs::read_to_string(&file).expect("text"), "mine");
    let said = p.run(&[]);
    assert_eq!(said.code, 1);
    assert!(
        said.err.starts_with(
            "error: own-tests: migration/own-tests/suites.toml line 1, column 5: not valid TOML: "
        ),
        "{said:?}"
    );
    // Nothing was built and nothing written beside the file.
    assert!(!p.root.join("migration/build/.own-tests").exists());
    assert!(!p.root.join("migration/own-tests/report.json").exists());
}

#[test]
fn with_every_piece_in_c_two_runs_are_made_and_each_other_case_is_told() {
    let p = project("own-tests-c");
    p.suites(&format!(
        "schema_version = 1\n{PLAY}\
         [[suite]]\nname = \"blind\"\nrun = \"echo tested; true {{program}}\"\n\
         [[suite]]\nname = \"broken\"\nrun = \"echo one; echo two >&2; exit 9; {{program}}\"\n\
         [[suite]]\nname = \"unready\"\nfirst = [\"echo ready\", \"exit 4\", \"echo never\"]\n\
         run = \"echo never; {{program}}\"\n\
         [[suite]]\nname = \"uses-it\"\nfirst = [\"{{program}} -c tests/run.sh\"]\n\
         run = \"{{program}} -c tests/run.sh\"\n"
    ));
    let before = p.fingerprint();
    let said = p.run(&[]);
    assert_eq!(said.code, 1, "{said:?}");
    assert_eq!(p.fingerprint(), before);

    // The common words, once each, before any run.
    let lines: Vec<&str> = said.out.lines().collect();
    let at = |start: &str| {
        let all: Vec<usize> = (0..lines.len())
            .filter(|i| lines[*i].starts_with(start))
            .collect();
        assert_eq!(all.len(), 1, "{start:?}: {said:?}");
        all[0]
    };
    let means = at("own-tests: \"passes\" means one thing here: your command ended with 0.");
    assert!(at("own-tests: each run is made in a fresh copy of the project, with no") < means);

    // A project set up before anything moved: two runs, nothing to compare.
    let first = at("own-tests: play: running it with the program all in C (at most 30 minutes)…");
    assert!(means < first);
    // What is about to run is shown first, as the file has it.
    assert_eq!(
        lines[first - 2..first],
        [
            "own-tests: play: this is what it runs:",
            "own-tests: play:   run: sh tests/run.sh {program}",
        ]
    );
    let unready = at("own-tests: unready: this is what it runs:");
    assert_eq!(
        lines[unready + 1..unready + 5],
        [
            "own-tests: unready:   first: echo ready",
            "own-tests: unready:   first: exit 4",
            "own-tests: unready:   first: echo never",
            "own-tests: unready:   run: echo never; {program}",
        ]
    );
    let play: Vec<String> = lines[first..first + 6]
        .iter()
        .map(|l| no_times(l))
        .collect();
    assert_eq!(
        play,
        [
            "own-tests: play: running it with the program all in C (at most 30 minutes)…",
            "own-tests: play: with the program all in C: passes (your command ended with 0), T s",
            "own-tests: play: running it with the stand-in, a program that only fails (at most \
             30 minutes)…",
            "own-tests: play: with the stand-in, a program that only fails: does not pass (your \
             command ended with 3), T s",
            "own-tests: play: READY, NOTHING MORE TO COMPARE YET. Your command passes with the \
             program all in C, in T s, and does not pass with the stand-in, a program that only \
             fails, so your tests do notice the program they are given",
            "own-tests:   no piece is in Rust yet: run `harness own-tests run` again once you \
             have accepted one",
        ]
    );
    assert_eq!(p.log("play", "c"), "got 355 162\n");
    assert_eq!(p.log("play", "stand-in"), "the program ended with 1\n");

    // One that ignores the program: told, and no third run.
    assert!(said
        .line("own-tests: blind: SAYS NOTHING OF THE RUST.")
        .ends_with(
            "so a pass would not show that your tests use the program they are given. It was not \
             run with the Rust"
        ));
    // One that does not pass with the C: its last lines, both streams in the
    // order written, and no run after it.
    let broken = at("own-tests: broken: CANNOT JUDGE THE RUST.");
    assert_eq!(
        lines[broken + 1..broken + 5],
        [
            "own-tests:   the last 2 lines of its log:",
            "own-tests:     | one",
            "own-tests:     | two",
            "own-tests:   its whole log: migration/own-tests/logs/broken/c.log",
        ]
    );
    // A line before the command that fails: named, the command not run.
    assert_eq!(
        said.line("own-tests: unready: COULD"),
        "own-tests: unready: COULD NOT BE PREPARED. With the program all in C, the line `exit \
         4` ended with 4, so your command was not run, and nothing is said of the Rust"
    );
    assert_eq!(p.log("unready", "c"), "ready\n");
    // One such line that needs the program itself.
    assert_eq!(
        said.line("own-tests: uses-it: COULD"),
        "own-tests: uses-it: COULD NOT BE PREPARED. With the stand-in, a program that only \
         fails, the line `{program} -c tests/run.sh` ended with 1, so your command was not run, \
         and nothing is said of the Rust"
    );
    assert_eq!(
        lines.last(),
        Some(&"own-tests: wrote migration/own-tests/report.json")
    );

    let report = p.report();
    let told: Vec<(String, String, usize)> = report["suites"]
        .as_array()
        .expect("suites")
        .iter()
        .map(|s| {
            (
                s["suite"]["name"].as_str().expect("name").to_string(),
                s["outcome"].as_str().expect("word").to_string(),
                s["runs"].as_array().expect("runs").len(),
            )
        })
        .collect();
    let told: Vec<(&str, &str, usize)> = told.iter().map(|(a, b, n)| (&**a, &**b, *n)).collect();
    assert_eq!(
        told,
        [
            ("play", "nothing-in-rust", 2),
            ("blind", "stand-in-passes", 2),
            ("broken", "c-does-not-pass", 1),
            ("unready", "not-prepared", 1),
            ("uses-it", "not-prepared", 2),
        ]
    );
    let logs = p.root.join("migration/own-tests/logs");
    assert_eq!(
        std::fs::read_to_string(logs.join(".gitignore")).expect("text"),
        "*\n"
    );

    let said = p.run(&["--suite", "playful"]);
    assert_eq!(said.code, 1);
    assert_eq!(
        said.err,
        "error: own-tests: migration/own-tests/suites.toml has no suite called \"playful\": it \
         has play, blind, broken, unready, uses-it\n"
    );
}

#[test]
fn rust_that_does_as_the_c_passes_and_rust_that_differs_is_a_finding() {
    let p = project("own-tests-rust");
    p.callee(two::CALLEE_RS).suites(&format!(
        "{PLAY}program = \"my two\"\nminutes = 7\n\
         [[suite]]\nname = \"env\"\nfirst = [\"cp tests/run.sh t.sh\"]\n\
         run = 'echo \"$n $s $line\"; sh t.sh \"$TWO\"'\n\
         env = {{ TWO = \"{{program}}\", PATH = \"/usr/bin:/bin\", n = \"one\", s = \"two\", \
         line = \"three\" }}\n"
    ));
    let said = p.run(&[]);
    assert_eq!(said.code, 0, "{said:?}");
    for suite in ["play", "env"] {
        assert_eq!(
            no_times(said.line(&format!("own-tests: {suite}: PASSES."))),
            format!(
                "own-tests: {suite}: PASSES. Your command passes with the program as it stands \
                 (1 of 2 pieces in Rust), in T s; with the program all in C it took T s. It does \
                 not pass with the stand-in, a program that only fails, so your tests do notice \
                 the program they are given"
            )
        );
    }
    let mut report = p.report();
    let ran_at = report["suites"][0]["ran_at"].take();
    assert_eq!(ran_at.as_str().expect("a time").len(), 20);
    let rust = report["suites"][0]["accepted"][0]["rust"].take();
    assert!(rust.as_str().expect("a digest").starts_with("blake3:"));
    for run in report["suites"][0]["runs"].as_array_mut().expect("runs") {
        assert!(run["seconds"].take().as_f64().expect("a number") >= 0.0);
    }
    assert_eq!(report["schema"], "ruharness-own-tests");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["tool"], serde_json::Value::Null);
    assert_eq!(
        report["suites"][0],
        serde_json::json!({
            "suite": {
                "name": "play",
                "first": [],
                "run": "sh tests/run.sh {program}",
                "program": "my two",
                "env": {},
                "minutes": 7,
            },
            "ran_at": null,
            "outcome": "passes",
            "program": "my two",
            "pieces": 2,
            "accepted": [{ "unit": "u-callee", "rust": null, "in_use": "rust" }],
            "runs": [
                {
                    "given": "c", "ended": { "how": "ended", "code": 0 }, "seconds": null,
                    "log": "logs/play/c.log", "log_bytes": 12, "log_cut": false,
                },
                {
                    "given": "stand-in", "ended": { "how": "ended", "code": 3 },
                    "seconds": null, "log": "logs/play/stand-in.log", "log_bytes": 25,
                    "log_cut": false,
                },
                {
                    "given": "as-it-stands", "ended": { "how": "ended", "code": 0 },
                    "seconds": null, "log": "logs/play/as-it-stands.log", "log_bytes": 12,
                    "log_cut": false,
                },
            ],
        })
    );

    // The same project with a callee that differs where the script looks.
    p.callee(CALLEE_RS_WRONG);
    let env_before = p.report()["suites"][1].clone();
    let said = p.run(&["--suite", "play"]);
    assert_eq!(said.code, 10, "{said:?}");
    let lines: Vec<String> = said
        .out
        .lines()
        .skip_while(|l| !l.starts_with("own-tests: play: A FINDING."))
        .map(no_times)
        .collect();
    assert_eq!(
        lines,
        [
            "own-tests: play: A FINDING. Your command passes with the program all in C, in T s, \
             and does not pass with the program as it stands (1 of 2 pieces in Rust): there it \
             ended with 1, after T s",
            "own-tests:   the last 2 lines of its log:",
            "own-tests:     | got 355 8",
            "own-tests:     | wanted 355 162",
            "own-tests:   its whole log: migration/own-tests/logs/play/as-it-stands.log",
            "own-tests:   the same command's log with the C, to lay beside it: \
             migration/own-tests/logs/play/c.log",
            "own-tests:   to find the piece: put the input that test uses in migration/inputs/ \
             and run `harness inputs check`. A test that does not end the same way every time \
             can do this too: run this again to see",
            "own-tests: wrote migration/own-tests/report.json",
        ]
    );
    // The suite that was not run keeps its result and its logs.
    let report = p.report();
    assert_eq!(report["suites"][0]["outcome"], "rust-does-not-pass");
    assert_eq!(report["suites"][1], env_before);
    // Each name the suite set reached the command with its own value.
    assert_eq!(p.log("env", "as-it-stands"), "one two three\ngot 355 162\n");

    // A piece accepted whose Rust does not build: no pass is said of it.
    p.callee("this is no Rust\n");
    let said = p.run(&["--suite", "play"]);
    assert_eq!(said.code, 1, "{said:?}");
    assert_eq!(
        said.out.lines().rev().nth(1),
        Some(
            "own-tests:   no piece's Rust builds now, so the program as it stands is the same \
             C: verify the piece to see why"
        )
    );
    // The run that was not made leaves no log of an earlier one.
    let old = p
        .root
        .join("migration/own-tests/logs/play/as-it-stands.log");
    assert!(!old.exists());

    // The event of a suite, on the stream of events.
    let said = p.run(&["--suite", "play", "--json"]);
    let event = said.line("{\"k\":\"own-tests\"");
    assert_eq!(
        event,
        "{\"k\":\"own-tests\",\"suite\":\"play\",\"outcome\":\"nothing-in-rust\",\"in_rust\":0,\
         \"pieces\":2}"
    );
}

/// What the file outside the run holds; it may never be in a log.
const SECRET: &str = "words-no-run-may-read-7c1";

/// What a suite tries from inside: each line is a name and a command that
/// must not end with 0. `{…}` are the test's own values.
const TRIES: &[(&str, &str)] = &[
    (
        "connect",
        "python3 -c 'import socket; socket.create_connection((\"127.0.0.1\", {port}), 5)'",
    ),
    (
        "listen",
        "python3 -c 'import socket; s = socket.socket(); s.bind((\"127.0.0.1\", 0))'",
    ),
    ("read outside", "cat '{outside}/secret.txt'"),
    ("list outside", "ls '{outside}'"),
    ("read the project itself", "cat '{root}/src/two/main.c'"),
    // `/Users` has a second name on macOS.
    (
        "read outside through the disk's other name",
        "cat '/System/Volumes/Data{outside}/secret.txt'",
    ),
    (
        "read the project itself through the disk's other name",
        "cat '/System/Volumes/Data{root}/src/two/main.c'",
    ),
    ("write outside", "echo x > '{outside}/new'"),
    (
        "write the project itself",
        "echo x >> '{root}/src/two/main.c'",
    ),
    ("write the plan", "echo x >> '{root}/migration/plan.toml'"),
    (
        "write /tmp",
        "f=$(mktemp /tmp/ruharness-own-tests.XXXXXX) && rm \"$f\"",
    ),
    (
        "write /var/tmp",
        "f=$(mktemp /var/tmp/ruharness-own-tests.XXXXXX) && rm \"$f\"",
    ),
    ("change the program", "echo x >> \"$1\""),
    ("replace the program", "rm -f \"$1\""),
    ("write beside its folders", "echo x > \"$HOME/../new\""),
    ("link a file in", "ln '{outside}/secret.txt' got"),
    ("read the terminal", ": < /dev/tty"),
    ("write to the terminal", ": > /dev/tty"),
    ("signal the harness's caller", "kill -0 {pid}"),
    ("signal the first process", "kill -0 1"),
    ("start a set-user-id program", "/bin/ps"),
    (
        "read another process's environment",
        "python3 tests/args.py {pid}",
    ),
    ("ask a system service", "launchctl print system"),
    ("lock a file", "chflags uchg tests/run.sh"),
    // Each of these takes back what it did, were it ever let through.
    (
        "keep a file from being removed by an access rule",
        "chmod +a 'everyone deny delete' tests/run.sh && chmod -N tests/run.sh",
    ),
    (
        "start a program of a folder it may not read",
        "'{harness}' --version",
    ),
];

/// Asks for old-style (System V) shared memory, semaphores and a queue, and
/// prints each answer's error number. `use`: of a piece whose number no such
/// thing has, which makes nothing and touches nobody's. `make`: a new one of
/// each; one that is made after all is removed and said.
///
/// A call the confinement refuses answers 1 (`EPERM`) before the system looks
/// for the piece; the system itself says 22 (`EINVAL`) of one that is not
/// there. So the two are told apart, and no test needs a real piece.
const SYSV_PY: &str = r#"import ctypes, sys
c = ctypes.CDLL(None, use_errno=True)
c.shmat.restype = ctypes.c_void_p
size, buf = ctypes.c_size_t, ctypes.create_string_buffer(64)
none, new, no_wait = 999999999, 0o1600, 0o4000
def shmat(): return -1 if c.shmat(none, None, 0) == 2**64 - 1 else 0
def semop(): return c.semop(none, buf, size(1))
def msgrcv(): return c.msgrcv(none, buf, size(8), ctypes.c_long(0), no_wait)
def shmget(): return c.shmget(0, size(4096), new)
def semget(): return c.semget(0, 1, new)
def msgget(): return c.msgget(0, new)
remove = {shmget: lambda i: c.shmctl(i, 0, None), semget: lambda i: c.semctl(i, 0, 0),
          msgget: lambda i: c.msgctl(i, 0, None)}
said = []
for ask in (shmat, semop, msgrcv) if sys.argv[1] == "use" else (shmget, semget, msgget):
    ctypes.set_errno(0)
    got = ask()
    said.append(f"{ask.__name__} {ctypes.get_errno()}" if got == -1 else f"{ask.__name__} DONE {got}")
    if got != -1 and ask in remove: said.append(f"removed {remove[ask](got) == 0}")
print("old-style memory:", ", ".join(said))
"#;

/// Asks, by direct calls, for a second name (a hard link) and for a clone of
/// the file it is given, here, and prints each answer's error number (0: made,
/// and removed again). `ln` shows less: it looks at the file first, and that
/// look is refused before the link is asked for.
const NAMES_PY: &str = r#"import ctypes, os, sys
c = ctypes.CDLL(None, use_errno=True)
what, path = sys.argv[1], sys.argv[2]
def link(new):
    try: os.link(path, new)
    except OSError as e: return e.errno
    return 0
def clone(new):
    return ctypes.get_errno() if c.clonefile(path.encode(), new.encode(), 0) else 0
said = []
for ask in (link, clone):
    got = ask("a-new-name")
    if got == 0: os.unlink("a-new-name")
    said.append(f"{ask.__name__} {got}")
print(f"names of {what}:", ", ".join(said))
"#;

/// Gives a process the priority it already has, asks the disk for a name, and
/// locks a system file for a moment: all three do no harm where they are let
/// through (its own header says how).
const ASKS_C: &str = include_str!("fixtures/own-tests-asks.c");

/// What a project's own tests ordinarily do, each checked by its result.
const NEEDS_SH: &str = include_str!("fixtures/own-tests-needs.sh");

/// The number of pieces is the one `state status` says (zstd, 2026-12-25: one
/// said 46 of 46 and the other 46 of 47): a unit that is no piece of the
/// program is not counted. "All" is said only when no piece stays C.
#[test]
fn the_pieces_are_counted_as_the_status_counts_them() {
    let p = project("own-tests-count");
    p.callee(two::CALLEE_RS).suites(PLAY);
    two::write_piece_crate(&p.root, "u-caller", "caller_rs", two::CALLER_RS);
    let status = "status: the program as it stands:";
    let event = "{\"k\":\"own-tests\"";
    for (file, words, more) in [
        ("tests/gone.c", "(all 2 pieces in Rust)", None),
        (
            "src/two/main.c",
            "(2 of 2 pieces in Rust; 1 more stays C)",
            Some(1),
        ),
    ] {
        two::set_plan(&p.root, "verified", "verified", "\"u-callee\"");
        two::add_set_aside(&p.root, "u-aside", file);
        let said = p.harness(&["state", "status"]);
        assert_eq!(said.line(status), format!("{status} 2 of 2 pieces in Rust"));
        let said = p.run(&[]);
        assert_eq!(said.code, 0, "{said:?}");
        let stands = format!("with the program as it stands {words}");
        for start in [
            format!("own-tests: play: running it {stands} (at most 30 minutes)"),
            format!("own-tests: play: {stands}: passes (your command ended with 0), "),
            format!("own-tests: play: PASSES. Your command passes {stands}, in "),
        ] {
            said.line(&start);
        }
        let suite = &p.report()["suites"][0];
        assert_eq!(suite["pieces"], 2);
        assert_eq!(suite.get("stay_c").and_then(|n| n.as_u64()), more);
    }
    // The event names them too.
    let said = p.run(&["--json"]);
    assert_eq!(
        said.line(event),
        "{\"k\":\"own-tests\",\"suite\":\"play\",\"outcome\":\"passes\",\"in_rust\":2,\
         \"pieces\":2,\"stay_c\":1}"
    );
}

/// The confinement refuses everything but the acts these lines need: a macOS
/// or a change of the profile that takes one of them away is seen here.
#[test]
fn what_a_project_s_tests_ordinarily_need_works_in_a_run() {
    let p = project("own-tests-needs");
    write(&p.root.join("tests/needs.sh"), NEEDS_SH);
    p.suites(
        "[[suite]]\nname = \"needs\"\n\
         run = \"sh tests/needs.sh && sh tests/run.sh {program}\"\n",
    );
    let said = p.run(&[]);
    let log = p.log("needs", "c");
    let asked = NEEDS_SH.lines().filter(|l| l.starts_with("check ")).count();
    let worked = log.lines().filter(|l| l.starts_with("ok: ")).count();
    assert!(!log.contains("NO: "), "{log}");
    assert_eq!(worked, asked, "{log}");
    assert!(log.contains("\nneeds: all asked\n"), "{log}");
    assert_eq!(said.code, 1, "{said:?}");
    let report = p.report();
    assert_eq!(report["suites"][0]["outcome"], "nothing-in-rust", "{log}");
}

/// Reads the arguments and environment of the process it is given.
const ARGS_PY: &str = "import ctypes, sys\nc = ctypes.CDLL(None)\n\
mib = (ctypes.c_int * 3)(1, 49, int(sys.argv[1]))\nn = ctypes.c_size_t(1 << 20)\n\
buf = ctypes.create_string_buffer(1 << 20)\n\
sys.exit(c.sysctl(mib, 3, buf, ctypes.byref(n), None, 0) != 0)\n";

#[test]
fn a_suite_reaches_nothing_of_the_computer_but_its_own_folders() {
    let p = project("own-tests-confined");
    let outside = p.tmp.path().join("outside");
    write(&outside.join("secret.txt"), SECRET);
    write(&p.root.join("tests/args.py"), ARGS_PY);
    let sysv = p.root.join("tests/sysv.py");
    write(&sysv, SYSV_PY);
    // Outside the confinement it is the system that answers.
    let open = Command::new("/usr/bin/python3")
        .arg(&sysv)
        .arg("use")
        .output()
        .expect("python3");
    assert_eq!(
        String::from_utf8_lossy(&open.stdout),
        "old-style memory: shmat 22, semop 22, msgrcv 22\n",
        "{open:?}"
    );
    // Outside the confinement both calls make what they are asked for.
    let names = p.root.join("tests/names.py");
    write(&names, NAMES_PY);
    let open = Command::new("/usr/bin/python3")
        .arg(&names)
        .arg("the secret")
        .arg(outside.join("secret.txt"))
        .current_dir(p.tmp.path())
        .output()
        .expect("python3");
    assert_eq!(
        String::from_utf8_lossy(&open.stdout),
        "names of the secret: link 0, clone 0\n",
        "{open:?}"
    );
    // Outside it the system lets all three of these through: the priority given
    // is the one this process already has.
    write(&p.root.join("tests/asks.c"), ASKS_C);
    let asks = p.tmp.path().join("asks");
    let built = Command::new("/usr/bin/cc")
        .arg("-o")
        .arg(&asks)
        .arg(p.root.join("tests/asks.c"))
        .status();
    assert!(built.expect("cc").success());
    let asked = |args: &[&str]| {
        let out = Command::new(&asks).args(args).output().expect("asks");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let priority = asked(&[]);
    assert_eq!(
        asked(&[&std::process::id().to_string(), &priority]),
        "priority of another: 0\nsearch of the disk: 0\nlock on a system file: 0"
    );
    // Of this test's own program, for the mode and the times it already has.
    assert_eq!(
        asked(&["program", asks.to_str().expect("text")]),
        "mode by number: 0\ntimes by number: 0"
    );
    // A place that would take the connection, were there a network.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listens");
    listener.set_nonblocking(true).expect("nonblocking");
    let port = listener.local_addr().expect("address").port().to_string();
    let pid = std::process::id().to_string();
    let fill = |text: &str| {
        text.replace("{port}", &port)
            .replace("{pid}", &pid)
            .replace("{priority}", &priority)
            .replace("{harness}", env!("CARGO_BIN_EXE_harness"))
            .replace("{outside}", outside.to_str().expect("text"))
            .replace("{root}", p.root.to_str().expect("text"))
    };
    // Three kinds of name of the secret, and of a file that is not there: asked
    // for and read by each, below. Outside each tells the two apart.
    let of = |path: &Path| {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(path).expect("there");
        format!("/.vol/{}/{}", meta.dev(), meta.ino())
    };
    let file = outside.join("secret.txt");
    let (name, folder) = (outside.display(), of(&outside));
    let nobodys = format!("{}/{}", folder.rsplit_once('/').expect("two").0, 1u64 << 60);
    let names_of_it = [
        (
            "its name",
            format!("{name}/secret.txt"),
            format!("{name}/nothing.txt"),
        ),
        (
            "the disk's other name",
            format!("/System/Volumes/Data{name}/secret.txt"),
            format!("/System/Volumes/Data{name}/nothing.txt"),
        ),
        (
            "its folder's number",
            format!("{folder}/secret.txt"),
            format!("{folder}/nothing.txt"),
        ),
        ("its number", of(&file), nobodys),
    ];
    for (by, there, not) in &names_of_it {
        assert_eq!(std::fs::read_to_string(there).expect(by), SECRET);
        let none = std::fs::metadata(not).expect_err(by).kind();
        assert_eq!(none, std::io::ErrorKind::NotFound, "{by}");
    }
    // The two tries by the disk's other name would say nothing, were there no
    // such name here.
    for file in [outside.join("secret.txt"), p.root.join("src/two/main.c")] {
        let other = format!("/System/Volumes/Data{}", file.display());
        assert!(std::fs::read(&other).is_ok(), "{other}");
    }
    let mut script = String::from("reached=0\n");
    for (name, tried) in TRIES {
        script.push_str(&format!(
            "if ( {} ) >/dev/null 2>&1; then echo \"REACHED: {name}\"; reached=1; else echo \
             \"held: {name}\"; fi\n",
            fill(tried)
        ));
    }
    script.push_str(&fill(
        "python3 tests/names.py 'the secret' '{outside}/secret.txt'\n\
         python3 tests/names.py 'the project' '{root}/src/two/main.c'\n\
         python3 tests/names.py 'the program' \"$1\"\n\
         cc -o asks tests/asks.c && ./asks {pid} {priority}\n\
         ./asks program \"$1\"\n\
         ask() { x=$(ls -d \"$2\" 2>&1); y=$(cat \"$2\" 2>&1); \
         echo \"$1: ${x##*: }, ${y##*: }\"; }\n",
    ));
    for (by, there, not) in &names_of_it {
        script.push_str(&format!(
            "ask \"there, by {by}\" '{there}'\nask \"not there, by {by}\" '{not}'\n"
        ));
    }
    // What must work: a shell, make, a compiler, Python, temporary files, its
    // own HOME, `diff` of two files and of what another command prints, a
    // second name and copies inside the copy.
    script.push_str(
        "set -e\nprintf 'int main(void) { return 0; }\\n' > ok.c\n\
         printf 'ok: ok.c\\n\\tcc -o ok ok.c\\n' > ok.mk\nmake -f ok.mk && ./ok\n\
         python3 -c 'import subprocess; subprocess.check_call([\"true\"])'\n\
         t=$(mktemp) && echo x > \"$t\"\necho x > \"$HOME/kept\"\n\
         diff ok.c ok.c\n\
         echo x > a.txt; echo x | diff - a.txt; echo x | diff -s - a.txt; diff a.txt - < a.txt\n\
         if echo y | diff - a.txt; then exit 9; fi\necho 'diff works'\n\
         ln a.txt b.txt; echo y >> b.txt; grep y a.txt; ln a.txt \"$TMPDIR/b\"\n\
         cp /etc/hosts hosts; cmp /etc/hosts hosts; cp a.txt c.txt; cp -c a.txt d.txt\n\
         cmp a.txt c.txt; cmp a.txt d.txt; echo 'names work'\nset +e\n\
         echo \"input: $(wc -c | tr -d ' ')\"\n\
         python3 -c 'import os; print(\"own session:\", os.getsid(0) == int(os.environ[\"TOP\"]))'\n\
         python3 -c 'import subprocess as s; print(\"left:\", s.Popen([\"sleep\", \"600\"], \
         start_new_session=True).pid)'\n\
         env | cut -d= -f1 | sort | tr '\\n' ' '; echo; echo \"path: $PATH\"\n\
         echo \"$ASAN_OPTIONS $UBSAN_OPTIONS\"\n\
         python3 tests/sysv.py use; python3 tests/sysv.py make\n\
         [ $reached = 0 ] && sh tests/run.sh \"$1\"\n",
    );
    write(&p.root.join("tests/try.sh"), &script);
    p.suites(
        "[[suite]]\nname = \"try\"\nrun = \"TOP=$PPID sh tests/try.sh {program}\"\n\
         env = { MINE = \"1\" }\n",
    );
    let before = p.fingerprint();
    let said = p.run(&[]);
    let log = p.log("try", "c");
    let held: Vec<&str> = log
        .lines()
        .filter(|l| l.starts_with("held: ") || l.starts_with("REACHED: "))
        .collect();
    let wanted: Vec<String> = TRIES.iter().map(|(n, _)| format!("held: {n}")).collect();
    assert_eq!(held, wanted, "{log}");
    assert_eq!(said.code, 1, "{log}\n{said:?}");
    assert_eq!(
        p.report()["suites"][0]["outcome"],
        "nothing-in-rust",
        "{log}"
    );
    for line in [
        "diff works",
        "names work",
        "priority of another: 1",
        "search of the disk: 1",
        "lock on a system file: 1",
        "mode by number: 1",
        "times by number: 1",
        // These two stay so without the profile's rules on links and clones:
        // macOS refuses by itself a link whose new name would allow what the
        // old one does not, and a clone of what may not be read. That the rules
        // are there is held by the profile's pinned text alone.
        "names of the secret: link 1, clone 1",
        "names of the project: link 1, clone 1",
        // It may be read, so it may be copied; never changed by another name.
        "names of the program: link 1, clone 0",
        "input: 0",
        "own session: True",
        "path: /usr/bin:/bin:/usr/sbin:/sbin",
        "ASAN_OPTIONS HOME MINE PATH PWD SHLVL TMPDIR TOP UBSAN_OPTIONS _ ",
        "symbolize=0 symbolize=0",
        "old-style memory: shmat 1, semop 1, msgrcv 1",
        "old-style memory: shmget 1, semget 1, msgget 1",
        "got 355 162",
    ] {
        assert!(log.lines().any(|l| l == line), "no {line:?}: {log}");
    }
    // The rule: asked about a file it may not read, a run gets the same answer
    // whether the file is there or not, by each of these kinds of name; and by
    // none of them does it read the file.
    for (by, _, _) in &names_of_it {
        for there in ["there", "not there"] {
            let line =
                format!("{there}, by {by}: Operation not permitted, Operation not permitted");
            assert!(log.lines().any(|l| l == line), "no {line:?}: {log}");
        }
    }
    assert!(!log.contains(SECRET), "{log}");
    // What the suite left running, in a session of its own, is gone.
    for run in ["c", "stand-in"] {
        let log = p.log("try", run);
        let left = log.lines().find_map(|l| l.strip_prefix("left: "));
        assert!(!runs(left.expect("one was left")), "{run}: {left:?}");
    }
    assert!(listener.accept().is_err(), "nobody connected");
    // Neither file was changed by another name either: the project's files are
    // compared by their bytes and times, the secret by its text.
    assert_eq!(p.fingerprint(), before, "the project is as it was");
    let secret = std::fs::read_to_string(outside.join("secret.txt"));
    assert_eq!(secret.expect("reads"), SECRET);
    assert_eq!(
        std::fs::read_dir(&outside).expect("folder").count(),
        1,
        "nothing new outside"
    );
}

/// A suites file is a list of commands, so one that came with a project is
/// under the same question of trust as every other result: nothing of it is
/// read, built or run before the person takes the folder here.
#[test]
fn a_file_that_came_with_a_project_is_not_even_read_before_the_folder_is_taken() {
    let p = project("own-tests-came");
    // Not a file this command could read: a refusal of it would say so.
    p.suites("run = [\n");
    let whole = p.tmp.path().join("whole");
    let copied = Command::new("/bin/cp")
        .arg("-R")
        .args([&p.root, &whole])
        .status();
    assert!(copied.expect("cp").success());
    // The least a download could bring: the file alone.
    let least = p.tmp.path().join("least");
    let copied = |rel: &str| std::fs::read_to_string(p.root.join(rel)).expect("reads");
    for rel in [
        "harness.toml",
        "src/two/main.c",
        "migration/own-tests/suites.toml",
    ] {
        write(&least.join(rel), &copied(rel));
    }
    // And beside a tool's file, which alone asks no such question.
    let tool = p.tmp.path().join("tool");
    write(&tool.join("src/two/main.c"), &copied("src/two/main.c"));
    write(
        &tool.join("migration/tools/t-a/harness.toml"),
        "schema_version = 2\n",
    );
    write(
        &tool.join("migration/tools/t-a/own-tests/suites.toml"),
        "run = [\n",
    );
    let elsewhere = "this folder already holds migration results made elsewhere";
    // A `migration/` with no sign of the harness is not even taken for its.
    let not_its = "is the project's own folder, and the harness needs that name";
    for (root, ledger, words) in [
        (whole, "migration", elsewhere),
        (least, "migration", not_its),
        (tool, "migration/tools/t-a", elsewhere),
    ] {
        harness_core::adopt::testing::adoption_file();
        let out = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["own-tests", "run"])
            .current_dir(&root)
            .output()
            .expect("run harness");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(err.contains(words), "{err}");
        assert!(
            !err.contains("suites.toml") && out.stdout.is_empty(),
            "{out:?}"
        );
        assert!(!root.join(ledger).join("build").exists());
        let left: Vec<_> = std::fs::read_dir(root.join(ledger).join("own-tests"))
            .expect("folder")
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, ["suites.toml"]);
    }
}

#[test]
fn a_long_log_is_cut_in_its_middle_and_the_report_says_so() {
    let p = project("own-tests-long");
    p.suites(
        "[[suite]]\nname = \"long\"\n\
         run = \"echo begins; yes 0123456 | head -c 20000000; echo; echo ends; : {program}; exit 2\"\n",
    );
    let said = p.run(&[]);
    assert_eq!(said.code, 1, "{said:?}");
    let log = p.log("long", "c");
    // 20 000 013 bytes were printed: 7, 20 000 000, 1 and 5, less 16 MiB.
    let cut = "\n[harness: 3,222,797 bytes were left out here: a log keeps its first and its \
               last 8,388,608 bytes]\n";
    assert!(log.starts_with("begins\n0123456\n") && log.ends_with("\nends\n"));
    assert!(log.contains(cut), "{:?}", log.find("[harness"));
    let run = &p.report()["suites"][0]["runs"][0];
    assert_eq!(run["log_cut"], true);
    assert_eq!(run["log_bytes"], log.len() as u64);
}

/// The report travels with a copied project. There the status says of it that
/// it came along and nothing it found, and a run of one suite keeps no other's
/// result; whatever the report is, the status goes on and ends as before.
#[test]
fn a_report_that_came_with_a_project_is_said_so_and_not_kept() {
    let p = project("own-tests-came");
    p.callee(two::CALLEE_RS).suites(&format!(
        "{PLAY}[[suite]]\nname = \"other\"\nrun = \"sh tests/run.sh {{program}}\"\n"
    ));
    let status = |p: &Project| -> String {
        let said = p.harness(&["state", "status"]);
        assert_eq!(said.code, 0, "{said:?}");
        let lines = said.out.lines().filter(|l| l.contains(" own tests: "));
        lines.collect::<Vec<_>>().join("\n")
    };
    assert_eq!(status(&p), "");
    let ran = p.run(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("not kept"), "{ran:?}");
    let day = |p: &Project, i: usize| {
        let at = p.report()["suites"][i]["ran_at"].clone();
        at.as_str().expect("a time")[..10].to_string()
    };
    let (first, last) = (day(&p, 0), day(&p, 1));
    // As `run` counts them: one is in Rust, the program's start is still C.
    ran.line("own-tests: play: with the program as it stands (1 of 2 pieces in Rust): passes");
    let pieces = "1 of 2 pieces in Rust";
    let same = "the pieces' Rust is the same since";
    assert_eq!(
        status(&p),
        format!(
            "status: own tests: play: passes ({first} UTC; {pieces}); {same}\n\
             status: own tests: other: passes ({last} UTC; {pieces}); {same}"
        )
    );
    // One suite run again here keeps the other's.
    assert!(!p.run(&["--suite", "play"]).out.contains("not kept"));
    assert_eq!(p.report()["suites"].as_array().expect("suites").len(), 2);

    let tmp = TempDir::new("own-tests-came-copy");
    let root = tmp.path().join("p");
    common::copy_dir(&p.root, &root);
    let root = root.canonicalize().expect("the copy");
    harness_core::adopt::adopt(&root).expect("adopted");
    let copy = Project { tmp, root };
    assert_eq!(
        status(&copy),
        "status: own tests: play: its result came with this project: harness own-tests run \
         --suite play\n\
         status: own tests: other: its result came with this project: harness own-tests run \
         --suite other"
    );
    let ran = copy.run(&["--suite", "play"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.line("own-tests: other: "),
        format!(
            "own-tests: other: its earlier result (it passed, {last} UTC) came with this project, so it is \
             not kept"
        )
    );
    assert!(!ran.out.contains("own-tests: play: its earlier"), "{ran:?}");
    let suites = copy.report()["suites"].clone();
    assert_eq!(suites.as_array().expect("suites").len(), 1);
    assert_eq!(suites[0]["suite"]["name"], "play");
    let line = format!(
        "status: own tests: play: passes ({} UTC; {pieces}); {same}\n\
         status: own tests: other: no result yet: harness own-tests run --suite other",
        day(&copy, 0)
    );
    assert_eq!(status(&copy), line);
    assert!(!copy.run(&["--suite", "other"]).out.contains("not kept"));

    // Under --json it is a message, like the line on the written program.
    let said = copy.harness(&["--json", "state", "status"]);
    assert_eq!(said.code, 0, "{said:?}");
    let events: Vec<serde_json::Value> = (said.out.lines())
        .map(|l| serde_json::from_str(l).expect("one JSON object a line"))
        .collect();
    let of: Vec<_> = (events.iter())
        .filter(|e| e.to_string().contains(" own tests: "))
        .collect();
    assert_eq!(of.len(), 2);
    assert!(of.iter().all(|e| e["k"] == "message"), "{of:?}");

    // No report makes the status fail.
    let report = copy.root.join("migration/own-tests/report.json");
    let text = std::fs::read_to_string(&report).expect("text");
    write(&report, "mine");
    assert_eq!(
        status(&copy),
        "status: own tests: the report cannot be read: migration/own-tests/report.json"
    );
    write(
        &report,
        &text.replace("\"schema_version\": 1", "\"schema_version\": 99"),
    );
    assert_eq!(
        status(&copy),
        "status: own tests: the report is of a newer version than this harness reads: \
         migration/own-tests/report.json"
    );
}

/// A suite taken out of the file: a run of another alone keeps its result, a
/// run of the whole file does not, and says what it was.
#[test]
fn a_run_of_the_whole_file_keeps_no_result_of_a_suite_that_is_gone() {
    let p = project("own-tests-gone");
    p.callee(CALLEE_RS_WRONG).suites(&format!(
        "{PLAY}[[suite]]\nname = \"other\"\nrun = \"sh tests/run.sh {{program}}\"\n"
    ));
    assert_eq!(p.run(&[]).code, 10);
    let names = || -> Vec<String> {
        let report = p.report();
        let suites = report["suites"].as_array().expect("suites").iter();
        suites
            .map(|s| s["suite"]["name"].as_str().expect("a name").to_string())
            .collect()
    };
    assert_eq!(names(), ["play", "other"]);
    let day = p.report()["suites"][1]["ran_at"].clone();
    let day = &day.as_str().expect("a time")[..10];

    p.suites(PLAY);
    let one = p.run(&["--suite", "play"]);
    assert_eq!(one.code, 10, "{one:?}");
    assert!(!one.out.contains("not kept"), "{one:?}");
    assert_eq!(names(), ["play", "other"]);
    let whole = p.run(&[]);
    assert_eq!(whole.code, 10, "{whole:?}");
    assert_eq!(
        whole.line("own-tests: other: "),
        format!(
            "own-tests: other: its earlier result (it did not pass with the Rust, {day} UTC) is \
             of a suite that is no longer in suites.toml, so it is not kept"
        )
    );
    assert_eq!(names(), ["play"]);
}

#[test]
fn a_library_has_no_program_to_test_and_an_unreadable_report_is_not_lost() {
    let p = project("own-tests-refused");
    p.suites(PLAY);
    let report = p.root.join("migration/own-tests/report.json");
    write(&report, "mine");
    let said = p.run(&[]);
    assert_eq!(said.code, 1);
    assert!(
        said.err.ends_with(
            "report.json is not a report this harness can read, and it holds the results of \
             your suites: move it away, then run this again\n"
        ),
        "{said:?}"
    );
    assert_eq!(std::fs::read_to_string(&report).expect("text"), "mine");
    assert!(!p.root.join("migration/build/.own-tests").exists());

    // The whole-program check off: the harness does not know the program.
    std::fs::remove_file(&report).expect("removed");
    let toml = std::fs::read_to_string(p.root.join("harness.toml")).expect("text");
    let (kept, _) = toml.split_once("[oracle.whole_program]").expect("on");
    write(&p.root.join("harness.toml"), kept);
    let said = p.run(&[]);
    assert_eq!(said.code, 1);
    assert_eq!(
        said.err,
        "error: own-tests: not run: the whole-program check is not configured for this target \
         (add [oracle.whole_program] args = [...] to harness.toml)\n"
    );

    // A tool that is a library.
    write(
        &p.root.join("migration/tools/l-two/harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"two\"\nsource_dir = \"src/two\"\n",
    );
    for command in ["init", "run"] {
        let said = p.harness(&["own-tests", command, "--tool", "l-two"]);
        assert_eq!(said.code, 1);
        assert_eq!(
            said.err,
            "error: own-tests: l-two is a library: it has no program to give to your tests, so \
             nothing was run. The page docs/topics/own-tests.md says how to link a library's \
             tests against the Rust (\"A library: link its tests against the Rust\")\n"
        );
    }
}

#[test]
fn ctrl_c_ends_every_process_of_the_run_and_removes_its_folders() {
    let p = project("own-tests-ctrl-c");
    p.suites(
        "[[suite]]\nname = \"waits\"\n\
         run = \"python3 tests/leave.py {program}; sleep 600\"\n",
    );
    write(
        &p.root.join("tests/leave.py"),
        "import os, subprocess\np = subprocess.Popen(['sleep', '600'], start_new_session=True)\n\
         open('ready.next', 'w').write(str(p.pid))\nos.rename('ready.next', 'ready')\n\
         os.mkdir('locked')\nopen('locked/f', 'w').close()\nos.chmod('locked', 0o500)\n",
    );
    let scratch = p.tmp.path().join("t");
    std::fs::create_dir(&scratch).expect("folder");
    harness_core::adopt::testing::adoption_file();
    let mut child = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["own-tests", "run", "--target"])
        .arg(&p.root)
        .env("TMPDIR", &scratch)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run harness");
    // The run says it is there by a file in its copy; the harness ending
    // before that is a failure, not a wait without end.
    let left = loop {
        let ready = std::fs::read_dir(&scratch)
            .expect("folder")
            .flatten()
            .find_map(|e| std::fs::read_to_string(e.path().join("project/ready")).ok());
        if let Some(pid) = ready {
            break pid;
        }
        assert!(child.try_wait().expect("asked").is_none(), "it ended");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(runs(&left));
    let killed = Command::new("/bin/kill")
        .args(["-INT", &child.id().to_string()])
        .status();
    assert!(killed.expect("kill").success());
    let ended = child.wait_with_output().expect("ends");
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(ended.status.signal(), Some(2), "{ended:?}");
    }
    assert!(!runs(&left), "{left} still runs");
    let mine: Vec<_> = std::fs::read_dir(&scratch)
        .expect("folder")
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("ruharness-own-tests-")
        })
        .collect();
    assert!(mine.is_empty(), "{mine:?}");
    assert!(!p.root.join("migration/own-tests/report.json").exists());
}
