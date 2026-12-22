//! What the cut of one C file into parts does with each construct that makes
//! it hard. That the parts are the same program is told by a compiler
//! (harness-oracle's `tests/cut_file.rs`).

use harness_scan::cut_file::{cut, Cut, Decided, Refusal, Request};
use std::collections::BTreeSet;

/// `text` cut so that each function is a part of its own.
fn cut_all(text: &str) -> Result<Cut, Refusal> {
    cut_with(text, &[], &[])
}

fn cut_with(text: &str, headers: &[&str], taken: &[&str]) -> Result<Cut, Refusal> {
    let headers: Vec<&[u8]> = headers.iter().map(|h| h.as_bytes()).collect();
    let mut done = cut(&Request {
        file: "src/a.c",
        text: text.as_bytes(),
        headers: &headers,
        taken: &taken.iter().map(|t| (*t).to_string()).collect(),
        max_bytes: 1,
    })?;
    // Said of every function here.
    done.decisions
        .retain(|d| !matches!(d.what, Decided::Larger(_)));
    Ok(done)
}

/// The parts' texts, the first line (the file's name) left out.
fn texts(cut: &Cut) -> Vec<String> {
    cut.parts
        .iter()
        .map(|p| {
            let text = String::from_utf8(p.text.clone()).expect("text");
            text.replacen("#line 1 \"src/a.c\"\n", "", 1)
        })
        .collect()
}

/// Its words with one blank between them: how it is laid out is no matter.
fn plain(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("#line"))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

fn parts(text: &str) -> Vec<String> {
    let done = cut_all(text).unwrap_or_else(|e| panic!("{e}"));
    texts(&done).iter().map(|t| plain(t)).collect()
}

fn refused(text: &str) -> String {
    match cut_all(text) {
        Err(refusal) => refusal.to_string(),
        Ok(done) => panic!("cut: {:#?}", texts(&done)),
    }
}

#[test]
fn a_function_another_part_names_becomes_public_and_leaves_a_prototype() {
    let text = "typedef int T;\n\
                static T kept(T a) { return a; }\n\
                static T used(T a) { return kept(a); }\n\
                T last(T a) { return used(a); }\n";
    // Two functions fit in the first part.
    let done = cut(&Request {
        file: "src/a.c",
        text: text.as_bytes(),
        headers: &[],
        taken: &BTreeSet::new(),
        max_bytes: 70,
    })
    .expect("cut");
    let texts: Vec<String> = texts(&done).iter().map(|t| plain(t)).collect();
    assert_eq!(
        texts,
        [
            "typedef int T; static T kept(T a) { return a; } T used(T a) { return kept(a); }",
            // `kept` is named by nobody here, and is not even declared.
            "typedef int T; T used(T a) ; T last(T a) { return used(a); }",
        ]
    );
    assert_eq!(done.parts[0].functions, ["kept", "used"]);
    assert_eq!(done.decisions.len(), 1);
    assert_eq!(done.decisions[0].name, "used");
    assert_eq!(done.decisions[0].what, Decided::LostStatic(vec![2]));
    assert_eq!(
        done.decisions[0].to_string(),
        "line 3: `used` is no longer static: named by part 2"
    );
}

/// A private prototype far above its body: the two lose `static` together.
#[test]
fn a_prototype_above_its_body_is_public_with_it() {
    assert_eq!(
        parts(
            "static int g(int);\nstatic int f(int a) { return g(a); }\n\
             static int g(int a) { return a ? f(a - 1) : 0; }\n"
        ),
        [
            "int g(int); int f(int a) { return g(a); }",
            "int g(int); int f(int a) ; int g(int a) { return a ? f(a - 1) : 0; }",
        ]
    );
}

