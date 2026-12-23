//! What the text of one C file says once the compiler's preprocessor has
//! been over it: the functions this build defines, the helpers written in
//! headers that the file's own code reaches, and the macros and files of the
//! project that took part.
//!
//! The scan reads the C as it is written, every branch of every `#if`. This
//! module reads what `cc -E -dD` prints of a file under the build's own
//! flags, so a name under an `#if` that is false here is simply not there,
//! and a macro that stands for a function shows the function. Which names
//! the compiled C takes from elsewhere is not read here: the caller
//! (harness-oracle's `in_build`) has the compiler's object for that.

use crate::layouts::{
    code_lines, declared_name, line_marker, lines, own_in_headers, shared_only, Origin,
};
use std::collections::{BTreeMap, BTreeSet};

/// What one preprocessed file holds. Files are named as the compiler's line
/// markers name them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// The functions written `static` or `inline` outside the file itself
    /// and outside the computer's own headers that its code reaches, or that
    /// one of those reaches: `(file, name)`, sorted.
    pub helpers: BTreeSet<(String, String)>,
    /// Every function defined, by name, in a file of the project: the text
    /// before its body, on one line.
    pub functions: BTreeMap<String, String>,
    /// Every function declared there and not defined, the same way.
    pub declared: BTreeMap<String, String>,
    /// Every macro defined in a file of the project, or on the command line.
    pub macros: BTreeSet<String>,
    /// The files read, the computer's own headers left out.
    pub files: BTreeSet<String>,
    /// The functions of the file itself, and the helpers its code reaches,
    /// that call what a failed `assert` of `<assert.h>` calls
    /// ([`harness_core::in_build::ASSERT_FAILS`]).
    pub asserting: BTreeSet<String>,
}

/// Read `preprocessed`, what `cc -E -dD` printed of the C file `own_file`
/// (its path exactly as the compiler was given it). `None` when the parser
/// could not run.
pub fn read(preprocessed: &str, own_file: &str) -> Option<Read> {
    let (text, origins) = code_lines(preprocessed, own_file);
    let mut out = Read::default();
    // The file each line of the text belongs to, as an index into `names`.
    let mut names: Vec<String> = vec![own_file.to_string()];
    let mut file_of: Vec<usize> = Vec::with_capacity(origins.len());
    let mut now = 0;
    for (line, origin) in preprocessed.split('\n').zip(&origins) {
        if let Some((name, _)) = line_marker(line) {
            let name = name.replace("\\\"", "\"").replace("\\\\", "\\");
            now = names.iter().position(|n| *n == name).unwrap_or_else(|| {
                names.push(name.clone());
                names.len() - 1
            });
            // `<built-in>`, `<command line>`: no file.
            if *origin != Origin::System && !name.starts_with('<') {
                out.files.insert(name);
            }
        } else if *origin != Origin::System {
            if let Some(name) = macro_name(line) {
                out.macros.insert(name.to_string());
            }
        }
        file_of.push(now);
    }

    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_c::LANGUAGE.into()).ok()?;
    let tree = parser.parse(text.as_bytes(), None)?;
    let root = tree.root_node();
    let src = text.as_bytes();
    let reached: BTreeSet<usize> = own_in_headers(root, src, &origins)
        .into_iter()
        .filter(|(_, origin)| *origin == Origin::Own)
        .map(|(rows, _)| rows.start)
        .collect();
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        let row = lines(node).start;
        let origin = origins.get(row).copied().unwrap_or(Origin::System);
        if origin == Origin::System {
            continue;
        }
        let Some(name) = declared_name(node, src) else {
            continue;
        };
        if node.kind() == "declaration" {
            let head = one_line(&text[node.byte_range()]);
            let head = head.trim_end_matches(';').trim_end();
            if head.contains('(') {
                out.declared.insert(name.to_string(), head.to_string());
            }
            continue;
        }
        if node.kind() != "function_definition" {
            continue;
        }
        let body = node
            .child_by_field_name("body")
            .map_or(node.end_byte(), |b| b.start_byte());
        out.functions
            .insert(name.to_string(), one_line(&text[node.start_byte()..body]));
        let helper = origin == Origin::Project && shared_only(node, src) && reached.contains(&row);
        let mut words = text[body..node.end_byte()]
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| w.starts_with("__assert"));
        if (origin == Origin::Own || helper)
            && words.any(|w| harness_core::in_build::ASSERT_FAILS.contains(&w))
        {
            out.asserting.insert(name.to_string());
        }
        if helper {
            let file = file_of.get(row).and_then(|&i| names.get(i));
            if let Some(file) = file {
                out.helpers.insert((file.clone(), name.to_string()));
            }
        }
    }
    out.declared
        .retain(|name, _| !out.functions.contains_key(name));
    Some(out)
}

