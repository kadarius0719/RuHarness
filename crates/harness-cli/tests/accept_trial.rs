//! `harness project accept` settles how a program is run (docs/SCHEMAS.md
//! "`harness project accept`", "The trial"), through the binary on small
//! C programs built in each test: tried with no flags, the whole-program
//! check goes on when every run ends well, one prints and they do not all
//! print the same; `--run-with`
//! writes the person's flags whatever the trial shows, held to the check's
//! own rule; a section already there is carried over untried. After each,
//! `harness verify` on the tool's piece `u-add` shows the check the file
//! says: the setting accept wrote is the one the judge reads.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh, canonical temporary folder, removed on drop.
struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!(
            "harness-cli-trial-{tag}-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir.canonicalize().unwrap())
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.0.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    fn arg(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        common::remove_unless_failed(std::slice::from_ref(&self.0));
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

fn harness(args: &[&str]) -> Run {
    let file = harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .env(harness_core::adopt::ADOPTED_ENV, file)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

const TOOL: &str = "migration/tools/t-main/harness.toml";

/// The project: `src/main.c` (given), which calls `add` of `src/add.c`;
/// recorded as made here, its configuration stated, mapped.
fn project(main_c: &str) -> Tmp {
    let tmp = Tmp::new("p");
    tmp.write("src/add.h", "int add(int a, int b);\n");
    tmp.write(
        "src/add.c",
        "#include \"add.h\"\nint add(int a, int b) { return a + b; }\n",
    );
    tmp.write("src/main.c", main_c);
    harness_core::adopt::testing::adopt(&tmp.0);
    tmp.write(
        "migration/map/config.toml",
        "[[configuration]]\nname = \"plain\"\nfrom = \"stated\"\nflags = []\n",
    );
    let run = harness(&["project", "map", "--target", tmp.arg()]);
    assert_eq!(run.code, 0, "{}", run.all());
    tmp
}

fn accept(tmp: &Tmp, extra: &[&str]) -> Run {
    let mut args = vec!["project", "accept", "t-main", "--target", tmp.arg()];
    args.extend(extra);
    harness(&args)
}

/// Accepted: exit 0.
fn accepted(tmp: &Tmp, extra: &[&str]) -> Run {
    let run = accept(tmp, extra);
    assert_eq!(run.code, 0, "{}", run.all());
    run
}

fn refused(run: &Run, says: &str) {
    assert_eq!(run.code, 1, "{}", run.all());
    assert_eq!(
        run.stderr.trim_end(),
        format!("error: {says}"),
        "{}",
        run.all()
    );
}

/// The tool's `[oracle.whole_program] args`, as every command loads them;
/// `None` when the check is off.
fn args_of(tmp: &Tmp) -> Option<String> {
    let c = harness_core::config::TargetConfig::load_file(&tmp.0.join(TOOL), &tmp.0).unwrap();
    c.oracle.get("whole_program").map(|w| w["args"].to_string())
}

/// A program that prints the file it is given (its last argument).
const CAT_C: &str = "#include <stdio.h>\n#include \"add.h\"\n\
int main(int argc, char **argv) {\n\
    FILE *f; int c; int n = 0;\n\
    if (argc < 2) return 2;\n\
    f = fopen(argv[argc - 1], \"rb\");\n\
    if (!f) return 1;\n\
    while ((c = fgetc(f)) != EOF) { putchar(c); n = add(n, 1); }\n\
    fclose(f);\n    return 0;\n}\n";

/// A program that needs `-9` before the file, else says its usage.
const NEEDS_9_C: &str = "#include <stdio.h>\n#include <string.h>\n#include \"add.h\"\n\
int main(int argc, char **argv) {\n\
    FILE *f; int c; int n = 0;\n\
    if (argc != 3 || strcmp(argv[1], \"-9\") != 0) {\n\
        fprintf(stderr, \"Usage: squeeze -9 infile\\n\");\n        return 1;\n    }\n\
    f = fopen(argv[2], \"rb\");\n\
    if (!f) return 1;\n\
    while ((c = fgetc(f)) != EOF) { putchar(c); n = add(n, 1); }\n\
    fclose(f);\n    return 0;\n}\n";

/// A program that prints nothing.
const QUIET_C: &str = "#include \"add.h\"\nint main(void) { return add(0, 0); }\n";

/// A program that never ends.
const HANG_C: &str = "#include \"add.h\"\n\
int main(void) { volatile int n = 0; for (;;) { n = add(n, 1); } return 0; }\n";

/// `u-add`'s test program and hand-written Rust.
const DRIVER_C: &str = "#include <stdio.h>\n#include \"add.h\"\n\
int main(void) {\n    int i;\n\
    for (i = -20; i < 20; i++) printf(\"%d\\n\", add(i, i * 7 - 3));\n\
    return 0;\n}\n";

const ADD_RS: &str = "#[no_mangle]\npub extern \"C\" fn add(a: i32, b: i32) -> i32 {\n    \
a.wrapping_add(b)\n}\n";

/// `u-add`'s Rust kept memory and state per thread would be found in: a
/// leak of nothing (a box of `()` takes no memory) and a per-thread
/// counter, beside a comment that names them and is not a finding.
const ADD_WORTH_KNOWING_RS: &str = "// Box::leak and thread_local! in a comment are not found.\n\
thread_local! {\n    static CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };\n}\n\
#[no_mangle]\npub extern \"C\" fn add(a: i32, b: i32) -> i32 {\n    \
let _kept: &'static mut () = Box::leak(Box::new(()));\n    \
CALLS.with(|c| c.set(c.get() + 1));\n    a.wrapping_add(b)\n}\n";

/// Scan and plan the tool, give `u-add` its test program, Rust and oracle.
fn prepare_piece(tmp: &Tmp) {
    prepare_piece_with(tmp, ADD_RS);
}

/// [`prepare_piece`] with `rs` as `u-add`'s Rust.
fn prepare_piece_with(tmp: &Tmp, rs: &str) {
    for cmd in ["scan", "plan"] {
        let r = harness(&[cmd, "--target", tmp.arg(), "--tool", "t-main"]);
        assert_eq!(r.code, 0, "{cmd}: {}", r.all());
    }
    let unit = "migration/tools/t-main/units/u-add";
    tmp.write(&format!("{unit}/driver.c"), DRIVER_C);
    tmp.write(
        &format!("{unit}/add_rs/Cargo.toml"),
        "[package]\nname = \"add_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n[profile.release]\npanic = \"abort\"\n",
    );
    tmp.write(&format!("{unit}/add_rs/src/lib.rs"), rs);
    let plan_rel = "migration/tools/t-main/plan.toml";
    let plan = tmp.read(plan_rel);
    let mut blocks: Vec<String> = plan.split("[[unit]]").map(str::to_string).collect();
    let at = blocks
        .iter()
        .position(|b| b.contains("id = \"u-add\""))
        .unwrap_or_else(|| panic!("no u-add: {plan}"));
    blocks[at] = format!(
        "{}\n\n[unit.oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"{unit}/driver.c\"\nrust_crate = \"add_rs\"\nreplaces = [\"src/add.c\"]\n\n",
        blocks[at].trim_end()
    );
    tmp.write(plan_rel, &blocks.join("[[unit]]"));
}

/// `harness verify u-add` on the tool: its screen.
fn verify(tmp: &Tmp) -> Run {
    harness(&[
        "verify",
        "u-add",
        "--target",
        tmp.arg(),
        "--tool",
        "t-main",
        "--allow-unsandboxed",
    ])
}

/// The way out a trial's line gives.
fn way_out(tmp: &Tmp) -> String {
    format!(
        "say how the program is run, for example harness project accept t-main --target {} \
         --run-with=<flags>",
        tmp.arg()
    )
}

/// A program that prints its input: no flags turn the check on with
/// `args = []` (the line, the file, verify); `--run-with` then changes it,
/// and the closing line names the piece already in Rust to re-check; a
/// section written by hand is carried over untried.
#[test]
fn a_program_that_prints_its_input_turns_the_check_on() {
    let tmp = project(CAT_C);
    let run = accepted(&tmp, &[]);
    let line = "project accept t-main: run on the three sample files with no flags, the program \
                printed 30,014 bytes, 16,384 bytes and nothing, and ended well each time: the \
                whole-program check is on, the program run with no flags. If it should be run \
                with flags, accept it again with --run-with.";
    assert!(run.stdout.contains(&format!("{line}\n")), "{}", run.stdout);
    assert_eq!(run.stdout.lines().count(), 2, "{}", run.stdout);
    assert_eq!(args_of(&tmp).as_deref(), Some("[]"));
    let text = tmp.read(TOOL);
    assert!(
        text.contains("[oracle.whole_program]\nargs = []\n"),
        "{text}"
    );
    assert!(!text.contains("# args ="), "{text}");
    // The trial's scratch folder is gone.
    assert!(!tmp.0.join("migration/tools/t-main/build").exists());

    prepare_piece(&tmp);
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    for says in [
        "verify: [PASS] whole-program:sample_text.txt — 30014 bytes identical",
        "verify: [PASS] whole-program:sample_rand.bin — 16384 bytes identical",
        "verify: [PASS] whole-program:sample_empty — 0 bytes identical",
        "verify: u-add GREEN",
    ] {
        assert!(v.stdout.contains(says), "{says}\n{}", v.stdout);
    }

    // Changed with --run-with: written, and the piece already in Rust is
    // named, with the way to re-check it.
    let run = accepted(&tmp, &["--run-with=-9"]);
    assert!(
        run.stdout.contains(
            "project accept t-main: run on the three sample files with -9, the program printed \
             30,014 bytes, 16,384 bytes and nothing, and ended well each time: the whole-program \
             check is on with these flags.\n"
        ),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains(&format!(
            "; the whole-program check now runs the program with -9, and the piece already in \
             Rust, u-add, was checked with no flags: re-check it: `harness verify u-add --target \
             {} --tool t-main`\n",
            tmp.arg()
        )),
        "{}",
        run.stdout
    );
    assert!(!run.stdout.contains("kept from"), "{}", run.stdout);
    assert_eq!(args_of(&tmp).as_deref(), Some("[\"-9\"]"));
    // What the ledger says of u-add (its verdict records no whole-program
    // flags, so no existing staleness rule sees the change: the closing
    // line is what says it).
    let status = harness(&["state", "status", "--target", tmp.arg(), "--tool", "t-main"]);
    assert!(
        status.stdout.contains("verdict=green (fresh)"),
        "{}",
        status.all()
    );
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    assert!(
        v.stdout
            .contains("verify: [PASS] whole-program:sample_text.txt — 30014 bytes identical"),
        "{}",
        v.stdout
    );
    // The same flags again: nothing changed, no re-check named.
    let run = accepted(&tmp, &["--run-with", "-9"]);
    assert!(!run.stdout.contains("re-check"), "{}", run.stdout);

    // A section the person writes by hand is carried over untouched, with
    // no trial and nothing said of it but "kept".
    let text = tmp
        .read(TOOL)
        .replace("args = [\"-9\"]", "args = [\"--hand\"]");
    tmp.write(TOOL, &text);
    let run = accepted(&tmp, &[]);
    assert!(!run.stdout.contains("run on the"), "{}", run.stdout);
    assert!(
        run.stdout
            .contains("; kept from the harness.toml there: oracle.whole_program (its own"),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp).as_deref(), Some("[\"--hand\"]"));
    assert_eq!(run.stdout.lines().count(), 1, "{}", run.stdout);
}

/// With `--json`, one `whole-program-trial` event: the flags, each run's
/// ending, bytes and first stderr line, whether the check is now on.
#[test]
fn the_trial_is_one_event() {
    let tmp = project(NEEDS_9_C);
    let run = harness(&[
        "--json",
        "project",
        "accept",
        "t-main",
        "--target",
        tmp.arg(),
    ]);
    assert_eq!(run.code, 0, "{}", run.all());
    let events: Vec<serde_json::Value> = run
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let kinds: Vec<&str> = events.iter().map(|e| e["k"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        [
            "header",
            "project-accept",
            "whole-program-trial",
            "message",
            "message",
            "result"
        ]
    );
    let usage = serde_json::json!({
        "ended": "error",
        "exit": 1,
        "stdout_bytes": 0,
        "stderr_first_line": "Usage: squeeze -9 infile"
    });
    let run_of = |sample: &str| {
        let mut r = usage.clone();
        r["sample"] = sample.into();
        r
    };
    assert_eq!(
        events[2],
        serde_json::json!({
            "k": "whole-program-trial",
            "id": "t-main",
            "flags": [],
            "by": "accept",
            "tried": true,
            "runs": [run_of("sample_text.txt"), run_of("sample_rand.bin"), run_of("sample_empty")],
            "on": false,
            "changed": false
        })
    );
}

/// A program that prints its help when it is given no flags, and with `-9`
/// the file; with `-h` its help again.
const HELP_C: &str = "#include <stdio.h>\n#include <string.h>\n#include \"add.h\"\n\
int main(int argc, char **argv) {\n\
    FILE *f; int c; int n = 0;\n\
    if (argc != 3 || strcmp(argv[1], \"-9\") != 0) {\n\
        puts(\"squeeze -9 infile: packs a file\");\n        return 0;\n    }\n\
    f = fopen(argv[2], \"rb\");\n\
    if (!f) return 1;\n\
    while ((c = fgetc(f)) != EOF) { putchar(c); n = add(n, 1); }\n\
    fclose(f);\n    return 0;\n}\n";

/// The trial's event of an accept of `tmp` with `extra`.
fn trial_event_of(tmp: &Tmp, extra: &[&str]) -> serde_json::Value {
    let mut args = vec!["--json", "project", "accept", "t-main", "--target"];
    args.push(tmp.arg());
    args.extend(extra);
    let run = harness(&args);
    assert_eq!(run.code, 0, "{}", run.all());
    run.stdout
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|e| e["k"] == "whole-program-trial")
        .unwrap_or_else(|| panic!("no trial: {}", run.all()))
}

/// A program that prints its help whatever the file: the event says that
/// every run printed the same, and the check stays off. The person's flags
/// turn it on all the same; and an event of runs that differ does not hold
/// the key at all.
#[test]
fn the_same_output_for_every_file_leaves_the_check_off() {
    let tmp = project(HELP_C);
    let e = trial_event_of(&tmp, &[]);
    assert_eq!(e["same_output"], true, "{e}");
    assert_eq!(e["on"], false, "{e}");
    assert_eq!(e["runs"][0]["ended"], "well", "{e}");
    assert_eq!(e["runs"][2]["stdout_bytes"], 32, "{e}");
    assert_eq!(args_of(&tmp), None);
    let e = trial_event_of(&tmp, &["--run-with=-h"]);
    assert_eq!(e["same_output"], true, "{e}");
    assert_eq!(e["on"], true, "{e}");
    assert_eq!(args_of(&tmp).as_deref(), Some("[\"-h\"]"));
    let e = trial_event_of(&tmp, &["--run-with=-9"]);
    assert_eq!(e.get("same_output"), None, "{e}");
    assert_eq!(e["on"], true, "{e}");
}

/// The same, as the screen says it: what was seen, that the check stays off
/// and the way out, `--run-with=""` too (it turns the check on); with the
/// person's flags one note, and none when the outputs differ.
#[test]
fn the_same_output_for_every_file_is_said() {
    let tmp = project(HELP_C);
    let run = accepted(&tmp, &[]);
    assert!(
        run.stdout.contains(&format!(
            "project accept t-main: run on the three sample files with no flags, the program \
             ended well each time and printed the same 32 bytes for each of the three different \
             files, so this does not show that it reads its input (it may have printed its \
             help), and the whole-program check stays off: {}, or --run-with=\"\" when it takes \
             only the file\n",
            way_out(&tmp)
        )),
        "{}",
        run.stdout
    );
    let note = "Note: the program printed the same for each of the three different files, so \
                these runs do not show that it reads its input.\n";
    let run = accepted(&tmp, &["--run-with=-h"]);
    assert!(
        run.stdout.contains(&format!(
            "project accept t-main: run on the three sample files with -h, the program printed \
             32 bytes, 32 bytes and 32 bytes, and ended well each time: the whole-program check \
             is on with these flags. {note}"
        )),
        "{}",
        run.stdout
    );
    let run = accepted(&tmp, &["--run-with="]);
    assert!(run.stdout.contains(note), "{}", run.stdout);
    assert_eq!(args_of(&tmp).as_deref(), Some("[]"));
    let run = accepted(&tmp, &["--run-with=-9"]);
    assert!(!run.stdout.contains("Note"), "{}", run.stdout);
}

/// A compressor's shape: without `-c` it writes a file beside its input, and
/// with it prints. `-x` ends badly on the empty file alone.
const WRITES_C: &str = r#"#include <stdio.h>
#include <string.h>
int main(int argc, char **argv) {
    char out[4096];
    FILE *in = fopen(argv[argc - 1], "rb");
    FILE *to = stdout;
    int c, n = 0;
    if (!in) return 2;
    if (strcmp(argv[1], "-c") != 0 && strcmp(argv[1], "-x") != 0) {
        snprintf(out, sizeof out, "%s.out", argv[argc - 1]);
        to = fopen(out, "wb");
        if (!to) { perror("cannot write"); return 1; }
    }
    while ((c = fgetc(in)) != EOF) { fputc(c, to); n++; }
    return n == 0 && strcmp(argv[1], "-x") == 0;
}
"#;

/// What the line adds when every run ended with an error.
const IF_IT_WROTE: &str = "If it tried to write a file: in this check it may write none beside \
                           its input, so give the flag that makes it print (often -c).";

/// A program that writes a file beside its input cannot in the trial, and the
/// line says so and names the cure, for no flags and for the person's; with the
/// flag that prints the check is on and nothing of it is said. Nor is it where
/// one run ended well: such a program is not kept from its work.
#[test]
fn a_program_that_writes_a_file_is_told_the_flag_that_prints() {
    let tmp = project(WRITES_C);
    let run = accepted(&tmp, &[]);
    assert!(
        run.stdout
            .contains("(it said: \"cannot write: Operation not permitted\"), so the")
            && run
                .stdout
                .contains(&format!("--run-with=<flags>. {IF_IT_WROTE}\n")),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp), None);
    let run = accepted(&tmp, &["--run-with=-9"]);
    assert!(
        run.stdout
            .contains(&format!("will be red until that changes. {IF_IT_WROTE}\n")),
        "{}",
        run.stdout
    );
    for flags in ["--run-with=-x", "--run-with=-c"] {
        let run = accepted(&tmp, &[flags]);
        assert!(
            run.stdout.contains("is on with these flags."),
            "{}",
            run.stdout
        );
        assert!(!run.stdout.contains("write"), "{flags}: {}", run.stdout);
    }
}

/// A program that needs a flag: no flags leave the check off, the line
/// quoting its usage and giving the way out; `--run-with` with the right
/// flag turns it on.
#[test]
fn a_program_that_needs_a_flag_is_said_and_then_given_it() {
    let tmp = project(NEEDS_9_C);
    let run = accepted(&tmp, &[]);
    assert!(
        run.stdout.contains(&format!(
            "project accept t-main: run on the three sample files with no flags, the program \
             ended with an error each time (it said: \"Usage: squeeze -9 infile\"), so the \
             whole-program check is still off: {}. {IF_IT_WROTE}\n",
            way_out(&tmp)
        )),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp), None);
    let text = tmp.read(TOOL);
    assert!(
        text.contains(
            "# say how the program is run: `harness project accept t-main --run-with=<flags>` \
             (flags\n"
        ) && text.contains("# [oracle.whole_program]\n# args = [\"-c\"]\n"),
        "{text}"
    );
    prepare_piece(&tmp);
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    assert!(
        v.stdout.contains("verify: [SKIP] whole-program — not run"),
        "{}",
        v.stdout
    );

    let run = accepted(&tmp, &["--run-with=-9"]);
    assert!(
        run.stdout.contains(
            "project accept t-main: run on the three sample files with -9, the program printed \
             30,014 bytes, 16,384 bytes and nothing, and ended well each time: the whole-program \
             check is on with these flags.\n"
        ),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains(
            "the whole-program check now runs the program with -9, and the piece already in \
             Rust, u-add, was checked while it was off: re-check it: `harness verify u-add"
        ),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp).as_deref(), Some("[\"-9\"]"));
    assert!(!tmp.read(TOOL).contains("# args ="));
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    assert!(
        v.stdout
            .contains("verify: [PASS] whole-program:sample_text.txt — 30014 bytes identical"),
        "{}",
        v.stdout
    );
}

