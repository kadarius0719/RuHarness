//! A plain reading of C text, token by token, with no grammar: which lines
//! are preprocessor directives, where the bodies of functions are, and which
//! of their lines hold something a bug could be planted in.
//!
//! Bugs are planted where a grammar's tree says there is an operator or a
//! number (`harness_scan::mutants`). When the tree is wrong, that reader
//! finds nothing and has no way to know it: zstd's cover.c, 1,347 lines of
//! ordinary code, was read as one parse error and gave no place at all, and
//! its test program was accepted with its strength never measured (the run
//! of 2026-12-21). This reader is the second opinion. It knows far less, so
//! an odd construct cannot make it lose a whole file, and it says only what
//! is certain: a line it names holds a whole number, a comparison, an `&&`,
//! an arithmetic sign between two operands, a `!`, or a text.

use std::collections::BTreeSet;
use std::ops::Range;

/// The byte ranges of `src`'s preprocessor directives: each from its `#` to
/// the end of its line, the lines a backslash or an open comment carries it
/// on to included.
pub fn directive_spans(src: &[u8]) -> Vec<Range<usize>> {
    tokens(src)
        .into_iter()
        .filter(|t| matches!(t.kind, Kind::Directive))
        .map(|t| t.span)
        .collect()
}

/// The 1-based lines of `src` that lie in a function's body, whichever `#if`
/// branch they are in, and hold something a bug could be planted in. Empty
/// for a file of declarations and tables, and for functions such as `return
/// x;` or an empty body: there is truly nothing to change in those.
///
/// A line this leaves out may still hold a place (a `*` can multiply or name
/// a pointer, so it is not counted); a line it names holds one.
pub fn plantable_lines(src: &[u8]) -> BTreeSet<u32> {
    let tokens = tokens(src);
    let mut lines = BTreeSet::new();
    let mut line = 1u32;
    let mut counted = 0usize;
    walk(src, &tokens, |i, at| {
        if at.in_body && plantable(&tokens, i, src) {
            let start = tokens[i].span.start;
            let newlines = src[counted..start].iter().filter(|b| **b == b'\n').count();
            line = line.saturating_add(u32::try_from(newlines).unwrap_or(u32::MAX));
            counted = start;
            lines.insert(line);
        }
    });
    lines
}

/// A function's body, as this reader finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// Its bytes, from its `{` to its `}`, both included; to the end of the
    /// text when it is never closed.
    pub span: Range<usize>,
    /// The function's name: the word before its parameters. Empty when none
    /// could be told (an old-style head).
    pub name: String,
}

/// The body of every function of `src`, in the order they end. Where the
/// branches of an `#if` close one body twice, it is listed twice.
pub fn function_bodies(src: &[u8]) -> Vec<Body> {
    let tokens = tokens(src);
    let mut bodies = Vec::new();
    let body = |at: &Place, end: usize| Body {
        span: at.opened..end,
        name: at.name.as_ref().map_or_else(String::new, |n| {
            String::from_utf8_lossy(&src[n.clone()]).into_owned()
        }),
    };
    let last = walk(src, &tokens, |i, at| {
        let closes = at.depth == 1 && tokens[i].kind == Kind::Sign;
        if at.in_body && closes && src[tokens[i].span.start] == b'}' {
            bodies.push(body(at, tokens[i].span.end));
        }
    });
    if last.in_body {
        bodies.push(body(&last, src.len()));
    }
    bodies
}

/// Read `tokens` in order, `each` called before every one that is no
/// directive with its index and the place it is read at. The place after
/// the last.
fn walk(src: &[u8], tokens: &[Token], mut each: impl FnMut(usize, &Place)) -> Place {
    let mut at = Place::default();
    // The place at each open `#if`: every branch of the group starts there.
    // Without this, two heads for one body (`#if … int f(a) { #else int
    // f(b) { #endif`) open two braces for the one that closes.
    let mut groups: Vec<Place> = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Directive {
            each(i, &at);
            at.step(token, src);
            continue;
        }
        match directive_word(&src[token.span.clone()]) {
            "if" | "ifdef" | "ifndef" => groups.push(at.clone()),
            "else" | "elif" | "elifdef" | "elifndef" => {
                if let Some(open) = groups.last() {
                    at = open.clone();
                }
            }
            "endif" => {
                groups.pop();
            }
            _ => {}
        }
    }
    at
}

