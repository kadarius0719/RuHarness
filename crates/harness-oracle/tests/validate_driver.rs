//! `validate_driver` end to end against a tiny synthetic unit: a good driver
//! is green with mutation statistics; each way a driver can be wrong stops
//! the validation at the check that catches it.

mod common;

use common::{write, TempDir};
use harness_core::driver::{DriverValidation, FunctionDrawn, MutationStats, Survivor};
use harness_core::facts::FileRecord;
use harness_core::ledger::Ledger;
use harness_core::ruled_out::{self, Action, Ruling};
use harness_core::{Facts, TargetContext, Unit};
use harness_oracle::{
    check_in_place_timed, validate_driver, validate_driver_pinned, validate_driver_timed,
    with_trial_seam, Difference, InPlace, TrialSeam,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Two symbols; a file-scope table; every operator class the gate needs.
const UNIT_C: &str = "#include \"unit.h\"\n\
static const int weights[4] = {30, 50, 70, 110};\n\
int unit_score(int x, int y) {\n\
  int acc = 0;\n\
  for (int i = 0; i < 4; i++) {\n\
    if (x > i && y != 0) acc += weights[i] * x;\n\
    else acc -= (y << 1) ^ i;\n\
  }\n\
  return acc % 1000;\n\
}\n\
int unit_twice(int x) { return x * 2 + 1; }\n";

const GOOD_DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  for (int x = 0; x <= 20; x++)\n\
    for (int y = 0; y <= 20; y++)\n\
      printf(\"%d %d %d\\n\", x, y, unit_score(x, y));\n\
  for (int x = -5; x <= 40; x++) printf(\"twice %d %d\\n\", x, unit_twice(x));\n\
  return 0;\n\
}\n";

/// A score unit target; returns (context, unit, root). Only `cc` and `nm`
/// are allowlisted: validation needs nothing else.
fn score_target(root: &Path) -> (TargetContext, Unit) {
    score_target_with(root, "")
}

/// [`score_target`] with `oracle_extra` added to its `[oracle]` table.
fn score_target_with(root: &Path, oracle_extra: &str) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        &format!(
            "schema_version = 1\n\n[target]\nname = \"score\"\nsource_dir = \"src/score\"\n\n\
             [oracle]\nallowlist = [\"cc\", \"nm\"]\n{oracle_extra}"
        ),
    );
    write(
        &root.join("src/score/unit.h"),
        "int unit_score(int x, int y);\nint unit_twice(int x);\n",
    );
    write(&root.join("src/score/unit.c"), UNIT_C);
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            FileRecord {
                path: "src/score/unit.c".to_string(),
                hash: String::new(),
                includes: vec!["src/score/unit.h".to_string()],
            },
            FileRecord {
                path: "src/score/unit.h".to_string(),
                hash: String::new(),
                includes: Vec::new(),
            },
        ],
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-score\"\nstatus = \"pending\"\nfiles = [\"src/score/unit.c\"]\n\
         symbols = [\"unit_score\", \"unit_twice\"]\n",
    )
    .expect("unit parses");
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

