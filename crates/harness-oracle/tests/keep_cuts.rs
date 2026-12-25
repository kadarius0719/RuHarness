//! A cut is taken only when its parts are the same program, and what is kept
//! when they are not (`harness_oracle::keep_cuts`). The cutter makes no
//! mistake to order, so each check is shown one by changing a part's text
//! before it is checked ([`SpoiledCuts`]).

mod common;

use common::{write, TempDir};
use harness_core::ledger::Ledger;
use harness_core::traits::LanguageFrontend;
use harness_core::{Facts, Plan, TargetContext};
use harness_oracle::{keep_cuts, with_spoiled_cuts, CutsKept, SpoiledCuts};
use std::path::Path;

struct Quiet;

impl harness_oracle::InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}
    fn runs(&mut self, _: u64, _: u64) {}
}

/// A function of a few thousand bytes, most of them a comment in its body.
fn padded(head: &str, body: &str) -> String {
    format!("{head}\n{{\n    /* {} */\n{body}}}\n", "x".repeat(3_000))
}

/// The large file: `step` is private and used across the parts, and so is
/// `calls`; `NAMES` are private data that can change.
fn big() -> String {
    let mut text = String::from("#include \"tool.h\"\nstatic int calls;\nint total;\n");
    for (head, body) in [
        (
            "static int step(int n)",
            "    calls++;\n    return n * 3 + 1;\n",
        ),
        (
            "int first(int n)",
            "    static int seen;\n    seen += n;\n    return step(n) + seen % 2;\n",
        ),
        ("int second(int n)", "    return step(n) ^ 31;\n"),
        ("int third(int n)", "    return n + calls;\n"),
    ] {
        if head.contains("step") {
            text.push_str(STEP_ASKS);
        }
        text.push_str(&padded(head, body));
    }
    text
}

/// What `step` asks of its callers.
const STEP_ASKS: &str = "/* step(): `n` must be small, and nobody checks it. */\n";

const TOOL_H: &str = "int first(int n);\nint second(int n);\nint third(int n);\n";

/// Reads a file and adds it up; without one it complains and ends with 2.
const MAIN: &str = "#include <stdio.h>\n#include \"tool.h\"\n\
    int main(int argc, char **argv)\n{\n    int c, sum = 0;\n    \
    FILE *in = argc > 1 ? fopen(argv[argc - 1], \"rb\") : NULL;\n    \
    if (!in) { fprintf(stderr, \"no input\\n\"); return 2; }\n    \
    while ((c = fgetc(in)) != EOF) sum = (first(c) + second(sum) + third(c)) & 0xffff;\n    \
    fclose(in);\n    printf(\"%d\\n\", sum);\n    return 0;\n}\n";

const HARNESS_TOML: &str = "schema_version = 2\n\n[target]\nname = \"tool\"\n\
    files = [{ path = \"src/big.c\", include_dirs = [\"src\"] }, { path = \"src/main.c\" }]\n\
    configuration = { name = \"plain\", from = \"stated\", flags = [\"-O2\"] }\n\n\
    [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
    [plan]\ncut_files_above_bytes = 10_000\ncut_part_bytes = 5_000\n\n\
    [oracle.whole_program]\nargs = ARGS\n";

/// The program, run as `args` say.
fn lay_out(root: &Path, args: &str) {
    write(
        &root.join("harness.toml"),
        &HARNESS_TOML.replace("ARGS", args),
    );
    write(&root.join("src/big.c"), &big());
    write(&root.join("src/tool.h"), TOOL_H);
    write(&root.join("src/main.c"), MAIN);
    harness_core::adopt::testing::adopt(root);
}

fn open(root: &Path) -> TargetContext {
    TargetContext::open(root, None).expect("opens")
}

fn scanned(root: &Path) -> Facts {
    harness_scan::CFrontend
        .scan(&open(root))
        .expect("the program is scanned")
}

