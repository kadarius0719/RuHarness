//! A C file too large for one question is cut into parts, end to end: a
//! small program listed file by file, one of whose files is large, is planned
//! with the limit lowered. What `harness plan` prints and writes, that the
//! parts are pieces like any other, what a question says of one, and what
//! happens to a cut when the file, a part or the settings change, before and
//! after someone worked on a part.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::TempDir;
use std::path::Path;
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn harness_in(dir: &Path, args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// `harness <args>` in `root`, which must end well.
fn ok(root: &Path, args: &[&str]) -> Run {
    let r = harness_in(root, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    r
}

fn plan(root: &Path) -> Run {
    ok(root, &["plan", "--target", "."])
}

/// The one line of `r` that holds `words`.
fn line<'a>(r: &'a Run, words: &str) -> &'a str {
    let mut held = r.stdout.lines().filter(|l| l.contains(words));
    let line = held.next();
    assert!(
        line.is_some() && held.next().is_none(),
        "not one line holds {words:?}: {}{}",
        r.stdout,
        r.stderr
    );
    line.unwrap()
}

/// A function of about `size` bytes, most of them a comment in its body.
fn padded(head: &str, body: &str, size: usize) -> String {
    let pad = size.saturating_sub(head.len() + body.len());
    format!("{head}\n{{\n    /* {} */\n{body}}}\n", "x".repeat(pad))
}

/// A file of six functions, three of them private, that share a private
/// counter and an inline helper.
fn big(more: &str) -> String {
    let mut text = String::from(
        "#include \"tool.h\"\n#include \"extra.h\"\n\
         static int calls;\n\
         static const int weights[3] = { 3, 5, 7 };\n\
         static inline int weight(int n) { return weights[n % 3]; }\n\
         static int fold(int a, int b);\n",
    );
    let functions = [
        ("int count_calls(void)", "    return calls;\n"),
        (
            "static int step(int n)",
            "    calls++;\n    if (n > 100) return n - 100;\n    return n + weight(n);\n",
        ),
        (
            "int sum_bytes(const unsigned char *p, int n)",
            "    int sum = 0;\n    for (int i = 0; i < n; i++) sum = fold(sum, step(p[i]));\n    \
             return sum;\n",
        ),
        (
            "static int fold(int a, int b)",
            "    calls++;\n    return (a * 31 + b + weight(b)) & 0xffffff;\n",
        ),
        (
            "int longest_run(const unsigned char *p, int n)",
            "    int best = 0, now = 0;\n    for (int i = 0; i < n; i++) {\n        \
             now = i > 0 && p[i] == p[i - 1] ? now + 1 : 1;\n        if (now > best) best = now;\n    \
             }\n    return best + EXTRA;\n",
        ),
        (
            "int mixed(const unsigned char *p, int n)",
            "    return fold(sum_bytes(p, n), longest_run(p, n));\n",
        ),
    ];
    for (head, body) in functions {
        text.push_str(&padded(head, body, 2_400));
    }
    text.push_str(more);
    text
}

const HARNESS_TOML: &str = r#"schema_version = 2

[target]
name = "tool"
files = [
  { path = "src/big.c", include_dirs = ["include"] },
  { path = "src/main.c", include_dirs = ["include"] },
]
configuration = { name = "plain", from = "stated", flags = ["-O2"] }

[oracle]
allowlist = ["cc", "cargo", "rustc", "nm"]

[oracle.whole_program]
args = ["-c"]
"#;

const MAIN: &str = "#include <stdio.h>\n#include <string.h>\n#include \"tool.h\"\n\
    int main(int argc, char **argv)\n{\n    static unsigned char text[65536];\n    \
    const char *name = argc > 1 ? argv[argc - 1] : NULL;\n    \
    FILE *in = name ? fopen(name, \"rb\") : NULL;\n    \
    if (!in) { fprintf(stderr, \"no input\\n\"); return 2; }\n    \
    int n = (int)fread(text, 1, sizeof text, in);\n    fclose(in);\n    \
    printf(\"%d %d %d %d\\n\", sum_bytes(text, n), longest_run(text, n), mixed(text, n), \
    count_calls());\n    return 0;\n}\n";

/// The program, with `settings` as its `[plan]` section.
fn lay_out(root: &Path, settings: &str) {
    for (rel, text) in [
        (
            "harness.toml",
            format!("{HARNESS_TOML}\n[plan]\n{settings}"),
        ),
        (
            "include/tool.h",
            "int count_calls(void);\nint sum_bytes(const unsigned char *p, int n);\n\
             int longest_run(const unsigned char *p, int n);\n\
             int mixed(const unsigned char *p, int n);\n"
                .to_string(),
        ),
        ("src/extra.h", "#define EXTRA 1\n".to_string()),
        ("src/big.c", big("")),
        ("src/main.c", MAIN.to_string()),
    ] {
        common::write(&root.join(rel), &text);
    }
}

fn settings(root: &Path, settings: &str) {
    common::write(
        &root.join("harness.toml"),
        &format!("{HARNESS_TOML}\n[plan]\n{settings}"),
    );
}

const CUT: &str = "cut_files_above_bytes = 10_000\ncut_part_bytes = 5_000\n";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load(root: &Path) -> harness_core::Plan {
    harness_core::Plan::load(&root.join("migration/plan.toml")).expect("plan loads")
}

fn ids(root: &Path) -> Vec<String> {
    load(root).units.iter().map(|u| u.id.clone()).collect()
}

fn part(root: &Path, n: usize) -> std::path::PathBuf {
    root.join(format!("migration/cut/src/big.c/big-{n}.c"))
}