/// A program that prints nothing: the check stays off and the line says
/// why; `--run-with=""` writes it anyway, with a warning.
#[test]
fn a_program_that_prints_nothing_stays_off_unless_the_person_says() {
    let tmp = project(QUIET_C);
    let run = accepted(&tmp, &[]);
    assert!(
        run.stdout.contains(&format!(
            "project accept t-main: run on the three sample files with no flags, the program \
             ended well each time but printed nothing on any sample (the check compares what \
             the program prints), so the whole-program check is still off: {}\n",
            way_out(&tmp)
        )),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp), None);
    let run = accepted(&tmp, &["--run-with="]);
    assert!(
        run.stdout.contains(
            "project accept t-main: run on the three sample files with no flags, the program \
             ended well each time but printed nothing on any sample (the check compares what \
             the program prints): the whole-program check is on with these flags. Note: with \
             these flags the program printed nothing on any sample: the whole-program check \
             will compare nothing until that changes.\n"
        ),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp).as_deref(), Some("[]"));
    prepare_piece(&tmp);
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    assert!(
        v.stdout
            .contains("verify: [PASS] whole-program:sample_text.txt — 0 bytes identical"),
        "{}",
        v.stdout
    );
}

/// A green verify of a piece whose Rust keeps memory and state per thread
/// says so after its green line, in plain words with the places, and is
/// still green: exit 0, the status verified, the verdict green; a piece
/// without them says nothing of the kind.
#[test]
fn a_green_verify_says_what_its_checks_do_not() {
    let tmp = project(QUIET_C);
    accepted(&tmp, &[]);
    prepare_piece_with(&tmp, ADD_WORTH_KNOWING_RS);
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    let green = "verify: u-add GREEN — status set to verified\n";
    let words = "verify: worth knowing: Some memory this Rust takes may never be given back while \
                 the program runs (`Box::leak` at lib.rs:7). C code usually gives memory back \
                 with `free`. A program that runs and ends will not notice; one that runs for \
                 hours can grow. The tool offers no revision for this yet: under its rules the \
                 Rust cannot give memory back the way C does.\n\
                 verify: worth knowing: Some state in this Rust is kept once per thread \
                 (`thread_local!` at lib.rs:2). C keeps one copy for the whole program. With one \
                 thread there is no difference; with several, each thread sees its own.\n\
                 verify: worth knowing: The judge compares the C and the Rust from outside, so it \
                 cannot see this.\n";
    // Then the way to ask a model for a revision of the state kept per
    // thread (never of memory), spelled for this tool.
    let ask = format!(
        "verify: worth knowing: To ask a model to revise the state kept per thread: harness \
         migrate u-add --steer-worth-knowing --tool t-main --target {} --provider <name> \
         --model <model>\n",
        tmp.arg()
    );
    assert!(
        v.stdout.contains(&format!("{green}{words}{ask}")),
        "{}",
        v.stdout
    );
    assert!(tmp
        .read("migration/tools/t-main/plan.toml")
        .contains("status = \"verified\""));
    assert!(tmp
        .read("migration/tools/t-main/units/u-add/oracle-latest.json")
        .contains("\"green\": true"));

    // The plain Rust: nothing worth knowing is said.
    tmp.write(
        "migration/tools/t-main/units/u-add/add_rs/src/lib.rs",
        ADD_RS,
    );
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    assert!(v.stdout.contains(green), "{}", v.stdout);
    assert!(!v.stdout.contains("worth knowing"), "{}", v.stdout);
}

