//! A call circle that is too large is cut into its files, end to end: a
//! small program with no project map (two files that call each other, and
//! the program's start) is planned with the limit where it is, so the
//! circle is one piece; then `[plan] cut_cycles_above_bytes` is lowered in
//! `harness.toml` and it is planned again. What `harness plan` prints, what
//! it writes to `plan.toml`, that the old piece's folder stays and breaks
//! nothing, and that a piece cut from the circle can be tested: its test
//! links the piece it calls back into.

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

/// The `plan: unit…` lines, without their first word.
fn changes(r: &Run) -> Vec<&str> {
    r.stdout
        .lines()
        .filter_map(|l| l.strip_prefix("plan: "))
        .filter(|l| l.starts_with("unit"))
        .collect()
}

/// `text`, then a comment that makes the file `size` bytes long.
fn padded(text: &str, size: usize) -> String {
    let pad = size - text.len() - "/**/\n".len();
    format!("{text}/*{}*/\n", "x".repeat(pad))
}

const HARNESS_TOML: &str =
    "schema_version = 1\n\n[target]\nname = \"ring\"\nsource_dir = \"src\"\n\n\
     [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n";

/// `odd.c` calls one function of `even.c`; `even.c` calls two of `odd.c`.
fn lay_out(root: &Path) {
    for (rel, text) in [
        ("harness.toml", HARNESS_TOML.to_string()),
        (
            "src/ring.h",
            "int is_even(int n);\nint is_odd(int n);\nint odd_step(int n);\n".to_string(),
        ),
        (
            "src/even.c",
            padded(
                "#include \"ring.h\"\n\
                 int is_even(int n) { return n == 0 ? 1 : is_odd(odd_step(n)); }\n",
                6_000,
            ),
        ),
        (
            "src/odd.c",
            padded(
                "#include \"ring.h\"\nint odd_step(int n) { return n - 1; }\n\
                 int is_odd(int n) { return n == 0 ? 0 : is_even(n - 1); }\n",
                6_500,
            ),
        ),
        (
            "src/main.c",
            "#include <stdio.h>\n#include \"ring.h\"\n\
             int main(void) { printf(\"%d\\n\", is_even(10)); return 0; }\n"
                .to_string(),
        ),
    ] {
        common::write(&root.join(rel), &text);
    }
}

/// A circle someone worked on whose files call each other no more: the plan
/// keeps its piece, set aside, and each file is a piece now. Those pieces
/// hold the program's start back, the old one does not, and it is named with
/// that and refused by its own name.
#[test]
fn a_piece_whose_circle_came_apart_holds_nothing_back() {
    const HELD: &str =
        "its C now belongs to other pieces: u-even and u-odd, so it is no piece of the program";
    let tmp = TempDir::new("circles-apart");
    let root = tmp.path();
    lay_out(root);
    ok(root, &["--adopt", "scan", "--target", "."]);
    ok(root, &["plan", "--target", "."]);
    let plan_path = root.join("migration/plan.toml");
    let whole = std::fs::read_to_string(&plan_path).unwrap();
    let at = whole.find("id = \"u-even-odd\"").expect("one piece");
    let worked = whole[at..].replacen("status = \"pending\"", "status = \"verified\"", 1);
    common::write(&plan_path, &format!("{}{worked}", &whole[..at]));
    common::write(
        &root.join("src/odd.c"),
        "#include \"ring.h\"\nint odd_step(int n) { return n - 1; }\n\
         int is_odd(int n) { return n & 1; }\n",
    );
    ok(root, &["scan", "--target", "."]);
    let said = ok(root, &["plan", "--target", "."]);
    assert!(
        changes(&said)
            .iter()
            .any(|l| l.starts_with("unit u-even-odd: set aside (blocked). Its files no longer")),
        "{}",
        said.stdout
    );
    let named = format!("run: left out: u-even-odd — set aside: {HELD}");
    let list = ok(root, &["run", "--list", "--target", "."]);
    let left: Vec<&str> = (list.stdout.lines())
        .filter(|l| l.contains("run: left out: ") && !l.contains("run: left out: u-main"))
        .collect();
    assert_eq!(left, [named.as_str()], "{}", list.stdout);
    assert!(!list.stdout.contains("but u-even-odd"), "{}", list.stdout);
    let status = ok(root, &["state", "status", "--target", "."]);
    assert!(
        status
            .stdout
            .contains(&format!("status: u-even-odd [blocked] {HELD} plan="))
            && status.stdout.contains("0 of 3 pieces in Rust"),
        "{}",
        status.stdout
    );
    let r = harness_in(root, &["verify", "u-even-odd", "--target", "."]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "u-even-odd is set aside: {HELD}, and there is nothing to do for it; what is left to \
             do is done there; the work done on it stays in its folder, and it comes back by \
             itself if its files are one piece again"
        )),
        "{}",
        r.stderr
    );
    let ctx = harness_core::TargetContext::open(root, None).unwrap();
    let plan = harness_core::Plan::load(&plan_path).unwrap();
    let still = harness_core::program::still_c(
        &harness_core::ledger::Ledger::of(&ctx),
        &plan,
        plan.unit("u-main").unwrap(),
    );
    assert_eq!(still.unwrap(), ["u-odd", "u-even"]);
}