#[test]
fn a_file_over_the_limit_is_cut_into_pieces_and_the_plan_says_so() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files");
    let root = tmp.path();
    lay_out(root, CUT);
    ok(root, &["--adopt", "scan", "--target", "."]);
    let first = plan(root);
    let said = line(&first, "cut into 3 parts");
    let size = big("").len();
    for words in [
        &format!("src/big.c is {},{:03} bytes", size / 1000, size % 1000),
        "above the 10,000 at which a file is cut",
        "The program built from the parts gave the same result as the original on ",
        "input files in 1 way",
        "2 functions that were private to it can now be called between the parts, and 1 variable \
         is shared",
    ] {
        assert!(said.contains(words), "{words:?} is not in: {said}");
    }
    assert_eq!(ids(root), ["u-big-1", "u-big-2", "u-big-3", "u-main"]);

    // The person's file is as it was; the parts say what they are.
    assert_eq!(read(&root.join("src/big.c")), big(""));
    for n in 1..=3 {
        assert!(
            read(&part(root, n)).starts_with(&format!(
                "/* Part {n} of 3 of src/big.c. Made by the harness from that file: do not edit \
                 it. */\n#line 1 \"src/big.c\"\n"
            )),
            "{}",
            read(&part(root, n))
        );
    }
    // Each function has one body in the parts, and one part has it.
    let parts: Vec<String> = (1..=3).map(|n| read(&part(root, n))).collect();
    for head in [
        "int count_calls(void)",
        "int step(int n)",
        "int sum_bytes(const unsigned char *p, int n)",
        "int fold(int a, int b)",
        "int longest_run(const unsigned char *p, int n)",
        "int mixed(const unsigned char *p, int n)",
    ] {
        let body = format!("{head}\n{{");
        let bodies: usize = parts.iter().map(|p| p.matches(&body).count()).sum();
        assert_eq!(bodies, 1, "{head}");
    }

    // The pieces: each records its file, and a call to a part that moves
    // later is a need, never a dependency.
    let held = load(root);
    for n in 1..=3 {
        let unit = held.unit(&format!("u-big-{n}")).unwrap();
        assert_eq!(unit.files, [format!("migration/cut/src/big.c/big-{n}.c")]);
        assert_eq!(unit.cut_from, "src/big.c");
    }
    let order = held.execution_order().expect("an order");
    let at = |id: &str| order.iter().position(|u| u.id == id).unwrap();
    for unit in held.units.iter().filter(|u| !u.cut_from.is_empty()) {
        assert!(unit.depends_on.iter().all(|d| at(d) < at(&unit.id)));
        assert!(unit.needs.iter().all(|d| at(d) > at(&unit.id)));
    }

    // Planned again: nothing is made or run, and the bytes are the same.
    let text = read(&root.join("migration/plan.toml"));
    let again = plan(root);
    assert!(
        again.stdout.contains("plan: no changes (4 units)"),
        "{}",
        again.stdout
    );
    assert!(!again.stdout.contains("building"), "{}", again.stdout);
    assert_eq!(read(&root.join("migration/plan.toml")), text);

    let status = ok(root, &["state", "status", "--target", "."]);
    assert_eq!(
        line(&status, "is cut into"),
        "status: src/big.c is cut into 3 pieces (u-big-1 to u-big-3); 2 functions that were \
         private to it can now be called between them, and 1 variable is shared"
    );

    // A piece's question shows the part, and says that it is one.
    let asked = harness_in(
        root,
        &[
            "gen-driver",
            "u-big-2",
            "--target",
            ".",
            "--provider",
            "external",
            "--model",
            "fixture-model",
        ],
    );
    assert!(
        asked.stderr.contains("awaiting response"),
        "{}{}",
        asked.stdout,
        asked.stderr
    );
    let question = question(root, "u-big-2");
    assert!(
        question.contains("This file is part 2 of 3 of a larger file, `src/big.c`"),
        "{question}"
    );
    assert!(
        question.contains(
            "The other parts may read those types too, so any object of such a type that leaves \
             this part's functions, or is handed to them, is laid out as the C has it"
        ),
        "{question}"
    );
    // The original's text is not shown beside it.
    assert_eq!(
        question
            .matches("int longest_run(const unsigned char *p, int n)\n{")
            .count()
            + question
                .matches("int longest_run(const unsigned char *p, int n)\\n{")
                .count(),
        usize::from(
            read(&part(root, 2)).contains("int longest_run(const unsigned char *p, int n)\n{")
        )
    );

    // A test program of the part links what the part takes from the others,
    // and is measured on the part's own code: never on the copy of `weight`,
    // which is the first part's.
    let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
    let unit = load(root).unit("u-big-2").unwrap().clone();
    let driver = root.join("migration/units/u-big-2/attempts/driver.c");
    common::write(&driver, DRIVER);
    let measured =
        harness_oracle::validate_driver(&ctx, &unit, &driver).expect("the part is measured");
    let failed: Vec<_> = measured.checks.iter().filter(|c| !c.passed).collect();
    assert!(measured.green, "{failed:#?}");
    let bytes = std::fs::read(part(root, 2)).unwrap();
    let all = harness_scan::mutants("big-2.c", &bytes).unwrap();
    let copied = all
        .iter()
        .filter(|m| m.function == "weight" || m.function.is_empty())
        .count();
    assert!(copied > 0);
    assert_eq!(
        measured.mutation.expect("measured").sites as usize,
        all.len() - copied
    );
    std::fs::remove_file(&driver).unwrap();

    // Raising the limit, or turning it off, leaves the cut as it is.
    for limit in [
        "cut_files_above_bytes = 200_000\n",
        "cut_files_above_bytes = 0\n",
    ] {
        settings(root, limit);
        let kept = plan(root);
        assert!(
            kept.stdout.contains("plan: no changes (4 units)"),
            "{}",
            kept.stdout
        );
    }
    settings(root, CUT);

    // Nothing is built from a part someone edited; the plan writes it again.
    let was = read(&part(root, 1));
    common::write(&part(root, 1), &format!("{was}/* mine */\n"));
    let refused = harness_in(
        root,
        &[
            "gen-driver",
            "u-big-2",
            "--target",
            ".",
            "--provider",
            "external",
            "--model",
            "fixture-model",
        ],
    );
    assert_ne!(refused.code, 0);
    assert!(
        refused
            .stderr
            .contains("a part of src/big.c is missing or was changed"),
        "{}",
        refused.stderr
    );
    std::fs::remove_file(part(root, 3)).unwrap();
    line(&plan(root), "the 3 parts of src/big.c were written again");
    assert_eq!(read(&part(root, 1)), was);
}

const DRIVER: &str = "#include <stdio.h>\n#include \"tool.h\"\nint fold(int a, int b);\n\
    int main(void)\n{\n    unsigned char text[200];\n    \
    for (int i = 0; i < 200; i++) text[i] = (unsigned char)(i * 37 + 11);\n    \
    for (int n = 0; n <= 200; n++) printf(\"%d %d\\n\", n, sum_bytes(text, n));\n    \
    for (int a = -5; a < 200; a++)\n        \
    for (int b = 0; b < 40; b++) printf(\"%d\\n\", fold(a * 71111, b));\n    return 0;\n}\n";

/// The text of the one request written for `unit`.
fn question(root: &Path, unit: &str) -> String {
    let dir = root.join(format!("migration/units/{unit}"));
    let mut found = Vec::new();
    let mut folders = vec![dir];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("traces").flatten() {
            let path = entry.path();
            let name = path.to_string_lossy().into_owned();
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".request.json") {
                found.push(read(&path));
            }
        }
    }
    assert!(!found.is_empty(), "no request for {unit}");
    found.join("\n")
}

/// The parts are the same program: what the features and the speed were
/// measured on before the cut is what they are compared with after it.
#[test]
fn a_cut_leaves_the_program_the_one_it_was() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-program");
    let root = tmp.path();
    lay_out(root, "cut_files_above_bytes = 0\n");
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    assert_eq!(ids(root), ["u-big", "u-main"]);
    let program = || {
        let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
        let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).expect("facts");
        harness_core::features::program_digest_now(&ctx, &facts)
    };
    let whole = program();
    assert!(whole.starts_with("blake3:"), "{whole}");

    settings(root, CUT);
    line(
        &plan(root),
        "unit u-big: replaced by u-big-1, u-big-2, u-big-3 (cut apart)",
    );
    assert_eq!(program(), whole);

    // The file itself still counts.
    common::write(&root.join("src/big.c"), &big("int added;\n"));
    assert_ne!(program(), whole);
}

#[test]
fn a_cut_is_made_again_until_someone_works_on_a_part() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-again");
    let root = tmp.path();
    lay_out(root, CUT);
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    let before = read(&part(root, 1));

    // Nobody worked on a part: an edit of the file cuts it again.
    let more = "int added(int n)\n{\n    return n + 1;\n}\n";
    common::write(&root.join("src/big.c"), &big(more));
    let status = ok(root, &["state", "status", "--target", "."]);
    line(&status, "changed since it was cut into 3 parts");
    line(
        &plan(root),
        "src/big.c changed and is cut again, into 3 parts",
    );
    assert!(read(&part(root, 3)).contains("int added(int n)"));
    assert_eq!(read(&part(root, 1)), before, "only the last part is new");

    // So does a header, though the parts read the same.
    common::write(&root.join("src/extra.h"), "#define EXTRA 2\n");
    line(
        &plan(root),
        "src/big.c changed and is cut again, into 3 parts",
    );

    // Someone worked on a part: the file's next change leaves the parts.
    common::write(
        &root.join("migration/units/u-big-1/driver.c"),
        "int main(void) { return 0; }\n",
    );
    let kept = read(&part(root, 3));
    common::write(&root.join("src/big.c"), &big(""));
    ok(root, &["scan", "--target", "."]);
    let said = plan(root);
    let said = line(&said, "they are out of date");
    assert!(
        said.contains("--cut-again src/big.c") && said.contains("Work on them exists"),
        "{said}"
    );
    assert_eq!(read(&part(root, 3)), kept);
    // Until the person says so.
    let again = ok(root, &["plan", "--target", ".", "--cut-again", "src/big.c"]);
    line(&again, "src/big.c changed and is cut again, into 3 parts");
    assert!(!read(&part(root, 3)).contains("int added(int n)"));
    assert_eq!(ids(root), ["u-big-1", "u-big-2", "u-big-3", "u-main"]);
}

