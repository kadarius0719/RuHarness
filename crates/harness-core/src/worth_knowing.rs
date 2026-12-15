//! What a passed check does not say (DECISIONS 2026-12-14, "showing a green
//! verdict's compromises"): the judge compares a piece's C and its Rust from
//! outside — the same exported names, the same output — so a compromise
//! inside the Rust that changes nothing a run can see passes. Some of them
//! the tool can recognise in the source, and says in plain words: memory
//! kept until the program ends where the C gives it back, state kept once
//! per thread where the C keeps one copy.
//!
//! The notes are derived from the piece's Rust each time they are shown:
//! nothing is stored, a piece with notes is as green as one without, and
//! nothing becomes out of date. [`notes`] is pure (the files' names and
//! texts in, the notes out); [`notes_in_crate`] reads a crate folder's
//! `src/` and calls it.
//!
//! What counts is code: comments (line, block, nested block, doc) and
//! string and character literals (raw, byte and C strings too) are blanked
//! first by [`code_only`], so a comment saying "no `Box::leak` here" is not
//! a finding. No parser: a small exact pass over the characters, then the
//! code's words matched against [`RULES`], one row per thing looked for.

use std::path::Path;

/// The kinds of note: one row of [`KINDS`] each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Memory kept for the life of the program (`Box::leak`, `.leak()`,
    /// `mem::forget`, `ManuallyDrop`).
    KeptMemory,
    /// State kept once per thread (`thread_local!`).
    PerThread,
}

/// A kind's words.
struct KindWords {
    /// The kind.
    kind: Kind,
    /// The short form, for one line beside others.
    short: &'static str,
    /// The long form's first sentence, before its places: "Some memory
    /// this Rust takes may never be given back while the program runs".
    lead: &'static str,
    /// The rest of the long form, after the places.
    rest: &'static str,
}

/// Every kind's words, in the order notes are given.
const KINDS: &[KindWords] = &[
    KindWords {
        kind: Kind::KeptMemory,
        short: "keeps some memory until the program ends",
        lead: "Some memory this Rust takes may never be given back while the program runs",
        rest: "C code usually gives memory back with `free`. A program that runs and ends will \
               not notice; one that runs for hours can grow.",
    },
    KindWords {
        kind: Kind::PerThread,
        short: "keeps some state per thread",
        lead: "Some state in this Rust is kept once per thread",
        rest: "C keeps one copy for the whole program. With one thread there is no difference; \
               with several, each thread sees its own.",
    },
];

/// The sentence that closes the long forms wherever they appear.
pub const CLOSING: &str =
    "The judge compares the C and the Rust from outside, so it cannot see this.";

/// Most places a long form names before "and N more".
pub const SHOWN_PLACES: usize = 3;

/// How a matched place is named.
#[derive(Debug, Clone, Copy)]
enum Label {
    /// Always these words.
    Fixed(&'static str),
    /// The path's last name before the match, then these words
    /// (`Box::leak`, `Vec::leak`); the words alone without one.
    AfterName(&'static str),
}

/// One thing looked for: a kind, the code's words in a row, and how a
/// place is named.
struct Rule {
    /// The kind it is a sign of.
    kind: Kind,
    /// The words of code, in a row (`::` is one word).
    words: &'static [&'static str],
    /// How a place is named.
    label: Label,
}

/// What is looked for. One more sign is one more row.
const RULES: &[Rule] = &[
    // `Box::leak(b)`, `Vec::leak(v)`, `String::leak(s)`, `.map(Box::leak)`.
    Rule {
        kind: Kind::KeptMemory,
        words: &["::", "leak"],
        label: Label::AfterName("::leak"),
    },
    // `v.leak()` on a `Vec`, a `String` or a `Box`.
    Rule {
        kind: Kind::KeptMemory,
        words: &[".", "leak", "("],
        label: Label::Fixed(".leak()"),
    },
    // `mem::forget`, `std::mem::forget`, `core::mem::forget`.
    Rule {
        kind: Kind::KeptMemory,
        words: &["mem", "::", "forget"],
        label: Label::Fixed("mem::forget"),
    },
    Rule {
        kind: Kind::KeptMemory,
        words: &["ManuallyDrop"],
        label: Label::Fixed("ManuallyDrop"),
    },
    Rule {
        kind: Kind::PerThread,
        words: &["thread_local", "!"],
        label: Label::Fixed("thread_local!"),
    },
];

/// Where a sign was found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The file, as given to [`notes`] (`logic.rs`).
    pub file: String,
    /// Its line, from 1.
    pub line: usize,
    /// What was found there, as code (`Box::leak`).
    pub what: String,
}