/// The cuts brought up to date under `spoiled`, the plan `plan`.
fn kept(root: &Path, spoiled: SpoiledCuts, plan: Option<&Plan>, again: bool) -> CutsKept {
    let facts = scanned(root);
    let again = again.then_some("src/big.c");
    with_spoiled_cuts(spoiled, || {
        keep_cuts(&open(root), Some(&facts), plan, again, &mut Quiet)
    })
    .expect("a cut that fails stops nothing")
}

/// The one note of a cut that was not taken; no part is there.
fn one_note(root: &Path, kept: &CutsKept) -> String {
    let [note] = kept.notes.as_slice() else {
        panic!("not one note: {:?} {:?}", kept.notes, kept.changes);
    };
    assert!(!kept.changed && kept.changes.is_empty());
    assert!(!root.join("migration/cut/src").exists());
    assert_eq!(harness_core::cut::parts(&open(root)).count(), 0);
    note.clone()
}

fn no_sandbox() -> bool {
    harness_oracle::sandbox_mode() == "none"
}

/// The change to a part that one check must see, and words of its refusal.
type Spoil = (&'static str, fn(usize, String) -> String, &'static str);

/// Each of the four checks fails when it should, says so in plain words with
/// the way to try again, and is not made a second time until something
/// changes.
#[test]
fn every_check_of_a_cut_can_fail() {
    if no_sandbox() {
        return;
    }
    let cases: [Spoil; 9] = [
        (
            "warning",
            |n, text| match n {
                2 => text + "#warning \"spoiled\"\n",
                _ => text,
            },
            "the compiler warns about part 2 and not about the file",
        ),
        (
            "unexplained-name",
            |n, text| match n {
                2 => text + "int first_seen;\nint third(int n);\nint extra(void) { return 0; }\n",
                _ => text,
            },
            "part 2 would give other files `extra`, and it was private to the file and nothing \
             says why it is not now",
        ),
        (
            "two-parts-define",
            |n, text| match n {
                3 => text + "int first(int n) { return n; }\n",
                _ => text,
            },
            "part 3 would give other files `first`, and two parts define it",
        ),
        (
            "lost-name",
            |_, text| text.replace("\nint total;", "\nextern int total;"),
            "no part would define `total`, which other files can call",
        ),
        (
            "link",
            |_, text| {
                text.replace(
                    "return step(n) ^ 31;",
                    "extern int nowhere(void); return step(n) ^ nowhere();",
                )
            },
            "the program does not link with the parts in its place: ",
        ),
        (
            "taken-name",
            |n, text| match n {
                1 => text + "int main(void) { return 0; }\n",
                _ => text,
            },
            "part 1 would give other files `main`, and another file of the program knows that name",
        ),
        (
            "empty-part",
            |_, text| text.replace("int second(int n)\n{", "static int second_(int n)\n{"),
            "part 3 would have no function another file can call in this build",
        ),
        (
            "private-data",
            |_, text| {
                text + "static int kept;\nstatic int *hold(void) __attribute__((used));\n\
                        static int *hold(void) { kept++; return &kept; }\n"
            },
            "its private variable `kept` would be in more than one part, each with a value of its \
             own",
        ),
        (
            "result",
            |_, text| text.replace("^ 31", "^ 30"),
            "the program built from the parts does not do what the original does on ",
        ),
    ];
    for (name, spoil, words) in cases {
        let tmp = TempDir::new(&format!("keep-cuts-{name}"));
        let root = tmp.path();
        lay_out(root, "[]");
        let spoiled = SpoiledCuts {
            part: Some(spoil),
            ..SpoiledCuts::default()
        };
        let note = one_note(root, &kept(root, spoiled, None, false));
        assert!(note.contains(words), "{name}: {note}");
        assert!(
            note.contains("and stays one piece: ")
                && note.ends_with(
                    ". It is tried again when the file or a header changes, or when you run \
                     `harness plan --cut-again src/big.c`"
                ),
            "{name}: {note}"
        );
        // On record: the next plan says the same, and tries nothing (the
        // cutter makes no mistake now, and a try would take the cut).
        let honest = SpoiledCuts::default();
        assert_eq!(one_note(root, &kept(root, honest, None, false)), note);
        // Until the person asks.
        let again = kept(root, honest, None, true);
        assert!(again.changed && again.notes.is_empty(), "{:?}", again.notes);
    }
}