/// `full_file_paths` says nothing of cutting: a file that uses `__FILE__` is
/// cut and checked with it on, `harness plan` makes the parts again after an
/// edit and writes a lost one again. A part names its file from the project's
/// root as ever; a whole file has its full path.
#[test]
fn a_file_that_names_itself_is_cut_and_cut_again_with_full_file_paths_on() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-full-paths");
    let root = tmp.path();
    lay_out(root, CUT);
    let config = root.join("harness.toml");
    let text = read(&config)
        .replace("[oracle]\n", "[oracle]\nfull_file_paths = true\n")
        .replace(
            "  { path = \"src/main.c\"",
            "  { path = \"src/spot.c\" },\n  { path = \"src/main.c\"",
        );
    common::write(&config, &text);
    common::write(
        &root.join("src/spot.c"),
        "const char *spot(void)\n{\n    return __FILE__;\n}\n",
    );
    let names_itself = |n: u32| {
        big(&format!(
            "const char *place(int n)\n{{\n    return n > {n} ? __FILE__ : 0;\n}}\n"
        ))
    };
    common::write(&root.join("src/big.c"), &names_itself(1));
    ok(root, &["--adopt", "scan", "--target", "."]);
    let said = plan(root);
    line(
        &said,
        "is cut: cut into 3 parts. The program built from the parts gave the same result",
    );
    let note = "src/big.c uses __FILE__, and its parts name it by its path from the project's \
                folder, also with full_file_paths on. C that needs the full path is not to be \
                cut, and this cut stays: no command takes it back. `[plan] cut_files_above_bytes` \
                in harness.toml, set above";
    line(&said, note);
    // An edit: nothing is built until the parts are made again, and they are.
    common::write(&root.join("src/big.c"), &names_itself(2));
    line(
        &plan(root),
        "src/big.c changed and is cut again, into 3 parts",
    );
    let last = read(&part(root, 3));
    assert!(last.contains("n > 2 ? __FILE__"), "{last}");
    // A lost part is written again, the C as it was.
    std::fs::remove_file(part(root, 3)).expect("lost");
    plan(root);
    assert_eq!(read(&part(root, 3)), last);
    // Parts made with the setting off are made again with it on, too.
    common::write(
        &config,
        &text.replace("full_file_paths = true", "full_file_paths = false"),
    );
    common::write(&root.join("src/big.c"), &names_itself(3));
    assert!(!plan(root).stdout.contains("full_file_paths"));
    common::write(&config, &text);
    common::write(&root.join("src/big.c"), &names_itself(4));
    line(
        &plan(root),
        "src/big.c changed and is cut again, into 3 parts",
    );
    let again = ok(root, &["plan", "--target", ".", "--cut-again", "src/big.c"]);
    assert!(read(&part(root, 3)).contains("n > 4 ? __FILE__"));
    // Said where it was cut, not by every plan after that.
    assert!(
        !again.stdout.contains("full_file_paths"),
        "{}",
        again.stdout
    );

    for unit in ["u-big-3", "u-spot"] {
        let asked = harness_in(
            root,
            &[
                "gen-driver",
                unit,
                "--target",
                ".",
                "--provider",
                "external",
                "--model",
                "fixture-model",
            ],
        );
        assert!(
            asked.stderr.contains("awaiting response")
                || asked.stdout.contains("awaiting response"),
            "{}{}",
            asked.stdout,
            asked.stderr
        );
    }
    let of_part = question(root, "u-big-3");
    assert!(
        of_part.contains("stands for \\\"src/big.c\\\" as the judge compiles the C here"),
        "{of_part}"
    );
    assert!(!of_part.contains("stands for the full path"), "{of_part}");
    let whole = question(root, "u-spot");
    assert!(
        whole.contains("__FILE__ in src/spot.c stands for the full path"),
        "{whole}"
    );
}

#[test]
fn a_file_that_cannot_be_cut_or_was_worked_on_stays_whole() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-whole");
    let root = tmp.path();
    lay_out(root, "cut_files_above_bytes = 0\n");
    ok(root, &["--adopt", "scan", "--target", "."]);
    let off = plan(root);
    assert!(!off.stdout.contains("bytes"), "{}", off.stdout);
    assert_eq!(ids(root), ["u-big", "u-main"]);

    // Too small to be meant.
    settings(root, "cut_files_above_bytes = 9_000\n");
    let refused = harness_in(root, &["plan", "--target", "."]);
    assert_eq!(refused.code, 1);
    assert!(
        refused.stderr.contains("is too small to be meant"),
        "{}",
        refused.stderr
    );

    // A file the cutter refuses: one line, said by every plan, tried once.
    common::write(
        &root.join("src/big.c"),
        &big("int old(a) int a; { return a; }\n"),
    );
    settings(root, CUT);
    ok(root, &["scan", "--target", "."]);
    let first = plan(root);
    let said = line(&first, "and stays one piece").to_string();
    assert!(
        said.contains("it could not be cut: line ") && said.contains("an old-style function"),
        "{said}"
    );
    let second = plan(root);
    assert_eq!(line(&second, "and stays one piece"), said);
    assert!(!second.stdout.contains("building"), "{}", second.stdout);
    assert_eq!(ids(root), ["u-big", "u-main"]);

    // A piece someone worked on stays one, and the plan says so.
    common::write(&root.join("src/big.c"), &big(""));
    let driver = root.join("migration/units/u-big/driver.c");
    common::write(&driver, "int main(void) { return 0; }\n");
    ok(root, &["scan", "--target", "."]);
    let worked = plan(root);
    let said = line(&worked, "and stays one piece");
    assert!(
        said.ends_with("u-big was already worked on as one piece"),
        "{said}"
    );
    assert_eq!(ids(root), ["u-big", "u-main"]);
}

#[test]
fn the_file_holding_the_start_is_never_cut() {
    let tmp = TempDir::new("cut-files-main");
    let root = tmp.path();
    lay_out(root, CUT);
    common::write(
        &root.join("harness.toml"),
        &format!(
            "{}\n[plan]\n{CUT}",
            HARNESS_TOML.replace(
                "  { path = \"src/main.c\", include_dirs = [\"include\"] },\n",
                ""
            )
        ),
    );
    common::write(&root.join("src/big.c"), &big(MAIN));
    ok(root, &["--adopt", "scan", "--target", "."]);
    let said = plan(root);
    let said = line(&said, "and stays one piece");
    assert!(said.ends_with("it holds the program's start"), "{said}");
    assert_eq!(ids(root), ["u-big"]);
}

/// A record that cannot be used stops every command with the way out, and
/// the way out works: the parts someone worked on are made again as they
/// were, and nothing is planned when they cannot be.
#[test]
fn a_lost_record_brings_the_same_parts_back_or_stops_the_plan() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-lost");
    let root = tmp.path();
    lay_out(root, CUT);
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    let units = ids(root);
    let parts: Vec<String> = (1..=3).map(|n| read(&part(root, n))).collect();
    common::write(
        &root.join("migration/units/u-big-2/driver.c"),
        "int main(void) { return 0; }\n",
    );

    let cuts = root.join("migration/cut");
    common::write(&cuts.join("cuts.json"), "{ not a record");
    for args in [&["plan"][..], &["state", "status"], &["scan"]] {
        let refused = harness_in(root, &[args, &["--target", "."]].concat());
        assert_ne!(refused.code, 0);
        assert!(
            refused
                .stderr
                .contains("the record of the C files cut into parts cannot be used")
                && refused
                    .stderr
                    .contains("move that folder away, then run `harness scan`"),
            "{args:?}: {}",
            refused.stderr
        );
    }

    // The way out, with the limit raised since: the work decides, not it.
    let away = root.join("kept-cut");
    std::fs::rename(&cuts, &away).unwrap();
    settings(root, "cut_files_above_bytes = 0\ncut_part_bytes = 5_000\n");
    ok(root, &["scan", "--target", "."]);
    let said = plan(root);
    let said = line(&said, "cut into 3 parts");
    assert!(
        said.contains(
            "src/big.c was cut before, the record of that is gone, and work on its parts exists"
        ) && !said.contains("above the"),
        "{said}"
    );
    assert_eq!(ids(root), units);
    let again: Vec<String> = (1..=3).map(|n| read(&part(root, n))).collect();
    assert_eq!(again, parts);
    assert_eq!(
        read(&root.join("migration/units/u-big-2/driver.c")).len(),
        29
    );

    // The file changed too: the same parts cannot be made, and the plan is
    // left as it is.
    std::fs::rename(&cuts, root.join("kept-cut-2")).unwrap();
    common::write(
        &root.join("src/big.c"),
        &big("int old(a) int a; { return a; }\n"),
    );
    ok(root, &["scan", "--target", "."]);
    let was = read(&root.join("migration/plan.toml"));
    let refused = harness_in(root, &["plan", "--target", "."]);
    assert_ne!(refused.code, 0);
    assert!(
        refused
            .stderr
            .contains("the record of how src/big.c was cut into parts is gone")
            && refused
                .stderr
                .contains("Nothing was planned. Put that folder back as it was; or"),
        "{}",
        refused.stderr
    );
    assert_eq!(read(&root.join("migration/plan.toml")), was);

    // The last way out: the parts given up, their work still on disk.
    assert!(
        refused
            .stderr
            .contains("work on its parts exists (u-big-2), "),
        "{}",
        refused.stderr
    );
    let given_up = was.replace("cut_from = \"src/big.c\"\n", "");
    assert_ne!(given_up, was);
    common::write(&root.join("migration/plan.toml"), &given_up);
    line(&plan(root), "unit u-big: added (pending)");
    assert!(ids(root).contains(&"u-big".to_string()));
    assert!(root.join("migration/units/u-big-2/driver.c").exists());
}