/// `u-add`'s Rust holding the harness's memory module and giving back
/// what its call lists through it (nothing, here).
const ADD_RELEASES_RS: &str = "#[allow(unsafe_code)] mod cmem;\n\
#[no_mangle]\npub extern \"C\" fn add(a: i32, b: i32) -> i32 {\n    \
unsafe { cmem::finish((a.wrapping_add(b), cmem::Released::new(cmem::Allocator::C))) }\n}\n";

/// A green verify of a piece whose crate holds the harness's memory module
/// and whose Rust gives memory back with it: the long form with its place,
/// no closing sentence (its own last sentence says what the judge did),
/// and no line naming a revision, since there is none to ask for; still
/// green. Without the module the same Rust says nothing of it.
#[test]
fn a_green_verify_says_the_rust_gives_memory_back_itself() {
    let tmp = project(QUIET_C);
    accepted(&tmp, &[]);
    prepare_piece_with(&tmp, ADD_RELEASES_RS);
    let cmem = "migration/tools/t-main/units/u-add/add_rs/src/cmem.rs";
    tmp.write(cmem, harness_llm::CMEM_RS);
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    let green = "verify: u-add GREEN — status set to verified\n";
    let words = "verify: worth knowing: This Rust takes memory from C's allocator and gives it \
                 back itself (`cmem::finish` at lib.rs:4). The compiler cannot check that each \
                 release is right. The judge ran the test program under a memory checker with \
                 this Rust linked, which sees what that program does and no more.\n";
    assert!(
        v.stdout.contains(&format!("{green}{words}")),
        "{}",
        v.stdout
    );
    assert_eq!(
        v.stdout.matches("worth knowing:").count(),
        1,
        "{}",
        v.stdout
    );
    assert!(!v.stdout.contains("cannot see this"), "{}", v.stdout);
    assert!(!v.stdout.contains("--steer-worth-knowing"), "{}", v.stdout);
    // The same Rust without the module (a stand-in of the same name inside
    // `lib.rs`): nothing worth knowing.
    std::fs::remove_file(tmp.0.join(cmem)).unwrap();
    tmp.write(
        "migration/tools/t-main/units/u-add/add_rs/src/lib.rs",
        &ADD_RELEASES_RS.replace(
            "#[allow(unsafe_code)] mod cmem;\n",
            "mod cmem { pub struct Allocator; impl Allocator { pub const C: Allocator = \
             Allocator; } pub struct Released; impl Released { pub fn new(_: Allocator) -> \
             Released { Released } } pub unsafe fn finish<T>(r: (T, Released)) -> T { r.0 } }\n",
        ),
    );
    let v = verify(&tmp);
    assert_eq!(v.code, 0, "{}", v.all());
    assert!(v.stdout.contains(green), "{}", v.stdout);
    assert!(!v.stdout.contains("worth knowing"), "{}", v.stdout);
}

