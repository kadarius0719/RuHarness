//! The real-inputs check (`harness inputs check`) on the two-piece fixture
//! (docs/BEYOND-LEAVES-DESIGN.md §7): every run identical when the Rust is
//! faithful; a piece whose Rust is wrong on some inputs is a difference,
//! and putting each piece's C back names it; a program as it stands that
//! does not link is the result; the refusals before anything is built.

mod common;

use common::{two, write, TempDir};
use harness_core::inputs_check::{self as ic, Report};
use harness_core::TargetContext;
use harness_oracle::{inputs_check, InputsCheck, InputsProgress, NO_PIECE_IN_RUST};

/// Progress nobody reads, but counted.
#[derive(Default)]
struct Seen {
    /// The last `runs` call.
    last: Option<(u64, u64)>,
}

impl InputsProgress for Seen {
    fn message(&mut self, _: &str) {}

    fn runs(&mut self, done: u64, of: u64) {
        self.last = Some((done, of));
    }
}

/// The callee's Rust, wrong for one argument: 5.
const CALLEE_RS_WRONG_ON_5: &str = "#[no_mangle]\n\
pub extern \"C\" fn callee_mix(a: i32) -> i32 {\n\
    if a == 5 { return 0; }\n\
    (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n";

/// Run the check, at most `max` inputs; the report.
fn check(target: &TargetContext, max: usize) -> (Report, Seen) {
    let mut seen = Seen::default();
    match inputs_check(target, max, &mut seen).expect("the check runs") {
        InputsCheck::Done(report, _) => (*report, seen),
        InputsCheck::Refused(why) => panic!("refused: {why}"),
    }
}

#[test]
fn a_faithful_program_agrees_on_every_run() {
    let tmp = TempDir::new("inputs-green");
    let root = tmp.path();
    let target = two::lay_out(root);
    two::write_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(root, "verified", "pending", "\"u-callee\"");
    write(&root.join("migration/inputs/five.txt"), "abcde");
    let (report, seen) = check(&target, 6);
    assert!(report.agrees(), "{report:#?}");
    assert_eq!(report.counts.inputs_run, 6);
    assert_eq!(report.counts.runs, 6);
    assert_eq!(report.counts.identical, 6);
    // The one way's own counts are the whole check's.
    let way = report.shapes[0].counts.expect("counted by way");
    assert_eq!((way.runs, way.identical), (6, 6));
    assert_eq!((way.skipped, way.different), (0, 0));
    assert!(report.differences.is_empty() && report.named.is_none());
    assert_eq!(seen.last, Some((6, 6)));
    let pieces: Vec<(&str, &str)> = report
        .pieces
        .iter()
        .map(|p| (p.unit.as_str(), p.in_use.as_str()))
        .collect();
    assert_eq!(pieces, [("u-callee", "rust")]);
    // The report describes the program as it stands now, and stops doing
    // so once the piece's Rust changes.
    let now = harness_core::features::accepted_rust(&target);
    assert_eq!(ic::state(root, Some(&report), &now), ic::State::Fresh);
    write(
        &root.join("migration/units/u-callee/callee_rs/src/lib.rs"),
        &format!("{}\n// changed\n", two::CALLEE_RS),
    );
    let now = harness_core::features::accepted_rust(&target);
    assert_eq!(ic::state(root, Some(&report), &now), ic::State::OutOfDate);
    // The program as it stands stays in its build folder for a look.
    assert!(root.join("migration/build/.inputs-check/m/two").is_file());
}

/// A program run with `-c <file>` that copies the file to `out.bin` and
/// prints nothing.
const MAIN_C_COPIES: &str = "#include <stdio.h>\n#include \"caller.h\"\n#include \"callee.h\"\n\
int main(int argc, char** argv) {\n\
  int c;\n\
  FILE* in = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  FILE* out = fopen(\"out.bin\", \"wb\");\n\
  if (!in || !out || caller_sum(0) != 0) return 2;\n\
  while ((c = fgetc(in)) != EOF) fputc(c, out);\n\
  fclose(in);\n\
  return fclose(out);\n\
}\n";

/// The same, but what it writes is the same whatever the file holds.
const MAIN_C_WRITES_ONE_THING: &str =
    "#include <stdio.h>\n#include \"caller.h\"\n#include \"callee.h\"\n\
int main(void) {\n\
  FILE* out = fopen(\"out.bin\", \"wb\");\n\
  if (!out || caller_sum(0) != 0) return 2;\n\
  fputs(\"always this\", out);\n\
  return fclose(out);\n\
}\n";