/// A cut nobody worked on goes away without a trace: when the file can no
/// longer be cut, every later plan plans it as one piece, and so it does when
/// the person takes the cut back.
#[test]
fn a_cut_nobody_worked_on_can_be_dropped() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-dropped");
    let root = tmp.path();
    lay_out(root, CUT);
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    let text = || read(&root.join("migration/plan.toml"));
    assert!(text().starts_with("schema_version = 2\n"), "{}", text());
    let again = ["plan", "--target", ".", "--cut-again", "src/big.c"];

    // It cannot be cut any more.
    common::write(
        &root.join("src/big.c"),
        &big("int old(a) int a; { return a; }\n"),
    );
    line(&plan(root), "src/big.c changed and is one piece again: ");
    for args in [&again[..3], &again[..3], &again] {
        let next = ok(root, args);
        let said = line(&next, "and stays one piece");
        assert!(said.contains("an old-style function"), "{said}");
    }
    assert!(text().starts_with("schema_version = 1\n"), "{}", text());
    assert!(!text().contains("cut_from"), "{}", text());
    assert_eq!(
        load(root).unit("u-big").unwrap().status,
        harness_core::UnitStatus::Pending
    );

    // It can again: the same pieces come back.
    common::write(&root.join("src/big.c"), &big(""));
    ok(root, &["scan", "--target", "."]);
    line(&plan(root), "cut into 3 parts");
    let part = |n: usize| load(root).unit(&format!("u-big-{n}")).unwrap().clone();
    assert!((1..=3).all(|n| part(n).status == harness_core::UnitStatus::Pending));
    assert!(text().starts_with("schema_version = 2\n"), "{}", text());

    // Into fewer parts: the last piece is a part of nothing, and a record
    // lost after that is no reason to stop for it.
    settings(
        root,
        "cut_files_above_bytes = 10_000\ncut_part_bytes = 8_000\n",
    );
    line(&ok(root, &again), "into 2 parts");
    assert_eq!(part(3).status, harness_core::UnitStatus::Blocked);
    assert_eq!(part(3).cut_from, "");
    // The plan of a cut file is the plan of today, and so it stays when a
    // person sets one part aside.
    let todays = || {
        let ctx = harness_core::TargetContext::open(root, None).unwrap();
        let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).unwrap();
        harness_core::program::is_todays(&ctx, &facts)
            .err()
            .map(|e| e.to_string())
    };
    assert_eq!(todays(), None);
    let planned = text();
    let at = planned.find("id = \"u-big-1\"").unwrap();
    let aside = planned[at..].replacen("status = \"pending\"", "status = \"blocked\"", 1);
    common::write(
        &root.join("migration/plan.toml"),
        &format!("{}{aside}", &planned[..at]),
    );
    assert_eq!(part(1).status, harness_core::UnitStatus::Blocked);
    assert_eq!(todays(), None);
    common::write(&root.join("migration/plan.toml"), &planned);
    std::fs::rename(root.join("migration/cut"), root.join("kept-cut")).unwrap();
    ok(root, &["scan", "--target", "."]);
    line(
        &plan(root),
        "above the 10,000 at which a file is cut: cut into 2 parts",
    );

    // The person takes the cut back: no work on a part, so the limit holds.
    std::fs::rename(root.join("migration/cut"), root.join("kept-cut-2")).unwrap();
    settings(root, "cut_files_above_bytes = 0\n");
    ok(root, &["scan", "--target", "."]);
    for _ in 0..2 {
        let whole = plan(root);
        assert!(!whole.stdout.contains("cut into"), "{}", whole.stdout);
        assert!(!root.join("migration/cut").exists());
    }
    assert!(text().starts_with("schema_version = 1\n"), "{}", text());
    assert_eq!(
        load(root).unit("u-big").unwrap().status,
        harness_core::UnitStatus::Pending
    );
}

/// A private name another file of the program has too: the parts give the
/// function the built name, and the plan, the calls and the question know it
/// by that one, never as the other file's.
#[test]
fn a_private_name_that_is_taken_reaches_the_plan_under_its_built_name() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-renamed");
    let root = tmp.path();
    lay_out(root, CUT);
    let listed = "  { path = \"src/main.c\", include_dirs = [\"include\"] },\n";
    let toml = read(&root.join("harness.toml")).replace(
        listed,
        &format!(
            "{listed}{}{}",
            listed.replace("main.c", "other.c"),
            listed.replace("main.c", "user.c")
        ),
    );
    common::write(&root.join("harness.toml"), &toml);
    common::write(
        &root.join("src/other.c"),
        "int calls;\nint step(int n)\n{\n    return n - calls;\n}\n",
    );
    common::write(
        &root.join("src/user.c"),
        "int step(int n);\nint user(int n)\n{\n    return step(n) + 2;\n}\n",
    );
    ok(root, &["--adopt", "scan", "--target", "."]);
    line(&plan(root), "cut into 3 parts");

    let held = load(root);
    let holder = |name: &str| -> Vec<&str> {
        held.units
            .iter()
            .filter(|u| u.symbols.iter().chain(&u.variables).any(|s| s == name))
            .map(|u| u.id.as_str())
            .collect()
    };
    assert_eq!(holder("step"), ["u-other"]);
    assert_eq!(holder("calls"), ["u-other"]);
    assert_eq!(holder("big__step"), ["u-big-1"]);
    assert_eq!(holder("big__calls"), ["u-big-1"]);
    let first = held.unit("u-big-1").unwrap();
    assert!(
        first.interface.iter().any(|l| l == "int big__step(int n)")
            || first
                .interface
                .iter()
                .any(|l| l.contains("big__step(int n)")),
        "{:?}",
        first.interface
    );
    // Each caller depends on the one it calls.
    assert_eq!(held.unit("u-user").unwrap().depends_on, ["u-other"]);
    let caller = held.unit("u-big-2").unwrap();
    assert!(!caller.depends_on.iter().any(|d| d == "u-other"));
    assert!(
        caller
            .depends_on
            .iter()
            .chain(&caller.needs)
            .any(|d| d == "u-big-1"),
        "{caller:?}"
    );

    let asked = harness_in(
        root,
        &[
            "gen-driver",
            "u-big-1",
            "--target",
            ".",
            "--provider",
            "external",
            "--model",
            "fixture-model",
        ],
    );
    assert!(
        asked.stderr.contains("awaiting response"),
        "{}",
        asked.stderr
    );
    let question = question(root, "u-big-1");
    assert!(
        question.contains("`calls` is `big__calls`, `step` is `big__step`"),
        "{question}"
    );
    // A test program that calls it by its built name is measured.
    let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
    let driver = root.join("migration/units/u-big-1/attempts/driver.c");
    common::write(
        &driver,
        "#include <stdio.h>\n#include \"tool.h\"\nint big__step(int n);\n\
         int main(void)\n{\n    \
         for (int n = 0; n < 300; n++) printf(\"%d %d\\n\", big__step(n), count_calls());\n    \
         return 0;\n}\n",
    );
    let measured =
        harness_oracle::validate_driver(&ctx, first, &driver).expect("the part is measured");
    let failed: Vec<_> = measured.checks.iter().filter(|c| !c.passed).collect();
    assert!(measured.green, "{failed:#?}");

    // One that never looks at what it gives back is refused, the missed bugs
    // under the name the plan has: a bug in a function the piece does not
    // answer for would be let through.
    let weak = read(&driver).replace(
        "big__step(n), count_calls()",
        "big__step(n) > -1000, count_calls() > -9",
    );
    common::write(&driver, &weak);
    let measured =
        harness_oracle::validate_driver(&ctx, first, &driver).expect("the part is measured");
    assert!(!measured.green);
    let checks = format!("{:#?}", measured.checks);
    let missed = measured.mutation.expect(&checks).survivors;
    assert!(
        !missed.is_empty() && missed.iter().all(|m| m.function != "step"),
        "{missed:?}"
    );
    assert!(
        missed.iter().any(|m| m.function == "big__step"),
        "{missed:?}"
    );

    // What each feature runs is known by that name too.
    common::write(
        &root.join("migration/features/features.toml"),
        "schema_version = 1\n\n[[feature]]\nid = \"sum\"\nname = \"Add up\"\n\n\
         [[scenario]]\nfeature = \"sum\"\nid = \"plain\"\nargs = [\"{input}\"]\n\
         input = \"sample:text\"\n",
    );
    ok(root, &["features", "map", "--target", "."]);
    let map = read(&root.join("migration/features/map.json"));
    assert!(
        map.contains("\"big__step\"") && !map.contains("\"step\","),
        "{map}"
    );
}

