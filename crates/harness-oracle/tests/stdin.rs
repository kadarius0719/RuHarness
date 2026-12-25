//! A scenario's input on the program's standard input (`stdin = "file"` or
//! `"pipe"`), end to end on the two-piece fixture: the judge of a piece, the
//! features map, the check on many real inputs and the runs watched after it
//! all run the program with it, the C and the Rust alike.

mod common;

use common::{two, write, TempDir};
use harness_core::features::{self, FeatureSnapshot, Stdin};
use harness_core::inputs_check::{difference_words, Report, WayCounts};
use harness_core::ledger::Ledger;
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Verdict};
use harness_oracle::{
    inputs_check, map_features, watch_real_inputs, CAbiDifferential, InputsCheck, InputsProgress,
    MapProgress,
};
use std::path::Path;

/// Asked for 1000 or 1001, the piece reads what is left of standard input:
/// how many bytes, or what they add up to. Its test program asks for neither.
const CALLEE_C: &str = "#include \"callee.h\"\n#include <unistd.h>\n\
int callee_mix(int a) {\n\
  static unsigned count, sum;\n\
  unsigned char part[4096];\n\
  long n;\n\
  if (a == 1000 || a == 1001) {\n\
    while ((n = read(0, part, sizeof part)) > 0)\n\
      for (long i = 0; i < n; i++) { count++; sum = sum * 31u + part[i]; }\n\
    return (int)(a == 1000 ? count : sum);\n\
  }\n\
  return (int)((unsigned)a * 31u + 7u);\n\
}\n";

/// The same in Rust.
const READS: &str = "use std::io::Read;\n\
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};\n\
static COUNT: AtomicU32 = AtomicU32::new(0);\n\
static SUM: AtomicU32 = AtomicU32::new(0);\n\
#[no_mangle]\n\
pub extern \"C\" fn callee_mix(a: i32) -> i32 {\n\
    if a == 1000 || a == 1001 {\n\
        let mut all = Vec::new();\n\
        let _ = std::io::stdin().read_to_end(&mut all);\n\
        for b in all {\n\
            COUNT.fetch_add(1, Relaxed);\n\
            let sum = SUM.load(Relaxed).wrapping_mul(31).wrapping_add(b.into());\n\
            SUM.store(sum, Relaxed);\n\
        }\n\
        return if a == 1000 { COUNT.load(Relaxed) } else { SUM.load(Relaxed) } as i32;\n\
    }\n\
    (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n";

/// A Rust that takes standard input to be empty.
const IGNORES: &str = "#[no_mangle]\n\
pub extern \"C\" fn callee_mix(a: i32) -> i32 {\n\
    if a == 1000 || a == 1001 { return 0; }\n\
    (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n";

/// Says what its standard input is and what the piece read there. Given a
/// file's name it also says how long that file is.
const MAIN_C: &str = "#include <stdio.h>\n#include <sys/stat.h>\n#include \"caller.h\"\n#include \"callee.h\"\n\
int filed_mark(int n);\n\
int piped_mark(int n);\n\
int main(int argc, char** argv) {\n\
  struct stat st, named;\n\
  if (argc < 2 || fstat(0, &st) != 0) return 2;\n\
  if (argc > 2 && stat(argv[2], &named) == 0) printf(\"named %lld\\n\", (long long)named.st_size);\n\
  if (S_ISREG(st.st_mode)) printf(\"a file %d\\n\", filed_mark(1));\n\
  else if (S_ISFIFO(st.st_mode)) printf(\"a pipe %d\\n\", piped_mark(1));\n\
  else printf(\"neither\\n\");\n\
  printf(\"read %d\\n\", callee_mix(1000));\n\
  printf(\"sum %d\\n\", callee_mix(1001));\n\
  printf(\"%d\\n\", caller_sum(3));\n\
  return 0;\n\
}\n";

const FEATURES: &str = "schema_version = 1\n\n\
[[feature]]\nid = \"count\"\nname = \"Count\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"named\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"filed\"\nargs = [\"-c\"]\n\
input = \"data/five.txt\"\nstdin = \"file\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"piped\"\nargs = [\"-c\"]\n\
input = \"data/five.txt\"\nstdin = \"pipe\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"none\"\nargs = [\"-c\"]\n";

