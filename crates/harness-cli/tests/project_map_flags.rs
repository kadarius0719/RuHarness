//! `harness project map --flags` through the binary: the build statement
//! written from the example the map proposes, then the map made under it,
//! in one run — and its refusals, which change nothing. Every child runs
//! with the test process's own adoption file.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh, canonical temporary folder, removed on drop.
struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!(
            "harness-cli-map-flags-{tag}-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir.canonicalize().unwrap())
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn arg(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn config(&self) -> Option<String> {
        std::fs::read_to_string(self.0.join("migration/map/config.toml")).ok()
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        common::remove_unless_failed(std::slice::from_ref(&self.0));
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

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

fn map_json(root: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(root.join("migration/map/project-map.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// A program of two files whose build passes `-DGREETING=2` and
/// `-Iinclude`, with a Makefile: without the flags it does not compile.
fn needs_flags(tmp: &Tmp) {
    tmp.write("include/greet.h", "int greet(void);\n");
    tmp.write(
        "greet.c",
        "#include \"greet.h\"\nint greet(void) { return GREETING; }\n",
    );
    tmp.write(
        "main.c",
        "#include <stdio.h>\n#include \"greet.h\"\n\
         int main(void) { printf(\"%d\\n\", greet()); return 0; }\n",
    );
    tmp.write(
        "Makefile",
        "all:\n\tcc -DGREETING=2 -Iinclude greet.c main.c\n",
    );
}

/// A program that needs nothing from its build.
fn plain(tmp: &Tmp) {
    tmp.write(
        "main.c",
        "#include <stdio.h>\nint main(void) { printf(\"hi\\n\"); return 0; }\n",
    );
}

#[test]
fn empty_flags_state_a_build_with_none_and_the_map_is_no_longer_a_guess() {
    let tmp = Tmp::new("empty");
    plain(&tmp);
    let run = harness(&["project", "map", "--target", tmp.arg(), "--flags", ""]);
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    // The example the map proposes, as it stands: no build files, so plain.
    assert_eq!(
        tmp.config().unwrap(),
        harness_oracle::projectmap::config::example("stated")
    );
    assert!(
        run.stdout.contains(
            "project map: wrote migration/map/config.toml (configuration plain, no flags); \
             mapping under it"
        ),
        "{}",
        run.stdout
    );
    let map = map_json(&tmp.0);
    assert_eq!(map["configuration"]["source"], "stated", "{map}");
    assert_eq!(map["configuration"]["name"], "plain");
    assert!(map["configuration"].get("proposed").is_none(), "{map}");
    assert!(
        run.stdout
            .contains("next, make a program or library a tool with `harness project accept <id>`"),
        "{}",
        run.stdout
    );
    // A second map, with no --flags, keeps it the person's: not proposed.
    let again = harness(&["project", "map", "--target", tmp.arg()]);
    assert_eq!(again.code, 0, "{}{}", again.stdout, again.stderr);
    assert_eq!(map_json(&tmp.0)["configuration"]["source"], "stated");
}

#[test]
fn two_flags_are_written_in_order_and_the_program_links() {
    let tmp = Tmp::new("two");
    needs_flags(&tmp);
    // Without them the program does not compile, and the map is a guess.
    let guess = harness(&["project", "map", "--target", tmp.arg()]);
    assert_eq!(guess.code, 0, "{}{}", guess.stdout, guess.stderr);
    assert_eq!(map_json(&tmp.0)["configuration"]["source"], "guessed");
    let run = harness(&[
        "project",
        "map",
        "--target",
        tmp.arg(),
        "--flags=-DGREETING=2  -Iinclude",
    ]);
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    let text = tmp.config().unwrap();
    assert!(
        text.starts_with(
            "[[configuration]]\nname = \"make\"\nfrom = \"make\"\n\
             flags = [\"-DGREETING=2\", \"-Iinclude\"]  # "
        ),
        "{text}"
    );
    let map = map_json(&tmp.0);
    assert_eq!(map["configuration"]["source"], "stated", "{map}");
    assert_eq!(
        map["configuration"]["flags"],
        serde_json::json!(["-DGREETING=2", "-Iinclude"])
    );
    assert!(
        run.stdout
            .contains("(configuration make, flags -DGREETING=2 -Iinclude)"),
        "{}",
        run.stdout
    );
    assert!(
        !guess.stdout.contains("link check: linked") && run.stdout.contains("link check: linked"),
        "{}\n---\n{}",
        guess.stdout,
        run.stdout
    );
}

#[test]
fn a_refused_flag_is_named_and_nothing_is_written() {
    let tmp = Tmp::new("refused");
    plain(&tmp);
    let run = harness(&[
        "project",
        "map",
        "--target",
        tmp.arg(),
        "--flags",
        "-DOK -Wall -I",
    ]);
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr.contains("--flags: ")
            && run.stderr.contains("`-I` has no path joined to it")
            && run.stderr.contains("`-Wall`")
            && run
                .stderr
                .contains("nothing was written and the project was not mapped"),
        "{}",
        run.stderr
    );
    // A first run refused leaves no migration folder.
    assert!(!tmp.0.join("migration").exists());
}

#[test]
fn a_statement_written_by_flags_is_replaced_by_flags() {
    let tmp = Tmp::new("replace");
    plain(&tmp);
    let first = harness(&["project", "map", "--target", tmp.arg(), "--flags", ""]);
    assert_eq!(first.code, 0, "{}{}", first.stdout, first.stderr);
    let run = harness(&[
        "project",
        "map",
        "--target",
        tmp.arg(),
        "--flags",
        "-DOTHER",
    ]);
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    assert_eq!(
        tmp.config().unwrap(),
        harness_oracle::projectmap::config::statement("stated", &["-DOTHER".to_string()])
    );
    assert_eq!(
        map_json(&tmp.0)["configuration"]["flags"],
        serde_json::json!(["-DOTHER"])
    );
}

#[test]
fn a_folder_that_is_not_there_is_refused_by_name() {
    let tmp = Tmp::new("nowhere");
    plain(&tmp);
    let run = harness(&[
        "project",
        "map",
        "--target",
        tmp.arg(),
        "--flags",
        "-Inowhere",
    ]);
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr.contains(
            "the flag `-Inowhere` names the folder nowhere, which is not in the project; name a \
             folder that is there"
        ),
        "{}",
        run.stderr
    );
    assert!(!tmp.0.join("migration").exists());
}

#[test]
fn an_existing_statement_is_refused_and_kept() {
    let tmp = Tmp::new("exists");
    plain(&tmp);
    // A statement that says more than its flags: a header of the system's.
    tmp.write(
        "migration/map/config.toml",
        "[[configuration]]\nname = \"plain\"\nfrom = \"stated\"\nflags = []\n\
         system_headers = [\"unistd.h\"]\n",
    );
    let first = harness(&["project", "map", "--target", tmp.arg()]);
    assert_eq!(first.code, 0, "{}{}", first.stdout, first.stderr);
    let before = tmp.config().unwrap();
    let map_before =
        std::fs::read(tmp.0.join("migration/map/project-map.json")).expect("the first map");
    let run = harness(&[
        "project",
        "map",
        "--target",
        tmp.arg(),
        "--flags",
        "-DOTHER",
    ]);
    assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr.contains(
            "migration/map/config.toml already states how the project is built in more than \
             flags, so --flags writes nothing: change the flags there, or remove the file and \
             run this again"
        ),
        "{}",
        run.stderr
    );
    assert_eq!(tmp.config().unwrap(), before);
    assert_eq!(
        std::fs::read(tmp.0.join("migration/map/project-map.json")).unwrap(),
        map_before,
        "the map is not made again"
    );
}

#[test]
fn flags_and_a_configuration_name_are_a_usage_error() {
    let tmp = Tmp::new("conflict");
    plain(&tmp);
    let run = harness(&[
        "project",
        "map",
        "--target",
        tmp.arg(),
        "--flags",
        "",
        "--configuration",
        "make",
    ]);
    assert_eq!(run.code, 2, "{}{}", run.stdout, run.stderr);
    assert!(!tmp.0.join("migration").exists());
}