/// Where the reading stands: how deep in braces, and what was read since
/// the last declaration ended.
#[derive(Debug, Clone, Default)]
struct Place {
    /// Open braces, those of an `extern "C" {` block not counted.
    depth: usize,
    /// The outermost open brace is a function's.
    in_body: bool,
    /// Open parentheses.
    parens: usize,
    /// Nothing was read since the last declaration ended.
    started: bool,
    /// A parenthesis closed since then, not an attribute's.
    parameters: bool,
    /// A `=` or a `typedef` was read since then: a brace is no body.
    not_a_head: bool,
    /// The word before was an attribute's: its parentheses are not
    /// parameters.
    attribute: bool,
    /// Inside an attribute's parentheses.
    in_attribute: bool,
    /// The token before.
    before: Option<Token>,
    /// The token before that word or sign.
    before_that: Option<Kind>,
    /// The name of the function whose head this is, as far as it was read:
    /// the word before the last parentheses that follow a type (`GEN(x)
    /// static int f(int a)`: `f`), or before the first.
    name: Option<Range<usize>>,
    /// Where the outermost open brace stands.
    opened: usize,
}

impl Place {
    /// Read one token that is no directive.
    fn step(&mut self, token: &Token, src: &[u8]) {
        let (kind, text) = (token.kind, &src[token.span.clone()]);
        if self.depth > 0 {
            match text {
                b"{" if kind == Kind::Sign => self.depth += 1,
                b"}" if kind == Kind::Sign => {
                    self.depth -= 1;
                    if self.depth == 0 && self.in_body {
                        *self = Place::default();
                    }
                }
                _ => {}
            }
            return;
        }
        let attribute = std::mem::take(&mut self.attribute);
        let before = self.before.replace(token.clone());
        let before_that = std::mem::replace(&mut self.before_that, before.as_ref().map(|t| t.kind));
        let after_text = before.as_ref().is_some_and(|t| t.kind == Kind::Text);
        match (kind, text) {
            (Kind::Sign, b"(") => {
                self.in_attribute |= attribute && self.parens == 0;
                let word = before.filter(|t| t.kind == Kind::Word && !attribute);
                let typed = matches!(before_that, Some(Kind::Word | Kind::Star));
                if let Some(word) = word.filter(|_| self.parens == 0) {
                    if typed || self.name.is_none() {
                        self.name = Some(word.span);
                    }
                }
                self.parens += 1;
            }
            (Kind::Sign, b")") => {
                self.parens = self.parens.saturating_sub(1);
                if self.parens == 0 && !std::mem::take(&mut self.in_attribute) {
                    self.parameters = true;
                }
            }
            (Kind::Sign, b";") if self.parens == 0 => {
                *self = Place::default();
                return;
            }
            (Kind::Sign, b"=") if self.parens == 0 => self.not_a_head = true,
            (Kind::Sign, b"{") if after_text => {
                // `extern "C" {`: what it holds is at file scope.
                *self = Place::default();
                return;
            }
            (Kind::Sign, b"{") => {
                self.depth = 1;
                self.opened = token.span.start;
                self.parens = 0;
                // A brace with nothing before it opens the body of an
                // old-style head: `int f(a) int a; {`.
                self.in_body = !self.started || (self.parameters && !self.not_a_head);
            }
            // The end of an `extern "C"` block.
            (Kind::Sign, b"}") => {
                *self = Place::default();
                return;
            }
            (Kind::Word, b"typedef") => self.not_a_head = true,
            (Kind::Word, b"__attribute__" | b"__attribute" | b"__declspec" | b"_Alignas")
            | (Kind::Word, b"alignas") => self.attribute = true,
            _ => {}
        }
        self.started = true;
    }
}

/// What a token is, as far as this reader tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A name or a keyword.
    Word,
    /// A number, whole or not.
    Number,
    /// A string.
    Text,
    /// A character constant.
    Character,
    /// A `*`, which can end a type (`char *f(void)`).
    Star,
    /// Any other operator or punctuation mark.
    Sign,
    /// A whole preprocessor directive.
    Directive,
}

/// One token of the text.
#[derive(Debug, Clone)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// Its bytes.
    pub span: Range<usize>,
}