/// The fixture with the callee's Rust `callee_rs`, taken in.
fn laid_out(root: &Path, callee_rs: &str) -> TargetContext {
    let target = two::lay_out(root);
    write(&root.join("src/two/main.c"), MAIN_C);
    write(&root.join("src/two/callee.c"), CALLEE_C);
    for name in ["filed", "piped"] {
        write(
            &root.join(format!("src/two/{name}.c")),
            &format!("int {name}_mark(int n) {{ return n + 1; }}\n"),
        );
    }
    two::scanned(
        root,
        &[
            ("src/two/filed.c", "filed_mark", "int filed_mark(int n)"),
            ("src/two/piped.c", "piped_mark", "int piped_mark(int n)"),
        ],
    );
    two::write_crate(root, "u-callee", "callee_rs", callee_rs);
    two::set_plan(root, "verified", "pending", "\"u-callee\"");
    write(&root.join("migration/features/features.toml"), FEATURES);
    write(&root.join("data/five.txt"), "abcde");
    write(&root.join("migration/inputs/five.txt"), "abcde");
    target
}

/// The scenarios' checks of the callee's verdict: name, passed, detail.
fn judged(target: &TargetContext, root: &Path) -> (Verdict, Vec<(String, bool, String)>) {
    let verdict = CAbiDifferential
        .verify(target, &two::unit(root, "u-callee"))
        .expect("oracle runs");
    let checks = verdict
        .checks
        .iter()
        .filter(|c| c.name.starts_with(features::CHECK_PREFIX))
        .map(|c| (c.name.clone(), c.passed, c.detail.clone()))
        .collect();
    (verdict, checks)
}

/// Progress nobody reads.
struct Silent;

impl MapProgress for Silent {
    fn message(&mut self, _: &str) {}

    fn scenario(&mut self, _: &features::ScenarioRecord, _: usize, _: usize) {}
}

impl InputsProgress for Silent {
    fn message(&mut self, _: &str) {}

    fn runs(&mut self, _: u64, _: u64) {}
}

/// A Rust that reads standard input as the C does passes every scenario; one
/// that takes it to be empty fails the two that give something there, and no
/// other.
#[test]
fn the_judge_gives_both_programs_the_scenarios_standard_input() {
    let tmp = TempDir::new("stdin-judge");
    let root = tmp.path();
    let target = laid_out(root, READS);
    let (verdict, checks) = judged(&target, root);
    assert!(verdict.green, "{verdict:#?}");
    // What the C prints for five bytes: `a file 2` (or `a pipe 2`),
    // `read 5`, the sum of abcde (92599395), and the caller's 117.
    let identical = |bytes: u32| format!("exit 0; stdout {bytes} bytes identical; stderr empty");
    let same = |checks: &[(String, bool, String)], id: &str| {
        checks
            .iter()
            .find(|c| c.0 == format!("feature:count/{id}"))
            .map(|c| c.2.clone())
            .expect("a check")
    };
    assert_eq!(checks.len(), 4, "{checks:?}");
    assert_eq!(same(&checks, "filed"), identical(9 + 7 + 13 + 4));
    assert_eq!(same(&checks, "piped"), identical(9 + 7 + 13 + 4));
    // `neither`, `read 0`, `sum 0`.
    assert_eq!(same(&checks, "none"), identical(8 + 7 + 6 + 4));

    let tmp = TempDir::new("stdin-judge-ignored");
    let root = tmp.path();
    let target = laid_out(root, IGNORES);
    let (verdict, checks) = judged(&target, root);
    assert!(!verdict.green);
    let failed: Vec<&str> = verdict
        .checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(
        failed,
        ["feature:count/filed", "feature:count/piped"],
        "{checks:?}"
    );
}

