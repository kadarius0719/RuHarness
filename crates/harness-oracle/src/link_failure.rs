//! A failed link of the whole program with a piece in Rust, in plain words
//! (the `whole-program` check's detail when the mixed program does not
//! link): the names the linker says are missing and the C files whose
//! objects use them, read from the three linkers a user may have — Apple's
//! `ld`, GNU `ld` and LLVM's `lld`. When nothing can be read, the linker's
//! first lines stand in.

use std::path::PathBuf;

/// The lead of every detail this module writes.
pub(crate) const LEAD: &str = harness_core::features::WHOLE_PROGRAM_LINK_LEAD;

/// How many names, or files, a detail lists before "and N more".
const LIST_LIMIT: usize = 5;

/// How many of the linker's lines the fallback quotes, and its length cap.
const FALLBACK_LINES: usize = 3;
const FALLBACK_CHARS: usize = 300;

/// What a linker's output says is missing.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Missing {
    /// The undefined names, as the C spells them, in first-seen order.
    pub names: Vec<String>,
    /// The base names of the objects the linker says use them
    /// (`001-blocks.o`), in first-seen order.
    pub objects: Vec<String>,
}

impl Missing {
    fn name(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !self.names.iter().any(|n| n == name) {
            self.names.push(name.to_string());
        }
    }

    fn objects_in(&mut self, text: &str) {
        for object in object_names(text) {
            if !self.objects.contains(&object) {
                self.objects.push(object);
            }
        }
    }
}

/// The base names of the object files (`*.o`) a line names, wherever they
/// sit: `_finalize in 001-blocks.o`, `/x/002-b.o: in function`,
/// `/x/002-b.o:(main)`.
fn object_names(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || ":()'\"`,‘’".contains(c))
        .filter(|t| t.len() > 2 && t.ends_with(".o"))
        .map(|t| t.rsplit('/').next().unwrap_or(t).to_string())
        .collect()
}

/// Read the missing names and the objects that use them from a linker's
/// output (any of the three forms; empty when it is none of them).
pub(crate) fn read(text: &str) -> Missing {
    let mut missing = Missing::default();
    // Apple's ld: `  "_name", referenced from:` then indented
    // `      _func in 001-a.o` lines (a `...` line when there are more).
    let mut in_apple = false;
    // lld: `error: undefined symbol: name` then `>>> referenced by` lines.
    let mut in_lld = false;
    // GNU ld: `/x/002-b.o: in function `main':` names the object of the
    // `undefined reference` lines after it.
    let mut gnu_function: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('"') {
            if let Some((quoted, tail)) = rest.split_once('"') {
                if tail.trim() == ", referenced from:" {
                    // The Mach-O spelling has one more leading underscore.
                    missing.name(quoted.strip_prefix('_').unwrap_or(quoted));
                    in_apple = true;
                    in_lld = false;
                    continue;
                }
            }
        }
        if in_apple {
            if t == "..." {
                continue;
            }
            if line.starts_with(char::is_whitespace) {
                if let Some((_, object)) = t.rsplit_once(" in ") {
                    missing.objects_in(object);
                    continue;
                }
            }
            in_apple = false;
        }
        if let Some((_, rest)) = t.split_once("undefined symbol: ") {
            missing.name(rest);
            in_lld = true;
            continue;
        }
        if in_lld {
            if let Some(rest) = t.strip_prefix(">>>") {
                missing.objects_in(rest);
                continue;
            }
            in_lld = false;
        }
        if t.contains(": in function ") {
            gnu_function = object_names(t.split(": in function ").next().unwrap_or(t));
            continue;
        }
        if let Some((before, rest)) = t.split_once("undefined reference to ") {
            let rest = rest.trim_start_matches(['`', '\'', '‘', '"']);
            let end = rest.find(['\'', '’', '`', '"']).unwrap_or(rest.len());
            missing.name(&rest[..end]);
            // A line that names its object (a reference from data) says
            // whose it is; else the last `in function` line does.
            let own = object_names(before);
            let objects = if own.is_empty() { &gnu_function } else { &own };
            for object in objects {
                if !missing.objects.contains(object) {
                    missing.objects.push(object.clone());
                }
            }
            continue;
        }
    }
    missing
}

