//! Shorter headers for a question too large to read (the zstd run of
//! 2026-12-19: 8 of its 20 pieces got questions of 626 to 859 KB, most of
//! it headers the piece's build does not compile, and comments).
//!
//! A request whose `[C SOURCE]` files hold at most [`SLIM_ABOVE_BYTES`]
//! bytes is shown exactly as it always was. Above it, the files that are
//! not the piece's own (its headers) are shortened, each level only when the
//! one before was not enough:
//!
//! 1. **What this build compiles.** The compiler's directive pass over each
//!    of the piece's own C files (`cc -E -fdirectives-only -C`, with the
//!    file's own flags, in the sandbox: the caller runs it, see
//!    [`DirectivePass`]) prints every file as the build reads it, with line
//!    markers naming the file. A branch of an `#if` from which nothing was
//!    printed is not compiled: its lines become one marker line,
//!    [`not_compiled_marker`]. A header the build never reads at all
//!    becomes one marker. With several C files, a branch is kept when any
//!    of them compiles it. When the compiler refuses the pass, this step is
//!    skipped. Enough when the files are then at most the threshold.
//! 2. **Comments on what the piece names.** Comments in headers are left
//!    out, except those that belong to a top-level item named in the
//!    piece's own files ([`kept_named`]: a declaration, a definition, a
//!    type, a `#define`), or reached from one ([`reach`]: a type named in
//!    the fields of a kept struct or union, or as the target of a kept
//!    typedef, and so on), and those of the piece's own functions.
//! 3. **Comments on the piece's own functions only** ([`kept_comments`]):
//!    used only when the question with level 2 would still be refused as
//!    too large to read (the trajectory's choice, `Job::run`).
//!
//! The piece's own files are never touched, nor is a header holding a table
//! the harness carries (its values are elided by line and column). The
//! result is a pure function of the files and the compiler's output, so
//! every turn of an attempt, and every later run, shows the same section.

use crate::trajectory::{printable, SourceFile};
use harness_core::error::Error;
use harness_core::plan::Unit;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Above this many bytes of the files' own text, a request's `[C SOURCE]`
/// headers are shortened (module docs). At or below it, the section is
/// exactly what it always was.
pub const SLIM_ABOVE_BYTES: usize = 200_000;

/// The most tokens a question may be estimated at when the provider's
/// profile declares no context window (the `external` hand-off, the
/// built-in `anthropic`): about what a 200,000-token window holds once the
/// reply and the answering side's own instructions are left room. The
/// estimate is the context check's own: three bytes of the question a
/// token ([`crate::providers`]).
pub const DEFAULT_MAX_QUESTION_TOKENS: u64 = 180_000;

/// The opening words of the refusal of a question too large to read
/// ([`too_large_refusal`]); [`is_too_large`] knows it by them.
const TOO_LARGE: &str = "is too large to ask a model about";

/// The compiler's directive pass over each of the piece's own C files
/// (`cc -E -fdirectives-only -C` with the file's own flags and folders, in
/// the sandbox): `Ok(None)` when the compiler refuses it. Asked only for a
/// request over [`SLIM_ABOVE_BYTES`], and to say which confirmed hazards lie
/// in lines this build leaves out ([`not_compiled_lines`]).
#[derive(Clone, Copy)]
pub struct DirectivePass<'a>(pub &'a dyn Fn() -> Result<Option<Vec<Vec<u8>>>, Error>);

impl std::fmt::Debug for DirectivePass<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DirectivePass")
    }
}

/// How `[C SOURCE]` shows the request's files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceView {
    /// Per source, in order: the text shown in place of the file when it
    /// was shortened; `None` shows the file as it is.
    pub(crate) shortened: Vec<Option<String>>,
    /// The line that opens the section when anything was shortened.
    pub(crate) note: Option<String>,
    /// Per source, in order: its path and the bytes shown of it.
    pub(crate) sizes: Vec<(String, usize)>,
}

impl SourceView {
    /// Every file as it is (a request that needs no shortening).
    pub(crate) fn whole(sources: &[SourceFile]) -> SourceView {
        SourceView {
            shortened: vec![None; sources.len()],
            note: None,
            sizes: sources
                .iter()
                .map(|s| (s.path.clone(), s.bytes.len()))
                .collect(),
        }
    }
}

/// How a request's `[C SOURCE]` may show its files: `main`, and, when it
/// leaves out fewer comments than the strictest level, `strict` (level 3:
/// only the piece's own functions' comments), for a question `main` would
/// leave too large to read.
#[derive(Debug, Clone)]
pub(crate) struct Views {
    /// The view asked with.
    pub(crate) main: SourceView,
    /// The fall-back of a question still too large with `main`.
    pub(crate) strict: Option<SourceView>,
}

/// The marker line that stands for `n` lines this build does not compile.
pub(crate) fn not_compiled_marker(n: usize) -> String {
    if n == 1 {
        "/* (1 line this build does not compile) */".to_string()
    } else {
        format!("/* ({n} lines this build does not compile) */")
    }
}

/// Which header comments a view keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comments {
    /// All of them (level 1).
    All,
    /// Those of what the piece's own files name (level 2).
    Named,
    /// Those of the piece's own functions (level 3).
    Own,
}