/// What could not be checked is no refusal: nothing is on record, the words
/// give the way out, and the next plan tries again.
#[test]
fn a_cut_that_could_not_be_checked_is_tried_again_by_the_next_plan() {
    if no_sandbox() {
        return;
    }
    let honest = SpoiledCuts::default();
    let tmp = TempDir::new("keep-cuts-not-now");
    let root = tmp.path();
    let not_now = |kept: &CutsKept, words: &str| {
        let note = one_note(root, kept);
        assert!(
            note.contains("and stays one piece: could not be checked now, because ")
                && note.ends_with(". The next `harness plan` tries again"),
            "{note}"
        );
        assert!(note.contains(words), "{note}");
        let cuts = harness_core::cut::read(&root.join("migration")).expect("a record or none");
        assert!(cuts.refused.is_empty() && cuts.files.is_empty());
    };

    // Every run ends with an error: the program never reads a file it is
    // given a name after.
    lay_out(root, "[]");
    write(
        &root.join("src/main.c"),
        &MAIN.replace("argc > 1 ?", "argc > 9 ?"),
    );
    not_now(
        &kept(root, honest, None, false),
        "runs it was compared on ended with an error, which shows nothing of the code that was \
         cut. Put a file the program can read in migration/inputs/, or add a scenario that ends \
         well to migration/features/features.toml",
    );

    // No run to compare with: the program never gives the same answer twice.
    write(
        &root.join("src/main.c"),
        &MAIN
            .replace(
                "#include \"tool.h\"\n",
                "#include \"tool.h\"\n#include <stdlib.h>\n",
            )
            .replace("int c, sum = 0;", "int c, sum = 0; abort();"),
    );
    not_now(
        &kept(root, honest, None, false),
        "there was no run of the original to compare with. Put a file the program can read in ",
    );

    // The program does not build as it is.
    write(&root.join("src/main.c"), &format!("{MAIN}int broken(\n"));
    not_now(
        &kept(root, honest, None, false),
        "the program does not build as it is (",
    );
    write(&root.join("src/main.c"), MAIN);

    // The person's scenarios cannot be read: the cut is not taken on the
    // input files alone without a word.
    let features = root.join("migration/features/features.toml");
    write(&features, "schema_version = 1\nnonsense = true\n");
    not_now(
        &kept(root, honest, None, false),
        "the features file cannot be used: ",
    );
    std::fs::remove_file(&features).expect("removed");

    // No sandbox to run the program in.
    let bare = SpoiledCuts {
        no_sandbox: true,
        ..SpoiledCuts::default()
    };
    not_now(
        &kept(root, bare, None, false),
        "this computer has no sandbox to run it in",
    );

    // Then the next plan takes it.
    let taken = kept(root, honest, None, false);
    assert!(taken.changed && taken.notes.is_empty(), "{:?}", taken.notes);
}

