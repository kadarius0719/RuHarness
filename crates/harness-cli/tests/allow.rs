//! `harness allow`: the person's yes to what a piece's Rust may do beyond
//! what follows from its C. On the oracle's two-piece fixture, whose program
//! here reads a variable (`TWO_LEVEL`), through the `external` hand-off (the
//! answers are written by the test; no model is called). Not allowed, the
//! piece holding `main` is refused before anything is asked, with the
//! command that allows it. Allowed, it moves, and a scenario that sets the
//! variable catches a Rust that ignores it; with no such scenario the same
//! Rust passes, which is what the status line says of the piece.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{two, TempDir};
use harness_llm::emission::{render_files, END_SENTINEL};
use std::path::Path;
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn all(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

/// `harness <args> --target <root>`, the test's own person having adopted
/// the project.
fn harness(root: &Path, args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .args(["--target", root.to_str().unwrap()])
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The program's `main.c`: the fixture's, with a line of its own when
/// `TWO_LEVEL` is set. The variable's name comes through a macro.
const MAIN_C: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include \"caller.h\"\n\
#include \"callee.h\"\n#define ENV_LEVEL \"TWO_LEVEL\"\n\
int main(int argc, char** argv) {\n\
  int count = 0, c;\n\
  const char* level = getenv(ENV_LEVEL);\n\
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  if (!f) return 2;\n\
  while ((c = fgetc(f)) != EOF) count++;\n\
  fclose(f);\n\
  if (level) printf(\"level %s\\n\", level);\n\
  printf(\"%d %d\\n\", caller_sum(count % 50), callee_mix(count));\n\
  return 0;\n\
}\n";

/// The fixture under `root` with both other pieces in Rust and the main
/// piece reading the environment, as a scan records it.
fn lay_out(root: &Path) {
    two::lay_out(root);
    two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    common::write(&root.join("src/two/main.c"), MAIN_C);
    let ledger = harness_core::ledger::Ledger::new(root);
    let mut facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    for f in &mut facts.files {
        f.hash = harness_core::hash::file_hash(&root.join(&f.path)).unwrap();
    }
    facts.refs.push(harness_core::facts::RefRecord {
        from: "main".into(),
        file: "src/two/main.c".into(),
        to: "getenv".into(),
        refkind: "call".into(),
        resolved: false,
    });
    facts.store(&ledger.facts_path()).unwrap();
    let mut plan = two::plan_with_main("verified", "verified", "pending", None);
    for file in ["main.c", "caller.c", "callee.c"] {
        let files = format!("files = [\"src/two/{file}\"]\n");
        let closure = facts.include_closure(&[format!("src/two/{file}")]);
        let hash = harness_core::hash::file_set_hash_on_disk(root, &closure).unwrap();
        plan = plan.replace(&files, &format!("{files}source_hash = \"{hash}\"\n"));
    }
    common::write(&ledger.plan_path(), &plan);
}

/// A scenario of the person's that sets the variable, beside one that does
/// not.
const FEATURES: &str = "schema_version = 1\n\n[[feature]]\nid = \"sum\"\nname = \"Sum a file\"\n\n\
[[scenario]]\nfeature = \"sum\"\nid = \"plain\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\n\n\
[[scenario]]\nfeature = \"sum\"\nid = \"level\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\nenv = { TWO_LEVEL = \"3\" }\n";

/// The model's answer: the program's two files, the door printing the level
/// only when `reads` the variable.
fn answer_text(reads: bool) -> String {
    let line = "let mut out = std::io::stdout().lock();\n";
    let ffi = two::main_ffi_rs();
    assert!(ffi.contains(line), "{ffi}");
    let ffi = if reads {
        ffi.replace(
            line,
            &format!(
                "{line}    if let Some(level) = crate::sys::env_var(c\"TWO_LEVEL\") {{\n        \
                 let said = [b\"level \", level.as_bytes(), b\"\\n\"].concat();\n        \
                 if out.write_all(&said).is_err() {{\n            return 1;\n        }}\n    }}\n"
            ),
        )
    } else {
        ffi
    };
    format!("{}{END_SENTINEL}\n", render_files(two::MAIN_LOGIC_RS, &ffi))
}

/// The key and the text of the one request in `u-main`'s traces with no
/// answer.
fn question(root: &Path) -> (String, String) {
    let dir = root.join("migration/units/u-main/traces");
    let mut open: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let key = name.strip_suffix(".request.json")?.to_string();
            (!dir.join(format!("{key}.response.json")).exists()).then_some(key)
        })
        .collect();
    assert_eq!(open.len(), 1, "{open:?}");
    let key = open.remove(0);
    let text = std::fs::read_to_string(dir.join(format!("{key}.request.json"))).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let user = json["user"].as_str().unwrap().to_string();
    (key, user)
}