/// While the check is off on an accepted tool, every line that finds it off
/// gives the command that turns it on — verify's skipped check, the
/// real-inputs check's refusal, and migrate's refusal of the piece holding
/// the start — never a hand edit of a settings file.
#[test]
fn the_lines_that_find_the_check_off_give_the_accept_command() {
    let tmp = project(QUIET_C);
    let run = accepted(&tmp, &[]);
    assert!(run.stdout.contains("still off"), "{}", run.stdout);
    assert_eq!(args_of(&tmp), None);
    let way = "turn it on by saying how the program is run: `harness project accept t-main \
               --run-with=<flags>`, or `--run-with=\"\"` when it takes only the file";
    prepare_piece(&tmp);
    let v = verify(&tmp);
    assert!(
        v.stdout.contains(&format!(
            "verify: [SKIP] whole-program — not run: not configured for this target ({way})\n"
        )),
        "{}",
        v.all()
    );
    let r = harness(&[
        "inputs",
        "check",
        "--target",
        tmp.arg(),
        "--tool",
        "t-main",
        "--allow-unsandboxed",
    ]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(&format!(
            "inputs check: not run: the whole-program check is not configured for this target \
             ({way})"
        )),
        "{}",
        r.all()
    );
    let plan = tmp.read("migration/tools/t-main/plan.toml");
    let main = plan
        .split("[[unit]]")
        .find(|b| b.contains("symbols = [\"main\"]"))
        .and_then(|b| b.split("id = \"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("no piece holds main: {plan}"))
        .to_string();
    let r = harness(&[
        "migrate",
        &main,
        "--target",
        tmp.arg(),
        "--tool",
        "t-main",
        "--allow-unsandboxed",
    ]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(&format!(
            "{main} cannot move yet: it is judged as the whole program, and the whole-program \
             check is not configured for this target ({way})"
        )),
        "{}",
        r.all()
    );
    for run in [&v, &r] {
        assert!(!run.all().contains("harness.toml"), "{}", run.all());
    }
}

/// A program that never ends is stopped at the runner's limit (here the
/// file's own `timeout_secs = 2`, carried over): the check stays off, the
/// accept succeeds; with `--run-with` it is written, and the warning says
/// that no verify can judge a Rust — which none can. A trial that cannot be set up (a
/// setting it refuses) never fails the accept either.
#[test]
fn a_trial_that_hangs_or_cannot_run_never_fails_the_accept() {
    let tmp = project(HANG_C);
    tmp.write(TOOL, "[oracle]\ntimeout_secs = 2\n");
    let run = accepted(&tmp, &[]);
    assert!(
        run.stdout.contains(&format!(
            "project accept t-main: run on the sample files with no flags, the program did not \
             finish within 2 seconds on the text sample and was stopped, so the whole-program \
             check is still off: {}\n",
            way_out(&tmp)
        )),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp), None);
    let run = accepted(&tmp, &["--run-with=-9"]);
    assert!(
        run.stdout.contains(
            "project accept t-main: run on the sample files with -9, the program did not finish \
             within 2 seconds on the text sample and was stopped: the whole-program check is on \
             with these flags. Note: with these flags the C program does not end in time on \
             every sample, and a Rust can be compared with it only when it does: no verify can \
             judge one until that changes.\n"
        ),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp).as_deref(), Some("[\"-9\"]"));
    prepare_piece(&tmp);
    let v = verify(&tmp);
    assert_eq!(v.code, 1, "{}", v.all());
    let words = v.all();
    for said in [
        "could not be judged: a run of the whole program with the C itself did not end in time",
        "`timeout_secs` under `[oracle]` in harness.toml",
        "The judge said: whole-program:sample_text.txt: C-side run failed: timed out after 2s",
    ] {
        assert!(words.contains(said), "{said}: {words}");
    }

    // A setting the trial refuses: the line says why, the accept succeeds.
    let text = tmp
        .read(TOOL)
        .replace("timeout_secs = 2", "timeout_secs = 0");
    tmp.write(TOOL, &text);
    let run = accepted(&tmp, &["--run-with=-c"]);
    assert!(
        run.stdout.contains(
            "project accept t-main: the program could not be tried with -c (parse error in \
             <target>/harness.toml: [oracle] timeout_secs must be a whole number of seconds from \
             1 to 604800 (a week), got 0): the whole-program check is on with these flags. Note: \
             it is written untried, and verify will meet the same problem.\n"
        ),
        "{}",
        run.stdout
    );
    assert_eq!(args_of(&tmp).as_deref(), Some("[\"-c\"]"));
}

