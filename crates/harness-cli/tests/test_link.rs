//! The check before any model is asked for a test program
//! (docs/BEYOND-LEAVES-DESIGN.md, "A check before any model call"; the
//! u-node run of 2026-12-09): `harness gen-driver` links the piece as its
//! test program will be linked, with an empty one, and when that does not
//! link it asks nothing, writes nothing into the piece's records, and says
//! what is missing in one sentence — with the real scanner, planner and
//! compiler on a small program: `a.c` reads a variable `b.c` defines and
//! calls nothing of `b.c`, so the plan gives `u-a` no piece to link with;
//! `c.c` calls `b.c`'s function, a piece it calls.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn harness(args: &[&str]) -> Run {
    // Every child inherits the test process's own adoption file, never the
    // person's (docs/PROJECT-MAP-DESIGN.md §3.7).
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The program, scanned and planned.
fn program(tag: &str) -> PathBuf {
    program_with(tag, &[])
}

/// The program with `extra` source files beside its own, scanned and
/// planned.
fn program_with(tag: &str, extra: &[(&str, &str)]) -> PathBuf {
    let t = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("test-link-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    write(
        &t.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"two\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    for (name, text) in [
        ("a.h", "int a_read(int x);\n"),
        (
            "a.c",
            "extern int shared;\nint a_read(int x) { return x + shared; }\n",
        ),
        ("b.h", "int b_twice(int x);\n"),
        (
            "b.c",
            "int shared = 5;\nint b_twice(int x) { return 2 * x; }\n",
        ),
        ("c.h", "int c_next(int x);\n"),
        (
            "c.c",
            "#include \"b.h\"\nint c_next(int x) { return b_twice(x) + 1; }\n",
        ),
        (
            "main.c",
            "#include <stdio.h>\n#include \"a.h\"\n#include \"c.h\"\n\
             int main(void) { printf(\"%d\\n\", a_read(c_next(2))); return 0; }\n",
        ),
    ]
    .iter()
    .chain(extra)
    {
        write(&t.join("src").join(name), text);
    }
    let target = t.to_str().unwrap();
    for step in ["scan", "plan"] {
        let r = harness(&[step, "--target", target]);
        assert_eq!(r.code, 0, "{step}: {}\n{}", r.stdout, r.stderr);
    }
    let plan = std::fs::read_to_string(t.join("migration/plan.toml")).unwrap();
    // As the plan stands: u-a links with no other piece; u-c with u-b.
    let entry = |id: &str| {
        let at = plan.find(&format!("id = \"{id}\"\n")).unwrap();
        plan[at..]
            .lines()
            .find(|l| l.starts_with("depends_on = "))
            .unwrap()
            .to_string()
    };
    assert_eq!(entry("u-a"), "depends_on = []", "{plan}");
    assert_eq!(entry("u-c"), "depends_on = [\"u-b\"]", "{plan}");
    t
}

/// Every stdout line parsed as JSON.
fn events(run: &Run) -> Vec<serde_json::Value> {
    run.stdout
        .lines()
        .map(|l| {
            serde_json::from_str(l).unwrap_or_else(|e| panic!("not an event line: {l:?}: {e}"))
        })
        .collect()
}

fn gen_driver(target: &str, unit: &str, json: bool) -> Run {
    let mut args = vec![
        "gen-driver",
        unit,
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ];
    if json {
        args.insert(0, "--json");
    }
    harness(&args)
}

const REFUSAL: &str = "`u-a` cannot be tested yet: its C needs `shared`, which nothing its \
                       test links defines (its own files and the pieces it calls or needs)";

/// A piece whose C reads a variable no piece it links defines: refused
/// before the request is written, as the other refusals before a question
/// are (exit 1, an `error` event of kind `harness`), with no attempt and no
/// folder left in its records.
#[test]
fn a_piece_that_cannot_link_is_refused_before_any_question() {
    let t = program("refuse");
    let target = t.to_str().unwrap();
    let r = gen_driver(target, "u-a", false);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(r.stderr.trim_end(), format!("error: {REFUSAL}"));
    assert!(!t.join("migration/units/u-a").exists());

    let r = gen_driver(target, "u-a", true);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let error = evs.iter().find(|e| e["k"] == "error").expect("error event");
    assert_eq!(error["kind"], "harness", "{error}");
    assert_eq!(error["message"], REFUSAL, "{error}");
    assert_eq!(evs.last().unwrap()["k"], "result");
    assert_eq!(evs.last().unwrap()["exit"], 1);
    assert!(!evs.iter().any(|e| e["k"] == "awaiting"), "{}", r.stdout);
    // Nothing was asked and nothing was written: no hand-off, no try.
    assert!(!t.join("migration/units/u-a").exists());
    let _ = std::fs::remove_dir_all(&t);
}

/// A piece that links on its own, and one that links with the piece it
/// calls: asked as before — the request is handed off.
#[test]
fn a_piece_that_links_is_asked_as_before() {
    let t = program("links");
    let target = t.to_str().unwrap();
    for unit in ["u-b", "u-c"] {
        let r = gen_driver(target, unit, false);
        assert_eq!(r.code, 1, "{unit}: {}", r.stderr);
        assert!(
            r.stderr.contains("error: awaiting response: "),
            "{unit}: {}",
            r.stderr
        );
        assert!(!r.stderr.contains("cannot be tested yet"), "{}", r.stderr);
        let dir = t.join("migration/units").join(unit);
        let requests: Vec<_> = std::fs::read_dir(dir.join("driver-traces"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".request.json"))
            .collect();
        assert_eq!(requests.len(), 1, "{unit}");
        assert_eq!(
            std::fs::read_dir(dir.join("driver-attempts"))
                .unwrap()
                .count(),
            1,
            "{unit}"
        );
    }
    let _ = std::fs::remove_dir_all(&t);
}