fn answer(root: &Path, key: &str, text: &str) {
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    std::fs::write(
        root.join(format!("migration/units/u-main/traces/{key}.response.json")),
        body.to_string(),
    )
    .unwrap();
}

fn migrate(root: &Path) -> Run {
    harness(
        root,
        &[
            "migrate",
            "u-main",
            "--promote",
            "--provider=external",
            "--model=fixture-model",
        ],
    )
}

/// The status line of `u-main` that says what of it needs a yes, or what
/// was allowed.
fn status_line(root: &Path) -> String {
    let r = harness(root, &["state", "status"]);
    assert_eq!(r.code, 0, "{}", r.all());
    r.stdout
        .lines()
        .find(|l| l.contains("the program's environment"))
        .unwrap_or_else(|| panic!("{}", r.stdout))
        .to_string()
}

#[test]
fn a_piece_that_reads_the_environment_moves_once_the_person_allows_it() {
    let tmp = TempDir::new("cli-allow-environment");
    let root = tmp.path();
    lay_out(root);
    common::write(&root.join("migration/features/features.toml"), FEATURES);
    let target = root.to_str().unwrap();
    let ask = format!("harness allow u-main environment --target {target}");

    // Not allowed: refused before anything is asked, the way out named.
    let r = migrate(root);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(
            "u-main stays in C until you allow what its C does: it reads the program's \
             environment (getenv). `harness allow u-main environment"
        ),
        "{}",
        r.stderr
    );
    assert!(!root.join("migration/units/u-main/traces").exists());
    let line = status_line(root);
    assert!(
        line.contains(&format!(
            "its C reads the program's environment (getenv): it stays in C until you allow it, \
             with `{ask}`"
        )),
        "{line}"
    );
    let r = harness(root, &["allow"]);
    assert!(
        r.stdout.starts_with("allow: u-main: its C reads"),
        "{}",
        r.all()
    );
    assert_eq!(r.stdout.lines().count(), 1, "{}", r.stdout);

    // The card, with the variable's name; nothing is recorded by reading it.
    let plan = || std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    let before = plan();
    let r = harness(root, &["allow", "u-main", "environment"]);
    assert_eq!(r.code, 0, "{}", r.all());
    for words in [
        "u-main's C reads the program's environment: TWO_LEVEL.",
        "It may not set, change or remove one.",
        "compared only where a scenario of your features sets it",
        "nothing is recorded yet: this yes is the person's: ask them, an agent never gives it",
        "`PATH` (yours, without any folder inside the project)",
    ] {
        assert!(r.stdout.contains(words), "{words}: {}", r.stdout);
    }
    assert_eq!(plan(), before);
    // What it does not need, and what cannot be allowed, are refused.
    let r = harness(root, &["allow", "u-callee", "environment", "--yes"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(r.stderr.contains("does not need that"), "{}", r.stderr);
    let r = harness(root, &["allow", "u-main", "network", "--yes"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert_eq!(plan(), before);

    // The yes changes the piece's one line of the plan.
    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert_eq!(plan().replace("allowed = [\"environment\"]\n", ""), before);
    assert!(
        r.stdout
            .contains("allow: next: `harness migrate u-main --target"),
        "{}",
        r.stdout
    );
    let line = status_line(root);
    assert!(
        line.contains(
            "reads the program's environment (getenv), which you allowed: what a variable \
             changes is compared only where a scenario sets it"
        ),
        "{line}"
    );

    // Asked, with the one function that reads a variable. A Rust that
    // ignores the variable is caught by the scenario that sets it alone.
    let r = migrate(root);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    let (key, user) = question(root);
    assert!(user.contains("pub fn env_var(name: &CStr)"), "{user}");
    assert!(user.contains("#[allow(unsafe_code)] mod sys;"), "{user}");
    answer(root, &key, &answer_text(false));
    let r = migrate(root);
    assert_eq!(r.code, 1, "{}", r.all());
    let (key, user) = question(root);
    let evidence = &user[user.find("\n[EVIDENCE]\n").expect("evidence")..];
    assert!(
        evidence.contains("check `feature:sum/level` failed:"),
        "{evidence}"
    );
    assert!(!evidence.contains("feature:sum/plain"), "{evidence}");

    // The faithful one is accepted, and the program is all Rust.
    answer(root, &key, &answer_text(true));
    let r = migrate(root);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("-> GREEN"), "{}", r.stdout);
    let crate_dir = root.join("migration/units/u-main/u_main_rs");
    assert!(crate_dir.join("src/sys.rs").is_file());
    let r = harness(root, &["verify", "u-main"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let line = status_line(root);
    assert!(line.contains("which you allowed"), "{line}");

    // A hand edit of it is judged with the harness's module too, the edit's
    // own copy of it never used.
    let edit = root.join("edit");
    common::copy_dir(&crate_dir, &edit);
    common::write(&edit.join("src/sys.rs"), "fn mine() {}\n");
    let logic = std::fs::read_to_string(edit.join("src/logic.rs")).unwrap();
    common::write(&edit.join("src/logic.rs"), &format!("{logic}\n"));
    let r = harness(root, &["override", "u-main", edit.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("-> GREEN"), "{}", r.stdout);

    // Taken back, the accepted Rust stays where it is, and a check of it is
    // refused before anything runs: the verdict and the status stay, and
    // what is said is what happens.
    let r = harness(root, &["allow", "u-main", "environment", "--take-back"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        r.stdout.contains(
            "its Rust already accepted stays in use, and `harness verify` does not check it \
             again while it does that and you have not allowed it"
        ),
        "{}",
        r.stdout
    );
    assert_eq!(plan().matches("allowed").count(), 0, "{}", plan());
    let latest = root.join("migration/units/u-main/oracle-latest.json");
    let verdict = std::fs::read(&latest).unwrap();
    let stood = plan();
    let r = harness(root, &["verify", "u-main"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(
            "u-main was not checked, and its Rust stays in use: its Rust reads the program's \
             environment (`env_var` at ffi.rs:"
        ) && r.stderr.contains(
            "), as its C does (getenv), and you have not allowed it. `harness allow \
             u-main environment"
        ),
        "{}",
        r.stderr
    );
    assert_eq!(std::fs::read(&latest).unwrap(), verdict);
    assert_eq!(plan(), stood);
    // The earlier try reads the variable too: it is not put back in place
    // without the yes, and nothing moves.
    let attempts = root.join("migration/units/u-main/attempts");
    let earlier = (std::fs::read_dir(&attempts).unwrap())
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find(|id| {
            let record = attempts.join(id).join("attempt.json");
            let record = std::fs::read_to_string(record).unwrap_or_default();
            record.contains("\"model\": \"fixture-model\"") && record.contains("\"promoted\": true")
        })
        .expect("the model's accepted try");
    let unit_dir = root.join("migration/units/u-main");
    let files = files_under(&unit_dir);
    let r = harness(root, &["promote", "u-main", &earlier, "--replace"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(&format!(
            "try {earlier} of u-main was not accepted, and nothing changed: its Rust reads the \
             program's environment (`env_var` at ffi.rs:"
        )) && r.stderr.contains(&format!(
            "), as its C does (getenv), and you have not allowed it. `{ask}` shows what that means \
             and what the checks see of it"
        )),
        "{}",
        r.stderr
    );
    assert!(files_under(&unit_dir) == files, "something of it moved");
    assert_eq!(plan(), stood);
    let line = status_line(root);
    assert!(
        line.contains("no yes of yours to that is recorded now: its Rust stays in use"),
        "{line}"
    );

    // The plan edited to say yes again (a pulled change): it gives nothing,
    // and says so; the yes said here does.
    let with = stood.replacen(
        "id = \"u-main\"\n",
        "id = \"u-main\"\nallowed = [\"environment\"]\n",
        1,
    );
    assert_ne!(with, stood);
    std::fs::write(root.join("migration/plan.toml"), &with).unwrap();
    let r = harness(root, &["verify", "u-main"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(
            "the plan says this was allowed, but no yes of yours is recorded on this computer"
        ),
        "{}",
        r.stderr
    );
    assert!(
        status_line(root).contains("no yes of yours is recorded on this computer"),
        "{}",
        status_line(root)
    );
    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("allow: recorded"), "{}", r.stdout);
    let r = harness(root, &["verify", "u-main"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let r = harness(root, &["promote", "u-main", &earlier, "--replace"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("promoted and verified"), "{}", r.stdout);

    // A hand edit of the accepted Rust brings in what its C never does, or a
    // way round the names this is read by: no yes would help, so the check is
    // red, and nothing of the crate is written. Asked again with the edit
    // still there it is red again, for a line that is there; put back, green.
    let beyond = "its Rust says what happens when a signal arrives, or raises one (`set_signal` at";
    let edits = [
        (
            "ffi.rs",
            "\n#[allow(dead_code)]\nfn on() {\n    \
             let _ = crate::sys::set_signal(2, crate::sys::SignalAction::Ignore);\n}\n",
            "set_signal",
            beyond,
        ),
        (
            "ffi.rs",
            "\nextern \"C\" {\n    #[link_name = \"raise\"]\n    fn on(n: i32) -> i32;\n}\n",
            "link_name",
            "its Rust uses `#[link_name]` at",
        ),
        (
            "ffi.rs",
            "\n#[path = \"sys.rs\"]\nmod other;\n",
            "#[path",
            "its Rust uses `#[path]` at",
        ),
        (
            "logic.rs",
            "\nmod other {\n    include!(\"sys.rs\");\n}\n",
            "include!",
            "its Rust uses `include!` at",
        ),
    ];
    for (file, edit, word, said) in edits {
        let path = crate_dir.join("src").join(file);
        let was = std::fs::read_to_string(&path).unwrap();
        let edited = format!("{was}{edit}");
        let at = 1 + edited.lines().position(|l| l.contains(word)).unwrap();
        common::write(&path, &edited);
        let files = files_under(&crate_dir);
        for time in ["first", "second"] {
            let r = harness(root, &["verify", "u-main"]);
            assert_eq!(r.code, 10, "{word}, {time}: {}", r.all());
            let said = format!("{said} {file}:{at}");
            assert!(r.stdout.contains(&said), "{said}, {time}: {}", r.stdout);
            assert!(r.stdout.contains("capabilities"), "{}", r.stdout);
            assert!(files_under(&crate_dir) == files, "{word}, {time}: written");
        }
        common::write(&path, &was);
        let r = harness(root, &["verify", "u-main"]);
        assert_eq!(r.code, 0, "{word}: {}", r.all());
    }
}

/// The piece holding `main` is asked by the names in its text, not by its
/// calls: a function handed on as a value, one imported under another name,
/// the module under another name, and everything of it taken at once. Each
/// such try is refused without the yes before anything moves, and so is a
/// check of the one in use.
#[test]
fn every_spelling_of_what_needs_a_yes_is_asked_about() {
    let tmp = TempDir::new("cli-allow-spellings");
    let root = tmp.path();
    lay_out(root);
    let facts_path = root.join("migration/facts.jsonl");
    let mut facts = harness_core::Facts::load(&facts_path).unwrap();
    facts.refs.push(harness_core::facts::RefRecord {
        from: "main".into(),
        file: "src/two/main.c".into(),
        to: "raise".into(),
        refkind: "call".into(),
        resolved: false,
    });
    facts.store(&facts_path).unwrap();
    let words = ["environment", "signals"];
    for word in words {
        let r = harness(root, &["allow", "u-main", word, "--yes"]);
        assert_eq!(r.code, 0, "{}", r.all());
    }
    let line = "let mut out = std::io::stdout().lock();\n";
    let empty = "is_some_and(|v| v.as_bytes().is_empty()) {\n        return 1;\n    }\n";
    let never = "    if std::thread::panicking() {\n";
    let spellings = [
        (
            format!("    if Some(c\"TWO_LEVEL\").and_then(crate::sys::env_var).{empty}"),
            "reads the program's environment (`env_var` at ffi.rs:",
        ),
        (
            format!("    use crate::sys::env_var as read;\n    if read(c\"TWO_LEVEL\").{empty}"),
            "reads the program's environment (`env_var` at ffi.rs:",
        ),
        (
            format!("    use crate::sys as s;\n{never}        let _ = s::raise(2);\n    }}\n"),
            "says what happens when a signal arrives, or raises one (`raise` at ffi.rs:",
        ),
        (
            format!("    use crate::sys::*;\n{never}        let _ = raise(2);\n    }}\n"),
            "reads the program's environment (`sys::*` at ffi.rs:",
        ),
    ];
    let attempts = root.join("migration/units/u-main/attempts");
    let made = || -> std::collections::BTreeSet<String> {
        (std::fs::read_dir(&attempts).into_iter().flatten())
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    };
    let mut tries = Vec::new();
    for (n, (rust, said)) in spellings.iter().enumerate() {
        let edit = root.join(format!("edit-{n}"));
        let ffi = two::main_ffi_rs().replace(line, &format!("{line}{rust}"));
        common::write(&edit.join("src/logic.rs"), two::MAIN_LOGIC_RS);
        common::write(&edit.join("src/ffi.rs"), &ffi);
        let before = made();
        let r = harness(root, &["override", "u-main", edit.to_str().unwrap()]);
        assert_eq!(r.code, 0, "{rust}: {}", r.all());
        let id = made().difference(&before).next().expect("a try").clone();
        tries.push((id, *said));
    }
    let r = harness(root, &["promote", "u-main", &tries[3].0]);
    assert_eq!(r.code, 0, "{}", r.all());
    for word in words {
        let r = harness(root, &["allow", "u-main", word, "--take-back"]);
        assert_eq!(r.code, 0, "{}", r.all());
    }
    let unit_dir = root.join("migration/units/u-main");
    let files = files_under(&unit_dir);
    let plan = std::fs::read(root.join("migration/plan.toml")).unwrap();
    for (id, said) in &tries {
        let r = harness(root, &["promote", "u-main", id, "--replace"]);
        assert_eq!(r.code, 1, "{said}: {}", r.all());
        let said =
            format!("try {id} of u-main was not accepted, and nothing changed: its Rust {said}");
        assert!(r.stderr.contains(&said), "{said}: {}", r.stderr);
    }
    let r = harness(root, &["verify", "u-main"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(r.stderr.contains("(`sys::*` at ffi.rs:"), "{}", r.stderr);
    assert!(files_under(&unit_dir) == files, "something of it moved");
    assert_eq!(
        std::fs::read(root.join("migration/plan.toml")).unwrap(),
        plan
    );
}

/// Every file under `dir`, build folders aside, with its bytes.
fn files_under(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if !path.is_dir() {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            } else if path.file_name().is_some_and(|n| n != "target") {
                folders.push(path);
            }
        }
    }
    found
}

/// A yes to one thing is none to another, for a crate that is not the
/// accepted one: the harness's file holds every function, so what counts is
/// what this Rust calls. Where its C does that too, it waits for the
/// person's yes and is not built; where its C does not, no yes would help,
/// and it is a red check for whoever wrote it.
#[test]
fn a_yes_to_one_thing_is_none_to_another() {
    let tmp = TempDir::new("cli-allow-one-of-two");
    let root = tmp.path();
    lay_out(root);
    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());

    // A try, as the judge meets it: beside the piece's own crate.
    let candidate = "attempts/a-1/candidate";
    let src = root
        .join("migration/units/u-main")
        .join(candidate)
        .join("src");
    let line = "let mut out = std::io::stdout().lock();\n";
    let both = two::main_ffi_rs().replace(
        line,
        &format!(
            "{line}    if crate::sys::env_var(c\"TWO_LEVEL\").is_some() {{\n        \
             let _ = crate::sys::set_signal(2, crate::sys::SignalAction::Ignore);\n    }}\n"
        ),
    );
    let write = |ffi: &str| {
        common::write(&src.join("logic.rs"), two::MAIN_LOGIC_RS);
        common::write(&src.join("ffi.rs"), ffi);
        common::write(&src.join("sys.rs"), harness_llm::SYS_RS);
    };
    write(&both);
    let ctx = harness_core::config::TargetContext::open(root, None).unwrap();
    let judge = || {
        use harness_core::traits::OracleStrategy;
        let plan = harness_core::Plan::load(&root.join("migration/plan.toml")).unwrap();
        let mut unit = plan.unit("u-main").unwrap().clone();
        let oracle = unit.oracle.as_mut().unwrap();
        oracle.insert("rust_crate".into(), candidate.into());
        harness_oracle::ProgramDifferential.verify(&ctx, &unit)
    };
    let verdict = judge().expect("judged");
    let failed: Vec<_> = verdict.checks.iter().filter(|c| !c.passed).collect();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0].name, "capabilities");
    let at = 1 + both.lines().position(|l| l.contains("set_signal")).unwrap();
    let place = format!("(`set_signal` at ffi.rs:{at})");
    assert_eq!(
        failed[0].detail,
        format!(
            "its Rust says what happens when a signal arrives, or raises one {place}, and its C \
             does not: a piece's Rust may do only what its C does"
        )
    );

    // Its C handles signals too: that yes is the person's to give.
    let facts_path = root.join("migration/facts.jsonl");
    let mut facts = harness_core::Facts::load(&facts_path).unwrap();
    facts.refs.push(harness_core::facts::RefRecord {
        from: "main".into(),
        file: "src/two/main.c".into(),
        to: "signal".into(),
        refkind: "call".into(),
        resolved: false,
    });
    facts.store(&facts_path).unwrap();
    let manifest = src.parent().unwrap().join("Cargo.toml");
    std::fs::remove_file(&manifest).unwrap();
    let refused = judge().expect_err("not built").to_string();
    assert!(
        refused.contains(&format!(
            "u-main's program was not built: its Rust says what happens when a signal arrives, \
             or raises one {place}, as its C does (signal), and you have not allowed it. \
             `harness allow u-main signals` shows what that means"
        )),
        "{refused}"
    );
    assert!(!manifest.exists(), "refused before anything is written");

    // Both allowed, or the one it does: judged.
    let one = both.replace(
        "let _ = crate::sys::set_signal(2, crate::sys::SignalAction::Ignore);",
        "",
    );
    assert_ne!(one, both);
    write(&one);
    assert!(judge().expect("judged").green);
    write(&both);
    let r = harness(root, &["allow", "u-main", "signals", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(judge().expect("judged").green);
}

/// A project whose plan came with a yes: adopting it names the piece, the
/// plan, `migrate` and the card say that no yes is recorded here, and the yes
/// said here moves it on.
#[test]
fn a_yes_that_came_with_the_project_is_asked_again() {
    let tmp = TempDir::new("cli-allow-came");
    let root = tmp.path();
    lay_out(root);
    let path = root.join("migration/plan.toml");
    let plan = std::fs::read_to_string(&path).unwrap();
    let with = plan.replacen(
        "id = \"u-main\"\n",
        "id = \"u-main\"\nallowed = [\"environment\"]\n",
        1,
    );
    assert_ne!(with, plan);
    std::fs::write(&path, &with).unwrap();
    // The folder as another computer left it: not trusted here.
    common::write(
        &root.join("migration").join(harness_core::adopt::TOKEN_FILE),
        &"0".repeat(32),
    );
    let r = harness(root, &["state", "status"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(r.stderr.contains("`--adopt`"), "{}", r.stderr);

    let said = "the plan says this was allowed, but no yes of yours is recorded on this computer";
    let r = harness(root, &["state", "status", "--adopt"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        r.all().contains(&format!(
            "adopt: u-main: {said}: its C reads the program's environment. It asks you again: \
             `harness allow u-main environment"
        )),
        "{}",
        r.all()
    );
    let line = status_line(root);
    assert!(
        line.contains(said) && !line.contains("which you allowed"),
        "{line}"
    );
    let r = migrate(root);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(r.stderr.contains(&format!("({said})")), "{}", r.stderr);
    assert!(!root.join("migration/units/u-main/traces").exists());
    let r = harness(root, &["plan"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains(said), "{}", r.stdout);
    let r = harness(root, &["allow", "u-main", "environment"]);
    assert!(r.stdout.contains(said), "{}", r.stdout);
    assert!(!r.stdout.contains("you have allowed"), "{}", r.stdout);

    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("allow: recorded"), "{}", r.stdout);
    assert!(status_line(root).contains("which you allowed"));
    let r = migrate(root);
    assert!(r.stderr.contains("awaiting response"), "{}", r.all());
}

/// With no scenario that sets the variable, a Rust that ignores it passes:
/// what the card and the status line say of the piece.
#[test]
fn without_a_scenario_that_sets_it_a_variable_is_not_compared() {
    let tmp = TempDir::new("cli-allow-unseen");
    let root = tmp.path();
    lay_out(root);
    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    // The harness's own environment never reaches a run: the C and the Rust
    // would differ if it did.
    let r = migrate(root);
    assert_eq!(r.code, 1, "{}", r.all());
    let (key, _) = question(root);
    answer(root, &key, &answer_text(false));
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["migrate", "u-main", "--promote", "--provider=external"])
        .args(["--model=fixture-model", "--target", root.to_str().unwrap()])
        .env("TWO_LEVEL", "9")
        .output()
        .expect("spawn harness");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("-> GREEN"), "{said}");
    assert!(
        status_line(root).contains("compared only where a scenario sets it"),
        "{}",
        status_line(root)
    );

    // The yes taken back, and the crate not the accepted one (the piece put
    // back to work): it holds the harness's module with no yes for it, so
    // it is refused in the yes's own words, and nothing is written.
    let r = harness(root, &["allow", "u-main", "environment", "--take-back"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let ledger = harness_core::ledger::Ledger::new(root);
    harness_core::plan::set_status(
        &ledger.plan_path(),
        "u-main",
        harness_core::UnitStatus::InProgress,
    )
    .unwrap();
    let crate_as = main_crate(root);
    let r = harness(root, &["verify", "u-main"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(
            "u-main's program was not built: its Rust may do what its C does (getenv: it reads \
             the program's environment) through src/sys.rs, and you have not allowed it. \
             `harness allow u-main environment"
        ),
        "{}",
        r.stderr
    );
    assert!(main_crate(root) == crate_as, "a refusal wrote the crate");
}

/// The files of `u-main`'s accepted crate the judge reads, byte for byte.
fn main_crate(root: &Path) -> Vec<(String, Vec<u8>)> {
    let dir = root.join("migration/units/u-main/u_main_rs");
    [
        "Cargo.toml",
        "src/main.rs",
        "src/logic.rs",
        "src/ffi.rs",
        "src/sys.rs",
    ]
    .map(|rel| (rel.to_string(), std::fs::read(dir.join(rel)).unwrap()))
    .to_vec()
}

/// The `status:` line of `u-main`: its state, and whether its check stands.
fn state_of(root: &Path) -> String {
    let r = harness(root, &["state", "status"]);
    assert_eq!(r.code, 0, "{}", r.all());
    r.stdout
        .lines()
        .find(|l| l.starts_with("status: u-main ["))
        .unwrap_or_else(|| panic!("{}", r.stdout))
        .to_string()
}

/// The whole program is built and compared with the accepted Rust of the
/// piece holding `main`, whatever is allowed now, and nothing of that Rust
/// is written again.
fn the_whole_program_still_runs(root: &Path, out: &Path, crate_as: &[(String, Vec<u8>)]) {
    let stood = state_of(root);
    let r = harness(root, &["build", "--to", out.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("(all 3 pieces in Rust)"), "{}", r.stdout);
    assert!(main_crate(root) == crate_as, "build wrote the crate again");
    let r = harness(root, &["inputs", "check", "--max-inputs", "2"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("agree on every one"), "{}", r.stdout);
    assert!(
        main_crate(root) == crate_as,
        "inputs check wrote the crate again"
    );
    assert_eq!(state_of(root), stood);
}

/// The yes of the piece holding `main` gone after its Rust was accepted, by
/// the person taking it back or by the project coming from elsewhere: its
/// Rust stays in use, so the whole program still builds and is compared,
/// and its files stay byte for byte what was accepted.
#[test]
fn the_program_still_builds_when_the_yes_of_its_start_is_gone() {
    let tmp = TempDir::new("cli-allow-main-gone");
    let out = TempDir::new("cli-allow-main-gone-out");
    let root = tmp.path();
    lay_out(root);
    common::write(&root.join("migration/features/features.toml"), FEATURES);
    // Built once, so the other two pieces' crates hold the `Cargo.lock` a
    // piece the judge checked has: it counts as part of their Rust.
    let first = out.path().join("first");
    let r = harness(root, &["build", "--to", first.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.all());
    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let r = migrate(root);
    assert_eq!(r.code, 1, "{}", r.all());
    let (key, _) = question(root);
    answer(root, &key, &answer_text(true));
    let r = migrate(root);
    assert_eq!(r.code, 0, "{}", r.all());
    let accepted = main_crate(root);
    let current = state_of(root);
    assert!(current.contains("verified"), "{current}");
    the_whole_program_still_runs(root, &out.path().join("allowed"), &accepted);

    let r = harness(root, &["allow", "u-main", "environment", "--take-back"]);
    assert_eq!(r.code, 0, "{}", r.all());
    the_whole_program_still_runs(root, &out.path().join("taken-back"), &accepted);
    assert_eq!(state_of(root), current, "its check still stands");

    // The same project as another computer's: its plan says yes, nobody
    // said it here.
    let r = harness(root, &["allow", "u-main", "environment", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    common::write(
        &root.join("migration").join(harness_core::adopt::TOKEN_FILE),
        &"0".repeat(32),
    );
    let r = harness(root, &["state", "status", "--adopt"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        status_line(root).contains("no yes of yours is recorded on this computer"),
        "{}",
        status_line(root)
    );
    the_whole_program_still_runs(root, &out.path().join("adopted"), &accepted);
}
