//! The kept C program's tests: a folder taken only when it is complete and
//! unchanged, one folder per fingerprint, and the first build's pool giving
//! what one compile after another gives.

use super::*;
use crate::perf::build::{build_program_with, pool, whole_cc_into};
use crate::testutil::ToolBench;

/// A three-file program under the bench's root: `a.c` and `util.c` behind
/// `a.h`, `main.c` printing what they give.
fn lay_out(bench: &ToolBench) -> PathBuf {
    let root = bench.root().canonicalize().expect("root");
    put(
        &root,
        "harness.toml",
        "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    put(
        &root,
        "src/a.h",
        "#define SCALE 1\nint a_next(int x);\nint twice(int x);\n",
    );
    put(
        &root,
        "src/a.c",
        "#include \"a.h\"\nint a_next(int x) { return x + 5; }\n",
    );
    put(
        &root,
        "src/util.c",
        "#include \"a.h\"\nint twice(int x) { return 2 * x; }\n",
    );
    put(
        &root,
        "src/main.c",
        "#include <stdio.h>\n#include \"a.h\"\n\
         int main(void) { printf(\"%d\\n\", twice(a_next(1)) * SCALE); return 0; }\n",
    );
    harness_core::adopt::testing::adopt(&root);
    root
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
    std::fs::write(&p, text).expect("write");
}

/// One all-C build of the bench's program, as the whole-program check asks
/// for it: what it gave and the stretches it timed.
struct Run {
    kept: Option<Kept>,
    parts: Vec<String>,
}

fn run(bench: &ToolBench, keep: bool) -> Run {
    let root = bench.root().canonicalize().expect("root");
    let target = harness_core::TargetContext::load(&root).expect("target");
    let base = Base::resolve(&target, "kept", &["cc"]).expect("base");
    let c_files = crate::program_c_files_in(&base, "kept").expect("c files");
    let build_root = bench.build_root().canonicalize().expect("build root");
    let unit = build_root.join("u");
    std::fs::create_dir_all(&unit).expect("unit dir");
    let all = AllC {
        base: &base,
        link_args: &[],
        runner: bench.runner(),
        build_root: &build_root,
        c_files: &c_files,
        keep,
    };
    let mut watch = Stopwatch::start();
    watch.check("whole-program");
    let kept = whole_c(&all, &unit.join("whole_c"), &mut watch).expect("builds");
    let times = watch.finish();
    let parts = times.checks[0]
        .parts
        .iter()
        .map(|p| p.name.clone())
        .collect();
    Run { kept, parts }
}