/// The section's opening line, by what was done: one sentence on how the
/// headers were shortened, one on line numbers. `None` when nothing was.
fn note(compiled: bool, comments: Comments) -> Option<String> {
    let mut done = Vec::new();
    if compiled {
        done.push("each stretch this build does not compile is replaced by a marker line");
    }
    match comments {
        Comments::All => {}
        Comments::Named => done.push(
            "comments are kept only where they document something this piece's own files name",
        ),
        Comments::Own => {
            done.push("comments are kept only where they document this piece's own functions")
        }
    }
    if done.is_empty() {
        return None;
    }
    Some(format!(
        "The headers are shortened (this piece's own files are shown whole): {}. Line numbers in \
         compiler messages are those of the real files, not of this shortened text.",
        done.join("; ")
    ))
}

/// How `[C SOURCE]` shows `sources` (the piece's include closure, `root`
/// canonical): whole at or below [`SLIM_ABOVE_BYTES`]; above it, the
/// headers shortened (module docs). `pass` runs only above the threshold;
/// an interrupt during it ends the run, any other failure skips step one.
pub(crate) fn view(
    root: &Path,
    unit: &Unit,
    sources: &[SourceFile],
    pass: Option<DirectivePass<'_>>,
) -> Result<Views, Error> {
    let whole = || Views {
        main: SourceView::whole(sources),
        strict: None,
    };
    let total: usize = sources.iter().map(|s| s.bytes.len()).sum();
    if total <= SLIM_ABOVE_BYTES {
        return Ok(whole());
    }
    let tables = crate::trajectory::carried_tables_of(sources);
    let headers: Vec<usize> = (0..sources.len())
        .filter(|&i| {
            let path = &sources[i].path;
            !unit.files.contains(path) && !tables.iter().any(|t| &t.file == path)
        })
        .collect();
    if headers.is_empty() {
        return Ok(whole());
    }
    let texts: BTreeMap<usize, String> = headers
        .iter()
        .map(|&i| (i, String::from_utf8_lossy(&sources[i].bytes).into_owned()))
        .collect();
    let lexed: BTreeMap<usize, Lexed> = texts.iter().map(|(&i, t)| (i, lex(t))).collect();

    // Level 1: what this build compiles.
    let printed = match pass {
        Some(DirectivePass(pass)) => match pass() {
            Ok(Some(outputs)) => as_built(root, unit, &outputs),
            Ok(None) => None,
            Err(Error::Interrupted) => return Err(Error::Interrupted),
            Err(_) => None,
        },
        None => None,
    };
    let mut hidden: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    if let Some(printed) = &printed {
        for &i in &headers {
            // A file whose place cannot be told is shown as it is.
            let Some(key) = canonical_rel(root, &sources[i].path) else {
                continue;
            };
            let ranges = not_compiled(&lexed[&i], printed.get(&key));
            if !ranges.is_empty() {
                hidden.insert(i, ranges);
            }
        }
    }
    let no_ranges: Vec<(usize, usize)> = Vec::new();
    let ranges = |i: usize| hidden.get(&i).unwrap_or(&no_ranges);
    let render_all = |kept: Option<&BTreeMap<usize, BTreeSet<usize>>>| -> BTreeMap<usize, String> {
        headers
            .iter()
            .map(|&i| {
                let kept = kept.map(|k| &k[&i]);
                (i, render(&texts[&i], &lexed[&i], ranges(i), kept))
            })
            .collect()
    };
    let size = |shown: &BTreeMap<usize, String>| -> usize {
        (0..sources.len())
            .map(|i| shown.get(&i).map_or(sources[i].bytes.len(), String::len))
            .sum()
    };
    let compiled = render_all(None);
    // A view from the headers' texts: a header whose text did not change is
    // shown from its bytes, as ever.
    let finish = |mut shown: BTreeMap<usize, String>, comments: Comments| -> SourceView {
        let fewer_comments =
            comments != Comments::All && shown.iter().any(|(i, t)| *t != compiled[i]);
        shown.retain(|i, t| t.as_bytes() != sources[*i].bytes.as_slice());
        if shown.is_empty() {
            return SourceView::whole(sources);
        }
        let markers = hidden.keys().any(|i| shown.contains_key(i));
        let comments = if fewer_comments {
            comments
        } else {
            Comments::All
        };
        let sizes = sources
            .iter()
            .enumerate()
            .map(|(i, s)| {
                (
                    s.path.clone(),
                    shown.get(&i).map_or(s.bytes.len(), String::len),
                )
            })
            .collect();
        SourceView {
            shortened: (0..sources.len()).map(|i| shown.remove(&i)).collect(),
            note: note(markers, comments),
            sizes,
        }
    };
    if size(&compiled) <= SLIM_ABOVE_BYTES {
        return Ok(Views {
            main: finish(compiled.clone(), Comments::All),
            strict: None,
        });
    }
    // Levels 2 and 3: the comments.
    let own: BTreeSet<&str> = unit.symbols.iter().map(String::as_str).collect();
    let mut names: BTreeSet<String> = unit.symbols.iter().cloned().collect();
    for source in sources.iter().filter(|s| unit.files.contains(&s.path)) {
        let text = String::from_utf8_lossy(&source.bytes);
        let lexed = lex(&text);
        names.extend(lexed.idents.iter().map(|&(s, e, _)| text[s..e].to_string()));
    }
    let own_kept: BTreeMap<usize, BTreeSet<usize>> = headers
        .iter()
        .map(|&i| (i, kept_comments(&texts[&i], &lexed[&i], &own)))
        .collect();
    let all_items: BTreeMap<usize, Vec<Item<'_>>> = headers
        .iter()
        .map(|&i| (i, items(&texts[&i], &lexed[&i], ranges(i))))
        .collect();
    let names = reach(names, &all_items);
    let named_kept: BTreeMap<usize, BTreeSet<usize>> = headers
        .iter()
        .map(|&i| {
            let mut kept = kept_named(&texts[&i], &lexed[&i], &all_items[&i], &names);
            kept.extend(own_kept[&i].iter().copied());
            (i, kept)
        })
        .collect();
    let main = finish(render_all(Some(&named_kept)), Comments::Named);
    let strict = finish(render_all(Some(&own_kept)), Comments::Own);
    Ok(Views {
        strict: (strict.shortened != main.shortened).then_some(strict),
        main,
    })
}

