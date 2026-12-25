//! The files a scenario puts beside its input (`files = […]`), end to end on
//! the two-piece fixture: the judge of a piece, the features map, the check on
//! many real inputs and the runs watched after it all start the program in a
//! folder that holds them, the C and the Rust alike.

mod common;

use common::{two, write, TempDir};
use harness_core::features::{self, FeatureSnapshot};
use harness_core::inputs_check::{self as ic, difference_words, Report, Skip, State, WayCounts};
use harness_core::ledger::Ledger;
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Verdict};
use harness_oracle::{
    inputs_check, map_features, watch_real_inputs, CAbiDifferential, InputsCheck, InputsProgress,
    MapProgress, RanOn,
};
use std::path::Path;

/// Asked for 1000, the piece adds up the bytes of `small.dict` in its folder;
/// asked for 1001 it writes `new` over it. Its test program asks for neither.
const CALLEE_C: &str = "#include \"callee.h\"\n#include <fcntl.h>\n#include <unistd.h>\n\
int callee_mix(int a) {\n\
  if (a == 1000) {\n\
    unsigned char part[64];\n\
    int sum = 0;\n\
    int fd = open(\"small.dict\", O_RDONLY);\n\
    long n = fd < 0 ? 0 : read(fd, part, sizeof part);\n\
    for (long i = 0; i < n; i++) sum += part[i];\n\
    if (fd >= 0) close(fd);\n\
    return sum;\n\
  }\n\
  if (a == 1001) {\n\
    int fd = open(\"small.dict\", O_WRONLY | O_TRUNC);\n\
    long n = fd < 0 ? 0 : write(fd, \"new\", 3);\n\
    if (fd >= 0) close(fd);\n\
    return (int)n;\n\
  }\n\
  return (int)((unsigned)a * 31u + 7u);\n\
}\n";

/// The callee's Rust: what it reads of the dictionary, and what it writes.
fn callee_rs(reads: &str, writes: &str) -> String {
    format!(
        "#[no_mangle]\n\
         pub extern \"C\" fn callee_mix(a: i32) -> i32 {{\n\
             if a == 1000 {{ return {reads}; }}\n\
             if a == 1001 {{\n\
                 return if std::fs::write(\"small.dict\", {writes}).is_ok() {{ 3 }} else {{ 0 }};\n\
             }}\n\
             (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}}\n"
    )
}

/// As the C does.
const READS: &str =
    "std::fs::read(\"small.dict\").map_or(0, |all| all.iter().map(|b| i32::from(*b)).sum())";

/// Tells of the dictionary (`-d`), of one it writes over (`-w`) or of none,
/// and the name and size of a file named after it.
const MAIN_C: &str = "#include <stdio.h>\n#include <string.h>\n#include <sys/stat.h>\n\
#include \"caller.h\"\n#include \"callee.h\"\n\
int dict_mark(int n);\n\
int main(int argc, char** argv) {\n\
  struct stat st;\n\
  int c, all = 0;\n\
  if (argc < 2) return 2;\n\
  if (stat(\"small.dict\", &st) == 0)\n\
    printf(\"a dictionary %d %lld\\n\", dict_mark(1), (long long)st.st_mtime);\n\
  if (strcmp(argv[1], \"-w\") == 0) printf(\"wrote %d\\n\", callee_mix(1001));\n\
  if (strcmp(argv[1], \"-d\") == 0) printf(\"sum %d\\n\", callee_mix(1000));\n\
  if (argc > 2 && stat(argv[2], &st) == 0)\n\
    printf(\"%s %lld\\n\", argv[2], (long long)st.st_size);\n\
  while ((c = getchar()) != EOF) all++;\n\
  printf(\"%d %d\\n\", all, caller_sum(3));\n\
  return 0;\n\
}\n";