/// What `--cut-again` is told when there is nothing to cut.
#[test]
fn asking_for_a_new_cut_is_always_answered() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-asked");
    let root = tmp.path();
    lay_out(root, "cut_files_above_bytes = 200_000\n");
    ok(root, &["--adopt", "scan", "--target", "."]);
    let again = |root: &Path| ok(root, &["plan", "--target", ".", "--cut-again", "src/big.c"]);
    let said = again(root);
    let said = line(&said, "src/big.c is not cut");
    assert!(
        said.contains("only a file above 200,000 is") && said.contains("cut_files_above_bytes"),
        "{said}"
    );
    settings(root, "cut_files_above_bytes = 0\n");
    line(&again(root), "means that no file is");

    // A piece somebody only set aside was not worked on.
    settings(root, CUT);
    let path = root.join("migration/plan.toml");
    let text = read(&path);
    common::write(
        &path,
        &text.replacen("status = \"pending\"", "status = \"blocked\"", 1),
    );
    assert!(
        read(&path).contains("id = \"u-big\"\nstatus = \"blocked\""),
        "{text}"
    );
    let said = plan(root);
    let said = line(&said, "and stays one piece");
    assert!(
        said.ends_with(
            "u-big is set aside in the plan (`blocked`); make it `pending` in plan.toml to have \
             its file cut"
        ),
        "{said}"
    );
}

/// The program with a third file, `src/top.c`, whose one function calls two
/// of the large file's, and a Rust for it verified here with the large file
/// whole and in C.
fn with_a_verified_caller(root: &Path) {
    lay_out(root, "cut_files_above_bytes = 0\n");
    let listed = "  { path = \"src/main.c\", include_dirs = [\"include\"] },\n";
    let toml = read(&root.join("harness.toml")).replace(
        listed,
        &format!("{listed}{}", listed.replace("main.c", "top.c")),
    );
    common::write(&root.join("harness.toml"), &toml);
    let header = read(&root.join("include/tool.h"));
    common::write(
        &root.join("include/tool.h"),
        &format!("{header}int top(const unsigned char *p, int n);\n"),
    );
    common::write(
        &root.join("src/top.c"),
        "#include \"tool.h\"\nint top(const unsigned char *p, int n)\n{\n    \
         return sum_bytes(p, n) + longest_run(p, n);\n}\n",
    );
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    assert_eq!(ids(root), ["u-big", "u-main", "u-top"]);
    let unit = root.join("migration/units/u-top");
    common::write(
        &unit.join("driver.c"),
        "#include <stdio.h>\n#include \"tool.h\"\nint main(void)\n{\n    \
         unsigned char text[200];\n    \
         for (int i = 0; i < 200; i++) text[i] = (unsigned char)(i / 3);\n    \
         for (int n = 0; n <= 200; n++) printf(\"%d\\n\", top(text, n));\n    return 0;\n}\n",
    );
    common::write(
        &unit.join("top_rs/Cargo.toml"),
        "[package]\nname = \"top_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n[profile.release]\npanic = \
         \"abort\"\n",
    );
    common::write(&unit.join("top_rs/src/lib.rs"), TOP_RS);
    let path = root.join("migration/plan.toml");
    // `u-top` is the plan's last block.
    let text = read(&path);
    common::write(
        &path,
        &format!(
            "{text}\n[unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-top/driver.c\"\nrust_crate = \"top_rs\"\n\
             replaces = [\"src/top.c\"]\n"
        ),
    );
    ok(root, &["verify", "u-top", "--target", "."]);
}

const TOP_RS: &str = "extern \"C\" {\n    fn sum_bytes(p: *const u8, n: i32) -> i32;\n    \
    fn longest_run(p: *const u8, n: i32) -> i32;\n}\n\n\
    /// # Safety\n/// `p` points at `n` bytes.\n#[no_mangle]\n\
    pub unsafe extern \"C\" fn top(p: *const u8, n: i32) -> i32 {\n    \
    sum_bytes(p, n).wrapping_add(longest_run(p, n))\n}\n";

/// The words of `unit`'s line of `state status`, after its verdict's colour.
fn verdict_of(root: &Path, unit: &str) -> String {
    let status = ok(root, &["state", "status", "--target", "."]);
    let said = line(&status, &format!("status: {unit} ["));
    said.split("verdict=").nth(1).expect(said).to_string()
}

/// Whether a check of `u-top`'s test program made with the large file whole
/// (`recorded`) counts today, by the one answer every command reads. The
/// record is there for the question only.
fn a_test_check_stands(root: &Path, recorded: &[harness_core::deps::Dependency]) -> bool {
    use harness_core::test_program::{check_now, Now, TestProgramState};
    let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
    let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).expect("facts");
    let unit = load(root).unit("u-top").unwrap().clone();
    let plan = load(root);
    let lookup = harness_core::deps::Lookup::new(&plan);
    let now = Now::read(&ctx, &facts, &lookup, &unit).expect("reads");
    let ledger = harness_core::ledger::Ledger::of(&ctx);
    let path = ledger.driver_validation_path("u-top");
    harness_core::driver::DriverValidation::new(
        "u-top",
        harness_core::driver::DriverValidationInputs {
            unit_source: now.unit_source.clone(),
            driver: now.driver.clone(),
            toolchain: Vec::new(),
            dependencies: recorded.to_vec(),
        },
        harness_core::config::DriverPolicy {
            max_mutants: 24,
            min_kill_permille: 600,
        },
        vec![harness_core::verdict::Check {
            name: "mutation".into(),
            passed: true,
            detail: String::new(),
        }],
        Some(harness_core::driver::MutationStats {
            sites: 1,
            ..Default::default()
        }),
    )
    .store(&path)
    .expect("stored");
    let check = check_now(&ctx, &ledger, &facts, &lookup, &unit).expect("answers");
    std::fs::remove_file(&path).expect("taken away again");
    let stands = check.state == TestProgramState::Ready;
    if !stands {
        let why = check.out_of_date.expect("says why").why;
        assert!(
            why.starts_with("the pieces it is linked with changed since it was checked"),
            "{why}"
        );
    }
    stands
}