/// The lines of a piece's files this build leaves out, by path.
pub(crate) type LinesLeftOut = BTreeMap<String, Vec<(usize, usize)>>;

/// The stretches of `sources` this build does not compile, by path, as
/// `[start, end)` of 0-based lines, from the directive pass over the piece's
/// C files. Empty when the pass was refused or cannot be trusted; an
/// interrupt ends the run.
pub(crate) fn not_compiled_lines(
    root: &Path,
    unit: &Unit,
    sources: &[SourceFile],
    pass: DirectivePass<'_>,
) -> Result<LinesLeftOut, Error> {
    let printed = match (pass.0)() {
        Ok(Some(outputs)) => as_built(root, unit, &outputs),
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Ok(None) | Err(_) => None,
    };
    let mut out = BTreeMap::new();
    let Some(printed) = printed else {
        return Ok(out);
    };
    for source in sources {
        if let Some(key) = canonical_rel(root, &source.path) {
            let text = String::from_utf8_lossy(&source.bytes);
            out.insert(
                source.path.clone(),
                not_compiled(&lex(&text), printed.get(&key)),
            );
        }
    }
    Ok(out)
}

/// `path` (root-relative, as the facts list it) as the canonical
/// root-relative path the compiler's markers resolve to.
fn canonical_rel(root: &Path, path: &str) -> Option<String> {
    let canon = root.join(path).canonicalize().ok()?;
    Some(
        canon
            .strip_prefix(root)
            .ok()?
            .to_string_lossy()
            .into_owned(),
    )
}

/// The lines the directive passes printed, per file (canonical,
/// root-relative; a file the build read but printed nothing of is present
/// with no lines). `None` when the pass cannot be trusted: one of the
/// piece's own C files is not among the files it names.
fn as_built(
    root: &Path,
    unit: &Unit,
    outputs: &[Vec<u8>],
) -> Option<BTreeMap<String, BTreeSet<usize>>> {
    let mut resolved: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut resolve = |name: &str| -> Option<String> {
        resolved
            .entry(name.to_string())
            .or_insert_with(|| {
                let path = Path::new(name);
                if !path.is_absolute() {
                    return None;
                }
                let canon = path.canonicalize().ok()?;
                Some(
                    canon
                        .strip_prefix(root)
                        .ok()?
                        .to_string_lossy()
                        .into_owned(),
                )
            })
            .clone()
    };
    let printed = printed_lines(outputs, &mut resolve);
    let own_seen = unit
        .files
        .iter()
        .filter(|f| f.ends_with(".c"))
        .all(|f| canonical_rel(root, f).is_some_and(|k| printed.contains_key(&k)));
    own_seen.then_some(printed)
}

/// Read the directive passes' output: after a line marker
/// `# <n> "<file>" [flags]`, each output line is line n, n+1, … of that
/// file; a line with text on it was printed (compiled). A marker returning
/// to a file (flag 2) at line n means its line n-1, the `#include`, was
/// compiled. `resolve` turns a marker's file name into the key used, or
/// `None` for a file that is not the project's.
fn printed_lines(
    outputs: &[Vec<u8>],
    resolve: &mut dyn FnMut(&str) -> Option<String>,
) -> BTreeMap<String, BTreeSet<usize>> {
    let mut printed: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for output in outputs {
        let text = String::from_utf8_lossy(output);
        let mut file: Option<String> = None;
        let mut line = 0usize;
        for out_line in text.split('\n') {
            if let Some((n, name, back)) = line_marker(out_line) {
                file = resolve(&name);
                line = n.saturating_sub(1);
                if let Some(f) = &file {
                    let lines = printed.entry(f.clone()).or_default();
                    if back && line > 0 {
                        lines.insert(line - 1);
                    }
                }
                continue;
            }
            if let Some(f) = &file {
                if !out_line.trim().is_empty() {
                    printed.entry(f.clone()).or_default().insert(line);
                }
            }
            line += 1;
        }
    }
    printed
}

/// A line marker of the compiler's output, `# <n> "<file>" [flags]`: the
/// line number, the file name (its escapes undone), and whether it returns
/// to the file (flag 2).
fn line_marker(line: &str) -> Option<(usize, String, bool)> {
    let rest = line.strip_prefix("# ")?;
    let (n, rest) = rest.split_once(' ')?;
    let n: usize = n.parse().ok()?;
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut name = String::new();
    loop {
        match chars.next()? {
            '"' => break,
            '\\' => name.push(chars.next()?),
            c => name.push(c),
        }
    }
    let back = chars.as_str().split_whitespace().any(|f| f == "2");
    Some((n, name, back))
}