/// What the built program prints.
fn prints(bench: &ToolBench) -> String {
    let bin = bench.build_root().join("u/whole_c");
    let out = std::process::Command::new(bin).output().expect("runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The kept folders, by name.
fn folders(bench: &ToolBench) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(bench.build_root().join(KEPT_DIR))
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn the_folder(bench: &ToolBench) -> PathBuf {
    let names = folders(bench);
    assert_eq!(names.len(), 1, "{names:?}");
    bench.build_root().join(KEPT_DIR).join(&names[0])
}

#[test]
fn a_second_check_takes_the_kept_program_and_its_objects() {
    let bench = ToolBench::new("kept-twice");
    lay_out(&bench);
    let cold = run(&bench, true);
    assert_eq!(cold.parts, [PART_LOOK, PART_BUILT]);
    assert!(cold.kept.is_some());
    assert_eq!(prints(&bench), "12\n");
    let dir = the_folder(&bench);
    // The objects named as the all-C build names them, the program, and
    // the marker; the build's own object folder gone (moved).
    let mut held: Vec<String> = std::fs::read_dir(&dir)
        .expect("folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    held.sort();
    assert_eq!(
        held,
        ["001-a.o", "002-main.o", "003-util.o", MARKER, PROGRAM]
    );
    assert!(!bench.build_root().join("u/whole_c.obj").exists());
    let marker = std::fs::read_to_string(dir.join(MARKER)).expect("marker");
    assert!(
        marker.starts_with(&format!("{HEADER}\nkey blake3:")),
        "{marker}"
    );
    // What the compiles read, the project's header among them.
    assert!(marker.contains("/src/a.h\n"), "{marker}");

    std::fs::remove_file(bench.build_root().join("u/whole_c")).expect("remove");
    let warm = run(&bench, true);
    assert_eq!(warm.parts, [PART_LOOK, PART_KEPT]);
    assert_eq!(prints(&bench), "12\n", "the kept program, copied back");
    assert_eq!(the_folder(&bench), dir, "the same folder");
    let kept = warm.kept.expect("kept");
    let a = bench.root().canonicalize().expect("root").join("src/a.c");
    let object = kept.object_of(&a).expect("a.c's object");
    assert_eq!(object.path, dir.join("001-a.o"));
    object.check().expect("as built");
}

#[test]
fn a_folder_without_its_marker_or_with_a_part_altered_is_built_again() {
    let bench = ToolBench::new("kept-damaged");
    lay_out(&bench);
    run(&bench, true);
    let dir = the_folder(&bench);
    let built_object = std::fs::read(dir.join("002-main.o")).expect("object");

    // No marker: never taken, built from nothing.
    std::fs::remove_file(dir.join(MARKER)).expect("remove marker");
    let again = run(&bench, true);
    assert_eq!(again.parts, [PART_LOOK, PART_BUILT]);
    assert!(dir.join(MARKER).is_file(), "the marker is back");

    // A kept object altered: built again, the object as the compiler
    // gives it.
    std::fs::write(dir.join("002-main.o"), b"not an object").expect("alter");
    let again = run(&bench, true);
    assert_eq!(again.parts, [PART_LOOK, PART_BUILT]);
    assert_eq!(
        std::fs::read(dir.join("002-main.o")).expect("object"),
        built_object
    );
    assert_eq!(prints(&bench), "12\n");

    // The kept program altered: the same.
    std::fs::write(dir.join(PROGRAM), b"#!/bin/sh\necho 99\n").expect("alter");
    let again = run(&bench, true);
    assert_eq!(again.parts, [PART_LOOK, PART_BUILT]);
    assert_eq!(prints(&bench), "12\n");

    // A part replaced by a link to a copy of itself: never taken.
    // (In the ledger's build folder: a new file of the project would be a
    // new fingerprint.)
    let elsewhere = bench.build_root().join("elsewhere.o");
    std::fs::copy(dir.join("001-a.o"), &elsewhere).expect("copy");
    std::fs::remove_file(dir.join("001-a.o")).expect("remove");
    std::os::unix::fs::symlink(&elsewhere, dir.join("001-a.o")).expect("link");
    let again = run(&bench, true);
    assert_eq!(again.parts, [PART_LOOK, PART_BUILT]);
    assert!(!std::fs::symlink_metadata(dir.join("001-a.o"))
        .expect("object")
        .file_type()
        .is_symlink());

    // A file the compiles read, as the marker lists it, with other bytes
    // recorded: built again.
    let marker = std::fs::read_to_string(dir.join(MARKER)).expect("marker");
    let line = marker
        .lines()
        .find(|l| l.starts_with("read ") && l.ends_with("/src/a.h"))
        .expect("a.h is listed")
        .to_string();
    // `read <blake3:64 hex> <path>`.
    let path = &line["read ".len() + hash::HASH_PREFIX.len() + 64 + 1..];
    let forged = format!("read {} {path}", hash::bytes_hash(b"other"));
    std::fs::write(dir.join(MARKER), marker.replace(&line, &forged)).expect("forge");
    let again = run(&bench, true);
    assert_eq!(again.parts, [PART_LOOK, PART_BUILT]);
    let healed = run(&bench, true);
    assert_eq!(healed.parts, [PART_LOOK, PART_KEPT]);
}

#[test]
fn a_changed_c_file_or_header_is_a_new_folder_and_the_old_one_goes() {
    let bench = ToolBench::new("kept-change");
    let root = lay_out(&bench);
    run(&bench, true);
    let first = folders(&bench);
    assert_eq!(first.len(), 1);

    put(
        &root,
        "src/util.c",
        "#include \"a.h\"\nint twice(int x) { return 3 * x; }\n",
    );
    let changed = run(&bench, true);
    assert_eq!(changed.parts, [PART_LOOK, PART_BUILT]);
    assert_eq!(prints(&bench), "18\n", "the changed C, not the kept");
    let second = folders(&bench);
    assert_eq!(second.len(), 1, "{second:?}");
    assert_ne!(first, second, "two fingerprints never share a folder");

    put(
        &root,
        "src/a.h",
        "#define SCALE 10\nint a_next(int x);\nint twice(int x);\n",
    );
    let changed = run(&bench, true);
    assert_eq!(changed.parts, [PART_LOOK, PART_BUILT]);
    assert_eq!(prints(&bench), "180\n", "the changed header, not the kept");
    let third = folders(&bench);
    assert_eq!(third.len(), 1, "{third:?}");
    assert_ne!(third, second);

    // A new file in the project, even one no include names yet, is a new
    // fingerprint: a header added where an include would find it first.
    put(&root, "src/notes.txt", "nothing\n");
    let added = run(&bench, true);
    assert_eq!(added.parts, [PART_LOOK, PART_BUILT]);
    assert_ne!(folders(&bench), third);

    // The ledger's own files are not the program's.
    put(&root, "migration/units/u/anything.rs", "// model's\n");
    let same = run(&bench, true);
    assert_eq!(same.parts, [PART_LOOK, PART_KEPT]);
}

#[test]
fn without_keeping_nothing_is_kept() {
    let bench = ToolBench::new("kept-off");
    lay_out(&bench);
    let off = run(&bench, false);
    assert_eq!(off.parts, [PART_BUILT]);
    assert!(off.kept.is_none());
    assert_eq!(prints(&bench), "12\n");
    assert!(folders(&bench).is_empty());
    assert!(!bench.build_root().join("u/whole_c.obj").exists());
}

/// The real-inputs check and the export link the all-C program from the
/// kept objects when they are current: the program is, byte for byte, the
/// one a build at the same place links; without a kept folder it is built
/// and kept; without keeping, built and nothing kept.
#[test]
fn a_check_that_only_runs_the_c_links_the_kept_objects() {
    let bench = ToolBench::new("kept-link-only");
    let root = lay_out(&bench);
    let target = harness_core::TargetContext::load(&root).expect("target");
    let base = Base::resolve(&target, "kept", &["cc"]).expect("base");
    let c_files = crate::program_c_files_in(&base, "kept").expect("c files");
    let build_root = bench.build_root().canonicalize().expect("build root");
    let other = build_root.join("other");
    std::fs::create_dir_all(&other).expect("dir");
    let out = other.join("tool");
    let all = |keep: bool| AllC {
        base: &base,
        link_args: &[],
        runner: bench.runner(),
        build_root: &build_root,
        c_files: &c_files,
        keep,
    };
    // As the old code built it, at the same place.
    whole_cc_into(&base, &[], bench.runner(), &out, &c_files).expect("builds");
    let built = std::fs::read(&out).expect("program");
    std::fs::remove_file(&out).expect("removed");
    // Nothing kept: built and kept.
    assert!(!link_c(&all(true), &out).expect("builds"), "built");
    assert_eq!(std::fs::read(&out).expect("program"), built);
    let dir = the_folder(&bench);
    let marker = std::fs::read(dir.join(MARKER)).expect("marker");
    // Kept: only the link runs, the same program, the folder unchanged.
    std::fs::remove_file(&out).expect("removed");
    assert!(link_c(&all(true), &out).expect("links"), "taken");
    assert_eq!(std::fs::read(&out).expect("program"), built);
    assert_eq!(std::fs::read(dir.join(MARKER)).expect("marker"), marker);
    assert!(!other.join("tool.obj").exists(), "no objects left behind");
    // A whole-program check then takes what it kept.
    assert!(run(&bench, true).kept.is_some());
    // Without keeping: built, the kept folder neither taken nor touched.
    std::fs::remove_file(&out).expect("removed");
    assert!(!link_c(&all(false), &out).expect("builds"));
    assert_eq!(std::fs::read(&out).expect("program"), built);
    assert_eq!(folders(&bench).len(), 1);
}

#[test]
fn a_link_in_place_of_the_kept_folders_is_removed_never_followed() {
    let bench = ToolBench::new("kept-link");
    lay_out(&bench);
    let elsewhere = bench.root().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("dir");
    std::os::unix::fs::symlink(&elsewhere, bench.build_root().join(KEPT_DIR)).expect("link");
    run(&bench, true);
    assert!(
        !std::fs::symlink_metadata(bench.build_root().join(KEPT_DIR))
            .expect("folder")
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        std::fs::read_dir(&elsewhere).expect("dir").count(),
        0,
        "nothing written through the link"
    );
}

/// `n` C files, `main.c` calling a function of each other one.
fn many_files(root: &Path, n: usize, broken: &[usize]) {
    put(
        root,
        "harness.toml",
        "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    let mut calls = String::new();
    for i in 0..n {
        let body = if broken.contains(&i) {
            format!("int f{i}(int x) {{ return x + undeclared_{i}; }}\n")
        } else {
            format!("int f{i}(int x) {{ return x + {i}; }}\n")
        };
        put(root, &format!("src/f{i:02}.c"), &body);
        put(
            root,
            &format!("src/f{i:02}.h"),
            &format!("int f{i}(int x);\n"),
        );
        calls.push_str(&format!("#include \"f{i:02}.h\"\n"));
    }
    let sum: String = (0..n).map(|i| format!(" + f{i}(1)")).collect();
    put(
        root,
        "src/main.c",
        &format!("#include <stdio.h>\n{calls}int main(void) {{ printf(\"%d\\n\", 0{sum}); return 0; }}\n"),
    );
    harness_core::adopt::testing::adopt(root);
}

/// The pool: more files than workers, fewer, one — the same objects under
/// the same names, linked into a program that prints the same.
#[test]
fn the_pool_builds_what_one_compile_after_another_builds() {
    let bench = ToolBench::new("kept-pool");
    let root = bench.root().canonicalize().expect("root");
    many_files(&root, 6, &[]);
    let target = harness_core::TargetContext::load(&root).expect("target");
    let base = Base::resolve(&target, "kept", &["cc"]).expect("base");
    let c_files = crate::program_c_files_in(&base, "kept").expect("c files");
    assert_eq!(c_files.len(), 7);
    let dir = bench.build_root().canonicalize().expect("build root");
    let compile = Compile {
        runner: bench.runner(),
        cflags: &[],
        strict: true,
    };
    let build_with = |name: &str, workers: usize| -> Vec<(String, String)> {
        let out = dir.join(name);
        let how = How {
            prebuilt: &|_| None,
            workers,
            objects_after: AfterLink::Keep,
        };
        let objects = build_program_with(
            &compile,
            &base,
            &[],
            &out,
            &c_files,
            &|c| base.file_args(c),
            &how,
        )
        .expect("runs")
        .expect("links");
        let ran = std::process::Command::new(&out).output().expect("runs");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "21\n");
        objects
            .iter()
            .map(|o| {
                (
                    o.path
                        .file_name()
                        .expect("name")
                        .to_string_lossy()
                        .into_owned(),
                    o.digest.clone(),
                )
            })
            .collect()
    };
    let one = build_with("one", 1);
    assert_eq!(one.len(), 7);
    assert_eq!(one[0].0, "001-f00.o");
    assert_eq!(one[6].0, "007-main.o");
    assert_eq!(build_with("two", 2), one, "more files than workers");
    assert_eq!(build_with("many", 16), one, "fewer files than workers");
}

/// A file that does not compile: the pooled build's error is the one the
/// build of one compile after another gives — the first broken file's in
/// file order, whichever finished first.
#[test]
fn a_file_that_does_not_compile_gives_the_same_words() {
    let bench = ToolBench::new("kept-broken");
    let root = bench.root().canonicalize().expect("root");
    many_files(&root, 6, &[2, 4]);
    let target = harness_core::TargetContext::load(&root).expect("target");
    let base = Base::resolve(&target, "kept", &["cc"]).expect("base");
    let c_files = crate::program_c_files_in(&base, "kept").expect("c files");
    let build_root = bench.build_root().canonicalize().expect("build root");
    let unit = build_root.join("u");
    std::fs::create_dir_all(&unit).expect("unit dir");
    let out = unit.join("whole_c");
    let today = whole_cc_into(&base, &[], bench.runner(), &out, &c_files)
        .expect_err("does not build")
        .to_string();
    assert!(today.contains("undeclared_2"), "{today}");
    assert!(!today.contains("undeclared_4"), "{today}");
    for keep in [true, false] {
        let all = AllC {
            base: &base,
            link_args: &[],
            runner: bench.runner(),
            build_root: &build_root,
            c_files: &c_files,
            keep,
        };
        let mut watch = Stopwatch::start();
        let pooled = whole_c(&all, &out, &mut watch)
            .expect_err("does not build")
            .to_string();
        assert_eq!(pooled, today, "keep {keep}");
    }
    assert!(folders(&bench).is_empty(), "nothing kept of a failed build");
}

#[test]
fn the_pool_gives_the_first_failure_in_job_order() {
    let ok = pool(9, 3, &|i| Ok(Ok(i * 10))).expect("runs");
    assert_eq!(ok, Ok((0..9).map(|i| i * 10).collect::<Vec<_>>()));
    for workers in [1, 2, 4, 32] {
        let failed = pool(12, workers, &|i| {
            if i == 3 || i == 7 {
                Ok(Err(format!("job {i}")))
            } else {
                Ok(Ok(i))
            }
        })
        .expect("runs");
        assert_eq!(failed, Err("job 3".to_string()), "{workers} workers");
        let erred = pool(12, workers, &|i| match i {
            5 => Err(Error::Invariant("five".into())),
            9 => Ok(Err("nine".into())),
            _ => Ok(Ok(i)),
        });
        assert_eq!(erred.expect_err("an error").to_string(), "five");
    }
    // An interrupt is said before any other failure: jobs 0 and 1 both run
    // (each waits for the other), 0 fails, 1 is interrupted.
    let both = std::sync::Barrier::new(2);
    let interrupted = pool(6, 2, &|i| {
        if i < 2 {
            both.wait();
        }
        match i {
            0 => Ok(Err("zero".into())),
            1 => Err(Error::Interrupted),
            _ => Ok(Ok(i)),
        }
    });
    assert!(matches!(interrupted, Err(Error::Interrupted)));
    let none: Result<Result<Vec<usize>, String>, Error> = pool(0, 4, &|i| Ok(Ok(i)));
    assert_eq!(none.expect("runs"), Ok(Vec::new()));
}