/// The operators of more than one character, the longest first.
const LONG_SIGNS: [&[u8]; 22] = [
    b"<<=", b">>=", b"...", b"->", b"++", b"--", b"<<", b">>", b"<=", b">=", b"==", b"!=", b"&&",
    b"||", b"+=", b"-=", b"*=", b"/=", b"%=", b"&=", b"|=", b"^=",
];

/// `src` as tokens, comments and blanks left out: the one reading of C text
/// without a grammar, for this module and for the cutter
/// (`harness_scan::cut_file`).
pub fn tokens(src: &[u8]) -> Vec<Token> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut line_start = true;
    while i < src.len() {
        let rest = &src[i..];
        let (kind, len) = match rest[0] {
            b'\n' => {
                line_start = true;
                i += 1;
                continue;
            }
            b if b.is_ascii_whitespace() || b == 0x0b => {
                i += 1;
                continue;
            }
            b'\\' => {
                i += splice(rest).unwrap_or(1);
                continue;
            }
            b'/' if matches!(rest.get(1), Some(b'*' | b'/')) => {
                i += comment(rest);
                continue;
            }
            b'#' if line_start => (Kind::Directive, directive(rest)),
            b'%' if line_start && rest.get(1) == Some(&b':') => (Kind::Directive, directive(rest)),
            b'"' => (Kind::Text, quoted(rest)),
            b'\'' => (Kind::Character, quoted(rest)),
            b if b.is_ascii_digit()
                || (b == b'.' && rest.get(1).is_some_and(u8::is_ascii_digit)) =>
            {
                (Kind::Number, number(rest))
            }
            b if word_byte(b) => (
                Kind::Word,
                rest.iter()
                    .position(|b| !word_byte(*b))
                    .unwrap_or(rest.len()),
            ),
            b'*' if rest.get(1) != Some(&b'=') => (Kind::Star, 1),
            _ => (
                Kind::Sign,
                LONG_SIGNS
                    .iter()
                    .find(|s| rest.starts_with(s))
                    .map_or(1, |s| s.len()),
            ),
        };
        line_start = false;
        out.push(Token {
            kind,
            span: i..i + len,
        });
        i += len;
    }
    out
}

/// A byte of a name (one outside ASCII belongs to a name in C23).
fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

/// The length of the line splice `rest` starts with, if it is one.
pub fn splice(rest: &[u8]) -> Option<usize> {
    if rest.starts_with(b"\\\n") {
        Some(2)
    } else if rest.starts_with(b"\\\r\n") {
        Some(3)
    } else {
        None
    }
}

/// The length of the comment `rest` starts with, its line's end left out.
fn comment(rest: &[u8]) -> usize {
    if rest.starts_with(b"/*") {
        return rest[2..]
            .windows(2)
            .position(|w| w == b"*/")
            .map_or(rest.len(), |at| at + 4);
    }
    let mut i = 0;
    while i < rest.len() && rest[i] != b'\n' {
        i += splice(&rest[i..]).unwrap_or(1);
    }
    i
}

/// The length of the string or character constant `rest` starts with. One
/// never closed ends with its line (the apostrophe of `#error don't`).
fn quoted(rest: &[u8]) -> usize {
    let mut i = 1;
    while i < rest.len() && rest[i] != b'\n' {
        if rest[i] == rest[0] {
            return i + 1;
        }
        i += if rest[i] == b'\\' {
            splice(&rest[i..]).unwrap_or(2)
        } else {
            1
        };
    }
    i.min(rest.len())
}

/// The length of the number `rest` starts with, whole or not, its suffix
/// and an exponent's sign included.
fn number(rest: &[u8]) -> usize {
    let hex = rest.starts_with(b"0x") || rest.starts_with(b"0X");
    let mut i = 1;
    while i < rest.len() {
        let exponent = match rest[i - 1] {
            b'e' | b'E' => !hex,
            b'p' | b'P' => true,
            _ => false,
        };
        if !(word_byte(rest[i]) || rest[i] == b'.' || (exponent && matches!(rest[i], b'+' | b'-')))
        {
            break;
        }
        i += 1;
    }
    i
}

/// The length of the directive `rest` starts with: to the end of its line,
/// past splices and comments.
fn directive(rest: &[u8]) -> usize {
    let mut i = 0;
    while i < rest.len() && rest[i] != b'\n' {
        let here = &rest[i..];
        i += match here[0] {
            b'/' if matches!(here.get(1), Some(b'*' | b'/')) => comment(here),
            b'"' | b'\'' => quoted(here),
            _ => splice(here).unwrap_or(1),
        };
    }
    i.min(rest.len())
}