/// Kinds of preprocessor directive that matter here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `#if`, `#ifdef`, `#ifndef`.
    Open,
    /// `#elif`, `#elifdef`, `#elifndef`, `#else`.
    Branch,
    /// `#endif`.
    Close,
    /// `#include`, `#include_next`, `#import`.
    Include,
    /// Any other directive (`#define`, `#undef`, `#pragma`, `#error`, …).
    Other,
}

/// One directive: its first and last physical lines (0-based; a directive
/// continued with backslashes spans several) and its kind.
#[derive(Debug, Clone, Copy)]
struct Directive {
    first: usize,
    last: usize,
    kind: Kind,
}

/// What a light C lexer finds in one file's text.
#[derive(Debug, Default)]
struct Lexed {
    /// The byte offset where each line starts.
    starts: Vec<usize>,
    /// The number of lines.
    lines: usize,
    /// Per line: it holds nothing but whitespace.
    blank: Vec<bool>,
    /// Every comment, as a byte range.
    comments: Vec<(usize, usize)>,
    /// Every directive, in order.
    directives: Vec<Directive>,
    /// Every name followed by `(` outside comments, strings and
    /// directives: `(start, end)` bytes.
    calls: Vec<(usize, usize)>,
    /// Every name outside comments and strings: `(start, end)` bytes, and
    /// whether it is in a directive.
    idents: Vec<(usize, usize, bool)>,
    /// The code outside directives, comments and numbers: names, strings,
    /// and the punctuation that tells where a top-level item ends.
    tokens: Vec<Token>,
}

/// One token of code ([`Lexed::tokens`]): its bytes `[at, end)`.
#[derive(Debug, Clone, Copy)]
struct Token {
    at: usize,
    end: usize,
    kind: TokenKind,
}

/// What a [`Token`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    /// A name (or keyword).
    Name,
    /// A string literal.
    Str,
    /// One of `{ } ( ) [ ] ; , = * :`.
    Punct(u8),
}

impl Lexed {
    /// The 0-based line of byte `at`.
    fn line_of(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s <= at).saturating_sub(1)
    }

    /// Line `i`'s bytes, without its newline.
    fn span(&self, text: &str, i: usize) -> (usize, usize) {
        let start = self.starts[i];
        let end = self.starts.get(i + 1).map_or(text.len(), |next| next - 1);
        (start, end)
    }
}

/// Lex `text`: comments, directives (with their continuation lines), and
/// names followed by `(` in code. Strings and character constants are
/// skipped so a `/*` in one is not a comment.
fn lex(text: &str) -> Lexed {
    let b = text.as_bytes();
    let mut starts = vec![0];
    starts.extend(
        b.iter()
            .enumerate()
            .filter(|(_, &c)| c == b'\n')
            .map(|(i, _)| i + 1),
    );
    let lines = if text.is_empty() {
        0
    } else if text.ends_with('\n') {
        starts.len() - 1
    } else {
        starts.len()
    };
    let blank = (0..lines)
        .map(|i| {
            let end = starts.get(i + 1).map_or(text.len(), |next| next - 1);
            text[starts[i]..end].trim().is_empty()
        })
        .collect();
    let mut out = Lexed {
        starts,
        lines,
        blank,
        ..Lexed::default()
    };
    // A backslash-newline (or backslash-CR-LF) at `i`: its length.
    let splice = |i: usize| -> Option<usize> {
        match (b.get(i), b.get(i + 1), b.get(i + 2)) {
            (Some(b'\\'), Some(b'\n'), _) => Some(2),
            (Some(b'\\'), Some(b'\r'), Some(b'\n')) => Some(3),
            _ => None,
        }
    };
    let mut i = 0;
    let mut line = 0;
    let mut line_start = true;
    let mut directive: Option<(usize, Kind)> = None;
    while i < b.len() {
        if line_start {
            line_start = false;
            let mut j = i;
            while j < b.len() && matches!(b[j], b' ' | b'\t') {
                j += 1;
            }
            if b.get(j) == Some(&b'#') {
                let mut k = j + 1;
                while k < b.len() && matches!(b[k], b' ' | b'\t') {
                    k += 1;
                }
                let name_start = k;
                while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'_') {
                    k += 1;
                }
                let kind = match &text[name_start..k] {
                    "if" | "ifdef" | "ifndef" => Kind::Open,
                    "elif" | "elifdef" | "elifndef" | "else" => Kind::Branch,
                    "endif" => Kind::Close,
                    "include" | "include_next" | "import" => Kind::Include,
                    _ => Kind::Other,
                };
                directive = Some((line, kind));
                i = k;
                continue;
            }
        }
        if let Some(n) = splice(i) {
            i += n;
            line += 1;
            continue;
        }
        match b[i] {
            b'\n' => {
                if let Some((first, kind)) = directive.take() {
                    out.directives.push(Directive {
                        first,
                        last: line,
                        kind,
                    });
                }
                line += 1;
                line_start = true;
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let end = text[i + 2..].find("*/").map_or(b.len(), |p| i + 2 + p + 2);
                line += b[i..end].iter().filter(|&&c| c == b'\n').count();
                out.comments.push((i, end));
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let mut k = i + 2;
                while k < b.len() && b[k] != b'\n' {
                    if let Some(n) = splice(k) {
                        k += n;
                        line += 1;
                    } else {
                        k += 1;
                    }
                }
                // A comment ends before a CR of a CR-LF line end.
                let end = if k > i + 2 && b[k - 1] == b'\r' {
                    k - 1
                } else {
                    k
                };
                out.comments.push((i, end));
                i = k;
            }
            quote @ (b'"' | b'\'') => {
                let start = i;
                let mut k = i + 1;
                while k < b.len() && b[k] != quote && b[k] != b'\n' {
                    if let Some(n) = splice(k) {
                        k += n;
                        line += 1;
                    } else if b[k] == b'\\' {
                        k += 2;
                    } else {
                        k += 1;
                    }
                }
                i = if k < b.len() && b[k] == quote {
                    k + 1
                } else {
                    k.min(b.len())
                };
                if quote == b'"' && directive.is_none() {
                    out.tokens.push(Token {
                        at: start,
                        end: i,
                        kind: TokenKind::Str,
                    });
                }
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                out.idents.push((start, i, directive.is_some()));
                if directive.is_none() {
                    out.tokens.push(Token {
                        at: start,
                        end: i,
                        kind: TokenKind::Name,
                    });
                    let mut k = i;
                    while k < b.len() && matches!(b[k], b' ' | b'\t') {
                        k += 1;
                    }
                    if b.get(k) == Some(&b'(') {
                        out.calls.push((start, i));
                    }
                }
            }
            c if c.is_ascii_digit() => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'.')) {
                    i += 1;
                }
            }
            c => {
                if directive.is_none() && b"{}()[];,=*:".contains(&c) {
                    out.tokens.push(Token {
                        at: i,
                        end: i + 1,
                        kind: TokenKind::Punct(c),
                    });
                }
                i += 1;
            }
        }
    }
    if let Some((first, kind)) = directive {
        out.directives.push(Directive {
            first,
            last: line.min(out.lines.saturating_sub(1)),
            kind,
        });
    }
    out
}

