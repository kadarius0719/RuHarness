//! The functions a C file compiles out of the project's headers, read from
//! the compiler's own text of the file (`cc -E`).
//!
//! A piece's code need not be in its `.c` file: zstd's xxhash.c is two
//! `#define`s and an `#include`, and every function it gives the program is
//! written in xxhash.h, which other files include for its declarations
//! alone. Which of a header's functions a file compiles, and whether it
//! compiles them in the form the rest of the program calls, is decided by
//! macros, so it is read after the preprocessor, not from the header.

use crate::layouts::{code_lines, own_in_headers, shared_only, Origin};
use std::ops::RangeInclusive;

/// A function a C file compiles out of a header of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderFunction {
    /// The header, spelled as the compiler names it.
    pub file: String,
    /// Its lines there, 1-based.
    pub lines: RangeInclusive<u32>,
    /// It is neither `static` nor `inline` here: the form the rest of the
    /// program calls. Another file may compile the same lines all the same:
    /// under another name, pasted together from macros, or as a weak
    /// function, of which the linker keeps one.
    pub exported: bool,
}

/// The functions `own_file` (its path as the compiler was given it) compiles
/// out of the project's headers, from `preprocessed`, what `cc -E` printed
/// of it: each exported one, each its own code calls, and each that one of
/// those calls. A `static` one nothing reaches is not in the program and is
/// left out. Headers of the computer's own are never read.
pub fn functions(preprocessed: &str, own_file: &str) -> Vec<HeaderFunction> {
    let (text, origins) = code_lines(preprocessed, own_file);
    let mut parser = tree_sitter::Parser::new();
    if parser
        .set_language(&tree_sitter_c::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text.as_bytes(), None) else {
        return Vec::new();
    };
    let root = tree.root_node();
    let mut cursor = root.walk();
    let exported: std::collections::BTreeSet<usize> = root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "function_definition" && !shared_only(*n, text.as_bytes()))
        .map(|n| n.start_position().row)
        .collect();
    let places = places(preprocessed);
    let mut out: Vec<HeaderFunction> = own_in_headers(root, text.as_bytes(), &origins)
        .into_iter()
        .filter(|(_, origin)| *origin == Origin::Own)
        .filter_map(|(rows, _)| {
            let first = rows.start;
            let (file, start) = places.get(first).copied().flatten()?;
            // A function that spans lines of another file (a table read in
            // by `#include` in its middle) keeps only its own file's.
            let end = (places.get(rows)?.iter().flatten())
                .filter(|(f, _)| *f == file)
                .map(|(_, n)| *n)
                .max()?;
            Some(HeaderFunction {
                file: unescaped(file),
                lines: start..=end,
                exported: exported.contains(&first),
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.file, a.lines.start()).cmp(&(&b.file, b.lines.start())));
    out
}

/// Every file the preprocessor read for `preprocessed`, spelled as the
/// compiler names it, each once; what is no file (`<built-in>`) included.
pub fn files_read(preprocessed: &str) -> Vec<String> {
    let names: std::collections::BTreeSet<&str> = preprocessed
        .split('\n')
        .filter_map(marker)
        .map(|(file, _)| file)
        .collect();
    names.into_iter().map(unescaped).collect()
}

/// Of each line of the preprocessor's text, the file (as the marker writes
/// it) and the line it was; `None` before the first marker, and for a
/// marker's own line.
fn places(preprocessed: &str) -> Vec<Option<(&str, u32)>> {
    let mut at: Option<(&str, u32)> = None;
    preprocessed
        .split('\n')
        .map(|line| {
            if let Some(marked) = marker(line) {
                at = Some(marked);
                return None;
            }
            let here = at;
            if let Some((_, n)) = at.as_mut() {
                *n = n.saturating_add(1);
            }
            here
        })
        .collect()
}

/// `# <n> "<file>" <flags>`: the file, and the number of the line after it.
fn marker(line: &str) -> Option<(&str, u32)> {
    let (n, rest) = line.strip_prefix("# ")?.split_once(' ')?;
    let (file, _) = rest.strip_prefix('"')?.rsplit_once('"')?;
    Some((file, n.parse().ok()?))
}

/// A marker's file name without the backslashes it is written with.
fn unescaped(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' {
            chars.next().unwrap_or(c)
        } else {
            c
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of xxhash.c: the functions are the header's, one of them
    /// calls a helper there, another helper nobody calls, and a shared
    /// header gives one more helper.
    #[test]
    fn the_functions_a_file_compiles_out_of_headers_are_found_with_their_lines() {
        let text = "\
# 1 \"/p/lib/x.c\"\n\
# 1 \"<built-in>\" 1\n\
# 1 \"/usr/include/stdlib.h\" 1 3\n\
int abs(int n) { return n; }\n\
# 2 \"/p/lib/x.c\" 2\n\
# 1 \"/p/lib/x.h\" 1\n\
\n\
# 1 \"/p/lib/mem.h\" 1\n\
static inline int twice(int n) { return n * 2; }\n\
static inline int never(int n) { return n * 3; }\n\
# 3 \"/p/lib/x.h\" 2\n\
int X_declared(int n);\n\
# 40 \"/p/lib/x.h\"\n\
static int tail(int n)\n\
{\n\
    return twice(n) + 1;\n\
}\n\
static int unused(int n) { return n; }\n\
int ns_X(int n)\n\
{\n\
# 60 \"/p/lib/x.h\"\n\
    return tail(n);\n\
}\n\
# 4 \"/p/lib/x.c\" 2\n";
        let found = functions(text, "/p/lib/x.c");
        let of = |file: &str, lines, exported| HeaderFunction {
            file: file.into(),
            lines,
            exported,
        };
        assert_eq!(
            found,
            [
                of("/p/lib/mem.h", 1..=1, false),
                of("/p/lib/x.h", 40..=43, false),
                of("/p/lib/x.h", 45..=61, true),
            ]
        );
        assert_eq!(
            files_read(text),
            [
                "/p/lib/mem.h",
                "/p/lib/x.c",
                "/p/lib/x.h",
                "/usr/include/stdlib.h",
                "<built-in>",
            ]
        );
        // A file that has only the header's declarations compiles none.
        let declared = "# 1 \"/p/lib/y.c\"\n# 1 \"/p/lib/x.h\" 1\nint X(int n);\n\
                        # 2 \"/p/lib/y.c\" 2\nint y(void) { return X(1); }\n";
        assert_eq!(functions(declared, "/p/lib/y.c"), []);
    }

    #[test]
    fn a_name_with_a_quote_reads_as_it_is() {
        assert_eq!(unescaped(r#"/p/a\"b\\c.h"#), r#"/p/a"b\c.h"#);
    }
}