/// What a function asks of its callers stands above its body: a part that
/// only declares it shows that comment too, whole and on its own lines. What
/// the body says stays with the body, and so does a comment on a function the
/// part does not name.
#[test]
fn the_comment_above_a_function_stays_above_its_prototype() {
    let text = "/* unnamed(): \n * asks for nothing */\n\
                int unnamed(void) { return 0; }\n\
                #define TWO(a) \\\n    ((a) + \\\n     (a)) /* twice,\n  as said */\n\n\
                /* half():\n * `n` must be even: \"half\" { is\n * not checked. */\n\
                // The caller frees nothing. \\\n   Really.\n\
                static int half(int n) /* in the head */\n{\n\
                #define DEEP 1 /* in the body */\n    /* the body's own */\n    return TWO(n) / 4;\n}\n\n\
                /* How often: only half() counts. */\n\
                static int count = 1; /* one */\n\
                int f(void) { return count++; }\n\
                int g(void) { return half(8) + count + DEEP; }\n";
    let done = cut_all(text).expect("cut");
    let last = done.parts.last().expect("a part");
    let last = String::from_utf8_lossy(&last.text).into_owned();
    let above = "/* half():\n * `n` must be even: \"half\" { is\n * not checked. */\n\
                 // The caller frees nothing. \\\n   Really.\n";
    let at = last.find(above).expect("the comment, whole");
    assert!(
        plain(&last[at + above.len()..]).starts_with("int half(int n)"),
        "{last}"
    );
    assert!(last.contains("/* How often: only half() counts. */\nextern int count"));
    for gone in ["unnamed", "the body's own", "return TWO(n)"] {
        assert!(!last.contains(gone), "{gone}: {last}");
    }
    // The macro above it is as it was, and the comment is none of it.
    assert!(last.contains("#define TWO(a) \\\n    ((a) + \\\n     (a)) /* twice,\n  as said */\n"));
    // The compiler counts the lines as in the file.
    let numbered = |text: &str, words: &str| {
        let mut n = 0;
        for line in text.lines() {
            n += 1;
            if let Some(rest) = line.strip_prefix("#line ") {
                let to = rest.split(' ').next().unwrap_or("");
                n = to.parse::<usize>().expect("a number") - 1;
            }
            if line.contains(words) {
                return n;
            }
        }
        panic!("{words} not in {text}")
    };
    for words in [
        "* `n` must be even",
        "Really.",
        "int half(int n)",
        "How often",
        "int g(void)",
    ] {
        assert_eq!(
            numbered(&last, words),
            numbered(text, words),
            "{words}: {last}"
        );
    }
}

/// The macros that say `static` and `inline` are found in the headers.
#[test]
fn an_inline_function_is_repeated_whole() {
    let header = "#define KEY inline\n#define TEMPLATE static KEY UNUSED\n#define local static\n";
    let text = "TEMPLATE int h(int a) { return a; }\n\
                local int f(int a) { return h(a); }\n\
                int g(int a) { return h(f(a)); }\n\
                int z(int a) { return a; }\n";
    let done = cut_with(text, &[header], &[]).expect("cut");
    let texts: Vec<String> = texts(&done).iter().map(|t| plain(t)).collect();
    let whole = "TEMPLATE int h(int a) { return a; }";
    assert_eq!(texts[0], "");
    assert_eq!(
        texts[1],
        format!("{whole} int f(int a) {{ return h(a); }}"),
        "a macro that is `static` and nothing else is taken off"
    );
    assert_eq!(
        texts[2],
        format!("{whole} int f(int a) ; int g(int a) {{ return h(f(a)); }}")
    );
    assert_eq!(texts[3], "int z(int a) { return a; }");
    assert_eq!(done.parts[2].repeated, ["h"]);
}

/// A function other parts need, whose `static` is inside a macro with more in
/// it (`FORCE_NOINLINE`), stays private: each part has its own.
#[test]
fn a_function_whose_static_cannot_be_taken_off_is_repeated() {
    let done = cut_with(
        "FORCE_NOINLINE int h(int a) { return a; }\nint f(int a) { return h(a); }\n\
         int g(int a) { return h(a); }\n",
        &["#define FORCE_NOINLINE static __attribute__((noinline))\n"],
        &[],
    )
    .expect("cut");
    assert_eq!(done.decisions[0].what, Decided::Repeated(vec![2, 3]));
}

/// No cut between an inline function's body and a caller above it.
#[test]
fn an_inline_function_stays_with_a_caller_above_it() {
    let done = cut_all(
        "static inline int h(int);\nint a(void) { return 0; }\nint f(int a) { return h(a); }\n\
         int m(void) { return 0; }\nstatic inline int h(int a) { return a; }\n\
         int g(int a) { return h(a); }\n",
    )
    .expect("cut");
    let own: Vec<_> = done.parts.iter().map(|p| p.functions.join(" ")).collect();
    assert_eq!(own, ["a", "f m h", "g"]);
}