/// The word that names a directive (`ifdef`), empty for a bare `#`.
pub fn directive_word(text: &[u8]) -> &str {
    let after = after_mark(text);
    let end = after
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(after.len());
    std::str::from_utf8(&after[..end]).unwrap_or("")
}

/// What follows a directive's `#`.
pub fn after_mark(directive: &[u8]) -> &[u8] {
    directive
        .strip_prefix(b"#")
        .or_else(|| directive.strip_prefix(b"%:"))
        .unwrap_or(directive)
        .trim_ascii_start()
}

/// Whether token `i`, in a body, is something a bug could be planted in.
fn plantable(tokens: &[Token], i: usize, src: &[u8]) -> bool {
    let text = &src[tokens[i].span.clone()];
    let before = i.checked_sub(1).map(|b| &tokens[b]);
    let before_text = before.map_or(&b""[..], |t| &src[t.span.clone()]);
    // A name or a number ends right before: the sign here has two sides. A
    // `)` before it can close a cast (`(int)-x`), and `return` starts one.
    let operand = match before.map(|t| t.kind) {
        Some(Kind::Number) => true,
        Some(Kind::Word) => !matches!(
            before_text,
            b"return" | b"case" | b"else" | b"do" | b"goto" | b"sizeof"
        ),
        _ => before_text == b"]",
    };
    match tokens[i].kind {
        Kind::Number => whole_number(text),
        Kind::Text => text.get(1).is_some_and(u8::is_ascii_alphanumeric),
        Kind::Sign => match text {
            b"==" | b"!=" | b"<=" | b">=" | b"||" | b"!" => true,
            // GNU C's `&&label` takes an address.
            b"&&" => operand || before_text == b")",
            b"+" | b"-" | b"/" | b"%" | b"|" | b"^" | b"<<" | b">>" => operand,
            _ => false,
        },
        Kind::Word | Kind::Character | Kind::Star | Kind::Directive => false,
    }
}