const FEATURES: &str = "schema_version = 1\n\n\
[[feature]]\nid = \"dict\"\nname = \"Use a dictionary\"\n\n\
[[scenario]]\nfeature = \"dict\"\nid = \"with\"\nargs = [\"-d\", \"{input}\"]\n\
input = \"data/five.txt\"\nfiles = [\"sample:rand\", \"data/small.dict\"]\n\n\
[[scenario]]\nfeature = \"dict\"\nid = \"piped\"\nargs = [\"-d\"]\n\
input = \"data/five.txt\"\nstdin = \"pipe\"\nfiles = [\"data/small.dict\"]\n\n\
[[scenario]]\nfeature = \"dict\"\nid = \"alone\"\nargs = [\"-d\"]\nfiles = [\"data/small.dict\"]\n\n\
[[scenario]]\nfeature = \"dict\"\nid = \"wrote\"\nargs = [\"-w\"]\n\
files = [\"data/small.dict\", \"sample:empty\"]\n\n\
[[scenario]]\nfeature = \"dict\"\nid = \"without\"\nargs = [\"-d\", \"{input}\"]\n\
input = \"data/five.txt\"\n";

/// The fixture with the callee's Rust `callee`, taken in.
fn laid_out(root: &Path, callee: &str) -> TargetContext {
    let target = two::lay_out(root);
    write(&root.join("src/two/main.c"), MAIN_C);
    write(&root.join("src/two/callee.c"), CALLEE_C);
    write(
        &root.join("src/two/dict.c"),
        "int dict_mark(int n) { return n + 1; }\n",
    );
    two::scanned(
        root,
        &[("src/two/dict.c", "dict_mark", "int dict_mark(int n)")],
    );
    // What the scan would say of the callee: it opens a file, so its Rust may.
    let facts = Ledger::of(&target).facts_path();
    let mut scan = Facts::load(&facts).expect("facts");
    let main_opens = scan.refs.iter().find(|r| r.to == "fopen");
    let mut opens = main_opens.expect("main opens files").clone();
    (opens.from, opens.file) = ("callee_mix".into(), "src/two/callee.c".into());
    scan.refs.push(opens);
    scan.store(&facts).expect("facts stored");
    two::write_crate(root, "u-callee", "callee_rs", callee);
    two::set_plan(root, "verified", "pending", "\"u-callee\"");
    write(&root.join("migration/features/features.toml"), FEATURES);
    write(&root.join("data/five.txt"), "abcde");
    write(&root.join("data/small.dict"), "ab");
    // One real input has the name of the dictionary.
    write(&root.join("migration/inputs/small.dict"), "abcdefg");
    target
}

/// The scenarios' checks of the callee's verdict: id, passed, detail.
fn judged(target: &TargetContext, root: &Path) -> (Verdict, Vec<(String, bool, String)>) {
    let verdict = CAbiDifferential
        .verify(target, &two::unit(root, "u-callee"))
        .expect("oracle runs");
    let checks = verdict
        .checks
        .iter()
        .filter_map(|c| {
            let id = c.name.strip_prefix("feature:dict/")?;
            Some((id.to_string(), c.passed, c.detail.clone()))
        })
        .collect();
    (verdict, checks)
}

