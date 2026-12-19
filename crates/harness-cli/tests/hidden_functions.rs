//! Functions the scan did not see where the compiler made them (the zstd
//! run of 2026-12-19), end to end through a real `project map`:
//! - a header-implemented library (zstd's xxhash.c, which only defines
//!   `XXH_IMPLEMENTATION` and includes xxhash.h) whose names a `-D` flag
//!   and a macro rename (`-DNS=my_`);
//! - a definition the parser never closed (an `#if` and an `#else` that
//!   each open a brace, zstd's `ZSTD_decompressBlock_internal`);
//! - a macro call at file scope above a head (zstd's `HUF_DGEN(fn)`).
//!
//! `scan` says nothing of them, `plan` gives the library file its piece
//! under the built names, and every signature is the function's own.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A scratch folder removed when the test ends — passed or failed.
struct Tmp(PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        common::remove_unless_failed(std::slice::from_ref(&self.0));
    }
}

/// One run of the harness binary.
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

/// Run the harness binary with `args`.
fn harness(args: &[&str]) -> Run {
    let file = harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .env(harness_core::adopt::ADOPTED_ENV, file)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Write `text` at `rel` under `root`.
fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const HASH_H: &str = "#ifndef HASH_H\n#define HASH_H\n\
    #define GLUE2(a, b) a##b\n#define GLUE(a, b) GLUE2(a, b)\n\
    #ifdef NS\n#  define hash_once GLUE(NS, hash_once)\n#  define hash_more GLUE(NS, hash_more)\n#endif\n\
    unsigned hash_once(unsigned x);\nunsigned hash_more(unsigned x);\n\
    #ifdef HASH_IMPLEMENTATION\n\
    unsigned hash_once(unsigned x) { return x * 31u; }\n\
    unsigned hash_more(unsigned x) { return hash_once(x) + 1u; }\n\
    #endif\n#endif\n";

const BLOCK_C: &str = "static int helper(int x) { return x * 2; }\n\n\
    int block_twice(int x)\n{\n    int r = x;\n#if !defined(ONE_WAY)\n    if (r > 0) {\n#else\n    {\n#endif\n        \
    r = helper(r);\n    }\n    return r;\n}\n\n\
    #define MAKE(fn) static int fn(int x) { return x - 1; }\nMAKE(dec)\n\n\
    int use_dec(int x)\n{\n    return dec(x) + block_twice(x);\n}\n";

#[test]
fn functions_the_compiler_made_are_found_and_planned_under_their_built_names() {
    let dir = std::env::temp_dir().join(format!(
        "harness-cli-hidden-{}-{}",
        std::process::id(),
        harness_core::hash::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let tmp = Tmp(dir.canonicalize().unwrap());
    let root = &tmp.0;
    put(root, "src/hash.h", HASH_H);
    put(
        root,
        "src/impl.c",
        "#define HASH_IMPLEMENTATION\n#include \"hash.h\"\n",
    );
    put(
        root,
        "src/user.c",
        "#include \"hash.h\"\nint user(int x) { return (int)hash_more((unsigned)x); }\n",
    );
    put(root, "src/block.c", BLOCK_C);
    put(
        root,
        "migration/tools/l-lib/harness.toml",
        "schema_version = 1\n[target]\nname = \"l-lib\"\nsource_dir = \"src\"\n",
    );
    let target = root.to_str().unwrap();
    let map = harness(&["project", "map", "--target", target, "--flags", "-DNS=my_"]);
    assert_eq!(map.code, 0, "{}{}", map.stdout, map.stderr);
    let made = std::fs::read_to_string(root.join("migration/map/project-map.json")).unwrap();
    assert!(made.contains("my_hash_more"), "{made}");

    let tool = ["--target", target, "--tool", "l-lib"];
    let run = |cmd: &str| {
        let mut args = vec![cmd];
        args.extend(tool);
        harness(&args)
    };
    let scan = run("scan");
    assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
    assert!(
        !scan.stdout.contains("the compiler made"),
        "{}",
        scan.stdout
    );

    let plan = run("plan");
    assert_eq!(plan.code, 0, "{}{}", plan.stdout, plan.stderr);
    let plan_doc =
        harness_core::plan::Plan::load(&root.join("migration/tools/l-lib/plan.toml")).unwrap();
    let unit = |id: &str| {
        plan_doc
            .units
            .iter()
            .find(|u| u.id == id)
            .unwrap_or_else(|| panic!("{id} in {plan_doc:?}"))
    };
    let lib = unit("u-impl");
    assert_eq!(lib.files, ["src/impl.c"]);
    assert_eq!(lib.symbols, ["hash_more", "hash_once"]);
    assert_eq!(
        lib.interface,
        [
            "unsigned hash_more(unsigned x)",
            "unsigned hash_once(unsigned x)"
        ]
    );
    let renamed: Vec<(&str, &str)> = lib
        .link_names
        .iter()
        .map(|(s, b)| (s.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        renamed,
        [("hash_more", "my_hash_more"), ("hash_once", "my_hash_once")]
    );
    assert!(lib.build_only.is_empty() && lib.not_built.is_empty());
    assert_eq!(unit("u-user").depends_on, ["u-impl"]);
    let block = unit("u-block");
    assert_eq!(block.symbols, ["block_twice", "use_dec"]);
    assert_eq!(
        block.interface,
        ["int block_twice(int x)", "int use_dec(int x)"]
    );
    assert!(block.build_only.is_empty() && block.not_built.is_empty());
}