/// Rust that does not end on one sample and prints something else on another
/// is red for certain: it does not end in the words for a busy machine, which
/// one that only did not end gets.
#[test]
fn rust_wrong_on_one_sample_is_not_put_down_to_a_busy_machine() {
    const COUNT_C: &str = "#include <stdio.h>\n#include \"add.h\"\n\
        int main(int argc, char **argv) {\n    FILE *f; int n = 0;\n\
        if (argc < 2) return 2;\n    f = fopen(argv[argc - 1], \"rb\");\n\
        if (!f) return 1;\n    while (fgetc(f) != EOF) n = add(n, 1);\n\
        fclose(f);\n    printf(\"%d\\n\", n);\n    return 0;\n}\n";
    let tmp = project(COUNT_C);
    tmp.write(TOOL, "[oracle]\ntimeout_secs = 5\n");
    accepted(&tmp, &[]);
    // The text sample has 30,014 bytes, the other 16,384.
    let never_ends = ADD_RS.replace(
        "a.wrapping_add(b)",
        "while a == 20_000 {\n        std::hint::spin_loop();\n    }\n    a.wrapping_add(b)",
    );
    prepare_piece_with(&tmp, &never_ends);
    let busy = "verify: next: a run with this Rust did not end in time or could not be started";
    let v = verify(&tmp);
    assert_eq!(v.code, 10, "{}", v.all());
    assert!(v.all().contains(busy), "{}", v.all());
    let wrong_too = never_ends.replace(
        "a.wrapping_add(b)",
        "if a == 16_383 { 16_385 } else { a.wrapping_add(b) }",
    );
    let lib = "migration/tools/t-main/units/u-add/add_rs/src/lib.rs";
    tmp.write(lib, &wrong_too);
    let v = verify(&tmp);
    assert_eq!(v.code, 10, "{}", v.all());
    for words in [
        "[FAIL] whole-program:sample_text.txt — candidate run failed: it was cut off both times",
        "[FAIL] whole-program:sample_rand.bin — outputs differ",
    ] {
        assert!(v.all().contains(words), "{words}: {}", v.all());
    }
    assert!(!v.all().contains("verify: next: "), "{}", v.all());
}