#[test]
fn a_circle_over_the_limit_is_cut_and_the_plan_says_so() {
    let tmp = TempDir::new("cut-circles");
    let root = tmp.path();
    lay_out(root);
    ok(root, &["--adopt", "scan", "--target", "."]);
    let first = ok(root, &["plan", "--target", "."]);
    assert_eq!(
        changes(&first),
        [
            "unit u-even-odd: added (pending)",
            "unit u-main: added (pending)"
        ]
    );
    let plan_path = root.join("migration/plan.toml");
    let whole = std::fs::read_to_string(&plan_path).unwrap();
    assert!(!whole.contains("cut_with"), "{whole}");
    // Something in the old piece's folder, as an earlier try leaves.
    let kept = root.join("migration/units/u-even-odd/notes.md");
    common::write(&kept, "kept\n");

    // A value too small to be meant is refused, and the plan stays.
    let limit = |bytes: &str| {
        common::write(
            &root.join("harness.toml"),
            &format!("{HARNESS_TOML}\n[plan]\ncut_cycles_above_bytes = {bytes}\n"),
        );
    };
    limit("500");
    let refused = harness_in(root, &["plan", "--target", "."]);
    assert_eq!(refused.code, 1, "{}{}", refused.stdout, refused.stderr);
    assert!(
        refused
            .stderr
            .contains("[plan] cut_cycles_above_bytes = 500 is too small to be meant"),
        "{}",
        refused.stderr
    );
    assert_eq!(std::fs::read_to_string(&plan_path).unwrap(), whole);

    limit("10_000");
    let second = ok(root, &["plan", "--target", "."]);
    assert_eq!(
        changes(&second),
        [
            "units u-odd, u-even: cut apart. Their files call each other in a circle and hold \
             12,500 bytes together, more than one question can carry (the limit is 10,000; \
             [plan] cut_cycles_above_bytes in harness.toml changes it)",
            "unit u-even-odd: replaced by u-odd, u-even (cut apart)",
            "unit u-odd: added (pending)",
            "unit u-even: added (pending)",
        ]
    );
    assert!(
        second
            .stdout
            .contains("plan: execution order: u-odd -> u-even -> u-main"),
        "{}",
        second.stdout
    );
    let plan = harness_core::Plan::load(&plan_path).expect("plan loads");
    let ids: Vec<&str> = plan.units.iter().map(|u| u.id.as_str()).collect();
    assert_eq!(ids, ["u-main", "u-odd", "u-even"]);
    let odd = plan.unit("u-odd").unwrap();
    assert_eq!(odd.files, ["src/odd.c"]);
    assert!(odd.depends_on.is_empty());
    assert_eq!(odd.needs, ["u-even"]);
    assert_eq!(odd.uses_functions, ["is_even"]);
    assert_eq!(odd.cut_with, ["u-even"]);
    let even = plan.unit("u-even").unwrap();
    assert_eq!(even.depends_on, ["u-odd"]);
    assert!(even.needs.is_empty() && even.uses_functions.is_empty());
    assert_eq!(even.cut_with, ["u-odd"]);
    assert_eq!(plan.unit("u-main").unwrap().depends_on, ["u-even"]);

    // Planned again: the same bytes, and nothing to say.
    let text = std::fs::read_to_string(&plan_path).unwrap();
    let third = ok(root, &["plan", "--target", "."]);
    assert!(
        third.stdout.contains("plan: no changes (3 units)"),
        "{}",
        third.stdout
    );
    assert_eq!(std::fs::read_to_string(&plan_path).unwrap(), text);

    // The limit raised, then taken away: the pieces stay as they are, and
    // the plan says why and what would make them one.
    for bytes in ["200000", "0"] {
        limit(bytes);
        let raised = ok(root, &["plan", "--target", "."]);
        assert_eq!(
            changes(&raised),
            [
                "units u-odd, u-even: kept apart. Their files call each other in a circle and \
                 would be one piece under the present limit, but the plan already holds them \
                 apart; delete those units from plan.toml to plan them as one"
            ]
        );
        assert_eq!(std::fs::read_to_string(&plan_path).unwrap(), text);
    }
    // What it says to do works, though `u-main` still names `u-even`.
    let blocks: Vec<&str> = text.split("[[unit]]").collect();
    let left: Vec<&str> = blocks
        .iter()
        .copied()
        .filter(|b| !b.contains("id = \"u-odd\"") && !b.contains("id = \"u-even\""))
        .collect();
    assert_eq!(left.len() + 2, blocks.len());
    common::write(&plan_path, &left.join("[[unit]]"));
    let one = ok(root, &["plan", "--target", "."]);
    assert_eq!(changes(&one), ["unit u-even-odd: added (pending)"]);
    common::write(&plan_path, &text);
    limit("10_000");

    // The old piece's folder is there, and nothing reads it as a piece.
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "kept\n");
    let status = ok(root, &["state", "status", "--target", "."]);
    assert!(!status.stdout.contains("u-even-odd"), "{}", status.stdout);
    let list = ok(
        root,
        &[
            "run",
            "--target",
            ".",
            "--provider",
            "external",
            "--model",
            "fixture-model",
            "--list",
        ],
    );
    assert!(list.stdout.contains("run:   1. u-odd"), "{}", list.stdout);
    assert!(!list.stdout.contains("u-even-odd"), "{}", list.stdout);

    // `u-odd` calls back into `u-even`, which its test links (`gen-driver`
    // tries that link before it asks for anything): the question is asked.
    let asked = harness_in(
        root,
        &[
            "gen-driver",
            "u-odd",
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
}
