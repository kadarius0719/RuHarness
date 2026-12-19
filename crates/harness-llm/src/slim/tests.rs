use super::*;
use crate::trajectory::c_source_section;
use std::cell::Cell;
use std::path::PathBuf;

/// A fresh folder for one test, canonical.
fn tmp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ruharness-slim-{tag}-{}-{}",
        std::process::id(),
        harness_core::hash::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A piece of `files` whose own functions are `symbols`.
fn unit(files: &[&str], symbols: &[&str]) -> Unit {
    let list = |v: &[&str]| {
        v.iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    toml::from_str(&format!(
        "id = \"u-a\"\nstatus = \"pending\"\nfiles = [{}]\nsymbols = [{}]\n",
        list(files),
        list(symbols)
    ))
    .unwrap()
}

/// Write `files` under `root`; the sources in that order.
fn sources(root: &Path, files: &[(&str, &str)]) -> Vec<SourceFile> {
    files
        .iter()
        .map(|(path, text)| {
            let at = root.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, text).unwrap();
            SourceFile {
                path: (*path).to_string(),
                bytes: text.as_bytes().to_vec(),
            }
        })
        .collect()
}

/// `n` lines of filler code, each with a comment.
fn filler(n: usize) -> String {
    (0..n)
        .map(|i| format!("int filler_{i:06} = {i}; /* filler {i:06} */\n"))
        .collect()
}

/// Lines of filler enough to put a file over the threshold alone.
const OVER: usize = SLIM_ABOVE_BYTES / 40 + 10;

/// A directive pass's output as the compiler prints it: each of a file's
/// listed lines (1-based) printed as `printed <n>` after a marker naming
/// the file.
fn printed(root: &Path, marks: &[(&str, &[usize])]) -> Vec<u8> {
    let mut out = String::new();
    for (file, lines) in marks {
        for n in *lines {
            out.push_str(&format!(
                "# {n} \"{}\"\nprinted {n}\n",
                root.join(file).display()
            ));
        }
    }
    out.into_bytes()
}

