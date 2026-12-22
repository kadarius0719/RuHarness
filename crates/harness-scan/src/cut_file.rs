//! Cutting one large C file into several C files that together are the same
//! program, so that each can be moved to Rust as a piece of its own.
//!
//! A spike (2026-12-21): nothing in the plan, the questions or the judge
//! uses it yet.
//!
//! zstd's `zstd_compress.c` is 8,404 lines. No model can be asked for its
//! Rust in one question. The harness already moves files that call each other
//! one at a time, so a file cut in C needs nothing new. [`cut`] makes the cut
//! on the text alone, at the boundaries of whole functions:
//!
//! - Part K holds the bodies of the functions of its range. Everything before
//!   its range that is no function body (directives, types, declarations)
//!   stays, in order, so the preprocessor and the types stand where they stood
//!   in the original; what comes after its range is left out.
//! - A function of another range leaves a prototype where its body stood, and
//!   only in the parts that name it. A `static` function named by another part
//!   loses `static`; one that only its own part names keeps it.
//! - An inline function, and a table that never changes, is repeated in each
//!   part that needs it, still `static`.
//! - A variable that can change is defined in one part and declared `extern`
//!   in the others that name it.
//!
//! `#line` keeps every line number and the file's name as they were, so an
//! `assert` prints the same words and the compiler's messages name the
//! original.
//!
//! **What is a guess, and what checks it.** This reader has no grammar and
//! does not run the preprocessor (every branch of an `#if` counts). "Named"
//! means the word stands in the text, through any macro of the file or its
//! headers, or could be what a macro pastes together (`fast_##mode`): too many
//! names, never too few, but for a name pasted from arguments alone (`a##b`).
//! A name missed that way does not compile or does not
//! link. So a caller must compile the parts, compare the names they export
//! with the original's, and see that no private variable that can change is in
//! two of them ([`Decided::Copied`]). [`cut`] refuses what neither the text nor
//! an object can settle ([`Refusal`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

/// What to cut.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The file's path exactly as the compiler is given it: what `__FILE__`
    /// stands for.
    pub file: &'a str,
    /// Its text.
    pub text: &'a [u8],
    /// The text of every project header it includes, directly or not. They
    /// say which macros stand for `static` and `inline`, and whether a header
    /// holds a variable that every part would get its own copy of.
    pub headers: &'a [&'a [u8]],
    /// Every name the program's other objects define or take from elsewhere,
    /// the C library's included: a function that loses `static` must not
    /// answer to one of them, and is renamed when it would.
    pub taken: &'a BTreeSet<String>,
    /// How many bytes of functions a part may hold. One larger function is a
    /// part by itself.
    pub max_bytes: usize,
}

/// The parts, in the order of the file, and every decision made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    /// The parts.
    pub parts: Vec<Part>,
    /// What was decided, in the order of the file.
    pub decisions: Vec<Decision>,
}

/// One part: a C file of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Its text. Compile it with the original's arguments, the original's
    /// folder first among those a quoted include searches (`-iquote`).
    pub text: Vec<u8>,
    /// The functions whose bodies are in its range.
    pub functions: Vec<String>,
    /// The bytes of those functions.
    pub own_bytes: usize,
    /// The functions and tables repeated in it from elsewhere in the file.
    pub repeated: Vec<String>,
    /// The bytes of those.
    pub repeated_bytes: usize,
}

/// One decision about a named thing of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// The function, variable or macro.
    pub name: String,
    /// The 1-based line it stands at.
    pub line: usize,
    /// What was decided.
    pub what: Decided,
}

/// What was decided. Parts are counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decided {
    /// A function that is no longer `static`, because these other parts name
    /// it.
    LostStatic(Vec<usize>),
    /// Its name, no longer private, is taken in the program: it is called
    /// this instead.
    Renamed(String),
    /// An inline function or a constant, repeated in these parts.
    Repeated(Vec<usize>),
    /// A variable that can change: defined in the first part, named in the
    /// others.
    Shared(usize, Vec<usize>),
    /// A macro call that defines private functions: whole, in these parts.
    MacroRepeated(Vec<usize>),
    /// A macro call that defines functions other files can call: whole, in
    /// this part only.
    MacroOnce(usize),
    /// A variable that can change, private to every file that has it: a
    /// header's own, or one inside an inline function (named here by that
    /// function). Each of these parts has a copy of its own, if this build has
    /// the variable at all; zstd's and lz4's stand under a debug `#if`. The
    /// text cannot say, and an object can: the cut is wrong when the
    /// unoptimised objects of two parts both hold it.
    Copied(Vec<usize>),
    /// A function larger than a part may be: a part's only function.
    Larger(usize),
    /// Functions one `#if` group ties together: in one part.
    Tied(usize),
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |parts: &[usize]| {
            let shown: Vec<String> = parts.iter().map(usize::to_string).collect();
            shown.join(", ")
        };
        write!(f, "line {}: `{}` ", self.line, self.name)?;
        match &self.what {
            Decided::LostStatic(parts) => {
                write!(f, "is no longer static: named by part {}", list(parts))
            }
            Decided::Renamed(to) => write!(f, "is called `{to}`: its name is taken"),
            Decided::Repeated(parts) => write!(f, "is repeated in part {}", list(parts)),
            Decided::Shared(owner, parts) => write!(
                f,
                "is defined in part {owner} and declared in part {}",
                list(parts)
            ),
            Decided::MacroRepeated(parts) => write!(
                f,
                "defines private functions: the whole call is in part {}",
                list(parts)
            ),
            Decided::MacroOnce(part) => {
                write!(f, "defines functions: the call is in part {part} only")
            }
            Decided::Copied(parts) => write!(
                f,
                "keeps a variable that can change: were it in this build, part {} would each have \
                 their own",
                list(parts)
            ),
            Decided::Larger(bytes) => write!(f, "is {bytes} bytes: a part by itself"),
            Decided::Tied(n) => write!(f, "is tied by an `#if` to the {n} functions after it"),
        }
    }
}

/// Why a file is not cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The 1-based line of what stopped it.
    pub line: usize,
    /// Why, in words.
    pub why: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.why)
    }
}

/// Cut `request.text` into parts, or say why not.
pub fn cut(request: &Request<'_>) -> Result<Cut, Refusal> {
    let mut macros = Macros::default();
    for header in request.headers {
        macros.read(header, &tokens(header));
    }
    let own_tokens = tokens(request.text);
    macros.read(request.text, &own_tokens);
    let source = Source::read(request.text, own_tokens, &macros)?;
    if source.items.iter().all(|i| i.kind != Kind::Function) {
        return Err(source.refuse(0, "it holds no function"));
    }
    source.nothing_unsafe()?;
    let outside = Outside::read(request.headers, &macros);
    let planner = Planner {
        source: &source,
        macros: &macros,
        outside: &outside,
        request,
        words: (0..source.items.len()).map(|i| source.words(i)).collect(),
        defs: source.definitions(),
        tied: source.tied(),
    };
    planner.cut()
}

/// The words that make a function inline.
const INLINE: [&str; 6] = [
    "inline",
    "__inline",
    "__inline__",
    "__forceinline",
    "always_inline",
    "__always_inline__",
];

/// Words that no function or variable is named.
const KEYWORDS: [&str; 26] = [
    "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "struct",
    "union", "enum", "const", "volatile", "static", "extern", "inline", "typedef", "register",
    "auto", "return", "if", "else", "for", "while", "sizeof",
];

/// Words whose parentheses are no parameters.
const ATTRIBUTES: [&str; 9] = [
    "__attribute__",
    "__attribute",
    "__declspec",
    "_Alignas",
    "alignas",
    "__asm__",
    "__asm",
    "asm",
    "__typeof__",
];

// ---------------------------------------------------------------------------
// Tokens. `harness_core::c_code` holds the same reading but keeps it to
// itself; when this module is wired in, the two become one.

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    /// A name, a keyword or a number.
    Word,
    /// A string.
    Text,
    /// An operator, a mark, a character constant.
    Sign,
    /// A whole directive line. One under `#if 0` reaches to the group's end:
    /// what stands there is prose.
    Directive,
}

/// One token.
#[derive(Debug, Clone)]
struct Token {
    is: Is,
    at: Range<usize>,
}

/// The operators that must not be read as two.
const LONG_SIGNS: [&[u8]; 6] = [b"==", b"!=", b"->", b"<=", b">=", b"&&"];