/// One branch of an `#if` group: its body's lines `[start, end)` and the
/// branch it sits in.
#[derive(Debug, Clone, Copy)]
struct Branch {
    start: usize,
    end: usize,
    parent: Option<usize>,
}

/// The branches of every `#if` group, in order (a parent before its
/// children); `None` when the directives do not nest (an `#endif` too many
/// or too few): the file is then shown as it is.
fn branches(lexed: &Lexed) -> Option<Vec<Branch>> {
    let mut out: Vec<Branch> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for d in &lexed.directives {
        match d.kind {
            Kind::Open => {
                out.push(Branch {
                    start: d.last + 1,
                    end: lexed.lines,
                    parent: open.last().copied(),
                });
                open.push(out.len() - 1);
            }
            Kind::Branch => {
                let current = open.pop()?;
                out[current].end = d.first;
                let parent = out[current].parent;
                out.push(Branch {
                    start: d.last + 1,
                    end: lexed.lines,
                    parent,
                });
                open.push(out.len() - 1);
            }
            Kind::Close => {
                let current = open.pop()?;
                out[current].end = d.first;
            }
            Kind::Include | Kind::Other => {}
        }
    }
    open.is_empty().then_some(out)
}

/// The stretches `[start, end)` of a header this build does not compile,
/// from the lines the directive pass printed of it (`None`: the build
/// never read it, so all of it). A stretch is the body of an `#if` branch
/// nothing was printed from, inside branches that were; one holding
/// nothing but blank lines, `#include`s and the `#if` lines around them is
/// left as it is (an `#include` of a header already read prints nothing,
/// compiled or not).
fn not_compiled(lexed: &Lexed, printed: Option<&BTreeSet<usize>>) -> Vec<(usize, usize)> {
    let directive_lines: BTreeSet<usize> = lexed
        .directives
        .iter()
        .filter(|d| d.kind != Kind::Other)
        .flat_map(|d| d.first..=d.last)
        .collect();
    let worth_a_marker = |start: usize, end: usize| {
        (start..end).any(|i| !directive_lines.contains(&i) && !lexed.blank[i])
    };
    let Some(printed) = printed else {
        return if worth_a_marker(0, lexed.lines) {
            vec![(0, lexed.lines)]
        } else {
            Vec::new()
        };
    };
    let Some(branches) = branches(lexed) else {
        return Vec::new();
    };
    let taken: Vec<bool> = branches
        .iter()
        .map(|b| b.start < b.end && printed.range(b.start..b.end).next().is_some())
        .collect();
    let mut shown = vec![true; branches.len()];
    let mut out = Vec::new();
    for (i, b) in branches.iter().enumerate() {
        shown[i] = b.parent.is_none_or(|p| shown[p] && taken[p]);
        if shown[i] && !taken[i] && b.start < b.end && worth_a_marker(b.start, b.end) {
            out.push((b.start, b.end));
        }
    }
    out
}