/// `--run-with` is held to the whole-program check's own rule, each
/// refusal one sentence with the way out, nothing written; a library has no
/// such check.
#[test]
fn run_with_is_refused_by_the_checks_own_rule() {
    let tmp = project(CAT_C);
    tmp.write(
        "lib/crc.c",
        "unsigned crc(unsigned x) { return x * 31u; }\n",
    );
    let run = harness(&["project", "map", "--target", tmp.arg()]);
    assert_eq!(run.code, 0, "{}", run.all());
    let tail = "so nothing is accepted: give only the flags the program is run with on a file, at \
                most four, for example --run-with=-9, or --run-with=\"\" when it takes only the \
                file";
    refused(
        &accept(&tmp, &["--run-with=-a -b -c -d -e"]),
        &format!("--run-with has 5 entries; at most 4 flags are accepted, {tail}"),
    );
    for (bad, shown) in [("src/main.c", "\"src/main.c\""), ("-o=x", "\"-o=x\"")] {
        refused(
            &accept(&tmp, &["--run-with", bad]),
            &format!(
                "--run-with entry {shown} is not allowed: only flags \
                 (^-{{1,2}}[A-Za-z0-9][A-Za-z0-9-]*$) are accepted; the harness appends the \
                 sample path itself, {tail}"
            ),
        );
    }
    assert!(!tmp.0.join(TOOL).exists());
    let run = harness(&[
        "project",
        "accept",
        "l-crc",
        "--target",
        tmp.arg(),
        "--run-with=-9",
    ]);
    refused(
        &run,
        "--run-with says how a program is run on a file, and l-crc is a library, which runs \
         nothing: leave --run-with out",
    );
    // Good values: four flags, one, none.
    for good in ["--run-with=-a -b --c-d -9", "--run-with=-9", "--run-with="] {
        let run = accepted(&tmp, &[good]);
        assert!(
            run.stdout
                .contains("the whole-program check is on with these flags."),
            "{good}: {}",
            run.stdout
        );
    }
    assert_eq!(args_of(&tmp).as_deref(), Some("[]"));
    // A library is accepted with nothing tried or said of it.
    let run = harness(&["project", "accept", "l-crc", "--target", tmp.arg()]);
    assert_eq!(run.code, 0, "{}", run.all());
    assert_eq!(run.stdout.lines().count(), 1, "{}", run.stdout);
}