/// A scenario whose input file is gone is not a scenario that could not be
/// compared, and one that ends with an error on both sides shows little: the
/// line says both.
#[test]
fn the_line_says_which_runs_ended_with_an_error_and_which_were_not_made() {
    if no_sandbox() {
        return;
    }
    let tmp = TempDir::new("keep-cuts-line");
    let root = tmp.path();
    lay_out(root, "[]");
    let ledger = root.join("migration");
    write(
        &ledger.join("features/features.toml"),
        "schema_version = 1\n\n[[feature]]\nid = \"sum\"\nname = \"Add up\"\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"plain\"\nargs = [\"{input}\"]\n\
         input = \"data/a.txt\"\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"none\"\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"gone\"\nargs = [\"{input}\"]\n\
         input = \"data/gone.txt\"\n",
    );
    write(&root.join("data/a.txt"), "some text\n");
    let taken = kept(root, SpoiledCuts::default(), None, false);
    let [line] = taken.changes.as_slice() else {
        panic!("{:?} {:?}", taken.changes, taken.notes);
    };
    assert!(line.contains("(2 of its 3 scenarios, and "), "{line}");
    assert!(
        line.contains(" of these runs both ended with an error"),
        "{line}"
    );
    assert!(
        line.contains("Not run at all: 1 scenario whose input file cannot be read"),
        "{line}"
    );
    let cuts = harness_core::cut::read(&ledger).expect("the record");
    let checked = &cuts.files[0].checked;
    assert!(checked.both_error > 0 && checked.both_error < checked.runs);
    assert_eq!((checked.scenarios, checked.scenarios_unreadable), (2, 1));
    assert_eq!(checked.scenarios_without_a_file, 0);
    assert_eq!(cuts.files[0].rules, harness_core::cut::RULES);
}

/// The files beside an input are there for the runs that check a cut; a
/// scenario without one of its own is not run, and its form with no input.
#[test]
fn a_cut_is_checked_with_the_files_beside_an_input() {
    if no_sandbox() {
        return;
    }
    let tmp = TempDir::new("keep-cuts-files");
    let root = tmp.path();
    lay_out(root, "[]");
    let ledger = root.join("migration");
    // The program reads the last file it is given: the one beside the input.
    write(
        &ledger.join("features/features.toml"),
        "schema_version = 1\n\n[[feature]]\nid = \"sum\"\nname = \"Add up\"\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"other\"\nargs = [\"{input}\", \"b.txt\"]\n\
         input = \"data/a.txt\"\nfiles = [\"data/b.txt\"]\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"gone\"\nargs = [\"-v\", \"{input}\"]\n\
         input = \"data/a.txt\"\nfiles = [\"data/gone.txt\"]\n",
    );
    write(&root.join("data/a.txt"), "some text\n");
    write(&root.join("data/b.txt"), "other text\n");
    let taken = kept(root, SpoiledCuts::default(), None, false);
    let [line] = taken.changes.as_slice() else {
        panic!("{:?} {:?}", taken.changes, taken.notes);
    };
    assert!(
        line.contains(
            "Not run at all: 1 scenario with a file beside its input that cannot be read"
        ),
        "{line}"
    );
    let cuts = harness_core::cut::read(&ledger).expect("the record");
    let checked = &cuts.files[0].checked;
    assert_eq!((checked.scenarios, checked.scenarios_unreadable), (1, 0));
    assert_eq!(checked.scenarios_without_a_file, 1);
    // Of the whole program and of the one scenario, and nothing went wrong.
    assert_eq!(
        (checked.ways, checked.skipped, checked.both_error),
        (2, 0, 0)
    );
}

/// Once the time is up no further run is started, whatever is left of the
/// files, and the line and the record say how many.
#[test]
fn no_run_is_started_once_the_time_is_up() {
    if no_sandbox() {
        return;
    }
    let tmp = TempDir::new("keep-cuts-time");
    let root = tmp.path();
    lay_out(root, "[]");
    write(
        &root.join("src/main.c"),
        &MAIN
            .replace(
                "#include \"tool.h\"\n",
                "#include \"tool.h\"\n#include <unistd.h>\n",
            )
            .replace("int c, sum = 0;", "int c, sum = 0; usleep(400000);"),
    );
    for i in 0..60 {
        write(&root.join(format!("data/{i}.txt")), &format!("text {i}\n"));
    }
    let hurried = SpoiledCuts {
        seconds: Some(1),
        ..SpoiledCuts::default()
    };
    let taken = kept(root, hurried, None, false);
    let cuts = harness_core::cut::read(&root.join("migration")).expect("the record");
    let checked = &cuts.files[0].checked;
    assert!(
        checked.inputs > 0 && checked.inputs_left > 20,
        "{checked:?}"
    );
    assert!(checked.inputs as u64 <= checked.runs && checked.ways == 1);
    let words = format!("Not run, for time: {} input files", checked.inputs_left);
    assert!(taken.changes[0].contains(&words), "{:?}", taken.changes);
}

