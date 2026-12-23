//! A header that was one C file's own, once the harness cut that file into
//! parts: every part reads it, and each of its functions is measured in one
//! part. The parts together have the places for planted bugs the file had.

mod common;

use common::{write, TempDir};
use harness_core::driver::{DriverValidation, MutationStats};
use harness_core::traits::LanguageFrontend;
use harness_core::{Facts, Plan, TargetContext};
use harness_oracle::{keep_cuts, validate_driver};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

struct Quiet;

impl harness_oracle::InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}
    fn runs(&mut self, _: u64, _: u64) {}
}

/// `twice` is called from the first and the last function, `thrice` from the
/// last alone, `idle` from nowhere.
const OWN_H: &str = "static inline int twice(int x)\n{\n    return x * 2;\n}\n\
    static inline int thrice(int x)\n{\n    return x * 3 + 1;\n}\n\
    static inline int idle(int x)\n{\n    return x * 9 + 4;\n}\n";

/// Read by `main.c` too.
const SHARED_H: &str = "static inline int plus(int x)\n{\n    return x + 5;\n}\n";

const TOOL_H: &str = "int first(int n);\nint second(int n);\nint third(int n);\n";

const MAIN: &str = "#include <stdio.h>\n#include \"tool.h\"\n#include \"shared.h\"\n\
    int main(int argc, char **argv)\n{\n    int c, sum = 0;\n    \
    FILE *in = argc > 1 ? fopen(argv[argc - 1], \"rb\") : NULL;\n    \
    if (!in) { fprintf(stderr, \"no input\\n\"); return 2; }\n    \
    while ((c = fgetc(in)) != EOF)\n        \
    sum = (first(c) + second(sum) + third(plus(c))) & 0xffff;\n    \
    fclose(in);\n    printf(\"%d\\n\", sum);\n    return 0;\n}\n";

const HARNESS_TOML: &str = "schema_version = 2\n\n[target]\nname = \"tool\"\n\
    files = [{ path = \"src/big.c\", include_dirs = [\"src\"] }, { path = \"src/main.c\" }]\n\
    configuration = { name = \"plain\", from = \"stated\", flags = [\"-O2\"] }\n\n\
    [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
    [oracle.driver]\nmax_mutants = 64\n\n\
    [plan]\ncut_files_above_bytes = LIMIT\ncut_part_bytes = 6_000\n\n\
    [oracle.whole_program]\nargs = []\n";

/// A function of a few thousand bytes, most of them a comment in its body.
fn padded(head: &str, body: &str) -> String {
    format!("{head}\n{{\n    /* {} */\n{body}}}\n", "x".repeat(4_000))
}

fn big() -> String {
    let mut text = "#include \"tool.h\"\n#include \"own.h\"\n#include \"shared.h\"\n".to_string();
    for (head, body) in [
        ("int first(int n)", "    return twice(n) - 1;\n"),
        (
            "int second(int n)",
            "    (void)__FILE__;\n    return plus(n) ^ 31;\n",
        ),
        ("int third(int n)", "    return thrice(n) - twice(n);\n"),
    ] {
        text.push_str(&padded(head, body));
    }
    text
}

fn open(root: &Path) -> TargetContext {
    TargetContext::open(root, None).expect("opens")
}

fn scanned(root: &Path) -> Facts {
    let facts = harness_scan::CFrontend
        .scan(&open(root))
        .expect("the program is scanned");
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    facts
}

fn planned(root: &Path) -> Plan {
    let units =
        harness_core::planner::compute_units_in(&open(root), &scanned(root), None).expect("units");
    let path = root.join("migration/plan.toml");
    let (text, _) =
        harness_core::plan::reconcile_to_string(&path, None, "tool", &units).expect("a plan");
    write(&path, &text);
    Plan::load(&path).expect("loads")
}

fn measure(v: &DriverValidation) -> &MutationStats {
    v.mutation.as_ref().expect("bugs were planted")
}

/// A piece's number of places for a bug, and the file, line and function of
/// each bug missed.
type Places = (u32, BTreeSet<(String, u32, String)>);

/// What a test program that checks nothing misses, piece by piece: the
/// places for bugs by file, each with its line and function.
fn places(root: &Path, plan: &Plan) -> BTreeMap<String, Places> {
    plan.units
        .iter()
        .filter(|u| !u.holds_main())
        .map(|unit| {
            let calls: String = (unit.symbols.iter())
                .map(|s| format!("    printf(\"%d\\n\", {s}(1) * 0);\n"))
                .collect();
            let driver = root.join(format!("migration/units/{}/driver.c", unit.id));
            write(
                &driver,
                &format!(
                    "#include <stdio.h>\n#include \"tool.h\"\nint main(void)\n{{\n{calls}    \
                     return 0;\n}}\n"
                ),
            );
            let v = validate_driver(&open(root), unit, &driver).expect("validation runs");
            let m = measure(&v);
            assert!(m.headers_left_out.is_empty(), "{m:?}");
            let missed = (m.all_missed().iter())
                .map(|s| (s.file.clone(), s.line, s.function.clone()))
                .collect();
            (unit.id.clone(), (m.sites, missed))
        })
        .collect()
}

