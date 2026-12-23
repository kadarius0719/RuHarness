//! Where a piece's own C asks whether a memory checker is on. Such C may do
//! something else in the build with the checker (zstd leaves its crash
//! handlers out there), and a test program must print the same in both, so
//! its question names the lines.
//!
//! It is a search of the text, and the question says so: the names a compiler
//! gives a program for this ([`ASKS`]), and those the project's own files
//! define by one of them, in its words or under an `#if` that asks it.

use crate::trajectory::SourceFile;
use harness_core::sources::strip_comments;
use std::collections::BTreeSet;

/// The names by which C learns of a checker: gcc's and clang's own macro,
/// and what is asked of `__has_feature`.
const ASKS: [&str; 4] = [
    "__SANITIZE_ADDRESS__",
    "address_sanitizer",
    "memory_sanitizer",
    "undefined_behavior_sanitizer",
];

/// Most lines named.
const SHOWN: usize = 10;

/// Longest path or name shown, in characters.
const SHOWN_MAX: usize = 200;

/// The sentences for the test program's question, for the piece's own files
/// `own` among `sources`; empty where none of them asks.
pub(crate) fn words(own: &[String], sources: &[SourceFile]) -> String {
    let lines = lines(own, sources);
    if lines.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = (lines.iter().take(SHOWN))
        .map(|(file, line, name)| {
            let shown = |text| crate::printable(text, SHOWN_MAX);
            format!("{}:{line} ({})", shown(file), shown(name))
        })
        .collect();
    let more = match lines.len().saturating_sub(SHOWN) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!(
        "A search of this unit's text finds that it asks whether a memory checker is on: \
         {}{more}. The harness runs the driver on the C built without the checker and with it, and \
         the output must be the same. Read those lines, and print nothing that differs between the \
         two builds (whether a handler is set, how often a function is called, how much memory is \
         taken); if that leaves something of the unit untested, say so in the notes.\n",
        shown.join(", ")
    )
}

/// Each line of the piece's own files that names one of [`ASKS`] or a name
/// built on one: the file, the 1-based line, and the first such name.
fn lines(own: &[String], sources: &[SourceFile]) -> Vec<(String, usize, String)> {
    let texts: Vec<(&str, String)> = sources
        .iter()
        .map(|s| {
            let text = strip_comments(&s.bytes);
            (s.path.as_str(), String::from_utf8_lossy(&text).into_owned())
        })
        .collect();
    let mut asks: BTreeSet<String> = ASKS.map(str::to_string).into();
    // A name may be built on one defined in a file read later.
    loop {
        let before = asks.len();
        for (_, text) in &texts {
            built_on(text, &mut asks);
        }
        if asks.len() == before {
            break;
        }
    }
    let mut out = Vec::new();
    for (path, text) in &texts {
        if !own.iter().any(|f| f == path) {
            continue;
        }
        for (n, line) in text.lines().enumerate() {
            if let Some(name) = names(line).find(|w| asks.contains(*w)) {
                out.push((path.to_string(), n + 1, name.to_string()));
            }
        }
    }
    out
}

/// The names in a line of C.
fn names(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
}

/// Add to `asks` every macro `text` defines by one of its names: in the
/// macro's own words, or in a branch of an `#if` that asks one.
fn built_on(text: &str, asks: &mut BTreeSet<String>) {
    // Whether each open `#if` asks, an `#elif` of it included.
    let mut open: Vec<bool> = Vec::new();
    for line in text.lines() {
        let Some(directive) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let directive = directive.trim_start();
        let mut words = names(directive);
        let Some(word) = words.next() else { continue };
        match word {
            "if" | "ifdef" | "ifndef" => open.push(words.any(|w| asks.contains(w))),
            "elif" | "elifdef" | "elifndef" => {
                let asked = words.any(|w| asks.contains(w));
                if let Some(top) = open.last_mut() {
                    *top |= asked;
                }
            }
            "endif" => {
                open.pop();
            }
            "define" => {
                let Some(name) = words.next() else { continue };
                if open.contains(&true) || words.any(|w| asks.contains(w)) {
                    asks.insert(name.to_string());
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(path: &str, text: &str) -> SourceFile {
        SourceFile {
            path: path.to_string(),
            bytes: text.as_bytes().to_vec(),
            part: None,
        }
    }

    /// The shape of zstd's file and its header: the header makes a name of
    /// its own of the compiler's answer, and the piece asks that name.
    #[test]
    fn the_lines_that_ask_for_a_checker_are_named() {
        let header = source(
            "src/check.h",
            "#ifndef CHECK_H\n#define CHECK_H\n#if defined(__has_feature)\n\
             #  if __has_feature(address_sanitizer)\n#    define WITH_CHECKER 1\n#  endif\n\
             #elif defined(__SANITIZE_ADDRESS__)\n#  define WITH_CHECKER 1\n#endif\n\
             #define PLAIN 1\n#endif\n",
        );
        let c = source(
            "src/x.c",
            "#include \"check.h\"\n/* WITH_CHECKER in a comment */\nint f(void)\n{\n\
             #ifndef WITH_CHECKER\n    set_handler();\n#endif\n    return PLAIN;\n}\n",
        );
        let own = ["src/x.c".to_string()];
        let both = [c, header];
        assert_eq!(
            lines(&own, &both),
            [("src/x.c".to_string(), 5, "WITH_CHECKER".to_string())]
        );
        let words = words(&own, &both);
        for part in [
            "A search of this unit's text",
            "src/x.c:5 (WITH_CHECKER).",
            "print nothing that differs between the two builds",
        ] {
            assert!(words.contains(part), "{part}: {words}");
        }
    }

    /// A header that asks for itself says nothing of a piece that does not.
    #[test]
    fn a_piece_that_asks_nothing_is_told_nothing() {
        let header = source(
            "src/check.h",
            "#ifdef __SANITIZE_ADDRESS__\n#define WITH_CHECKER 1\n#endif\n",
        );
        let c = source(
            "src/x.c",
            "#include \"check.h\"\nint f(void) { return 1; }\n",
        );
        assert_eq!(words(&["src/x.c".to_string()], &[c, header]), "");
    }

    #[test]
    fn many_lines_are_counted_and_not_all_named() {
        let c = source("x.c", &"#ifdef __SANITIZE_ADDRESS__\n#endif\n".repeat(13));
        let words = words(&["x.c".to_string()], &[c]);
        assert_eq!(words.matches("x.c:").count(), SHOWN, "{words}");
        assert!(words.contains(" and 3 more."), "{words}");
    }
}