#[test]
fn a_changing_variable_is_defined_once() {
    let text = "static int count = 3;\nstatic const char *names[] = {\n\"a\",\n#ifdef B\n\"b\",\n\
                #endif\n0 };\nstatic int alone;\n\
                int f(void) { return count++; }\n\
                int g(void) { return count + alone; }\n\
                const char *h(void) { return names[count]; }\n\
                const char *i(void) { return names[0]; }\n";
    let done = cut_all(text).expect("cut");
    let texts: Vec<String> = texts(&done).iter().map(|t| plain(t)).collect();
    // `names` is defined where it stands, though only later parts name it.
    assert_eq!(
        texts[0],
        "int count = 3; const char *names[] = { \"a\", #ifdef B \"b\", #endif 0 }; \
         int f(void) { return count++; }"
    );
    // `alone` is one part's, and stays private there.
    assert_eq!(
        texts[1],
        "extern int count ; static int alone; int g(void) { return count + alone; }"
    );
    assert_eq!(
        texts[3],
        "extern const char *names[] ; const char *i(void) { return names[0]; }"
    );
    assert_eq!(done.decisions[0].what, Decided::Shared(1, vec![2, 3]));
}

#[test]
fn a_constant_is_repeated_and_a_pointer_to_one_is_not_constant() {
    let done = cut_all(
        "static const int table[2] = { 1, 2 };\nstatic const char *const word = \"w\";\n\
         static const char *can_change = \"c\";\n\
         int f(void) { return table[0] + word[0] + can_change[0]; }\n\
         int g(void) { return table[1] + word[0] + can_change[0]; }\n",
    )
    .expect("cut");
    let what: Vec<_> = done.decisions.iter().map(|d| d.what.clone()).collect();
    assert_eq!(
        what,
        [
            Decided::Repeated(vec![1, 2]),
            Decided::Repeated(vec![1, 2]),
            Decided::Shared(1, vec![2]),
        ]
    );
}

/// `static const int t[2];` above the values is the same table: a part that
/// ends before them would have zeros of its own.
#[test]
fn a_constant_declared_before_its_values_is_one() {
    assert_eq!(
        parts(
            "static const int t[2];\nint f(void) { return t[0]; }\n\
             static const int t[2] = { 1, 2 };\nint g(void) { return t[1]; }\n"
        ),
        [
            "extern const int t[2]; int f(void) { return t[0]; }",
            "const int t[2]; const int t[2] = { 1, 2 }; int g(void) { return t[1]; }",
        ]
    );
}

/// A type written out in a variable's declaration is needed with or without
/// the variable.
#[test]
fn a_type_inside_a_variable_is_kept() {
    assert_eq!(
        parts(
            "static struct S { int a; } s = { 1 };\nint f(void) { return s.a; }\n\
             int g(struct S *p) { return p->a; }\n"
        )[1],
        "extern struct S { int a; } s ; int g(struct S *p) { return p->a; }"
    );
}

#[test]
fn a_macro_call_that_defines_functions_is_one_item() {
    let macros = "#define PASTE(n) fn_##n\n\
                  #define GEN(n) static int PASTE(n)(int a) { return body_##n(a); }\n\
                  #define OPEN(n) int open_##n(int a) { return a; }\n";
    let text = format!(
        "{macros}static int body_1(int a) {{ return a; }}\nGEN(1)\nOPEN(2)\n\
         int f(int a) {{ return PASTE(1)(a); }}\nint g(int a) {{ return a; }}\n"
    );
    let done = cut_all(&text).expect("cut");
    let texts = texts(&done);
    let has = |what: &str| -> Vec<bool> { texts.iter().map(|t| t.contains(what)).collect() };
    // Private functions: in every part from there on. Public ones: once.
    assert_eq!(has("\nGEN(1)"), [false, true, true]);
    assert_eq!(has("\nOPEN(2)"), [false, true, false]);
    // `body_##n` could be `body_1`, so it is public.
    assert!(texts[1].contains("int body_1(int a) ;"), "{}", texts[1]);
    assert!(!texts[1].contains("static int body_1"));

    assert!(refused(
        "#define BOTH(n) static int a##n(void) { return 0; } int b##n(void) { return 0; }\n\
         BOTH(1)\nint f(void) { return 0; }\n"
    )
    .contains("both private functions and"));
    assert!(refused(
        "#define STATE(n) static int n;\nSTATE(x)\nint f(void) { return x; }\n\
         int g(void) { return x; }\n"
    )
    .contains("a variable that every part would copy"));
    assert!(
        refused("UNKNOWN(1);\nint f(void) { return 0; }\n").contains("no header given defines it")
    );
}