/// A scenario on which the parts do something else refuses the cut, in words
/// that name the two programs for what they are: both are C.
#[test]
fn a_scenario_with_another_result_refuses_the_cut_in_plain_words() {
    if no_sandbox() {
        return;
    }
    let tmp = TempDir::new("keep-cuts-scenario");
    let root = tmp.path();
    lay_out(root, "[]");
    write(&root.join("data/a.txt"), "some text\n");
    write(
        &root.join("migration/features/features.toml"),
        "schema_version = 1\n\n[[feature]]\nid = \"sum\"\nname = \"Add up\"\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"plain\"\nargs = [\"{input}\"]\n\
         input = \"data/a.txt\"\n",
    );
    let crash: fn(usize, String) -> String =
        |_, text| text.replace("return step(n) ^ 31;", "__builtin_trap();");
    let other: fn(usize, String) -> String = |_, text| text.replace("^ 31", "^ 30");
    for (spoil, words) in [
        (crash, "it crashed (signal "),
        (other, "stdout differs (lens "),
    ] {
        let spoiled = SpoiledCuts {
            part: Some(spoil),
            ..SpoiledCuts::default()
        };
        let note = one_note(root, &kept(root, spoiled, None, true));
        assert!(
            note.contains("does not do what the original does in the scenario sum/plain: ")
                && note.contains(words)
                && !note.contains("candidate"),
            "{note}"
        );
    }
}

/// The plan as `harness plan` writes it after a cut.
fn planned(root: &Path) -> Plan {
    let units =
        harness_core::planner::compute_units_in(&open(root), &scanned(root), None).expect("units");
    let path = root.join("migration/plan.toml");
    let (text, _) =
        harness_core::plan::reconcile_to_string(&path, None, "tool", &units).expect("a plan");
    write(&path, &text);
    Plan::load(&path).expect("loads")
}

