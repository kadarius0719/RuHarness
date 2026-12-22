//! A check with the memory checker that fails because of ANOTHER piece's
//! Rust, judged end to end through the public API. Three pieces: `u-work`
//! asks `u-room` how many bytes a block needs and `u-more` how many to add,
//! fills it and reads it back; `u-room` and `u-more` are in Rust already.
//!
//! Their Rust was held to the C in the plain build and never ran under the
//! checker, so a fault in it is first seen here. Then the judge says which
//! piece's Rust it is, tried alone with every other piece as its C, and what
//! may be behind it as far as it is known: with no C that names the checker
//! that is a fault, and nothing explains it away.

mod common;

use common::{two, write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::{Error, Facts, TargetContext};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const WORK_H: &str = "int work_sum(int n);\nint work_room(int n);\n\
                      int room_for(int n);\nint more_for(int n);\n";
const WORK_C: &str = "#include <stdlib.h>\n#include \"work.h\"\n\
int work_sum(int n) {\n\
  unsigned char* block = malloc((size_t)(room_for(n) + more_for(n)));\n\
  int sum = 0;\n\
  if (!block) return -1;\n\
  for (int i = 0; i < n + 8; i++) block[i] = (unsigned char)(i * 3);\n\
  for (int i = 0; i < n + 8; i++) sum += block[i];\n\
  free(block);\n\
  return sum;\n\
}\n\
int work_room(int n) { return room_for(n); }\n";
const ROOM_C: &str = "#include \"work.h\"\nint room_for(int n) { return n + 8; }\n";
const MORE_C: &str = "#include \"work.h\"\nint more_for(int n) { return n > 0 ? 8 : 0; }\n";
const DRIVER_C: &str = "#include <stdio.h>\n#include \"work.h\"\nint main(void) {\n\
  for (int n = 1; n < 4; n++) printf(\"sum %d\\n\", work_sum(n));\n  return 0;\n}\n";

/// `u-work`'s Rust, which holds the memory module, so it runs under the
/// checker as well.
const WORK_FFI: &str = "extern \"C\" {\n    fn room_for(n: i32) -> i32;\n}\n\n\
#[no_mangle]\npub extern \"C\" fn work_sum(n: i32) -> i32 {\n    crate::logic::sum(n)\n}\n\n\
#[no_mangle]\npub unsafe extern \"C\" fn work_room(n: i32) -> i32 {\n    room_for(n)\n}\n";
const WORK_LOGIC: &str = "pub fn sum(n: i32) -> i32 {\n    \
(0..n + 8).map(|i| (i * 3) & 0xff).sum()\n}\n";
const WORK_LIB: &str = "#![deny(unsafe_code)]\n#[forbid(unsafe_code)] mod logic;\n\
#[allow(unsafe_code)] mod ffi;\n#[allow(unsafe_code)] mod cmem;\n";

fn piece(name: &str, deps: &str, status: &str, symbols: &str) -> String {
    format!(
        "[[unit]]\nid = \"u-{name}\"\nstatus = \"{status}\"\nfiles = [\"src/{name}.c\"]\n\
         symbols = [{symbols}]\ndepends_on = [{deps}]\n\n[unit.oracle]\n\
         kind = \"c-abi-differential\"\ndriver = \"migration/units/u-{name}/driver.c\"\n\
         rust_crate = \"{name}_rs\"\nreplaces = [\"src/{name}.c\"]\n\n"
    )
}

/// The project, `u-room` and `u-more` in Rust: `room` and `more` are what
/// their Rust answers. `setting` goes under `[oracle]`, and each `(path,
/// text)` of `files` is written over the project's.
fn lay_out(
    root: &Path,
    (room, more): (&str, &str),
    setting: &str,
    files: &[(&str, &str)],
) -> TargetContext {
    write(
        &root.join("harness.toml"),
        &format!(
            "schema_version = 1\n\n[target]\nname = \"work\"\nsource_dir = \"src\"\n\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n{setting}\n"
        ),
    );
    for (path, text) in [
        ("src/work.h", WORK_H),
        ("src/work.c", WORK_C),
        ("src/room.c", ROOM_C),
        ("src/more.c", MORE_C),
        ("migration/units/u-work/driver.c", DRIVER_C),
    ]
    .iter()
    .chain(files)
    {
        write(&root.join(path), text);
    }
    write(
        &root.join("migration/plan.toml"),
        &format!(
            "schema_version = 1\ntarget = \"work\"\n\n{}{}{}",
            piece("room", "", "verified", "\"room_for\""),
            piece("more", "", "verified", "\"more_for\""),
            piece(
                "work",
                "\"u-room\", \"u-more\"",
                "pending",
                "\"work_sum\", \"work_room\""
            ),
        ),
    );
    for (name, answer) in [("room", room), ("more", more)] {
        two::write_crate(
            root,
            &format!("u-{name}"),
            &format!("{name}_rs"),
            &format!(
                "#[no_mangle]\npub extern \"C\" fn {name}_for(n: i32) -> i32 {{\n    {answer}\n}}\n"
            ),
        );
    }
    let crate_dir = root.join("migration/units/u-work/work_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("work_rs"),
    );
    for (path, text) in [
        ("src/lib.rs", WORK_LIB),
        ("src/logic.rs", WORK_LOGIC),
        ("src/ffi.rs", WORK_FFI),
        ("src/cmem.rs", harness_llm::CMEM_RS),
    ] {
        write(&crate_dir.join(path), text);
    }
    let file = |path: &str| FileRecord {
        path: path.into(),
        hash: String::new(),
        includes: match path.ends_with(".c") {
            true => vec!["src/work.h".into()],
            false => Vec::new(),
        },
    };
    let call = |to: &str, resolved: bool| RefRecord {
        from: "work_sum".into(),
        file: "src/work.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved,
    };
    Facts {
        frontend: "test-inline".to_string(),
        files: ["src/more.c", "src/room.c", "src/work.c", "src/work.h"]
            .map(file)
            .into(),
        refs: vec![
            call("malloc", false),
            call("free", false),
            call("room_for", true),
            call("more_for", true),
        ],
        ..Facts::default()
    }
    .store(&root.join("migration/facts.jsonl"))
    .expect("facts stored");
    harness_core::adopt::testing::adopt(root);
    TargetContext::load(root).expect("target loads")
}

/// What the judge says of `u-work`, which it does not judge, and the pieces
/// it names (the first time, and when they were found earlier in the run).
fn said(tag: &str, rust: (&str, &str), setting: &str, files: &[(&str, &str)]) -> String {
    said_with(tag, rust, setting, files, None)
}

/// [`said`], with one more file written once the project is laid out.
fn said_with(
    tag: &str,
    rust: (&str, &str),
    setting: &str,
    files: &[(&str, &str)],
    last: Option<(&str, &str)>,
) -> String {
    refused(tag, rust, setting, files, last, &[]).0
}

/// [`said_with`], with the pieces found earlier in the run; and the pieces
/// the refusal names.
fn refused(
    tag: &str,
    rust: (&str, &str),
    setting: &str,
    files: &[(&str, &str)],
    last: Option<(&str, &str)>,
    earlier: &[String],
) -> (String, Vec<String>) {
    let tmp = TempDir::new(tag);
    let target = lay_out(tmp.path(), rust, setting, files);
    if let Some((path, text)) = last {
        write(&tmp.path().join(path), text);
    }
    let judged = CAbiDifferential.verify_after(
        &target,
        &two::unit(tmp.path(), "u-work"),
        &harness_core::features::FeatureSnapshot::None,
        earlier,
    );
    let (words, pieces) = match judged.map(|(verdict, _)| verdict) {
        Err(Error::NotJudged {
            unit,
            words,
            pieces,
        }) => {
            assert_eq!(unit, "u-work");
            (words, pieces)
        }
        Err(e) => panic!("{e}"),
        Ok(verdict) => panic!("judged: {:#?}", verdict.checks),
    };
    println!("{tag}:\n{words}\n");
    for left in ["drv_c_san_all.obj", "drv_c_san_one.obj"] {
        let left = tmp.path().join("migration/build/u-work").join(left);
        assert!(!left.exists(), "the search leaves no compiled parts behind");
    }
    assert!(!words.contains("no model can"), "{words}");
    (words, pieces)
}

#[track_caller]
fn has(said: &str, words: &[&str]) {
    for w in words {
        assert!(said.contains(w), "no {w:?} in:\n{said}");
    }
}

/// `u-room`'s Rust says too few bytes, `u-more`'s is right.
const ROOM_IS_SHORT: (&str, &str) = ("n - 7", "if n > 0 { 8 } else { 0 }");

#[test]
fn a_fault_in_another_pieces_rust_is_said_to_be_that_piece_s() {
    let (words, pieces) = refused("other-rust-short", ROOM_IS_SHORT, "", &[], None, &[]);
    assert_eq!(pieces, ["u-room"]);
    has(
        &words,
        &[
            "u-work's Rust was not judged, and nothing is said against it. With the memory \
             checker on, and this piece still C, its test program fails already: ",
            "heap-buffer-overflow",
            "It is u-room: with its Rust alone, and every other piece as its C, the test program \
             fails.",
            "No C in that run names the checker, so u-room's Rust probably does something wrong \
             with memory, which only the checker shows, or the C uses more of a block than that \
             Rust gave it; the lines above say which function did it.",
            "`harness verify u-room` checks it by itself, and may pass",
        ],
    );
    assert!(!words.contains("u-more"), "{words}");

    // Found earlier in the run: tried first, and no other after it.
    let (words, pieces) = refused(
        "other-rust-earlier",
        ROOM_IS_SHORT,
        "",
        &[],
        None,
        &["u-room".to_string()],
    );
    assert_eq!(pieces, ["u-room"]);
    has(
        &words,
        &[
            "It is u-room, which was found earlier in this run too: with its Rust alone",
            "1 of the 2 pieces linked as Rust was tried; 1 was not (one was found earlier in \
             this run).",
        ],
    );

    // The switch the C offers given already: the C is told to stay as it is,
    // so the same.
    let words = said(
        "other-rust-given",
        ROOM_IS_SHORT,
        "memory_checker_defines = [\"WORK_AS_IT_IS\"]",
        &[(
            "src/work.h",
            &format!("{CHECKED_AND_SWITCH}void work_mark(void);\n#endif\n{WORK_H}"),
        )],
    );
    has(
        &words,
        &[
            "The builds with the memory checker are given WORK_AS_IT_IS already, and the C seems \
             to offer no other switch, so u-room's Rust probably does something wrong with memory",
        ],
    );
    assert!(!words.contains("Two things"), "{words}");
}

/// Opens an `#if` that asks for the checker and for a switch against it.
const CHECKED_AND_SWITCH: &str = "#if defined(__has_feature)\n\
#  if __has_feature(address_sanitizer)\n#    define CHECKED 1\n#  endif\n#endif\n\
#if defined(CHECKED) && !defined(WORK_AS_IT_IS)\n";

#[test]
fn with_c_that_names_the_checker_both_causes_are_said() {
    let marks = format!("{CHECKED_AND_SWITCH}void work_mark(void);\n#endif\n{WORK_H}");
    let words = said(
        "other-rust-both",
        ROOM_IS_SHORT,
        "",
        &[("src/work.h", &marks)],
    );
    has(
        &words,
        &[
            "It is u-room: ",
            "Two things can be behind it. The C names the checker (src/work.h (line",
            "or u-room's Rust does something wrong with memory, which only the checker shows.",
            "have memory_checker_defines = [\"WORK_AS_IT_IS\"] under [oracle] in harness.toml \
             (the C asks for it in `#if defined(CHECKED) && !defined(WORK_AS_IT_IS)` (src/work.h \
             line 6)",
            "If the same is said with it, the first is not what is behind it.",
        ],
    );

    // A switch that is given says nothing of C that offers none: both are
    // possible, and its line is shown.
    let marks = format!(
        "#if defined(__has_feature)\n#  if __has_feature(address_sanitizer)\nvoid \
         work_mark(void);\n#  endif\n#endif\n{WORK_H}"
    );
    let words = said(
        "other-rust-unrelated",
        ROOM_IS_SHORT,
        "memory_checker_defines = [\"UNRELATED\"]",
        &[("src/work.h", &marks)],
    );
    has(
        &words,
        &[
            "Two things can be behind it. The C names the checker (src/work.h (line",
            "Nothing in the C seems to offer a switch against the first.",
        ],
    );
    assert!(!words.contains("probably"), "{words}");
}

/// The program ends badly with another piece's Rust, and the checker
/// reports nothing: that is said, and no fault in memory is spoken of.
#[test]
fn an_end_the_checker_says_nothing_of_has_no_known_cause() {
    let work_h = format!("{CHECKED_AND_SWITCH}#  define STRICT 1\n#endif\n{WORK_H}");
    let work_c = WORK_C.replace(
        "if (!block) return -1;\n",
        "if (!block) return -1;\n#ifdef STRICT\n  if (room_for(n) != n + 8) exit(3);\n#endif\n",
    );
    assert_ne!(work_c, WORK_C);
    let words = said(
        "other-rust-ends",
        ("n + 9", "if n > 0 { 8 } else { 0 }"),
        "",
        &[("src/work.h", &work_h), ("src/work.c", &work_c)],
    );
    has(
        &words,
        &[
            "the program ended with exit status 3, and no sanitizer said why",
            "It is u-room: ",
            "The checker reported no fault in memory there: with u-room's Rust the test program \
             ends otherwise, and the cause is not known.",
            "Two things can be behind it.",
            "or u-room's Rust does something else than its C there.",
        ],
    );
    assert!(!words.contains("wrong with memory"), "{words}");
}

/// The one run that would tell whose doing it is cannot be made: that is
/// said, and never that it "fails with every piece as C".
#[test]
fn every_piece_as_its_c_that_does_not_link_is_said() {
    let room_c = "#include \"work.h\"\nint not_there(void);\nint room_for(int n) {\n  \
                  return n > 1000 ? not_there() : n + 8;\n}\n";
    let (words, pieces) = refused(
        "other-rust-no-link",
        ROOM_IS_SHORT,
        "",
        &[("src/room.c", room_c)],
        None,
        &[],
    );
    assert_eq!(pieces, Vec::<String>::new());
    has(
        &words,
        &[
            "Whether it also does with every other piece as its C is not known: it could not be \
             built that way. So nobody can say whose doing it is.",
            "`harness gen-driver u-work --measure-again`",
        ],
    );
    assert!(
        !words.contains("with every piece as C, so") && !words.contains("u-room"),
        "{words}"
    );
}

#[test]
fn a_fault_it_takes_two_pieces_for_names_both() {
    // Each is eight bytes short, and there are eight to spare.
    let words = said("other-rust-two", ("n + 1", "1"), "", &[]);
    has(
        &words,
        &[
            "None of them does it alone, so it takes several together. Linked as Rust were \
             u-more and u-room.",
            "the Rust of one of them probably does something wrong with memory",
        ],
    );
}

/// The Rust of another piece makes no fault, only another print: its plain
/// size, where the checked C of `u-work` expects the larger one.
#[test]
fn another_pieces_rust_that_only_changes_what_is_printed_is_said_too() {
    let work_h = format!(
        "{CHECKED_AND_SWITCH}#  define SPARE 64\n#else\n#  define SPARE 0\n#endif\n{WORK_H}"
    );
    let work_c = WORK_C.replace("return room_for(n); }", "return room_for(n) - SPARE; }");
    let room_c = ROOM_C.replace("n + 8", "n + 8 + SPARE");
    let driver = DRIVER_C.replace(
        "return 0;",
        "printf(\"room %d\\n\", work_room(3));\n  return 0;",
    );
    assert!(work_c.contains("- SPARE") && room_c.contains("+ SPARE") && driver.contains("room %d"));
    let words = said(
        "other-rust-prints",
        ("n + 8", "if n > 0 { 8 } else { 0 }"),
        "",
        &[
            ("src/work.h", &work_h),
            ("src/work.c", &work_c),
            ("src/room.c", &room_c),
            ("migration/units/u-work/driver.c", &driver),
        ],
    );
    has(
        &words,
        &[
            "plain: \"room 11\"\nwith the memory checker: \"room -53\"",
            "its test program prints something else than without it already: ",
            "It is u-room: with its Rust alone, and every other piece as its C, the test program \
             prints something else than without it.",
            "Two things can be behind it.",
        ],
    );
    // The judge's words on `u-work`'s Rust there are about the C.
    assert!(words.contains("nothing is said against it"), "{words}");
}

/// A fault of the judged Rust's own beside another piece's: its line is
/// passed on, and nothing says that there is nothing against it.
#[test]
fn a_fault_of_this_pieces_own_rust_is_passed_on() {
    let ffi = WORK_FFI.replace(
        "    crate::logic::sum(n)",
        "    let block = Box::new([7u8; 32]);\n    let mut copy = [0u8; 64];\n    \
         let long = core::hint::black_box(40usize);\n    unsafe {\n        \
         core::ptr::copy_nonoverlapping(\n            core::hint::black_box(block.as_ptr()),\n            \
         core::hint::black_box(copy.as_mut_ptr()),\n            long,\n        );\n    }\n    \
         core::hint::black_box(&copy);\n    crate::logic::sum(n)",
    );
    assert_ne!(ffi, WORK_FFI);
    let words = said_with(
        "other-rust-and-own",
        ROOM_IS_SHORT,
        "",
        &[],
        Some(("migration/units/u-work/work_rs/src/ffi.rs", &ffi)),
    );
    has(
        &words,
        &[
            "u-work's Rust was not judged. With the memory checker on",
            "It is u-room: ",
            "With this piece's own Rust linked, the judge saw this there: memory was read or \
             written outside its block (ERROR: AddressSanitizer: heap-buffer-overflow",
            "or be a fault of this Rust: it is judged for it once the cause above is gone.",
        ],
    );
    assert!(!words.contains("nothing is said against it"), "{words}");
}