/// The comments of a header that stay when comments are left out: those
/// directly above, or on the lines of, a declaration of one of `own`.
fn kept_comments(text: &str, lexed: &Lexed, own: &BTreeSet<&str>) -> BTreeSet<usize> {
    let mut kept = BTreeSet::new();
    if own.is_empty() {
        return kept;
    }
    let directive_lines: BTreeSet<usize> = lexed
        .directives
        .iter()
        .flat_map(|d| d.first..=d.last)
        .collect();
    // Each line's code: its text with the comments taken out.
    let code = |i: usize| -> String {
        let (start, end) = lexed.span(text, i);
        let mut s = String::new();
        let mut at = start;
        for &(cs, ce) in &lexed.comments {
            if ce <= start || cs >= end {
                continue;
            }
            if cs > at {
                s.push_str(&text[at..cs]);
            }
            at = at.max(ce);
        }
        if at < end {
            s.push_str(&text[at..end]);
        }
        s.trim().to_string()
    };
    let by_end_line = comments_by_end_line(lexed);
    for &(start, end) in &lexed.calls {
        if !own.contains(&text[start..end]) {
            continue;
        }
        let name_line = lexed.line_of(start);
        // Where the declaration starts: up past lines of its head (a
        // return type on a line of its own), at most three.
        let mut first = name_line;
        for _ in 0..3 {
            if first == 0 || directive_lines.contains(&(first - 1)) {
                break;
            }
            let above = code(first - 1);
            if above.is_empty() || above.ends_with([';', '{', '}']) {
                break;
            }
            first -= 1;
        }
        // Where it ends: the first line with `;` or `{`, at most twenty on.
        let last = (name_line..lexed.lines.min(name_line + 20))
            .find(|&i| code(i).contains([';', '{']))
            .unwrap_or(name_line);
        for (n, &(cs, _)) in lexed.comments.iter().enumerate() {
            let l = lexed.line_of(cs);
            if (first..=last).contains(&l) {
                kept.insert(n);
            }
        }
        keep_above(text, lexed, &by_end_line, first, &mut kept);
    }
    kept
}

/// Per line, the comments (by index) that end on it.
fn comments_by_end_line(lexed: &Lexed) -> BTreeMap<usize, Vec<usize>> {
    let mut by_end_line: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, &(_, ce)) in lexed.comments.iter().enumerate() {
        by_end_line
            .entry(lexed.line_of(ce.saturating_sub(1)))
            .or_default()
            .push(n);
    }
    by_end_line
}

/// Keep the comments directly above line `first`: one ending on the line
/// before, with nothing after it there and nothing before it where it
/// starts; and so on up.
fn keep_above(
    text: &str,
    lexed: &Lexed,
    by_end_line: &BTreeMap<usize, Vec<usize>>,
    first: usize,
    kept: &mut BTreeSet<usize>,
) {
    let mut at = first;
    while at > 0 {
        let Some(n) = by_end_line.get(&(at - 1)).and_then(|ns| {
            ns.iter().copied().rev().find(|&n| {
                let (_, ce) = lexed.comments[n];
                let (_, line_end) = lexed.span(text, at - 1);
                text[ce.min(line_end)..line_end].trim().is_empty()
            })
        }) else {
            break;
        };
        // Only a comment that starts its line: one after code there is
        // that code's.
        let (cs, _) = lexed.comments[n];
        let l = lexed.line_of(cs);
        if !text[lexed.starts[l]..cs].trim().is_empty() {
            break;
        }
        kept.insert(n);
        at = l;
    }
}

/// Words that are never the name an item declares.
const NOT_NAMES: &[&str] = &[
    "__attribute__",
    "__declspec",
    "__asm__",
    "asm",
    "auto",
    "char",
    "const",
    "defined",
    "double",
    "enum",
    "extern",
    "float",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
];

/// The names a stretch of an item's tokens (its head, or what follows its
/// closing brace) declares: a name followed by `(`, `;`, `,`, `=`, `[`,
/// `:` or `{`, or ending the stretch, outside parentheses and
/// initialisers; and `name` in `(*name)`. Parameters and initial values
/// are not the item's name.
fn declared<'t>(text: &'t str, tokens: &[Token]) -> Vec<&'t str> {
    let mut out = Vec::new();
    let mut parens = 0usize;
    let mut initialiser = false;
    for (k, t) in tokens.iter().enumerate() {
        match t.kind {
            TokenKind::Punct(b'(') => parens += 1,
            TokenKind::Punct(b')') => parens = parens.saturating_sub(1),
            TokenKind::Punct(b'=') if parens == 0 => initialiser = true,
            TokenKind::Punct(b',') if parens == 0 => initialiser = false,
            TokenKind::Name if !initialiser => {
                let next = tokens.get(k + 1).map(|t| t.kind);
                let named = if parens == 0 {
                    matches!(
                        next,
                        None | Some(TokenKind::Punct(
                            b'(' | b';' | b',' | b'=' | b'[' | b':' | b'{'
                        ))
                    )
                } else {
                    k > 0
                        && tokens[k - 1].kind == TokenKind::Punct(b'*')
                        && next == Some(TokenKind::Punct(b')'))
                };
                let word = &text[t.at..t.end];
                if named && !NOT_NAMES.contains(&word) {
                    out.push(word);
                }
            }
            _ => {}
        }
    }
    out
}

/// One top-level item of a header ([`items`]).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Item<'t> {
    /// Its first and last lines (0-based).
    first: usize,
    last: usize,
    /// The names it declares: looked for in its head, or after the closing
    /// brace of its body (`typedef struct { … } NAME_t;`), never inside it.
    declares: Vec<&'t str>,
    /// The types it reaches: those named in the fields of a struct or
    /// union, or as the target of a typedef ([`type_names`]). Empty for
    /// anything else.
    reaches: Vec<&'t str>,
}

