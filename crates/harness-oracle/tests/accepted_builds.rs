//! The accepted pieces a check links are built once per check, several at
//! a time, and the verdict is the same as one after another would give it:
//! a caller that calls four accepted pieces (three whose Rust builds, one
//! whose crate does not, linked as its C), judged with its whole program,
//! where the same four are the program's other accepted pieces too.
//! The check of its test program compiles its C a few at a time and gives
//! the same record as one compile after another.

mod common;

use common::{write, TempDir};
use harness_core::deps::DependencyKind;
use harness_core::facts::{FileRecord, RefRecord, SymbolRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, Plan, TargetContext, Verdict};
use harness_oracle::{validate_driver, with_build_jobs, CAbiDifferential};
use std::path::Path;

/// The pieces the caller calls, with each one's multiplier.
const LEAVES: [(&str, i32); 4] = [("a", 3), ("b", 5), ("c", 7), ("d", 11)];
/// The one whose crate does not build: linked as its C.
const BROKEN: &str = "c";

fn file(path: &str, includes: &[String]) -> FileRecord {
    FileRecord {
        path: path.into(),
        hash: String::new(),
        includes: includes.to_vec(),
    }
}

fn symbol(name: &str, path: &str, signature: &str) -> SymbolRecord {
    SymbolRecord {
        name: name.into(),
        kind: "function".into(),
        file: path.into(),
        visibility: "public".into(),
        signature: signature.into(),
        span: (1, 3),
    }
}

fn call(from: &str, path: &str, to: &str, resolved: bool) -> RefRecord {
    RefRecord {
        from: from.into(),
        file: path.into(),
        to: to.into(),
        refkind: "call".into(),
        resolved,
    }
}

fn crate_toml(name: &str) -> String {
    format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n\
         [profile.release]\npanic = \"abort\"\n"
    )
}

