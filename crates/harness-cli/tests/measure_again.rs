//! A test program proven before 2026-12-19 (24 planted bugs drawn whatever
//! was thrown out, none planted in `#if` code) stays good: its record is
//! never out of date for that. Measuring it again is the user's to ask,
//! piece by piece: `harness gen-driver <unit> --measure-again`. On a temp
//! copy of the vendored `compress_bc5_lib` case (whose `u-lib` has a
//! generated, validated test program, recorded the old way):
//!
//! - `harness state status` says nothing of its test program, before and
//!   after;
//! - a test program that no longer passes today's check keeps its earlier
//!   record, byte for byte, and the way to a stronger one is said;
//! - one that passes is recorded anew, measured today's way, and how it did
//!   against the planted bugs is said;
//! - a piece with no recorded test program of the harness's is refused,
//!   with the way out;
//! - the newest measure is kept whether it passes or not
//!   (`driver-measure.json`), and what it missed is the person's to look at
//!   and rule out, with a reason that is kept (`--missed`, `--rule-out`,
//!   `--take-back`).

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use harness_core::driver::DriverValidation;
use std::path::Path;
use std::process::Command;

const CASE: &str = "../../targets/tractor/cases/Hidden-Tests/B01_organic/compress_bc5_lib";

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "build" || name_str == "target" || name_str == ".lock" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir(&from, &to);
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