/// Whether a number is a whole one written in decimal or hex: the ones a
/// bug makes one larger or zero.
fn whole_number(text: &[u8]) -> bool {
    let end = text
        .iter()
        .rposition(|b| !matches!(b, b'u' | b'U' | b'l' | b'L'))
        .map_or(0, |at| at + 1);
    let (digits, suffix) = text.split_at(end);
    let hex = digits
        .strip_prefix(b"0x")
        .or_else(|| digits.strip_prefix(b"0X"));
    let (digits, radix) = match hex {
        Some(hex) => (hex, 16),
        None => (digits, 10),
    };
    let octal = radix == 10 && digits.len() > 1 && digits[0] == b'0';
    suffix.len() <= 3
        && !octal
        && std::str::from_utf8(digits)
            .ok()
            .and_then(|d| u64::from_str_radix(d, radix).ok())
            .is_some_and(|n| n < u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(src: &str) -> Vec<u32> {
        plantable_lines(src.as_bytes()).into_iter().collect()
    }

    /// One line per thing a bug can change; `*` and a lone `<` are left
    /// out, as they can be a pointer or belong to a macro's argument.
    #[test]
    fn what_a_body_holds_is_named_line_by_line() {
        let body = [
            ("return x;", false),
            ("return 7;", true),
            ("return 0xffUL;", true),
            ("return 017;", false),
            ("return 1.5;", false),
            ("return 1e+5;", false),
            ("return x == y;", true),
            ("return x && y;", true),
            ("goto *(&&done);", false),
            ("return x + y;", true),
            ("return -x;", false),
            ("return (int)-x;", false),
            ("x++;", false),
            ("x += y;", false),
            ("return p->next;", false),
            ("return !x;", true),
            ("return \"word\";", true),
            ("return \"%s\";", false),
            ("return 'x';", false),
            ("/* 7 == 8 */ // 9", false),
        ];
        for (code, holds) in body {
            let src = format!("int f(int x)\n{{\n  {code}\n}}\n");
            assert_eq!(lines(&src), if holds { vec![3] } else { vec![] }, "{code}");
        }
    }

    #[test]
    fn only_a_functions_body_counts() {
        for src in [
            "int x = 4;\n",
            "static const int t[2] = { 1, 2 };\n",
            "struct s { int a[3]; int b : 4; };\n",
            "struct __attribute__((aligned(8))) s { int a[3]; };\n",
            "enum e { A = 1, B = 1 << 2 };\n",
            "typedef int (*fn)(int);\ntypedef struct { char b[8]; } s;\n",
            "int (*table[])(void) = { f, g };\nint n[] = { 1 };\n",
            "#define TWICE(x) { \\\n  (x) + 1; }\n",
            "int f(int a[3]);\n",
        ] {
            assert_eq!(lines(src), Vec::<u32>::new(), "{src}");
        }
        for (src, want) in [
            ("int f(void) { return 1; }\n", vec![1]),
            ("extern \"C\" {\nint f(void) { return 1; }\n}\n", vec![2]),
            // Old-style parameters, a macro word, an attribute.
            ("int f(a)\nint a;\n{\n  return a + 1;\n}\n", vec![4]),
            ("int NI f(void) NOEXCEPT\n{ return 1; }\n", vec![2]),
            ("int f(void) __attribute__((cold)) { return 1; }\n", vec![1]),
            ("struct s f(void) { return g(1); }\nint x = 3;\n", vec![1]),
            (
                "struct s { int a[3]; };\nint f(void) {\n return 2; }\n",
                vec![3],
            ),
        ] {
            assert_eq!(lines(src), want, "{src}");
        }
    }

    /// zstd's cover.c: one body under three heads. The body ends where it
    /// ends, so what follows is at file scope again.
    #[test]
    fn heads_in_each_branch_of_an_if_open_one_body() {
        let src = "#if A\nint f(int x) {\n#elif B\nint f(long x) {\n#else\nint f(char x) {\n\
                   #endif\n  return x + 1;\n}\nint t = 4;\nint g(void) { return 5; }\n";
        assert_eq!(lines(src), vec![8, 11]);
    }

    #[test]
    fn a_body_has_its_functions_name() {
        for (src, want) in [
            ("static int f(int a) { return a; }\n", "f"),
            ("char *f(void) { return 0; }\n", "f"),
            ("int NI f(int a) ATTR(3) { return a; }\n", "f"),
            ("__attribute__((cold)) int f(void) { return 1; }\n", "f"),
            ("GEN(x)\nGEN(y)\nstatic T\nf(int a)\n{ return a; }\n", "f"),
            ("TEST(group, case) { check(1); }\n", "TEST"),
            ("int f(a) int a; { return a; }\n", ""),
            ("int f(void) { if (x) { y(); }\n", "f"),
        ] {
            let bodies = function_bodies(src.as_bytes());
            assert_eq!(bodies.len(), 1, "{src}");
            assert_eq!(bodies[0].name, want, "{src}");
            assert!(src[bodies[0].span.clone()].starts_with('{'), "{src}");
        }
        let two = "int f(int a) { return a; }\nint t = 1;\nint g(void) { return 1; }\n";
        let found: Vec<&str> = function_bodies(two.as_bytes())
            .into_iter()
            .map(|b| &two[b.span])
            .collect();
        assert_eq!(found, ["{ return a; }", "{ return 1; }"]);
    }

    #[test]
    fn a_directive_runs_to_the_end_of_its_last_line() {
        let src = "#define A \"/*\" \\\n  + 1\nint x;\n  # if B /* on\n and on */ > 2\nint y;\n\
                   #error don't\nint z; # not one\n%: endif\n";
        let found: Vec<&str> = directive_spans(src.as_bytes())
            .into_iter()
            .map(|r| &src[r])
            .collect();
        assert_eq!(
            found,
            [
                "#define A \"/*\" \\\n  + 1",
                "# if B /* on\n and on */ > 2",
                "#error don't",
                "%: endif"
            ]
        );
    }

    /// Any bytes are read to their end: nothing here may panic.
    #[test]
    fn broken_text_is_read_to_its_end() {
        for src in [
            "",
            "\\",
            "\"",
            "'",
            "\"\\",
            "/*",
            "/",
            "#",
            "%:",
            "}",
            "0x",
            "1e",
            ")",
            "{{{",
            "#else",
            "#endif\n}",
            "int f(void) { return \"a\\\nb\" ",
            "\u{e9}t\u{e9}(1) { 2 ",
        ] {
            let _ = lines(src);
            let _ = directive_spans(src.as_bytes());
            let _ = function_bodies(src.as_bytes());
        }
    }
}