/// Where no sandbox is available, accept (which compiles and now tries the
/// program) is refused unless the person passes `--allow-unsandboxed`, as
/// every command that runs the project's code is. macOS always has its
/// sandbox, so there the test is marked ignored; it runs on Linux.
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "macOS has its sandbox, so accept is never refused for one; this runs on Linux"
)]
fn without_a_sandbox_accept_needs_allow_unsandboxed() {
    if harness_oracle::sandbox_mode() != "none" {
        eprintln!("skipped: this host has a sandbox");
        return;
    }
    let tmp = project(CAT_C);
    let run = accept(&tmp, &[]);
    assert_eq!(run.code, 1, "{}", run.all());
    assert!(
        run.stderr
            .contains("no sandbox is available on this platform; `project accept`"),
        "{}",
        run.stderr
    );
    assert!(!tmp.0.join(TOOL).exists());
    let run = accepted(&tmp, &["--allow-unsandboxed"]);
    assert!(
        run.stdout
            .contains("the whole-program check is on, the program run with no flags."),
        "{}",
        run.stdout
    );
}

/// A function of 2 400 bytes, most of them a comment in its body.
fn padded(head: &str, body: &str) -> String {
    format!("{head}\n{{\n    /* {} */\n{body}}}\n", "x".repeat(2_400))
}