/// The names of `tokens` in a type's place: followed by a name or `*`
/// (`T field;`, `T *p`, `T const* p`), keywords aside.
fn type_names<'t>(text: &'t str, tokens: &[Token]) -> Vec<&'t str> {
    tokens
        .iter()
        .enumerate()
        .filter(|&(k, t)| {
            t.kind == TokenKind::Name
                && matches!(
                    tokens.get(k + 1).map(|n| n.kind),
                    Some(TokenKind::Name | TokenKind::Punct(b'*'))
                )
        })
        .map(|(_, t)| &text[t.at..t.end])
        .filter(|w| !NOT_NAMES.contains(w))
        .collect()
}

/// The top-level items of a header, in order of their kind and place. An
/// item is a `#define` (its continued lines included), or code up to its
/// `;` at the top level, or a function up to its closing brace. Code in a
/// `hidden` stretch is not read, and an `extern "C" {` (and its closing
/// brace) is not an item.
fn items<'t>(text: &'t str, lexed: &Lexed, hidden: &[(usize, usize)]) -> Vec<Item<'t>> {
    let is_hidden = |line: usize| hidden.iter().any(|&(s, e)| (s..e).contains(&line));
    let mut items: Vec<Item<'t>> = Vec::new();
    for d in lexed.directives.iter().filter(|d| d.kind == Kind::Other) {
        if is_hidden(d.first) {
            continue;
        }
        let (start, _) = lexed.span(text, d.first);
        let (_, end) = lexed.span(text, d.last);
        let after_hash = text[start..end].trim_start().trim_start_matches('#');
        let Some(rest) = after_hash.trim_start().strip_prefix("define") else {
            continue;
        };
        if !rest.starts_with([' ', '\t', '\\']) {
            continue;
        }
        let name = lexed
            .idents
            .iter()
            .find(|&&(s, _, in_directive)| in_directive && s >= start && s < end);
        if let Some(&(s, e, _)) = name {
            items.push(Item {
                first: d.first,
                last: d.last,
                declares: vec![&text[s..e]],
                reaches: Vec::new(),
            });
        }
    }
    // The code items.
    let mut item: Vec<Token> = Vec::new();
    let mut depth = 0usize;
    let mut body: Option<usize> = None;
    let mut tail: Option<usize> = None;
    let word = |t: &Token| &text[t.at..t.end];
    let mut finish = |item: &mut Vec<Token>, body: Option<usize>, tail: Option<usize>| {
        let head = &item[..body.unwrap_or(item.len())];
        let inside = match (body, tail) {
            (Some(b), Some(t)) => &item[b..t],
            _ => &[][..],
        };
        let after = tail.map_or(&[][..], |t| &item[t..]);
        let named = |w: &str| {
            head.iter()
                .any(|t| t.kind == TokenKind::Name && word(t) == w)
        };
        let mut reaches = Vec::new();
        if named("typedef") {
            reaches.extend(type_names(text, head));
            reaches.extend(type_names(text, after));
        }
        if named("struct") || named("union") {
            reaches.extend(type_names(text, inside));
        }
        if let (Some(first), Some(last)) = (item.first(), item.last()) {
            items.push(Item {
                first: lexed.line_of(first.at),
                last: lexed.line_of(last.end - 1),
                declares: declared(text, head)
                    .into_iter()
                    .chain(declared(text, after))
                    .collect(),
                reaches,
            });
        }
        item.clear();
    };
    for &t in &lexed.tokens {
        if is_hidden(lexed.line_of(t.at)) {
            continue;
        }
        match t.kind {
            TokenKind::Punct(b'{') => {
                if depth == 0 && body.is_none() {
                    let extern_c = matches!(
                        item.as_slice(),
                        [e, s] if e.kind == TokenKind::Name
                            && word(e) == "extern"
                            && s.kind == TokenKind::Str
                    );
                    if extern_c {
                        item.clear();
                        continue;
                    }
                    body = Some(item.len());
                }
                depth += 1;
                item.push(t);
            }
            TokenKind::Punct(b'}') => {
                if depth == 0 {
                    // The close of an `extern "C" {`, or a stray brace.
                    item.clear();
                    body = None;
                    tail = None;
                    continue;
                }
                depth -= 1;
                item.push(t);
                if depth == 0 {
                    let function = body
                        .and_then(|b| b.checked_sub(1))
                        .is_some_and(|b| item[b].kind == TokenKind::Punct(b')'));
                    if function {
                        finish(&mut item, body, None);
                        body = None;
                        tail = None;
                    } else {
                        tail = Some(item.len());
                    }
                }
            }
            TokenKind::Punct(b';') if depth == 0 => {
                item.push(t);
                finish(&mut item, body, tail);
                body = None;
                tail = None;
            }
            _ => item.push(t),
        }
    }
    items
}

/// `names` grown by the types the items that declare one of them reach,
/// and so on until nothing is added ([`Item::reaches`]): a type named in
/// a field of a kept struct is kept too, and the types its own fields
/// name. A set, so the order of the headers does not matter.
fn reach(mut names: BTreeSet<String>, items: &BTreeMap<usize, Vec<Item<'_>>>) -> BTreeSet<String> {
    loop {
        let mut added = BTreeSet::new();
        for item in items.values().flatten() {
            if item.declares.iter().any(|d| names.contains(*d)) {
                added.extend(
                    item.reaches
                        .iter()
                        .filter(|r| !names.contains(**r))
                        .map(|r| r.to_string()),
                );
            }
        }
        if added.is_empty() {
            return names;
        }
        names.extend(added);
    }
}

