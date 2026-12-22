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
    // earlier record is kept, byte for byte, for the test program it is of.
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
            "gen-driver: its earlier record no longer counts: its check is of another test program \
             than the one in place; `harness gen-driver u-lib --promote --target {target} \
             --provider <name> --model <model>` asks for a stronger test program"
        )),
        "{}",
        r.stdout
    );
    // Everyone who asks says the same of it, in the same words.
    let why = format!(
        "its check is of another test program than the one in place; measured again since, it did \
         not pass: `harness gen-driver u-lib --missed --target {target}`"
    );
    let line = status_line(&t);
    assert!(
        line.contains(&format!(" test-program=out-of-date({why}")),
        "{line}"
    );
    let r = harness(&[
        "migrate",
        "u-lib",
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr
            .contains(&format!("the test program of `u-lib` is stale: {why}")),
        "{}",
        r.stderr
    );
    let r = harness(&["run", "--list", "--target", target]);
    assert!(
        r.stdout
            .contains("its check is of another test program than the one in place"),
        "{}\n{}",
        r.stdout,
        r.stderr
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
    let target = t.to_str().unwrap();
    // One the harness wrote (its question and its answer are on file) whose
    // record is gone is not called the person's own: put the record back.
    let record = t.join("migration/units/u-lib/driver-validation.json");
    std::fs::remove_file(&record).unwrap();
    let gone = "`u-lib`'s test program: the record of its check is gone \
                (driver-validation.json); put that file back (git), or take its driver.c away \
                and run `harness gen-driver u-lib";
    let r = measure_again(&t);
    assert_ne!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains(gone), "{}", r.stderr);
    let r = harness(&["gen-driver", "u-lib", "--target", target]);
    assert_ne!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains(gone), "{}", r.stderr);
    // With no try at it either, a person wrote it: `gen-driver` would not
    // replace it, so it is not what is offered.
    std::fs::remove_dir_all(t.join("migration/units/u-lib/driver-attempts")).unwrap();
    let r = measure_again(&t);
    assert_ne!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "`u-lib`'s test program was written by hand (migration/units/u-lib/driver.c)"
        ) && r.stderr.contains(&format!(
            "edit it there, and `harness verify u-lib --target {target}` judges the piece's Rust \
             by it"
        )) && !r.stderr.contains("gen-driver u-lib"),
        "{}",
        r.stderr
    );
    // None at all: one is asked for.
    std::fs::remove_file(t.join("migration/units/u-lib/driver.c")).unwrap();
    let r = measure_again(&t);
    assert_ne!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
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
    let numbered = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| {
                l.trim_start()
                    .split_once(". ")
                    .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
            })
            .map(str::to_string)
            .collect()
    };
    let refusal = numbered(&r.stdout);
    assert_eq!(refusal.len(), missed.len(), "{}", r.stdout);
    for (i, bug) in missed.iter().enumerate() {
        let line = format!(
            "{:>3}. {}  {}: {}",
            i + 1,
            &bug.key[..8],
            bug.place_words(false),
            bug.change_words()
        );
        assert!(refusal[i].starts_with(&line), "{line}: {}", refusal[i]);
    }
    // Two of line 47 read the same: told apart by where they are in it.
    let twins = refusal
        .iter()
        .filter(|l| l.contains(" (at column "))
        .count();
    assert_eq!(twins, 2, "{refusal:?}");

    // The very same list, each with its line of C under it.
    let r = on_missed(&t, &["--missed"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(numbered(&r.stdout), refusal);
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

    // The C changes: the decision lapses and is shown as such, and nothing
    // is ruled out on a measure of other C.
    let c = t.join("test_case/src/lib.c");
    std::fs::write(&c, format!("/* one more line */\n{source}")).unwrap();
    let r = on_missed(&t, &["--missed"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains(
            "this measure does not count today: it was checked on other C than the piece has now; \
             `harness gen-driver"
        ) && r.stdout.contains("they count for nothing now (1):")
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

/// Asked for a stronger test program, the question shows the one in use and
/// every bug it missed, and the command says so; before a measure of today's
/// test program it says what to run first.
#[test]
fn the_question_for_a_stronger_test_program_shows_what_the_old_one_missed() {
    let t = case("stronger-question");
    let unit = t.join("migration/units/u-lib");
    assert_eq!(measure_again(&t).code, 0);
    let ask = || {
        on_missed(
            &t,
            &["--promote", "--provider", "external", "--model", "nobody"],
        )
    };
    let question = |r: &Run| {
        let words = format!("{}{}", r.stdout, r.stderr);
        let path = words
            .lines()
            .find_map(|l| l.strip_prefix("awaiting response: "))
            .unwrap_or_else(|| panic!("no hand-off in {words}"))
            .replace(".response.json", ".request.json");
        let text = std::fs::read_to_string(path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["user"].as_str().unwrap().to_string()
    };
    let r = ask();
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let user = question(&r);
    let measure = DriverValidation::load(&unit.join("driver-measure.json")).unwrap();
    let stats = measure.mutation.unwrap();
    let missed = stats.all_missed();
    assert!(!missed.is_empty());
    assert!(
        r.stdout.contains(&format!(
            "u-lib has a test program, which caught {} of {} planted bugs; the question for a \
             stronger one shows it, and the {} planted bug",
            stats.killed,
            stats.compiled,
            missed.len()
        )),
        "{}",
        r.stdout
    );
    let driver = std::fs::read_to_string(unit.join("driver.c")).unwrap();
    assert!(user.contains("\n[DRIVER IN USE]\n") && user.contains(driver.trim_end()));
    for bug in missed {
        let words = format!(". {}: {}", bug.place_words(false), bug.change_words());
        assert!(user.contains(&words), "{words}");
    }

    // The test program changed by hand and not measured: the question is the
    // ordinary one, and the line says what makes it say more.
    std::fs::write(unit.join("driver.c"), WEAK_TEST_PROGRAM).unwrap();
    let r = ask();
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(
            "does not count today (its check is of another test program than the one in place), so \
             the question cannot say what it missed; `harness gen-driver"
        ) && r.stdout.contains("--measure-again"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    assert!(!question(&r).contains("[DRIVER IN USE]"));

    // A measure or a record that cannot be read: the ordinary question, and
    // the line says so.
    std::fs::write(unit.join("driver.c"), &driver).unwrap();
    let record = std::fs::read(unit.join("driver-validation.json")).unwrap();
    for name in ["driver-measure.json", "driver-validation.json"] {
        // The second is read where the first is not there.
        let _ = std::fs::remove_file(unit.join("driver-measure.json"));
        std::fs::write(unit.join(name), "{ damaged").unwrap();
        let r = ask();
        assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
        assert!(
            r.stdout
                .contains("the measure of u-lib's test program cannot be read (parse error in ")
                && r.stdout.contains("so the question is the ordinary one")
                && r.stdout.contains("--measure-again"),
            "{name}: {}\n{}",
            r.stdout,
            r.stderr
        );
        assert!(!question(&r).contains("[DRIVER IN USE]"), "{name}");
    }
    std::fs::write(unit.join("driver-validation.json"), &record).unwrap();

    // The person's own decisions that cannot be read: what a new test
    // program is measured by, so nothing is asked, and the way out is said.
    std::fs::write(unit.join("ruled-out.jsonl"), "{}\n").unwrap();
    let r = ask();
    refused(
        &r,
        "your decisions on u-lib's planted bugs cannot be read",
        "line 1",
    );
    assert!(
        r.stderr
            .contains("Put that file back (git) or mend the line")
            && !r.stderr.contains("awaiting"),
        "{}",
        r.stderr
    );
}

/// `harness <words> --target <t>`, one line of its output: the one that
/// starts with `start`.
fn line_of(t: &Path, words: &[&str], start: &str) -> String {
    let mut args = words.to_vec();
    args.extend(["--target", t.to_str().unwrap()]);
    let r = harness(&args);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    r.stdout
        .lines()
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("no line {start}: {}", r.stdout))
        .to_string()
}

/// A pass made with a planted bug ruled out counts only while it is ruled
/// out: taken back, the test program is out of date wherever that is asked,
/// with the reason and the way out; ruled out again, it counts again.
#[test]
fn a_pass_that_rests_on_a_decision_taken_back_stops_counting() {
    let t = case("leaning");
    let unit = t.join("migration/units/u-lib");
    let record = unit.join("driver-validation.json");
    let rulings = unit.join("ruled-out.jsonl");
    // A piece still C, its weak test program held to a rule two decisions
    // are enough to pass.
    let config = t.join("harness.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{text}\n[driver]\nmin_kill_ratio = 0.52\n"),
    )
    .unwrap();
    let plan = t.join("migration/plan.toml");
    let text = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(&plan, text.replace("\"verified\"", "\"pending\"")).unwrap();
    for f in [
        "oracle-latest.json",
        "oracle-latest.md",
        "oracle-last-green.json",
    ] {
        std::fs::remove_file(unit.join(f)).unwrap();
    }
    std::fs::write(unit.join("driver.c"), WEAK_TEST_PROGRAM).unwrap();
    assert_eq!(measure_again(&t).code, 10);

    // Rule out the first missed bug until it passes.
    let why = "for the test";
    let mut last = String::new();
    let mut passed = false;
    for _ in 0..5 {
        let m = DriverValidation::load(&unit.join("driver-measure.json")).unwrap();
        last = m.mutation.unwrap().survivors[0].key.clone();
        if on_missed(&t, &["--rule-out", &last, "--because", why]).code == 0 {
            passed = true;
            break;
        }
    }
    assert!(passed);
    let green = std::fs::read(&record).unwrap();
    let at_green = std::fs::read_to_string(&rulings).unwrap();
    let status = || line_of(&t, &["state", "status"], "status: u-lib ");
    let list = || line_of(&t, &["run", "--list"], "run:   1. u-lib ");
    assert!(!status().contains("test-program="), "{}", status());
    assert!(list().ends_with(" — its Rust"), "{}", list());

    // Taken back, the test program does not pass: the record stays, and no
    // longer counts.
    let rests = "its measure rests on a planted bug you ruled out and then took back (line ";
    let r = on_missed(&t, &["--take-back", &last]);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "gen-driver: its earlier record no longer counts: {rests}"
        )) && !r.stdout.contains("still counts"),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read(&record).unwrap(), green);
    let line = status();
    assert!(
        line.contains(&format!(" test-program=out-of-date({rests}"))
            && line.contains("measured again since, it did not pass: `harness gen-driver u-lib"),
        "{line}"
    );
    let line = list();
    assert!(
        line.contains(&format!(
            " — a new test program (the one in place is out of date: {rests}"
        )),
        "{line}"
    );
    let migrate = || {
        harness(&[
            "migrate",
            "u-lib",
            "--target",
            t.to_str().unwrap(),
            "--provider",
            "external",
            "--model",
            "m",
            "--retry",
        ])
    };
    refused(&migrate(), rests, "asks for a stronger test program");

    // The same before anything was measured again (a take-back cut short):
    // measuring again is the way out, and no model is asked.
    let red = std::fs::read(unit.join("driver-measure.json")).unwrap();
    std::fs::write(unit.join("driver-measure.json"), &green).unwrap();
    let again = "measure it again: `harness gen-driver u-lib --measure-again";
    assert!(status().contains(again), "{}", status());
    let line = list();
    assert!(
        line.contains(&format!(
            "its test program measured again, with no model (its check is out of date: {rests}"
        )) && line.ends_with("), then its Rust"),
        "{line}"
    );
    refused(&migrate(), rests, "--measure-again");
    // A run makes that measure itself. It does not pass: that is a measure
    // like any other, so the piece is not moved, no model is asked now, and
    // what comes next is a new test program.
    let r = harness(&[
        "run",
        "--target",
        t.to_str().unwrap(),
        "--provider",
        "external",
        "--model",
        "m",
    ]);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    for said in [
        "run: piece 1 of 1, u-lib: its test program is measured again; no model is asked",
        "u-lib: not moved — its test program, measured again, did not pass the checks against \
         the C (the lines above say which)",
        "run: u-lib: to try its test program again: `harness gen-driver u-lib",
    ] {
        assert!(r.stdout.contains(said), "{said}\n{}", r.stdout);
    }
    assert!(!r.stderr.contains("awaiting"), "{}", r.stderr);
    assert!(list().contains("a new test program"), "{}", list());
    std::fs::write(unit.join("driver-measure.json"), &green).unwrap();
    // And that bug can be ruled out again from there: it passes again.
    let r = on_missed(&t, &["--rule-out", &last, "--because", why]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(std::fs::read(&record).unwrap(), green);
    assert!(!status().contains("test-program="), "{}", status());

    // The decision standing again is enough, with no new measure.
    std::fs::write(unit.join("driver-measure.json"), &red).unwrap();
    std::fs::write(&rulings, &at_green).unwrap();
    assert!(!status().contains("test-program="), "{}", status());
    assert!(list().ends_with(" — its Rust"), "{}", list());
}

/// A record that says there was no place for a bug, of C that has many
/// (zstd's cover.c, 2026-12-21): it no longer counts, wherever that is
/// asked, and measuring again, with no model, makes one that does.
#[test]
fn a_record_that_planted_nothing_in_c_with_code_stops_counting() {
    let t = case("nowhere");
    let record = t.join("migration/units/u-lib/driver-validation.json");
    assert!(!status_line(&t).contains("test-program="));
    let mut v = DriverValidation::load(&record).unwrap();
    v.mutation = Some(harness_core::driver::MutationStats::default());
    v.store(&record).unwrap();
    let line = status_line(&t);
    assert!(
        line.contains(
            " test-program=out-of-date(its strength was never measured: an earlier harness could \
             not read "
        ) && line.contains("measure it again: `harness gen-driver u-lib --measure-again"),
        "{line}"
    );
    let list = harness(&["run", "--list", "--target", t.to_str().unwrap()]);
    assert!(
        list.stdout.contains("its strength was never measured"),
        "{}",
        list.stdout
    );
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        DriverValidation::load(&record)
            .unwrap()
            .mutation
            .unwrap()
            .sites
            > 0
    );
    assert!(!status_line(&t).contains("test-program="));
}

/// The case with all of `u-lib`'s code in a header, scanned and planned. A
/// copy of that header compiles until a file `flag` is there: what the
/// harness can measure changes, and the C does not.
fn code_in_a_header(tag: &str) -> (common::Scratch, std::path::PathBuf) {
    let t = case(tag);
    let target = t.to_str().unwrap().to_string();
    let flag = t.canonicalize().unwrap().join("flag");
    let src = t.join("test_case/src");
    let was = std::fs::read_to_string(src.join("lib.c")).unwrap();
    let code = was
        .replace("#include \"lib.h\"\n", "")
        .replace("stb__CompressAlphaBlock(", "one_block(")
        .replace("void one_block", "static void one_block")
        .replace("void compress_bc5", "static void two_blocks");
    std::fs::create_dir_all(src.join("deep")).unwrap();
    std::fs::write(
        src.join("deep/code.h"),
        format!(
            "#if __has_include(\"{}\") && !__has_include(\"notes.txt\")\n#error no notes\n\
             #endif\n{code}",
            flag.display()
        ),
    )
    .unwrap();
    std::fs::write(src.join("deep/notes.txt"), "").unwrap();
    std::fs::write(
        src.join("lib.c"),
        "#include \"lib.h\"\n#include \"deep/code.h\"\n\
         void stb__CompressAlphaBlock(unsigned char *dest, unsigned char *src, int stride) {\n    \
         one_block(dest, src, stride);\n}\n\
         void compress_bc5(unsigned char *dest, const unsigned char *src) {\n    \
         two_blocks(dest, src);\n}\n",
    )
    .unwrap();
    for command in ["scan", "plan"] {
        let r = harness(&[command, "--target", &target]);
        assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    }
    (t, flag)
}

/// Why no bug can be planted in [`code_in_a_header`] once its flag is there.
const FAULT: &str = "the strength of its test program could not be measured: the only code of the \
                     piece a bug can be planted in is in test_case/src/deep/code.h (a copy of \
                     test_case/src/lib.c with the files it includes does not compile (no \
                     notes)), where the harness could not plant one; this is a fault of the \
                     harness, not of the test program";

/// The record of `u-lib` made one that planted nothing, of other C than the
/// piece has now: it does not count, and says nothing.
fn planted_nothing(t: &Path) {
    let record = t.join("migration/units/u-lib/driver-validation.json");
    let mut v = DriverValidation::load(&record).unwrap();
    v.mutation = Some(harness_core::driver::MutationStats::default());
    v.inputs.unit_source = "blake3:other".into();
    v.store(&record).unwrap();
}

/// All of a piece's code in a header no copy can be made of, and an old
/// record that planted nothing: measuring again settles it. The record says
/// that its strength could not be measured, and why; nothing asks for one
/// more measure, a run ends and names the piece, and how to try again is
/// said.
#[test]
fn a_piece_no_bug_can_be_planted_in_is_asked_for_one_measure_and_no_more() {
    let (t, flag) = code_in_a_header("not-measurable");
    let target = t.to_str().unwrap().to_string();
    std::fs::write(flag, "").unwrap();
    planted_nothing(&t);
    let line = status_line(&t);
    assert!(
        line.contains("measure it again: `harness gen-driver u-lib --measure-again"),
        "{line}"
    );
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!("gen-driver: u-lib: {FAULT}\n")),
        "{}",
        r.stdout
    );
    let words = format!(
        "{FAULT}; `harness gen-driver u-lib --measure-again --target {target}` tries again"
    );
    let line = status_line(&t);
    assert!(
        line.contains(&format!(" test-program=not-measured({words})")),
        "{line}"
    );

    // Its Rust is checked with it, and then nothing is left to do.
    let r = harness(&["verify", "u-lib", "--target", &target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = harness(&["verify", "--behind", "--target", &target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = harness(&["run", "--list", "--target", &target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(
        r.stdout,
        format!(
            "run: nothing to move now\nrun: every piece is in Rust and accepted\n\
             run: u-lib: {words}\nrun: nothing was run (--list)\n"
        )
    );
    let r = harness(&["run", "--target", &target]);
    assert!(
        r.stdout.starts_with(&format!(
            "run: every piece is in Rust and accepted — nothing to move\nrun: u-lib: \
             {words}\n"
        )),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
}

/// The same fault never takes the place of what says more, and never lets a
/// piece that is still C move: a measure of planted bugs, a red measure and
/// the record of a piece in C stay byte for byte, and the command stops.
#[test]
fn a_fault_of_the_harness_never_replaces_a_measure() {
    let (t, flag) = code_in_a_header("fault");
    let target = t.to_str().unwrap().to_string();
    let unit = t.join("migration/units/u-lib");
    let (record, newest) = (
        unit.join("driver-validation.json"),
        unit.join("driver-measure.json"),
    );
    let read = |p: &Path| std::fs::read(p).ok();
    let stops = |words: &str| {
        let before = (read(&record), read(&newest));
        let r = measure_again(&t);
        assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(words), "{}", r.stderr);
        assert!((read(&record), read(&newest)) == before, "{words}");
    };
    let kept = format!("{FAULT}; what is recorded of the test program of `u-lib` stays as it is");
    // What is there does not count: the Rust is not stuck for that.
    let and_goes_on = format!(
        "{kept}. Its Rust is not stuck for that: `harness verify u-lib --target {target}` checks \
         it (that comes first if its C changed), and `harness export --to <folder> --target \
         {target}` writes the program, whose README says that its test program's check does not \
         count"
    );

    // Measured well, then no copy can be made any more (another compiler
    // could do that too): the good record stays, and counts.
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let good = DriverValidation::load(&record).unwrap();
    assert!(good.mutation.as_ref().unwrap().killed > 0);
    assert!(!status_line(&t).contains("test-program="));
    std::fs::write(&flag, "").unwrap();
    stops(&format!("{kept}\n"));
    assert!(!status_line(&t).contains("test-program="));

    // Its newest measure was red: that stays too.
    planted_nothing(&t);
    let mut red = good.clone();
    red.green = false;
    red.store(&newest).unwrap();
    stops(&and_goes_on);

    // Still C: refused as a new test program is, in the same words, and no
    // Rust is made for it. Its Rust is in its folder still (its last check
    // failed, say): how to have it back is said.
    let nothing = DriverValidation::load(&record).unwrap();
    nothing.store(&newest).unwrap();
    let plan = t.join("migration/plan.toml");
    let text = std::fs::read_to_string(&plan).unwrap();
    assert_eq!(text.matches("status = \"verified\"").count(), 1);
    std::fs::write(
        &plan,
        text.replace("status = \"verified\"", "status = \"pending\""),
    )
    .unwrap();
    let still_c = format!(
        "`u-lib` cannot be tested yet: {FAULT}, and the piece can stay C until it is mended"
    );
    stops(&format!(
        "{still_c}. It has Rust in its folder: put the earlier Rust back or mend it there, then \
         `harness verify u-lib --target {target}`; a pass makes it verified again"
    ));
    let ask = |args: &[&str]| {
        let mut all = args.to_vec();
        all.extend([
            "--target",
            &target,
            "--provider",
            "external",
            "--model",
            "m",
        ]);
        harness(&all)
    };
    let r = ask(&["gen-driver", "u-lib", "--promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains(&still_c), "{}", r.stderr);
    let r = ask(&["migrate", "u-lib"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr
            .contains("it was checked on other C than the piece has now"),
        "{}",
        r.stderr
    );
}

/// Every file under `dir` with its bytes.
fn tree(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.extend(tree(&path));
        } else {
            out.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    out
}

/// A record that says a test program could not be measured is a note, never
/// a pass: the Rust in use is checked and run with it, no other Rust is
/// asked for or accepted on it, and a measure made since, one that did not
/// pass, rules over it.
#[test]
fn a_note_that_nothing_could_be_measured_is_never_a_pass() {
    let (t, flag) = code_in_a_header("note");
    let target = t.to_str().unwrap().to_string();
    let unit = t.join("migration/units/u-lib");
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let good = DriverValidation::load(&unit.join("driver-validation.json")).unwrap();
    std::fs::write(flag, "").unwrap();
    planted_nothing(&t);
    let nothing = DriverValidation::load(&unit.join("driver-validation.json")).unwrap();
    nothing.store(&unit.join("driver-measure.json")).unwrap();
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(status_line(&t).contains(" test-program=not-measured("));
    let r = harness(&["verify", "u-lib", "--target", &target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    let attempt = "a-6a10449ac847";
    let external = ["--provider", "external", "--model", "m"];
    let in_use = unit.join("u_lib_rs").to_str().unwrap().to_string();
    let new_rust: [(&str, Vec<&str>); 6] = [
        ("migrate", vec!["migrate", "u-lib"]),
        (
            "migrate",
            vec!["migrate", "u-lib", "--from", attempt, "--steer", "faster"],
        ),
        ("migrate", vec!["migrate", "u-lib", "--steer-speed"]),
        ("migrate", vec!["migrate", "u-lib", "--steer-worth-knowing"]),
        ("promote", vec!["promote", "u-lib", attempt, "--replace"]),
        ("override", vec!["override", "u-lib", &in_use]),
    ];
    let all_refused = |words: &str| {
        let before = tree(&t.join("migration"));
        for (command, args) in &new_rust {
            let mut args = args.clone();
            args.extend(["--target", &target]);
            if *command == "migrate" {
                args.extend(external);
            }
            let r = harness(&args);
            assert_eq!(r.code, 1, "{args:?}: {}\n{}", r.stdout, r.stderr);
            assert!(r.stderr.contains(words), "{args:?}: {}", r.stderr);
            assert!(tree(&t.join("migration")) == before, "{args:?}");
        }
    };
    all_refused(&format!(
        "{FAULT}; `harness gen-driver u-lib --measure-again --target {target}` tries again"
    ));

    // A bug could be planted since, and the test program was too weak.
    let mut red = good;
    red.green = false;
    red.store(&unit.join("driver-measure.json")).unwrap();
    let why =
        "how strong it is could not be measured when its check was recorded, and it was measured \
               since and did not pass; `harness gen-driver u-lib --missed";
    let line = status_line(&t);
    assert!(
        line.contains(&format!(" test-program=out-of-date({why}")) && !line.contains(FAULT),
        "{line}"
    );
    let r = harness(&["run", "--list", "--target", &target]);
    assert!(
        r.stdout.contains(why) && !r.stdout.contains(FAULT),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    all_refused(why);
}