/// The names of the checks that failed.
fn failed(verdict: &Verdict) -> Vec<&str> {
    let failed = verdict.checks.iter().filter(|c| !c.passed);
    failed.map(|c| c.name.as_str()).collect()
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

/// A Rust that reads the dictionary as the C does passes every scenario, and
/// what no run touched is not said to be left. One that does not read it fails
/// those that give it one and print of it, and no other; one that writes
/// something else over it fails the one that writes.
#[test]
fn the_judge_gives_both_programs_the_files_beside_the_input() {
    let tmp = TempDir::new("files-judge");
    let root = tmp.path();
    let target = laid_out(root, &callee_rs(READS, "\"new\""));
    let (verdict, checks) = judged(&target, root);
    assert!(verdict.green, "{verdict:#?}");
    let same = |id: &str| {
        let check = checks.iter().find(|c| c.0 == id);
        check.map(|c| c.2.as_str()).expect("a check")
    };
    let identical = |bytes: usize| format!("exit 0; stdout {bytes} bytes identical; stderr empty");
    // `a dictionary 2 0`, its time an input's; `sum 195`, a and b; the input's
    // name and size; how much was on standard input, and the caller's 117.
    let (told, sum) = ("a dictionary 2 0\n".len(), "sum 195\n".len());
    assert_eq!(checks.len(), 5, "{checks:?}");
    assert_eq!(
        same("with"),
        identical(told + sum + "five.txt 5\n".len() + "0 117\n".len())
    );
    assert_eq!(same("piped"), identical(told + sum + "5 117\n".len()));
    assert_eq!(same("alone"), identical(told + sum + "0 117\n".len()));
    assert_eq!(
        same("wrote"),
        format!(
            "{}; 1 file identical",
            identical(told + "wrote 3\n".len() + "0 117\n".len())
        )
    );
    assert_eq!(
        same("without"),
        identical("sum 0\nfive.txt 5\n0 117\n".len())
    );

    let tmp = TempDir::new("files-judge-not-read");
    let root = tmp.path();
    let target = laid_out(root, &callee_rs("0", "\"new\""));
    assert_eq!(
        failed(&judged(&target, root).0),
        [
            "feature:dict/with",
            "feature:dict/piped",
            "feature:dict/alone"
        ]
    );

    let tmp = TempDir::new("files-judge-other");
    let root = tmp.path();
    let target = laid_out(root, &callee_rs(READS, "\"other\""));
    let (verdict, checks) = judged(&target, root);
    assert_eq!(failed(&verdict), ["feature:dict/wrote"]);
    assert_eq!(checks[3].2, "file 1 of 1 differs: contents (sizes 3 vs 5)");
}

/// A scenario with a file that is gone is not run, and no other is touched.
#[test]
fn a_file_that_cannot_be_used_is_the_scenarios_own_skip() {
    let tmp = TempDir::new("files-gone");
    let root = tmp.path();
    let target = laid_out(root, &callee_rs(READS, "\"new\""));
    let text = FEATURES.replacen("data/small.dict", "data/gone.dict", 1);
    write(&root.join("migration/features/features.toml"), &text);
    let (verdict, checks) = judged(&target, root);
    assert!(verdict.green, "{verdict:#?}");
    let ran: Vec<&str> = checks.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(ran, ["piped", "alone", "wrote", "without"]);
    assert_eq!(
        verdict.inputs.features_skipped,
        ["dict/with: file-unusable"]
    );
    let map = mapped(&target);
    assert_eq!(
        map.scenarios[0].reason.as_deref(),
        Some("file-unusable: missing: data/gone.dict")
    );
    assert_eq!(
        map.scenarios.iter().map(|s| &s.end).collect::<Vec<_>>(),
        ["not run", "exit 0", "exit 0", "exit 0", "exit 0"]
    );
    // It reads back, held to the scenario it is of.
    let ledger = Ledger::of(&target);
    let facts = Facts::load(&ledger.facts_path()).expect("facts");
    write(
        &features::map_path(&ledger),
        std::str::from_utf8(&map.to_bytes().expect("bytes")).expect("text"),
    );
    let read = features::load_map(&ledger, &facts);
    assert!(
        matches!(&read, features::MapState::Loaded { map: read, .. } if **read == map),
        "{read:?}"
    );

    // In the check on real inputs none of that way's runs is made.
    let (report, ran_on) = checked(&target);
    let runs = report.counts.inputs_run as u64;
    assert_eq!(
        report.shapes[1].counts,
        Some(WayCounts {
            runs,
            skipped: runs,
            ..WayCounts::default()
        })
    );
    let skipped = [(Skip::FileUnusable.token().to_string(), runs)];
    assert_eq!(report.counts.skipped, skipped.clone().into());
    let record = watch_real_inputs(&target, &report, &ran_on, &mut Silent)
        .expect("no error")
        .expect("something ran");
    assert_eq!(record.not_counted, skipped.into());
}

/// The features map of `target`.
fn mapped(target: &TargetContext) -> features::FeatureMap {
    let facts = Facts::load(&Ledger::of(target).facts_path()).expect("facts");
    let FeatureSnapshot::Valid { features, digest } = FeatureSnapshot::load(target) else {
        panic!("valid")
    };
    map_features(target, &facts, &features, &digest, &mut Silent).expect("maps")
}

/// The copy that notes what runs has the files too: what runs only with a
/// dictionary is noted for the scenarios that have one, and one that writes
/// over it has left one file.
#[test]
fn the_features_map_notes_what_runs_with_the_files() {
    let tmp = TempDir::new("files-map");
    let target = laid_out(tmp.path(), &callee_rs(READS, "\"new\""));
    let map = mapped(&target);
    let marks: Vec<(&str, bool, usize)> = map
        .scenarios
        .iter()
        .map(|s| {
            assert!(s.stable && s.probe_agrees, "{s:?}");
            let marked = s.functions.iter().any(|(_, name)| name == "dict_mark");
            (s.scenario.as_str(), marked, s.files_left as usize)
        })
        .collect();
    assert_eq!(
        marks,
        [
            ("with", true, 0),
            ("piped", true, 0),
            ("alone", true, 0),
            ("wrote", true, 1),
            ("without", false, 0),
        ]
    );
}

/// The check on many real inputs.
fn checked(target: &TargetContext) -> (Report, RanOn) {
    let done = inputs_check(target, 4, &mut Silent).expect("the check runs");
    let InputsCheck::Done(report, ran_on) = done else {
        panic!("it runs")
    };
    (*report, ran_on)
}

/// Every input is run with the same files beside it, one that has the name of
/// such a file too, and so are the runs watched after; the report and the
/// record are of what those files held.
#[test]
fn real_inputs_are_run_with_the_files_too() {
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
    let [plain, with, piped, without] = [
        "-c",
        "-d (with the sample sample_rand.bin and data/small.dict in its folder)",
        "-d (standard input from a pipe; with data/small.dict in its folder)",
        "-d",
    ]
    .map(str::to_string);
    let tmp = TempDir::new("files-inputs");
    let root = tmp.path();
    let target = laid_out(root, &callee_rs(READS, "\"new\""));
    let (report, ran_on) = checked(&target);
    assert!(report.agrees(), "{report:#?}");
    assert_eq!(
        ways(&report),
        [
            (plain.clone(), agreed(4)),
            (with.clone(), agreed(4)),
            (piped.clone(), agreed(4)),
            (without.clone(), agreed(4)),
        ]
    );
    let ledger = Ledger::of(&target);
    write(
        &ic::report_path(&ledger),
        std::str::from_utf8(&report.to_bytes().expect("bytes")).expect("text"),
    );
    let record = watch_real_inputs(&target, &report, &ran_on, &mut Silent)
        .expect("no error")
        .expect("something ran");
    assert_eq!((record.watched, record.files), (16, 4), "{record:?}");
    assert!(record.functions.iter().any(|(_, name)| name == "dict_mark"));
    for (form, shape) in record.made_from.forms.iter().zip(&report.shapes) {
        assert!(form.same_way(shape));
    }
    // Both are of the dictionary as it was.
    let read = ic::load(&ledger).expect("a report");
    let state = || ic::state(root, Some(&read), &ic::pieces_now(&target));
    assert_eq!(state(), State::Fresh);
    write(&root.join("data/small.dict"), "ba");
    assert_eq!(state(), State::OtherFiles);
    write(&root.join("data/small.dict"), "ab");
    assert_eq!(state(), State::Fresh);

    // The Rust that does not read it differs wherever there is one.
    let tmp = TempDir::new("files-inputs-not-read");
    let root = tmp.path();
    let (report, _) = checked(&laid_out(root, &callee_rs("0", "\"new\"")));
    assert_eq!(
        ways(&report),
        [
            (plain, agreed(4)),
            (with, agreed(0)),
            (piped, agreed(0)),
            // One of the inputs is a dictionary by its own name there.
            (without, agreed(3)),
        ]
    );
    let words: Vec<String> = report
        .differences
        .iter()
        .map(|d| difference_words(&report, d))
        .collect();
    let expected = "-d (standard input from a pipe; with data/small.dict in its folder) on \
                    migration/inputs/small.dict (stdout differs at byte ";
    assert!(words.iter().any(|w| w.starts_with(expected)), "{words:?}");
    // The input of that name was run under another, beside the file.
    let on_its_name = report
        .differences
        .iter()
        .find(|d| d.shape == 1 && d.input == "migration/inputs/small.dict");
    let part = &on_its_name.expect("it differs").parts[0];
    assert!(part.c.contains("fsmall.dict 7"), "{part:?}");
    let named = report.named.as_ref().expect("a piece is named");
    assert_eq!(named.goes_away_with, ["u-callee"]);
}
