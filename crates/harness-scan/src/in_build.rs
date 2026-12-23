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
    /// The macros without arguments that the text prints from outside the
    /// project (the computer's headers, the compiler itself), by name, each
    /// with the text it stands for once every macro in it is put in: only
    /// those the file's own code never sees change, whose text is then a value
    /// (a number, a string, an expression of them).
    pub outside: BTreeMap<String, String>,
    /// The words of every macro of the project's files, by its name.
    bodies: BTreeMap<String, BTreeSet<String>>,
}

impl Read {
    /// The names of `written` (a C file's text, its comments taken out), and
    /// of the project's macros it uses, however deep.
    pub fn names_used(&self, written: &str) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        let mut waiting: Vec<String> = words(written).map(str::to_string).collect();
        while let Some(word) = waiting.pop() {
            if out.contains(&word) {
                continue;
            }
            if let Some(body) = self.bodies.get(&word) {
                waiting.extend(body.iter().cloned());
            }
            out.insert(word);
        }
        out
    }
}

/// The names in a text of C: a number's own letters are none.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
}

/// How deep one macro's text is followed into others, and the longest text
/// that is followed at all: above it the text is no value to show.
const EXPAND_DEPTH: usize = 16;
const EXPAND_MAX: usize = 400;

/// The words a value's text may hold: C's own names of number types. A name
/// that ends in `_t` is a type of a header's.
const TYPE_WORDS: [&str; 9] = [
    "char", "short", "int", "long", "signed", "unsigned", "float", "double", "_Bool",
];

/// `body` with every macro of `macros` in it put in; `None` when what is left
/// is no value.
fn value(body: &str, macros: &BTreeMap<String, String>, depth: usize) -> Option<String> {
    if depth > EXPAND_DEPTH || body.contains('#') {
        return None;
    }
    let mut out = String::new();
    let mut rest = body;
    while let Some(c) = rest.chars().next() {
        let quoted = c == '"' || c == '\'';
        let len = if quoted {
            let mut escaped = false;
            let end = rest.char_indices().skip(1).find(|&(_, d)| {
                let ends = d == c && !escaped;
                escaped = d == '\\' && !escaped;
                ends
            });
            end?.0 + 1
        } else if c.is_ascii_digit() || c.is_ascii_alphabetic() || c == '_' {
            rest.find(|d: char| !(d.is_ascii_alphanumeric() || d == '_' || d == '.'))
                .unwrap_or(rest.len())
        } else {
            c.len_utf8()
        };
        let (token, after) = rest.split_at(len);
        rest = after;
        if quoted || !(c.is_ascii_alphabetic() || c == '_') {
            out.push_str(token);
        } else if let Some(body) = macros.get(token) {
            out.push_str(&value(body, macros, depth + 1)?);
        } else if TYPE_WORDS.contains(&token) || (token.ends_with("_t") && !token.contains('.')) {
            out.push_str(token);
        } else {
            return None;
        }
        if out.len() > EXPAND_MAX {
            return None;
        }
    }
    let out = one_line(&out);
    let says = out.contains(|c: char| c.is_ascii_digit() || c == '"' || c == '\'');
    says.then_some(out)
}

/// The macros of [`Read::outside`]: `defined` holds, by name, the text of
/// each macro without arguments that does not change, and whether it
/// was defined outside the project.
fn outside(defined: BTreeMap<String, Option<(bool, String)>>) -> BTreeMap<String, String> {
    let mut macros = BTreeMap::new();
    let mut from_outside = BTreeSet::new();
    for (name, one) in defined {
        if let Some((outside, body)) = one {
            if outside {
                from_outside.insert(name.clone());
            }
            macros.insert(name, body);
        }
    }
    from_outside
        .into_iter()
        .filter_map(|name| {
            let value = value(&macros[&name], &macros, 0)?;
            Some((name, value))
        })
        .collect()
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
    // Every macro without arguments, as it stands where the file's own code
    // begins (clang's <limits.h> takes the system's names back and defines
    // them again): `None` once that changes after it.
    let mut in_code = false;
    let mut defined: BTreeMap<String, Option<(bool, String)>> = BTreeMap::new();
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
        } else if let Some(name) = macro_name(line) {
            let after = &line["#define ".len() + name.len()..];
            if *origin != Origin::System {
                out.macros.insert(name.to_string());
                let body = out.bodies.entry(name.to_string()).or_default();
                body.extend(words(after).map(str::to_string));
            }
            let one = (!after.starts_with('(')).then(|| {
                let outside = *origin == Origin::System || names[now] == "<built-in>";
                (outside, after.trim().to_string())
            });
            let was = defined.get(name);
            let changed = in_code && was.is_some_and(|was| *was != one);
            defined.insert(name.to_string(), if changed { None } else { one });
        } else if let Some(name) = line.strip_prefix("#undef ") {
            defined.insert(name.trim().to_string(), None);
        } else if *origin == Origin::Own && !line.trim().is_empty() && !line.starts_with('#') {
            in_code = true;
        }
        file_of.push(now);
    }

    out.outside = outside(defined);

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