/// `text` on one line, each run of white space one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name a `#define` line defines.
fn macro_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("#define ")?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// `preprocessed` without its `#define` and `#undef` lines (each left
/// empty): what the compiler takes as an already preprocessed file, where a
/// directive has no meaning. Its line markers and pragmas stay.
pub fn without_macros(preprocessed: &str) -> String {
    let mut out = String::with_capacity(preprocessed.len());
    for line in preprocessed.split_inclusive('\n') {
        if line.starts_with("#define ") || line.starts_with("#undef ") {
            out.push('\n');
        } else {
            out.push_str(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `cc -E -dD` printed (shortened) of a file whose header holds a
    /// helper that is used, one that only the first uses, one that nothing
    /// uses, and a macro that stands for the first.
    const PRINTED: &str = "\
# 1 \"/p/lib/unit.c\"
# 1 \"<built-in>\" 1
#define __APPLE__ 1
# 1 \"<command line>\" 1
#define WIDE 1
# 1 \"<built-in>\" 2
# 1 \"/p/lib/unit.c\" 2
# 1 \"/usr/include/stdio.h\" 1 3 4
#define EOF (-1)
static inline int sys_inline(int c) { return c; }
# 2 \"/p/lib/unit.c\" 2
# 1 \"/p/lib/../inc/unit.h\" 1
#define UNIT_H
#define isError(c) isErr(c)
static int deep(int v) { return v; }
static __inline __attribute__((unused)) int
isErr(int c)
{ return deep(c); }
static int unused_one(int v) { return v; }
extern int other(int a,
                 long b);
int counted;
# 3 \"/p/lib/unit.c\" 2
static int mine(int a) { return a; }
int add(int a, int b) { return isErr(a) + mine(b) + sys_inline(a); }
";

    #[test]
    fn only_what_the_files_code_reaches_is_a_helper() {
        let read = read(PRINTED, "/p/lib/unit.c").expect("read");
        let header = "/p/lib/../inc/unit.h".to_string();
        assert_eq!(
            read.helpers,
            [
                (header.clone(), "deep".to_string()),
                (header.clone(), "isErr".to_string())
            ]
            .into()
        );
        let names: Vec<&str> = read.functions.keys().map(String::as_str).collect();
        assert_eq!(names, ["add", "deep", "isErr", "mine", "unused_one"]);
        assert_eq!(
            read.functions["isErr"],
            "static __inline __attribute__((unused)) int isErr(int c)"
        );
        assert_eq!(read.functions["add"], "int add(int a, int b)");
        assert_eq!(
            read.declared,
            [(
                "other".to_string(),
                "extern int other(int a, long b)".to_string()
            )]
            .into()
        );
        assert_eq!(read.files, ["/p/lib/unit.c".to_string(), header].into());
        // The project's own macros, and the command line's; none of the
        // computer's headers.
        for (name, there) in [
            ("isError", true),
            ("UNIT_H", true),
            ("WIDE", true),
            ("EOF", false),
        ] {
            assert_eq!(read.macros.contains(name), there, "{name}");
        }
    }

    #[test]
    fn a_preprocessed_file_keeps_its_lines_and_loses_its_macros() {
        let left = without_macros(PRINTED);
        assert_eq!(left.lines().count(), PRINTED.lines().count());
        assert!(!left.contains("#define") && left.contains("# 1 \"/p/lib/unit.c\" 2\n"));
        assert!(left.contains("int add(int a, int b)"));
    }
}