/// Write `driver` as an attempt's candidate driver and validate it.
fn validate(tag: &str, driver: &str) -> (TempDir, DriverValidation) {
    let tmp = TempDir::new(tag);
    let (target, unit) = score_target(tmp.path());
    let path: PathBuf = tmp
        .path()
        .join("migration/units/u-score/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, driver);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    (tmp, v)
}

fn describe(v: &DriverValidation) -> String {
    v.checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

fn names(v: &DriverValidation) -> Vec<&str> {
    v.checks.iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn a_good_driver_is_green_with_mutation_stats() {
    let (tmp, v) = validate("dv-good", GOOD_DRIVER);
    eprintln!("{}\n{:?}", describe(&v), v.mutation);
    assert!(v.green, "{}", describe(&v));
    assert_eq!(
        names(&v),
        [
            "driver-build",
            "driver-shape",
            "symbols-called",
            "determinism",
            "opt-levels",
            "sanitizers",
            "mutation",
        ]
    );
    let stats = v.mutation.as_ref().expect("mutation stats recorded");
    // 22 sites until 2026-10-27; the zero mutant of every nonzero literal
    // (five here) made it 27, of which the policy samples 24.
    assert_eq!(stats.sites, 27, "{stats:?}");
    assert_eq!(stats.sampled, 24, "{stats:?}");
    assert!(stats.compiled >= 20, "{stats:?}");
    assert!(
        u64::from(stats.killed) * 1000 >= 600 * u64::from(stats.compiled),
        "{stats:?}"
    );
    // Record fields: schema, policy defaults, content-bound inputs.
    assert_eq!(v.schema, "ruharness-driver-validation");
    assert_eq!(v.unit, "u-score");
    assert_eq!(v.policy.max_mutants, 24);
    assert_eq!(v.policy.min_kill_permille, 600);
    assert!(v.inputs.unit_source.starts_with("blake3:"));
    assert!(v.inputs.driver.starts_with("blake3:"));
    assert!(v
        .inputs
        .toolchain
        .iter()
        .any(|t| t == "cflags: -ffp-contract=off"));
    assert!(v
        .inputs
        .toolchain
        .iter()
        .any(|t| t == "observable: stdout+stderr"));
    // Measured the way of 2026-12-19: drawn on, `#if` code included.
    assert!(!v.measured_the_old_way(), "{:?}", v.inputs.toolchain);
    assert!(v
        .inputs
        .toolchain
        .iter()
        .any(|t| t.starts_with("sandbox: ")));
    // Mutants were written under the unit build dir, never next to the unit.
    let dv = tmp.path().join("migration/build/u-score/dv");
    assert!(dv.join("mut-0/unit.c").exists());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("src/score/unit.c")).expect("unit.c"),
        UNIT_C,
        "the original C is never modified"
    );
    // Evidence is machine-independent.
    for check in &v.checks {
        assert!(!check.detail.contains("/Users/"), "{}", check.detail);
    }
}

#[test]
fn a_nondeterministic_driver_fails_determinism() {
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  int main(void) {\n\
                    int local = unit_score(3, 4) + unit_twice(2);\n\
                    printf(\"%d %lu\\n\", local, (unsigned long)&local);\n\
                    return 0;\n\
                  }\n";
    let (_tmp, v) = validate("dv-nondet", driver);
    assert!(!v.green);
    assert_eq!(
        names(&v),
        [
            "driver-build",
            "driver-shape",
            "symbols-called",
            "determinism"
        ],
        "{}",
        describe(&v)
    );
    let det = &v.checks[3];
    assert!(!det.passed);
    assert!(
        det.detail.contains("printed something else"),
        "{}",
        det.detail
    );
    assert!(v.mutation.is_none());
}

/// A test program that prints otherwise at `-O0` is told on which line, with
/// what each of the two builds printed there: a byte number alone tells
/// nobody what to look for.
#[test]
fn a_driver_that_prints_otherwise_at_o0_is_shown_the_line() {
    let tmp = TempDir::new("dv-o0-line");
    let (target, unit) = score_target(tmp.path());
    // The unit's own header gives another value without the optimizer.
    let header = tmp.path().join("src/score/unit.h");
    let declared = std::fs::read_to_string(&header).expect("the header");
    write(
        &header,
        &format!(
            "#ifdef __OPTIMIZE__\n#define UNIT_WAITS 2\n#else\n#define UNIT_WAITS 3\n#endif\n\
             {declared}"
        ),
    );
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  int main(void) {\n\
                    printf(\"score %d\\n\", unit_score(3, 4));\n\
                    printf(\"wait timed out: %d\\n\", unit_twice(UNIT_WAITS));\n\
                    return 0;\n\
                  }\n";
    let path = tmp
        .path()
        .join("migration/units/u-score/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, driver);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    assert!(!v.green);
    let check = v.checks.last().expect("a check");
    assert_eq!(check.name, "opt-levels", "{}", describe(&v));
    assert!(!check.passed);
    assert!(
        check
            .detail
            .starts_with("the -O0 build prints something else than -O2 (lens "),
        "{}",
        check.detail
    );
    assert!(
        check.detail.contains(") at line 2, after \"score ")
            && check.detail.contains(
                "the -O0 build printed \"wait timed out: 7\", the -O2 build \"wait timed out: 5\""
            ),
        "{}",
        check.detail
    );
}

#[test]
fn a_driver_that_skips_a_symbol_fails_symbols_called() {
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  int main(void) {\n\
                    for (int x = 0; x < 10; x++) printf(\"%d\\n\", unit_score(x, x));\n\
                    return 0;\n\
                  }\n";
    let (_tmp, v) = validate("dv-skip", driver);
    assert!(!v.green);
    assert_eq!(
        names(&v),
        ["driver-build", "driver-shape", "symbols-called"],
        "{}",
        describe(&v)
    );
    assert_eq!(v.checks[2].detail, "the driver never calls: unit_twice");
}

#[test]
fn a_driver_calling_fopen_fails_driver_shape() {
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  int main(void) {\n\
                    FILE* f = fopen(\"src/score/unit.c\", \"rb\");\n\
                    printf(\"%d %d %d\\n\", f != 0, unit_score(1, 2), unit_twice(3));\n\
                    return 0;\n\
                  }\n";
    let (_tmp, v) = validate("dv-fopen", driver);
    assert!(!v.green);
    assert_eq!(
        names(&v),
        ["driver-build", "driver-shape"],
        "{}",
        describe(&v)
    );
    assert!(
        v.checks[1].detail.contains("fopen"),
        "{}",
        v.checks[1].detail
    );
}

#[test]
fn a_weak_driver_fails_mutation_adequacy() {
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  int main(void) {\n\
                    printf(\"%d %d\\n\", unit_score(0, 0), unit_twice(3));\n\
                    return 0;\n\
                  }\n";
    let (_tmp, v) = validate("dv-weak", driver);
    eprintln!("{}", describe(&v));
    assert!(!v.green, "{}", describe(&v));
    assert_eq!(v.checks.len(), 7, "{}", describe(&v));
    let mutation = v.checks.last().expect("mutation check");
    assert_eq!(mutation.name, "mutation");
    assert!(!mutation.passed, "{}", mutation.detail);
    let stats = v.mutation.as_ref().expect("stats");
    assert!(!stats.survivors.is_empty());
    // Survivors are harness-generated positions, never source bytes.
    assert!(stats
        .survivors
        .iter()
        .all(|s| s.file == "src/score/unit.c" && s.line > 0));
    assert!(stats
        .survivors
        .iter()
        .any(|s| s.operator == "table-element" && s.function.is_empty()));
    // The refusal says what each missed bug was, from the real C: a
    // table entry of `weights` (30, 50, 70 or 110) with every bit flipped.
    assert!(
        ["30 made 225", "50 made 205", "70 made 185", "110 made 145"]
            .iter()
            .any(|c| mutation
                .detail
                .contains(&format!("at file scope: the table entry {c}"))),
        "{}",
        mutation.detail
    );
    assert!(
        mutation.detail.contains("; missed: line "),
        "{}",
        mutation.detail
    );
}

#[test]
fn a_driver_that_does_not_compile_is_a_failed_check_not_an_error() {
    let driver = "#include \"unit.h\"\n\
                  int main(void) {\n\
                    printf(\"%d\\n\", unit_score(1, 2));\n\
                    return 0;\n\
                  }\n";
    let (_tmp, v) = validate("dv-nobuild", driver);
    assert!(!v.green);
    assert_eq!(names(&v), ["driver-build"]);
    let detail = &v.checks[0].detail;
    assert!(detail.contains("does not compile"), "{detail}");
    assert!(detail.contains("printf"), "{detail}");
    assert!(!detail.contains("/Users/"), "{detail}");
}

#[test]
fn a_driver_outside_the_target_root_is_refused() {
    let tmp = TempDir::new("dv-outside");
    let (target, unit) = score_target(tmp.path());
    let outside = TempDir::new("dv-outside-driver");
    let path = outside.path().join("driver.c");
    write(&path, GOOD_DRIVER);
    let err = validate_driver(&target, &unit, &path).expect_err("outside the root");
    assert!(
        matches!(err, harness_core::Error::InvalidPlan(_)),
        "{err:?}"
    );
}

/// Regression (M4 driver round 1, TRACTOR 037_cast_to_char_ptr_int_*): a
/// `char` buffer copied with memcpy and read through an `unsigned char *`
/// cast yields mutants (`char`→`unsigned char`, cast deletion) that compile
/// to byte-identical objects. No driver can kill them; Trivial Compiler
/// Equivalence must discard them instead of failing the small-n rule.
#[test]
fn tce_equivalent_mutants_are_discarded() {
    let tmp = TempDir::new("dv-tce");
    let (target, unit) = score_target(tmp.path());
    write(
        &tmp.path().join("src/score/unit.c"),
        "#include \"unit.h\"\n#include <string.h>\n\
         int unit_score(int x, int y) {\n\
           char raw[sizeof(x)];\n\
           memcpy(raw, &x, sizeof(x));\n\
           const unsigned char *p = (const unsigned char *)raw;\n\
           return p[0] + y;\n\
         }\n\
         int unit_twice(int x) { return x * 2 + 1; }\n",
    );
    let path = tmp
        .path()
        .join("migration/units/u-score/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, GOOD_DRIVER);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = v.mutation.as_ref().expect("mutation ran");
    eprintln!("{}\n{m:?}", describe(&v));
    assert!(m.equivalent >= 1, "expected TCE-equivalent mutants: {m:?}");
    // Line 4 (`char raw[...]` -> `unsigned char`) is equivalent: discarded.
    // Line 6 (`const unsigned char *p` -> `signed`) is NOT (bytes >= 128
    // sign-extend) and this driver never feeds such bytes: TCE must keep it
    // as a genuine survivor — it discards only provable equivalence.
    assert!(
        m.survivors.iter().all(|s| s.line != 4),
        "the equivalent line-4 mutant must not be a survivor: {m:?}"
    );
    assert!(
        m.survivors
            .iter()
            .any(|s| s.line == 6 && s.operator == "signedness"),
        "the non-equivalent line-6 mutant must survive this driver: {m:?}"
    );
    assert!(v.green, "{}", describe(&v));
}

/// Regression (M4 correctness review): mutant timeouts count as kills, so a
/// weak driver that is merely SLOW used to pass the mutation gate (7/22 ->
/// 22/22 once each run exceeded the 10 s mutant limit). A driver run over
/// the 3 s bound now fails `determinism` before mutation runs.
#[test]
fn a_slow_driver_cannot_buy_mutation_kills_with_the_clock() {
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  static volatile unsigned long long spin;\n\
                  int main(void) {\n\
                    for (unsigned long long i = 0; i < 16000000000ULL; i++) spin += i;\n\
                    printf(\"%d %d\\n\", unit_score(0, 0), unit_twice(0));\n\
                    return 0;\n\
                  }\n";
    let (_tmp, v) = validate("dv-slow", driver);
    let det = v
        .checks
        .iter()
        .find(|c| c.name == "determinism")
        .expect("determinism ran");
    assert!(!det.passed, "{}", describe(&v));
    assert!(
        det.detail.contains("longer than the 3s limit"),
        "{}",
        det.detail
    );
    assert!(
        v.mutation.is_none(),
        "mutation must not run: {}",
        describe(&v)
    );
}

/// A test program that never ends: its `determinism` check says how far it
/// had got — the bytes of its output that had arrived and its last line —
/// so a repair need not guess where it went round for ever (the cJSON cold
/// run, 2026-12-14). It never flushes: its output arrives line by line all
/// the same (the harness's own file linked into every build of it).
#[test]
fn a_test_program_that_never_ends_says_how_far_it_got() {
    let tmp = TempDir::new("dv-forever");
    let (target, unit) = score_target_with(tmp.path(), "timeout_secs = 5\n");
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  static volatile unsigned long spin;\n\
                  int main(void) {\n\
                    printf(\"score %d\\n\", unit_score(1, 2));\n\
                    printf(\"twice %d\\n\", unit_twice(3));\n\
                    for (;;) spin++;\n\
                  }\n";
    let path = tmp
        .path()
        .join("migration/units/u-score/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, driver);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let det = v
        .checks
        .iter()
        .find(|c| c.name == "determinism")
        .expect("determinism ran");
    assert!(!det.passed, "{}", describe(&v));
    assert_eq!(
        det.detail,
        "run 1 failed: timed out after 5s; 17 bytes of its output had arrived by then, ending: \
         \"score 12\" / \"twice 7\" (its output arrives line by line, so it had printed no \
         complete line after that)",
    );
}

/// Two runs that printed something else and a third that does not end: the
/// difference is said, not the time-out, since no busy machine makes it.
#[test]
fn a_print_that_differs_is_said_before_a_run_that_does_not_end() {
    let v = two_prints("dv-differs-then-stops", "axbx");
    let det = v.checks.last().expect("a check");
    assert!(
        det.name == "determinism"
            && det
                .detail
                .starts_with("run 2 printed something else than run 1"),
        "{}",
        describe(&v)
    );
}

/// The same when the run that does not end is the one that printed
/// something else: what it had printed by then counts.
#[test]
fn a_wrong_line_before_the_time_limit_is_a_test_program_that_varies() {
    let v = two_prints("dv-other-line-then-stops", "axb");
    let det = v.checks.last().expect("a check");
    assert!(
        det.name == "determinism"
            && harness_core::verdict::says_test_varies(&det.detail)
            && !harness_core::verdict::says_only_cut_off(&det.detail)
            && det.detail.contains("what it had printed differs"),
        "{}",
        describe(&v)
    );
}

/// The check of a test program that prints two letters, each on a line, as
/// `told`; one told no more waits for ever.
fn two_prints(tag: &str, told: &str) -> DriverValidation {
    let tmp = TempDir::new(tag);
    let (target, unit) = score_target_with(tmp.path(), "timeout_secs = 20\n");
    let turns = common::Turns::new(tag);
    turns.say(told);
    let c = format!(
        "#include <fcntl.h>\n#include <unistd.h>\n{}",
        UNIT_C.replace(
            "int unit_twice(int x) { return x * 2 + 1; }",
            &format!(
                "int unit_twice(int x) {{\n  char got = 0;\n  int turn = open(\"{}\", O_RDONLY);\n  \
                 if (read(turn, &got, 1) != 1) return -1;\n  return x * 2 + got;\n}}",
                turns.dir().join("turns").display()
            )
        )
    );
    write(&tmp.path().join("src/score/unit.c"), &c);
    let path = tmp.path().join(CANDIDATE);
    write(
        &path,
        "#include <stdio.h>\n#include \"unit.h\"\nint main(void) {\n\
         printf(\"%d %d\\n\", unit_score(1, 2), unit_twice(3));\n  \
         printf(\"%d\\n\", unit_twice(4));\n  return 0;\n}\n",
    );
    validate_driver(&target, &unit, &path).expect("validation runs")
}

/// Where `gen-driver` puts a candidate (`CANDIDATE`) and where a promoted
/// test program lives (`IN_PLACE`), under the target root.
const CANDIDATE: &str = "migration/units/u-score/driver-attempts/d-000000000000/candidate/driver.c";
const IN_PLACE: &str = "migration/units/u-score/driver.c";

/// What [`candidate_then_in_place`] gives: the root, the target, the unit,
/// the candidate's record, what the check in place found and its times.
type InPlaceRun = (
    TempDir,
    TargetContext,
    Unit,
    DriverValidation,
    InPlace,
    harness_core::timings::RunTimes,
);

/// `driver` validated as a candidate (green, with what it pinned), then
/// `in_place` written where a promoted test program lives (after `between`
/// ran on the root) and held to that validation.
fn candidate_then_in_place(
    tag: &str,
    driver: &str,
    in_place: &str,
    between: &dyn Fn(&Path),
) -> InPlaceRun {
    let tmp = TempDir::new(tag);
    let (target, unit) = score_target(tmp.path());
    let candidate = tmp.path().join(CANDIDATE);
    write(&candidate, driver);
    let (earlier, _, pinned) =
        validate_driver_pinned(&target, &unit, &candidate).expect("validation runs");
    assert!(earlier.green, "{}", describe(&earlier));
    let pinned = pinned.expect("a green validation pins its run");
    between(tmp.path());
    let dest = tmp.path().join(IN_PLACE);
    write(&dest, in_place);
    let (found, times) = check_in_place_timed(&target, &unit, &dest, &earlier, &pinned)
        .expect("the check in place runs");
    (tmp, target, unit, earlier, found, times)
}

/// A header named as the unit's, planted beside the promoted test program:
/// its `#include "unit.h"` finds it first there (the compiler searches the
/// including file's own folder first), never beside the candidate.
fn plant_header(root: &Path) {
    write(
        &root.join("migration/units/u-score/unit.h"),
        "#define UNIT_IN_PLACE 1\nint unit_score(int x, int y);\nint unit_twice(int x);\n",
    );
}

/// The same bytes where they now live: the check in place builds and runs
/// them once (no trial change, no -O0 or sanitizer build), finds them the
/// same, and the record it keeps — the candidate's — is byte for byte the
/// record a full validation in place stores.
#[test]
fn the_same_test_program_in_place_keeps_the_record_a_full_check_would_store() {
    let (tmp, target, unit, earlier, found, times) =
        candidate_then_in_place("dv-in-place-same", GOOD_DRIVER, GOOD_DRIVER, &|_| {});
    assert_eq!(found, InPlace::Same);
    let ran: Vec<&str> = times.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        ran,
        [
            "set-up",
            "driver-build",
            "driver-shape",
            "symbols-called",
            "one run"
        ]
    );
    // Both ways, stored as gen-driver stores them, compared as files.
    let cheap = tmp.path().join("cheap.json");
    earlier.store(&cheap).unwrap();
    let full = validate_driver(&target, &unit, &tmp.path().join(IN_PLACE)).expect("it runs");
    assert!(full.green, "{}", describe(&full));
    let full_path = tmp.path().join("full.json");
    full.store(&full_path).unwrap();
    assert_eq!(
        std::fs::read_to_string(&cheap).unwrap(),
        std::fs::read_to_string(&full_path).unwrap()
    );
}

/// Other bytes where the test program now lives: a full check is needed.
#[test]
fn other_bytes_in_place_need_the_full_check() {
    let other = format!("{GOOD_DRIVER}\n");
    let (.., found, _) = candidate_then_in_place("dv-in-place-bytes", GOOD_DRIVER, &other, &|_| {});
    assert_eq!(found, InPlace::Differs(Difference::File));
}

/// The piece's C changed after the candidate's check (another digest of an
/// input the record carries): a full check is needed.
#[test]
fn another_input_needs_the_full_check() {
    let (.., found, _) =
        candidate_then_in_place("dv-in-place-input", GOOD_DRIVER, GOOD_DRIVER, &|root| {
            let c = root.join("src/score/unit.c");
            let text = std::fs::read_to_string(&c).unwrap();
            write(&c, &format!("{text}/* edited */\n"));
        });
    assert_eq!(found, InPlace::Differs(Difference::Inputs));
}

/// A test program within every rule whose output depends on where its file
/// is: the planted header says `UNIT_IN_PLACE` only beside the promoted
/// file. The check in place finds the header beside it before building
/// anything, so a full check is needed — and the full check indeed stores
/// another record.
#[test]
fn a_header_beside_it_that_changes_its_output_needs_the_full_check() {
    let driver = GOOD_DRIVER.replace(
        "int main(void) {\n",
        "int main(void) {\n#ifdef UNIT_IN_PLACE\n  printf(\"in place\\n\");\n#endif\n",
    );
    let (tmp, target, unit, earlier, found, times) =
        candidate_then_in_place("dv-in-place-output", &driver, &driver, &plant_header);
    assert_eq!(found, InPlace::Differs(Difference::Beside));
    assert!(
        !times.checks.iter().any(|c| c.name == "driver-build"),
        "nothing built: {times:?}"
    );
    let full = validate_driver(&target, &unit, &tmp.path().join(IN_PLACE)).expect("it runs");
    assert_ne!(full, earlier, "{}", describe(&full));
}

/// The same output from another object (beside the planted header the
/// promoted file calls the unit once more, printing nothing of it): the
/// header beside it is found first, and a full check is needed.
#[test]
fn a_header_beside_it_that_changes_its_object_needs_the_full_check() {
    let driver = GOOD_DRIVER.replace(
        "int main(void) {\n",
        "int main(void) {\n  int extra = 0;\n#ifdef UNIT_IN_PLACE\n  extra = unit_twice(1);\n\
         #endif\n  if (extra < 0) return 1;\n",
    );
    let (.., found, _) =
        candidate_then_in_place("dv-in-place-object", &driver, &driver, &plant_header);
    assert_eq!(found, InPlace::Differs(Difference::Beside));
}

/// The object and the -O2 program's output, read by hand: the strict
/// compile's object and what the -O2 program prints, in the unit's `dv/`.
fn object_and_o2_output(root: &Path) -> (Vec<u8>, Vec<u8>) {
    let dv = root.join("migration/build/u-score/dv");
    let object = std::fs::read(dv.join("driver.o")).expect("the object");
    let run = std::process::Command::new(dv.join("drv_o2"))
        .current_dir(root)
        .output()
        .expect("the -O2 program runs");
    assert!(run.status.success(), "{run:?}");
    (object, run.stdout)
}

/// A header beside the promoted file that changes ONLY the -O0 build (no
/// `__OPTIMIZE__` there): the object and the -O2 program are exactly the
/// candidate's, so one build and one run there could not see it, while the
/// full check's -O0 build prints something else. The check in place finds
/// the header beside it and asks for the full check, which is red.
#[test]
fn a_header_beside_it_that_changes_only_the_o0_build_needs_the_full_check() {
    let driver = GOOD_DRIVER
        .replace(
            "#include \"unit.h\"\n",
            "#include \"unit.h\"\n#ifndef UNIT_EXTRA\n#define UNIT_EXTRA 0\n#endif\n",
        )
        .replace("unit_twice(x));", "unit_twice(x) + UNIT_EXTRA);");
    assert!(driver.contains("+ UNIT_EXTRA"), "{driver}");
    let candidate: std::cell::RefCell<Option<(Vec<u8>, Vec<u8>)>> = Default::default();
    let (tmp, target, unit, _, found, _) =
        candidate_then_in_place("dv-in-place-o0", &driver, &driver, &|root| {
            *candidate.borrow_mut() = Some(object_and_o2_output(root));
            write(
                &root.join("migration/units/u-score/unit.h"),
                "#ifndef __OPTIMIZE__\n#define UNIT_EXTRA 1\n#endif\n\
                 int unit_score(int x, int y);\nint unit_twice(int x);\n",
            );
        });
    assert_eq!(found, InPlace::Differs(Difference::Beside));
    let full = validate_driver(&target, &unit, &tmp.path().join(IN_PLACE)).expect("it runs");
    assert!(!full.green, "{}", describe(&full));
    assert_eq!(
        names(&full),
        [
            "driver-build",
            "driver-shape",
            "symbols-called",
            "determinism",
            "opt-levels"
        ],
        "{}",
        describe(&full)
    );
    let (object, output) = object_and_o2_output(tmp.path());
    let (candidate_object, candidate_output) = candidate.borrow_mut().take().unwrap();
    assert!(object == candidate_object, "the object is the candidate's");
    assert_eq!(
        output, candidate_output,
        "the -O2 output is the candidate's"
    );
}

/// The two last comparisons, reached without a file beside the test
/// program (none is known that could make them differ then: they are a
/// second lock), by holding a promoted file to another candidate's pinned
/// run: one that prints a line more is told by its output; one that only
/// calls the unit once more, printing the same, by its object.
#[test]
fn the_output_and_the_object_are_compared_with_the_pinned_run() {
    let tmp = TempDir::new("dv-in-place-pins");
    let (target, unit) = score_target(tmp.path());
    let judged = |attempt: &str, driver: &str| {
        let path = tmp.path().join(format!(
            "migration/units/u-score/driver-attempts/{attempt}/candidate/driver.c"
        ));
        write(&path, driver);
        let (v, _, pinned) = validate_driver_pinned(&target, &unit, &path).expect("it runs");
        assert!(v.green, "{}", describe(&v));
        (v, pinned.expect("pinned"))
    };
    let (_, good) = judged("d-000000000000", GOOD_DRIVER);
    let dest = tmp.path().join(IN_PLACE);
    for (attempt, driver, difference) in [
        (
            "d-000000000001",
            GOOD_DRIVER.replace("return 0;", "printf(\"one more\\n\");\n  return 0;"),
            Difference::Output,
        ),
        (
            "d-000000000002",
            GOOD_DRIVER.replace("return 0;", "if (unit_twice(1) < 0) return 1;\n  return 0;"),
            Difference::Object,
        ),
    ] {
        assert_ne!(driver, GOOD_DRIVER);
        let (v, _) = judged(attempt, &driver);
        write(&dest, &driver);
        let (found, _) = check_in_place_timed(&target, &unit, &dest, &v, &good).expect("it runs");
        assert_eq!(found, InPlace::Differs(difference), "{driver}");
    }
}

/// A test program too weak for the gate: several trial changes survive it,
/// the same ones every run. (The synthetic unit's one read past an array,
/// `i <= 4`, reads the program's constant data beside the table, the same
/// bytes on every run — unlike zopfli's `BoundaryPMFinal`, whose catch
/// changes from run to run; and this program never reaches it: `x` is 0.)
const WEAK_DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  printf(\"%d %d\\n\", unit_score(0, 0), unit_twice(3));\n\
  return 0;\n\
}\n";

/// The trial changes' settings of a test: `jobs` at a time, the limit of
/// a run among others and of a run alone.
fn seam(jobs: usize, in_pool: Duration, alone: Duration) -> TrialSeam {
    TrialSeam {
        jobs,
        limit_in_pool: in_pool,
        limit_alone: alone,
    }
}

/// The trial changes' own time limit.
const TEN_SECONDS: Duration = Duration::from_secs(10);

/// `driver` validated as a candidate under `seam`: the record as
/// `gen-driver` stores it (its bytes), the record and its times.
fn stored_under(
    root: &Path,
    target: &TargetContext,
    unit: &Unit,
    driver: &str,
    seam: TrialSeam,
) -> (String, DriverValidation, harness_core::timings::RunTimes) {
    let path = root.join(CANDIDATE);
    write(&path, driver);
    let (v, times) = with_trial_seam(seam, || validate_driver_timed(target, unit, &path))
        .expect("validation runs");
    let stored = root.join("stored.json");
    v.store(&stored).unwrap();
    (std::fs::read_to_string(&stored).unwrap(), v, times)
}

/// The parts of the `mutation` step's time.
fn mutation_parts(times: &harness_core::timings::RunTimes) -> Vec<String> {
    times
        .checks
        .iter()
        .find(|c| c.name == "mutation")
        .expect("mutation timed")
        .parts
        .iter()
        .map(|p| p.name.clone())
        .collect()
}

/// The stored record does not depend on how many trial changes run at a
/// time: one after another and four at a time store the same bytes — for a
/// test program that passes and for one whose survivors are listed.
#[test]
fn the_record_is_the_same_bytes_with_one_worker_and_with_many() {
    let tmp = TempDir::new("dv-trial-jobs");
    let (target, unit) = score_target(tmp.path());
    for (driver, green) in [(GOOD_DRIVER, true), (WEAK_DRIVER, false)] {
        let (one, v, times) = stored_under(
            tmp.path(),
            &target,
            &unit,
            driver,
            seam(1, TEN_SECONDS, TEN_SECONDS),
        );
        assert_eq!(v.green, green, "{}", describe(&v));
        let stats = v.mutation.as_ref().expect("mutation ran");
        assert!(stats.compiled >= 20, "{stats:?}");
        assert_eq!(
            mutation_parts(&times),
            [
                "compile the original C once",
                "build the trial changes, 1 at a time",
                "run the trial changes, 1 at a time"
            ]
        );
        if !green {
            assert!(stats.survivors.len() >= 3, "{stats:?}");
        }
        let (many, v, times) = stored_under(
            tmp.path(),
            &target,
            &unit,
            driver,
            seam(4, TEN_SECONDS, TEN_SECONDS),
        );
        assert_eq!(one, many, "{}", describe(&v));
        assert_eq!(
            mutation_parts(&times),
            [
                "compile the original C once",
                "build the trial changes, 4 at a time",
                "run the trial changes, 4 at a time"
            ]
        );
    }
}

/// Among others, a trial change whose run passed the time limit is run
/// again alone, and only that run counts. Every run in the pool is given
/// no time at all here, so every one times out there: run alone with the
/// real limit, the survivors finish as the original did and are NOT
/// caught — the record is byte for byte the one-at-a-time record. Given no
/// time alone either, every one times out twice and is caught. One at a
/// time, a time-out is a catch and nothing is run again.
#[test]
fn a_time_out_among_others_counts_only_as_its_run_alone_says() {
    let tmp = TempDir::new("dv-trial-alone");
    let (target, unit) = score_target(tmp.path());
    let none = Duration::ZERO;
    let (one, _, _) = stored_under(
        tmp.path(),
        &target,
        &unit,
        WEAK_DRIVER,
        seam(1, TEN_SECONDS, TEN_SECONDS),
    );
    let (again, v, times) = stored_under(
        tmp.path(),
        &target,
        &unit,
        WEAK_DRIVER,
        seam(4, none, TEN_SECONDS),
    );
    assert_eq!(one, again, "{}", describe(&v));
    assert!(!v.mutation.as_ref().unwrap().survivors.is_empty());
    assert_eq!(
        mutation_parts(&times),
        [
            "compile the original C once",
            "build the trial changes, 4 at a time",
            "run the trial changes, 4 at a time",
            "the time-outs again, alone"
        ]
    );
    for (jobs, in_pool) in [(4, none), (1, TEN_SECONDS)] {
        let (_, v, times) = stored_under(
            tmp.path(),
            &target,
            &unit,
            WEAK_DRIVER,
            seam(jobs, in_pool, none),
        );
        let stats = v.mutation.as_ref().expect("mutation ran");
        assert!(stats.compiled >= 20, "{stats:?}");
        assert_eq!(stats.killed, stats.compiled, "{jobs}: {stats:?}");
        assert!(stats.survivors.is_empty(), "{jobs}: {stats:?}");
        assert_eq!(
            mutation_parts(&times).len(),
            if jobs > 1 { 4 } else { 3 },
            "{jobs}: {times:?}"
        );
    }
}

/// [`UNIT_C`] and a static function nothing calls: every bug planted in it
/// compiles to the very same code as the original and is thrown out (61
/// places), so the first 24 drawn hold far fewer than 24 that count.
fn unit_with_dead_code() -> String {
    let mut src = UNIT_C.to_string();
    src.push_str("static int unit_unused(int a, int b) {\n  int r = 0;\n");
    for _ in 0..6 {
        src.push_str("  r += (a + 1) * (b - 2) / 3;\n");
    }
    src.push_str("  return r;\n}\n");
    src
}

/// The zstd run of 2026-12-19: u-zstd_preSplit was judged on 6 planted
/// bugs of 181 places, 16 of its 24 thrown out. The draw goes on until 24
/// count (or the places or the budget run out), and what is tried does not
/// depend on how many are built at a time.
#[test]
fn more_bugs_are_drawn_until_enough_change_the_compiled_code() {
    let tmp = TempDir::new("dv-draw-on");
    let (target, unit) = score_target(tmp.path());
    write(&tmp.path().join("src/score/unit.c"), &unit_with_dead_code());
    let (one, v, _) = stored_under(
        tmp.path(),
        &target,
        &unit,
        GOOD_DRIVER,
        seam(1, TEN_SECONDS, TEN_SECONDS),
    );
    let m = v.mutation.as_ref().expect("mutation ran");
    eprintln!("{}\n{m:?}", describe(&v));
    assert_eq!(m.sites, 88, "{m:?}");
    assert_eq!(m.compiled, 24, "{m:?}");
    assert!(m.sampled > 24, "more than the first 24 were tried: {m:?}");
    assert_eq!(m.sampled, m.compiled + m.equivalent, "{m:?}");
    assert!(v.green, "{}", describe(&v));
    let detail = &v.checks.last().unwrap().detail;
    assert!(
        detail.contains(&format!(
            "88 places a bug could go, {} tried: {} compiled to the same code as the original \
             (thrown out), 24 counted",
            m.sampled, m.equivalent
        )),
        "{detail}"
    );
    // Five at a time builds rounds of another size: the same bytes.
    let (five, v, _) = stored_under(
        tmp.path(),
        &target,
        &unit,
        GOOD_DRIVER,
        seam(5, TEN_SECONDS, TEN_SECONDS),
    );
    assert_eq!(one, five, "{}", describe(&v));
}

/// The zstd run of 2026-12-19: fileio_asyncio.c names `__FILE__` in its
/// error macro, and a planted bug's copy sits in another folder, so no copy
/// ever compiled to the original's code and none was thrown out (0 of 24),
/// five of its survivors a pointer cast removed. The copy's `__FILE__` is
/// now the original's: a cast that changes nothing is thrown out. The same
/// where the file also has the name of a header, which the copy reads where
/// the project keeps it.
#[test]
fn a_file_that_names_its_own_path_still_has_bugs_thrown_out() {
    let tmp = TempDir::new("dv-file-macro");
    let (target, unit) = score_target(tmp.path());
    write(
        &tmp.path().join("src/score/where.h"),
        "static inline const char *where(void) { return __FILE__; }\n",
    );
    write(
        &tmp.path().join("src/score/unit.c"),
        "#include \"unit.h\"\n#include \"where.h\"\n#include <stdio.h>\n\
         static void oops(int line) { fprintf(stderr, \"%s%s:%d\\n\", where(), __FILE__, line); }\n\
         int unit_score(int x, int y) {\n\
           if (x < -1000) oops(__LINE__);\n\
           return (int)(x + y);\n\
         }\n\
         int unit_twice(int x) { return x * 2 + 1; }\n",
    );
    let path = tmp.path().join(CANDIDATE);
    write(&path, GOOD_DRIVER);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = v.mutation.as_ref().expect("mutation ran");
    eprintln!("{}\n{m:?}", describe(&v));
    assert!(m.equivalent >= 1, "the cast removed is thrown out: {m:?}");
    assert!(
        !m.survivors.iter().any(|s| s.operator == "cast-delete"),
        "{m:?}"
    );
}

/// zstd's pool.c (the run of 2026-12-19): the whole piece inside `#ifdef
/// … #else … #endif`, so no bug was planted and its test program was
/// accepted unmeasured. Bugs are planted in both branches now: those in
/// the branch this build compiles count (10 here), those in the one it
/// drops compile to the original's code, are drawn last and thrown out.
#[test]
fn bugs_are_planted_in_if_code_and_a_dropped_branch_is_thrown_out() {
    let tmp = TempDir::new("dv-if-code");
    let (target, unit) = score_target(tmp.path());
    write(
        &tmp.path().join("src/score/unit.c"),
        "#include \"unit.h\"\n\
         #ifdef UNIT_FAST\n\
         int unit_score(int x, int y) { return x - y; }\n\
         int unit_twice(int x) { return x << 1; }\n\
         #else\n\
         int unit_score(int x, int y) { return x * 3 + y; }\n\
         int unit_twice(int x) { return x * 2 + 1; }\n\
         #endif\n",
    );
    let path = tmp.path().join(CANDIDATE);
    write(&path, GOOD_DRIVER);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = v.mutation.as_ref().expect("mutation ran");
    eprintln!("{}\n{m:?}", describe(&v));
    assert_eq!(
        (m.sites, m.sampled, m.compiled, m.equivalent),
        (14, 14, 10, 4),
        "{m:?}"
    );
    assert!(v.green, "{}", describe(&v));
    assert!(m.survivors.iter().all(|s| s.line >= 6), "{m:?}");
    // The first ten built are the compiled branch's: the dropped branch's
    // four come last.
    let dv = tmp.path().join("migration/build/u-score/dv");
    for i in 0..14 {
        let copy = std::fs::read_to_string(dv.join(format!("mut-{i}/unit.c"))).unwrap();
        let changed_dropped =
            !copy.contains("return x - y; }") || !copy.contains("return x << 1; }");
        assert_eq!(changed_dropped, i >= 10, "mut-{i}:\n{copy}");
    }
}

/// A unit like zstd's fse_compress.c (the run of 2026-12-19): four
/// symbols, and `unit_wrap`, a wrapper like FSE_writeNCount, whose two
/// paths give the same answer (`fill`'s `safe` changes its code, never its
/// answer), so a bug in its test or its flag cannot be caught by any test,
/// and still changes the compiled code (`fill` is never inlined). With 16
/// planted bugs a draw, the main draw puts exactly two in it, both of that
/// kind, as zstd's (line 26: `<` made `<=`, the flag 0 made 1). `wrap_end`
/// ends it.
fn wrapper_unit(wrap_end: &str) -> String {
    format!(
        "#include \"unit.h\"\n\
         static const int weights[4] = {{30, 50, 70, 110}};\n\
         static __attribute__((noinline)) int fill(int x, int safe) {{\n\
           if (safe) {{ volatile int checked = x; (void)checked; }}\n\
           return x * 3 + 7;\n\
         }}\n\
         int unit_score(int x, int y) {{\n\
           int acc = 0;\n\
           for (int i = 0; i < 4; i++) {{\n\
             if (x > i && y != 0) acc += weights[i] * x;\n\
             else acc -= (y << 1) ^ i;\n\
           }}\n\
           return acc % 1000;\n\
         }}\n\
         int unit_twice(int x) {{ return x * 2 + 1; }}\n\
         int unit_big(int a, int b) {{\n\
           int r = 0;\n\
           r += (a + 1) * (b - 2) + 3;\n\
           r += (a - 4) * (b + 5) - 7;\n\
           r ^= (a << 2) | (b >> 1);\n\
           r += a > b ? a - b : b - a;\n\
           r -= (a & 6) + (b | 9) * 11;\n\
           return r;\n\
         }}\n\
         int unit_wrap(int x) {{\n\
           if (x < 100) return fill(x, 0);\n\
         {wrap_end}"
    )
}

/// The wrapper's last line with a place a test can catch: `^ 0`, drawn
/// third in it (`^` made `&`).
const WRAP_CATCHABLE: &str = "  return fill(x, 1) ^ 0;\n}\n";
/// The wrapper's last line with no place at all: every one of its six
/// places cannot be caught.
const WRAP_UNCATCHABLE: &str = "  return fill(x, 1);\n}\n";

/// Prints what every function gives, the wrapper on both sides of its
/// bound; `big` is the lines for `unit_big`.
fn wrapper_driver(big: &str) -> String {
    format!(
        "#include <stdio.h>\n#include \"unit.h\"\n\
         int main(void) {{\n\
           for (int x = 0; x <= 20; x++)\n\
             for (int y = 0; y <= 20; y++)\n\
               printf(\"%d %d %d\\n\", x, y, unit_score(x, y));\n\
           for (int x = -5; x <= 40; x++) printf(\"twice %d %d\\n\", x, unit_twice(x));\n\
           {big}\n\
           for (int x = 90; x <= 110; x++) printf(\"wrap %d %d\\n\", x, unit_wrap(x));\n\
           return 0;\n\
         }}\n"
    )
}

/// `unit_big` tested over a square.
const BIG_TESTED: &str = "for (int a = 0; a <= 20; a++)\n\
    for (int b = 0; b <= 20; b++) printf(\"big %d %d %d\\n\", a, b, unit_big(a, b));";
/// `unit_big` called and its answer never looked at.
const BIG_UNTESTED: &str = "printf(\"big called\\n\");\n  (void)unit_big(1, 2);";

/// The wrapper unit's target: [`score_target`]'s, 16 planted bugs a draw.
fn wrapper_target(root: &Path, wrap_end: &str) -> (TargetContext, Unit) {
    let (target, _) = score_target_with(root, "\n[driver]\nmax_mutants = 16\n");
    write(
        &root.join("src/score/unit.h"),
        "int unit_score(int x, int y);\nint unit_twice(int x);\n\
         int unit_big(int a, int b);\nint unit_wrap(int x);\n",
    );
    write(&root.join("src/score/unit.c"), &wrapper_unit(wrap_end));
    let unit: Unit = toml::from_str(
        "id = \"u-score\"\nstatus = \"pending\"\nfiles = [\"src/score/unit.c\"]\n\
         symbols = [\"unit_score\", \"unit_twice\", \"unit_big\", \"unit_wrap\"]\n",
    )
    .expect("unit parses");
    (target, unit)
}

/// The record of `driver` on the wrapper unit with one trial change at a
/// time, and the same bytes with four at a time.
fn wrapper_record(
    tag: &str,
    wrap_end: &str,
    driver: &str,
) -> (DriverValidation, harness_core::timings::RunTimes) {
    let tmp = TempDir::new(tag);
    let (target, unit) = wrapper_target(tmp.path(), wrap_end);
    let (one, v, times) = stored_under(
        tmp.path(),
        &target,
        &unit,
        driver,
        seam(1, TEN_SECONDS, TEN_SECONDS),
    );
    eprintln!("{}\n{:?}", describe(&v), v.mutation);
    let (four, v4, _) = stored_under(
        tmp.path(),
        &target,
        &unit,
        driver,
        seam(4, TEN_SECONDS, TEN_SECONDS),
    );
    assert_eq!(one, four, "{}", describe(&v4));
    (v, times)
}

/// The zstd run of 2026-12-19: u-fse_compress was refused for ever because
/// the only two planted bugs drawn in FSE_writeNCount cannot be caught.
/// The wrapper here is the same: the main draw's two bugs in it are missed,
/// so the draw goes on in its own places, and the third, `^` made `&`, is
/// caught: the test program passes. The main draw's counts are as they
/// were; the one more try is recorded apart and said in one clause. The
/// same with one and four at a time.
#[test]
fn a_wrapper_whose_drawn_bugs_cannot_be_caught_is_covered_by_drawing_on() {
    let (v, times) = wrapper_record(
        "dv-wrap-drawn-on",
        WRAP_CATCHABLE,
        &wrapper_driver(BIG_TESTED),
    );
    assert!(v.green, "{}", describe(&v));
    let m = v.mutation.as_ref().expect("mutation ran");
    assert_eq!((m.sites, m.compiled), (83, 16), "{m:?}");
    let missed_in_wrap: Vec<(u32, &str)> = m
        .survivors
        .iter()
        .filter(|s| s.function == "unit_wrap")
        .map(|s| (s.line, s.operator.as_str()))
        .collect();
    assert_eq!(
        missed_in_wrap,
        [(26, "literal"), (26, "relational")],
        "{m:?}"
    );
    assert_eq!(
        m.drawn_on,
        [FunctionDrawn {
            function: "unit_wrap".into(),
            places: 8,
            tried: 1,
            equivalent: 0,
            compiled: 1,
            killed: 1,
            ..FunctionDrawn::default()
        }]
    );
    let detail = &v.checks.last().unwrap().detail;
    assert!(
        detail.ends_with("; caught one in unit_wrap after trying 1 more of its places"),
        "{detail}"
    );
    assert!(
        detail.starts_with(&format!("caught {} of 16 planted bugs", m.killed)),
        "{detail}"
    );
    assert_eq!(
        mutation_parts(&times),
        [
            "compile the original C once",
            "build the trial changes, 1 at a time",
            "run the trial changes, 1 at a time",
            "draw on where no bug was caught, 1 at a time"
        ]
    );
}

/// The same wrapper with no place a test can catch: every one of its six
/// places is tried and it is still refused, the line saying so, its missed
/// bugs named first.
#[test]
fn a_wrapper_whose_every_place_cannot_be_caught_is_still_refused() {
    let (v, _) = wrapper_record(
        "dv-wrap-all-tried",
        WRAP_UNCATCHABLE,
        &wrapper_driver(BIG_TESTED),
    );
    assert!(!v.green, "{}", describe(&v));
    let m = v.mutation.as_ref().expect("mutation ran");
    assert_eq!(
        m.drawn_on,
        [FunctionDrawn {
            function: "unit_wrap".into(),
            places: 6,
            tried: 4,
            equivalent: 0,
            compiled: 4,
            killed: 0,
            missed: m.drawn_on[0].missed.clone(),
            ruled_out: Vec::new(),
        }]
    );
    assert_eq!(m.drawn_on[0].missed.len(), 4, "each kept: {m:?}");
    assert!(m.changes_kept());
    assert_eq!(m.all_missed().len(), m.survivors.len() + 4);
    let check = v.checks.last().unwrap();
    assert_eq!(check.name, "mutation");
    assert!(
        check.detail.contains(
            "; no planted bug was caught in: unit_wrap (all 6 of its places tried: 6 missed); \
             missed: line 26 in unit_wrap: "
        ),
        "{}",
        check.detail
    );
    assert_eq!(
        check.detail.matches(" in unit_wrap: ").count(),
        6,
        "{}",
        check.detail
    );
}

/// A function whose answer the test program never looks at: drawing on
/// stops at the budget, and it is refused, the line saying how far the
/// draw looked; the wrapper is covered as before.
#[test]
fn a_function_never_tested_is_still_refused_after_the_budget() {
    let (v, _) = wrapper_record(
        "dv-wrap-untested",
        WRAP_CATCHABLE,
        &wrapper_driver(BIG_UNTESTED),
    );
    assert!(!v.green, "{}", describe(&v));
    let m = v.mutation.as_ref().expect("mutation ran");
    let big = m
        .drawn_on
        .iter()
        .find(|d| d.function == "unit_big")
        .expect("drawn on in unit_big");
    assert_eq!(
        (big.places, big.tried, big.killed),
        (41, harness_core::driver::FUNCTION_DRAW_BUDGET as u32, 0),
        "{m:?}"
    );
    let detail = &v.checks.last().unwrap().detail;
    assert!(
        detail.contains("; caught one in unit_wrap after trying 1 more of its places"),
        "{detail}"
    );
    assert!(
        detail.contains("; no planted bug was caught in: unit_big (")
            && detail.contains(" of its 41 places tried: "),
        "{detail}"
    );
    // The function's own missed bugs are named first.
    let first_missed = detail
        .split("; missed: ")
        .nth(1)
        .and_then(|rest| rest.split("; ").next())
        .unwrap_or_default();
    assert!(first_missed.contains(" in unit_big: "), "{detail}");
}

/// Keep the person's decision on `bug` for the unit `u-score`.
fn decide(root: &Path, bug: &Survivor, source: &str, action: Action) {
    let ruling = Ruling {
        key: bug.key.clone(),
        file: bug.file.clone(),
        line: bug.line,
        function: bug.function.clone(),
        operator: bug.operator.clone(),
        was: bug.was.clone(),
        replacement: bug.replacement.clone(),
        source: source.to_string(),
        action,
        reason: Some("both paths give the same answer".to_string()),
        on: "2026-12-21".to_string(),
    };
    ruled_out::append(&Ledger::new(root), "u-score", &ruling).expect("kept");
}

fn mutation(v: &DriverValidation) -> &MutationStats {
    v.mutation.as_ref().expect("mutation ran")
}

/// The wrapper no test can catch a bug in, refused for ever
/// ([`a_wrapper_whose_every_place_cannot_be_caught_is_still_refused`]): the
/// person rules out its missed bugs one after the other. Each is still
/// tried, no longer counted, and the draw goes on in its fixed order until
/// as many count as before; once none of the wrapper's own is left to
/// count, the test program passes, and the line says how many were ruled
/// out. The record is the same with one and with four at a time.
#[test]
fn bugs_ruled_out_are_not_counted_and_the_draw_goes_on() {
    let tmp = TempDir::new("dv-ruled-out");
    let (target, unit) = wrapper_target(tmp.path(), WRAP_UNCATCHABLE);
    let driver = wrapper_driver(BIG_TESTED);
    let measure = |jobs: usize| {
        let (text, v, _) = stored_under(
            tmp.path(),
            &target,
            &unit,
            &driver,
            seam(jobs, TEN_SECONDS, TEN_SECONDS),
        );
        (text, v)
    };
    let (_, before) = measure(4);
    assert!(!before.green, "{}", describe(&before));
    let source = before.inputs.unit_source.clone();
    let tried_before = mutation(&before).sampled;

    // One of the main draw's two: tried, not counted, one more drawn.
    let first = mutation(&before)
        .survivors
        .iter()
        .find(|s| s.function == "unit_wrap")
        .expect("a missed bug in unit_wrap")
        .clone();
    decide(tmp.path(), &first, &source, Action::RuleOut);
    let (one, v) = measure(1);
    let (four, _) = measure(4);
    assert_eq!(one, four, "the record does not depend on how many run");
    let m = mutation(&v);
    eprintln!("{}\n{m:?}", describe(&v));
    assert_eq!(m.compiled, mutation(&before).compiled, "as many count");
    assert!(m.sampled > tried_before, "{m:?}");
    assert_eq!(m.ruled_out.len(), 1);
    assert_eq!(m.ruled_out[0].bug, first);
    assert_eq!(m.ruled_out[0].reason, "both paths give the same answer");
    assert!(!m.survivors.contains(&first));
    let detail = &v.checks.last().unwrap().detail;
    assert!(
        detail.contains(
            " planted bugs; 1 more was ruled out by you as changing nothing a test can see — "
        ),
        "{detail}"
    );

    // Every one of the wrapper's, as each measure names it.
    let mut v = v;
    for _ in 0..6 {
        let own: Vec<Survivor> = mutation(&v)
            .all_missed()
            .into_iter()
            .filter(|s| s.function == "unit_wrap")
            .cloned()
            .collect();
        if own.is_empty() {
            break;
        }
        for bug in &own {
            decide(tmp.path(), bug, &source, Action::RuleOut);
        }
        v = measure(4).1;
    }
    let m = mutation(&v);
    eprintln!("{}\n{m:?}", describe(&v));
    assert!(v.green, "{}", describe(&v));
    assert!(m.all_ruled_out().len() >= 2, "{m:?}");
    assert!(m
        .all_ruled_out()
        .iter()
        .all(|r| r.bug.function == "unit_wrap"));

    // Taken back: refused as at first, byte for byte.
    for bug in ruled_out::load(&Ledger::new(tmp.path()), "u-score").unwrap() {
        decide(tmp.path(), &bug.bug(), &source, Action::TakeBack);
    }
    assert_eq!(measure(4).0, measure(1).0);
    assert_eq!(measure(4).1, before);
}

/// A bug ruled out that a better test program catches counts as caught, as
/// with no decision, and the line says the decision was not needed; one
/// ruled out on other C counts for nothing; a decision that cannot be read
/// stops the measure and is never left out in silence.
#[test]
fn a_ruled_out_bug_that_is_caught_counts_and_one_of_other_c_lapses() {
    let tmp = TempDir::new("dv-ruled-out-caught");
    let (target, unit) = score_target(tmp.path());
    let measure = |driver: &str| {
        let path = tmp.path().join(CANDIDATE);
        write(&path, driver);
        validate_driver(&target, &unit, &path)
    };
    let weak = measure(WEAK_DRIVER).unwrap();
    let good = measure(GOOD_DRIVER).unwrap();
    let source = weak.inputs.unit_source.clone();
    let bug = mutation(&weak)
        .survivors
        .iter()
        .find(|s| !mutation(&good).survivors.contains(s))
        .expect("one the good test program catches")
        .clone();

    // On other C: nothing changes.
    let other = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
    decide(tmp.path(), &bug, other, Action::RuleOut);
    assert_eq!(measure(WEAK_DRIVER).unwrap(), weak);

    decide(tmp.path(), &bug, &source, Action::RuleOut);
    let v = measure(GOOD_DRIVER).unwrap();
    let (m, was) = (mutation(&v), mutation(&good));
    assert!(v.green, "{}", describe(&v));
    assert_eq!(
        (m.sampled, m.compiled, m.killed),
        (was.sampled, was.compiled, was.killed)
    );
    assert_eq!(m.survivors, was.survivors);
    assert!(m.ruled_out.is_empty());
    assert_eq!(m.ruled_out_but_caught[0].bug, bug);
    let detail = &v.checks.last().unwrap().detail;
    assert!(
        detail.ends_with(&format!(
            "; you ruled out {}, but this test program catches it",
            bug.place_words(false)
        )),
        "{detail}"
    );
    assert_eq!(
        mutation(&measure(WEAK_DRIVER).unwrap()).ruled_out[0].bug,
        bug
    );

    let path = Ledger::new(tmp.path()).ruled_out_path("u-score");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("{\"key\":\"half a line\n");
    std::fs::write(&path, text).unwrap();
    let e = measure(GOOD_DRIVER).unwrap_err().to_string();
    assert!(e.contains("ruled-out.jsonl") && e.contains("line 3"), "{e}");
}

/// The score unit with `source` as its C, and its good test program where
/// a candidate is.
fn score_with(tag: &str, source: &str) -> (TempDir, TargetContext, Unit, PathBuf) {
    let tmp = TempDir::new(tag);
    let (target, unit) = score_target(tmp.path());
    write(&tmp.path().join("src/score/unit.c"), source);
    let path = tmp.path().join(CANDIDATE);
    write(&path, GOOD_DRIVER);
    (tmp, target, unit, path)
}

/// zstd's cover.c (the run of 2026-12-21): a function's head once in each
/// branch of an `#if`. No bug was planted in such a file and its test
/// program passed unmeasured; now it is measured, every function of it.
#[test]
fn a_file_with_a_head_in_each_branch_of_an_if_is_measured() {
    let source = "#include \"unit.h\"\n\
                  #if defined(WIDE)\nint unit_score(int x, int y) {\n\
                  #else /* the common one */\nint unit_score(int x, int y) {\n#endif\n  \
                  return x * 3 - y;\n}\nint unit_twice(int x) { return x * 2 + 1; }\n";
    let (_tmp, target, unit, path) = score_with("dv-split-head", source);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = mutation(&v);
    assert!(v.green, "{}", describe(&v));
    assert_eq!((m.sites, m.nothing_to_plant), (10, false), "{m:?}");
    assert!(m.killed >= 6, "{m:?}");
}

/// Functions that hold nothing to change: truly not measured, a pass, and
/// the record says that it was asked twice.
#[test]
fn c_with_nothing_to_plant_in_still_passes_and_says_so() {
    let source = "#include \"unit.h\"\nint unit_score(int x, int y) { return x; }\n\
                  int unit_twice(int x) { return x; }\n#ifdef NEVER\n\
                  int unit_other(int x) {\n  int o;\n  o =\n#ifndef WIDE\n  x |\n#endif\n  x;\n  \
                  return o;\n}\n#endif\n";
    let (_tmp, target, unit, path) = score_with("dv-nothing", source);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = mutation(&v);
    assert!(v.green, "{}", describe(&v));
    assert_eq!((m.sites, m.nothing_to_plant), (0, true), "{m:?}");
    assert!(m.headers_read, "{m:?}");
    assert_eq!(
        v.checks.last().unwrap().detail,
        "not measured: its C has no place a bug could be planted"
    );
}

/// zstd's xxhash.c (the run of 2026-12-21): the C file only includes the
/// header its code is in. The bugs are planted there: in the functions this
/// piece compiles for the whole program and the ones they reach, and in a
/// header nothing else includes; never in a helper no code reaches, nor in
/// a header other files share. The header on disk is never touched.
#[test]
fn code_in_a_header_of_the_pieces_own_is_measured_in_a_copy() {
    let shared = "static inline int unit_one(int x) { return x + 1; }\n";
    let local = "static inline int unit_three(int x) { return x * 3; }\n";
    let own = "static int lifted(int x) { return unit_three(x) - 2; }\n\
               int unit_score(int x, int y)\n{\n    if (x > 7)\n        return lifted(x) - y;\n    \
               return x * 3 - y;\n}\n\
               int unit_twice(int x) { return unit_one(x * 2); }\n";
    let declared = "int unit_score(int x, int y);\nint unit_twice(int x);\n";
    let unused = "static int nobody(int x) { return x * 9 + 4; }\n";

    // The same code in the C file: what there is to find.
    let includes = "#include \"unit.h\"\n#include \"shared.h\"\n";
    let source = format!("{includes}{local}{own}");
    let (tmp, target, unit, path) = score_with("dv-own-c", &source);
    write(&tmp.path().join("src/score/shared.h"), shared);
    let in_c = validate_driver(&target, &unit, &path).expect("validation runs");
    assert!(in_c.green, "{}", describe(&in_c));

    let source = "#define UNIT_OWN\n#include \"unit.h\"\n";
    let (tmp, target, unit, path) = score_with("dv-own-header", source);
    let header = format!(
        "{declared}#ifdef UNIT_OWN\n#include \"shared.h\"\n#include \"local.h\"\n\
         {own}{unused}#endif\n"
    );
    let at = |name: &str| tmp.path().join("src/score").join(name);
    write(&at("unit.h"), &header);
    write(&at("shared.h"), shared);
    write(&at("local.h"), local);
    write(
        &at("other.c"),
        "#include \"unit.h\"\n#include \"shared.h\"\n",
    );
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: format!("src/score/{path}"),
        hash: String::new(),
        includes: includes.iter().map(|i| format!("src/score/{i}")).collect(),
    };
    let store = |other: &[&str]| {
        Facts {
            frontend: "test-inline".to_string(),
            files: vec![
                file("unit.c", &["unit.h", "shared.h", "local.h"]),
                file("other.c", other),
                file("unit.h", &[]),
                file("shared.h", &[]),
                file("local.h", &[]),
            ],
            ..Facts::default()
        }
        .store(&tmp.path().join("migration/facts.jsonl"))
        .expect("facts stored");
    };
    store(&["unit.h", "shared.h"]);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    eprintln!("{}\n{:?}", describe(&v), v.mutation);
    assert!(v.green, "{}", describe(&v));
    let (m, c) = (mutation(&v), mutation(&in_c));
    assert_eq!(m.sites, c.sites, "the places are those of the same code");
    assert_eq!(
        (m.sampled, m.compiled, m.equivalent),
        (c.sampled, c.compiled, c.equivalent)
    );
    assert!(m.killed > 0 && m.headers_read, "{m:?}");
    // No file of the project is touched, whichever header the bug went in.
    for (name, text) in [
        ("unit.h", header.as_str()),
        ("shared.h", shared),
        ("local.h", local),
        ("unit.c", source),
        ("other.c", "#include \"unit.h\"\n#include \"shared.h\"\n"),
    ] {
        let now = std::fs::read_to_string(at(name)).unwrap();
        assert_eq!(now, text, "{name}");
    }
    assert!(m.headers_left_out.is_empty(), "{m:?}");

    // Another file includes the helper's header too: shared, so left out.
    store(&["unit.h", "shared.h", "local.h"]);
    let fewer = validate_driver(&target, &unit, &path).expect("validation runs");
    assert!(mutation(&fewer).sites < m.sites, "{:?}", fewer.mutation);

    // A missed one is told with the header's name.
    write(&path, WEAK_DRIVER);
    let weak = validate_driver(&target, &unit, &path).expect("validation runs");
    let detail = &weak.checks.last().unwrap().detail;
    assert!(
        !weak.green && detail.contains("src/score/unit.h line "),
        "{detail}"
    );
}

/// The two functions as a header holds them, with ten places for a bug.
const OWN_CODE: &str = "int unit_score(int x, int y) { return x * 3 - y; }\n\
                        int unit_twice(int x) { return x * 2 + 1; }\n";

/// A piece whose `.c` file is `source`, with `files` beside it under
/// `src/score`: what the measure says, and what the check before a model is
/// asked says.
fn measured_with(
    tag: &str,
    source: &str,
    files: &[(&str, String)],
) -> (TempDir, Result<DriverValidation, String>, Option<String>) {
    let (tmp, target, unit, path) = score_with(tag, source);
    for (name, text) in files {
        write(&tmp.path().join("src/score").join(name), text);
    }
    let link = harness_oracle::test_link(&target, &unit).expect("it links");
    let v = validate_driver(&target, &unit, &path).map_err(|e| e.to_string());
    (tmp, v, link.refusal("u-score"))
}

/// A header reached through a link, or by a path that climbs out of a
/// folder: the copy has it where it was asked for, so it is measured.
#[test]
fn a_header_reached_through_a_link_is_measured() {
    let tmp = TempDir::new("dv-link");
    let (target, unit) = score_target(tmp.path());
    let path = tmp.path().join(CANDIDATE);
    write(&path, GOOD_DRIVER);
    let src = tmp.path().join("src/score");
    write(
        &src.join("unit.c"),
        "#define UNIT_OWN\n#include \"unit.h\"\n#include \"by/../deep/linked.h\"\n",
    );
    write(&src.join("by/note.txt"), "here so that by/.. is a folder\n");
    write(&src.join("real/code.h"), OWN_CODE);
    std::fs::create_dir_all(src.join("deep")).unwrap();
    std::os::unix::fs::symlink("../real/code.h", src.join("deep/linked.h")).unwrap();
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = mutation(&v);
    assert!(v.green && m.headers_left_out.is_empty(), "{}", describe(&v));
    assert_eq!(m.sites, 10, "{m:?}");
}

/// A header whose copy does not build, or is not the one that is read: its
/// code gets no bug, the line and the record say so and why, and the rest
/// of the piece is measured. The check before a model is asked says that
/// the piece can be tested.
#[test]
fn a_header_no_copy_can_be_made_of_is_left_out_and_said() {
    let twice = "int unit_twice(int x) { return x * 2 + 1; }\n";
    let score = "int unit_score(int x, int y) { return x * 3 - y; }\n";
    let in_c = format!("#include \"unit.h\"\n{score}#include \"deep/code.h\"\n");
    // Its own copy misses a file it only asks about.
    let asks = format!("#if !__has_include(\"notes.txt\")\n#error no notes\n#endif\n{twice}");
    let (_tmp, v, refused) = measured_with(
        "dv-copy-fails",
        &in_c,
        &[("deep/code.h", asks), ("deep/notes.txt", String::new())],
    );
    let v = v.expect("validation runs");
    let (m, detail) = (mutation(&v), &v.checks.last().unwrap().detail);
    assert_eq!(refused, None);
    assert!(v.green, "{}", describe(&v));
    assert_eq!(m.headers_left_out.len(), 1, "{m:?}");
    assert_eq!(m.headers_left_out[0].file, "src/score/deep/code.h");
    assert!(m.sites > 0 && m.killed > 0, "{m:?}");
    assert!(
        detail.contains(
            "; no bug was planted in its code in src/score/deep/code.h (a copy of \
             src/score/unit.c with the files it includes does not compile (no notes)), so nothing \
             is known of how well that code is tested"
        ),
        "{detail}"
    );

    // An `#error` in the copy does not stop the compile: the C file names
    // the header by its whole path, so the one in place is read.
    let (tmp, target, unit, path) = score_with("dv-copy-unread", "");
    let src = tmp.path().canonicalize().unwrap().join("src/score");
    write(&src.join("code.h"), twice);
    write(
        &src.join("unit.c"),
        &format!(
            "#include \"unit.h\"\n{score}#include \"{}\"\n",
            src.join("code.h").display()
        ),
    );
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = mutation(&v);
    assert!(v.green && m.sites > 0, "{}", describe(&v));
    assert!(
        m.headers_left_out[0]
            .why
            .ends_with("still reads the header itself, not the one beside it"),
        "{m:?}"
    );
    assert_eq!(std::fs::read_to_string(src.join("code.h")).unwrap(), twice);
    let link = harness_oracle::test_link(&target, &unit).expect("it links");
    assert_eq!(link.refusal("u-score"), None);
}

/// All of a piece's code in a header no copy can be made of: nothing at all
/// can be measured, and that is said before a model is asked, in the words
/// the check itself would stop with; a test program in use is recorded so.
#[test]
fn a_piece_with_nothing_left_to_measure_is_refused_before_a_model_is_asked() {
    let asks = format!("#if !__has_include(\"notes.txt\")\n#error no notes\n#endif\n{OWN_CODE}");
    let (tmp, v, refused) = measured_with(
        "dv-copy-all",
        "#include \"deep/code.h\"\n",
        &[("deep/code.h", asks), ("deep/notes.txt", String::new())],
    );
    let words = "the strength of its test program could not be measured: the only code of the \
                 piece a bug can be planted in is in src/score/deep/code.h (a copy of \
                 src/score/unit.c with the files it includes does not compile (no notes)), where \
                 the harness could not plant one; this is a fault of the harness, not of the \
                 test program, and the piece can stay C until it is mended";
    assert_eq!(v.expect_err("not a verdict"), words);
    assert_eq!(
        refused,
        Some(format!("`u-score` cannot be tested yet: {words}"))
    );

    // A test program in use is measured again all the same: its other checks
    // are made, and the record says that its strength is not known, and why,
    // so nobody is asked for one measure after another.
    let (target, unit) = score_target(tmp.path());
    write(
        &tmp.path().join("src/score/unit.c"),
        "#include \"deep/code.h\"\n",
    );
    let path = tmp.path().join(CANDIDATE);
    let (again, _, _) = harness_oracle::measure_again(&target, &unit, &path).expect("a record");
    let said = words.replace(", and the piece can stay C until it is mended", "");
    let (m, last) = (mutation(&again), again.checks.last().unwrap());
    assert!(
        again.green && last.name == "mutation",
        "{}",
        describe(&again)
    );
    assert_eq!(last.detail, said);
    assert_eq!(m.could_not_be_measured.as_deref(), Some(said.as_str()));
    assert!(
        m.sites == 0 && !m.nothing_to_plant && m.headers_read,
        "{m:?}"
    );
    // One that does not print the same on every run fails as ever.
    write(&path, "#include <stdio.h>\nint main(void) { return 1; }\n");
    let (bad, _, _) = harness_oracle::measure_again(&target, &unit, &path).expect("a record");
    assert!(!bad.green && bad.mutation.is_none(), "{}", describe(&bad));
}

/// A header the place-finder cannot read (an operator split from its other
/// side by an `#endif`) is left out alone, with that reason: the C file and
/// the other header are measured. With no other code, nothing can be.
#[test]
fn a_header_the_harness_cannot_read_is_left_out_and_the_rest_is_measured() {
    let split = "int unit_score(int x, int y) {\n  int o;\n  o =\n#ifndef WIDE\n  y |\n#endif\n  \
                 x;\n  return o;\n}\n";
    let twice = "int unit_twice(int x) { return more(x) * 2 + 1; }\n";
    let more = "static int more(int x) { return x + 5; }\n";
    let why = "the harness could not read it: it found a place to plant a bug on 0 of the 1 line \
               of its code that hold one (line 5 has one it missed)";
    let (_tmp, v, refused) = measured_with(
        "dv-header-unread",
        &format!("#include \"split.h\"\n#include \"more.h\"\n{twice}"),
        &[("split.h", split.into()), ("more.h", more.into())],
    );
    let v = v.expect("validation runs");
    let m = mutation(&v);
    assert_eq!(refused, None);
    assert!(m.sites > 0 && m.killed > 0, "{m:?}");
    assert_eq!(m.headers_left_out.len(), 1, "{m:?}");
    assert_eq!(m.headers_left_out[0].file, "src/score/split.h");
    assert_eq!(m.headers_left_out[0].why, why);
    let detail = &v.checks.last().unwrap().detail;
    assert!(
        detail.contains(&format!(
            "; no bug was planted in its code in src/score/split.h ({why}), so nothing is known"
        )),
        "{detail}"
    );
    // Its missed places are in the other two only.
    assert!(
        (m.all_missed().iter()).all(|s| s.file != "src/score/split.h"),
        "{m:?}"
    );

    let plain = "int unit_twice(int x) { return x; }\n";
    let (_tmp, v, refused) = measured_with(
        "dv-header-unread-all",
        &format!("#include \"split.h\"\n{plain}"),
        &[("split.h", split.into())],
    );
    let e = v.expect_err("not a verdict");
    assert!(
        e.starts_with("the strength of its test program could not be measured: the only code")
            && e.contains(&format!("is in src/score/split.h ({why}), where")),
        "{e}"
    );
    assert_eq!(
        refused,
        Some(format!("`u-score` cannot be tested yet: {e}"))
    );
}

/// The same in a project given as a list of files, with a folder flag and a
/// file read in before the C (`-include`): the header's code is measured in
/// a copy there too, and no file of the project changes.
#[test]
fn a_header_is_measured_in_a_project_given_as_a_list_of_files() {
    let tmp = TempDir::new("dv-own-list");
    let root = tmp.path();
    let ledger = "migration/tools/t-score";
    write(
        &root.join(ledger).join("harness.toml"),
        "schema_version = 2\n\n[target]\nname = \"score\"\n\
         files = [{ path = \"lib/unit.c\", include_dirs = [\"inc\"] }]\n\
         configuration = { name = \"make\", from = \"stated\", flags = [\"-DTWO=2\", \"-Imore\", \
         \"-includemore/first.h\"] }\n\n[oracle]\nallowlist = [\"cc\", \"nm\"]\n",
    );
    let files = [
        ("lib/unit.c", "#include \"code.h\"\n"),
        (
            "inc/code.h",
            "#include \"unit.h\"\n#include \"more.h\"\n\
             int unit_score(int x, int y) { return more(x) * FIRST - y; }\n\
             int unit_twice(int x) { return x * TWO + 1; }\n",
        ),
        (
            "inc/unit.h",
            "int unit_score(int x, int y);\nint unit_twice(int x);\n",
        ),
        (
            "more/more.h",
            "static inline int more(int x) { return x + 5; }\n",
        ),
        ("more/first.h", "#define FIRST 3\n"),
    ];
    for (name, text) in files {
        write(&root.join(name), text);
    }
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.into(),
        hash: String::new(),
        includes: includes.iter().map(|s| (*s).to_string()).collect(),
    };
    Facts {
        frontend: "test-inline".into(),
        files: vec![
            file("lib/unit.c", &["inc/code.h"]),
            file("inc/code.h", &["inc/unit.h", "more/more.h"]),
            file("inc/unit.h", &[]),
            file("more/more.h", &[]),
        ],
        ..Facts::default()
    }
    .store(&root.join(ledger).join("facts.jsonl"))
    .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-score\"\nstatus = \"pending\"\nfiles = [\"lib/unit.c\"]\n\
         symbols = [\"unit_score\", \"unit_twice\"]\n",
    )
    .expect("unit parses");
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::open(root, Some("t-score")).expect("tool loads");
    let path = root
        .join(ledger)
        .join("units/u-score/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, GOOD_DRIVER);
    let link = harness_oracle::test_link(&target, &unit).expect("it links");
    assert_eq!(link.refusal("u-score"), None);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let m = mutation(&v);
    assert!(v.green && m.headers_left_out.is_empty(), "{}", describe(&v));
    // In code.h and, through it, in more.h.
    assert!(m.sites >= 8 && m.killed >= 6, "{m:?}");
    for (name, text) in files {
        let now = std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(now, text, "{name}");
    }
}

/// Code this build compiles, with a place for a bug the finder does not
/// see (an operator split from its other side by an `#endif`): an error
/// that names the file and says whose fault it is, never a pass. The check
/// before a model is asked says the same.
#[test]
fn code_the_harness_cannot_read_is_its_own_error_never_a_pass() {
    let source = "#include \"unit.h\"\n\
                  int unit_score(int x, int y) {\n  int o;\n  o =\n#ifndef WIDE\n  y |\n\
                  #endif\n  x;\n  return o;\n}\nint unit_twice(int x) { return x; }\n";
    let (_tmp, target, unit, path) = score_with("dv-unread", source);
    let words = "the harness could not read src/score/unit.c: it found a place to plant a bug on \
                 0 of the 1 line of its code that hold one (line 6 has one it missed); this is a \
                 fault of the harness, not of the test program, whose strength cannot be measured \
                 until it is mended";
    let err = validate_driver(&target, &unit, &path).expect_err("not a verdict");
    assert_eq!(err.to_string(), words);
    let link = harness_oracle::test_link(&target, &unit).expect("it links");
    assert_eq!(
        link.refusal("u-score").as_deref(),
        Some(format!("`u-score` cannot be tested yet: {words}").as_str())
    );
}