/// The project's headers whose text, as `preprocessed` holds it, names the
/// header itself: `__FILE__` in a function of theirs, in a build that takes
/// the folder `root` away from it. Each with its path as the compiler was
/// asked for it, and what `__FILE__` is there.
pub fn headers_naming_themselves(preprocessed: &str, root: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut now: Option<(&str, String)> = None;
    for line in preprocessed.split('\n') {
        if let Some((name, flags)) = line_marker(line) {
            let system = flags.split_whitespace().any(|f| f == "3");
            let rel = name.strip_prefix(root).and_then(|r| r.strip_prefix('/'));
            now = rel
                .filter(|rel| !system && !rel.ends_with(".c"))
                // The compiler leaves out a folder that is only a dot.
                .map(|rel| (name, format!("\"{}\"", rel.replace("/./", "/"))));
        } else if let Some((name, literal)) = &now {
            if !line.starts_with('#') && line.contains(literal.as_str()) {
                out.insert(name.to_string(), literal.trim_matches('"').to_string());
            }
        }
    }
    out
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

    /// The values of the macros the computer's headers define: put in whole,
    /// and only where the code sees one definition whose text is a value.
    #[test]
    fn a_macro_from_outside_the_project_is_known_by_its_value() {
        let printed = "\
# 1 \"/p/unit.c\"
# 1 \"<built-in>\" 1
#define __INT_MAX__ 2147483647
#define __VERSION__ \"a compiler 1.0\"
# 1 \"<command line>\" 1
#define LEVEL 3
# 1 \"<built-in>\" 2
# 1 \"/p/unit.c\" 2
# 1 \"/usr/include/unistd.h\" 1 3 4
#define _POSIX_VERSION 200112L
#define INT_MAX __INT_MAX__
#define TICKS ((clock_t)TICKS_RAW)
#define TICKS_RAW 1000000
#define stdin __stdinp
#define EMPTY
#define TWICE 1
#undef TWICE
#define TWICE 2
#define CHANGED 5
#define GONE 7
#undef GONE
#define CALLED(x) 8
#define PASTE a ## 1
#define SELF SELF + 1
# 2 \"/p/unit.c\" 2
#define OWN _POSIX_VERSION
#define SHOW(x) show(OWN, x)
int f(void) { return 200112L; }
# 1 \"/usr/include/late.h\" 1 3 4
#undef CHANGED
#define CHANGED 6
#define LATE 9
# 5 \"/p/unit.c\" 2
";
        let read = read(printed, "/p/unit.c").expect("read");
        let value = |name: &str| read.outside.get(name).map(String::as_str);
        for (name, stands_for) in [
            ("_POSIX_VERSION", Some("200112L")),
            ("INT_MAX", Some("2147483647")),
            ("TICKS", Some("((clock_t)1000000)")),
            ("TWICE", Some("2")),
            ("LATE", Some("9")),
            ("__VERSION__", Some("\"a compiler 1.0\"")),
        ] {
            assert_eq!(value(name), stands_for, "{name}");
        }
        for name in [
            "stdin", "EMPTY", "CHANGED", "GONE", "CALLED", "PASTE", "SELF", "OWN", "LEVEL",
        ] {
            assert_eq!(value(name), None, "{name}");
        }
        // A name of the project's own macro counts, through another.
        let used = read.names_used("int f(void) { return SHOW(INT_MAX); }");
        for name in ["SHOW", "OWN", "_POSIX_VERSION", "INT_MAX"] {
            assert!(used.contains(name), "{name}: {used:?}");
        }
        assert!(!used.contains("TICKS"));
    }

    #[test]
    fn a_header_that_names_itself_is_found_by_what_it_says() {
        let printed = "\
# 1 \"/p/src/x.c\"
# 1 \"/p/src/../inc/x.h\" 1
#define WHERE \"src/../inc/x.h\"
# 1 \"/p/src/./y.h\" 1
static const char *y(void) { return \"src/y.h\"; }
# 3 \"/p/src/../inc/x.h\" 2
static int quiet(void) { return 1; }
# 1 \"/usr/include/z.h\" 1 3
# 2 \"/p/src/x.c\" 2
const char *c = \"src/x.c\";
";
        assert_eq!(
            headers_naming_themselves(printed, "/p"),
            [("/p/src/./y.h".to_string(), "src/y.h".to_string())].into()
        );
    }

    #[test]
    fn a_preprocessed_file_keeps_its_lines_and_loses_its_macros() {
        let left = without_macros(PRINTED);
        assert_eq!(left.lines().count(), PRINTED.lines().count());
        assert!(!left.contains("#define") && left.contains("# 1 \"/p/lib/unit.c\" 2\n"));
        assert!(left.contains("int add(int a, int b)"));
    }
}
