//! Shorter headers for a question too large to read (the zstd run of
//! 2026-12-19: 8 of its 20 pieces got questions of 626 to 859 KB, most of
//! it headers the piece's build does not compile, and comments).
//!
//! A request whose `[C SOURCE]` files hold at most [`SLIM_ABOVE_BYTES`]
//! bytes is shown exactly as it always was. Above it, the files that are
//! not the piece's own (its headers) are shortened in two steps, the second
//! only when the first was not enough:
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
//!    skipped.
//! 2. **Comments.** Comments in headers are left out, except a comment
//!    directly above, or on the lines of, the declaration of one of the
//!    piece's own functions (its `symbols`): that function's documentation.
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
/// request over [`SLIM_ABOVE_BYTES`].
#[derive(Clone, Copy)]
pub struct DirectivePass<'a>(pub &'a dyn Fn() -> Result<Option<Vec<Vec<u8>>>, Error>);

impl std::fmt::Debug for DirectivePass<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DirectivePass")
    }
}

/// How `[C SOURCE]` shows the request's files.
#[derive(Debug, Clone, Default)]
pub(crate) struct SourceView {
    /// Per source, in order: the text shown in place of the file when it
    /// was shortened; `None` shows the file as it is.
    pub(crate) shortened: Vec<Option<String>>,
    /// The sentence that opens the section when anything was shortened.
    pub(crate) note: Option<&'static str>,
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

/// The marker line that stands for `n` lines this build does not compile.
pub(crate) fn not_compiled_marker(n: usize) -> String {
    if n == 1 {
        "/* (1 line this build does not compile) */".to_string()
    } else {
        format!("/* ({n} lines this build does not compile) */")
    }
}

/// The section's opening sentence, by the steps that changed something.
fn note(compiled: bool, comments: bool) -> Option<&'static str> {
    match (compiled, comments) {
        (false, false) => None,
        (true, false) => Some(
            "The headers are shown as this build compiles them: each stretch it does not compile \
             is replaced by a marker line (this piece's own files are shown whole).",
        ),
        (false, true) => Some(
            "Most header comments are left out: a comment is kept only where it documents one of \
             this piece's own functions (this piece's own files are shown whole).",
        ),
        (true, true) => Some(
            "The headers are shown as this build compiles them: each stretch it does not compile \
             is replaced by a marker line, and most header comments are left out, keeping those \
             that document this piece's own functions (this piece's own files are shown whole).",
        ),
    }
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
) -> Result<SourceView, Error> {
    let whole = SourceView::whole(sources);
    let total: usize = sources.iter().map(|s| s.bytes.len()).sum();
    if total <= SLIM_ABOVE_BYTES {
        return Ok(whole);
    }
    let tables = crate::trajectory::carried_tables_of(sources);
    let headers: Vec<usize> = (0..sources.len())
        .filter(|&i| {
            let path = &sources[i].path;
            !unit.files.contains(path) && !tables.iter().any(|t| &t.file == path)
        })
        .collect();
    if headers.is_empty() {
        return Ok(whole);
    }
    let texts: BTreeMap<usize, String> = headers
        .iter()
        .map(|&i| (i, String::from_utf8_lossy(&sources[i].bytes).into_owned()))
        .collect();
    let lexed: BTreeMap<usize, Lexed> = texts.iter().map(|(&i, t)| (i, lex(t))).collect();

    // Step one: what this build compiles.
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
    let render_all = |comments: Option<&BTreeSet<&str>>| -> BTreeMap<usize, String> {
        headers
            .iter()
            .map(|&i| {
                let ranges = hidden.get(&i).unwrap_or(&no_ranges);
                (i, render(&texts[&i], &lexed[&i], ranges, comments))
            })
            .collect()
    };
    let size = |shown: &BTreeMap<usize, String>| -> usize {
        (0..sources.len())
            .map(|i| shown.get(&i).map_or(sources[i].bytes.len(), String::len))
            .sum()
    };
    let mut shown = render_all(None);
    let mut compiled = !hidden.is_empty();
    let mut comments = false;
    if size(&shown) > SLIM_ABOVE_BYTES {
        let own: BTreeSet<&str> = unit.symbols.iter().map(String::as_str).collect();
        let fewer = render_all(Some(&own));
        comments = fewer.iter().any(|(i, t)| *t != shown[i]);
        shown = fewer;
    }
    // A header whose text did not change is shown from its bytes, as ever.
    shown.retain(|i, t| t.as_bytes() != sources[*i].bytes.as_slice());
    if shown.is_empty() {
        return Ok(whole);
    }
    compiled &= hidden.keys().any(|i| shown.contains_key(i));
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
    Ok(SourceView {
        shortened: (0..sources.len()).map(|i| shown.remove(&i)).collect(),
        note: note(compiled, comments),
        sizes,
    })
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
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                if directive.is_none() {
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
            _ => i += 1,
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
    let mut by_end_line: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, &(_, ce)) in lexed.comments.iter().enumerate() {
        by_end_line
            .entry(lexed.line_of(ce.saturating_sub(1)))
            .or_default()
            .push(n);
    }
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
        // The comments directly above: one ending on the line before, with
        // nothing after it there and nothing before it where it starts; and
        // so on up.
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
    kept
}

/// A header's text as shown: `hidden` stretches replaced by their marker;
/// with `own`, the comments left out but those [`kept_comments`] keeps (a
/// line that held only comments goes, and runs of blank lines become one).
fn render(
    text: &str,
    lexed: &Lexed,
    hidden: &[(usize, usize)],
    own: Option<&BTreeSet<&str>>,
) -> String {
    let dropped: Vec<(usize, usize)> = match own {
        Some(own) => {
            let kept = kept_comments(text, lexed, own);
            lexed
                .comments
                .iter()
                .enumerate()
                .filter(|(n, _)| !kept.contains(n))
                .map(|(_, &c)| c)
                .collect()
        }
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
            }
            s.push_str(&text[at..end]);
            let s = s.trim_end().to_string();
            if s.trim().is_empty() {
                continue;
            }
            s
        };
        if own.is_some() {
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