/// `harness` run in `dir`, its target.
fn harness_in(dir: &Path, args: &[&str]) -> Run {
    let file = harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .args(["--target", "."])
        .current_dir(dir)
        .env(harness_core::adopt::ADOPTED_ENV, file)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The shape of zstd's finished trial: an accepted program from the project
/// map, chosen with `--tool`, one piece of it a file whose functions a header
/// defines (`xxhash.c`), another file cut into parts. `plan` run again writes
/// the same bytes, and what finishes the program finds nothing to plan. When
/// the map cannot be read, is gone, or was made before that file changed, the
/// scan alone would leave no function in the piece: the refusal names the map
/// first, and `plan` writes nothing rather than set an accepted piece aside.
#[test]
fn a_map_that_does_not_speak_of_the_c_sets_no_accepted_piece_aside() {
    let main_c =
        "#include <stdio.h>\n#include \"big.h\"\n#include \"hash.h\"\n#include \"add.h\"\n\
        int main(int argc, char **argv) {\n\
            FILE *f; int c; int n = 0;\n\
            if (argc < 2) return 2;\n\
            f = fopen(argv[argc - 1], \"rb\");\n\
            if (!f) return 1;\n\
            while ((c = fgetc(f)) != EOF) n = add(big_one(n), hash_mix(big_two(c)));\n\
            fclose(f);\n    printf(\"%d\\n\", big_three(n));\n    return 0;\n}\n";
    let dir = common::TempDir::new("accept-map-behind");
    let root = dir.path();
    let hash_c = "#define HASH_IMPLEMENTATION\n#include \"hash.h\"\n";
    let big_c = [
        "#include \"big.h\"\n".to_string(),
        padded("int big_one(int a)", "    return (a * 31 + 7) & 0xffff;\n"),
        padded("int big_two(int a)", "    return a ^ 0x55;\n"),
        padded(
            "int big_three(int a)",
            "    return big_one(a) + big_two(a);\n",
        ),
    ]
    .concat();
    for (rel, text) in [
        (
            "src/hash.h",
            "#ifndef HASH_H\n#define HASH_H\nint hash_mix(int a);\n\
             #ifdef HASH_IMPLEMENTATION\nint hash_mix(int a)\n{\n    return (a ^ 13) & 0xffff;\n}\n\
             #endif\n#endif\n",
        ),
        ("src/hash.c", hash_c),
        (
            "src/big.h",
            "int big_one(int a);\nint big_two(int a);\nint big_three(int a);\n",
        ),
        ("src/big.c", &big_c),
        ("src/add.h", "int add(int a, int b);\n"),
        (
            "src/add.c",
            "#include \"add.h\"\nint add(int a, int b) { return (a + b) & 0xffff; }\n",
        ),
        ("src/main.c", main_c),
        (
            "migration/map/config.toml",
            "[[configuration]]\nname = \"plain\"\nfrom = \"stated\"\nflags = []\n",
        ),
    ] {
        common::write(&root.join(rel), text);
    }
    harness_core::adopt::testing::adopt(root);
    let ok = |args: &[&str]| {
        let run = harness_in(root, args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.all());
        run.all()
    };
    ok(&["project", "map"]);
    ok(&["project", "accept", "t-main"]);
    let toml = std::fs::read_to_string(root.join(TOOL)).unwrap();
    common::write(
        &root.join(TOOL),
        &format!("{toml}\n[plan]\ncut_files_above_bytes = 10_000\ncut_part_bytes = 2_500\n"),
    );
    // The limit is at least 10 000 bytes.
    let longer = format!("{big_c}/* {} */\n", "y".repeat(4_000));
    common::write(&root.join("src/big.c"), &longer);
    ok(&["project", "map"]);
    ok(&["project", "accept", "t-main"]);
    let scan = ["scan", "--tool", "t-main"];
    let plan = ["plan", "--tool", "t-main"];
    ok(&scan);
    let said = ok(&plan);
    if harness_oracle::sandbox_mode() != "none" {
        assert!(said.contains("unit u-big-1: added (pending)"), "{said}");
    }
    assert!(said.contains("unit u-hash: added (pending)"), "{said}");
    let plan_path = root.join("migration/tools/t-main/plan.toml");
    let text = || std::fs::read_to_string(&plan_path).unwrap();
    let first = text();
    let said = ok(&plan);
    assert!(said.contains("plan: no changes"), "{said}");
    assert_eq!(text(), first);
    let list = [
        "run",
        "--list",
        "--provider",
        "external",
        "--model",
        "m",
        "--tool",
        "t-main",
    ];
    ok(&list);

    // The piece accepted.
    let at = first.find("id = \"u-hash\"").unwrap();
    let accepted = first[at..].replacen("status = \"pending\"", "status = \"verified\"", 1);
    let accepted = format!("{}{accepted}", &first[..at]);
    std::fs::write(&plan_path, &accepted).unwrap();
    ok(&list);
    let map_path = root.join("migration/map/project-map.json");
    let map = std::fs::read_to_string(&map_path).unwrap();
    let ways = "run `harness project map`, then `harness project accept t-main`, then `harness \
                plan --tool t-main`";
    let held = |why: &str| {
        for (args, ending) in [
            (&list[..], ", first"),
            (&plan[..], " again. Nothing was planned"),
        ] {
            let run = harness_in(root, args);
            assert_eq!(run.code, 1, "{args:?}: {}", run.all());
            let says = format!(
                "migration/map/project-map.json is stale: {why}, and without it the harness \
                 cannot tell what to make of u-hash; {ways}{ending}"
            );
            assert!(run.stderr.contains(&says), "{args:?}: {}", run.stderr);
        }
        assert_eq!(text(), accepted);
    };
    std::fs::write(&map_path, "{").unwrap();
    held("it could not be read (EOF while parsing an object at line 1 column 1)");
    std::fs::rename(&map_path, root.join("migration/map/moved.json")).unwrap();
    held("it is not there");
    std::fs::write(&map_path, &map).unwrap();
    ok(&list);
    common::write(
        &root.join("src/hash.c"),
        &format!("/* The hash. */\n{hash_c}"),
    );
    ok(&scan);
    held("it was made before src/hash.c changed");

    // As it says.
    ok(&["project", "map"]);
    ok(&["project", "accept", "t-main"]);
    let said = ok(&plan);
    assert!(!said.contains("set aside"), "{said}");
    ok(&list);
}

/// The same in a project set up by hand, whose map was deleted: nothing says
/// there was one, but the piece's C is the C it was planned from, so its
/// functions did not go. Only the map is asked for. Without a map a file
/// whose last function other files can call did go is set aside as ever.
#[test]
fn a_deleted_map_sets_no_accepted_piece_aside() {
    let dir = common::TempDir::new("accept-map-deleted");
    let root = dir.path();
    let hash_h = "int hash_mix(int a);\n#ifdef HASH_IMPLEMENTATION\n\
                  int hash_mix(int a) { return a ^ 13; }\n#endif\n";
    for (rel, text) in [
        (
            "harness.toml",
            "schema_version = 1\n\n[target]\nname = \"hash\"\nsource_dir = \"src\"\n",
        ),
        ("src/hash.h", hash_h),
        (
            "src/hash.c",
            "#define HASH_IMPLEMENTATION\n#include \"hash.h\"\n",
        ),
        (
            "src/main.c",
            "#include \"hash.h\"\nint main(int argc, char **argv) { return hash_mix(argc); }\n",
        ),
        (
            "migration/map/config.toml",
            "[[configuration]]\nname = \"plain\"\nfrom = \"stated\"\nflags = []\n",
        ),
    ] {
        common::write(&root.join(rel), text);
    }
    harness_core::adopt::testing::adopt(root);
    let ok = |args: &[&str]| {
        let run = harness_in(root, args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.all());
        run.all()
    };
    for cmd in [&["project", "map"][..], &["scan"], &["plan"]] {
        ok(cmd);
    }
    let plan_path = root.join("migration/plan.toml");
    let text = std::fs::read_to_string(&plan_path).unwrap();
    let at = text.find("id = \"u-hash\"").unwrap();
    let accepted = text[at..].replacen("status = \"pending\"", "status = \"verified\"", 1);
    let accepted = format!("{}{accepted}", &text[..at]);
    std::fs::write(&plan_path, &accepted).unwrap();
    std::fs::rename(
        root.join("migration/map/project-map.json"),
        root.join("migration/map/moved.json"),
    )
    .unwrap();
    let run = harness_in(root, &["plan"]);
    assert_eq!(run.code, 1, "{}", run.all());
    assert!(
        run.stderr.contains(
            "migration/map/project-map.json is stale: it is not there, and without it the harness \
             cannot tell what to make of u-hash; run `harness project map`, then `harness plan` \
             again. Nothing was planned"
        ),
        "{}",
        run.stderr
    );
    assert_eq!(std::fs::read_to_string(&plan_path).unwrap(), accepted);

    // Its function did go.
    common::write(&root.join("src/hash.h"), "int hash_mix(int a);\n");
    ok(&["scan"]);
    let said = ok(&["plan"]);
    assert!(
        said.contains("unit u-hash: set aside (blocked): src/hash.c stays in the program, but"),
        "{said}"
    );
}