/// zstd's cover.c: one body under a head for each branch.
#[test]
fn a_head_for_each_branch_of_an_if_is_one_function() {
    assert_eq!(
        parts(
            "#if A\nstatic int f(int a) {\n#else\nstatic int f(long a) {\n#endif\n  return a; }\n\
             int g(void) { return f(1); }\n"
        ),
        [
            "#if A int f(int a) { #else int f(long a) { #endif return a; }",
            "#if A int f(int a) ; #else int f(long a) ; #endif int g(void) { return f(1); }",
        ]
    );
}

/// An `#if` that opens in one function and closes in the next: no cut
/// between them, and both leave a prototype under what the build says.
#[test]
fn functions_one_if_ties_together_are_not_parted() {
    let done = cut_all(
        "int f(void) {\n#if A\nreturn 1; }\nint g(void) {\n#endif\nreturn 2; }\n\
         int h(void) { return f(); }\n",
    )
    .expect("cut");
    assert_eq!(done.parts[0].functions, ["f", "g"]);
    assert!(matches!(done.decisions[0].what, Decided::Tied(1)));
    let texts: Vec<String> = texts(&done).iter().map(|t| plain(t)).collect();
    assert_eq!(texts[1], "int f(void) ; int h(void) { return f(); }");
}

/// A part that ends inside an `#if` closes it, and the groups that hold
/// nothing any more are left out.
#[test]
fn a_cut_inside_an_if_closes_it() {
    let texts = parts(
        "#ifndef NO\n# if ONE\nint a(void) { return 1; }\n# else\nint b(void) { return 1; }\n\
         # endif\nint c(void) { return b(); }\n#endif\n",
    );
    assert_eq!(
        texts,
        [
            "#ifndef NO # if ONE int a(void) { return 1; } #endif #endif",
            "#ifndef NO # if ONE # else int b(void) { return 1; } #endif #endif",
            "#ifndef NO # if ONE # else int b(void) ; # endif int c(void) { return b(); } #endif",
        ]
    );
}

/// A macro defined or taken back in a body is so for the rest of the file.
#[test]
fn directives_of_a_body_left_out_stay() {
    let texts = parts(
        "#define N 1\nint f(void) {\n#undef N\n#ifdef X\n  int a;\n#endif\n#define N 2\n\
         return N; }\nint g(void) { return N; }\n",
    );
    assert_eq!(
        texts[1],
        "#define N 1 #undef N #define N 2 int g(void) { return N; }"
    );
    assert!(refused(
        "int f(void) {\n#include \"table.h\"\nreturn 0; }\nint g(void) { return 0; }\n"
    )
    .contains("an include inside the body of `f`"));
}

/// Every line keeps its number, so `__LINE__` and an `assert` do.
#[test]
fn lines_keep_their_numbers() {
    let long = "  a++;\n".repeat(30);
    let text = format!("/* f */\nint f(int a) {{\n{long}  return a; }}\n\n/* g */\nint g(void)\n{{ return __LINE__; }}\n");
    let done = cut_all(&text).expect("cut");
    assert_eq!(
        String::from_utf8_lossy(&done.parts[1].text),
        "#line 1 \"src/a.c\"\n#line 35\n/* g */\nint g(void)\n{ return __LINE__; }\n"
    );
}

#[test]
fn a_name_the_program_already_has_is_changed() {
    let text = "static int size(void) { return 1; }\nint f(void) { return size(); }\n\
                int g(void) { return 1; }\n";
    let done = cut_with(text, &[], &["size", "malloc"]).expect("cut");
    let texts = texts(&done);
    assert!(done.parts[1]
        .text
        .starts_with(b"#define size a__size\n#line 1 \"src/a.c\"\n"));
    assert!(!texts[2].contains("a__size"));
    assert!(done
        .decisions
        .iter()
        .any(|d| d.what == Decided::Renamed("a__size".into())));

    let text = text.replace("return 1; }\nint f", "puts(__func__); return 1; }\nint f");
    let refusal = cut_with(&text, &[], &["size"]).expect_err("refused");
    assert!(refusal.why.contains("prints its own name"), "{refusal}");
}

/// A variable inside an inline function or a header would be several: said,
/// for an object to settle.
#[test]
fn a_changing_variable_that_would_be_copied_is_said() {
    let done = cut_with(
        "static inline int next(void) { static int n; return n++; }\n\
         int f(void) { return next() + level; }\nint g(void) { return next() + level; }\n",
        &["static int level;\n"],
        &[],
    )
    .expect("cut");
    let copied: Vec<&str> = done
        .decisions
        .iter()
        .filter(|d| d.what == Decided::Copied(vec![2, 3]))
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(copied, ["next", "level"]);
}

