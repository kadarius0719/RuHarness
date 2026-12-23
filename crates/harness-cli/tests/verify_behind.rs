//! `harness verify --behind` (docs/SCHEMAS.md "CLI contract") on a temp
//! copy of the vendored zopfli target with two pieces in Rust (u001, and
//! u-util through `harness verify`): nothing behind without a features
//! file; both behind after one is written, re-checked in plan order with
//! their "(1 of 2)" lines; a red piece stops the sweep with verify's own
//! exit code; without a features file, a piece whose partner changed is
//! re-checked all the same; a piece waiting for the person's yes passed over
//! and named, the rest checked; and a piece together with `--behind`, or
//! neither, refused. Beside it, its sibling `harness verify
//! --made-elsewhere` on a copy of that project adopted for real.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::process::Command;

fn copy_dir(src: &Path, dst: &Path) {
    copy_tree(src, dst);
    // A copied ledger is adopted for this test process, as the person's
    // `--adopt` would.
    if dst.join("migration").is_dir() {
        harness_core::adopt::testing::adopt(dst);
    }
}

/// `src` copied to `dst` as a person copies a project, not adopted.
fn copy_tree(src: &Path, dst: &Path) {
    // Every child inherits the test process's own adoption file, never the
    // person's (docs/PROJECT-MAP-DESIGN.md §3.7).
    harness_core::adopt::testing::adoption_file();
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "build" || name_str == "target" || name_str == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn harness(args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// `stdout` without the line each check ends with saying where its time
/// went (its numbers differ on every run).
fn without_times(stdout: &str) -> String {
    stdout
        .lines()
        .filter(|l| !l.starts_with("verify: took "))
        .map(|l| format!("{l}\n"))
        .collect()
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        text.matches(from).count(),
        1,
        "{}: {from:?}",
        path.display()
    );
    std::fs::write(path, text.replace(from, to)).unwrap();
}

/// zopfli's util.c (`ZopfliInitOptions`) in Rust: the same as the C.
const UTIL_RS: &str = r#"//! zopfli's util.c in Rust (a test's second piece).

/// zopfli's `ZopfliOptions`, field for field.
#[repr(C)]
pub struct ZopfliOptions {
    verbose: i32,
    verbose_more: i32,
    numiterations: i32,
    blocksplitting: i32,
    blocksplittinglast: i32,
    blocksplittingmax: i32,
}

/// # Safety
/// `options` points at a writable `ZopfliOptions`.
#[no_mangle]
pub unsafe extern "C" fn ZopfliInitOptions(options: *mut ZopfliOptions) {
    let o = &mut *options;
    o.verbose = 0;
    o.verbose_more = 0;
    o.numiterations = 15;
    o.blocksplitting = 1;
    o.blocksplittinglast = 0;
    o.blocksplittingmax = 15;
}
"#;

/// u-util's differential driver.
const UTIL_DRIVER: &str = "#include <stdio.h>\n#include \"zopfli.h\"\n\n\
int main(void) {\n  ZopfliOptions o = {0};\n  ZopfliInitOptions(&o);\n  \
printf(\"%d %d %d %d %d %d\\n\", o.verbose, o.verbose_more, o.numiterations,\n         \
o.blocksplitting, o.blocksplittinglast, o.blocksplittingmax);\n  return 0;\n}\n";

/// One quick feature: the help.
const FEATURES: &str = "schema_version = 1\n\n[[feature]]\nid = \"help\"\n\
name = \"Show the help\"\n\n[[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n";

/// The zopfli copy with no features file and two pieces in Rust: u001 (as
/// vendored) and u-util, verified here.
fn two_pieces(tag: &str) -> common::Scratch {
    let t = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("verify-behind-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &t,
    );
    std::fs::remove_dir_all(t.join("migration/features")).unwrap();
    let unit = t.join("migration/units/u-util");
    std::fs::create_dir_all(unit.join("util_rs/src")).unwrap();
    std::fs::write(
        unit.join("util_rs/Cargo.toml"),
        "[package]\nname = \"util_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(unit.join("util_rs/src/lib.rs"), UTIL_RS).unwrap();
    std::fs::write(unit.join("driver.c"), UTIL_DRIVER).unwrap();
    let ends = "symbols = [\"ZopfliInitOptions\"]\n\
                interface = [\"void ZopfliInitOptions(ZopfliOptions* options)\"]\n\
                depends_on = []\ntest_strategy = \"\"\ndone_criteria = \"\"\n";
    edit(
        &t.join("migration/plan.toml"),
        ends,
        &format!(
            "{ends}\n[unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-util/driver.c\"\nrust_crate = \"util_rs\"\n\
             replaces = [\"src/zopfli/util.c\"]\n"
        ),
    );
    let target = t.to_str().unwrap();
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = harness(&["verify", "u-util", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    // Written by hand another way: no list says whether it was seen to vary,
    // and the command says that.
    assert!(
        r.stdout
            .contains("verify: u-util's Rust is not in the two files the harness writes"),
        "{}",
        r.stdout
    );
    common::Scratch::new(t)
}

fn write_features(t: &Path, text: &str) {
    std::fs::create_dir_all(t.join("migration/features")).unwrap();
    std::fs::write(t.join("migration/features/features.toml"), text).unwrap();
}

/// The `status:` line of `unit`.
fn status_line(target: &str, unit: &str) -> String {
    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    r.stdout
        .lines()
        .find(|l| l.starts_with(&format!("status: {unit} [")))
        .unwrap_or_else(|| panic!("{}", r.stdout))
        .to_string()
}

const NOTHING: &str =
    "verify: every piece in Rust is checked on the program as it stands — nothing to do\n";

#[test]
fn behind_re_checks_every_piece_in_plan_order_and_stops_at_a_red_one() {
    let t = two_pieces("sweep");
    let target = t.to_str().unwrap();

    // No features file: nothing is behind; the events stream stays valid.
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(r.stdout, NOTHING, "{}", r.stderr);
    let r = harness(&["--json", "verify", "--behind", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let events: Vec<serde_json::Value> = r
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l:?}: {e}")))
        .collect();
    assert_eq!(events.first().unwrap()["k"], "header", "{}", r.stdout);
    assert_eq!(events.last().unwrap()["k"], "result", "{}", r.stdout);
    assert!(events
        .iter()
        .any(|e| e["k"] == "message" && e["text"] == NOTHING.trim_end()));

    // A features file: both verdicts are behind, both re-checked in plan
    // order (u001 comes first), each as `verify <unit>` would.
    write_features(&t, FEATURES);
    assert!(
        status_line(target, "u-util").contains("features=behind("),
        "{}",
        status_line(target, "u-util")
    );
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let first = r
        .stdout
        .find("verify: u001-katajainen (1 of 2)\n")
        .unwrap_or_else(|| panic!("{}", r.stdout));
    let second = r
        .stdout
        .find("verify: u-util (2 of 2)\n")
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(first < second, "{}", r.stdout);
    let green_one = r
        .stdout
        .find("verify: u001-katajainen GREEN — status set to verified\n")
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(first < green_one && green_one < second, "{}", r.stdout);
    assert!(
        r.stdout.contains("[PASS] feature:help/flag"),
        "{}",
        r.stdout
    );
    assert!(
        without_times(&r.stdout).ends_with(
            "verify: u-util GREEN — status set to verified\n\
             verify: 2 pieces re-checked on the program as it stands — all green\n"
        ),
        "{}",
        r.stdout
    );
    for unit in ["u001-katajainen", "u-util"] {
        let line = status_line(target, unit);
        assert!(line.ends_with("features=current"), "{line}");
    }
    // Now nothing is behind.
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(r.stdout, NOTHING);

    // The features change (both behind again) and u001's Rust no longer
    // builds: the sweep stops at it, red, and u-util is not re-checked.
    write_features(
        &t,
        &format!(
            "{FEATURES}\n[[scenario]]\nfeature = \"help\"\nid = \"long\"\nargs = [\"--help\"]\n"
        ),
    );
    let lib = t.join("migration/units/u001-katajainen/katajainen_rs/src/lib.rs");
    let mut text = std::fs::read_to_string(&lib).unwrap();
    text.push_str("\nthis does not build\n");
    std::fs::write(&lib, text).unwrap();
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(
        r.code,
        i32::from(harness_core::error::EXIT_RED),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    assert!(
        r.stdout.contains("verify: u001-katajainen (1 of 2)\n"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("(2 of 2)"), "{}", r.stdout);
    assert!(
        without_times(&r.stdout).ends_with(
            "verify: u001-katajainen RED — status demoted verified -> in-progress\n\
             verify: stopped at u001-katajainen — 1 piece not re-checked\n"
        ),
        "{}",
        r.stdout
    );
    let line = status_line(target, "u-util");
    assert!(line.contains("features=behind(changed"), "{line}");
}

/// The first piece behind waits for the person's yes: it is passed over, the
/// next one is checked all the same, and the first is named at the end with
/// its reason and its command. Nothing of it changes.
#[test]
fn behind_passes_over_a_piece_that_waits_for_a_yes_and_checks_the_rest() {
    let t = two_pieces("passed-over");
    let target = t.to_str().unwrap();
    // u001's C reads a variable, as a scan would record it, and so does its
    // Rust.
    let ledger = harness_core::ledger::Ledger::new(t.to_path_buf());
    let mut facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    facts.refs.push(harness_core::facts::RefRecord {
        from: "ZopfliLengthLimitedCodeLengths".into(),
        file: "src/zopfli/katajainen.c".into(),
        to: "getenv".into(),
        refkind: "call".into(),
        resolved: false,
    });
    facts.store(&ledger.facts_path()).unwrap();
    let lib = t.join("migration/units/u001-katajainen/katajainen_rs/src/lib.rs");
    let mut text = std::fs::read_to_string(&lib).unwrap();
    text.push_str(
        "\nextern \"C\" {\n    #[allow(dead_code)]\n    \
         fn getenv(name: *const core::ffi::c_char) -> *mut core::ffi::c_char;\n}\n",
    );
    std::fs::write(&lib, &text).unwrap();
    let at = 1 + text.lines().position(|l| l.contains("fn getenv(")).unwrap();
    write_features(&t, FEATURES);
    let before = status_line(target, "u001-katajainen");

    let waits = format!(
        "verify: passed over: u001-katajainen was not checked, and its Rust stays in use: its \
         Rust reads the program's environment (`getenv` at lib.rs:{at}), as its C does (getenv), and \
         you have not allowed it. `harness allow u001-katajainen environment --target {target}` \
         shows what that means and what the checks see of it"
    );
    // This test edited that Rust: said beside it, since the yes alone is not
    // all it needs.
    let passed_over = format!(
        "{waits}. It needs this too: the plan calls it verified, but its Rust is not the Rust \
         that was checked; put that Rust back (git), or `harness verify u001-katajainen --target \
         {target}` checks this one\n"
    );
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("verify: u-util (1 of 1)\n"),
        "{}",
        r.stdout
    );
    assert!(
        without_times(&r.stdout).ends_with(&format!(
            "verify: u-util GREEN — status set to verified\n\
             verify: 1 piece re-checked on the program as it stands — green\n{passed_over}\
             verify: 1 piece not checked: each line above says what it waits for\n"
        )),
        "{}",
        r.stdout
    );
    assert!(status_line(target, "u-util").ends_with("features=current"));
    assert_eq!(status_line(target, "u001-katajainen"), before);

    // Only that one is left: said the same way, never "nothing to do".
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(
        r.stdout,
        format!(
            "{passed_over}verify: 1 piece not checked on the program as it stands: each line \
             above says what it waits for\n"
        )
    );

    // Its C changed since the plan too: the same line says so, so that the
    // yes alone is not expected to do.
    edit(
        &t.join("src/zopfli/katajainen.c"),
        "#include \"katajainen.h\"",
        "/* mine */\n#include \"katajainen.h\"",
    );
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "{}. Its C changed since it was planned too: run `harness scan --target {target}`, \
             then `harness plan --target {target}`, before its next check\n",
            waits
        )),
        "{}",
        r.stdout
    );
}

#[test]
fn verify_takes_a_piece_or_behind_exactly_one() {
    let r = harness(&["verify", "u-util", "--behind"]);
    assert_eq!(r.code, 2, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "give one piece to verify, or --behind for every piece not yet checked on the \
             program as it stands — not both"
        ),
        "{}",
        r.stderr
    );
    let r = harness(&["verify"]);
    assert_eq!(r.code, 2, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "say which piece to verify (harness verify <UNIT>), or --behind for every piece \
             not yet checked on the program as it stands"
        ),
        "{}",
        r.stderr
    );
    assert!(r.stdout.is_empty(), "{}", r.stdout);
}

/// `--made-elsewhere` with a piece, or with `--behind`: refused before
/// anything runs, in words that say what to type.
#[test]
fn made_elsewhere_takes_no_piece_and_not_behind() {
    let r = harness(&["verify", "u-util", "--made-elsewhere"]);
    assert_eq!(r.code, 2, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "give one piece to verify, or --made-elsewhere for every piece last checked \
             elsewhere, not in this folder on this computer — not both"
        ),
        "{}",
        r.stderr
    );
    for args in [
        &["verify", "--behind", "--made-elsewhere"][..],
        &["verify", "u-util", "--behind", "--made-elsewhere"][..],
    ] {
        let r = harness(args);
        assert_eq!(r.code, 2, "{}\n{}", r.stdout, r.stderr);
        assert!(
            r.stderr.contains(
                "--behind and --made-elsewhere pick different pieces: give one of them (harness \
                 verify --behind, or harness verify --made-elsewhere), not both"
            ),
            "{}",
            r.stderr
        );
        assert!(r.stdout.is_empty(), "{}", r.stdout);
    }
    let r = harness(&["verify"]);
    assert!(
        r.stderr.contains(
            ", or --made-elsewhere for every piece last checked elsewhere, not in this folder on \
             this computer"
        ),
        "{}",
        r.stderr
    );
}