/// One note: a kind and every place it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The kind.
    pub kind: Kind,
    /// The places, by file then line.
    pub places: Vec<Place>,
}

impl Kind {
    /// The kind's words.
    fn words(self) -> &'static KindWords {
        KINDS
            .iter()
            .find(|k| k.kind == self)
            // Every kind has its row: the unit test holds it.
            .unwrap_or(&KINDS[0])
    }

    /// The short form: "keeps some memory until the program ends".
    pub fn short(self) -> &'static str {
        self.words().short
    }
}

impl Note {
    /// The short form, for one line.
    pub fn short(&self) -> &'static str {
        self.kind.short()
    }

    /// The long form, its places named: "Some memory this Rust takes is
    /// never given back while the program runs (`Box::leak` at
    /// logic.rs:120). C code usually …".
    pub fn long(&self) -> String {
        let words = self.kind.words();
        format!(
            "{} ({}). {}",
            words.lead,
            places_words(&self.places),
            words.rest
        )
    }
}

/// The places in words: at most [`SHOWN_PLACES`], then "and N more"
/// (`` `Box::leak` at logic.rs:266 and `mem::forget` at logic.rs:460 ``).
pub fn places_words(places: &[Place]) -> String {
    let shown: Vec<String> = places
        .iter()
        .take(SHOWN_PLACES)
        .map(|p| format!("`{}` at {}:{}", p.what, p.file, p.line))
        .collect();
    let more = places.len().saturating_sub(SHOWN_PLACES);
    if more > 0 {
        return format!("{} and {more} more", shown.join(", "));
    }
    match shown.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The short forms joined, for one line: "keeps some memory until the
/// program ends; keeps some state per thread". Empty without notes.
pub fn short_words(notes: &[Note]) -> String {
    notes.iter().map(Note::short).collect::<Vec<_>>().join("; ")
}

/// The long forms, one per note, then [`CLOSING`]; empty without notes.
pub fn long_lines(notes: &[Note]) -> Vec<String> {
    if notes.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<String> = notes.iter().map(Note::long).collect();
    lines.push(CLOSING.to_string());
    lines
}

/// The notes on a piece's Rust: `files` are its source files, each a
/// (relative name, text) pair. Kinds in [`KINDS`]' order, each with its
/// places by file and line; nothing for clean code.
pub fn notes(files: &[(String, String)]) -> Vec<Note> {
    let mut found: Vec<(Kind, Place)> = Vec::new();
    for (name, text) in files {
        let code = code_only(text);
        let words = words_of(&code);
        for (at, (word, line)) in words.iter().enumerate() {
            for rule in RULES {
                let Some(first) = rule.words.first() else {
                    continue;
                };
                if word != first {
                    continue;
                }
                let matched = rule
                    .words
                    .iter()
                    .enumerate()
                    .all(|(k, w)| words.get(at + k).is_some_and(|(x, _)| x == w));
                if !matched {
                    continue;
                }
                let what = match rule.label {
                    Label::Fixed(w) => w.to_string(),
                    Label::AfterName(w) => match at.checked_sub(1).and_then(|b| words.get(b)) {
                        Some((before, _)) if is_name(before) => format!("{before}{w}"),
                        _ => w.trim_start_matches("::").to_string(),
                    },
                };
                found.push((
                    rule.kind,
                    Place {
                        file: name.clone(),
                        line: *line,
                        what,
                    },
                ));
            }
        }
    }
    KINDS
        .iter()
        .filter_map(|k| {
            let mut places: Vec<Place> = found
                .iter()
                .filter(|(kind, _)| *kind == k.kind)
                .map(|(_, p)| p.clone())
                .collect();
            places.sort();
            places.dedup();
            (!places.is_empty()).then_some(Note {
                kind: k.kind,
                places,
            })
        })
        .collect()
}

/// The notes on the crate at `dir`: every `.rs` file under its `src/`
/// (never through a link, each at most [`crate::sources::MAX_SOURCE_BYTES`]),
/// named from `src/` (`logic.rs`). A file that cannot be read is passed
/// over: the notes are a courtesy, never a reason to fail.
pub fn notes_in_crate(dir: &Path) -> Vec<Note> {
    let src = dir.join("src");
    let mut files: Vec<(String, String)> = Vec::new();
    let mut stack = vec![(src, String::new())];
    while let Some((folder, prefix)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let rel = format!("{prefix}{name}");
            if kind.is_dir() {
                stack.push((entry.path(), format!("{rel}/")));
            } else if kind.is_file() && name.ends_with(".rs") {
                let Ok(bytes) =
                    crate::ledger::read_regular(&entry.path(), crate::sources::MAX_SOURCE_BYTES)
                else {
                    continue;
                };
                files.push((rel, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
    }
    files.sort();
    notes(&files)
}

/// The notes on a piece's Rust in use (`units/<id>/<rust_crate>/`), when
/// it has a crate; none otherwise.
pub fn notes_of_unit(ledger: &crate::ledger::Ledger, unit: &crate::Unit) -> Vec<Note> {
    unit.oracle_param_str("rust_crate")
        .map(|name| ledger.unit_dir(&unit.id).join(name))
        .filter(|dir| dir.join("Cargo.toml").is_file())
        .map(|dir| notes_in_crate(&dir))
        .unwrap_or_default()
}

/// A word of code that is a name (`Box`, `leak`).
fn is_name(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

/// A character that continues a name.
fn names(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of `code` (comments and literals already blanked), each with
/// its line: names, `::`, and every other mark on its own.
fn words_of(code: &str) -> Vec<(String, usize)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if names(c) {
            let start = i;
            while i < chars.len() && names(chars[i]) {
                i += 1;
            }
            out.push((chars[start..i].iter().collect(), line));
        } else if c == ':' && chars.get(i + 1) == Some(&':') {
            out.push(("::".to_string(), line));
            i += 2;
        } else {
            out.push((c.to_string(), line));
            i += 1;
        }
    }
    out
}

/// `src` with every comment (line, block — nested — and doc) and every
/// string and character literal (plain, raw with any number of `#`, byte
/// and C strings, byte characters) blanked: each of their characters a
/// space, each newline kept, so the code keeps its lines and columns. A
/// lifetime (`'a`) or a label (`'outer:`) is code, not a character.
pub fn code_only(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(src.len());
    let blank = |out: &mut String, c: char| out.push(if c == '\n' { '\n' } else { ' ' });
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < n && chars[i] != '\n' {
                blank(&mut out, chars[i]);
                i += 1;
            }
            continue;
        }
        if c == '/' && next == Some('*') {
            let mut depth = 0usize;
            while i < n {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
            }
            continue;
        }
        let after_name = i > 0 && names(chars[i - 1]);
        if !after_name {
            if let Some((open, hashes)) = raw_string_at(&chars, i) {
                // Blank through the opening quote, then up to and through
                // the closing quote and its hashes.
                for &ch in &chars[i..open + 1] {
                    blank(&mut out, ch);
                }
                i = open + 1;
                while i < n {
                    if chars[i] == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) {
                        for _ in 0..=hashes {
                            out.push(' ');
                        }
                        i += hashes + 1;
                        break;
                    }
                    blank(&mut out, chars[i]);
                    i += 1;
                }
                continue;
            }
        }
        if c == '"' {
            // A string (a `b` or `c` before it is code, and harmless).
            blank(&mut out, c);
            i += 1;
            while i < n {
                let ch = chars[i];
                blank(&mut out, ch);
                i += 1;
                if ch == '\\' {
                    if let Some(&esc) = chars.get(i) {
                        blank(&mut out, esc);
                        i += 1;
                    }
                } else if ch == '"' {
                    break;
                }
            }
            continue;
        }
        if c == '\'' {
            if next == Some('\\') {
                // An escaped character: `'\n'`, `'\''`, `'\u{1F600}'`.
                blank(&mut out, c);
                blank(&mut out, '\\');
                i += 2;
                if let Some(&esc) = chars.get(i) {
                    blank(&mut out, esc);
                    i += 1;
                }
                while i < n && chars[i] != '\'' && chars[i] != '\n' {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
                if i < n && chars[i] == '\'' {
                    blank(&mut out, '\'');
                    i += 1;
                }
                continue;
            }
            if next.is_some() && next != Some('\n') && chars.get(i + 2) == Some(&'\'') {
                // One character: `'x'`, `'"'`, `'é'`.
                for &ch in &chars[i..i + 3] {
                    blank(&mut out, ch);
                }
                i += 3;
                continue;
            }
            // A lifetime or a label: code.
        }
        out.push(c);
        i += 1;
    }
    out
}

/// At `i`, the start of a raw string (`r"`, `r#"`, `br##"`, `cr"`): the
/// index of its opening quote and its number of `#`; `None` otherwise (a
/// raw name `r#match` is not a string).
fn raw_string_at(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let mut j = i;
    if matches!(chars.get(j), Some('b') | Some('c')) {
        j += 1;
    }
    if chars.get(j) != Some(&'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    (chars.get(j) == Some(&'"')).then_some((j, hashes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str, text: &str) -> Vec<Note> {
        notes(&[(name.to_string(), text.to_string())])
    }

    /// (kind, file:line what) for each place.
    fn places(notes: &[Note]) -> Vec<(Kind, String)> {
        notes
            .iter()
            .flat_map(|n| {
                n.places
                    .iter()
                    .map(move |p| (n.kind, format!("{}:{} {}", p.file, p.line, p.what)))
            })
            .collect()
    }

    #[test]
    fn every_kind_has_its_words() {
        for kind in [Kind::KeptMemory, Kind::PerThread] {
            assert!(KINDS.iter().any(|k| k.kind == kind), "{kind:?}");
        }
        assert!(RULES.iter().all(|r| !r.words.is_empty()));
    }

    #[test]
    fn the_stripper_blanks_comments_and_literals_and_keeps_lines() {
        let src = "let a = 1; // Box::leak here\n\
                   /* outer /* nested Box::leak */ still comment */ let b = 2;\n\
                   /// doc: thread_local!\n\
                   //! inner doc mem::forget\n\
                   /** block doc ManuallyDrop */\n\
                   let s = \"// not a comment\"; let t = \"a \\\" Box::leak\";\n\
                   let r = r#\"raw \"quoted\" Box::leak\"#; let q = r\"C:\\\";\n\
                   let bs = b\"bytes mem::forget\"; let br = br##\"x\"# y\"##;\n\
                   fn f<'a>(x: &'a str) -> char { 'x' }\n\
                   let c = '\\''; let d = '\"'; let e = '\\u{1F600}'; let u = 'é';\n\
                   'outer: loop { break 'outer; }\n\
                   let raw_name = r#match;\n";
        let code = code_only(src);
        assert_eq!(code.lines().count(), src.lines().count());
        for (got, was) in code.lines().zip(src.lines()) {
            assert_eq!(got.chars().count(), was.chars().count(), "{was}");
        }
        for gone in [
            "Box::leak",
            "thread_local",
            "mem::forget",
            "ManuallyDrop",
            "not a comment",
            "quoted",
            "bytes",
            "C:",
            "é",
            "1F600",
        ] {
            assert!(!code.contains(gone), "{gone} left in:\n{code}");
        }
        for kept in [
            "let a = 1;",
            "let b = 2;",
            "let s =",
            "let t =",
            "let q =",
            "let br =",
            "fn f<'a>(x: &'a str) -> char {",
            "let c =",
            "let d =",
            "let e =",
            "'outer: loop { break 'outer; }",
            "let raw_name = r#match;",
        ] {
            assert!(code.contains(kept), "{kept} lost in:\n{code}");
        }
    }

    #[test]
    fn a_string_or_comment_that_never_ends_is_blank_to_the_end() {
        for src in [
            "a /* Box::leak",
            "a \"Box::leak",
            "a r#\"Box::leak\"",
            "a // Box::leak",
        ] {
            let code = code_only(src);
            assert_eq!(code.trim_end(), "a", "{src}");
            assert_eq!(code.chars().count(), src.chars().count(), "{src}");
        }
        assert_eq!(code_only("x '"), "x '");
    }

    #[test]
    fn each_kind_is_found_where_it_is() {
        let src = "use std::mem::ManuallyDrop;\n\
                   fn a() { let n: &'static mut u8 = Box::leak(Box::new(1)); }\n\
                   fn b(v: Vec<u8>) -> &'static [u8] { v.leak() }\n\
                   fn c(s: String) { std::mem::forget(s); }\n\
                   fn d(s: String) { core::mem::forget(s); }\n\
                   fn e(v: Vec<u8>) { let _ = Vec::leak(v); }\n\
                   thread_local! {\n    static X: u8 = 0;\n}\n\
                   fn g(b: Vec<Box<u8>>) { b.into_iter().map(Box::leak).count(); }\n";
        let found = one("logic.rs", src);
        assert_eq!(
            places(&found),
            [
                (Kind::KeptMemory, "logic.rs:1 ManuallyDrop".to_string()),
                (Kind::KeptMemory, "logic.rs:2 Box::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:3 .leak()".to_string()),
                (Kind::KeptMemory, "logic.rs:4 mem::forget".to_string()),
                (Kind::KeptMemory, "logic.rs:5 mem::forget".to_string()),
                (Kind::KeptMemory, "logic.rs:6 Vec::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:10 Box::leak".to_string()),
                (Kind::PerThread, "logic.rs:7 thread_local!".to_string()),
            ]
        );
        // Spaces inside a path change nothing.
        assert_eq!(
            places(&one("x.rs", "let a = Box :: leak(b);\nthread_local !{}\n")),
            [
                (Kind::KeptMemory, "x.rs:1 Box::leak".to_string()),
                (Kind::PerThread, "x.rs:2 thread_local!".to_string()),
            ]
        );
    }

    #[test]
    fn nothing_is_found_in_clean_code_or_in_words_about_it() {
        let src = "// We do not use Box::leak, nor thread_local!.\n\
                   /// Never mem::forget a value here.\n\
                   /* ManuallyDrop? /* no */ */\n\
                   pub fn leak_count(leak: usize) -> usize { leak + 1 }\n\
                   pub fn forget() {}\n\
                   pub fn msg() -> &'static str { \"Box::leak and thread_local! are not used\" }\n\
                   pub fn raw() -> &'static str { r#\"v.leak() \"ManuallyDrop\"\"# }\n\
                   pub struct Leaky { leak: bool }\n\
                   fn f(l: &Leaky) -> bool { l.leak }\n\
                   fn thread_local() {}\n";
        assert_eq!(one("logic.rs", src), Vec::new());
        assert_eq!(short_words(&[]), "");
        assert!(long_lines(&[]).is_empty());
    }

    /// The shape of the first Rust written for cJSON: two `Box::leak`, one
    /// `thread_local!` block (lines as in that file).
    #[test]
    fn the_first_cjson_shape() {
        let mut src = String::new();
        for n in 1..=400 {
            src.push_str(&match n {
                113 => "thread_local! {\n".to_string(),
                114 => "    static HOOKS: RefCell<Hooks> = RefCell::new(Hooks::default());\n"
                    .to_string(),
                115 => "}\n".to_string(),
                266 => "            let n: &'static CJson = Box::leak(Box::new(CJson::new()));\n"
                    .to_string(),
                356 => {
                    "            let leaked: &'static mut [u8] = Box::leak(boxed);\n".to_string()
                }
                _ => format!("// line {n}\n"),
            });
        }
        let found = one("logic.rs", &src);
        assert_eq!(
            places(&found),
            [
                (Kind::KeptMemory, "logic.rs:266 Box::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:356 Box::leak".to_string()),
                (Kind::PerThread, "logic.rs:113 thread_local!".to_string()),
            ]
        );
        assert_eq!(
            short_words(&found),
            "keeps some memory until the program ends; keeps some state per thread"
        );
        assert_eq!(
            long_lines(&found),
            [
                "Some memory this Rust takes may never be given back while the program runs \
                 (`Box::leak` at logic.rs:266 and `Box::leak` at logic.rs:356). C code usually \
                 gives memory back with `free`. A program that runs and ends will not notice; one \
                 that runs for hours can grow.",
                "Some state in this Rust is kept once per thread (`thread_local!` at \
                 logic.rs:113). C keeps one copy for the whole program. With one thread there is \
                 no difference; with several, each thread sees its own.",
                "The judge compares the C and the Rust from outside, so it cannot see this.",
            ]
        );
    }

    /// The shape of its revision: one `Box::leak`, one `std::mem::forget`,
    /// one `thread_local!` left.
    #[test]
    fn the_revised_cjson_shape() {
        let src = "thread_local! {\n    static ERR: Cell<usize> = Cell::new(0);\n}\n\
                   fn node() -> &'static CJson {\n\
                   // Nodes cannot be freed without unsafe: Box::leak, then reused.\n\
                   let n: &'static CJson = Box::leak(Box::new(CJson::new()));\n    n\n}\n\
                   fn give(b: Box<[u8]>) {\n    std::mem::forget(b);\n}\n";
        let found = notes(&[
            ("ffi.rs".to_string(), "pub fn f() {}\n".to_string()),
            ("logic.rs".to_string(), src.to_string()),
        ]);
        assert_eq!(
            places(&found),
            [
                (Kind::KeptMemory, "logic.rs:6 Box::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:10 mem::forget".to_string()),
                (Kind::PerThread, "logic.rs:1 thread_local!".to_string()),
            ]
        );
    }

    #[test]
    fn three_places_then_how_many_more() {
        let p = |line: usize| Place {
            file: "logic.rs".into(),
            line,
            what: "Box::leak".into(),
        };
        assert_eq!(places_words(&[p(1)]), "`Box::leak` at logic.rs:1");
        assert_eq!(
            places_words(&[p(1), p(2), p(3)]),
            "`Box::leak` at logic.rs:1, `Box::leak` at logic.rs:2 and `Box::leak` at logic.rs:3"
        );
        assert_eq!(
            places_words(&[p(1), p(2), p(3), p(4), p(5)]),
            "`Box::leak` at logic.rs:1, `Box::leak` at logic.rs:2, `Box::leak` at logic.rs:3 \
             and 2 more"
        );
    }

    #[test]
    fn a_crate_folder_is_read_from_its_src() {
        let dir =
            std::env::temp_dir().join(format!("harness-core-worth-knowing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/inner")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        std::fs::write(dir.join("src/lib.rs"), "mod inner;\n").unwrap();
        std::fs::write(dir.join("src/inner/mod.rs"), "\nthread_local! {}\n").unwrap();
        std::fs::write(dir.join("src/notes.txt"), "Box::leak\n").unwrap();
        std::fs::write(
            dir.join("build.rs"),
            "fn main() { Box::leak(Box::new(1)); }\n",
        )
        .unwrap();
        let found = notes_in_crate(&dir);
        assert_eq!(
            places(&found),
            [(Kind::PerThread, "inner/mod.rs:2 thread_local!".to_string())]
        );
        assert_eq!(notes_in_crate(&dir.join("nowhere")), Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