#[test]
fn a_header_of_a_file_since_cut_is_measured_once_among_its_parts() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("header-of-parts");
    let root = tmp.path();
    let limit = |bytes: &str| {
        write(
            &root.join("harness.toml"),
            &HARNESS_TOML.replace("LIMIT", bytes),
        )
    };
    for (name, text) in [
        ("big.c", big().as_str()),
        ("main.c", MAIN),
        ("tool.h", TOOL_H),
        ("own.h", OWN_H),
        ("shared.h", SHARED_H),
    ] {
        write(&root.join("src").join(name), text);
    }
    harness_core::adopt::testing::adopt(root);

    // Whole: its own three functions and the two of `own.h` they reach.
    limit("0");
    let whole = places(root, &planned(root));
    let (sites, missed) = &whole["u-big"];
    let own: BTreeSet<&str> = (missed.iter())
        .filter(|(file, ..)| file == "src/own.h")
        .map(|(_, _, function)| function.as_str())
        .collect();
    assert_eq!(own.into_iter().collect::<Vec<_>>(), ["thrice", "twice"]);
    assert!(
        missed.iter().all(|(file, ..)| file != "src/shared.h"),
        "{missed:?}"
    );

    // What `__FILE__` stands for: the path from the root; and in a part, the
    // name its first line gives, the original's.
    let named = |plan: &Plan, unit: &str| {
        let unit = plan.unit(unit).expect("the piece");
        let built = harness_oracle::in_build(&open(root), unit).expect("asked");
        built.expect("compiled").file_names
    };
    let plan = planned(root);
    let big = harness_core::in_build::FileName {
        names: ["src/big.c".to_string()].into(),
        full_path: false,
    };
    assert_eq!(
        named(&plan, "u-big"),
        [("src/big.c".to_string(), big.clone())].into()
    );

    // Cut: the units folder holds only what this test wrote for `u-big`.
    limit("10_000");
    let scratch = root.join("migration/units/u-big");
    std::fs::rename(&scratch, root.join("aside")).expect("set aside");
    let facts = scanned(root);
    // Not while the project's files are named by their full path: a part says
    // another name.
    let toml = std::fs::read_to_string(root.join("harness.toml")).expect("read");
    let full = toml.replace("[oracle]\n", "[oracle]\nfull_file_paths = true\n");
    write(&root.join("harness.toml"), &full);
    let kept = keep_cuts(&open(root), Some(&facts), None, None, &mut Quiet).expect("cuts");
    assert!(!root.join("migration/cut").exists(), "{:?}", kept.notes);
    assert!(
        format!("{:?}", kept.notes).contains("named by their full path (full_file_paths"),
        "{:?}",
        kept.notes
    );
    write(&root.join("harness.toml"), &toml);
    let kept = keep_cuts(&open(root), Some(&facts), None, None, &mut Quiet).expect("cuts");
    assert!(kept.changed, "{:?}", kept.notes);
    let plan = planned(root);
    assert_eq!(plan.units[0].cut_from, "src/big.c", "{plan:?}");
    let of_part: Vec<_> = named(&plan, "u-big-2").into_values().collect();
    assert_eq!(of_part, [big]);
    assert!(named(&plan, "u-big-1").is_empty());
    let parts = places(root, &plan);
    assert_eq!(parts.len(), 3, "{:?}", parts.keys());
    assert_eq!(parts.values().map(|(n, _)| n).sum::<u32>(), *sites);

    // Each function of the header in one part: the first that reaches it.
    let of = |unit: &str| -> Vec<(&str, &str)> {
        let all: BTreeSet<_> = (parts[unit].1.iter())
            .map(|(file, _, function)| (file.rsplit('/').next().unwrap(), function.as_str()))
            .collect();
        all.into_iter().collect()
    };
    assert_eq!(of("u-big-1"), [("big-1.c", "first"), ("own.h", "twice")]);
    assert_eq!(of("u-big-2"), [("big-2.c", "second")]);
    assert_eq!(of("u-big-3"), [("big-3.c", "third"), ("own.h", "thrice")]);
    // The header the other file reads too is still nobody's, and none of
    // the person's files is touched.
    assert_eq!(
        std::fs::read_to_string(root.join("src/own.h")).expect("the header"),
        OWN_H
    );
}

/// A header that defines a function the rest of the program calls (neither
/// `static` nor `inline`, or `inline` with an `extern` declaration in the C
/// file): every part would define it, so its file is never cut and says
/// why, and the function is measured with the file whole.
#[test]
fn a_header_with_an_exported_function_keeps_its_file_whole_and_measured() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let body = "\n{\n    return x * 4 + 7;\n}\n";
    for (form, declared) in [
        ("int four(int x)", ""),
        ("inline int four(int x)", "extern inline int four(int x);\n"),
    ] {
        let tmp = TempDir::new("header-exports");
        let root = tmp.path();
        write(
            &root.join("harness.toml"),
            &HARNESS_TOML.replace("LIMIT", "10_000"),
        );
        let own = format!("{OWN_H}{form}{body}");
        let big = big().replace("int third(int n)", &format!("{declared}int third(int n)"));
        let main = MAIN.replace("third(plus(c))", "third(plus(c)) + four(c)");
        for (name, text) in [
            ("big.c", big.as_str()),
            ("main.c", main.as_str()),
            ("tool.h", &format!("{TOOL_H}int four(int x);\n")),
            ("own.h", &own),
            ("shared.h", SHARED_H),
        ] {
            write(&root.join("src").join(name), text);
        }
        harness_core::adopt::testing::adopt(root);
        let facts = scanned(root);
        let kept = keep_cuts(&open(root), Some(&facts), None, None, &mut Quiet).expect("cuts");
        assert!(!kept.changed, "{form}: {:?}", kept.changes);
        assert!(
            kept.notes[0].contains("stays one piece")
                && kept.notes[0].contains("`four`, and two parts define it"),
            "{form}: {:?}",
            kept.notes
        );
        let whole = places(root, &planned(root));
        let own: BTreeSet<&str> = (whole["u-big"].1.iter())
            .filter(|(file, ..)| file == "src/own.h")
            .map(|(_, _, function)| function.as_str())
            .collect();
        assert_eq!(
            own.into_iter().collect::<Vec<_>>(),
            ["four", "thrice", "twice"],
            "{form}"
        );
    }
}