/// A verdict made with the file whole stands for its parts only as long as
/// the file is the one it was made with: an edit puts the caller out of date,
/// before the next plan and after it, and a re-check clears it.
#[test]
fn an_edit_of_a_cut_file_puts_what_was_judged_with_it_out_of_date() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-caller");
    let root = tmp.path();
    with_a_verified_caller(root);
    assert_eq!(verdict_of(root, "u-top"), "green (fresh)");
    let recorded = {
        let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
        let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).expect("facts");
        let unit = load(root).unit("u-top").unwrap().clone();
        let stand = harness_core::deps::Stand::OriginalC;
        harness_core::deps::now_or_none(&ctx, &facts, &unit, stand).expect("what it calls")
    };
    assert_eq!(recorded.len(), 1, "{recorded:?}");

    // The cut alone changes nothing for it.
    let toml = read(&root.join("harness.toml"));
    common::write(
        &root.join("harness.toml"),
        &toml.replace("cut_files_above_bytes = 0\n", CUT),
    );
    line(
        &plan(root),
        "unit u-big: replaced by u-big-1, u-big-2, u-big-3",
    );
    assert_eq!(verdict_of(root, "u-top"), "green (fresh)");
    assert!(a_test_check_stands(root, &recorded));

    // A comment is enough: the C it was judged with is no more.
    let was = read(&root.join("src/big.c"));
    common::write(&root.join("src/big.c"), &format!("{was}/* later */\n"));
    let stale = "green (out of date: a piece it is checked with changed";
    let before = verdict_of(root, "u-top");
    assert!(before.starts_with(stale), "before the next plan: {before}");
    assert!(!a_test_check_stands(root, &recorded));
    line(
        &plan(root),
        "src/big.c changed and is cut again, into 3 parts",
    );
    let after = verdict_of(root, "u-top");
    assert!(after.starts_with(stale), "after the next plan: {after}");
    assert!(!a_test_check_stands(root, &recorded));

    // `verify --behind` takes it, and the check made with the parts counts.
    let again = ok(root, &["verify", "--behind", "--target", "."]);
    line(&again, "u-top GREEN");
    assert_eq!(verdict_of(root, "u-top"), "green (fresh)");
}

/// A yes is one piece's: when the file it was said for is cut, each part
/// that does the same asks for itself, and the plan says that the earlier yes
/// went with the piece. A part's own yes stays with it when the file is cut
/// again, and the file as one piece again asks again.
#[test]
fn a_yes_to_a_file_does_not_reach_its_parts() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-yes");
    let root = tmp.path();
    lay_out(root, "cut_files_above_bytes = 0\n");
    let header = read(&root.join("include/tool.h"));
    common::write(
        &root.join("include/tool.h"),
        &format!("#include <signal.h>\n{header}void quiet(void);\n"),
    );
    let quiet = "void quiet(void)\n{\n    signal(SIGINT, SIG_IGN);\n}\n";
    common::write(&root.join("src/big.c"), &big(quiet));
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    ok(
        root,
        &["allow", "u-big", "signals", "--yes", "--target", "."],
    );
    // What `harness allow` lists: one line a piece that asks, or was allowed.
    let list = || ok(root, &["allow", "--target", "."]).stdout;
    let allowed = |id: &str| {
        format!(
            "allow: {id}: handles signals (signal), which you allowed: no test sends a signal, \
             so what happens when one arrives in the middle of its work is not compared\n"
        )
    };
    let asks = |id: &str| {
        format!(
            "allow: {id}: no test ever sends a signal; its C says what happens when a signal \
             arrives, or raises one (signal): it stays in C until you allow it, with `harness \
             allow {id} signals`\n"
        )
    };
    assert_eq!(list(), allowed("u-big"));

    settings(root, CUT);
    line(
        &plan(root),
        "unit u-big: the yes it had (signals) was for its C as one piece and went with it. A \
         piece cut out of it whose C does that stays in C until you allow it too",
    );
    assert_eq!(list(), asks("u-big-3"));
    let refused = harness_in(
        root,
        &[
            "gen-driver",
            "u-big-3",
            "--provider=external",
            "--target",
            ".",
        ],
    );
    assert_eq!(refused.code, 1, "{}", refused.stdout);
    assert!(
        refused
            .stderr
            .contains("u-big-3 stays in C until you allow what its C does"),
        "{}",
        refused.stderr
    );
    ok(
        root,
        &["allow", "u-big-3", "signals", "--yes", "--target", "."],
    );
    assert_eq!(list(), allowed("u-big-3"));

    // Cut again at the same places, then at others: the yes is the piece's,
    // and gives only what that piece's C does.
    ok(root, &["plan", "--cut-again", "src/big.c", "--target", "."]);
    assert_eq!(list(), allowed("u-big-3"));
    settings(
        root,
        "cut_files_above_bytes = 10_000\ncut_part_bytes = 8_000\n",
    );
    ok(root, &["plan", "--cut-again", "src/big.c", "--target", "."]);
    assert_eq!(list(), asks("u-big-2"));

    // Whole again (the person takes the cut back): one piece again, so it
    // asks, and the parts' pieces ask nothing.
    std::fs::rename(root.join("migration/cut"), root.join("kept-cut")).unwrap();
    settings(root, "cut_files_above_bytes = 0\n");
    ok(root, &["scan", "--target", "."]);
    plan(root);
    assert_eq!(list(), asks("u-big"));
}

/// The program with two functions that handle signals: `fold`, which the cut
/// puts in the second part, and `quiet`, in the third. `quiet` calls `also`.
fn lay_out_signals(root: &Path, plan: &str, also: &str) -> String {
    lay_out(root, plan);
    let header = read(&root.join("include/tool.h"));
    common::write(
        &root.join("include/tool.h"),
        &format!("#include <signal.h>\n{header}void quiet(void);\n"),
    );
    let quiet = format!("void quiet(void)\n{{\n    signal(SIGINT, SIG_IGN);\n{also}}}\n");
    let was = "    calls++;\n    return (a * 31";
    let text = big(&quiet);
    assert!(text.contains(was), "{text}");
    let text = text.replace(
        was,
        "    calls++;\n    signal(SIGTERM, SIG_DFL);\n    return (a * 31",
    );
    common::write(&root.join("src/big.c"), &text);
    text
}

/// A yes to a part is for the text the part had: a new cut that moves a
/// function the person was never asked about into it takes the yes away,
/// from the plan and from this computer's record, and says so. One that
/// leaves the part's text alone keeps it, wherever its lines moved to.
#[test]
fn a_new_cut_that_changes_a_part_takes_its_yes_away() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-yes-moves");
    let root = tmp.path();
    let text = lay_out_signals(root, CUT, "");
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    let list = || ok(root, &["allow", "--target", "."]).stdout;
    let who = |words: &str| -> Vec<String> {
        (list().lines().filter(|l| l.contains(words)))
            .map(|l| l.split(": ").nth(1).unwrap().to_string())
            .collect()
    };
    let (asks, allowed) = ("until you allow it", "which you allowed");
    assert_eq!(who(asks), ["u-big-2", "u-big-3"]);
    ok(
        root,
        &["allow", "u-big-3", "signals", "--yes", "--target", "."],
    );
    assert_eq!(who(asks), ["u-big-2"]);
    assert_eq!(who(allowed), ["u-big-3"]);
    let recorded = || {
        let plan = root.join("migration/plan.toml");
        harness_core::adopt::said_here(&plan, &load(root).units)
    };
    let signals = harness_core::allowed::Permission::Signals;
    assert_eq!(recorded(), [("u-big-3".to_string(), signals, Ok(()))]);

    // The first part grows by a line: the third stands lower in the file,
    // and says what it said.
    let was = read(&part(root, 3));
    let longer = text.replace(
        "    return calls;\n",
        "    int now = calls;\n    return now;\n",
    );
    assert_ne!(longer, text);
    common::write(&root.join("src/big.c"), &longer);
    let again = plan(root);
    line(&again, "src/big.c changed and is cut again, into 3 parts");
    assert_ne!(read(&part(root, 3)), was);
    assert!(!again.stdout.contains("the yes it had"), "{}", again.stdout);
    assert_eq!(who(asks), ["u-big-2"]);
    assert_eq!(who(allowed), ["u-big-3"]);

    // It grows by a function's size: `fold`, which was in the second part
    // and was never allowed anything, is in the third now.
    let padded = longer.replacen("    /* x", &format!("    /* {}x", "x".repeat(2_400)), 1);
    common::write(&root.join("src/big.c"), &padded);
    let body = "int fold(int a, int b)\n{";
    assert!(!read(&part(root, 3)).contains(body));
    let moved = plan(root);
    assert!(
        read(&part(root, 3)).contains(body),
        "{}{}",
        moved.stdout,
        read(&part(root, 3))
    );
    line(
        &moved,
        "unit u-big-3: the yes it had (signals) was for its C as it was then, and its C is \
         another now that its file was cut again. It stays in C until you allow it too",
    );
    assert!(who(asks).contains(&"u-big-3".to_string()), "{}", list());
    assert_eq!(who(allowed), Vec::<String>::new());
    assert!(!read(&root.join("migration/plan.toml")).contains("allowed"));
    assert_eq!(recorded(), []);
    // Said once: the next plan has nothing to say of it. The old text back
    // brings no yes back.
    assert!(!plan(root).stdout.contains("the yes it had"));
    common::write(&root.join("src/big.c"), &text);
    plan(root);
    assert_eq!(read(&part(root, 3)), was);
    assert_eq!(who(asks), ["u-big-2", "u-big-3"]);
}