#[test]
fn a_question_at_or_under_the_threshold_is_shown_byte_for_byte() {
    let root = tmp("small");
    let own = "#include \"a.h\"\nint f(int x) { return x; }\n";
    let header = "/* a header comment */\n#if 0\nint g(void);\n#endif\nint f(int);\n";
    let srcs = sources(&root, &[("a.c", own), ("a.h", header)]);
    let asked = Cell::new(0);
    let pass = || {
        asked.set(asked.get() + 1);
        Ok(Some(Vec::new()))
    };
    let u = unit(&["a.c"], &["f"]);
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert_eq!(asked.get(), 0, "no compile is asked for a small question");
    assert!(v.note.is_none());
    assert!(v.shortened.iter().all(Option::is_none));
    let whole = SourceView::whole(&srcs);
    assert_eq!(
        c_source_section("u-a", &srcs, &v).unwrap(),
        c_source_section("u-a", &srcs, &whole).unwrap()
    );
    // Exactly at the threshold: still whole.
    let pad = SLIM_ABOVE_BYTES - (own.len() + header.len());
    let big = format!("{header}{}", " ".repeat(pad));
    let srcs = sources(&root, &[("a.c", own), ("a.h", &big)]);
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert_eq!(asked.get(), 0);
    assert!(v.shortened.iter().all(Option::is_none));
    // One byte more: the pass is asked.
    let srcs = sources(&root, &[("a.c", own), ("a.h", &format!("{big} "))]);
    let _ = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert_eq!(asked.get(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn step_one_replaces_what_the_build_does_not_compile_by_a_marker() {
    let root = tmp("step-one");
    let own = "#include \"a.h\"\n/* own comment */\nint f(int x) { return x; }\n";
    // Lines: 1 guard, 2 define, 3 comment, 4 decl, 5 #if, 6..=8 three lines
    // not compiled, 9 #else, 10 compiled, 11 #endif, 12 #if 0, then the
    // filler (not compiled), #endif, a last line, #endif.
    let header = format!(
        "#ifndef A_H\n#define A_H\n/* doc of f */\nint f(int x);\n#if defined(NOPE)\n\
         int g(void);\nint g2(void);\n/* g's note */\n#else\nint h(void);\n#endif\n#if 0\n\
         {}#endif\nint last;\n#endif\n",
        filler(OVER)
    );
    let srcs = sources(&root, &[("a.c", own), ("a.h", &header)]);
    let n = header.lines().count();
    let compiled: Vec<usize> = vec![2, 3, 4, 10, n - 1];
    let out = printed(&root, &[("a.c", &[1, 2, 3]), ("a.h", &compiled)]);
    let pass = move || Ok(Some(vec![out.clone()]));
    let u = unit(&["a.c"], &["f"]);
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert!(
        v.shortened[0].is_none(),
        "the piece's own file is never touched"
    );
    let shown = v.shortened[1].as_deref().expect("the header is shortened");
    let want = format!(
        "#ifndef A_H\n#define A_H\n/* doc of f */\nint f(int x);\n#if defined(NOPE)\n\
         /* (3 lines this build does not compile) */\n#else\nint h(void);\n#endif\n#if 0\n\
         /* ({OVER} lines this build does not compile) */\n#endif\nint last;\n#endif\n"
    );
    assert_eq!(shown, want);
    // Under the threshold after step one: the comments stay.
    assert_eq!(
        v.note,
        Some(
            "The headers are shown as this build compiles them: each stretch it does not \
             compile is replaced by a marker line (this piece's own files are shown whole)."
        )
    );
    let section = c_source_section("u-a", &srcs, &v).unwrap();
    assert!(
        section.starts_with(&format!(
            "\n[C SOURCE]\n{}\nDelimiter nonce: ",
            v.note.unwrap()
        )),
        "{}",
        &section[..300]
    );
    assert_eq!(
        v.sizes,
        vec![
            ("a.c".to_string(), own.len()),
            ("a.h".to_string(), want.len())
        ]
    );
    assert_eq!(
        not_compiled_marker(1),
        "/* (1 line this build does not compile) */"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_header_the_build_never_reads_is_one_marker() {
    let root = tmp("unread");
    let srcs = sources(
        &root,
        &[
            ("a.c", "int f(int x) { return x; }\n"),
            ("unread.h", &filler(OVER)),
        ],
    );
    let out = printed(&root, &[("a.c", &[1])]);
    let pass = move || Ok(Some(vec![out.clone()]));
    let u = unit(&["a.c"], &["f"]);
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert_eq!(
        v.shortened[1].as_deref(),
        Some(format!("/* ({OVER} lines this build does not compile) */\n").as_str())
    );
    // A pass that never names the piece's own file cannot be trusted: step
    // one is skipped, and step two still applies.
    let out = printed(&root, &[("elsewhere.c", &[1])]);
    let pass = move || Ok(Some(vec![out.clone()]));
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    let shown = v.shortened[1].as_deref().unwrap();
    assert!(
        shown.starts_with("int filler_000000 = 0;\n"),
        "{}",
        &shown[..80]
    );
    assert!(!shown.contains("/*"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_several_c_files_a_stretch_is_kept_when_any_compiles_it() {
    let root = tmp("several");
    let header = format!(
        "#ifdef ONE\nint one;\n#endif\n#ifdef TWO\nint two;\n#endif\n#if 0\n{}#endif\n",
        filler(OVER)
    );
    let srcs = sources(
        &root,
        &[
            ("a.c", "#include \"h.h\"\n"),
            ("b.c", "#include \"h.h\"\n"),
            ("h.h", &header),
        ],
    );
    let first = printed(&root, &[("a.c", &[1]), ("h.h", &[2])]);
    let second = printed(&root, &[("b.c", &[1]), ("h.h", &[5])]);
    let u = unit(&["a.c", "b.c"], &[]);
    let both = |outputs: Vec<Vec<u8>>| {
        let pass = move || Ok(Some(outputs.clone()));
        view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap()
    };
    let v = both(vec![first.clone(), second.clone()]);
    let shown = v.shortened[2].as_deref().unwrap();
    assert!(
        shown.starts_with("#ifdef ONE\nint one;\n#endif\n#ifdef TWO\nint two;\n#endif\n#if 0\n"),
        "{}",
        &shown[..120]
    );
    // Only one of them compiles a branch: it is still kept.
    let v1 = both(vec![first.clone(), printed(&root, &[("b.c", &[1])])]);
    assert!(v1.shortened[2]
        .as_deref()
        .unwrap()
        .starts_with("#ifdef ONE\nint one;\n#endif\n#ifdef TWO\n/* (1 line"));
    // The same whatever the order of the passes, and on every run.
    let again = both(vec![second, first]);
    assert_eq!(again.shortened, v.shortened);
    assert_eq!(again.note, v.note);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn step_two_keeps_only_the_comments_of_the_pieces_own_functions() {
    let root = tmp("step-two");
    let header = format!(
        "/* licence: a long text */\n\
         #ifndef A_H /* guard */\n\
         #define A_H\n\
         \n\
         /*! f() :\n\
         \x20*  what f does. */\n\
         int f(int x);   /* f's own line */\n\
         // another's doc\n\
         int g(int x); /* g's line */\n\
         // h, first line\n\
         // h, second line\n\
         static int\n\
         h(void);\n\
         const char *s = \"/* not a comment */\"; // gone\n\
         {}#endif\n",
        filler(OVER)
    );
    let srcs = sources(
        &root,
        &[("a.c", "int f(int x) { return x; }\n"), ("a.h", &header)],
    );
    // The compiler refuses the pass: step one is skipped, step two still
    // applies.
    let pass = || Ok(None);
    let u = unit(&["a.c"], &["f", "h"]);
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    let shown = v.shortened[1].as_deref().unwrap();
    let head: String = shown.lines().take(12).map(|l| format!("{l}\n")).collect();
    assert_eq!(
        head,
        "#ifndef A_H\n\
         #define A_H\n\
         \n\
         /*! f() :\n\
         \x20*  what f does. */\n\
         int f(int x);   /* f's own line */\n\
         int g(int x);\n\
         // h, first line\n\
         // h, second line\n\
         static int\n\
         h(void);\n\
         const char *s = \"/* not a comment */\";\n"
    );
    assert!(shown.contains("int filler_000001 = 1;\nint filler_000002"));
    assert_eq!(
        v.note,
        Some(
            "Most header comments are left out: a comment is kept only where it documents one \
             of this piece's own functions (this piece's own files are shown whole)."
        )
    );
    // No pass at all (never asked): the same.
    let none = view(&root, &u, &srcs, None).unwrap();
    assert_eq!(none.shortened, v.shortened);
    // The same on every run.
    let again = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert_eq!(again.shortened, v.shortened);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn both_steps_when_the_first_is_not_enough() {
    let root = tmp("both");
    // Compiled filler with comments, past the threshold on its own, and a
    // stretch not compiled.
    let header = format!("#if 0\nint gone;\n#endif\n{}", filler(OVER));
    let srcs = sources(
        &root,
        &[("a.c", "int f(void) { return 0; }\n"), ("a.h", &header)],
    );
    let n = header.lines().count();
    let lines: Vec<usize> = (4..=n).collect();
    let out = printed(&root, &[("a.c", &[1]), ("a.h", &lines)]);
    let pass = move || Ok(Some(vec![out.clone()]));
    let u = unit(&["a.c"], &["f"]);
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    let shown = v.shortened[1].as_deref().unwrap();
    assert!(shown.starts_with(
        "#if 0\n/* (1 line this build does not compile) */\n#endif\nint filler_000000 = 0;\n"
    ));
    assert!(
        !shown.contains("filler 0"),
        "the filler's comments are left out"
    );
    assert!(v
        .note
        .unwrap()
        .contains("marker line, and most header comments are left out"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_interrupt_during_the_pass_ends_the_run() {
    let root = tmp("interrupt");
    let srcs = sources(&root, &[("a.c", "int f;\n"), ("a.h", &filler(OVER))]);
    let u = unit(&["a.c"], &[]);
    let pass = || Err(Error::Interrupted);
    let err = view(&root, &u, &srcs, Some(DirectivePass(&pass)));
    assert!(matches!(err, Err(Error::Interrupted)));
    // Any other failure skips step one.
    let pass = || Err(Error::Invariant("no sandbox".into()));
    let v = view(&root, &u, &srcs, Some(DirectivePass(&pass))).unwrap();
    assert!(v.shortened[1].is_some());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_lexer_reads_markers_continuations_and_strings() {
    assert_eq!(
        line_marker("# 12 \"/a b/c\\\"d.h\" 2"),
        Some((12, "/a b/c\"d.h".to_string(), true))
    );
    assert_eq!(
        line_marker("# 1 \"/x.h\" 1"),
        Some((1, "/x.h".into(), false))
    );
    assert_eq!(line_marker("#define X 1"), None);
    let text = "#define L(a) \\\n  ((a) + \\\n   1)\n#if A /* x\n y */\nint s = '\"';\n#endif\n";
    let lexed = lex(text);
    let kinds: Vec<(usize, usize, Kind)> = lexed
        .directives
        .iter()
        .map(|d| (d.first, d.last, d.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![(0, 2, Kind::Other), (3, 4, Kind::Open), (6, 6, Kind::Close)]
    );
    assert_eq!(lexed.comments.len(), 1);
    // An #endif too many: the file is shown as it is.
    assert!(branches(&lex("#endif\n")).is_none());
}

#[test]
fn a_branch_of_includes_alone_stays_and_one_of_defines_does_not() {
    let text =
        "#ifdef A\n#  include \"x.h\"\n#endif\n#ifdef B\n#  define B_API 1\n#endif\nint z;\n";
    let printed: BTreeSet<usize> = [6].into_iter().collect();
    assert_eq!(not_compiled(&lex(text), Some(&printed)), vec![(4, 5)]);
}

#[test]
fn the_refusal_says_how_large_which_files_and_the_way_out() {
    let shown = SourceView {
        shortened: Vec::new(),
        note: None,
        sizes: vec![
            ("lib/a.c".into(), 39_000),
            ("lib/common/xxhash.h".into(), 271_000),
            ("lib/zstd.h".into(), 192_400),
            ("lib/b.h".into(), 72_000),
        ],
    };
    let e = too_large_refusal("u-zstd_fast", 765_000, 255_000, 180_000, &shown);
    assert_eq!(
        e.to_string(),
        "`u-zstd_fast` is too large to ask a model about: its question is about 255,000 tokens \
         (765 KB), more than the 180,000 a model can be asked to read; its largest files are \
         lib/common/xxhash.h (271 KB), lib/zstd.h (192 KB) and lib/b.h (72 KB) — split its C \
         into smaller files and plan again, or write its Rust by hand (`harness override`)."
    );
    assert!(is_too_large(&e));
    assert!(!is_too_large(&Error::Invariant(
        "prompt does not fit".into()
    )));
    assert_eq!(thousands(1_234_567), "1,234,567");
    assert_eq!(kilobytes(999), "999 bytes");
}