/// Lay the project out under `root`; the caller is `u-caller`.
fn lay_out(root: &Path) -> TargetContext {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"many\"\nsource_dir = \"src/many\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
         [oracle.whole_program]\nargs = [\"-c\"]\n",
    );
    let mut files = Vec::new();
    let mut symbols = Vec::new();
    let mut refs = Vec::new();
    let mut plan = String::from("schema_version = 1\ntarget = \"many\"\n\n");
    let headers: Vec<String> = LEAVES
        .iter()
        .map(|(l, _)| format!("src/many/leaf_{l}.h"))
        .collect();
    let mut caller_c = String::new();
    for (l, k) in LEAVES {
        let (c, h) = (
            format!("src/many/leaf_{l}.c"),
            format!("src/many/leaf_{l}.h"),
        );
        write(&root.join(&h), &format!("int leaf_{l}(int v);\n"));
        write(
            &root.join(&c),
            &format!(
                "#include \"leaf_{l}.h\"\nint leaf_{l}(int v) {{ return (int)((unsigned)v * \
                 {k}u + 1u); }}\n"
            ),
        );
        caller_c.push_str(&format!("#include \"leaf_{l}.h\"\n"));
        files.push(file(&c, std::slice::from_ref(&h)));
        files.push(file(&h, &[]));
        symbols.push(symbol(
            &format!("leaf_{l}"),
            &c,
            &format!("int leaf_{l}(int v)"),
        ));
        refs.push(call(
            "caller_all",
            "src/many/caller.c",
            &format!("leaf_{l}"),
            true,
        ));
        let crate_name = format!("leaf_{l}_rs");
        let dir = root.join(format!("migration/units/u-{l}/{crate_name}"));
        write(&dir.join("Cargo.toml"), &crate_toml(&crate_name));
        let body = if l == BROKEN {
            "this is not Rust\n".to_string()
        } else {
            format!(
                "#[no_mangle]\npub extern \"C\" fn leaf_{l}(v: i32) -> i32 {{\n    \
                 (v as u32).wrapping_mul({k}).wrapping_add(1) as i32\n}}\n"
            )
        };
        write(&dir.join("src/lib.rs"), &body);
        write(
            &root.join(format!("migration/units/u-{l}/driver.c")),
            &format!(
                "#include <stdio.h>\n#include \"leaf_{l}.h\"\nint main(void) {{ for (int v = \
                 -9; v < 9; v++) printf(\"%d\\n\", leaf_{l}(v)); return 0; }}\n"
            ),
        );
        plan.push_str(&format!(
            "[[unit]]\nid = \"u-{l}\"\nstatus = \"verified\"\nfiles = [\"{c}\"]\n\
             symbols = [\"leaf_{l}\"]\ninterface = [\"int leaf_{l}(int v)\"]\ndepends_on = []\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-{l}/driver.c\"\nrust_crate = \"{crate_name}\"\n\
             replaces = [\"{c}\"]\n\n"
        ));
    }
    caller_c.push_str("#include \"caller.h\"\nint caller_all(int n) {\n  unsigned s = 0;\n");
    caller_c.push_str("  for (int i = 0; i < n; i++) s += (unsigned)(");
    caller_c.push_str(
        &LEAVES
            .iter()
            .map(|(l, _)| format!("leaf_{l}(i)"))
            .collect::<Vec<_>>()
            .join(" ^ "),
    );
    caller_c.push_str(");\n  return (int)(s % 100000u);\n}\n");
    write(&root.join("src/many/caller.h"), "int caller_all(int n);\n");
    write(&root.join("src/many/caller.c"), &caller_c);
    let mut caller_includes = headers.clone();
    caller_includes.push("src/many/caller.h".into());
    caller_includes.sort();
    files.push(file("src/many/caller.c", &caller_includes));
    files.push(file("src/many/caller.h", &[]));
    symbols.push(symbol(
        "caller_all",
        "src/many/caller.c",
        "int caller_all(int n)",
    ));
    write(
        &root.join("src/many/main.c"),
        "#include <stdio.h>\n#include \"caller.h\"\n\
         int main(int argc, char** argv) {\n  int count = 0, c;\n\
         FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n  if (!f) return 2;\n\
         while ((c = fgetc(f)) != EOF) count++;\n  fclose(f);\n\
         printf(\"%d\\n\", caller_all(count % 50));\n  return 0;\n}\n",
    );
    files.push(file("src/many/main.c", &["src/many/caller.h".to_string()]));
    symbols.push(symbol(
        "main",
        "src/many/main.c",
        "int main(int argc, char** argv)",
    ));
    refs.push(call("main", "src/many/main.c", "caller_all", true));
    refs.push(call("main", "src/many/main.c", "fopen", false));
    refs.push(call("main", "src/many/main.c", "printf", false));
    write(
        &root.join("migration/units/u-caller/driver.c"),
        "#include <stdio.h>\n#include \"caller.h\"\nint main(void) { for (int n = -3; n <= \
         60; n++) printf(\"%d %d\\n\", n, caller_all(n)); return 0; }\n",
    );
    let deps: Vec<String> = LEAVES.iter().map(|(l, _)| format!("\"u-{l}\"")).collect();
    plan.push_str(&format!(
        "[[unit]]\nid = \"u-caller\"\nstatus = \"pending\"\nfiles = [\"src/many/caller.c\"]\n\
         symbols = [\"caller_all\"]\ninterface = [\"int caller_all(int n)\"]\n\
         depends_on = [{}]\n\n\
         [unit.oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-caller/driver.c\"\nrust_crate = \"caller_rs\"\n\
         replaces = [\"src/many/caller.c\"]\n",
        deps.join(", ")
    ));
    write(&root.join("migration/plan.toml"), &plan);
    let externs: String = LEAVES
        .iter()
        .map(|(l, _)| format!("    fn leaf_{l}(v: i32) -> i32;\n"))
        .collect();
    let xor: String = LEAVES
        .iter()
        .map(|(l, _)| format!("leaf_{l}(i)"))
        .collect::<Vec<_>>()
        .join(" ^ ");
    let dir = root.join("migration/units/u-caller/caller_rs");
    write(&dir.join("Cargo.toml"), &crate_toml("caller_rs"));
    write(
        &dir.join("src/lib.rs"),
        &format!(
            "extern \"C\" {{\n{externs}}}\n#[no_mangle]\npub extern \"C\" fn caller_all(n: i32) \
             -> i32 {{\n    let mut s: u32 = 0;\n    let mut i = 0;\n    while i < n {{\n        \
             s = s.wrapping_add(unsafe {{ {xor} }} as u32);\n        i += 1;\n    }}\n    \
             (s % 100000) as i32\n}}\n"
        ),
    );
    Facts {
        frontend: "test-inline".to_string(),
        files,
        symbols,
        refs,
    }
    .store(&root.join("migration/facts.jsonl"))
    .expect("facts stored");
    harness_core::adopt::testing::adopt(root);
    TargetContext::load(root).expect("target loads")
}

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One worker and four give the same verdict, byte for byte as stored:
/// the same dependencies in the same order with the same digests, the
/// broken crate linked as its C, the whole program built with the others.
#[test]
fn the_verdict_is_the_same_with_one_worker_and_with_several() {
    let tmp = TempDir::new("accepted-builds");
    let target = lay_out(tmp.path());
    let unit = Plan::load(&tmp.path().join("migration/plan.toml"))
        .expect("plan")
        .unit("u-caller")
        .expect("unit")
        .clone();
    let stored = |jobs: usize, name: &str| {
        let verdict =
            with_build_jobs(jobs, || CAbiDifferential.verify(&target, &unit)).expect("oracle runs");
        let path = tmp.path().join(name);
        verdict.store(&path).expect("stored");
        (verdict, std::fs::read(&path).expect("read back"))
    };
    let (one, one_bytes) = stored(1, "one.json");
    assert!(one.green, "{}", describe(&one));
    let kinds: Vec<(String, DependencyKind)> = one
        .inputs
        .dependencies
        .iter()
        .map(|d| (d.unit.clone(), d.kind))
        .collect();
    assert_eq!(
        kinds,
        LEAVES
            .iter()
            .map(|(l, _)| (
                format!("u-{l}"),
                if *l == BROKEN {
                    DependencyKind::C
                } else {
                    DependencyKind::Rust
                }
            ))
            .collect::<Vec<_>>(),
        "{}",
        describe(&one)
    );
    assert!(
        one.checks
            .iter()
            .any(|c| c.name.starts_with("whole-program:")),
        "{}",
        describe(&one)
    );
    // Several at a time, the crates built already; then from clean target
    // folders, so the builds really run side by side.
    let (_, many_bytes) = stored(4, "many.json");
    assert_eq!(
        String::from_utf8_lossy(&one_bytes),
        String::from_utf8_lossy(&many_bytes)
    );
    for (l, _) in LEAVES {
        let _ = std::fs::remove_dir_all(
            tmp.path()
                .join(format!("migration/units/u-{l}/leaf_{l}_rs/target")),
        );
    }
    let (_, fresh_bytes) = stored(4, "fresh.json");
    assert_eq!(
        String::from_utf8_lossy(&one_bytes),
        String::from_utf8_lossy(&fresh_bytes)
    );
}