/// A piece that is a part of a cut file and may handle signals, whose C
/// calls a file that was cut after its test program was checked. Two rules
/// say whether that check still stands: the cut's (the parts are the file it
/// was linked with) and the yes's (its signals were looked at). Each can say
/// no by itself, and neither answers for the other.
#[test]
fn a_part_that_needed_a_yes_is_held_to_the_cut_and_to_the_yes() {
    use harness_core::deps::{self, Stand};
    use harness_core::driver::{DriverValidation, DriverValidationInputs, SIGNALS_TOOLCHAIN_ENTRY};
    use harness_core::grants::cannot_move_refusal;
    use harness_core::test_program::Now;
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-yes-and-cut");
    let root = tmp.path();
    let first = "cut_files_above_bytes = 13_000\ncut_part_bytes = 5_000\n";
    lay_out_signals(root, first, "    wide_a(1);\n");
    let header = read(&root.join("include/tool.h"));
    let wide = |b: &str| -> String {
        let heads = [
            "int wide_a(int n)",
            "int wide_b(int n)",
            "int wide_c(int n)",
        ];
        let bodies = ["    return n + wide_b(n);\n", b, "    return n * 3;\n"];
        let functions = (heads.iter().zip(bodies)).map(|(head, body)| padded(head, body, 3_700));
        format!("#include \"tool.h\"\n{}", functions.collect::<String>())
    };
    let b = "    return n - wide_c(n);\n";
    common::write(
        &root.join("include/tool.h"),
        &format!("{header}int wide_a(int n);\nint wide_b(int n);\nint wide_c(int n);\n"),
    );
    common::write(&root.join("src/wide.c"), &wide(b));
    let listed = "  { path = \"src/main.c\", include_dirs = [\"include\"] },\n";
    let settle = |limit: &str| {
        settings(root, limit);
        let toml = read(&root.join("harness.toml"));
        let both = format!("{listed}{}", listed.replace("main.c", "wide.c"));
        common::write(&root.join("harness.toml"), &toml.replace(listed, &both));
    };
    settle(first);
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    let units = ids(root);
    assert!(units.contains(&"u-big-3".to_string()), "{units:?}");
    assert!(units.contains(&"u-wide".to_string()), "{units:?}");
    let allow = |more: &str| {
        ok(
            root,
            &["allow", "u-big-3", "signals", more, "--target", "."],
        )
    };
    allow("--yes");

    // Checked now, its signals looked at (`looked`) or not.
    let open = || {
        let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
        let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).expect("facts");
        (ctx, facts, load(root).unit("u-big-3").unwrap().clone())
    };
    let (ctx, facts, unit) = open();
    assert_eq!(unit.cut_from, "src/big.c");
    let linked = deps::now_or_none(&ctx, &facts, &unit, Stand::OriginalC).expect("pieces");
    assert!(linked.iter().any(|d| d.unit == "u-wide"), "{linked:?}");
    let record = |looked: bool| {
        let check = harness_core::verdict::Check {
            name: "driver-build".into(),
            passed: true,
            detail: "ok".into(),
        };
        let inputs = DriverValidationInputs {
            unit_source: unit.source_hash.clone(),
            driver: "blake3:driver".into(),
            toolchain: (looked.then_some(SIGNALS_TOOLCHAIN_ENTRY).into_iter())
                .chain([harness_core::memory_checker::COMPARED_ENTRY])
                .map(str::to_string)
                .collect(),
            dependencies: linked.clone(),
        };
        let policy = harness_core::config::DriverPolicy {
            max_mutants: 1,
            min_kill_permille: 0,
        };
        DriverValidation::new("u-big-3", inputs, policy, vec![check], None)
    };
    // As every reader of such a record asks.
    let fresh = |looked: bool| {
        let (ctx, facts, unit) = open();
        let plan = load(root);
        let lookup = deps::Lookup::new(&plan);
        let now = Now::read(&ctx, &facts, &lookup, &unit).expect("reads");
        let mut recorded = record(looked);
        recorded.inputs.driver = now.driver.clone();
        now.describes(&recorded)
    };
    assert!(fresh(true));
    assert!(!fresh(false), "its signals were never looked at");

    // The file it calls is cut: the parts are that file, so the check
    // stands; and that says nothing of its signals.
    settle(CUT);
    ok(root, &["scan", "--target", "."]);
    plan(root);
    let units = ids(root);
    assert!(units.contains(&"u-wide-1".to_string()), "{units:?}");
    assert!(!units.contains(&"u-wide".to_string()), "{units:?}");
    let now = deps::now_or_none(&open().0, &open().1, &open().2, Stand::OriginalC);
    assert_ne!(now, Some(linked.clone()));
    assert!(fresh(true));
    assert!(!fresh(false), "the cut does not answer for its signals");

    // That file changes: nothing was checked with what it says now, and
    // having looked at the signals does not answer for that.
    common::write(
        &root.join("src/wide.c"),
        &wide("    return n - 2 * wide_c(n);\n"),
    );
    ok(root, &["scan", "--target", "."]);
    plan(root);
    assert!(!fresh(true), "the yes does not answer for the cut");
    assert!(!fresh(false));

    // The yes taken back: nothing is asked of the record any more, and the
    // piece waits all the same.
    allow("--take-back");
    let (_, facts, unit) = open();
    let why = cannot_move_refusal(&facts, &unit).expect("it waits");
    assert!(
        why.starts_with("u-big-3 stays in C until you allow"),
        "{why}"
    );
}

/// A `verify --behind` that leaves something to do: never exit 0.
fn not_clean(root: &Path, args: &[&str]) -> Run {
    let r = harness_in(root, args);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    r
}

/// A recorded check of `u-top`'s test program, made on the project as it is.
fn a_check_on_record(root: &Path) {
    use harness_core::driver::{DriverValidation, DriverValidationInputs, MutationStats};
    let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
    let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).expect("facts");
    let plan = load(root);
    let lookup = harness_core::deps::Lookup::new(&plan);
    let unit = plan.unit("u-top").unwrap();
    let now = harness_core::test_program::Now::read(&ctx, &facts, &lookup, unit).expect("read");
    let dir = root.join("migration/units/u-top");
    std::fs::create_dir_all(dir.join("driver-attempts")).expect("made by the harness");
    DriverValidation::new(
        "u-top",
        DriverValidationInputs {
            unit_source: now.unit_source.clone(),
            driver: now.driver.clone(),
            toolchain: Vec::new(),
            dependencies: now.dependencies.clone().expect("what it is linked with"),
        },
        harness_core::config::DriverPolicy {
            max_mutants: 24,
            min_kill_permille: 600,
        },
        vec![harness_core::verdict::Check {
            name: "mutation".into(),
            passed: true,
            detail: String::new(),
        }],
        Some(MutationStats {
            sites: 9,
            ..MutationStats::default()
        }),
    )
    .store(&dir.join("driver-validation.json"))
    .expect("stored");
}

