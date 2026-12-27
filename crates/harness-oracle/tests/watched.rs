//! Which of the C's functions run on real inputs, end to end: the real-inputs
//! check on the two-piece fixture with two more pieces, one that only a real
//! input reaches and one that nothing does, then some of its runs watched on
//! the copy of the C that notes which functions run, in the sandbox. The
//! comparison comes out the same whatever the watching comes to.

mod common;

use common::{two, write, TempDir};
use harness_core::features::{self, FeatureSnapshot};
use harness_core::inputs_check::{report_path, Report};
use harness_core::ledger::Ledger;
use harness_core::watched::{self, Loaded, Record};
use harness_core::{Facts, TargetContext};
use harness_oracle::{
    inputs_check, watch_real_inputs, watched_lines, InputsCheck, InputsProgress, RanOn,
};
use std::path::Path;

/// The lines of progress.
#[derive(Default)]
struct Said(Vec<String>);

impl InputsProgress for Said {
    fn message(&mut self, text: &str) {
        self.0.push(text.to_string());
    }

    fn runs(&mut self, _: u64, _: u64) {}
}

/// Reads its file: one that starts with `Rare` goes through `rare_mark`, one
/// that starts with `Hang` never ends, and no file here starts with the byte
/// that `never_mark` waits for. One that starts with `Proc` prints the number
/// of its process, another each time. The last four do as they say only in the copy
/// that notes what runs, which it knows by the folder it is in.
const MAIN_C: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include <unistd.h>\n#include \"caller.h\"\n#include \"callee.h\"\n\
int rare_mark(int n);\n\
int never_mark(int n);\n\
int main(int argc, char** argv) {\n\
  char head[4] = {0};\n\
  int count = 0, c;\n\
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  if (!f) return 2;\n\
  while ((c = fgetc(f)) != EOF) { if (count < 4) head[count] = (char)c; count++; }\n\
  fclose(f);\n\
  if (head[0] == 'R' && head[1] == 'a' && head[2] == 'r') count = rare_mark(count);\n\
  if (head[0] == 1 && head[1] == 1 && head[2] == 1 && head[3] == 1) count = never_mark(count);\n\
  if (head[0] == 'H' && head[1] == 'a' && head[2] == 'n') for (;;) {}\n\
  if (!strncmp(head, \"Proc\", 4)) printf(\"%ld\\n\", (long)getpid());\n\
  if (strstr(argv[0], \"/n/\")) {\n\
    if (!strncmp(head, \"Slow\", 4)) for (;;) {}\n\
    if (!strncmp(head, \"Boom\", 4)) abort();\n\
    if (!strncmp(head, \"Else\", 4)) count++;\n\
    if (!strncmp(head, \"Gone\", 4)) {\n\
      char notes[4096];\n\
      snprintf(notes, sizeof notes, \"%s/.ruharness-notes\", getenv(\"TMPDIR\"));\n\
      remove(notes);\n\
    }\n\
  }\n\
  printf(\"%d %d\\n\", caller_sum(count % 50), callee_mix(count));\n\
  return 0;\n\
}\n";

const FEATURES: &str = "schema_version = 1\n\n\
[[feature]]\nid = \"count\"\nname = \"Count\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\n";

/// The fixture, each piece but the start in Rust, and one file of the
/// person's that reaches `rare_mark`.
fn laid_out(root: &Path) -> TargetContext {
    let target = two::lay_out(root);
    write(&root.join("src/two/main.c"), MAIN_C);
    let mut plan = two::plan_toml("verified", "verified", "\"u-callee\"");
    two::write_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    for (name, sum) in [("rare", "n + 1"), ("never", "n + 2")] {
        write(
            &root.join(format!("src/two/{name}.c")),
            &format!("int {name}_mark(int n) {{ return {sum}; }}\n"),
        );
        plan.push_str(&format!(
            "\n[[unit]]\nid = \"u-{name}\"\nstatus = \"verified\"\nfiles = [\"src/two/{name}.c\"]\n\
             symbols = [\"{name}_mark\"]\ninterface = [\"int {name}_mark(int n)\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-{name}/driver.c\"\nrust_crate = \"{name}_rs\"\n\
             replaces = [\"src/two/{name}.c\"]\n"
        ));
        two::write_crate(
            root,
            &format!("u-{name}"),
            &format!("{name}_rs"),
            &format!("#[no_mangle]\npub extern \"C\" fn {name}_mark(n: i32) -> i32 {{ {sum} }}\n"),
        );
    }
    write(&root.join("migration/plan.toml"), &plan);
    two::scanned(
        root,
        &[
            ("src/two/rare.c", "rare_mark", "int rare_mark(int n)"),
            ("src/two/never.c", "never_mark", "int never_mark(int n)"),
        ],
    );
    write(&root.join("migration/features/features.toml"), FEATURES);
    write(&root.join("migration/inputs/rare.txt"), "Rare enough");
    target
}

/// The comparison, its report as `harness inputs check` stores it.
fn compared(target: &TargetContext, max: usize) -> (Report, RanOn) {
    let InputsCheck::Done(report, ran_on) =
        inputs_check(target, max, &mut Said::default()).expect("the check runs")
    else {
        panic!("it runs")
    };
    assert!(report.agrees(), "{report:#?}");
    (*report, ran_on)
}

/// Store `report`, as `harness inputs check` does before it watches.
fn stored(target: &TargetContext, report: &Report) {
    write(
        &report_path(&Ledger::of(target)),
        std::str::from_utf8(&report.to_bytes().expect("bytes")).expect("text"),
    );
}

/// The watching after it, both stored and the record read back.
fn watched(target: &TargetContext, (report, ran_on): &(Report, RanOn)) -> Record {
    stored(target, report);
    let record = watch_real_inputs(target, report, ran_on, &mut Said::default())
        .expect("no error")
        .expect("something ran");
    let path = watched::path(&Ledger::of(target));
    write(
        &path,
        std::str::from_utf8(&record.to_bytes().expect("bytes")).expect("text"),
    );
    assert_eq!(
        watched::load(&Ledger::of(target)),
        Loaded::Record(Box::new(record.clone()))
    );
    record
}

struct Silent;

impl harness_oracle::MapProgress for Silent {
    fn message(&mut self, _: &str) {}

    fn scenario(&mut self, _: &features::ScenarioRecord, _: usize, _: usize) {}
}

/// Make and store the features map.
fn mapped(target: &TargetContext) {
    let ledger = Ledger::of(target);
    let facts = Facts::load(&ledger.facts_path()).expect("facts");
    let FeatureSnapshot::Valid { features, digest } = FeatureSnapshot::load(target) else {
        panic!("valid")
    };
    let map = harness_oracle::map_features(target, &facts, &features, &digest, &mut Silent)
        .expect("maps");
    write(
        &features::map_path(&ledger),
        std::str::from_utf8(&map.to_bytes().expect("bytes")).expect("text"),
    );
}

#[test]
fn the_runs_on_real_inputs_are_watched_after_they_are_compared() {
    let tmp = TempDir::new("watched");
    let root = tmp.path();
    let target = laid_out(root);
    // Three samples and the person's file: fewer than the check takes.
    let report = compared(&target, 4);
    assert_eq!(report.0.counts.runs, 4);
    let mut said = Said::default();
    let record = watch_real_inputs(&target, &report.0, &report.1, &mut said)
        .expect("no error")
        .expect("something ran");
    assert_eq!(
        said.0.first().map(String::as_str),
        Some("copying source_dir into a scratch copy that notes each function it runs…")
    );
    assert_eq!(
        said.0.last().map(String::as_str),
        Some("watching which of the C's functions run, in 4 of the 4 runs…")
    );
    assert_eq!((record.watched, record.files), (4, 4));
    assert_eq!((record.of.runs, record.of.files), (4, 4));
    assert_eq!(record.of.ran_at, report.0.ran_at);
    assert_eq!(record.made_from.at_most, 4);
    assert_eq!(record.could_not, None);
    assert!(record.not_counted.is_empty(), "{record:?}");
    let pair = |file: &str, name: &str| (format!("src/two/{file}"), name.to_string());
    assert_eq!(
        record.functions,
        [
            pair("callee.c", "callee_mix"),
            pair("caller.c", "caller_sum"),
            pair("main.c", "main"),
            pair("rare.c", "rare_mark"),
        ]
    );
    assert!(record.unwatched.is_empty(), "{record:?}");
    // The features map's own folder is not touched.
    assert!(!root.join("migration/build/.features").exists());

    // No map yet: what the scenarios run is not known, and is said so.
    watched(&target, &report);
    assert_eq!(
        watched_lines(&target).expect("lines"),
        [
            "watched 4 of the 4 runs: they were seen to run 4 functions of the C (what the \
             scenarios run is \
             not recorded: no map of it was made (`harness features map` makes one))",
            "none of the 4 watched runs was seen to run a function in the own files of 1 piece in \
             Rust: u-never",
        ]
    );
    mapped(&target);
    let now = [
        "watched 4 of the 4 runs: they were seen to run 4 functions of the C, 1 of which no \
         scenario ran; the \
         scenarios and these runs together were seen to run 4 functions",
        "no scenario and none of the 4 watched runs was seen to run a function in the own files of \
         1 piece in Rust: u-never",
    ];
    assert_eq!(watched_lines(&target).expect("lines"), now);
    // The Rust that was compared in these runs is no longer there: no piece
    // is one they reached.
    let no_longer = |why: &str| {
        assert_eq!(
            watched_lines(&target).expect("lines"),
            [format!(
                "the record of which of the C's functions these runs run no longer holds: {why}"
            )]
        );
    };
    let rare_rs = root.join("migration/units/u-rare/rare_rs/src/lib.rs");
    let rust = std::fs::read_to_string(&rare_rs).expect("the Rust");
    write(&rare_rs, &format!("{rust}// changed\n"));
    no_longer("since the report of the check on many real inputs the Rust of 1 piece changed");
    write(&rare_rs, &rust);
    assert_eq!(watched_lines(&target).expect("lines"), now);
    // Another run of the check, ended before anything of it was watched.
    let mut another = report.0.clone();
    another.ran_at = "2026-12-01T00:00:00Z".into();
    stored(&target, &another);
    no_longer(
        "the report here of the check on many real inputs is of another run of it, and no record \
         of watched runs of that one is here",
    );
    write(&report_path(&Ledger::of(&target)), "{");
    no_longer("the report of the check on many real inputs could not be read");
    std::fs::remove_file(report_path(&Ledger::of(&target))).expect("the test's own file");
    no_longer("no report of the check on many real inputs is here");
    stored(&target, &report.0);
    assert_eq!(watched_lines(&target).expect("lines"), now);
    // The C is.
    let c = std::fs::read_to_string(root.join("src/two/rare.c")).expect("the C");
    write(&root.join("src/two/rare.c"), &format!("{c}/* changed */\n"));
    two::scanned(root, &[]);
    assert_eq!(
        watched_lines(&target).expect("lines"),
        ["the record of which of the C's functions these runs run no longer holds: the program's \
        C, or how it is built, changed"]
    );

    // The check takes every file there is, fewer than are watched at most:
    // one more file is one it would run.
    let report = compared(&target, 2000);
    let all = report.0.counts.inputs_run as u64;
    assert_eq!(report.0.counts.inputs_left_out, 0);
    assert!(all > 4 && all < 200, "{all}");
    let record = watched(&target, &report);
    assert_eq!((record.watched, record.of.files), (all, all));
    assert_eq!(record.made_from.at_most, 200);
    write(&root.join("migration/inputs/more.txt"), "more");
    assert_eq!(
        watched_lines(&target).expect("lines"),
        ["the record of which of the C's functions these runs run no longer holds: the files it \
        runs on changed"]
    );
}

/// A run that never ends is no watched run, and is said; what the others ran
/// stands.
#[test]
fn a_watched_run_that_does_not_finish_is_not_counted() {
    let tmp = TempDir::new("watched-hang");
    let root = tmp.path();
    let target = laid_out(root);
    write(&root.join("migration/inputs/a.txt"), "Hang here");
    let report = compared(&target, 5);
    assert_eq!(report.0.counts.skipped_total(), 1);
    let record = watched(&target, &report);
    assert_eq!(record.watched, 4);
    assert_eq!(record.not_counted, [("c-timed-out".to_string(), 1)].into());
    assert!(record.functions.iter().any(|(_, name)| name == "rare_mark"));
    mapped(&target);
    assert_eq!(
        watched_lines(&target)
            .expect("lines")
            .first()
            .map(String::as_str),
        Some(
            "watched 4 of the 5 runs: they were seen to run 4 functions of the C, 1 of which no \
             scenario ran; \
             the scenarios and these runs together were seen to run 4 functions; 1 more was \
             chosen and \
             does not count as watched (1 because the C program did not finish in 10 s)"
        )
    );
}

/// Each run of which what ran is not counted is told by what it was: the C's
/// own end, a C that does not do the same twice, the copy's end, a copy that did otherwise than the C, and notes that
/// cannot be read. The C is not blamed for what the copy did, nor the copy for
/// what the C does.
#[test]
fn each_run_that_is_not_counted_is_told_by_what_it_was() {
    let tmp = TempDir::new("watched-why");
    let root = tmp.path();
    let target = laid_out(root);
    for (name, text) in [
        ("a", "Hang here"),
        ("b", "Slow copy"),
        ("c", "Boom copy"),
        ("d", "Else copy"),
        ("e", "Gone notes"),
        ("f", "Process number"),
    ] {
        write(&root.join(format!("migration/inputs/{name}.txt")), text);
    }
    let report = compared(&target, 10);
    let c_did = [("c-timed-out", 1), ("c-unstable", 1)];
    let c_did = c_did.map(|(why, n)| (why.to_string(), n));
    assert_eq!(report.0.counts.skipped, c_did.into());
    let record = watched(&target, &report);
    assert_eq!(record.watched, 4);
    assert_eq!(
        record.not_counted,
        [
            ("c-timed-out", 1),
            ("c-unstable", 1),
            ("copy-timed-out", 1),
            ("copy-crashed", 1),
            ("copy-differs", 1),
            ("no-notes", 1),
        ]
        .map(|(why, n)| (why.to_string(), n))
        .into()
    );
}

/// A file added, or changed, while the check ran: the runs that would be
/// watched are not those that were compared, so none is, and the record that
/// says so is one the tool can read.
#[test]
fn files_that_change_while_the_check_runs_are_not_watched() {
    let tmp = TempDir::new("watched-files");
    let root = tmp.path();
    let target = laid_out(root);
    let report = compared(&target, 2000);
    let changed = "the files the program runs on changed while the check ran: run it again";
    let more = root.join("migration/inputs/more.txt");
    write(&more, "more");
    let record = watched(&target, &report);
    assert_eq!(record.could_not.as_deref(), Some(changed));
    assert_eq!(record.watched, 0);
    assert_eq!(
        watched_lines(&target).expect("lines"),
        [format!(
            "which of the C's functions these runs run could not be watched: {changed}"
        )]
    );
    std::fs::remove_file(&more).expect("the test's own file");
    write(&root.join("migration/inputs/rare.txt"), "Rarely");
    let record = watched(&target, &report);
    assert_eq!(record.could_not.as_deref(), Some(changed));
}

/// A program the copy cannot be made of, an include that leaves `source_dir`,
/// is compared as before, and what the comparison came to stays as it is
/// after the watching; the record says why nothing was watched. So does
/// one of a C that is not the scan's.
#[test]
fn a_copy_that_does_not_build_leaves_the_comparison_as_it_is() {
    let tmp = TempDir::new("watched-no-copy");
    let root = tmp.path();
    let target = laid_out(root);
    write(&root.join("src/outside.h"), "#define EXTRA 1\n");
    let c = std::fs::read_to_string(root.join("src/two/rare.c")).expect("the C");
    write(
        &root.join("src/two/rare.c"),
        &format!("#include \"../outside.h\"\n{c}"),
    );
    let report = compared(&target, 4);
    let record = watched(&target, &report);
    let why = record.could_not.expect("why");
    assert_eq!(
        why,
        "the program's C changed since the scan (a file added, changed or gone): scan the project \
         first"
    );
    // And that is what is said, not that the record is older than the C.
    assert_eq!(
        watched_lines(&target).expect("lines"),
        [format!(
            "which of the C's functions these runs run could not be watched: {why}"
        )]
    );
    two::scanned(root, &[]);
    let record = watched(&target, &report);
    assert_eq!((record.watched, record.functions.len()), (0, 0));
    let why = record.could_not.expect("why");
    assert!(
        why.contains("outside.h") && why.contains("the scratch copy"),
        "{why}"
    );
    // Nothing here is the features map's.
    assert!(!why.contains("features map"), "{why}");
    let lines = watched_lines(&target).expect("lines");
    assert_eq!(
        lines,
        [format!(
            "which of the C's functions these runs run could not be watched: {why}"
        )]
    );
    // The comparison's report and its C program are as they were, and it
    // comes to the same again.
    let ledger = Ledger::of(&target);
    assert_eq!(
        harness_core::inputs_check::load(&ledger).as_ref(),
        Some(&report.0)
    );
    let name = features::program_name(&target.config);
    let c = ledger
        .build_dir()
        .join(harness_oracle::INPUTS_CHECK_BUILD_DIR)
        .join("c")
        .join(name);
    assert_eq!(
        harness_core::hash::file_hash(&c).expect("the C program"),
        report.0.programs.c
    );
    let again = compared(&target, 4).0;
    assert_eq!(
        (again.counts, again.shapes, again.differences),
        (
            report.0.counts.clone(),
            report.0.shapes.clone(),
            report.0.differences.clone()
        )
    );
    // A program that does not link was not run: nothing of it is watched.
    let (mut nothing, ran_on) = report;
    nothing.counts = Default::default();
    assert_eq!(
        watch_real_inputs(&target, &nothing, &ran_on, &mut Said::default()).expect("no error"),
        None
    );
}

/// Without the scan nothing can be watched, and that is what is said: not
/// that something is recorded. The record holds the files the comparison
/// ran on, so none of them is said to have changed once a scan is there.
#[test]
fn a_scan_that_cannot_be_read_is_told_as_that_alone() {
    let tmp = TempDir::new("watched-no-scan");
    let root = tmp.path();
    let target = laid_out(root);
    let report = compared(&target, 4);
    let facts = Ledger::of(&target).facts_path();
    let scan = std::fs::read_to_string(&facts).expect("the scan");
    write(&facts, "{");
    let without = watched(&target, &report);
    let why = without.could_not.expect("why");
    assert!(why.contains("facts.json"), "{why}");
    assert_eq!(
        watched_lines(&target).expect("lines"),
        [format!(
            "which of the C's functions these runs run could not be watched: {why}"
        )]
    );
    write(&facts, &scan);
    let with = watched(&target, &report);
    assert_eq!((with.watched, with.could_not), (4, None));
    assert_eq!(
        without.made_from.changed(&with.made_from, true),
        ["the scan of the C changed"]
    );
}