/// The comments of a header that stay at level 2: those of every item
/// that declares one of `names` (the names the piece's own files use,
/// grown by [`reach`]): directly above it, and every one on its lines,
/// the inside of its body included.
fn kept_named(
    text: &str,
    lexed: &Lexed,
    items: &[Item<'_>],
    names: &BTreeSet<String>,
) -> BTreeSet<usize> {
    let mut kept = BTreeSet::new();
    let by_end_line = comments_by_end_line(lexed);
    for item in items
        .iter()
        .filter(|i| i.declares.iter().any(|d| names.contains(*d)))
    {
        for (n, &(cs, _)) in lexed.comments.iter().enumerate() {
            if (item.first..=item.last).contains(&lexed.line_of(cs)) {
                kept.insert(n);
            }
        }
        keep_above(text, lexed, &by_end_line, item.first, &mut kept);
    }
    kept
}

/// A header's text as shown: `hidden` stretches replaced by their marker;
/// with `kept`, the comments left out but those it lists, by index (a line
/// that held only comments goes, and runs of blank lines become one).
fn render(
    text: &str,
    lexed: &Lexed,
    hidden: &[(usize, usize)],
    kept: Option<&BTreeSet<usize>>,
) -> String {
    let dropped: Vec<(usize, usize)> = match kept {
        Some(kept) => lexed
            .comments
            .iter()
            .enumerate()
            .filter(|(n, _)| !kept.contains(n))
            .map(|(_, &c)| c)
            .collect(),
        None => Vec::new(),
    };
    let mut out: Vec<String> = Vec::with_capacity(lexed.lines);
    let mut i = 0;
    let mut next_hidden = hidden.iter().peekable();
    let mut last_blank = false;
    while i < lexed.lines {
        if let Some(&&(start, end)) = next_hidden.peek() {
            if i == start {
                out.push(not_compiled_marker(end - start));
                last_blank = false;
                i = end;
                next_hidden.next();
                continue;
            }
        }
        let (start, end) = lexed.span(text, i);
        let line = &text[start..end];
        i += 1;
        let cuts: Vec<(usize, usize)> = dropped
            .iter()
            .filter(|&&(cs, ce)| cs < end && ce > start)
            .map(|&(cs, ce)| (cs.max(start), ce.min(end)))
            .collect();
        let shown = if cuts.is_empty() {
            line.to_string()
        } else {
            let mut s = String::new();
            let mut at = start;
            for (cs, ce) in cuts {
                s.push_str(&text[at..cs]);
                let before = s.chars().last().is_some_and(|c| !c.is_whitespace());
                let after = text[ce..end]
                    .chars()
                    .next()
                    .is_some_and(|c| !c.is_whitespace());
                if before && after {
                    s.push(' ');
                }
                at = ce;
                // Code, a space, the comment, a space: one space stays.
                if !before && !s.trim().is_empty() {
                    at += text[ce..end].len() - text[ce..end].trim_start().len();
                }
            }
            s.push_str(&text[at..end]);
            let s = s.trim_end().to_string();
            if s.trim().is_empty() {
                // A line a backslash continues onto stays, empty: without
                // it, the next line would join the directive above.
                if !out.last().is_some_and(|l| l.ends_with('\\')) {
                    continue;
                }
            }
            s
        };
        if kept.is_some() {
            let blank = shown.trim().is_empty();
            if blank && last_blank {
                continue;
            }
            last_blank = blank;
        }
        out.push(shown);
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

/// The refusal of a question estimated at more tokens than `limit`: how
/// large it is, its largest files, and the way out — one plain sentence.
pub(crate) fn too_large_refusal(
    unit_id: &str,
    bytes: u64,
    tokens: u64,
    limit: u64,
    view: &SourceView,
) -> Error {
    let mut largest: Vec<&(String, usize)> = view.sizes.iter().collect();
    largest.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let files: Vec<String> = largest
        .iter()
        .take(3)
        .map(|(path, n)| format!("{} ({})", printable(path, 200), kilobytes(*n as u64)))
        .collect();
    let files = match files.as_slice() {
        [] => String::new(),
        [one] => format!("; its largest file is {one}"),
        [rest @ .., last] => format!("; its largest files are {} and {last}", rest.join(", ")),
    };
    Error::Invariant(format!(
        "`{}` {TOO_LARGE}: its question is about {} tokens ({}), more than the {} a model can be \
         asked to read{files} — split its C into smaller files and plan again, or write its Rust \
         by hand (`harness override`).",
        printable(unit_id, 128),
        thousands(tokens),
        kilobytes(bytes),
        thousands(limit),
    ))
}

/// Whether `e` is [`too_large_refusal`]'s.
pub fn is_too_large(e: &Error) -> bool {
    matches!(e, Error::Invariant(m) if m.contains(TOO_LARGE) && m.starts_with('`'))
}

/// `n` bytes as `765 KB` (thousands of bytes, rounded), or `840 bytes`.
fn kilobytes(n: u64) -> String {
    if n < 1000 {
        format!("{n} bytes")
    } else {
        format!("{} KB", thousands((n + 500) / 1000))
    }
}

/// `254000` as `254,000`.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests;