/// The check of a test program compiles the C files of each of its builds
/// (-O2, -O0, the sanitizers) and the trial changes' callee objects a few
/// at a time: the stored record is the same, byte for byte, with one
/// compile at a time and with four.
#[test]
fn the_test_programs_record_is_the_same_with_one_worker_and_with_several() {
    let tmp = TempDir::new("test-program-builds");
    let target = lay_out(tmp.path());
    let unit = Plan::load(&tmp.path().join("migration/plan.toml"))
        .expect("plan")
        .unit("u-caller")
        .expect("unit")
        .clone();
    let driver = tmp.path().join("migration/units/u-caller/driver.c");
    let stored = |jobs: usize, name: &str| {
        let validation = with_build_jobs(jobs, || validate_driver(&target, &unit, &driver))
            .expect("the check runs");
        let path = tmp.path().join(name);
        validation.store(&path).expect("stored");
        (validation, std::fs::read(&path).expect("read back"))
    };
    let (one, one_bytes) = stored(1, "one.json");
    // Every build ran: each check before the trial changes passed, and the
    // trial changes ran (this test program does not catch them all, which
    // does not matter here).
    let said = one
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n");
    let (last, before) = one.checks.split_last().expect("checks");
    assert_eq!(last.name, "mutation", "{said}");
    assert!(before.iter().all(|c| c.passed), "{said}");
    assert!(one.mutation.is_some(), "{said}");
    // The four pieces it calls are linked as their C into every build.
    assert_eq!(one.inputs.dependencies.len(), LEAVES.len());
    let (_, many_bytes) = stored(4, "many.json");
    assert_eq!(
        String::from_utf8_lossy(&one_bytes),
        String::from_utf8_lossy(&many_bytes)
    );
}