/// C that does not compile as the test builds it: refused before any
/// question too, with the compiler's first error line (machine paths
/// scrubbed), the same exit and event as the link refusal, and nothing
/// left in the piece's records.
#[test]
fn a_piece_whose_c_does_not_compile_is_refused_before_any_question() {
    let t = program_with(
        "nocompile",
        &[
            ("d.h", "int d_bad(int x);\n"),
            (
                "d.c",
                "#include \"d.h\"\nint d_bad(int x) { return x + not_declared_anywhere; }\n",
            ),
        ],
    );
    let target = t.to_str().unwrap();
    let lead = "`u-d` cannot be tested yet: its C does not compile as its test builds it — ";
    let check = |sentence: &str| {
        assert!(sentence.starts_with(lead), "{sentence}");
        assert!(sentence.contains("error:"), "{sentence}");
        assert!(sentence.contains("not_declared_anywhere"), "{sentence}");
        assert!(!sentence.contains(target), "a machine path: {sentence}");
        assert!(!sentence.contains('\n'), "{sentence}");
    };
    let r = gen_driver(target, "u-d", false);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let sentence = r
        .stderr
        .trim_end()
        .strip_prefix("error: ")
        .unwrap_or_else(|| panic!("{}", r.stderr));
    check(sentence);
    assert!(!t.join("migration/units/u-d").exists());

    let r = gen_driver(target, "u-d", true);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let error = evs.iter().find(|e| e["k"] == "error").expect("error event");
    assert_eq!(error["kind"], "harness", "{error}");
    check(error["message"].as_str().unwrap());
    assert_eq!(evs.last().unwrap()["exit"], 1);
    assert!(!evs.iter().any(|e| e["k"] == "awaiting"), "{}", r.stdout);
    assert!(!t.join("migration/units/u-d").exists());
    let _ = std::fs::remove_dir_all(&t);
}

/// The chat's request for `unit`'s test program, answered "no test program
/// can be written": the try ends blocked.
fn answer_blocked(t: &Path, unit: &str) {
    let target = t.to_str().unwrap();
    let args = |extra: &[String]| {
        let mut args: Vec<String> = [
            "gen-driver",
            unit,
            "--target",
            target,
            "--provider=external",
            "--model=m",
            "--requester=chat",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        args.extend_from_slice(extra);
        args
    };
    let run = |args: Vec<String>| harness(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let r = run(args(&[]));
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    let chat = t
        .join("migration/units")
        .join(unit)
        .join("driver-traces/chat");
    let key = std::fs::read_dir(&chat)
        .unwrap()
        .filter_map(|e| e.ok())
        .find_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".request.json")
                .map(str::to_string)
        })
        .expect("a request");
    let answer = t.join(format!("answer-{unit}.txt"));
    std::fs::write(&answer, "<blocked>no test program can check it</blocked>\n").unwrap();
    let r = run(args(&[
        format!("--answer={}", answer.display()),
        format!("--answer-key={key}"),
    ]));
    assert!(
        r.stdout.contains("blocked") || r.stderr.contains("blocked"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
}

/// Which pieces `state status` says stay C for lack of a test program.
fn stays_c(t: &Path) -> Vec<String> {
    let r = harness(&["--json", "state", "status", "--target", t.to_str().unwrap()]);
    events(&r)
        .into_iter()
        .filter(|e| e["k"] == "unit" && e["no_test_possible"] == true)
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect()
}

/// Through the real commands: an answer "no test program can be written"
/// holds only for what the piece's test was linked with. `u-b` links
/// nothing else and `u-c` links `u-b` (recorded with the try); a plan that
/// gives `u-b` a piece it needs makes both ordinary pieces again (`u-c`'s
/// test now links `u-a` too, through `u-b`).
#[test]
fn a_blocked_answer_holds_only_for_what_the_test_linked() {
    let t = program("bound");
    answer_blocked(&t, "u-b");
    answer_blocked(&t, "u-c");
    let record = |unit: &str| -> serde_json::Value {
        let dir = t.join("migration/units").join(unit).join("driver-attempts");
        let entry = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap();
        serde_json::from_str(&std::fs::read_to_string(entry.path().join("attempt.json")).unwrap())
            .unwrap()
    };
    assert_eq!(record("u-b")["outcome"], "blocked");
    assert!(record("u-b").get("linked").is_none());
    assert_eq!(record("u-c")["outcome"], "blocked");
    assert_eq!(record("u-c")["linked"], serde_json::json!(["u-b"]));
    assert_eq!(stays_c(&t), ["u-b", "u-c"]);

    // A new plan gives u-b a piece it needs: both are asked again.
    let plan_path = t.join("migration/plan.toml");
    let plan = std::fs::read_to_string(&plan_path).unwrap();
    let edited = plan.replacen("id = \"u-b\"\n", "id = \"u-b\"\nneeds = [\"u-a\"]\n", 1);
    assert_ne!(plan, edited);
    std::fs::write(&plan_path, edited).unwrap();
    assert_eq!(stays_c(&t), Vec::<String>::new());
    // The plan as it was: both answers hold again.
    std::fs::write(&plan_path, plan).unwrap();
    assert_eq!(stays_c(&t), ["u-b", "u-c"]);
    let _ = std::fs::remove_dir_all(&t);
}