/// The copy that notes what runs is given the same: what runs only for a
/// file, or only for a pipe, is noted for that scenario.
#[test]
fn the_features_map_notes_what_runs_on_that_standard_input() {
    let tmp = TempDir::new("stdin-map");
    let target = laid_out(tmp.path(), READS);
    let facts = Facts::load(&Ledger::of(&target).facts_path()).expect("facts");
    let FeatureSnapshot::Valid { features, digest } = FeatureSnapshot::load(&target) else {
        panic!("valid")
    };
    let map = map_features(&target, &facts, &features, &digest, &mut Silent).expect("maps");
    let marks: Vec<(&str, u64, Vec<&str>)> = map
        .scenarios
        .iter()
        .map(|s| {
            assert!(s.stable && s.probe_agrees, "{s:?}");
            assert_eq!(s.end, "exit 0");
            let ran = s.functions.iter().map(|(_, name)| name.as_str());
            let marks = ran.filter(|n| n.contains("_mark")).collect();
            (s.scenario.as_str(), s.stdout_bytes, marks)
        })
        .collect();
    assert_eq!(marks[1], ("filed", 33, vec!["filed_mark"]));
    assert_eq!(marks[2], ("piped", 33, vec!["piped_mark"]));
    assert_eq!((marks[0].0, &marks[0].2), ("named", &vec![]));
    assert_eq!(marks[3], ("none", 25, vec![]));
}

/// The check on many real inputs gives each file each of the ways, and the
/// runs watched after it are run the same.
#[test]
fn real_inputs_are_given_on_standard_input_too() {
    let run = |target: &TargetContext| {
        let done = inputs_check(target, 4, &mut Silent).expect("the check runs");
        let InputsCheck::Done(report, ran_on) = done else {
            panic!("it runs")
        };
        (*report, ran_on)
    };
    let ways = |report: &Report| -> Vec<(String, WayCounts)> {
        report
            .shapes
            .iter()
            .map(|s| (s.words(), s.counts.expect("counted")))
            .collect()
    };
    let agreed = |identical: u64| WayCounts {
        runs: 4,
        identical,
        different: 4 - identical,
        ..WayCounts::default()
    };
    let tmp = TempDir::new("stdin-inputs");
    let root = tmp.path();
    let target = laid_out(root, READS);
    let (report, ran_on) = run(&target);
    assert!(report.agrees(), "{report:#?}");
    let (named, filed, piped) = (
        "-c".to_string(),
        "-c (standard input from a file)".to_string(),
        "-c (standard input from a pipe)".to_string(),
    );
    assert_eq!(
        ways(&report),
        [
            (named.clone(), agreed(4)),
            (filed.clone(), agreed(4)),
            (piped.clone(), agreed(4)),
        ]
    );
    // Four different files, and the program reads each of them each way.
    assert!(report.shapes.iter().all(|s| s.one_result == Some(false)));
    write(
        &harness_core::inputs_check::report_path(&Ledger::of(&target)),
        std::str::from_utf8(&report.to_bytes().expect("bytes")).expect("text"),
    );
    let record = watch_real_inputs(&target, &report, &ran_on, &mut Silent)
        .expect("no error")
        .expect("something ran");
    assert_eq!((record.watched, record.files), (12, 4), "{record:?}");
    let marks: Vec<&str> = record
        .functions
        .iter()
        .map(|(_, name)| name.as_str())
        .filter(|n| n.contains("_mark"))
        .collect();
    assert_eq!(marks, ["filed_mark", "piped_mark"]);
    let forms: Vec<Option<Stdin>> = record.made_from.forms.iter().map(|f| f.stdin).collect();
    assert_eq!(forms, [None, Some(Stdin::File), Some(Stdin::Pipe)]);

    // The Rust that takes it to be empty: the one empty file is the same.
    let tmp = TempDir::new("stdin-inputs-ignored");
    let root = tmp.path();
    let (report, _) = run(&laid_out(root, IGNORES));
    assert_eq!(
        ways(&report),
        [(named, agreed(4)), (filed, agreed(1)), (piped, agreed(1))]
    );
    let words: Vec<String> = report
        .differences
        .iter()
        .map(|d| difference_words(&report, d))
        .collect();
    for way in [
        "-c (standard input from a file) on migration/inputs/five.txt (stdout differs at byte ",
        "-c (standard input from a pipe) on migration/inputs/five.txt (stdout differs at byte ",
    ] {
        assert!(words.iter().any(|w| w.starts_with(way)), "{words:?}");
    }
    let named = report.named.as_ref().expect("a piece is named");
    assert_eq!(named.goes_away_with, ["u-callee"]);
}