/// `src` as tokens, blanks and comments left out.
fn tokens(src: &[u8]) -> Vec<Token> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80;
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    let mut line_start = true;
    // Under `#if 0`: how many groups are open inside it.
    let mut dead: Option<usize> = None;
    while i < src.len() {
        let rest = &src[i..];
        let (is, len) = match rest[0] {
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
            b'#' if line_start => (Is::Directive, directive(rest)),
            b'"' => (Is::Text, quoted(rest)),
            b'\'' => (Is::Sign, quoted(rest)),
            b if word(b) => (
                Is::Word,
                rest.iter().position(|b| !word(*b)).unwrap_or(rest.len()),
            ),
            _ => (
                Is::Sign,
                LONG_SIGNS
                    .iter()
                    .find(|s| rest.starts_with(s))
                    .map_or(1, |s| s.len()),
            ),
        };
        line_start = false;
        let at = i..i + len;
        i += len;
        if let Some(open) = &mut dead {
            let mut ends = false;
            if is == Is::Directive {
                match directive_word(&src[at.clone()]) {
                    "if" | "ifdef" | "ifndef" => *open += 1,
                    "endif" if *open > 0 => *open -= 1,
                    "endif" => ends = true,
                    "else" | "elif" | "elifdef" | "elifndef" => ends = *open == 0,
                    _ => {}
                }
            }
            if !ends {
                if let Some(last) = out.last_mut() {
                    last.at.end = at.end;
                }
                continue;
            }
            dead = None;
        }
        if is == Is::Directive {
            let text = &src[at.clone()];
            if directive_word(text) == "if" && directive_rest(text).trim_ascii() == b"0" {
                dead = Some(0);
            }
        }
        out.push(Token { is, at });
    }
    out
}

/// The length of the line splice `rest` starts with, if it is one.
fn splice(rest: &[u8]) -> Option<usize> {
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
    i.min(rest.len())
}

/// The length of the string or character `rest` starts with; one never closed
/// ends with its line.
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

/// The length of the directive `rest` starts with, past splices and comments.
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
fn directive_word(text: &[u8]) -> &str {
    let after = text.strip_prefix(b"#").unwrap_or(text).trim_ascii_start();
    let end = after
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(after.len());
    std::str::from_utf8(&after[..end]).unwrap_or("")
}

/// What follows a directive's word, to the end of its first line, a comment
/// left out.
fn directive_rest(text: &[u8]) -> &[u8] {
    let after = text.strip_prefix(b"#").unwrap_or(text).trim_ascii_start();
    let rest = &after[directive_word(text).len()..];
    let end = rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
    let line = &rest[..end];
    let comment = line
        .windows(2)
        .position(|w| w == b"/*" || w == b"//")
        .unwrap_or(line.len());
    &line[..comment]
}

/// The words of `text`, those after a `.` or a `->` (a member's name) left
/// out.
fn words_of(text: &[u8]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut member = false;
    for token in tokens(text) {
        let word = &text[token.at.clone()];
        match token.is {
            Is::Word if !member => {
                out.insert(String::from_utf8_lossy(word).into_owned());
            }
            Is::Directive => {
                let after = word.strip_prefix(b"#").unwrap_or(word);
                out.extend(words_of(after));
            }
            _ => {}
        }
        member = matches!(word, b"." | b"->");
    }
    out
}

// ---------------------------------------------------------------------------
// Macros and headers.

/// One `#define`.
#[derive(Debug, Clone)]
struct Define {
    /// It takes arguments.
    call: bool,
    /// Their names.
    arguments: BTreeSet<String>,
    /// What it stands for, line splices taken out.
    body: Vec<u8>,
}

/// The macros of the file and its headers, every `#define` of each: which one
/// is in force depends on the build.
#[derive(Debug, Default)]
struct Macros {
    defines: BTreeMap<String, Vec<Define>>,
}

impl Macros {
    fn read(&mut self, src: &[u8], tokens: &[Token]) {
        for token in tokens.iter().filter(|t| t.is == Is::Directive) {
            if let Some((name, define)) = define_of(&src[token.at.clone()]) {
                self.defines.entry(name).or_default().push(define);
            }
        }
    }

    /// Every word `word` can come to stand for, itself included.
    fn stands_for(&self, word: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::from([word.to_string()]);
        let mut left = vec![word.to_string()];
        while let Some(next) = left.pop() {
            for define in self.defines.get(&next).into_iter().flatten() {
                for w in words_of(&define.body) {
                    if seen.insert(w.clone()) {
                        left.push(w);
                    }
                }
            }
        }
        seen
    }

    /// `word` stands for `static` and nothing else, in every `#define` of it.
    fn only_static(&self, word: &str) -> bool {
        self.defines.get(word).is_some_and(|all| {
            all.iter()
                .all(|d| !d.call && words_of(&d.body) == BTreeSet::from(["static".to_string()]))
        })
    }

    /// `word` is a macro whose call holds a definition or a declaration of
    /// its own, and not the start of the next one.
    fn whole_call(&self, word: &str) -> bool {
        self.defines.get(word).is_some_and(|all| {
            all.iter()
                .any(|d| d.call && d.body.iter().any(|b| matches!(b, b'{' | b';')))
        })
    }

    fn takes_arguments(&self, word: &str) -> bool {
        self.defines
            .get(word)
            .is_some_and(|all| all.iter().any(|d| d.call))
    }
}