/// The C file an object of the harness's build came from: `NNN-stem.o` is
/// the `NNN`th of `sources` (from 1) when its stem is `stem`
/// ([`crate::perf::build::compile_objects_with`]'s naming).
fn source_of(object: &str, sources: &[PathBuf]) -> Option<String> {
    let (place, rest) = object.split_once('-')?;
    let stem = rest.strip_suffix(".o")?;
    let source = sources.get(place.parse::<usize>().ok()?.checked_sub(1)?)?;
    if source.file_stem()?.to_str()? != stem {
        return None;
    }
    Some(source.file_name()?.to_str()?.to_string())
}

/// `a`, `a and b`, `a, b and c`; past [`LIST_LIMIT`], `a, …, e and N more`.
fn list(items: &[String]) -> String {
    if items.len() > LIST_LIMIT {
        return format!(
            "{} and {} more",
            items[..LIST_LIMIT].join(", "),
            items.len() - LIST_LIMIT
        );
    }
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// The `whole-program` check's detail for a mixed program that did not
/// link: `words` is the failed command's output, `sources` the C files the
/// build compiled, in its order (to name the files whose objects use what
/// is missing).
pub(crate) fn detail(words: &str, sources: &[PathBuf]) -> String {
    let missing = read(words);
    if missing.names.is_empty() {
        return fallback(words);
    }
    let names: Vec<String> = missing.names.iter().map(|n| format!("`{n}`")).collect();
    let (verb, pronoun) = if names.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    let mut files: Vec<String> = Vec::new();
    for object in &missing.objects {
        if let Some(file) = source_of(object, sources) {
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    let users = match files.len() {
        0 => String::new(),
        1 => format!(" — {} uses {pronoun}", files[0]),
        _ => format!(" — {} use {pronoun}", list(&files)),
    };
    format!("{LEAD}: {} {verb} missing{users}", list(&names))
}

/// The harness's own `cc failed (exit status: 1):` line before the output.
pub(crate) fn is_driver_line(line: &str) -> bool {
    line.contains(" failed (") && line.ends_with("):")
}

/// The lead and the linker's first few lines, joined and cut to a sane
/// length (the compiler driver's own `cc failed (…)` line left out).
fn fallback(words: &str) -> String {
    let lines: Vec<&str> = words
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_driver_line(l))
        .take(FALLBACK_LINES)
        .collect();
    let quoted = lines.join(" / ");
    if quoted.is_empty() {
        return LEAD.to_string();
    }
    let cut = match quoted.char_indices().nth(FALLBACK_CHARS) {
        Some((at, _)) => format!("{}…", &quoted[..at]),
        None => quoted,
    };
    harness_core::file_names::kept_on_the_line(format!("{LEAD}: {cut}"), words)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Apple's ld, as cmark's mixed link printed it (2026-12-08).
    const APPLE: &str = "cc failed (exit status: 1):\n\
Undefined symbols for architecture arm64:\n  \
\"_cmark_strbuf__initbuf\", referenced from:\n      \
_finalize in 001-blocks.o\n      \
_cmark_render_html in 007-html.o\n      \
_cmark_clean_url in 008-inlines.o\n      \
_cmark_clean_title in 008-inlines.o\n      \
_cmark_parse_inlines in 008-inlines.o\n      \
...\n\
ld: symbol(s) not found for architecture arm64\n\
clang: error: linker command failed with exit code 1 (use -v to see invocation)\n";

    /// GNU ld (binutils), two names, one referenced from data.
    const GNU: &str = "cc failed (exit status: 1):\n\
/usr/bin/ld: /home/u/p/migration/build/u-a/whole_mixed.obj/002-main.o: in function `main':\n\
main.c:(.text.startup+0x1d): undefined reference to `a_counter'\n\
/usr/bin/ld: main.c:(.text.startup+0x2a): undefined reference to `a_limit'\n\
/usr/bin/ld: /home/u/p/migration/build/u-a/whole_mixed.obj/003-other.o:(.data.rel+0x0): undefined reference to `a_counter'\n\
collect2: error: ld returned 1 exit status\n";

    /// LLVM's lld.
    const LLD: &str = "cc failed (exit status: 1):\n\
ld.lld: error: undefined symbol: a_counter\n\
>>> referenced by main.c\n\
>>>               /home/u/p/migration/build/u-a/whole_mixed.obj/002-main.o:(main)\n\
>>> referenced by other.c\n\
>>>               /home/u/p/migration/build/u-a/whole_mixed.obj/003-other.o:(other)\n\
\n\
ld.lld: error: undefined symbol: a_limit\n\
>>> referenced by main.c\n\
>>>               /home/u/p/migration/build/u-a/whole_mixed.obj/002-main.o:(main)\n\
clang: error: linker command failed with exit code 1 (use -v to see invocation)\n";

    fn sources(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|n| PathBuf::from("/p/src").join(n))
            .collect()
    }

    #[test]
    fn apple_ld_names_the_symbol_without_its_underscore_and_the_objects() {
        let m = read(APPLE);
        assert_eq!(m.names, ["cmark_strbuf__initbuf"]);
        assert_eq!(m.objects, ["001-blocks.o", "007-html.o", "008-inlines.o"]);
        let src = sources(&[
            "blocks.c",
            "b.c",
            "c.c",
            "d.c",
            "e.c",
            "f.c",
            "html.c",
            "inlines.c",
        ]);
        assert_eq!(
            detail(APPLE, &src),
            "the program does not link with this piece in Rust: `cmark_strbuf__initbuf` is \
             missing — blocks.c, html.c and inlines.c use it"
        );
    }

    #[test]
    fn gnu_ld_names_every_symbol_and_the_objects_of_its_functions() {
        let m = read(GNU);
        assert_eq!(m.names, ["a_counter", "a_limit"]);
        assert_eq!(m.objects, ["002-main.o", "003-other.o"]);
        assert_eq!(
            detail(GNU, &sources(&["a.c", "main.c", "other.c"])),
            "the program does not link with this piece in Rust: `a_counter` and `a_limit` are \
             missing — main.c and other.c use them"
        );
    }

    #[test]
    fn lld_names_every_symbol_and_the_objects_that_reference_it() {
        let m = read(LLD);
        assert_eq!(m.names, ["a_counter", "a_limit"]);
        assert_eq!(m.objects, ["002-main.o", "003-other.o"]);
        assert_eq!(
            detail(LLD, &sources(&["a.c", "main.c"])),
            "the program does not link with this piece in Rust: `a_counter` and `a_limit` are \
             missing — main.c uses them"
        );
    }

    #[test]
    fn many_names_and_files_are_cut_at_five() {
        let mut text = String::from("Undefined symbols for architecture arm64:\n");
        let mut files = Vec::new();
        for i in 1..=7 {
            text.push_str(&format!(
                "  \"_s{i}\", referenced from:\n      _f in {i:03}-f{i}.o\n"
            ));
            files.push(format!("f{i}.c"));
        }
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        assert_eq!(
            detail(&text, &sources(&files)),
            "the program does not link with this piece in Rust: `s1`, `s2`, `s3`, `s4`, `s5` \
             and 2 more are missing — f1.c, f2.c, f3.c, f4.c, f5.c and 2 more use them"
        );
    }

    #[test]
    fn objects_the_harness_did_not_build_are_left_out() {
        // A stem that does not match its place, a member of a library, a
        // place past the list: none can be told, so the clause goes.
        let text = "  \"_x\", referenced from:\n      _f in 001-other.o\n      \
                    _g in libfoo.a(bar.o)\n      _h in 009-a.o\n";
        assert_eq!(
            detail(text, &sources(&["a.c"])),
            "the program does not link with this piece in Rust: `x` is missing"
        );
    }

    #[test]
    fn output_with_no_names_quotes_the_first_lines_cut_short() {
        let text = format!(
            "cc failed (exit status: 1):\n\nld: library not found for -lnothere\n\
             clang: error: linker command failed with exit code 1\nthird line\nfourth line {}\n",
            "x".repeat(400)
        );
        assert_eq!(
            detail(&text, &[]),
            "the program does not link with this piece in Rust: ld: library not found for \
             -lnothere / clang: error: linker command failed with exit code 1 / third line"
        );
        let long = format!("ld: {}\n", "y".repeat(500));
        let d = detail(&long, &[]);
        assert!(d.ends_with('…'), "{d}");
        assert_eq!(d.chars().count(), LEAD.len() + 2 + FALLBACK_CHARS + 1);
        assert_eq!(detail("cc failed (exit status: 1):\n", &[]), LEAD);
        // The harness's own last line is kept whole, once.
        let way_on = harness_core::file_names::way_on("harness.toml");
        for more in ["", "a\nb\nc\nd\n", &long] {
            let d = detail(&format!("x.c:1:1: error: no\n{more}\n{way_on}"), &[]);
            assert!(d.ends_with(&way_on) && !d.contains('\n'), "{d}");
            assert_eq!(d.matches(&way_on).count(), 1, "{d}");
        }
    }
}