/// What is said of a piece judged with a file since cut, by the status line
/// and by `verify --behind`: nothing while the file is the one it was judged
/// with, and then the file by its name, never its parts one by one. Holds
/// for the plan's version 1, before the cut, and 2, after it.
#[test]
fn a_piece_judged_with_a_file_since_cut_names_the_file() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-words");
    let root = tmp.path();
    with_a_verified_caller(root);
    a_check_on_record(root);
    let version = |n: u32| {
        let text = read(&root.join("migration/plan.toml"));
        assert!(
            text.starts_with(&format!("schema_version = {n}\n")),
            "{text}"
        );
    };
    version(1);
    assert_eq!(verdict_of(root, "u-top"), "green (fresh)");
    let toml = read(&root.join("harness.toml"));
    common::write(
        &root.join("harness.toml"),
        &toml.replace("cut_files_above_bytes = 0\n", CUT),
    );
    plan(root);
    version(2);
    // Neither the verdict nor the test program's check is out of date.
    assert_eq!(verdict_of(root, "u-top"), "green (fresh)");

    // Another piece changed beside it: that one is named, not the parts.
    let named = |recorded: &[harness_core::deps::Dependency]| {
        let ctx = harness_core::config::TargetContext::open(root, None).expect("opens");
        let facts = harness_core::Facts::load(&root.join("migration/facts.jsonl")).expect("facts");
        let plan = load(root);
        let lookup = harness_core::deps::Lookup::new(&plan);
        let stand = harness_core::deps::Stand::OriginalC;
        let unit = plan.unit("u-top").unwrap();
        let now = harness_core::deps::now_or_none_in(&ctx, &facts, &lookup, unit, stand);
        harness_core::deps::changed_since(&ctx, &facts, &lookup, stand, now.as_deref(), recorded)
    };
    let recorded = |unit: &str| {
        let path = root.join("migration/units/u-top/driver-validation.json");
        let made = harness_core::driver::DriverValidation::load(&path).expect("the record");
        let mut recorded = made.inputs.dependencies;
        assert_eq!(recorded.len(), 1);
        if !unit.is_empty() {
            let mut other = recorded[0].clone();
            other.unit = unit.into();
            other.digest = "blake3:before".into();
            recorded.push(other);
        }
        recorded
    };
    assert_eq!(named(&recorded("")), [""; 0]);
    assert_eq!(named(&recorded("u-main")), ["u-main"]);

    // The file changed: it is named, by the status line and before the cut
    // is made again by nobody but the plan.
    let was = read(&root.join("src/big.c"));
    common::write(&root.join("src/big.c"), &format!("{was}/* later */\n"));
    let file = "src/big.c now cut into u-big-1 to u-big-3";
    let said = verdict_of(root, "u-top");
    let words = format!(
        "green (out of date: a piece it is checked with changed ({file})) \
         test-program=out-of-date(the pieces it is linked with changed since it was checked: \
         {file}; measure it again: `harness gen-driver u-top --measure-again`)"
    );
    assert!(said.starts_with(&words), "{said}");
    let refused = harness_in(root, &["verify", "--behind", "--target", "."]);
    assert_ne!(refused.code, 0);
    assert!(
        refused
            .stderr
            .contains("src/big.c, or something it is compiled with, changed since it")
            && !refused.stdout.contains("taken because"),
        "{}{}",
        refused.stdout,
        refused.stderr
    );
    plan(root);
    assert!(verdict_of(root, "u-top").starts_with(&words));
    let again = not_clean(root, &["verify", "--behind", "--target", "."]);
    line(
        &again,
        &format!("verify: taken because a piece it is checked with changed ({file})"),
    );
    line(
        &again,
        "verify: u-top still needs this: its test program is out of date: the pieces",
    );
    line(&again, "u-top GREEN");

    // Judged with the parts by now: a change of the file is one of them all.
    common::write(&root.join("src/big.c"), &was);
    let said = verdict_of(root, "u-top");
    assert!(
        said.contains("a piece it is checked with changed (all 3 parts of src/big.c)"),
        "{said}"
    );
}

/// A piece whose C is a part says so when the part is out of date, with what
/// helps: the plan alone while nobody worked on the parts, else the person's
/// word. The person never edited "its C".
#[test]
fn a_part_out_of_date_says_what_happened_and_what_helps() {
    if harness_oracle::sandbox_mode() == "none" {
        return;
    }
    let tmp = TempDir::new("cut-files-part-words");
    let root = tmp.path();
    lay_out(root, CUT);
    ok(root, &["--adopt", "scan", "--target", "."]);
    plan(root);
    let asks = |unit: &str| {
        let said = verdict_of(root, unit);
        said.split_once("  << ").map(|(_, asks)| asks.to_string())
    };
    assert_eq!(asks("u-big-1"), None);
    let was = read(&root.join("src/big.c"));
    let edit = || common::write(&root.join("src/big.c"), &format!("{was}/* later */\n"));
    let changed = "its C is a part of src/big.c, and that file changed since it was cut: ";
    edit();
    assert_eq!(
        asks("u-big-1").as_deref(),
        Some(format!("{changed}`harness plan` cuts it as it is now").as_str())
    );
    plan(root);
    assert_eq!(asks("u-big-1"), None);

    // Someone worked on one of them, and calls it done.
    let was = read(&root.join("src/big.c"));
    let path = root.join("migration/plan.toml");
    let text = read(&path);
    let at = text.find("id = \"u-big-2\"").expect("the piece");
    let status = at + text[at..].find("\"pending\"").expect("its status");
    common::write(
        &path,
        &format!("{}\"verified\"{}", &text[..status], &text[status + 9..]),
    );
    common::write(&root.join("src/big.c"), &was.replace("n > 100", "n > 90"));
    let kept = format!(
        "{changed}put it back as it was, or `harness plan --cut-again src/big.c` cuts it as it is \
         now"
    );
    for unit in ["u-big-1", "u-big-2"] {
        assert_eq!(asks(unit).as_deref(), Some(kept.as_str()), "{unit}");
    }
    // A plan before the scan stops at the scan, and what became of the parts
    // is said all the same.
    let early = harness_in(root, &["plan", "--target", "."]);
    assert_eq!(early.code, 1, "{}{}", early.stdout, early.stderr);
    line(&early, "Work on them exists, so they are not replaced");
    assert!(early.stderr.contains("harness scan"), "{}", early.stderr);
    // A list changes nothing, so it is given, with what is in the way first.
    let list = ok(root, &["run", "--list", "--target", "."]);
    assert!(
        list.stdout.starts_with(
            "run: nothing would be run yet: src/big.c, or something it is compiled with, changed \
             since it was cut into 3 parts"
        ) && list.stdout.contains(&format!(
            "run: left out: u-big-1 — needs attention first: {kept}"
        )),
        "{}",
        list.stdout
    );
    // A scan and the plan leave them, and the words are still true.
    ok(root, &["scan", "--target", "."]);
    line(&plan(root), "Work on them exists, so they are not replaced");
    assert_eq!(asks("u-big-2").as_deref(), Some(kept.as_str()));
    let behind = not_clean(root, &["verify", "--behind", "--target", "."]);
    line(
        &behind,
        "verify: 1 piece in Rust needs something else first:",
    );
    line(&behind, &format!("verify:   u-big-2 — {kept}"));
    let run = harness_in(root, &["run", "--target", "."]);
    assert_ne!(run.code, 0);
    assert!(
        run.stderr.contains("changed since it was cut into 3 parts"),
        "{}{}",
        run.stdout,
        run.stderr
    );

    // Only a header changed: the plan takes the parts again, work on them or
    // not, and the words say so, the scan first while it is out of date.
    common::write(&root.join("src/big.c"), &was);
    ok(root, &["scan", "--target", "."]);
    let header = root.join("include/tool.h");
    let said = read(&header);
    common::write(&header, &format!("{said}/* later */\n"));
    let around = "its C is a part of src/big.c, and a header that file reads, or a setting it is \
                  compiled with, changed since it was cut: ";
    let again = "`harness plan` takes the parts again if they come out the same, and says what to \
                 do if they do not";
    assert_eq!(
        asks("u-big-1").as_deref(),
        Some(format!("{around}run `harness scan` first; then {again}").as_str())
    );
    ok(root, &["scan", "--target", "."]);
    assert_eq!(
        asks("u-big-1").as_deref(),
        Some(format!("{around}{again}").as_str())
    );
    line(
        &plan(root),
        "src/big.c changed and is cut again, into 3 parts",
    );
    assert_eq!(asks("u-big-1"), None);

    // A part that is not the harness's own text.
    common::write(&part(root, 3), "int nothing;\n");
    assert_eq!(
        asks("u-big-1").as_deref(),
        Some(
            "its C is a part of src/big.c, and a part of that file is missing or was changed: \
             `harness plan` writes the parts again, from src/big.c itself"
        )
    );
    plan(root);
    assert_eq!(asks("u-big-1"), None);
}