/// A program whose answer goes to a file prints the same (nothing) on every
/// input: it is not said to read nothing. One that leaves the same file
/// whatever its input is.
#[test]
fn a_program_that_writes_its_answer_to_a_file_is_not_said_to_read_nothing() {
    let tmp = TempDir::new("inputs-to-a-file");
    let root = tmp.path();
    let target = two::lay_out(root);
    two::write_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(root, "verified", "pending", "\"u-callee\"");
    write(&root.join("src/two/main.c"), MAIN_C_COPIES);
    let (report, _) = check(&target, 5);
    assert!(report.agrees(), "{report:#?}");
    assert_eq!(report.counts.identical, 5, "{report:#?}");
    assert_eq!(report.counts.identical_both_error, 0, "{report:#?}");
    assert_eq!(report.shapes[0].one_result, Some(false));
    assert_eq!(ic::one_result_remark(&report), None);

    write(&root.join("src/two/main.c"), MAIN_C_WRITES_ONE_THING);
    let (report, _) = check(&target, 5);
    assert_eq!(report.counts.identical, 5, "{report:#?}");
    assert_eq!(report.shapes[0].one_result, Some(true));
    assert_eq!(
        ic::one_result_remark(&report).as_deref(),
        Some(
            "every input gave the same output: this program does not seem to read its input, so \
             these runs show one behaviour, not 5"
        )
    );
}

#[test]
fn a_wrong_piece_is_a_difference_and_its_c_makes_it_go_away() {
    let tmp = TempDir::new("inputs-wrong");
    let root = tmp.path();
    let target = two::lay_out(root);
    two::write_crate(root, "u-callee", "callee_rs", CALLEE_RS_WRONG_ON_5);
    two::set_plan(root, "verified", "verified", "\"u-callee\"");
    // Five bytes: the program calls callee_mix(5).
    write(&root.join("migration/inputs/five.txt"), "abcde");
    let (report, _) = check(&target, 8);
    assert!(!report.agrees());
    assert!(report.counts.different > 0, "{report:#?}");
    assert_eq!(
        report.counts.identical + report.counts.different + report.counts.skipped_total(),
        report.counts.runs
    );
    // In the order of the inputs; the person's file among them.
    let inputs: Vec<&str> = report
        .differences
        .iter()
        .map(|d| d.input.as_str())
        .collect();
    assert!(inputs.contains(&"migration/inputs/five.txt"), "{inputs:?}");
    let five = report
        .differences
        .iter()
        .find(|d| d.input == "migration/inputs/five.txt")
        .expect("kept");
    assert_eq!(five.args, ["-c", "{input}"]);
    let part = &five.parts[0];
    assert_eq!(part.what, "stdout");
    assert!(part.offset.is_some());
    assert_ne!(part.c, part.rust);
    // The callee is named: with its C back the result is the C program's;
    // with the caller's, it stays.
    let named = report.named.as_ref().expect("named");
    assert_eq!(named.goes_away_with, ["u-callee"]);
    let tried: Vec<(&str, &str)> = named
        .tried
        .iter()
        .map(|t| (t.unit.as_str(), t.outcome.as_str()))
        .collect();
    assert_eq!(tried, [("u-callee", "goes-away"), ("u-caller", "stays")]);
    assert!(
        ic::summary_line(&report).ends_with("It goes away when u-callee is C again."),
        "{}",
        ic::summary_line(&report)
    );
}

#[test]
fn a_program_as_it_stands_that_does_not_link_is_the_result() {
    let tmp = TempDir::new("inputs-nolink");
    let root = tmp.path();
    let target = two::lay_out(root);
    two::write_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_crate(root, "u-caller", "caller_rs", two::CALLER_RS_FORGETS);
    two::set_plan(root, "verified", "verified", "\"u-callee\"");
    let (report, seen) = check(&target, 4);
    assert!(!report.agrees());
    let words = report.mixed_link.as_deref().expect("the linker's words");
    assert!(words.contains("callee_mixx"), "{words}");
    assert_eq!((report.counts.runs, report.counts.inputs_run), (0, 0));
    assert!(report.programs.mixed.is_none());
    assert_eq!(seen.last, None);
}

#[test]
fn it_refuses_without_the_whole_program_check_or_a_piece_in_rust() {
    let tmp = TempDir::new("inputs-refused");
    let root = tmp.path();
    let target = two::lay_out(root);
    let refusal = |target: &TargetContext| match inputs_check(target, 4, &mut Seen::default())
        .expect("no error")
    {
        InputsCheck::Refused(why) => why,
        InputsCheck::Done(..) => panic!("ran"),
    };
    assert_eq!(refusal(&target), NO_PIECE_IN_RUST);
    two::write_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(root, "verified", "pending", "\"u-callee\"");
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"two\"\nsource_dir = \"src/two\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    let target = TargetContext::load(root).expect("loads");
    let why = refusal(&target);
    assert!(
        why.contains("add [oracle.whole_program] args = [...] to harness.toml"),
        "{why}"
    );
    // Nothing was built.
    assert!(!root.join("migration/build/.inputs-check").exists());
}