/// Parts someone worked on are replaced only by parts that pass: a new cut
/// that fails, also one the person asked for, leaves them and says why.
#[test]
fn a_new_cut_that_fails_leaves_the_parts_someone_worked_on() {
    if no_sandbox() {
        return;
    }
    let honest = SpoiledCuts::default();
    let wrong = SpoiledCuts {
        part: Some(|_, text| text.replace("n * 3 + 1", "n * 3 + 2")),
        ..SpoiledCuts::default()
    };
    let tmp = TempDir::new("keep-cuts-worked-on");
    let root = tmp.path();
    lay_out(root, "[]");
    assert!(kept(root, honest, None, false).changed);
    let plan = planned(root);
    let record = || std::fs::read(root.join("migration/cut/cuts.json")).expect("the record");
    let driver = root.join("migration/units/u-big-1/driver.c");
    write(&driver, "int main(void) { return 0; }\n");
    let was = record();

    // The file changed: its parts are out of date and stay.
    let edited = big().replace("^ 31", "^ 33");
    write(&root.join("src/big.c"), &edited);
    let left = kept(root, honest, Some(&plan), false);
    assert!(!left.changed, "{:?}", left.changes);
    assert_eq!(record(), was);
    // The person asks for a new cut, and it is not the same program.
    let left = kept(root, wrong, Some(&plan), true);
    let [note] = left.notes.as_slice() else {
        panic!("{:?} {:?}", left.notes, left.changes);
    };
    assert!(!left.changed);
    assert!(
        note.starts_with("src/big.c could not be cut again: the program built from the parts")
            && note.contains("Work on its 4 parts exists, so they stay as they are. They are out")
            && note.contains("harness plan --cut-again src/big.c"),
        "{note}"
    );
    assert_eq!(record(), was);
    assert_eq!(harness_core::cut::parts(&open(root)).count(), 4);
    // The same while the file is as it was cut.
    write(&root.join("src/big.c"), &big());
    let left = kept(root, wrong, Some(&plan), true);
    assert!(
        left.notes[0].ends_with("They are still the same program"),
        "{:?}",
        left.notes
    );
    assert_eq!(record(), was);

    // A part someone changed is written again, and the words do not say that
    // the file changed.
    let part = root.join("migration/cut/src/big.c/big-2.c");
    let text = std::fs::read_to_string(&part).expect("the part");
    write(&part, &format!("{text}/* mine */\n"));
    let again = kept(root, honest, Some(&plan), false);
    assert_eq!(
        again.changes,
        ["the 4 parts of src/big.c were written again"],
        "{:?}",
        again.notes
    );
    assert_eq!(std::fs::read_to_string(&part).expect("the part"), text);

    // Rules of an earlier harness: nothing is done to parts someone worked
    // on, and the others are cut again.
    let mut cuts = harness_core::cut::read(&root.join("migration")).expect("the record");
    cuts.files[0].rules = 0;
    harness_core::cut::write(&root.join("migration"), &cuts).expect("written");
    let left = kept(root, honest, Some(&plan), false);
    assert!(!left.changed && left.notes.is_empty(), "{:?}", left.notes);
    std::fs::remove_file(&driver).expect("removed");
    let again = kept(root, honest, Some(&plan), false);
    assert!(
        again.changes.len() == 1
            && again.changes[0].starts_with(
                "src/big.c was cut by the rules of an earlier harness and is cut again, into 4 \
                 parts"
            ),
        "{:?} {:?}",
        again.changes,
        again.notes
    );

    // What the rules before these did: a part named `step` and did not say
    // what it asks of its callers. Such parts stay while someone works on
    // them, to the byte, and are made anew once nobody does.
    let mut cuts = harness_core::cut::read(&root.join("migration")).expect("the record");
    cuts.files[0].rules = harness_core::cut::RULES - 1;
    let before = std::fs::read_to_string(&part).expect("the part");
    assert_eq!(before.matches(STEP_ASKS).count(), 1, "{before}");
    let older = before.replace(STEP_ASKS, "\n");
    write(&part, &older);
    cuts.files[0].parts[1].digest = harness_core::hash::bytes_hash(older.as_bytes());
    harness_core::cut::write(&root.join("migration"), &cuts).expect("written");
    write(&driver, "int main(void) { return 0; }\n");
    let left = kept(root, honest, Some(&plan), false);
    assert!(!left.changed && left.notes.is_empty(), "{:?}", left.notes);
    assert_eq!(std::fs::read_to_string(&part).expect("the part"), older);
    std::fs::remove_file(&driver).expect("removed");
    let again = kept(root, honest, Some(&plan), false);
    assert_eq!(again.changes.len(), 1, "{:?}", again.notes);
    assert_eq!(std::fs::read_to_string(&part).expect("the part"), before);

    // A folder of the work that cannot be read counts as work.
    write(
        &root.join("migration/units/u-big-1/attempts/a-1/attempt.json"),
        "{ not a record",
    );
    let unit = plan.unit("u-big-1").expect("the piece");
    assert_eq!(
        harness_core::cut::work_on(&Ledger::of(&open(root)), unit),
        harness_core::cut::Work::Unreadable
    );
    write(&root.join("src/big.c"), &edited);
    let left = kept(root, honest, Some(&plan), false);
    assert!(!left.changed, "{:?}", left.changes);
    // Without a plan nobody can say whose the work is.
    let left = kept(root, honest, None, false);
    assert!(!left.changed, "{:?}", left.changes);
}