/// A temp copy of the case, adopted.
fn case(tag: &str) -> common::Scratch {
    harness_core::adopt::testing::adoption_file();
    let t = std::env::temp_dir().join(format!("harness-measure-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join(CASE), &t);
    harness_core::adopt::testing::adopt(&t);
    common::Scratch::new(t)
}

fn status_line(t: &Path) -> String {
    let r = harness(&["state", "status", "--target", t.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    r.stdout
        .lines()
        .find(|l| l.starts_with("status: u-lib "))
        .unwrap_or_else(|| panic!("no u-lib line: {}", r.stdout))
        .to_string()
}

fn measure_again(t: &Path) -> Run {
    harness(&[
        "gen-driver",
        "u-lib",
        "--target",
        t.to_str().unwrap(),
        "--measure-again",
    ])
}

#[test]
fn a_test_program_measured_the_old_way_stays_good_until_measured_again() {
    let t = case("old");
    let record_path = t.join("migration/units/u-lib/driver-validation.json");
    let driver_path = t.join("migration/units/u-lib/driver.c");
    let old_bytes = std::fs::read(&record_path).unwrap();
    let old = DriverValidation::load(&record_path).unwrap();
    assert!(old.measured_the_old_way());
    let before = status_line(&t);
    assert!(!before.contains("test-program="), "{before}");

    // Today's check refuses a test program that no longer builds: the
    // earlier record is kept, byte for byte, and still counts.
    let driver = std::fs::read_to_string(&driver_path).unwrap();
    std::fs::write(&driver_path, "int main(void) { return nothing; }\n").unwrap();
    let r = measure_again(&t);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("gen-driver: the test program did not pass: driver-build"),
        "{}",
        r.stdout
    );
    let target = t.to_str().unwrap();
    assert!(
        r.stdout.contains(&format!(
            "gen-driver: its earlier record is kept and still counts; `harness gen-driver u-lib \
             --promote --target {target} --provider <name> --model <model>` asks for a stronger \
             test program"
        )),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read(&record_path).unwrap(), old_bytes);

    // The test program as it was: measured today's way, and recorded.
    std::fs::write(&driver_path, &driver).unwrap();
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("gen-driver: measured u-lib's test program again and recorded "),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("gen-driver: planted bugs: caught "),
        "{}",
        r.stdout
    );
    let new = DriverValidation::load(&record_path).unwrap();
    assert!(!new.measured_the_old_way(), "{:?}", new.inputs.toolchain);
    assert_eq!(new.inputs.driver, old.inputs.driver);
    assert_eq!(status_line(&t), before);
    // No model was asked: the traces are the ones the case came with.
    assert_eq!(
        traces(&t),
        ["6a0e1ba6.request.json", "6a0e1ba6.response.json"]
    );
}

/// The file names in the piece's test-program traces, sorted.
fn traces(t: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(t.join("migration/units/u-lib/driver-traces"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_piece_without_a_recorded_test_program_is_refused_with_the_way_out() {
    let t = case("none");
    std::fs::remove_file(t.join("migration/units/u-lib/driver-validation.json")).unwrap();
    let r = measure_again(&t);
    assert_ne!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let target = t.to_str().unwrap();
    assert!(
        r.stderr.contains(&format!(
            "`u-lib` has no test program the harness wrote and recorded, so there is nothing to \
             measure again; `harness gen-driver u-lib --target {target} --provider <name> \
             --model <model>` asks for one"
        )),
        "{}",
        r.stderr
    );
}

/// Calls both functions of the piece on one input and prints four bytes of
/// what they give: every check before the planted bugs passes, and half of
/// those are missed.
const WEAK_TEST_PROGRAM: &str = "#include <stdio.h>\n#include \"lib.h\"\n\
void stb__CompressAlphaBlock(unsigned char *dest, unsigned char *src, int stride);\n\
int main(void) {\n\
  unsigned char src[64], dst[16] = {0};\n\
  for (int i = 0; i < 64; i++) src[i] = (unsigned char)(9 + (i == 4));\n\
  compress_bc5(dst, src);\n\
  stb__CompressAlphaBlock(dst, src, 1);\n\
  for (int i = 0; i < 4; i++) printf(\"%d \", dst[i]);\n\
  printf(\"\\n\");\n\
  return 0;\n\
}\n";

/// `harness gen-driver u-lib <flags>` on the copy at `t`.
fn on_missed(t: &Path, flags: &[&str]) -> Run {
    let mut args = vec!["gen-driver", "u-lib", "--target", t.to_str().unwrap()];
    args.extend(flags);
    harness(&args)
}

/// A refusal: exit 1, `says` in it, and the command it offers.
fn refused(r: &Run, says: &str, offers: &str) {
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(says) && r.stderr.contains(offers),
        "{says} / {offers}: {}",
        r.stderr
    );
}

/// The whole of it: see what was missed, rule one out, take it back.
#[test]
fn a_person_sees_every_missed_bug_and_rules_one_out() {
    let t = case("missed");
    let unit = t.join("migration/units/u-lib");
    let (record, newest) = (
        unit.join("driver-validation.json"),
        unit.join("driver-measure.json"),
    );
    let rulings = unit.join("ruled-out.jsonl");
    let missed_now = || {
        let v = DriverValidation::load(&newest).unwrap();
        let m = v.mutation.unwrap();
        m.all_missed().into_iter().cloned().collect::<Vec<_>>()
    };

    // The record the case came with does not say what each bug changed:
    // they are listed by place, and none can be ruled out yet.
    let r = on_missed(&t, &["--missed"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("made before what each planted bug changed was kept")
            && r.stdout.contains("--measure-again")
            && r.stdout.contains("a planted bug of the kind "),
        "{}",
        r.stdout
    );
    let r = on_missed(&t, &["--rule-out", "0123abcd", "--because", "why"]);
    refused(&r, "none can be ruled out yet", "--measure-again");
    assert!(!newest.exists() && !rulings.exists());

    // Measured again, green: the record and the newest measure are one.
    assert_eq!(measure_again(&t).code, 0);
    let good_bytes = std::fs::read(&record).unwrap();
    assert_eq!(std::fs::read(&newest).unwrap(), good_bytes);
    let good_missed = missed_now();

    // A weaker test program: refused, every missed bug on a line of its
    // own, the measure kept beside the record, which stays as it was.
    let driver = std::fs::read_to_string(unit.join("driver.c")).unwrap();
    std::fs::write(unit.join("driver.c"), WEAK_TEST_PROGRAM).unwrap();
    let r = measure_again(&t);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(std::fs::read(&record).unwrap(), good_bytes);
    let red = std::fs::read(&newest).unwrap();
    let measured = DriverValidation::load(&newest).unwrap();
    assert!(!measured.green);
    let missed = missed_now();
    assert!(missed.len() > harness_core::driver::MISSED_DESCRIBED);
    assert!(missed
        .iter()
        .all(|s| s.key.len() == 64 && !s.was.is_empty()));
    assert!(
        r.stdout
            .contains(&format!("gen-driver: missed ({}):\n", missed.len()))
            && !r.stdout.contains(" more\n")
            && r.stdout.contains("--missed"),
        "{}",
        r.stdout
    );
    for (i, bug) in missed.iter().enumerate() {
        let line = format!(
            "{:>3}. {}: {}",
            i + 1,
            bug.place_words(false),
            bug.change_words()
        );
        assert!(r.stdout.lines().any(|l| l == line), "{line}: {}", r.stdout);
    }

    // The same with its key and its line of C.
    let r = on_missed(&t, &["--missed"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let source = std::fs::read_to_string(t.join("test_case/src/lib.c")).unwrap();
    let lines: Vec<&str> = r.stdout.lines().collect();
    for bug in &missed {
        let at = lines
            .iter()
            .position(|l| l.contains(&format!(". {}  line {} in ", &bug.key[..8], bug.line)))
            .unwrap_or_else(|| panic!("{bug:?}: {}", r.stdout));
        let c = source.lines().nth(bug.line as usize - 1).unwrap().trim();
        assert_eq!(lines[at + 1].trim(), c);
    }
    let next = lines.last().unwrap();
    assert!(
        next.starts_with("Next: ") && next.contains("--rule-out <key> --because "),
        "{next}"
    );

    // What cannot be done is refused with the way out, and keeps nothing.
    let key = &missed[0].key[..8];
    refused(
        &on_missed(&t, &["--rule-out", key]),
        "needs your reason",
        "--because",
    );
    refused(
        &on_missed(&t, &["--rule-out", key, "--because", " "]),
        "the reason is empty",
        "--because",
    );
    refused(
        &on_missed(&t, &["--rule-out", &key[..7], "--because", "why"]),
        "at least 8",
        "--missed",
    );
    refused(
        &on_missed(&t, &["--rule-out", "00000000", "--because", "why"]),
        "has a key starting with `00000000`",
        "--missed",
    );
    refused(
        &on_missed(&t, &["--take-back", key]),
        "you have ruled out no planted bug",
        "--missed",
    );
    assert!(!rulings.exists());

    // One ruled out: kept with its reason, measured again at once, and
    // said everywhere the count is.
    let why = "only the first four bytes are ever read";
    let r = on_missed(&t, &["--rule-out", key, "--because", why]);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("gen-driver: ruled out line ")
            && r.stdout
                .contains("; 1 more was ruled out by you as changing nothing a test can see — "),
        "{}",
        r.stdout
    );
    let kept = std::fs::read_to_string(&rulings).unwrap();
    assert_eq!(kept.lines().count(), 1);
    assert!(kept.contains(why) && kept.contains(&measured.inputs.unit_source));
    let m = DriverValidation::load(&newest).unwrap().mutation.unwrap();
    assert_eq!(m.ruled_out[0].bug, missed[0]);
    assert_eq!(m.compiled, measured.mutation.as_ref().unwrap().compiled);
    refused(
        &on_missed(&t, &["--rule-out", key, "--because", why]),
        "is ruled out already",
        "--take-back",
    );
    let r = on_missed(&t, &["--missed"]);
    assert!(
        r.stdout.contains("Ruled out by you, not counted (1):")
            && r.stdout.contains(&format!("     {key}  line "))
            && r.stdout.contains(&format!(": \"{why}\"")),
        "{}",
        r.stdout
    );

    // Taken back: the measure is what it was, byte for byte; both lines
    // stay on file.
    let r = on_missed(&t, &["--take-back", key]);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stdout.contains(" is no longer ruled out"), "{}", r.stdout);
    assert_eq!(std::fs::read(&newest).unwrap(), red);
    assert_eq!(
        std::fs::read_to_string(&rulings).unwrap().lines().count(),
        2
    );
    assert_eq!(std::fs::read(&record).unwrap(), good_bytes);

    // The test program as it was: the newest measure is of another one, so
    // the record's own missed bugs are read. One ruled out leaves it green,
    // and the record says so.
    std::fs::write(unit.join("driver.c"), &driver).unwrap();
    let r = on_missed(&t, &["--missed"]);
    assert!(
        r.stdout
            .contains(&format!("Missed ({}):", good_missed.len())),
        "{}",
        r.stdout
    );
    let key = &good_missed[0].key[..8];
    let r = on_missed(&t, &["--rule-out", key, "--because", why]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let v = DriverValidation::load(&record).unwrap();
    assert_eq!(v.mutation.unwrap().ruled_out[0].bug, good_missed[0]);
    assert_eq!(
        std::fs::read(&record).unwrap(),
        std::fs::read(&newest).unwrap()
    );

    // Taken back under a test program that does not pass: the record that
    // still counts left that bug out, and that is said.
    std::fs::write(unit.join("driver.c"), WEAK_TEST_PROGRAM).unwrap();
    let decided = std::fs::read_to_string(&rulings).unwrap();
    let leaning = std::fs::read(&record).unwrap();
    let r = on_missed(&t, &["--take-back", key, "--because", "I looked again"]);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(
            "gen-driver: that earlier record left out 1 planted bug you ruled out then and have \
             taken back since"
        ),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read(&record).unwrap(), leaning);
    std::fs::write(unit.join("driver.c"), &driver).unwrap();
    std::fs::write(&rulings, decided).unwrap();

    // The C changes: the decision lapses and is shown as such, and nothing
    // is ruled out on a measure of other C.
    let c = t.join("test_case/src/lib.c");
    std::fs::write(&c, format!("/* one more line */\n{source}")).unwrap();
    let r = on_missed(&t, &["--missed"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("is of other C or another test program")
            && r.stdout.contains("they count for nothing now (1):")
            && !r.stdout.contains("not counted (1)"),
        "{}",
        r.stdout
    );
    let r = on_missed(&t, &["--rule-out", &good_missed[1].key, "--because", "why"]);
    refused(&r, "source changed since planning", "scan");

    // A file of decisions with a line that cannot be read is an error that
    // names it.
    std::fs::write(&rulings, "{}\n").unwrap();
    refused(&on_missed(&t, &["--missed"]), "ruled-out.jsonl", "line 1");
}