/// The name and meaning of a `#define`.
fn define_of(text: &[u8]) -> Option<(String, Define)> {
    if directive_word(text) != "define" {
        return None;
    }
    let mut whole = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        match splice(&text[i..]) {
            Some(n) => {
                whole.push(b' ');
                i += n;
            }
            None => {
                whole.push(text[i]);
                i += 1;
            }
        }
    }
    let at = whole.windows(6).position(|w| w == b"define")? + 6;
    let rest = whole[at..].trim_ascii_start();
    let end = rest
        .iter()
        .position(|b| !(b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$' || *b >= 0x80))
        .unwrap_or(rest.len());
    let name = String::from_utf8_lossy(&rest[..end]).into_owned();
    let after = &rest[end..];
    let call = after.first() == Some(&b'(');
    let (arguments, body) = if call {
        let close = after.iter().position(|b| *b == b')')?;
        (words_of(&after[..close]), &after[close + 1..])
    } else {
        (BTreeSet::new(), after)
    };
    // Comments go, so that a brace in one is no brace.
    let mut plain = Vec::new();
    for token in tokens(body.trim_ascii()) {
        plain.extend_from_slice(&body.trim_ascii()[token.at]);
        plain.push(b' ');
    }
    let define = Define {
        call,
        arguments,
        body: plain,
    };
    Some((name, define))
}

impl Define {
    /// The names it pastes together: for `ZSTD_fast_##mode##_generic`, what
    /// stands before and what stands after what is not known here.
    fn pasted(&self) -> Vec<(String, String)> {
        let body = String::from_utf8_lossy(&self.body);
        let mut out = Vec::new();
        for chain in body.replace(" # # ", "##").split(' ') {
            let pieces: Vec<&str> = chain.split("##").collect();
            let known = |piece: Option<&&str>| match piece {
                Some(piece) if !self.arguments.contains(*piece) => (*piece).to_string(),
                _ => String::new(),
            };
            let (before, after) = (known(pieces.first()), known(pieces.last()));
            if pieces.len() > 1 && !(before.is_empty() && after.is_empty()) {
                out.push((before, after));
            }
        }
        out
    }
}

/// What the headers hold that a cut can change.
#[derive(Debug, Default)]
struct Outside {
    /// The words of each function defined in a header.
    functions: BTreeMap<String, BTreeSet<String>>,
    /// Variables of a header that are private to each file that includes it
    /// and can change, and functions that hold one: every part would have its
    /// own.
    state: BTreeSet<String>,
}

impl Outside {
    /// A header this reader cannot follow is left out: [`cut`] cannot say
    /// what is in it, and the compiler's names do.
    fn read(headers: &[&[u8]], macros: &Macros) -> Outside {
        let mut out = Outside::default();
        for header in headers {
            let Ok(source) = Source::read(header, tokens(header), macros) else {
                continue;
            };
            for (i, item) in source.items.iter().enumerate() {
                let private = item.is_static || item.inline;
                match item.kind {
                    Kind::Function => {
                        for name in &item.names {
                            let words = source.words(i);
                            out.functions.entry(name.clone()).or_default().extend(words);
                            if private && item.state {
                                out.state.insert(name.clone());
                            }
                        }
                    }
                    Kind::Variable if private && !item.constant => {
                        out.state.extend(item.names.iter().cloned());
                    }
                    _ => {}
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// The items of a file.

/// What an item at the top level of the file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A function with its body.
    Function,
    /// The declaration of a function.
    Prototype,
    /// One or more variables.
    Variable,
    /// A macro call that holds whole definitions.
    MacroCall,
    /// Anything else: a type, an `extern` declaration, a stray `;`. Always
    /// kept.
    Other,
}

/// One item.
#[derive(Debug, Clone)]
struct Item {
    kind: Kind,
    /// Its tokens, directives between them included.
    at: Range<usize>,
    /// What it defines or declares.
    names: Vec<String>,
    /// It is private to the file.
    is_static: bool,
    /// The tokens that say so, when they say nothing else; `None` when a
    /// macro says it together with something else.
    static_at: Option<Vec<usize>>,
    /// It is an inline function.
    inline: bool,
    /// A variable that never changes.
    constant: bool,
    /// A function that holds a `static` variable which can change.
    state: bool,
    /// It holds a type written out (`struct { … } x;`), which later code may
    /// need.
    holds_type: bool,
    /// A variable whose array length its values give (`x[] = { … }`).
    unsized_array: bool,
    /// An array: comparing its name compares an address.
    array: bool,
    /// A variable with a value.
    has_value: bool,
}

/// A file read into items.
struct Source<'a> {
    src: &'a [u8],
    tokens: Vec<Token>,
    /// Where each line starts.
    lines: Vec<usize>,
    items: Vec<Item>,
    /// Per token: outside every bracket and brace of its item.
    flat: Vec<bool>,
    /// Per token: the `{` that opens a function's body.
    opens: Vec<bool>,
    /// Per token: inside a function's body, or part of a variable's value.
    inside: Vec<bool>,
    /// What a macro stands for: a name another macro makes is no matter here.
    a_macro: bool,
}

/// Where the reading stands.
#[derive(Debug, Clone, Default)]
struct Place {
    start: Option<usize>,
    braces: usize,
    parens: usize,
    in_body: bool,
    /// Its parameters were read.
    parameters: bool,
    /// The word before was an attribute's.
    attribute: bool,
    in_attribute: bool,
    /// Past a `=`: a brace is no body.
    value: bool,
    typedef: bool,
}

/// An open `#if` while reading.
struct Group {
    at: usize,
    before: Place,
    /// Where each branch read so far ended.
    ends: Vec<Place>,
    has_else: bool,
    /// This branch holds an `#error`: no build goes through it.
    error: bool,
}

impl<'a> Source<'a> {
    fn read(src: &'a [u8], tokens: Vec<Token>, macros: &Macros) -> Result<Source<'a>, Refusal> {
        Source::read_as(src, tokens, macros, false)
    }

    fn read_as(
        src: &'a [u8],
        tokens: Vec<Token>,
        macros: &Macros,
        a_macro: bool,
    ) -> Result<Source<'a>, Refusal> {
        let mut lines = vec![0];
        lines.extend(
            src.iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .map(|(i, _)| i + 1),
        );
        let n = tokens.len();
        let mut source = Source {
            src,
            tokens,
            lines,
            items: Vec::new(),
            flat: vec![false; n],
            opens: vec![false; n],
            inside: vec![false; n],
            a_macro,
        };
        let spans = source.walk(macros)?;
        for span in spans {
            let item = source.classify(span, macros)?;
            source.items.push(item);
        }
        Ok(source)
    }

    fn text(&self, token: usize) -> &[u8] {
        &self.src[self.tokens[token].at.clone()]
    }

    fn word(&self, token: usize) -> String {
        String::from_utf8_lossy(self.text(token)).into_owned()
    }

    fn is(&self, token: usize, is: Is) -> bool {
        self.tokens[token].is == is
    }

    fn line_of(&self, byte: usize) -> usize {
        self.lines.partition_point(|s| *s <= byte)
    }

    fn line(&self, token: usize) -> usize {
        self.tokens
            .get(token)
            .map_or(1, |t| self.line_of(t.at.start))
    }

    fn refuse(&self, token: usize, why: impl Into<String>) -> Refusal {
        Refusal {
            line: self.line(token),
            why: why.into(),
        }
    }

    /// The tokens of each item, in order. Every branch of an `#if` is read
    /// from where the group began.
    fn walk(&mut self, macros: &Macros) -> Result<Vec<Range<usize>>, Refusal> {
        let mut spans: Vec<Range<usize>> = Vec::new();
        let mut at = Place::default();
        let mut groups: Vec<Group> = Vec::new();
        for i in 0..self.tokens.len() {
            if self.is(i, Is::Directive) {
                self.inside[i] = at.braces > 0 && (at.in_body || at.value);
                match directive_word(self.text(i)) {
                    "if" | "ifdef" | "ifndef" => groups.push(Group {
                        at: i,
                        before: at.clone(),
                        ends: Vec::new(),
                        has_else: false,
                        error: false,
                    }),
                    word @ ("else" | "elif" | "elifdef" | "elifndef") => {
                        let Some(group) = groups.last_mut() else {
                            return Err(self.refuse(i, format!("`#{word}` with no `#if`")));
                        };
                        if !std::mem::take(&mut group.error) {
                            group.ends.push(at.clone());
                        }
                        group.has_else |= word == "else";
                        at = group.before.clone();
                    }
                    "endif" => {
                        let Some(mut group) = groups.pop() else {
                            return Err(self.refuse(i, "`#endif` with no `#if`"));
                        };
                        if !group.error {
                            group.ends.push(at.clone());
                        }
                        at = self.close(group, i, &spans)?;
                    }
                    "error" => {
                        if let Some(group) = groups.last_mut() {
                            group.error = true;
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if self.step(i, &mut at, macros)? {
                let start = at.start.unwrap_or(i);
                if spans.last().is_some_and(|last| last.end > start) {
                    return Err(self.refuse(
                        start,
                        "two definitions share one beginning, each branch of an `#if` with the \
                         rest of its own",
                    ));
                }
                spans.push(start..i + 1);
                at = Place::default();
            }
        }
        if let Some(group) = groups.last() {
            return Err(self.refuse(group.at, "this `#if` is never closed"));
        }
        if let Some(start) = at.start {
            return Err(self.refuse(start, "what starts here never ends: a brace is not closed"));
        }
        Ok(spans)
    }

    /// Where the reading stands after the `#endif` at `end`.
    fn close(&self, group: Group, end: usize, spans: &[Range<usize>]) -> Result<Place, Refusal> {
        // Every branch ends in an `#error`: whatever follows is never built.
        let Some(last) = group.ends.last() else {
            return Ok(group.before);
        };
        let mut place = last.clone();
        if group.has_else
            && group.ends.iter().any(|e| {
                (e.braces, e.parens, e.in_body, e.start.is_some())
                    != (last.braces, last.parens, last.in_body, last.start.is_some())
            })
        {
            return Err(self.refuse(
                group.at,
                format!(
                    "the branches of this `#if` (to line {}) leave different braces open",
                    self.line(end)
                ),
            ));
        }
        // What began inside the group and goes on after it (a function's
        // head once per branch, its one body below) begins with the group.
        if place.start.is_some_and(|s| s > group.at) {
            if spans.last().is_some_and(|last| last.end > group.at) {
                // One body ended in the group and another began. With one
                // branch that is all there is to it (`Source::tied`).
                if !group.has_else {
                    return Ok(place);
                }
                return Err(self.refuse(
                    group.at,
                    "a definition begins inside this `#if`, after others, and ends outside it",
                ));
            }
            place.start = Some(group.at);
        }
        Ok(place)
    }

    /// Read token `i`; whether an item ends with it.
    fn step(&mut self, i: usize, at: &mut Place, macros: &Macros) -> Result<bool, Refusal> {
        let is = self.tokens[i].is;
        let text = self.src[self.tokens[i].at.clone()].to_vec();
        let text = text.as_slice();
        self.flat[i] = at.braces == 0 && at.parens == 0;
        if at.braces > 0 {
            self.inside[i] = at.in_body || at.value;
            match text {
                b"{" if is == Is::Sign => at.braces += 1,
                b"}" if is == Is::Sign => {
                    at.braces -= 1;
                    return Ok(at.braces == 0 && at.in_body);
                }
                _ => {}
            }
            return Ok(false);
        }
        if at.start.is_none() {
            at.start = Some(i);
            // The end of an `extern "C"` block, or a `;` by itself.
            if is == Is::Sign && matches!(text, b"}" | b";") {
                return Ok(true);
            }
            if text == b"{" {
                return Err(self.refuse(
                    i,
                    "a body with no head: an old-style function (`int f(a) int a; {`), whose \
                     parameters a prototype cannot repeat",
                ));
            }
        }
        let attribute = std::mem::take(&mut at.attribute);
        match (is, text) {
            (Is::Sign, b"(") => {
                at.in_attribute |= attribute && at.parens == 0;
                at.parens += 1;
            }
            (Is::Sign, b")") => {
                at.parens = at.parens.saturating_sub(1);
                if at.parens == 0 && !std::mem::take(&mut at.in_attribute) {
                    at.parameters = true;
                    // `GEN_FN(4)`: the macro holds the whole definition, and
                    // what follows is the next item.
                    let start = at.start.unwrap_or(i);
                    let call = self.is(start, Is::Word)
                        && start + 1 < i
                        && self.text(start + 1) == b"("
                        && (start + 2..i).all(|t| !self.flat[t]);
                    if call && macros.whole_call(&self.word(start)) {
                        return Ok(true);
                    }
                }
            }
            (Is::Sign, b";") if at.parens == 0 => return Ok(true),
            (Is::Sign, b"=") if at.parens == 0 => at.value = true,
            (Is::Sign, b"{") if i > 0 && self.is(i - 1, Is::Text) && !at.value => {
                // `extern "C" {`: what it holds is at the top level.
                return Ok(true);
            }
            (Is::Sign, b"{") if at.parens == 0 => {
                at.in_body = at.parameters && !at.value && !at.typedef;
                at.braces = 1;
                self.opens[i] = at.in_body;
            }
            (Is::Word, b"typedef") => at.typedef = true,
            (Is::Word, _) => {
                at.attribute = ATTRIBUTES.iter().any(|a| a.as_bytes() == text);
            }
            _ => {}
        }
        if at.value {
            // A `,` between two variables ends the first one's value.
            at.value = !(text == b"," && at.parens == 0);
            self.inside[i] = at.value;
        }
        Ok(false)
    }

    /// The tokens of `at` that are no directive.
    fn code(&self, at: Range<usize>) -> Vec<usize> {
        at.filter(|t| !self.is(*t, Is::Directive)).collect()
    }

    /// What the item of tokens `at` is.
    fn classify(&self, at: Range<usize>, macros: &Macros) -> Result<Item, Refusal> {
        let mut item = Item {
            kind: Kind::Other,
            at: at.clone(),
            names: Vec::new(),
            is_static: false,
            static_at: Some(Vec::new()),
            inline: false,
            constant: false,
            state: false,
            holds_type: false,
            unsized_array: false,
            array: false,
            has_value: false,
        };
        let code = self.code(at.clone());
        let Some((&first, &last)) = code.first().zip(code.last()) else {
            return Ok(item);
        };
        if code.len() == 1 || self.text(last) == b"{" {
            return Ok(item);
        }
        let starts = |word: &str| self.text(first) == word.as_bytes();
        if starts("typedef") || starts("_Static_assert") || starts("static_assert") {
            return Ok(item);
        }
        if ATTRIBUTES[5..8].iter().any(|a| starts(a)) {
            return Err(self.refuse(first, "assembler at the top level of the file"));
        }
        // `GEN(…)`, with a `;` or without one, and nothing else.
        let end = if self.text(last) == b";" {
            code.len() - 1
        } else {
            code.len()
        };
        let call = self.is(first, Is::Word)
            && code.get(1).is_some_and(|t| self.text(*t) == b"(")
            && code[2..end].iter().all(|t| !self.flat[*t]);
        if call && !self.opens.iter().skip(at.start).take(at.len()).any(|o| *o) {
            return self.macro_call(item, first, macros);
        }

        let opens: Vec<usize> = code.iter().copied().filter(|t| self.opens[*t]).collect();
        if !opens.is_empty() {
            item.kind = Kind::Function;
            let mut from = at.start;
            let mut heads = Vec::new();
            for open in opens {
                let head: Vec<usize> = self
                    .code(from..open)
                    .into_iter()
                    .filter(|t| !self.inside[*t])
                    .collect();
                from = open + 1;
                let name = self.function_name(&head, macros)?;
                item.names.push(self.word(name));
                heads.extend(head.into_iter().filter(|t| *t <= name));
            }
            item.names.sort();
            item.names.dedup();
            self.storage(&mut item, &heads, macros);
            item.state = self.holds_state(at);
            return Ok(item);
        }

        let plain: Vec<usize> = code.iter().copied().filter(|t| !self.inside[*t]).collect();
        self.declaration(&mut item, &plain, macros)?;
        Ok(item)
    }

    /// A macro call that stands alone.
    fn macro_call(&self, mut item: Item, first: usize, macros: &Macros) -> Result<Item, Refusal> {
        let word = self.word(first);
        let Some(defines) = macros.defines.get(&word) else {
            // `f(x);` with no macro known: an old declaration, or a macro of
            // the system's. Nothing says what it holds.
            return Err(self.refuse(
                first,
                format!("`{word}(…)` stands alone and no header given defines it"),
            ));
        };
        if !macros.whole_call(&word) {
            return Ok(item);
        }
        item.kind = Kind::MacroCall;
        item.names = vec![word.clone()];
        for define in defines {
            let body: Vec<u8> = define.body.iter().copied().chain(*b" ;").collect();
            // `a##b` is one name here.
            let body = String::from_utf8_lossy(&body).replace(" # # ", "");
            let read = Source::read_as(body.as_bytes(), tokens(body.as_bytes()), macros, true);
            let held = read.map(|s| s.items).map_err(|e| {
                self.refuse(
                    first,
                    format!("what `{word}` stands for could not be read: {}", e.why),
                )
            })?;
            for held in held {
                let state = held.kind == Kind::Variable && !held.constant || held.state;
                if state && held.is_static || held.state {
                    return Err(self.refuse(
                        first,
                        format!("`{word}(…)` holds a variable that every part would copy"),
                    ));
                }
                item.is_static |= held.is_static;
                item.has_value |=
                    matches!(held.kind, Kind::Function | Kind::Variable) && !held.is_static;
            }
        }
        if item.is_static && item.has_value {
            return Err(self.refuse(
                first,
                format!(
                    "`{word}(…)` defines both private functions and functions other files can \
                     call"
                ),
            ));
        }
        Ok(item)
    }

    /// The name of the function whose head is `head`.
    fn function_name(&self, head: &[usize], macros: &Macros) -> Result<usize, Refusal> {
        let start = head.first().copied().unwrap_or(0);
        let mut name = None;
        for (n, pair) in head.windows(2).enumerate() {
            let (word, next) = (pair[0], pair[1]);
            let text = self.word(word);
            if !(self.flat[word]
                && self.is(word, Is::Word)
                && self.text(next) == b"("
                && !ATTRIBUTES.contains(&text.as_str()))
            {
                continue;
            }
            let typed = n > 0 && (self.is(head[n - 1], Is::Word) || self.text(head[n - 1]) == b"*");
            // `CJSON_PUBLIC(char *) name(void)`: a macro that writes the type.
            let made = |t: usize| macros.takes_arguments(&self.word(t));
            if typed || name.is_none_or(made) {
                name = Some(word);
            }
        }
        let Some(name) = name else {
            return Err(self.refuse(start, "a function whose name could not be told"));
        };
        let word = self.word(name);
        if KEYWORDS.contains(&word.as_str()) {
            return Err(self.refuse(
                start,
                "a function whose name could not be told (it returns a pointer to a function, or \
                 its name is in parentheses)",
            ));
        }
        if macros.takes_arguments(&word) && !self.a_macro {
            return Err(self.refuse(
                start,
                format!("a function whose name the macro `{word}(…)` makes"),
            ));
        }
        Ok(name)
    }

    /// Whether `item` is private or inline, by the words before its name.
    fn storage(&self, item: &mut Item, before: &[usize], macros: &Macros) {
        for &token in before {
            if !self.is(token, Is::Word) {
                continue;
            }
            let word = self.word(token);
            let means = macros.stands_for(&word);
            item.inline |= INLINE.iter().any(|w| means.contains(*w));
            if self.flat[token] && means.contains("static") {
                item.is_static = true;
                if word == "static" || macros.only_static(&word) {
                    if let Some(at) = &mut item.static_at {
                        at.push(token);
                    }
                } else {
                    item.static_at = None;
                }
            }
        }
    }

    /// Whether the function of tokens `at` holds a `static` variable that can
    /// change.
    fn holds_state(&self, at: Range<usize>) -> bool {
        let code = self.code(at);
        code.iter().enumerate().any(|(n, t)| {
            self.inside[*t] && self.text(*t) == b"static" && {
                let upto: Vec<usize> = code[n..]
                    .iter()
                    .copied()
                    .take_while(|t| !matches!(self.text(*t), b"=" | b";" | b"["))
                    .collect();
                !self.never_changes(&upto)
            }
        })
    }

    /// Whether the variable declared by `tokens` (up to its name) is itself
    /// constant: `const` after its last `*`, or anywhere when it has none.
    fn never_changes(&self, tokens: &[usize]) -> bool {
        let star = tokens.iter().rposition(|t| self.text(*t) == b"*");
        tokens[star.map_or(0, |s| s + 1)..]
            .iter()
            .any(|t| self.text(*t) == b"const")
    }

    /// Read `plain`, a declaration without its values, into `item`.
    fn declaration(
        &self,
        item: &mut Item,
        plain: &[usize],
        macros: &Macros,
    ) -> Result<(), Refusal> {
        let first = plain[0];
        let flat: Vec<usize> = plain.iter().copied().filter(|t| self.flat[*t]).collect();
        item.holds_type = plain.iter().any(|t| self.text(*t) == b"{");
        item.has_value = item.at.clone().any(|t| self.inside[t]);
        // `struct S { … };`: the word before the `;`, attributes aside.
        let mut names = Vec::new();
        let mut functions = 0;
        let mut constants = 0;
        let mut specifiers: Vec<usize> = Vec::new();
        for (n, chunk) in plain
            .split(|t| self.flat[*t] && matches!(self.text(*t), b"," | b";"))
            .enumerate()
        {
            if chunk.is_empty() {
                continue;
            }
            let Some((name, function)) = self.declared(chunk, macros) else {
                if n == 0 {
                    // Only a type, or nothing this reader knows: kept.
                    return Ok(());
                }
                return Err(self.refuse(chunk[0], "a declaration that could not be read"));
            };
            let upto: Vec<usize> = chunk.iter().copied().take_while(|t| *t != name).collect();
            if n == 0 {
                specifiers = upto
                    .iter()
                    .copied()
                    .filter(|t| self.flat[*t])
                    .take_while(|t| self.text(*t) != b"*")
                    .collect();
            }
            let whole: Vec<usize> = if n == 0 {
                upto.clone()
            } else {
                specifiers.iter().chain(&upto).copied().collect()
            };
            names.push(self.word(name));
            functions += usize::from(function);
            constants += usize::from(self.never_changes(&whole));
            let after = chunk.iter().position(|t| *t == name).unwrap_or(0) + 1;
            if chunk.get(after).is_some_and(|t| self.text(*t) == b"[") {
                item.array = true;
                item.unsized_array |= chunk.get(after + 1).is_some_and(|t| self.text(*t) == b"]");
            }
        }
        if names.is_empty() {
            return Ok(());
        }
        if functions > 0 && functions < names.len() {
            return Err(self.refuse(first, "one declaration of a function and a variable"));
        }
        if flat.iter().any(|t| self.text(*t) == b"extern") {
            return Ok(());
        }
        item.names = names;
        self.storage(item, &flat, macros);
        if functions > 0 {
            item.kind = Kind::Prototype;
            return Ok(());
        }
        item.kind = Kind::Variable;
        item.constant = constants == item.names.len();
        if constants > 0 && !item.constant {
            return Err(self.refuse(
                first,
                "one declaration of a constant and a variable that can change",
            ));
        }
        Ok(())
    }

    /// The name declared by `chunk`, one declarator (the first with the type
    /// before it), and whether it is a function's.
    fn declared(&self, chunk: &[usize], macros: &Macros) -> Option<(usize, bool)> {
        let mut function = None;
        let mut n = 0;
        while n < chunk.len() {
            let t = chunk[n];
            if self.flat[t] && self.text(t) == b"[" {
                break;
            }
            if self.flat[t] && self.text(t) == b"(" {
                let before = n.checked_sub(1).map(|b| chunk[b]);
                let word = before.filter(|b| self.is(*b, Is::Word));
                let attribute = word.is_some_and(|w| ATTRIBUTES.contains(&self.word(w).as_str()));
                if !attribute && chunk.get(n + 1).is_some_and(|t| self.text(*t) == b"*") {
                    // `(* const name)(…)`, `(*name[3])(…)`.
                    let name = chunk[n + 1..]
                        .iter()
                        .position(|t| matches!(self.text(*t), b")" | b"[" | b"("))
                        .and_then(|end| end.checked_sub(1))
                        .map(|last| n + 1 + last)?;
                    let after = chunk.get(name + 1).is_some_and(|t| self.text(*t) == b"(");
                    return self
                        .is(chunk[name], Is::Word)
                        .then_some((chunk[name], after));
                }
                if let Some(word) = word.filter(|_| !attribute) {
                    let typed = n >= 2
                        && (self.is(chunk[n - 2], Is::Word) || self.text(chunk[n - 2]) == b"*");
                    let made = |t: usize| macros.takes_arguments(&self.word(t));
                    if typed || function.is_none_or(made) {
                        function = Some(word);
                    }
                }
            }
            n += 1;
        }
        if let Some(name) = function {
            let word = self.word(name);
            return (!KEYWORDS.contains(&word.as_str()) && !macros.takes_arguments(&word))
                .then_some((name, true));
        }
        // A variable: the last word before its `[`, words that are macros (an
        // attribute written after it) aside.
        let words: Vec<usize> = chunk[..n]
            .iter()
            .copied()
            .filter(|t| self.flat[*t] && (self.is(*t, Is::Word) || self.text(*t) == b"{"))
            .filter(|t| !macros.defines.contains_key(&self.word(*t)))
            .collect();
        let last = *words.last()?;
        let word = self.word(last);
        let tag = words.len() >= 2
            && matches!(
                self.text(words[words.len() - 2]),
                b"struct" | b"union" | b"enum"
            );
        // `struct S { … }` ends with its brace.
        let named = self.is(last, Is::Word) && !tag && !KEYWORDS.contains(&word.as_str());
        named.then_some((last, false))
    }

    /// The items each name is defined by.
    fn definitions(&self) -> BTreeMap<String, Vec<usize>> {
        let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, item) in self.items.iter().enumerate() {
            if matches!(item.kind, Kind::Function | Kind::Variable) {
                for name in &item.names {
                    out.entry(name.clone()).or_default().push(i);
                }
            }
        }
        out
    }

    /// Every word item `i` holds, its directives' included.
    fn words(&self, i: usize) -> BTreeSet<String> {
        let at = self.items[i].at.clone();
        if at.is_empty() {
            return BTreeSet::new();
        }
        words_of(&self.src[self.tokens[at.start].at.start..self.tokens[at.end - 1].at.end])
    }

    /// Runs of items an `#if` ties together: it opens in one and closes in,
    /// or after, another. A cut between them would leave half a group.
    fn tied(&self) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        let mut open: Vec<(usize, Option<usize>)> = Vec::new();
        let item_at = |token: usize| self.items.iter().position(|i| i.at.contains(&token));
        for i in 0..self.tokens.len() {
            if !self.is(i, Is::Directive) {
                continue;
            }
            match directive_word(self.text(i)) {
                "if" | "ifdef" | "ifndef" => open.push((i, item_at(i))),
                "endif" => {
                    let Some((start, from)) = open.pop() else {
                        continue;
                    };
                    let to = item_at(i);
                    if from == to {
                        continue;
                    }
                    let first = from
                        .unwrap_or_else(|| self.items.partition_point(|item| item.at.end <= start));
                    let last = to.unwrap_or_else(|| {
                        self.items
                            .partition_point(|item| item.at.start < i)
                            .saturating_sub(1)
                    });
                    out.push(first..last + 1);
                }
                _ => {}
            }
        }
        out
    }

    /// Refuse what a cut would change without a word from the compiler.
    fn nothing_unsafe(&self) -> Result<(), Refusal> {
        for i in 0..self.tokens.len() {
            let text = self.text(i);
            if self.is(i, Is::Directive) {
                let word = directive_word(text);
                if word == "line" {
                    return Err(self.refuse(i, "`#line`: the file is made from another"));
                }
                if word == "include"
                    && !directive_rest(text)
                        .trim_ascii()
                        .trim_ascii_end()
                        .windows(3)
                        .any(|w| w == b".h\"" || w == b".h>")
                    && self.items.first().is_some_and(|f| i > f.at.start)
                {
                    return Err(self.refuse(
                        i,
                        "an include in the middle of the file of something that is no header: it \
                         may hold functions",
                    ));
                }
            }
            if words_of(text).contains("__COUNTER__") {
                return Err(self.refuse(i, "`__COUNTER__` would count differently in each part"));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The cut.

/// What a part does with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    /// As it stands.
    Whole,
    /// As it stands, `static` taken off.
    Public,
    /// Without its body or its value, `static` taken off; a variable gets
    /// `extern`.
    Declared,
    /// Left out.
    Gone,
}

/// How one cut turned out.
struct Layout {
    /// The part of each item, from 0.
    part: Vec<usize>,
    count: usize,
    /// The names each part's text needs.
    reach: Vec<BTreeSet<String>>,
    /// The part each changeable variable is defined in.
    owner: BTreeMap<String, usize>,
    /// The repeated items nobody needs: each stays in the part it stands in.
    unneeded: BTreeSet<usize>,
    /// Private names that must be seen by other parts.
    public: BTreeSet<String>,
}

/// Everything a cut is decided on.
struct Planner<'a> {
    source: &'a Source<'a>,
    macros: &'a Macros,
    outside: &'a Outside,
    request: &'a Request<'a>,
    words: Vec<BTreeSet<String>>,
    defs: BTreeMap<String, Vec<usize>>,
    tied: Vec<Range<usize>>,
}

impl Planner<'_> {
    fn cut(&self) -> Result<Cut, Refusal> {
        // An inline function called above its body (through a prototype) must
        // stand in its caller's part, whole: no cut between the two.
        let mut whole = self.tied.clone();
        let layout = loop {
            let layout = self.lay_out(&whole)?;
            match self.split_inline(&layout) {
                Some(range) => whole.push(range),
                None => break layout,
            }
        };
        self.nothing_doubled(&layout)?;
        let renamed = self.renamed(&layout)?;
        let mut parts = Vec::new();
        for k in 0..layout.count {
            parts.push(self.part(&layout, k, &renamed)?);
        }
        Ok(Cut {
            decisions: self.decisions(&layout, &renamed),
            parts,
        })
    }

    fn items(&self) -> &[Item] {
        &self.source.items
    }

    fn bytes(&self, i: usize) -> usize {
        let at = &self.items()[i].at;
        self.source.tokens[at.end - 1].at.end - self.source.tokens[at.start].at.start
    }

    /// Whether item `i` stands whole in every part that needs it: an inline
    /// function, a private function whose `static` cannot be taken off, a
    /// constant that is defined once.
    fn is_repeated(&self, i: usize) -> bool {
        let item = &self.items()[i];
        match item.kind {
            Kind::Function => item.is_static && (item.inline || item.static_at.is_none()),
            Kind::Variable => {
                item.is_static
                    && item.constant
                    && item.names.iter().all(|n| self.defs[n].len() == 1)
            }
            _ => false,
        }
    }

    /// Lay the items out in parts, no cut inside a range of `whole`, and find
    /// what each part needs.
    fn lay_out(&self, whole: &[Range<usize>]) -> Result<Layout, Refusal> {
        let items = self.items();
        let mut part = vec![0; items.len()];
        let mut current = 0;
        let mut held = 0;
        // What stands between two functions (a table, a prototype) goes with
        // the second.
        let mut after_function = 0;
        let mut i = 0;
        while i < items.len() {
            // The items from `i` that must stay together.
            let mut end = i + 1;
            while let Some(more) = whole
                .iter()
                .filter(|r| r.start < end && r.end > end)
                .map(|r| r.end)
                .max()
            {
                end = more;
            }
            let size: usize = (i..end)
                .filter(|n| items[*n].kind == Kind::Function)
                .map(|n| self.bytes(n))
                .sum();
            if size > 0 && held > 0 && held + size > self.request.max_bytes {
                current += 1;
                held = 0;
                part[after_function..i].fill(current);
            }
            held += size;
            part[i..end].fill(current);
            if size > 0 {
                after_function = end;
            }
            i = end;
        }
        let count = current + 1;
        let mut layout = Layout {
            part,
            count,
            reach: vec![BTreeSet::new(); count],
            owner: BTreeMap::new(),
            unneeded: BTreeSet::new(),
            public: BTreeSet::new(),
        };
        // What a part needs depends on where the variables are defined, and
        // that on which parts need them.
        for _ in 0..20 {
            let reach: Vec<_> = (0..count).map(|k| self.reach(&layout, k)).collect();
            let settled = reach == layout.reach;
            layout.reach = reach;
            layout.owner = self.owners(&layout);
            if settled {
                let unneeded: BTreeSet<usize> = (0..items.len())
                    .filter(|i| self.is_repeated(*i))
                    .filter(|i| !(0..count).any(|k| self.holds(&layout, k, *i)))
                    .collect();
                if !unneeded.is_empty() {
                    layout.unneeded.extend(unneeded);
                    continue;
                }
                layout.public = self.public(&layout);
                return Ok(layout);
            }
        }
        Err(self
            .source
            .refuse(0, "which part needs which variable did not settle"))
    }

    /// Whether any part needs `name`.
    fn needed(&self, layout: &Layout, name: &str) -> bool {
        layout.reach.iter().any(|r| r.contains(name))
    }

    /// Whether part `k` holds the repeated item `i`.
    fn holds(&self, layout: &Layout, k: usize, i: usize) -> bool {
        let names = &self.items()[i].names;
        names.iter().any(|n| layout.reach[k].contains(n))
    }

    /// Every name part `k` needs: the words of what it holds, and of what
    /// those stand for.
    fn reach(&self, layout: &Layout, k: usize) -> BTreeSet<String> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut left: Vec<&String> = Vec::new();
        let items = self.items();
        for (i, item) in items
            .iter()
            .enumerate()
            .filter(|(i, _)| layout.part[*i] <= k)
        {
            let own = layout.part[i] == k;
            let root = match item.kind {
                Kind::Function if self.is_repeated(i) => own && layout.unneeded.contains(&i),
                Kind::Function => own,
                Kind::Variable if self.is_repeated(i) => {
                    item.holds_type || own && layout.unneeded.contains(&i)
                }
                Kind::Variable => {
                    item.holds_type || item.names.iter().any(|n| layout.owner.get(n) == Some(&k))
                }
                Kind::Prototype => false,
                Kind::MacroCall => item.is_static || own,
                Kind::Other => true,
            };
            if root {
                left.extend(&self.words[i]);
            }
        }
        let macro_words = |name: &str| -> BTreeSet<String> {
            let mut words = BTreeSet::new();
            for define in self.macros.defines.get(name).into_iter().flatten() {
                words.extend(words_of(&define.body));
                for (before, after) in define.pasted() {
                    let fits = |n: &&String| {
                        n.len() >= before.len() + after.len()
                            && n.starts_with(&before)
                            && n.ends_with(&after)
                    };
                    words.extend(self.defs.keys().filter(fits).cloned());
                }
            }
            words
        };
        let mut left: Vec<String> = left.into_iter().cloned().collect();
        while let Some(name) = left.pop() {
            if seen.contains(&name) {
                continue;
            }
            left.extend(macro_words(&name));
            left.extend(
                self.outside
                    .functions
                    .get(&name)
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            for &i in self.defs.get(&name).into_iter().flatten() {
                if self.is_repeated(i) && layout.part[i] <= k {
                    left.extend(self.words[i].iter().cloned());
                }
            }
            seen.insert(name);
        }
        seen
    }

    /// The part each changeable variable is defined in: the only one that
    /// needs it, or the one it stands in.
    fn owners(&self, layout: &Layout) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for (name, defs) in &self.defs {
            let Some(&with_value) = defs
                .iter()
                .find(|i| self.items()[**i].has_value)
                .or(defs.first())
            else {
                continue;
            };
            let item = &self.items()[with_value];
            if item.kind != Kind::Variable || self.is_repeated(with_value) {
                continue;
            }
            let home = layout.part[with_value];
            // All names of one declaration go together.
            let users: Vec<usize> = (0..layout.count)
                .filter(|k| item.names.iter().any(|n| layout.reach[*k].contains(n)))
                .collect();
            let owner = match users.as_slice() {
                [only] if item.is_static && *only >= home => *only,
                _ => home,
            };
            out.insert(name.clone(), owner);
        }
        out
    }

    /// The private names other parts need: they lose `static`.
    fn public(&self, layout: &Layout) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (name, defs) in &self.defs {
            if defs.iter().any(|i| self.is_repeated(*i)) {
                continue;
            }
            let homes: BTreeSet<usize> = match layout.owner.get(name) {
                Some(owner) => BTreeSet::from([*owner]),
                None => defs.iter().map(|i| layout.part[*i]).collect(),
            };
            let private = self
                .items()
                .iter()
                .any(|i| i.is_static && i.kind != Kind::MacroCall && i.names.contains(name));
            let elsewhere =
                (0..layout.count).any(|k| layout.reach[k].contains(name) && !homes.contains(&k));
            if private && (elsewhere || homes.len() > 1) {
                out.insert(name.clone());
            }
        }
        // One declaration, one storage class.
        for item in self.items() {
            if item.kind == Kind::Variable && item.names.iter().any(|n| out.contains(n)) {
                out.extend(item.names.iter().cloned());
            }
        }
        out
    }

    /// A repeated function needed by a part that ends before its body: the
    /// items from the one that needs it to the body.
    fn split_inline(&self, layout: &Layout) -> Option<Range<usize>> {
        for (i, item) in self.items().iter().enumerate() {
            if item.kind != Kind::Function || !self.is_repeated(i) {
                continue;
            }
            for name in &item.names {
                let home = self.defs[name]
                    .iter()
                    .map(|d| layout.part[*d])
                    .min()
                    .unwrap_or(0);
                if let Some(k) = (0..home).find(|k| layout.reach[*k].contains(name)) {
                    let first = (0..i)
                        .find(|n| layout.part[*n] == k && self.words[*n].contains(name))
                        .unwrap_or_else(|| layout.part.partition_point(|p| *p < k));
                    return Some(first..i + 1);
                }
            }
        }
        None
    }

    /// Refuse a cut that would make two of something that must be one, or
    /// that this text cannot be cut into.
    fn nothing_doubled(&self, layout: &Layout) -> Result<(), Refusal> {
        let source = self.source;
        for (i, item) in self.items().iter().enumerate() {
            let at = item.at.start;
            let shown = item.names.join("`, `");
            if self.is_repeated(i) {
                let parts = (0..layout.count)
                    .filter(|k| self.holds(layout, *k, i))
                    .count();
                if parts > 1 && self.compared(item) {
                    return Err(source.refuse(
                        at,
                        format!("the address of `{shown}` is compared, and every part would have its own"),
                    ));
                }
                continue;
            }
            let public = item.names.iter().any(|n| layout.public.contains(n));
            if public && item.is_static && item.static_at.is_none() {
                return Err(source.refuse(
                    at,
                    format!("`{shown}` is private through a macro that says more than `static`"),
                ));
            }
            let function = matches!(item.kind, Kind::Function | Kind::Prototype);
            if function && item.inline && !item.is_static {
                return Err(source.refuse(
                    at,
                    format!("`{shown}` is `inline` and not `static`: which file holds it is not said here"),
                ));
            }
            if function && item.inline && public {
                return Err(source.refuse(
                    at,
                    format!("`{shown}` is inline, and several parts need the one copy of it"),
                ));
            }
            if item.kind == Kind::Function {
                self.can_be_declared(layout, i)?;
            }
            if item.kind == Kind::Variable
                && item.unsized_array
                && item.names.iter().any(|n| self.sized(n))
                && (0..layout.count).any(|k| self.act(layout, k, i) == Act::Declared)
            {
                return Err(source.refuse(
                    at,
                    format!("the size of `{shown}` is asked for, and only its values give it"),
                ));
            }
            if item.kind == Kind::Prototype && item.is_static {
                if let Some(name) = item.names.iter().find(|n| !self.defs.contains_key(*n)) {
                    if layout.count > 1 && self.needed(layout, name) {
                        return Err(source.refuse(
                            at,
                            format!(
                                "`{name}` is declared `static` and its body is not in this file"
                            ),
                        ));
                    }
                }
                let publics = item
                    .names
                    .iter()
                    .filter(|n| layout.public.contains(*n))
                    .count();
                if publics > 0 && publics < item.names.len() {
                    return Err(source.refuse(
                        at,
                        "one declaration of several functions, not all of which stay private",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether the body of function `i` can be left out of the parts after
    /// it.
    fn can_be_declared(&self, layout: &Layout, i: usize) -> Result<(), Refusal> {
        let source = self.source;
        let item = &self.items()[i];
        if layout.part[i] + 1 == layout.count {
            return Ok(());
        }
        for t in item.at.clone() {
            if source.inside[t]
                && source.is(t, Is::Directive)
                && directive_word(source.text(t)) == "include"
            {
                return Err(source.refuse(
                    t,
                    format!(
                        "an include inside the body of `{}`: what it defines would be lost to the \
                         parts after it",
                        item.names.join("`, `")
                    ),
                ));
            }
            if !source.inside[t] && !source.opens[t] && source.text(t) == b"{" {
                return Err(source.refuse(t, "a type written out in a function's head"));
            }
        }
        Ok(())
    }

    /// Whether the address of a repeated `item` is compared somewhere.
    fn compared(&self, item: &Item) -> bool {
        let source = self.source;
        if item.kind == Kind::Variable && !item.array {
            return false;
        }
        let equal = |t: Option<usize>| {
            t.is_some_and(|t| t < source.tokens.len() && matches!(source.text(t), b"==" | b"!="))
        };
        (0..source.tokens.len()).any(|t| {
            source.is(t, Is::Word) && item.names.iter().any(|n| n.as_bytes() == source.text(t)) && {
                let next = source.tokens.get(t + 1).map(|_| source.text(t + 1));
                let used = matches!(next, Some(b"(" | b"["));
                !used && (equal(t.checked_sub(1)) || equal(Some(t + 1)))
            }
        })
    }

    /// Whether `sizeof` is asked of `name`, in the code or in a macro.
    fn sized(&self, name: &str) -> bool {
        let asks = |src: &[u8], tokens: &[Token]| {
            let text = |t: usize| &src[tokens[t].at.clone()];
            (1..tokens.len()).any(|t| {
                text(t) == name.as_bytes()
                    && (text(t - 1) == b"sizeof"
                        || t > 1 && text(t - 1) == b"(" && text(t - 2) == b"sizeof")
            })
        };
        asks(self.source.src, &self.source.tokens)
            || self
                .macros
                .defines
                .values()
                .flatten()
                .any(|d| asks(&d.body, &tokens(&d.body)))
    }

    /// The new names of private functions and variables whose own name is
    /// taken in the program.
    fn renamed(&self, layout: &Layout) -> Result<BTreeMap<String, String>, Refusal> {
        let file = self.request.file;
        let stem: String = file
            .rsplit('/')
            .next()
            .unwrap_or(file)
            .trim_end_matches(".c")
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let mut out = BTreeMap::new();
        for name in layout.public.intersection(self.request.taken) {
            let at = self.defs[name][0];
            let token = self.items()[at].at.start;
            let new = format!("{stem}__{name}");
            if self.request.taken.contains(&new) || self.defs.contains_key(&new) {
                return Err(self
                    .source
                    .refuse(token, format!("`{name}` is taken, and so is `{new}`")));
            }
            if self.macros.defines.contains_key(name) {
                return Err(self
                    .source
                    .refuse(token, format!("`{name}` is taken, and is a macro too")));
            }
            // A body that prints its own function's name would print the new
            // one.
            let says_name = self.defs[name].iter().any(|i| {
                let mut words = BTreeSet::new();
                for word in &self.words[*i] {
                    words.extend(self.macros.stands_for(word));
                }
                ["__func__", "__FUNCTION__", "__PRETTY_FUNCTION__", "assert"]
                    .iter()
                    .any(|w| words.contains(*w))
            });
            if says_name && self.items()[at].kind == Kind::Function {
                return Err(self.source.refuse(
                    token,
                    format!("`{name}` is taken, and its body prints its own name"),
                ));
            }
            out.insert(name.clone(), new);
        }
        Ok(out)
    }

    /// What part `k` does with item `i`.
    fn act(&self, layout: &Layout, k: usize, i: usize) -> Act {
        let item = &self.items()[i];
        let own = layout.part[i] == k;
        let needs = item.names.iter().any(|n| layout.reach[k].contains(n));
        let public = item.names.iter().any(|n| layout.public.contains(n));
        let whole = if public { Act::Public } else { Act::Whole };
        match item.kind {
            Kind::Other => Act::Whole,
            Kind::Function | Kind::Variable if self.is_repeated(i) => {
                if self.holds(layout, k, i) || (item.holds_type && item.kind == Kind::Variable) {
                    Act::Whole
                } else {
                    Act::Gone
                }
            }
            Kind::Function if own => whole,
            Kind::Function if needs => Act::Declared,
            Kind::Function => Act::Gone,
            Kind::Variable if item.names.iter().any(|n| layout.owner.get(n) == Some(&k)) => whole,
            Kind::Variable if needs || item.holds_type => Act::Declared,
            Kind::Variable => Act::Gone,
            Kind::Prototype if !item.is_static => Act::Whole,
            Kind::Prototype => {
                // A prototype is needed where the function is named, and
                // where it stands (a caller above it).
                let here = item.names.iter().any(|n| {
                    self.defs.get(n).is_none_or(|defs| {
                        defs.iter().any(|d| {
                            layout.part[*d] == k
                                && (!self.is_repeated(*d) || self.holds(layout, k, *d))
                        })
                    })
                });
                if needs || here {
                    whole
                } else {
                    Act::Gone
                }
            }
            Kind::MacroCall if item.is_static || own => Act::Whole,
            Kind::MacroCall => Act::Gone,
        }
    }

    /// Write part `k`.
    fn part(
        &self,
        layout: &Layout,
        k: usize,
        renamed: &BTreeMap<String, String>,
    ) -> Result<Part, Refusal> {
        let source = self.source;
        let items = self.items();
        let count = layout.part.partition_point(|p| *p <= k);
        let acts: Vec<Act> = (0..count).map(|i| self.act(layout, k, i)).collect();
        for tied in &self.tied {
            let tied = tied.start.min(count)..tied.end.min(count);
            let bodies: BTreeSet<bool> = tied
                .clone()
                .filter(|i| items[*i].kind == Kind::Function)
                .map(|i| matches!(acts[i], Act::Whole | Act::Public))
                .collect();
            if bodies.len() > 1 {
                return Err(source.refuse(
                    items[tied.start].at.start,
                    "an `#if` that opens in one function and closes in another ties one that is \
                     repeated to one that is not",
                ));
            }
        }

        let end = if k + 1 == layout.count {
            source.tokens.len()
        } else {
            items[count - 1].at.end
        };
        let mut pieces: Vec<Piece> = Vec::with_capacity(end);
        let mut next = 0;
        let mut t = 0;
        while t < end {
            if next < count && items[next].at.start == t {
                self.item_pieces(next, acts[next], &mut pieces);
                t = items[next].at.end;
                next += 1;
            } else {
                pieces.push(Piece {
                    token: t,
                    put: Put::Text,
                    first: true,
                    comments: true,
                });
                t += 1;
            }
        }
        let pieces = source.without_empty_groups(pieces);
        let still_open = pieces
            .iter()
            .fold(0usize, |open, p| match source.condition(p.token) {
                Some(Condition::If) => open + 1,
                Some(Condition::End) => open.saturating_sub(1),
                _ => open,
            });

        let mut out = Vec::new();
        for (from, to) in renamed {
            let here = layout.reach[k].contains(from)
                || self.defs[from].iter().any(|d| layout.part[*d] == k);
            if here {
                out.extend_from_slice(format!("#define {from} {to}\n").as_bytes());
            }
        }
        let quoted = self.request.file.replace('\\', "\\\\").replace('"', "\\\"");
        out.extend_from_slice(format!("#line 1 \"{quoted}\"\n").as_bytes());
        source.write(&pieces, &mut out);
        for _ in 0..still_open {
            out.extend_from_slice(b"\n#endif");
        }
        out.push(b'\n');

        let mut part = Part {
            text: out,
            functions: Vec::new(),
            own_bytes: 0,
            repeated: Vec::new(),
            repeated_bytes: 0,
        };
        for i in 0..count {
            let item = &items[i];
            let whole = matches!(acts[i], Act::Whole | Act::Public);
            if item.kind == Kind::Function && layout.part[i] == k && whole {
                part.functions.extend(item.names.iter().cloned());
                part.own_bytes += self.bytes(i);
            } else if whole && self.is_repeated(i) {
                part.repeated.extend(item.names.iter().cloned());
                part.repeated_bytes += self.bytes(i);
            }
        }
        Ok(part)
    }

    /// What of item `i` is written.
    fn item_pieces(&self, i: usize, act: Act, out: &mut Vec<Piece>) {
        let source = self.source;
        let item = &self.items()[i];
        let variable = item.kind == Kind::Variable;
        let mut first = true;
        for t in item.at.clone() {
            let private = item.static_at.as_ref().is_some_and(|at| at.contains(&t));
            let put = if source.is(t, Is::Directive) {
                match act {
                    Act::Whole | Act::Public => Put::Text,
                    Act::Declared | Act::Gone => match directive_word(source.text(t)) {
                        // What a body or a value holds of the preprocessor
                        // goes on after it.
                        "define" | "undef" | "pragma" | "include" => Put::Text,
                        _ if source.condition(t).is_some() => Put::Text,
                        _ => continue,
                    },
                }
            } else {
                match act {
                    Act::Whole => Put::Text,
                    Act::Public if private => Put::Blank,
                    Act::Public => Put::Text,
                    Act::Gone => continue,
                    Act::Declared if source.opens[t] => Put::End,
                    Act::Declared if source.inside[t] => continue,
                    Act::Declared if private && first && variable => Put::Extern(false),
                    Act::Declared if private => Put::Blank,
                    Act::Declared if first && variable => Put::Extern(true),
                    Act::Declared => Put::Text,
                }
            };
            out.push(Piece {
                token: t,
                put,
                first,
                comments: matches!(act, Act::Whole | Act::Public),
            });
            if !source.is(t, Is::Directive) || !variable {
                first = false;
            }
        }
    }

    /// Every decision, in the order of the file.
    fn decisions(&self, layout: &Layout, renamed: &BTreeMap<String, String>) -> Vec<Decision> {
        let mut out = Vec::new();
        let all = |pick: &dyn Fn(usize) -> bool| -> Vec<usize> {
            (0..layout.count)
                .filter(|k| pick(*k))
                .map(|k| k + 1)
                .collect()
        };
        for tied in &self.tied {
            let items = &self.items()[tied.clone()];
            let functions = items.iter().filter(|i| i.kind == Kind::Function).count();
            if functions > 1 {
                out.push(Decision {
                    name: items[0].names.join(", "),
                    line: self.source.line(items[0].at.start),
                    what: Decided::Tied(functions - 1),
                });
            }
        }
        for (i, item) in self.items().iter().enumerate() {
            let line = self.source.line(item.at.start);
            let mut say = |name: &str, what: Decided| {
                out.push(Decision {
                    name: name.to_string(),
                    line,
                    what,
                });
            };
            let shown = item.names.join(", ");
            if item.kind == Kind::Function && self.bytes(i) > self.request.max_bytes {
                say(&shown, Decided::Larger(self.bytes(i)));
            }
            match item.kind {
                Kind::MacroCall if item.is_static => {
                    say(
                        &shown,
                        Decided::MacroRepeated(all(&|k| layout.part[i] <= k)),
                    );
                }
                Kind::MacroCall => say(&shown, Decided::MacroOnce(layout.part[i] + 1)),
                Kind::Function | Kind::Variable if self.is_repeated(i) => {
                    let parts = all(&|k| layout.part[i] <= k && self.holds(layout, k, i));
                    if parts.len() > 1 {
                        if item.state {
                            say(&shown, Decided::Copied(parts.clone()));
                        }
                        say(&shown, Decided::Repeated(parts));
                    }
                }
                Kind::Function | Kind::Variable => {
                    for name in item.names.iter().filter(|n| layout.public.contains(*n)) {
                        let owner = layout.owner.get(name).copied();
                        let home = owner.unwrap_or(layout.part[i]);
                        let others = all(&|k| k != home && layout.reach[k].contains(name));
                        say(
                            name,
                            match owner {
                                Some(owner) => Decided::Shared(owner + 1, others),
                                None => Decided::LostStatic(others),
                            },
                        );
                        if let Some(new) = renamed.get(name) {
                            say(name, Decided::Renamed(new.clone()));
                        }
                    }
                }
                Kind::Prototype | Kind::Other => {}
            }
        }
        for name in &self.outside.state {
            let parts = all(&|k| layout.reach[k].contains(name));
            if parts.len() > 1 && !self.defs.contains_key(name) {
                out.push(Decision {
                    name: name.clone(),
                    line: 1,
                    what: Decided::Copied(parts),
                });
            }
        }
        out.sort_by_key(|d| d.line);
        out
    }
}

// ---------------------------------------------------------------------------
// Writing.

/// A directive of an `#if` group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Condition {
    If,
    Else,
    End,
}

/// What is written for a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Put {
    /// Itself.
    Text,
    /// Nothing: a `static` taken off.
    Blank,
    /// A `;` in the place of a body or a value.
    End,
    /// `extern`, before the token itself or in its place.
    Extern(bool),
}

/// One token to write.
#[derive(Debug, Clone, Copy)]
struct Piece {
    token: usize,
    put: Put,
    /// The first of its item, or a directive at the top level.
    first: bool,
    /// The comments before it come along.
    comments: bool,
}

impl Source<'_> {
    fn condition(&self, token: usize) -> Option<Condition> {
        if !self.is(token, Is::Directive) {
            return None;
        }
        match directive_word(self.text(token)) {
            "if" | "ifdef" | "ifndef" => Some(Condition::If),
            "else" | "elif" | "elifdef" | "elifndef" => Some(Condition::Else),
            "endif" => Some(Condition::End),
            _ => None,
        }
    }

    /// `pieces` without the `#if` groups that hold nothing.
    fn without_empty_groups(&self, pieces: Vec<Piece>) -> Vec<Piece> {
        let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
        // For each open group, where it starts in `out`, and whether anything
        // but its own directives came since.
        let mut open: Vec<(usize, bool)> = Vec::new();
        for piece in pieces {
            match self.condition(piece.token) {
                Some(Condition::If) => {
                    open.push((out.len(), false));
                    out.push(piece);
                }
                Some(Condition::Else) => out.push(piece),
                Some(Condition::End) => {
                    let Some((start, full)) = open.pop() else {
                        out.push(piece);
                        continue;
                    };
                    if full {
                        out.push(piece);
                        if let Some(outer) = open.last_mut() {
                            outer.1 = true;
                        }
                    } else {
                        out.truncate(start);
                    }
                }
                None => {
                    if let Some(group) = open.last_mut() {
                        group.1 = true;
                    }
                    out.push(piece);
                }
            }
        }
        out
    }

    /// Write `pieces` after what `out` holds, whose next line the compiler
    /// takes for line 1.
    fn write(&self, pieces: &[Piece], out: &mut Vec<u8>) {
        let mut line = 1;
        let mut before: Option<usize> = None;
        let put = |out: &mut Vec<u8>, line: &mut usize, text: &[u8]| {
            *line += text.iter().filter(|b| **b == b'\n').count();
            out.extend_from_slice(text);
        };
        for piece in pieces {
            let token = &self.tokens[piece.token];
            let gap_start = piece
                .token
                .checked_sub(1)
                .map_or(0, |b| self.tokens[b].at.end);
            let gap = &self.src[gap_start..token.at.start];
            let follows = before.map_or(piece.token == 0, |b| b + 1 == piece.token);
            let directive = self.is(piece.token, Is::Directive);
            if follows && (piece.comments || !piece.first) {
                put(out, &mut line, gap);
            } else if piece.first || directive {
                // What stood before it was left out: say which line this is.
                let blank = gap.len() - gap.trim_ascii_start().len();
                let mut from = if piece.comments {
                    gap_start + blank
                } else {
                    token.at.start
                };
                let line_start = self.lines[self.line_of(from) - 1];
                if self.src[line_start..from].trim_ascii().is_empty() {
                    from = line_start;
                }
                let want = self.line_of(from);
                if want > line && want - line <= 3 {
                    let blank_lines = want - line;
                    put(out, &mut line, &b"\n\n\n"[..blank_lines]);
                } else if want != line {
                    if out.last() != Some(&b'\n') {
                        out.push(b'\n');
                    }
                    out.extend_from_slice(format!("#line {want}\n").as_bytes());
                    line = want;
                }
                put(out, &mut line, &self.src[from..token.at.start]);
            } else if before.is_some_and(|b| self.is(b, Is::Directive)) {
                put(out, &mut line, b"\n");
            } else {
                out.push(b' ');
            }
            let text = &self.src[token.at.clone()];
            match piece.put {
                Put::Text => put(out, &mut line, text),
                Put::Blank => {}
                Put::End => out.push(b';'),
                Put::Extern(keep) => {
                    out.extend_from_slice(b"extern");
                    if keep {
                        out.push(b' ');
                        put(out, &mut line, text);
                    }
                }
            }
            before = Some(piece.token);
        }
    }
}