/// Prose under `#if 0` is no code: an apostrophe or a brace in it is nothing.
#[test]
fn what_no_build_reads_is_not_read() {
    assert_eq!(
        parts(
            "#if 0\nit's { a note\n#endif\nint f(void) { return 0; }\nint g(void) { return 0; }\n"
        )
        .len(),
        2
    );
}

#[test]
fn what_cannot_be_cut_safely_is_refused() {
    let two = "int f(void) { return 0; }\nint g(void) { return 0; }\n";
    for (text, why) in [
        (
            "int f(a) int a; { return a; }\nint g(void) { return 0; }\n".to_string(),
            "an old-style function",
        ),
        (
            "int f(int a) {\n#if A\nif (a) {\n#else\n#endif\n}\nreturn 0; }\n".to_string(),
            "leave different braces open",
        ),
        (
            "static int words[] = { 1, 2 };\n#define N (sizeof(words) / sizeof(int))\n\
             int f(void) { return N; }\nint g(void) { return words[0]; }\n"
                .to_string(),
            "the size of `words` is asked for",
        ),
        (
            "static const int t[1] = { 0 };\nint f(const int *p) { return p == t; }\n\
             const int *g(void) { return t; }\n"
                .to_string(),
            "the address of `t` is compared",
        ),
        (
            "#define NAME(x) ns_##x\nint NAME(f)(void) { return 0; }\n".to_string() + two,
            "whose name the macro `NAME(…)` makes",
        ),
        (
            "inline int h(void) { return 0; }\n".to_string() + two,
            "which file holds it is not said here",
        ),
        (
            "static int missing(int);\nint f(void) { return missing(0); }\nint g(void) { return 0; }\n"
                .to_string(),
            "its body is not in this file",
        ),
        ("int f(void) { return 0;\n".to_string(), "never ends"),
        ("#if A\n".to_string() + two, "never closed"),
        ("#line 3 \"b.y\"\n".to_string() + two, "made from another"),
        (
            "int f(void) { return __COUNTER__; }\n".to_string(),
            "count differently",
        ),
        (
            two.to_string() + "#include \"more.c\"\nint h(void) { return 0; }\n",
            "something that is no header",
        ),
        ("__asm__(\"nop\");\n".to_string() + two, "assembler"),
        ("int only;\n".to_string(), "no function"),
        (
            "static\n#if A\nint f(int a) { return a; }\n#else\nint f(long a) { return a; }\n#endif\n"
                .to_string(),
            "share one beginning",
        ),
    ] {
        let said = refused(&text);
        assert!(said.contains(why), "{why}: {said}");
    }
}

/// A bug can be planted in each place of the file exactly once: in the part
/// whose own code it stands in, never in what another part repeats.
#[test]
fn every_place_of_the_file_is_one_parts_own() {
    let text = "typedef struct { int kept; } State;\n\
         static int calls = 3;\n\
         static const int table[] = { 1, 2, 3 };\n\
         static int later(State *s, int x);\n\
         static inline int twice(int x) { calls++; return 2 * x; }\n\
         int first(State *s, int x)\n{\n    s->kept += table[x % 3];\n    \
             return x > 5 ? later(s, x - 1) : twice(x);\n}\n\
         static int later(State *s, int x)\n{\n    s->kept += 7 + table[0];\n    \
             return x < 0 ? 0 : first(s, x - 5) + twice(x);\n}\n\
         int last(int n) { return n / 4 + twice(n); }\n";
    let whole = harness_scan::mutants("a.c", text.as_bytes()).expect("parsed");
    let done = cut_all(text).expect("cut");
    assert!(done.parts.len() >= 3);
    let mut in_parts = Vec::new();
    let mut held = 0;
    for part in &done.parts {
        let sites = harness_scan::mutants("a.c", &part.text).expect("parsed");
        held += sites.len();
        in_parts.extend(
            sites
                .into_iter()
                .filter(|m| {
                    part.own
                        .iter()
                        .any(|own| own.start <= m.start && m.end <= own.end)
                })
                .map(|m| (m.function, m.operator, m.replacement)),
        );
    }
    assert!(held > in_parts.len(), "something is repeated");
    let mut whole: Vec<_> = whole
        .into_iter()
        .map(|m| (m.function, m.operator, m.replacement))
        .collect();
    whole.sort();
    in_parts.sort();
    assert_eq!(in_parts, whole);
}