const NOTHING_ELSEWHERE: &str =
    "verify: every check here was made in this folder on this computer: there is nothing to \
     re-check\n";

/// A project copied with two verified pieces (u001 and u-util) and adopted
/// for real (`--adopt`): the adoption and status lines name the one
/// command; `verify --made-elsewhere` checks both in plan order, goes on
/// past a red one, ends with its summary and verify's exit code; then
/// nothing is left to re-check; and, both made elsewhere again, both green
/// in one go — said in the events stream too. The original, never copied,
/// has nothing made elsewhere.
#[test]
fn made_elsewhere_checks_every_piece_a_copy_brought_and_goes_on_past_a_red_one() {
    let t = two_pieces("elsewhere");
    let original = t.to_str().unwrap();
    let r = harness(&["verify", "--made-elsewhere", "--target", original]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(r.stdout, NOTHING_ELSEWHERE, "{}", r.stderr);

    // The project copied as another computer would receive it.
    let copy = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("verify-elsewhere-copy-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&copy);
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(&t, &copy);
    let c = copy.canonicalize().unwrap();
    let target = c.to_str().unwrap();
    let r = harness(&["state", "status", "--target", target, "--adopt"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "adopt: 2 verified units came with it, marked \"made elsewhere\" until you run \
             `harness verify --made-elsewhere --target {target}` here (`harness state status \
             --target {target}` lists them)\n"
        )),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains(&format!(
            "status: 2 verdicts (u001-katajainen, u-util) were made elsewhere, before you \
             adopted this folder; run `harness verify --made-elsewhere --target {target}` to make \
             them here\n"
        )),
        "{}",
        r.stdout
    );

    // u001's Rust no longer builds: red, and u-util is checked all the same.
    let lib = c.join("migration/units/u001-katajainen/katajainen_rs/src/lib.rs");
    let good = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{good}\nthis does not build\n")).unwrap();
    let r = harness(&["verify", "--made-elsewhere", "--target", target]);
    assert_eq!(
        r.code,
        i32::from(harness_core::error::EXIT_RED),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    let at = |line: &str| {
        r.stdout
            .find(line)
            .unwrap_or_else(|| panic!("{line:?} in\n{}", r.stdout))
    };
    let first = at("verify: u001-katajainen (1 of 2)\n");
    let red = at("verify: u001-katajainen RED — status demoted verified -> in-progress\n");
    let second = at("verify: u-util (2 of 2)\n");
    let green = at("verify: u-util GREEN — status set to verified\n");
    assert!(
        first < red && red < second && second < green,
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.ends_with(&format!(
            "verify: 1 of 2 pieces checked on this computer; u001-katajainen failed: `harness \
             verify u001-katajainen --target {target}` shows why\n"
        )),
        "{}",
        r.stdout
    );
    // Both verdicts are now this computer's: nothing left to re-check.
    let r = harness(&["state", "status", "--target", target]);
    assert!(!r.stdout.contains("made elsewhere"), "{}", r.stdout);
    let r = harness(&["verify", "--made-elsewhere", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(r.stdout, NOTHING_ELSEWHERE, "{}", r.stderr);

    // Another copy, whose Rust builds: both are green in one go, in the
    // events stream. Its plan keeps a unit whose file left the project, once
    // checked: no piece any more, so it is none of them and no check waits.
    let copy = copy.with_file_name(format!("verify-elsewhere-again-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&copy);
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(&t, &copy);
    let c = copy.canonicalize().unwrap();
    let target = c.to_str().unwrap();
    let plan = c.join("migration/plan.toml");
    let text = std::fs::read_to_string(&plan).unwrap();
    let gone = "[[unit]]\nid = \"u-gone\"\nstatus = \"blocked\"\nfiles = [\"src/gone.c\"]\n";
    std::fs::write(&plan, format!("{text}\n{gone}")).unwrap();
    let units = c.join("migration/units");
    std::fs::create_dir_all(units.join("u-gone")).unwrap();
    std::fs::copy(
        units.join("u-util/oracle-latest.json"),
        units.join("u-gone/oracle-latest.json"),
    )
    .unwrap();
    let r = harness(&["state", "status", "--target", target, "--adopt"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("status: 2 verdicts (u001-katajainen, u-util) were made elsewhere"),
        "{}",
        r.stdout
    );
    let r = harness(&["--json", "verify", "--made-elsewhere", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let events: Vec<serde_json::Value> = r
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l:?}: {e}")))
        .collect();
    assert_eq!(events.first().unwrap()["k"], "header", "{}", r.stdout);
    let last = events.last().unwrap();
    assert_eq!((&last["k"], &last["exit"]), (&"result".into(), &0.into()));
    let said: Vec<&str> = events
        .iter()
        .filter(|e| e["k"] == "message")
        .filter_map(|e| e["text"].as_str())
        .collect();
    let pos = |text: &str| {
        said.iter()
            .position(|s| *s == text)
            .unwrap_or_else(|| panic!("{text:?} in {said:?}"))
    };
    assert!(pos("verify: u001-katajainen (1 of 2)") < pos("verify: u-util (2 of 2)"));
    assert_eq!(
        said.last(),
        Some(&"verify: 2 pieces checked on this computer")
    );
    let verdicts: Vec<&str> = events
        .iter()
        .filter(|e| e["k"] == "verdict")
        .filter_map(|e| e["unit"].as_str())
        .collect();
    assert_eq!(verdicts, ["u001-katajainen", "u-util"], "{}", r.stdout);

    // A piece whose folder is a link reads as made elsewhere whatever is
    // checked: that is said, and not to run the same again.
    let copy = copy.with_file_name(format!("verify-elsewhere-linked-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&copy);
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(&t, &copy);
    let c = copy.canonicalize().unwrap();
    let units = c.join("migration/units");
    std::fs::rename(units.join("u-util"), c.join("kept-u-util")).unwrap();
    std::os::unix::fs::symlink("../../kept-u-util", units.join("u-util")).unwrap();
    let target = c.to_str().unwrap();
    let why = "migration/units/u-util is a link, so every check of u-util reads as made \
               elsewhere: put the folder itself there\n";
    let r = harness(&["state", "status", "--target", target, "--adopt"]);
    assert!(
        r.stdout.contains(&format!("status: {why}"))
            && r.stdout
                .contains("status: 1 verdict (u001-katajainen) was made elsewhere"),
        "{}",
        r.stdout
    );
    let r = harness(&["verify", "--made-elsewhere", "--target", target]);
    assert!(
        r.stdout.ends_with(&format!("verify: {why}")),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    // So do the others that would name that command.
    let to = c.with_file_name(format!("verify-elsewhere-built-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&to);
    let to = to.to_str().unwrap();
    let r = harness(&["build", "--target", target, "--to", to]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!("build: {why}")) && !r.stdout.contains("--made-elsewhere"),
        "{}",
        r.stdout
    );
    let asks = ["--provider", "external", "--model", "m", "--target", target];
    let r = harness(&[&["run"][..], &asks].concat());
    let said = format!("{}{}", r.stdout, r.stderr);
    assert!(said.contains(why.trim_end()), "{said}");
    assert!(!said.contains("harness verify u-util"), "{said}");
}

/// With NO features file: a piece in Rust whose check is out of date only
/// because a piece it is checked with changed is behind all the same —
/// `verify --behind` re-checks it, and it reads fresh afterwards; then
/// nothing is behind and the "nothing to do" line prints.
#[test]
fn behind_re_checks_a_piece_whose_partner_changed_without_features() {
    let t = two_pieces("partner");
    let target = t.to_str().unwrap();
    assert!(!t.join("migration/features").exists());
    // u-util's check recorded a partner that has changed since (as one
    // accepted later would): out of date for that reason alone.
    let latest = t.join("migration/units/u-util/oracle-latest.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&latest).unwrap()).unwrap();
    v["inputs"]["dependencies"] = serde_json::json!([
        {"unit": "u001-katajainen", "kind": "c", "digest": "blake3:before"}
    ]);
    std::fs::write(&latest, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let line = status_line(target, "u-util");
    assert!(
        line.contains(
            "verdict=green (out of date: a piece it is checked with changed (u001-katajainen))"
        ),
        "{line}"
    );
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.starts_with(
            "verify: u-util (1 of 1)\nverify: taken because a piece it is checked with changed \
             (u001-katajainen)\n"
        ),
        "{}",
        r.stdout
    );
    assert!(
        without_times(&r.stdout).ends_with(
            "verify: u-util GREEN — status set to verified\n\
             verify: 1 piece re-checked on the program as it stands — green\n"
        ),
        "{}",
        r.stdout
    );
    let line = status_line(target, "u-util");
    assert!(line.contains("verdict=green (fresh)"), "{line}");
    let r = harness(&["verify", "--behind", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(r.stdout, NOTHING);
}
