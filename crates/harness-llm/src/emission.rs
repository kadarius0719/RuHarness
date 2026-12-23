//! The executor's emission contract (docs/SCHEMAS.md "Emission contract"):
//! turning one untrusted model reply into exactly the files of a stage's
//! [`FileSpec`] — `src/logic.rs` and `src/ffi.rs` for migrate
//! ([`MIGRATE_SPEC`]), `driver.c` for driver generation ([`DRIVER_SPEC`]) —
//! or into a closed reason why not.
//!
//! Everything here is a pure function of its arguments (no I/O, no clock),
//! so a trajectory replayed from traces parses identically.
//!
//! - [`parse_spec`] never returns partial files: any truncation signal
//!   yields [`ParsedEmission::Truncated`], and file paths are resolved by
//!   EXACT allowlist lookup — a path is never sanitized into acceptance.
//!   [`parse_emission`] is the migrate spec's historical entry point; its
//!   behavior is byte-for-byte what it was before specs existed.
//! - [`deny_scan`] is **quality feedback only**. It tells the model early,
//!   in words, about constructs the structure rules forbid; it is trivially
//!   evadable and nothing relies on it. The security boundaries are the
//!   compiler-enforced lint structure of the harness-owned `src/lib.rs`, the
//!   oracle's symbol-set check, and the sandbox (docs/SCHEMAS.md "Trust
//!   boundaries"). It applies to the migrate stage only.
//! - [`render_spec`] (and [`render_files`] for migrate) is the inverse of
//!   the parser for well-formed files: it is how a repair turn shows the
//!   model its current candidate.

use harness_core::cut_short::{fence_open, is_fence_close, strip_leading_think, TOKEN_CAP_MARGIN};
use harness_core::traits::StopKind;
use std::collections::BTreeSet;

/// The safe-logic file of a candidate crate (allowlisted emission path).
pub const LOGIC_PATH: &str = "src/logic.rs";
/// The C-ABI shim file of a candidate crate (allowlisted emission path).
pub const FFI_PATH: &str = "src/ffi.rs";
/// The generated differential driver (driver-stage emission path).
pub const DRIVER_PATH: &str = "driver.c";
/// The line that must end a complete reply.
pub const END_SENTINEL: &str = "RUHARNESS_END_OF_OUTPUT";

/// One stage's emission contract: the closed, ordered set of paths a reply
/// may provide and the language its fences are rendered in. The fence
/// language is never REQUIRED of a reply — paths come from labels, info
/// strings or first lines — so a `C`-tagged or untagged fence under a path
/// label is accepted exactly as a `c`-tagged one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSpec {
    /// Accepted paths, in the order [`ParsedEmission::Files`] returns them.
    pub paths: &'static [&'static str],
    /// Info string of rendered fences and of format messages (`rust`, `c`).
    pub fence_lang: &'static str,
    /// Language named in lint messages (`Rust`, `C`).
    pub language: &'static str,
}

/// The migrate stage: `src/logic.rs` + `src/ffi.rs` in `rust` fences.
pub const MIGRATE_SPEC: FileSpec = FileSpec {
    paths: &[LOGIC_PATH, FFI_PATH],
    fence_lang: "rust",
    language: "Rust",
};

/// The driver stage: exactly `driver.c` in a `c` fence.
pub const DRIVER_SPEC: FileSpec = FileSpec {
    paths: &[DRIVER_PATH],
    fence_lang: "c",
    language: "C",
};

/// The C stdio output functions: a C unit calling any of them prints, and a
/// migrate candidate's `src/ffi.rs` may then declare them — and nothing
/// else — in a foreign block ([`deny_scan_with`]). The one list,
/// harness-core's.
pub use harness_core::grants::STDIO_OUTPUT_FNS;

/// The C stream-reading functions, each of which takes a `FILE *`: a C unit
/// calling any of them reads from a stream it is handed, and a migrate
/// candidate's `src/ffi.rs` may then declare them in a foreign block
/// ([`deny_scan_naming`]), so its Rust reads that stream as the C does. The
/// one list, harness-core's (its test program reads it too).
pub use harness_core::grants::STDIO_STREAM_READ_FNS;
/// How many lines above an opening fence a path label may sit.
const PATH_LOOKBACK_LINES: usize = 2;
/// Longest `<blocked>` reason kept, in chars.
const BLOCKED_REASON_MAX_CHARS: usize = 2000;
/// Most lint hits quoted in one [`EmissionResult::Format`] message.
const MAX_LINT_HITS: usize = 5;
/// Phrases that mark an elided ("the rest is as before") file, when they
/// stand in a comment line that also holds an ellipsis ([`elision_phrase`]).
const ELISION_PHRASES: [&str; 4] = ["rest of the", "unchanged", "omitted", "same as before"];
/// HTML entities that mark an HTML-escaped (hence corrupted) file, when the
/// file has no `<`, `>` or `&` of its own left ([`html_escaped`]).
const HTML_ENTITIES: [&str; 3] = ["&lt;", "&gt;", "&amp;"];
/// What else an HTML escaper writes for a character of the source: set
/// aside with [`HTML_ENTITIES`] before a file is searched for a `<`, `>` or
/// `&` of its own.
const OTHER_ESCAPES: [&str; 4] = ["&quot;", "&#39;", "&#x27;", "&apos;"];

/// What one model reply amounted to under the emission contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmissionResult {
    /// Both files, complete.
    Files {
        /// Entire content of `src/logic.rs` (`\n` line ends, trailing newline).
        logic: String,
        /// Entire content of `src/ffi.rs` (`\n` line ends, trailing newline).
        ffi: String,
        /// Notes on every leniency applied (path taken from an info string,
        /// duplicate block, missing sentinel, ignored block, …). Empty for a
        /// reply in the canonical layout.
        guesses: Vec<String>,
    },
    /// The model (or the provider) declined: `<blocked>reason</blocked>`
    /// outside any code block, or a refusal stop kind. Carries the reason.
    Blocked(String),
    /// The reply is incomplete; nothing may be written. Carries the signal.
    Truncated(String),
    /// The reply is complete but does not follow the contract. Carries a
    /// message fit to show the model in a repair turn.
    Format(String),
}

/// What one model reply amounted to under a [`FileSpec`]: the spec-generic
/// form of [`EmissionResult`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedEmission {
    /// Every file of the spec, complete, in [`FileSpec::paths`] order (`\n`
    /// line ends, trailing newline).
    Files {
        /// File contents, one per spec path.
        files: Vec<String>,
        /// Notes on every leniency applied (see [`EmissionResult::Files`]).
        guesses: Vec<String>,
        /// What its writer said of the answer, from the section after the
        /// files ([`harness_core::writer_notes::kept`]); empty for a reply
        /// without one. Never a reason to accept or refuse it.
        notes: Vec<String>,
    },
    /// See [`EmissionResult::Blocked`].
    Blocked(String),
    /// See [`EmissionResult::Truncated`].
    Truncated(String),
    /// See [`EmissionResult::Format`].
    Format(String),
}

/// Parse one reply under the MIGRATE emission contract ([`MIGRATE_SPEC`]);
/// [`parse_spec`] states the rules.
pub fn parse_emission(
    text: &str,
    stop: StopKind,
    output_tokens: Option<u64>,
    max_tokens: u32,
) -> EmissionResult {
    match parse_spec(text, stop, output_tokens, max_tokens, &MIGRATE_SPEC) {
        ParsedEmission::Files { files, guesses, .. } => match <[String; 2]>::try_from(files) {
            Ok([logic, ffi]) => EmissionResult::Files {
                logic,
                ffi,
                guesses,
            },
            // Unreachable: `parse_spec` returns one file per spec path.
            Err(_) => EmissionResult::Format(format!("{FFI_PATH} is missing")),
        },
        ParsedEmission::Blocked(reason) => EmissionResult::Blocked(reason),
        ParsedEmission::Truncated(signal) => EmissionResult::Truncated(signal),
        ParsedEmission::Format(message) => EmissionResult::Format(message),
    }
}

/// Parse one reply under the emission contract of `spec`.
///
/// `stop` is the normalized stop kind of the response, `output_tokens` the
/// provider-reported output usage when known and when a reply limit was real
/// (`None` for a hand-off:
/// [`harness_core::config::harness_calls_the_model`]), `max_tokens` the request's
/// budget. Precedence, first match wins:
///
/// 1. `stop == MaxTokens`, or `output_tokens >= max_tokens - 8` →
///    [`ParsedEmission::Truncated`];
/// 2. `stop == Refusal` → [`ParsedEmission::Blocked`];
/// 3. the text is normalized (CRLF → LF, leading BOM dropped) and leading
///    `<think>…</think>` spans are stripped — an unclosed one is `Truncated`;
/// 4. fenced blocks are scanned: an opening fence is a column-0 line of ≥ 3
///    backticks plus an optional info string, the closing fence a column-0
///    line of exactly the same number of backticks (trailing blanks
///    tolerated). End of text inside a block → `Truncated`;
/// 5. `<blocked>reason</blocked>` outside any block → `Blocked`, judged by
///    CONTENT, not position: the contract's literal placeholder reason
///    `reason` and an echoed instruction (the tag right after `reply with
///    only`, or right before `instead of code`) are never verdicts; a tag
///    that starts its line — markdown decoration such as `- `, `> `, `1. `
///    or backticks aside — always is; a tag after ordinary prose on its
///    line is one only when the reply holds NO allowlisted file block (a
///    reply that delivers files and mentions the tag in passing is not
///    declining);
/// 6. the sentinel [`END_SENTINEL`] (outside any block) is missing: accepted
///    with a note when `stop == EndTurn`, `Truncated` when `stop == Other`.
///    The section of notes ([`harness_core::writer_notes::SECTION`]) stands
///    before it and is set aside first: nothing in it is a file, a refusal
///    (unless the reply holds no file) or the end of the reply;
/// 7. each block's path is, in order: the nearest non-blank line within the
///    2 lines above the fence (leading `#`, `*`, backticks and a `File:` /
///    `Path:` prefix stripped, trailing `:` / `*` / backticks stripped); a
///    path in the info string (`rust src/logic.rs`, `rust:src/logic.rs`,
///    `title="src/logic.rs"`); the block's first content line when it is
///    exactly a path (optionally as a `//` comment), which is then dropped.
///    A leading `./` is normalized away and the result must EXACTLY equal
///    one of the spec's paths — every other block is ignored. The last
///    block for a path wins;
/// 8. a missing or blank file → [`ParsedEmission::Format`] (the first such
///    path in spec order is reported);
/// 9. elision lints → `Format`: a line that is exactly `// ...`, or a
///    comment line holding an ellipsis and one of `rest of the`,
///    `unchanged`, `omitted`, `same as before` (ASCII case-insensitive);
///    likewise the HTML entities `&lt;`, `&gt;`, `&amp;` in a file that has
///    no `<`, `>` or `&` of its own left, which is what an HTML escaper
///    leaves. The words alone, or an entity in a file that is plainly not
///    escaped, are the program's own text (a Markdown parser's test inputs
///    hold `&amp;`; a comment may say "left unchanged"): on the first whole
///    program that handles HTML, every one of thirteen refusals under the
///    older, wider rule was such a false alarm, each costing a model turn
///    (DECISIONS 2026-12-10). A file that really is incomplete fails its
///    build or the judge.
pub fn parse_spec(
    text: &str,
    stop: StopKind,
    output_tokens: Option<u64>,
    max_tokens: u32,
    spec: &FileSpec,
) -> ParsedEmission {
    if stop == StopKind::MaxTokens {
        return ParsedEmission::Truncated(
            "the provider reported that the output hit the token cap".into(),
        );
    }
    let cap = u64::from(max_tokens.saturating_sub(TOKEN_CAP_MARGIN));
    if let Some(used) = output_tokens {
        if used >= cap {
            return ParsedEmission::Truncated(format!(
                "the output used {used} of {max_tokens} tokens (within {TOKEN_CAP_MARGIN} of \
                 the cap)"
            ));
        }
    }
    if stop == StopKind::Refusal {
        return ParsedEmission::Blocked("the provider refused or filtered the request".into());
    }

    let normalized = text.replace("\r\n", "\n");
    let without_bom = normalized.strip_prefix('\u{feff}').unwrap_or(&normalized);
    let body = match strip_leading_think(without_bom) {
        Ok(body) => body,
        Err(signal) => return ParsedEmission::Truncated(signal),
    };

    // Fence scan. `blocks` holds (first line a label may sit on, opening
    // fence line, closing fence line) as indexes into `lines`.
    let lines: Vec<&str> = body.split('\n').collect();
    let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
    let mut outside: Vec<&str> = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    let mut floor = 0;
    let section = notes_section(spec, &lines);
    let given_before = |path: &str, line: usize| {
        let notes = section.as_ref().filter(|n| n.from < line);
        notes.is_some_and(|n| n.given.contains(path))
    };
    let mut notes: Vec<&str> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(section) = (section.as_ref()).filter(|n| (n.from..n.to).contains(&index)) {
            if index > section.from && fence_open(line).is_none() {
                notes.push(line);
            }
            floor = index + 1;
            continue;
        }
        match open {
            None => match fence_open(line) {
                Some(ticks) => open = Some((index, ticks)),
                None => outside.push(line),
            },
            Some((start, ticks)) => {
                if is_fence_close(line, ticks) {
                    blocks.push((floor, start, index));
                    floor = index + 1;
                    open = None;
                }
            }
        }
    }
    if let Some((start, _)) = open {
        return ParsedEmission::Truncated(format!(
            "the output ended inside the code block opened on line {}",
            start + 1
        ));
    }

    // Path resolution: allowlist lookup only. Done before the blocked check
    // (which needs to know whether the reply delivered any file), but its
    // notes are reported after the sentinel note, in reading order.
    let mut path_notes: Vec<String> = Vec::new();
    let mut found: Vec<Option<String>> = vec![None; spec.paths.len()];
    let mut ignored = 0usize;
    for &(floor, start, end) in &blocks {
        let mut content: &[&str] = &lines[start + 1..end];
        let ticks = lines[start].chars().take_while(|c| *c == '`').count();
        let info = lines[start][ticks..].trim();
        let path = if let Some((path, tidy)) = label_path(spec, &lines[floor..start]) {
            if !tidy {
                path_notes.push(format!("{path}: path label needed cleanup"));
            }
            Some(path)
        } else if let Some(path) = info_path(spec, info) {
            path_notes.push(format!("{path}: path taken from the fence info string"));
            Some(path)
        } else if let Some(path) = content.first().and_then(|line| first_line_path(spec, line)) {
            path_notes.push(format!(
                "{path}: path taken from the first line of the block (line dropped)"
            ));
            content = &content[1..];
            Some(path)
        } else {
            None
        };
        let Some(path) = path else {
            ignored += 1;
            path_notes.push(format!(
                "ignored the code block opened on line {}: no allowlisted path",
                start + 1
            ));
            continue;
        };
        if given_before(path, start) {
            ignored += 1;
            path_notes.push(format!(
                "{path}: a second copy after the notes ignored (the one before them counts)"
            ));
            continue;
        }
        let slot = spec
            .paths
            .iter()
            .position(|allowed| *allowed == path)
            .unwrap_or(0); // `path` IS one of `spec.paths`: allowlist lookup
        if found[slot].is_some() {
            path_notes.push(format!("{path}: emitted more than once (last one wins)"));
        }
        let mut file = content.join("\n");
        file.push('\n');
        found[slot] = Some(file);
    }

    let mut prose = outside.join("\n");
    let delivered_files = found.iter().any(Option::is_some);
    if !delivered_files {
        // No file: what is written under the notes' line is all the reply
        // says, a refusal too.
        prose = format!("{prose}\n{}", notes.join("\n"));
    }
    if let Some(reason) = blocked_reason(&prose, delivered_files) {
        return ParsedEmission::Blocked(reason);
    }

    let mut guesses: Vec<String> = Vec::new();
    if !outside.iter().any(|line| line.contains(END_SENTINEL)) {
        match stop {
            StopKind::EndTurn => guesses.push(format!(
                "{END_SENTINEL} is missing (accepted: the turn ended normally)"
            )),
            _ => {
                return ParsedEmission::Truncated(format!(
                    "{END_SENTINEL} is missing and the turn did not end normally"
                ))
            }
        }
    }
    guesses.extend(path_notes);

    let accepted = format!(
        "only {} {} accepted",
        spec.paths.join(" and "),
        if spec.paths.len() == 1 { "is" } else { "are" }
    );
    let mut files: Vec<String> = Vec::with_capacity(found.len());
    for (path, file) in spec.paths.iter().zip(found) {
        match file {
            Some(file) if !file.trim().is_empty() => files.push(file),
            Some(_) => return ParsedEmission::Format(format!("{path} is empty")),
            None => {
                return ParsedEmission::Format(format!(
                    "{path} is missing: expected the path alone on a line, then a column-0 \
                     ```{} fence holding the entire file ({} code block(s) found, {ignored} \
                     without an accepted path; {accepted})",
                    spec.fence_lang,
                    blocks.len()
                ))
            }
        }
    }

    let named: Vec<(&str, &str)> = spec
        .paths
        .iter()
        .copied()
        .zip(files.iter().map(String::as_str))
        .collect();
    let hits = lint_files(&named);
    if !hits.is_empty() {
        let shown: Vec<&str> = hits
            .iter()
            .take(MAX_LINT_HITS)
            .map(String::as_str)
            .collect();
        let more = hits.len().saturating_sub(MAX_LINT_HITS);
        let mut message = format!(
            "the {} not complete, literal {} source — {}",
            if spec.paths.len() == 1 {
                "file is"
            } else {
                "files are"
            },
            spec.language,
            shown.join("; ")
        );
        if more > 0 {
            message.push_str(&format!("; and {more} more"));
        }
        message.push_str(
            ". Emit every file in full: no placeholder comments, no abbreviation, no HTML \
             escaping",
        );
        return ParsedEmission::Format(message);
    }

    ParsedEmission::Files {
        files,
        guesses,
        notes: harness_core::writer_notes::kept(&notes),
    }
}

/// The section of notes in a reply's lines ([`notes_section`]).
struct NotesSection {
    /// The line that opens it.
    from: usize,
    /// The line it ends before.
    to: usize,
    /// The files delivered before it.
    given: BTreeSet<&'static str>,
}

/// The section of notes in `lines` ([`harness_core::writer_notes`]): from the
/// line that opens it to the reply's last line, or to a file that comes after
/// it all the same (to the line that names it), or to the end. Nothing in it
/// is read as a file, as a refusal or as the end of the reply. A file that
/// was delivered before it is not delivered again: what stands under its name
/// in the notes is a piece of it, quoted.
fn notes_section(spec: &FileSpec, lines: &[&str]) -> Option<NotesSection> {
    let is = |line: &str, mark: &str| {
        line.trim_matches(|c: char| !c.is_ascii_alphanumeric()) == mark && !line.starts_with(' ')
    };
    // The file whose block opens on line `at`, its name looked for from line
    // `floor` on, and whether a line above the block names it.
    let named = |floor: usize, at: usize| -> Option<(&'static str, bool)> {
        if let Some((path, _)) = label_path(spec, &lines[floor..at]) {
            return Some((path, true));
        }
        let info = lines[at].trim_start_matches('`').trim();
        let first = || first_line_path(spec, lines.get(at + 1)?);
        info_path(spec, info).or_else(first).map(|p| (p, false))
    };
    let mut given = BTreeSet::new();
    let (mut floor, mut from) = (0, None);
    let mut open: Option<(usize, usize)> = None;
    for (at, line) in lines.iter().enumerate() {
        match open {
            Some((start, ticks)) if is_fence_close(line, ticks) => {
                given.extend(named(floor, start).map(|(path, _)| path));
                (floor, open) = (at + 1, None);
            }
            Some(_) => {}
            None if is(line, harness_core::writer_notes::SECTION) => {
                from = Some(at);
                break;
            }
            None => open = fence_open(line).map(|ticks| (at, ticks)),
        }
    }
    let from = from?;
    let mut at = from + 1;
    while at < lines.len() {
        if is(lines[at], END_SENTINEL) {
            break;
        }
        if let Some(ticks) = fence_open(lines[at]) {
            match named(from + 1, at) {
                Some((path, _)) if given.contains(path) => {
                    let rest = &lines[at + 1..];
                    let close = rest.iter().position(|line| is_fence_close(line, ticks));
                    at += close.map_or(0, |n| n + 1);
                }
                Some((_, above)) => {
                    let label = lines[..at].iter().rposition(|l| !l.trim().is_empty());
                    at = label.filter(|_| above).unwrap_or(at);
                    break;
                }
                None => {}
            }
        }
        at += 1;
    }
    let to = at.min(lines.len());
    Some(NotesSection { from, to, given })
}

/// Render two files in the MIGRATE emission layout — [`render_spec`] over
/// [`MIGRATE_SPEC`].
pub fn render_files(logic: &str, ffi: &str) -> String {
    render_spec(&MIGRATE_SPEC, &[logic, ffi])
}

/// Render `files` (one per spec path, in order) in the emission layout
/// (path line, column-0 fence, the entire file, closing fence) — WITHOUT
/// the final [`END_SENTINEL`] line.
///
/// The fence is tagged with the spec's language and at least three
/// backticks long; it grows past the longest column-0 backtick run in any
/// file, so the rendering always parses back to the same files.
pub fn render_spec<S: AsRef<str>>(spec: &FileSpec, files: &[S]) -> String {
    let mut out = String::new();
    for (path, file) in spec.paths.iter().zip(files) {
        let file = file.as_ref();
        let longest_run = file
            .lines()
            .map(|line| line.chars().take_while(|c| *c == '`').count())
            .max()
            .unwrap_or(0);
        let fence = "`".repeat(longest_run.max(2) + 1);
        out.push_str(path);
        out.push('\n');
        out.push_str(&fence);
        out.push_str(spec.fence_lang);
        out.push('\n');
        out.push_str(file);
        if !file.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&fence);
        out.push('\n');
    }
    out
}

/// Textual deny-scan over a parsed candidate. Returns one human-readable
/// violation per (file, rule) hit; empty = clean.
///
/// **QUALITY FEEDBACK ONLY — not a security boundary.** A text scan cannot
/// constrain what compiled code does and is easy to evade; its job is to
/// tell the model, cheaply and in words, that it broke a structure rule,
/// before a build is spent on it. What actually confines model-written code
/// is the compiler (the harness-owned `src/lib.rs` forbids `unsafe` in
/// `logic` and the harness owns `Cargo.toml`), the oracle's symbol-set
/// check, and the sandbox.
///
/// Matching is whitespace-insensitive — ALL whitespace is removed before
/// matching, so `include_str !(` and `# [ path` are caught — and covers:
/// foreign `extern { … }` / `extern "ABI" { … }` blocks (but not
/// `extern "C" fn` definitions), `#[link…`, `#[path`, the macros `include!`
/// `include_str!` `include_bytes!` `env!` `option_env!` `asm!` `global_asm!`
/// `todo!` `unimplemented!` (any delimiter), `transmute`, `std::process`
/// (all but `std::process::abort`, which every piece may call where its C
/// calls `abort()`: [`uses_process_beyond`])
/// `std::fs` `std::net` `std::env`, `#![feature`, `allow(unsafe_code)`,
/// `export_name`, `link_section`, `#[used`, and the word `unsafe` anywhere
/// in `src/logic.rs` (comments included).
pub fn deny_scan(logic: &str, ffi: &str) -> Vec<String> {
    deny_scan_with(logic, ffi, &[])
}

/// [`deny_scan`], except that `src/ffi.rs` may hold foreign blocks that
/// declare nothing but `fn`s named in `ffi_externs` (optionally `pub`,
/// `safe` or `unsafe`) — the migrate stage passes [`STDIO_OUTPUT_FNS`] for a
/// unit whose C prints, so the candidate can write through the C stdio
/// stream. Every other rule is unchanged; with an empty `ffi_externs` this
/// IS [`deny_scan`].
pub fn deny_scan_with(logic: &str, ffi: &str, ffi_externs: &[&str]) -> Vec<String> {
    deny_scan_allowing(logic, ffi, ffi_externs, &[])
}

/// Most names a refusal of a foreign block lists.
const MAX_LISTED_NAMES: usize = 10;

/// `names` joined, at most [`MAX_LISTED_NAMES`] of them, then `+N more`.
fn listed_names(names: &[&str]) -> String {
    let mut out: Vec<String> = names
        .iter()
        .take(MAX_LISTED_NAMES)
        .map(|n| (*n).to_string())
        .collect();
    if names.len() > MAX_LISTED_NAMES {
        out.push(format!("+{} more", names.len() - MAX_LISTED_NAMES));
    }
    out.join(", ")
}

/// [`deny_scan_with`] for a unit that also calls other pieces of the
/// program (docs/BEYOND-LEAVES-DESIGN.md §3): `src/ffi.rs` may hold foreign
/// blocks that declare nothing but `fn`s named in `stdio` (the C stdio
/// output functions, for a unit that prints, and the C stream-reading
/// functions [`STDIO_STREAM_READ_FNS`], for a unit that reads a stream it is
/// handed; a refusal names each group in words of its own) or in `callees`
/// (the symbols of the pieces the unit depends on). Any other foreign declaration stays
/// refused; with both lists empty this IS [`deny_scan`].
pub fn deny_scan_allowing(logic: &str, ffi: &str, stdio: &[&str], callees: &[&str]) -> Vec<String> {
    deny_scan_granting(logic, ffi, stdio, callees, false)
}

/// [`deny_scan_allowing`] for a unit with the file grant when `file_grant`
/// (DECISIONS 2026-11-28; its prompt's `[FILES]` section): `std::fs` is no
/// longer a violation (`std::process`, `std::net` and `std::env` still are);
/// Rust's own standard streams are — `std::io::stdout`, `std::io::stdin`
/// (also as `io::stdout(` / `io::stdin(`), `print!` and `println!` (never
/// `eprint!` / `eprintln!`) — each pointing at `crate::sys`; and so is a
/// `mod sys` of the reply's own, since the harness owns `src/sys.rs`. With
/// `file_grant` false this IS [`deny_scan_allowing`], byte for byte.
pub fn deny_scan_granting(
    logic: &str,
    ffi: &str,
    stdio: &[&str],
    callees: &[&str],
    file_grant: bool,
) -> Vec<String> {
    deny_scan_naming(logic, ffi, stdio, callees, &[], file_grant)
}

/// [`deny_scan_granting`] for a unit whose C uses variables other pieces
/// define (docs/BEYOND-LEAVES-DESIGN.md, "a piece's Rust may name what its
/// C names"): a foreign block of `src/ffi.rs` may also declare a `static`
/// or `static mut` item whose name is in `variables` (the unit's
/// `uses_variables`); `callees` is every function its Rust may name
/// ([`harness_core::deps::Nameable`]). Any other foreign static stays
/// refused, and the refusal names the variables allowed. With `variables`
/// empty this IS [`deny_scan_granting`], byte for byte.
pub fn deny_scan_naming(
    logic: &str,
    ffi: &str,
    stdio: &[&str],
    callees: &[&str],
    variables: &[&str],
    file_grant: bool,
) -> Vec<String> {
    deny_scan_rules(
        logic, ffi, stdio, callees, variables, file_grant, false, true,
    )
}

/// The deny scan of the piece holding the program's `main` (its request's
/// `[PROGRAM]` section): [`deny_scan_naming`] with no C library function to
/// declare and no file grant, except that the program's start uses Rust's
/// standard library for its files and streams — `std::fs` is no violation,
/// nor `std::process::exit` (where the C calls `exit`) beside the
/// `std::process::abort` every piece may call; the rest of
/// `std::process`, `std::net` and `std::env` still are. `callees` and
/// `variables` are what its Rust may name of the other pieces
/// ([`harness_core::deps::Nameable`]). Every other piece's scan is
/// untouched.
pub fn deny_scan_program(
    logic: &str,
    ffi: &str,
    callees: &[&str],
    variables: &[&str],
) -> Vec<String> {
    deny_scan_rules(logic, ffi, &[], callees, variables, false, true, true)
}

/// The item of `std::process` the program's start may use
/// ([`deny_scan_program`]), where its C calls `exit`.
const PROCESS_EXIT: &str = "exit";

/// The item of `std::process` every piece may use where its C calls
/// `abort()`: it ends the process as the C does, where a panic prints a
/// message the C does not.
const PROCESS_ABORT: &str = "abort";

/// Whether `squeezed` (whitespace removed) names anything of `std::process`
/// but the items in `allowed`: as a path to one of them
/// (`std::process::abort()`, `use std::process::abort;`) or in a group of
/// nothing but them (`use std::process::{abort};`). Any other mention — the
/// module itself (`use std::process;`), another item, or a group holding
/// one — is a use of the module.
fn uses_process_beyond(squeezed: &str, allowed: &[&str]) -> bool {
    const MODULE: &str = "std::process";
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    // An item, or an item renamed (`abort as die`, squeezed `abortasdie`:
    // no item of `std::process` begins `abortas` or `exitas`).
    let allowed_item = |item: &str| {
        allowed.iter().any(|a| {
            item.strip_prefix(a)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with("as"))
        })
    };
    let mut from = 0;
    while let Some(found) = squeezed[from..].find(MODULE) {
        let after = &squeezed[from + found + MODULE.len()..];
        from += found + MODULE.len();
        let Some(rest) = after.strip_prefix("::") else {
            return true;
        };
        let name_end = rest.find(|c: char| !is_name(c)).unwrap_or(rest.len());
        let item = &rest[..name_end];
        if !item.is_empty() {
            if !allowed_item(item) {
                return true;
            }
            continue;
        }
        let Some(group) = rest.strip_prefix('{').and_then(|g| g.split_once('}')) else {
            return true;
        };
        if group
            .0
            .split(',')
            .any(|item| !item.is_empty() && !allowed_item(item))
        {
            return true;
        }
    }
    false
}

/// The body of [`deny_scan_naming`] and [`deny_scan_program`]: `program`
/// lets `std::fs` and `std::process::exit` through; `abort` lets
/// `std::process::abort` through (for a try asked before the system prompt
/// allowed it, `false`: it is judged again as it was).
#[allow(clippy::too_many_arguments)]
pub(crate) fn deny_scan_rules(
    logic: &str,
    ffi: &str,
    stdio: &[&str],
    callees: &[&str],
    variables: &[&str],
    file_grant: bool,
    program: bool,
    abort: bool,
) -> Vec<String> {
    let ffi_externs: Vec<&str> = stdio.iter().chain(callees).copied().collect();
    let ffi_externs = ffi_externs.as_slice();
    /// (needle in the whitespace-free text, what to tell the model).
    const SUBSTRING_RULES: [(&str, &str); 11] = [
        (
            "#[path",
            "`#[path]` attribute — a candidate is exactly its two files",
        ),
        (
            "transmute",
            "`transmute` — use explicit, checked conversions",
        ),
        ("std::process", "`std::process` — no process control"),
        ("std::fs", "`std::fs` — no filesystem access"),
        ("std::net", "`std::net` — no network access"),
        ("std::env", "`std::env` — no environment access"),
        ("#![feature", "`#![feature(…)]` — stable Rust only"),
        (
            "allow(unsafe_code)",
            "`allow(unsafe_code)` — the harness-owned src/lib.rs decides where unsafe is allowed",
        ),
        (
            "export_name",
            "`export_name` — exports come only from `#[no_mangle]` fns (and statics, for the variables) \
             named in the ABI contract",
        ),
        ("link_section", "`link_section` attribute"),
        ("#[used", "`#[used]` attribute"),
    ];
    /// (macro name, prefix that makes the hit a different macro).
    const MACRO_RULES: [(&str, &str); 9] = [
        ("include", ""),
        ("include_str", ""),
        ("include_bytes", ""),
        ("env", "option_"),
        ("option_env", ""),
        ("asm", "global_"),
        ("global_asm", ""),
        ("todo", ""),
        ("unimplemented", ""),
    ];

    let mut violations = Vec::new();
    for (path, text) in [(LOGIC_PATH, logic), (FFI_PATH, ffi)] {
        let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let mut hits: Vec<String> = Vec::new();
        if path == LOGIC_PATH && squeezed.contains("unsafe") {
            hits.push(
                "the word `unsafe` — src/logic.rs must be 100% safe Rust (not even in a comment)"
                    .into(),
            );
        }
        if path == FFI_PATH && !(ffi_externs.is_empty() && variables.is_empty()) {
            // The foreign blocks are read without their comments, as the
            // compiler reads them, so a comment on a declaration does not
            // swallow it; text that cannot be read with certainty is read
            // as it is, comments and all. The words refused everywhere
            // (below) are still looked for in the comments too.
            let declarations: String = without_comments(text)
                .unwrap_or_else(|| text.to_string())
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            let bodies = foreign_extern_bodies(&declarations);
            let stray = bodies
                .iter()
                .any(|body| !body.is_some_and(|body| declares_only(body, ffi_externs, variables)));
            let (reads, output): (Vec<&str>, Vec<&str>) = stdio
                .iter()
                .partition(|name| STDIO_STREAM_READ_FNS.contains(*name));
            if stray && callees.is_empty() && variables.is_empty() {
                let mut allowed: Vec<String> = Vec::new();
                if !output.is_empty() {
                    allowed.push(format!(
                        "the C stdio output functions allowed under [STDOUT] ({})",
                        output.join(", ")
                    ));
                }
                if !reads.is_empty() {
                    allowed.push(format!(
                        "the C stream-reading functions allowed under [STREAMS] ({})",
                        reads.join(", ")
                    ));
                }
                hits.push(format!(
                    "foreign `extern {{ … }}` block declaring something other than {} — only \
                     `fn` declarations of those functions",
                    allowed.join(" or ")
                ));
            } else if stray {
                let mut others: Vec<&str> = bodies
                    .iter()
                    .flat_map(|body| match body {
                        Some(body) => undeclared(body, ffi_externs, variables),
                        None => vec!["(a block that is never closed)"],
                    })
                    .collect();
                others.sort_unstable();
                others.dedup();
                let mut stdio_words = String::new();
                if !output.is_empty() {
                    stdio_words.push_str(&format!(
                        " or the C stdio output functions ({})",
                        output.join(", ")
                    ));
                }
                if !reads.is_empty() {
                    stdio_words.push_str(&format!(
                        " or the C stream-reading functions ({})",
                        reads.join(", ")
                    ));
                }
                let variable_words = if variables.is_empty() {
                    String::new()
                } else {
                    format!(
                        " or `static` items of the variables of other pieces its C uses ({})",
                        listed_names(variables)
                    )
                };
                hits.push(if callees.is_empty() {
                    format!(
                        "foreign `extern {{ … }}` block declaring {}, which is not a variable of \
                         another piece this unit's C uses — such a block may declare only \
                         `static` items of those variables ({}){stdio_words}",
                        listed_names(&others),
                        listed_names(variables),
                    )
                } else {
                    format!(
                        "foreign `extern {{ … }}` block declaring {}, which is not a function of \
                         a piece this unit calls — such a block may declare only `fn`s of those \
                         pieces ({}){variable_words}{stdio_words}",
                        listed_names(&others),
                        listed_names(callees),
                    )
                });
            }
        } else if has_foreign_extern_block(&squeezed) {
            hits.push(
                "foreign `extern { … }` block — declaring or calling C functions is not allowed \
                 (`extern \"C\" fn` definitions are fine)"
                    .into(),
            );
        }
        if squeezed
            .match_indices("#[link")
            .any(|(at, needle)| !squeezed[at + needle.len()..].starts_with("_section"))
        {
            hits.push("`#[link…]` attribute — no linking against anything".into());
        }
        for (needle, what) in SUBSTRING_RULES {
            if (file_grant || program) && needle == "std::fs" {
                continue; // the file grant: Rust's own files, as its C does
            }
            if (program || abort) && needle == "std::process" {
                // The program's start ends the program where its C calls
                // `exit`, and every piece where its C calls `abort()`: those
                // items, and nothing else of the module.
                let refused = if abort {
                    let allowed: &[&str] = if program {
                        &[PROCESS_EXIT, PROCESS_ABORT]
                    } else {
                        &[PROCESS_ABORT]
                    };
                    uses_process_beyond(&squeezed, allowed)
                } else {
                    squeezed
                        .replace(&format!("{needle}::{PROCESS_EXIT}"), "")
                        .contains(needle)
                };
                if refused && program {
                    hits.push(
                        "`std::process` — no process control (of it only `std::process::exit`, \
                         where the C calls exit)"
                            .into(),
                    );
                } else if refused {
                    hits.push(what.into());
                }
                continue;
            }
            if squeezed.contains(needle) {
                hits.push(what.into());
            }
        }
        for (name, other_prefix) in MACRO_RULES {
            if has_macro_call(&squeezed, name, other_prefix) {
                hits.push(format!("`{name}!` macro"));
            }
        }
        if file_grant {
            hits.extend(granted_stream_hits(&squeezed));
        }
        violations.extend(hits.into_iter().map(|what| format!("{path}: {what}")));
    }
    violations
}

/// The reason inside the first `<blocked>…</blocked>` of `prose` (text
/// outside code blocks) that is the model's OWN verdict, trimmed and capped.
///
/// A verdict is judged by content, not by where the tag sits. Weak models
/// parrot their instructions back, including the contract's literal example
/// `reply with only <blocked>reason</blocked> instead of code` (observed
/// live, llama3.2:1b, M3 run #1) — so these are never verdicts:
/// - the placeholder reason `reason`;
/// - a tag that directly follows `reply with only` on its line, or is
///   directly followed by `instead of code` (ASCII case-insensitive;
///   whitespace, backticks and emphasis marks in between are ignored).
///
/// Everything else depends on what precedes the tag on its line:
/// - nothing, or only markdown decoration (`-`, `*`, `>`, `#`, backticks,
///   whitespace, one `1.`-style list number): a verdict — models wrap the
///   tag in lists, quotes and code spans;
/// - ordinary prose (`I cannot do this. <blocked>…`): a verdict only when
///   the reply delivered no allowlisted file block (`delivered_files` is
///   false). A reply that hands over files while mentioning the tag
///   mid-sentence is not declining.
fn blocked_reason(prose: &str, delivered_files: bool) -> Option<String> {
    const OPEN: &str = "<blocked>";
    const CLOSE: &str = "</blocked>";
    /// What the contract's instruction says right before the tag …
    const ECHO_BEFORE: &str = "reply with only";
    /// … and right after it.
    const ECHO_AFTER: &str = "instead of code";
    let is_wrapper = |c: char| c.is_whitespace() || matches!(c, '`' | '*' | '_');

    let mut search_from = 0;
    while let Some(found) = prose[search_from..].find(OPEN) {
        let open_at = search_from + found;
        let after = &prose[open_at + OPEN.len()..];
        search_from = open_at + OPEN.len();
        let close_at = after.find(CLOSE)?;
        let reason = after[..close_at].trim();
        if reason.eq_ignore_ascii_case("reason") {
            continue; // the contract's own placeholder
        }

        let line_start = prose[..open_at].rfind('\n').map_or(0, |i| i + 1);
        let before = &prose[line_start..open_at];
        let follows = &after[close_at + CLOSE.len()..];
        let echoed = before
            .trim_end_matches(is_wrapper)
            .to_ascii_lowercase()
            .ends_with(ECHO_BEFORE)
            || follows
                .trim_start_matches(is_wrapper)
                .to_ascii_lowercase()
                .starts_with(ECHO_AFTER);
        if echoed {
            continue; // the instruction, parroted back
        }
        if !is_line_decoration(before) && delivered_files {
            continue; // mentioned in passing by a reply that delivers files
        }

        if reason.is_empty() {
            return Some("(no reason given)".into());
        }
        return Some(reason.chars().take(BLOCKED_REASON_MAX_CHARS).collect());
    }
    None
}

/// True when `before` — the text preceding a tag on its line — is nothing
/// but markdown decoration: whitespace, `-`, `*`, `>`, `#`, `_`, backticks,
/// and at most one ordered-list number (`12.` or `12)`).
fn is_line_decoration(before: &str) -> bool {
    let rest: String = before
        .chars()
        .filter(|c| !(c.is_whitespace() || matches!(c, '-' | '*' | '>' | '#' | '`' | '_')))
        .collect();
    if rest.is_empty() {
        return true;
    }
    let digits = rest.trim_end_matches(['.', ')']);
    digits.len() + 1 == rest.len()
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// EXACT lookup in the spec's paths after normalizing leading `./`.
fn allowlisted(spec: &FileSpec, candidate: &str) -> Option<&'static str> {
    let mut path = candidate;
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    spec.paths.iter().copied().find(|allowed| *allowed == path)
}

/// Markdown decoration a path label may be wrapped in.
fn is_label_decoration(c: char) -> bool {
    matches!(c, '#' | '*' | '`') || c.is_whitespace()
}

/// The path named by the nearest non-blank line within
/// [`PATH_LOOKBACK_LINES`] above a fence. `above` is the prose between the
/// previous block and the fence. Returns the path and whether the label was
/// already the bare path.
fn label_path(spec: &FileSpec, above: &[&str]) -> Option<(&'static str, bool)> {
    let label = above
        .iter()
        .rev()
        .take(PATH_LOOKBACK_LINES)
        .find(|line| !line.trim().is_empty())?;
    let mut cleaned = label.trim_start_matches(is_label_decoration);
    for prefix in ["file:", "path:"] {
        let is_prefixed = cleaned
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix));
        if is_prefixed {
            cleaned = cleaned[prefix.len()..].trim_start_matches(is_label_decoration);
            break;
        }
    }
    let cleaned = cleaned.trim_end_matches(|c: char| c == ':' || is_label_decoration(c));
    let path = allowlisted(spec, cleaned)?;
    Some((path, label.trim() == path))
}

/// A path in a fence info string: a whole token, the part of a token after
/// `:` (`rust:src/logic.rs`), or an attribute value (`title="src/logic.rs"`).
fn info_path(spec: &FileSpec, info: &str) -> Option<&'static str> {
    let unquote = |s: &str| allowlisted(spec, s.trim_matches(|c| c == '"' || c == '\''));
    info.split_whitespace().find_map(|token| {
        unquote(token)
            .or_else(|| token.split_once(':').and_then(|(_, rest)| unquote(rest)))
            .or_else(|| token.split_once('=').and_then(|(_, rest)| unquote(rest)))
    })
}

/// The path when a block's first content line is exactly one, bare or as a
/// `//` comment.
fn first_line_path(spec: &FileSpec, line: &str) -> Option<&'static str> {
    let line = line.trim();
    allowlisted(spec, line.strip_prefix("//").map_or(line, str::trim_start))
}

/// Elision and HTML-escaping lints over the parsed files.
fn lint_files(files: &[(&str, &str)]) -> Vec<String> {
    let mut hits = Vec::new();
    for (path, file) in files {
        let escaped = html_escaped(file);
        for (index, line) in file.lines().enumerate() {
            let at = format!("{path} line {}", index + 1);
            let squeezed: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            if squeezed == "//..." || squeezed == "//…" {
                hits.push(format!("{at} is an elision marker (`// ...`)"));
                continue;
            }
            if let Some(phrase) = elision_phrase(line) {
                hits.push(format!("{at} contains the elision phrase \"{phrase}\""));
            } else if let Some(entity) =
                HTML_ENTITIES.iter().find(|e| escaped && line.contains(**e))
            {
                hits.push(format!("{at} contains the HTML entity `{entity}`"));
            }
        }
    }
    hits
}

/// The elision phrase of a line that stands in for code: a comment line
/// (`//`, `/*` or a block comment's `*`) that holds an ellipsis (`...` or
/// `…`) and one of [`ELISION_PHRASES`]. The words alone are ordinary
/// English ("the rest of the program", "left unchanged") and, in a string,
/// the program's own data.
fn elision_phrase(line: &str) -> Option<&'static str> {
    let comment = line.trim_start();
    if !["//", "/*", "*"]
        .iter()
        .any(|open| comment.starts_with(open))
    {
        return None;
    }
    if !(comment.contains("...") || comment.contains('…')) {
        return None;
    }
    let lower = comment.to_ascii_lowercase();
    ELISION_PHRASES.iter().copied().find(|p| lower.contains(p))
}

/// Whether `file` went through an HTML escaper: it holds one of
/// [`HTML_ENTITIES`] and, every escape set aside, not one `<`, `>` or `&`
/// of its own. A file with such characters left was not escaped, and an
/// entity in it is its own text.
fn html_escaped(file: &str) -> bool {
    if !HTML_ENTITIES.iter().any(|e| file.contains(e)) {
        return false;
    }
    let mut rest = file.to_string();
    for escape in HTML_ENTITIES.iter().chain(&OTHER_ESCAPES) {
        rest = rest.replace(escape, "");
    }
    !rest.contains(['<', '>', '&'])
}

/// True when the whitespace-free `squeezed` text holds `extern`, an optional
/// ABI string, then `{` — a foreign block, not an `extern "C" fn`.
fn has_foreign_extern_block(squeezed: &str) -> bool {
    const KEYWORD: &str = "extern";
    let mut rest = squeezed;
    while let Some(at) = rest.find(KEYWORD) {
        let after = &rest[at + KEYWORD.len()..];
        let after_abi = match after.strip_prefix('"') {
            Some(abi) => abi.find('"').map_or(abi, |end| &abi[end + 1..]),
            None => after,
        };
        if after_abi.starts_with('{') {
            return true;
        }
        rest = after;
    }
    false
}

/// `text` (Rust source) with every comment replaced by one space, exactly
/// as the Rust compiler reads comments: `//` to the end of its line (doc
/// comments `///` and `//!` too), `/* … */` with nesting, and neither inside
/// a string, byte string, raw string or character literal (an attribute's
/// `"//"` is no comment). `None` when the text cannot be read with
/// certainty — a comment, string or character literal never closed, a raw
/// string's opening that is not one — and the caller then reads the text
/// as it is, comments and all, refusing what it refused before.
fn without_comments(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    // Where the bytes not yet copied start.
    let mut copied = 0;
    let is_ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                out.push_str(&text[copied..i]);
                out.push(' ');
                i = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |n| i + n);
                copied = i;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                out.push_str(&text[copied..i]);
                out.push(' ');
                let mut depth = 1usize;
                i += 2;
                while depth > 0 {
                    if i + 1 >= b.len() {
                        return None;
                    }
                    if b[i] == b'/' && b[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if b[i] == b'*' && b[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                copied = i;
            }
            b'"' => i = string_end(b, i + 1)?,
            // A raw string: `r`, `br` or `cr` starting a token, then `#`s and `"`.
            b'r' if i == 0 || !is_ident(b[i - 1]) || raw_prefix(b, i) => {
                match raw_string_end(b, i + 1)? {
                    Some(end) => i = end,
                    None => i += 1,
                }
            }
            b'\'' => i = quote_end(b, i)?,
            _ => i += 1,
        }
    }
    out.push_str(&text[copied..]);
    Some(out)
}

/// Whether the `r` at `i` follows a `b` or `c` that starts a token (`br"…"`,
/// `cr#"…"#`).
fn raw_prefix(b: &[u8], i: usize) -> bool {
    i >= 1
        && matches!(b[i - 1], b'b' | b'c')
        && (i == 1 || !(b[i - 2].is_ascii_alphanumeric() || b[i - 2] == b'_' || b[i - 2] >= 0x80))
}

/// After an `r` that starts a token, at `i`: `Some(Some(end))` past the raw
/// string it opens (`#`s, `"`, its text, `"` and as many `#`s), `Some(None)`
/// when no raw string starts here (an identifier such as `ret`), `None` for
/// one that is never closed.
fn raw_string_end(b: &[u8], i: usize) -> Option<Option<usize>> {
    let hashes = b[i..].iter().take_while(|&&c| c == b'#').count();
    if b.get(i + hashes) != Some(&b'"') {
        // `r#ident` is a raw identifier, plain `r…` an identifier.
        return Some(None);
    }
    let mut j = i + hashes + 1;
    while j < b.len() {
        if b[j] == b'"' && b[j + 1..].iter().take_while(|&&c| c == b'#').count() >= hashes {
            return Some(Some(j + 1 + hashes));
        }
        j += 1;
    }
    None
}

/// Past the closing `"` of a string whose text starts at `i` (escapes read:
/// `\"` and `\\`); `None` when it never closes.
fn string_end(b: &[u8], mut i: usize) -> Option<usize> {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// Past a `'` at `i`: past the character literal it opens (`'x'`, `'\n'`,
/// `'\''`, `'\u{1F600}'`, a character of several bytes), or past the `'` alone
/// when it opens a lifetime or a label (`'a`, `'static`). `None` for a
/// character literal never closed.
fn quote_end(b: &[u8], i: usize) -> Option<usize> {
    match b.get(i + 1) {
        None => None,
        Some(b'\\') => {
            // An escape: up to the next `'` (none of the escapes holds one
            // but `\'` itself, read first).
            let start = if b.get(i + 2) == Some(&b'\'') {
                i + 3
            } else {
                i + 2
            };
            b[start..]
                .iter()
                .position(|&c| c == b'\'')
                .map(|n| start + n + 1)
        }
        Some(_) => {
            // One character, of however many bytes, then `'`: a literal.
            let width = utf8_width(b[i + 1]);
            if b.get(i + 1 + width) == Some(&b'\'') {
                Some(i + 2 + width)
            } else {
                Some(i + 1)
            }
        }
    }
}

/// The length in bytes of the UTF-8 character whose first byte is `first`.
fn utf8_width(first: u8) -> usize {
    match first {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}

/// The body of every foreign block in the whitespace-free `squeezed` text
/// (found exactly as [`has_foreign_extern_block`] finds them); `None` for a
/// block that is never closed.
fn foreign_extern_bodies(squeezed: &str) -> Vec<Option<&str>> {
    const KEYWORD: &str = "extern";
    let mut bodies = Vec::new();
    let mut rest = squeezed;
    while let Some(at) = rest.find(KEYWORD) {
        let after = &rest[at + KEYWORD.len()..];
        let after_abi = match after.strip_prefix('"') {
            Some(abi) => abi.find('"').map_or(abi, |end| &abi[end + 1..]),
            None => after,
        };
        if let Some(body) = after_abi.strip_prefix('{') {
            bodies.push(body.find('}').map(|end| &body[..end]));
        }
        rest = after;
    }
    bodies
}

/// True when every item of a whitespace-free foreign-block `body` is a
/// `fn` declaration (optionally `pub`, then `safe` or `unsafe`) of a name
/// in `allowed`, or a `static` / `static mut` item of a name in `variables`.
fn declares_only(body: &str, allowed: &[&str], variables: &[&str]) -> bool {
    undeclared(body, allowed, variables).is_empty()
}

/// The items of a whitespace-free foreign-block `body` (cut at the `;`s
/// outside brackets, so `[u8;1]` stays one type) that are not a `fn`
/// declaration of a name in `allowed` nor a `static` item of a name in
/// `variables`: the function's name, or the item as written (a `static`,
/// say). The text has no blanks, so `staticmutNAME` is read both as
/// `static mut NAME` and as `static mutNAME`. Lint attributes before an
/// item are read past ([`without_lint_attributes`]).
fn undeclared<'a>(body: &'a str, allowed: &[&str], variables: &[&str]) -> Vec<&'a str> {
    items(body)
        .into_iter()
        .filter(|item| !item.is_empty())
        .filter_map(|whole| {
            let item = without_lint_attributes(whole);
            let item = item.strip_prefix("pub").unwrap_or(item);
            let item = item
                .strip_prefix("safe")
                .or_else(|| item.strip_prefix("unsafe"))
                .unwrap_or(item);
            if let Some(rest) = item.strip_prefix("static") {
                let named = rest.split_once(':').is_some_and(|(name, _)| {
                    variables.contains(&name)
                        || name
                            .strip_prefix("mut")
                            .is_some_and(|bare| variables.contains(&bare))
                });
                return (!named).then_some(whole);
            }
            match item
                .strip_prefix("fn")
                .and_then(|rest| rest.split_once('('))
            {
                Some((name, _)) if allowed.contains(&name) => None,
                Some((name, _)) => Some(name),
                None => Some(whole),
            }
        })
        .collect()
}

/// The whitespace-free `item` without the `#[allow(…)]` attributes written
/// before it, any number of them, each holding lint names only. They change
/// what the compiler warns about (a C variable's name is not upper case)
/// and nothing about what the item is or what it links to, and a model
/// writes them on the item as readily as on the block. Every other
/// attribute stays where it is, so its item is still refused —
/// `#[link_name…]` above all, which would bind an allowed name to any
/// symbol.
fn without_lint_attributes(mut item: &str) -> &str {
    while let Some(rest) = item.strip_prefix("#[allow(") {
        match rest.split_once(")]") {
            Some((lints, after))
                if !lints.is_empty()
                    && lints
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | ',')) =>
            {
                item = after;
            }
            _ => break,
        }
    }
    item
}

/// A whitespace-free foreign-block `body` cut at each `;` that stands
/// outside `[…]` and `(…)`: one entry per item.
fn items(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;
    for (i, c) in body.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                out.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&body[start..]);
    out
}

/// The file grant's own hits in one whitespace-free file: Rust's standard
/// output and input, which the C around the piece never sees, and a module
/// named `sys` of the reply's own. One hit per construct.
fn granted_stream_hits(squeezed: &str) -> Vec<String> {
    let mut hits = Vec::new();
    // `std::io::stdout`, `io::stdout()`, `use std::io::stdout;` alike.
    if squeezed.contains("io::stdout") {
        hits.push(
            "`std::io::stdout` — Rust's own stdout buffer is never flushed into C's stream: \
             write standard output with crate::sys::stdout_write"
                .to_string(),
        );
    }
    if squeezed.contains("io::stdin") {
        hits.push(
            "`std::io::stdin` — Rust's own stdin buffer misreads what C's stream holds: read \
             standard input with crate::sys::stdin_read or crate::sys::stdin_byte"
                .to_string(),
        );
    }
    // `eprint!` / `eprintln!` are stderr, which stays Rust's.
    for name in ["print", "println"] {
        if has_macro_call(squeezed, name, "e") {
            hits.push(format!(
                "`{name}!` macro — it writes through Rust's own stdout buffer: format the bytes \
                 and write them with crate::sys::stdout_write"
            ));
        }
    }
    if defines_sys_module(squeezed) {
        hits.push(OWN_SYS_MODULE.to_string());
    }
    hits
}

/// Whether a whitespace-free file defines a module named `sys`.
fn defines_sys_module(squeezed: &str) -> bool {
    squeezed.contains("modsys;") || squeezed.contains("modsys{")
}

/// The refusal of a module named `sys` of a reply's own.
const OWN_SYS_MODULE: &str = "`mod sys` — the harness owns src/sys.rs and declares it in \
                              src/lib.rs: call crate::sys, never define a module of that name";

/// A module named `sys` of a reply's own, in either file, for a unit that
/// gets the harness's `src/sys.rs` without the file grant (its request has
/// `[C LIBRARY]`; with the grant, the deny scan itself says it). One hit per
/// file, in the deny scan's own words.
pub fn sys_module_hits(logic: &str, ffi: &str) -> Vec<String> {
    [(LOGIC_PATH, logic), (FFI_PATH, ffi)]
        .into_iter()
        .filter(|(_, text)| {
            let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            defines_sys_module(&squeezed)
        })
        .map(|(path, _)| format!("{path}: {OWN_SYS_MODULE}"))
        .collect()
}

/// The emission layout of the harness-owned module, for [`emits_sys_file`].
const SYS_SPEC: FileSpec = FileSpec {
    paths: &["src/sys.rs"],
    fence_lang: "rust",
    language: "Rust",
};

/// True when a reply holds a code block for `src/sys.rs` — the
/// harness-owned module of a unit whose C opens files or uses what the
/// module stands for — found by the same
/// path rules as the migrate files (a label above the fence, the fence's
/// info string, or the block's first line). [`parse_spec`] drops such a
/// block in silence; the migrate stage refuses it in words instead.
pub fn emits_sys_file(reply: &str) -> bool {
    emits_spec_file(reply, &SYS_SPEC)
}

/// The emission layout of the files the harness writes for a unit with the
/// memory grant, for [`emits_cmem_or_lib_file`].
const CMEM_SPEC: FileSpec = FileSpec {
    paths: &["src/cmem.rs", "src/lib.rs"],
    fence_lang: "rust",
    language: "Rust",
};

/// True when a reply holds a code block for `src/cmem.rs` or `src/lib.rs`
/// — the harness-owned files of a unit with the memory grant — found by the
/// same path rules as [`emits_sys_file`]. [`parse_spec`] drops such a block
/// in silence; the migrate stage refuses it in words instead.
pub fn emits_cmem_or_lib_file(reply: &str) -> bool {
    emits_spec_file(reply, &CMEM_SPEC)
}

/// A module named `cmem` of a reply's own, in either file: the harness owns
/// `src/cmem.rs` and declares it in `src/lib.rs` for a unit with the memory
/// grant. One hit per file, worded as the deny scan words its hits.
pub fn cmem_module_hits(logic: &str, ffi: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (path, text) in [(LOGIC_PATH, logic), (FFI_PATH, ffi)] {
        let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if squeezed.contains("modcmem;") || squeezed.contains("modcmem{") {
            hits.push(format!(
                "{path}: `mod cmem` — the harness owns src/cmem.rs and declares it in \
                 src/lib.rs: call crate::cmem, never define a module of that name"
            ));
        }
    }
    hits
}

/// The paths into Rust's allocator API that [`rust_allocator_hits`] refuses.
const RUST_ALLOCATOR_PATHS: [&str; 3] = ["std::alloc", "core::alloc", "alloc::alloc"];

/// Rust's allocator API reached from either file of a unit with the memory
/// grant: the paths `std::alloc`, `core::alloc` and `alloc::alloc` in code
/// (never in a comment or a string; whitespace around `::` allowed). What
/// it gives back or resizes is Rust's memory, never a block C's allocator
/// made (cmark, 2026-12-15: `std::alloc::System.realloc` with a made-up
/// layout on a pointer from C's `malloc`). A grouped import counts as the
/// path it stands for (`use std::{alloc::System, ffi::c_void};` is
/// `std::alloc`, [`grouped_allocator_path`]). A path reached through a
/// renamed import (`use std as s;` then `s::alloc::System`) stays out of
/// reach: the screen reads names, not what they resolve to. One hit per
/// file, naming the first path in it, worded as the deny scan words its
/// hits.
pub fn rust_allocator_hits(logic: &str, ffi: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (path, text) in [(LOGIC_PATH, logic), (FFI_PATH, ffi)] {
        let code = joined_paths(&harness_core::worth_knowing::code_only(text));
        let first = RUST_ALLOCATOR_PATHS
            .iter()
            .filter_map(|p| path_at(&code, p).map(|at| (at, p.to_string())))
            .chain(grouped_allocator_path(&code))
            .min();
        if let Some((_, found)) = first {
            hits.push(format!(
                "{path}: `{found}` — this unit reaches C's allocator through crate::cmem only \
                 (cmem::resize_raw for a pointer the caller hands in to be resized, \
                 cmem::Released for one to be freed)"
            ));
        }
    }
    hits
}

/// The first `use` statement of `code` (from `use` to its `;`, code only,
/// as [`joined_paths`] gives it) whose path starts at `std`, `core` or
/// `alloc` (a leading `::` allowed) and whose group, at its first level,
/// holds an item named exactly `alloc` (alone, or followed by `::` or
/// ` as `): where that statement starts, and the path the item stands for
/// (`use std::{ffi::c_void, alloc::{Layout, System}};` is `std::alloc`).
/// An item whose name merely starts with `alloc`, and an `alloc` deeper in
/// another item's group (`std::io::{alloc}`), are not.
fn grouped_allocator_path(code: &str) -> Option<(usize, String)> {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    for (at, _) in code.match_indices("use") {
        if code[..at].ends_with(is_name) {
            continue;
        }
        let rest = &code[at + "use".len()..];
        if rest.starts_with(is_name) {
            continue;
        }
        let Some(end) = rest.find(';') else {
            continue;
        };
        let statement = rest[..end].trim_start();
        let statement = statement.strip_prefix("::").unwrap_or(statement);
        let root_end = statement
            .find(|c: char| !is_name(c))
            .unwrap_or(statement.len());
        let root = &statement[..root_end];
        if !["std", "core", "alloc"].contains(&root) {
            continue;
        }
        let Some(group) = statement[root_end..].strip_prefix("::{") else {
            continue;
        };
        let mut items = Vec::new();
        let mut depth = 0usize;
        let mut start = 0;
        for (i, c) in group.char_indices() {
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    items.push(&group[start..i]);
                    break;
                }
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    items.push(&group[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        let names_alloc = items.iter().map(|item| item.trim()).any(|item| {
            item == "alloc" || item.starts_with("alloc::") || item.starts_with("alloc as ")
        });
        if names_alloc {
            return Some((at, format!("{root}::alloc")));
        }
    }
    None
}

/// `code` with every run of whitespace made one space, and none left
/// beside a `::`: `std :: alloc` reads `std::alloc`, while `return alloc`
/// keeps its two words apart.
fn joined_paths(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    let mut out = String::with_capacity(code.len());
    let mut space = false;
    for (i, &c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            let colons_next = c == ':' && chars.get(i + 1) == Some(&':');
            if !out.is_empty() && !out.ends_with("::") && !colons_next {
                out.push(' ');
            }
            space = false;
        }
        out.push(c);
    }
    out
}

/// Where the path `path` first starts in `code` as a path of its own: not
/// the end of a longer name (`mystd::alloc`), not inside another path
/// (`cmem::alloc::alloc`), and not the start of a longer name
/// (`std::allocator`). A path from the root (`::std::alloc`) counts, also
/// after a keyword ([`joined_paths`] reads `use ::std` as `use::std`).
fn path_at(code: &str, path: &str) -> Option<usize> {
    /// Words that end no path: before them, `::` starts one from the root.
    const KEYWORDS: [&str; 18] = [
        "as", "box", "break", "const", "dyn", "else", "for", "if", "impl", "in", "let", "match",
        "move", "mut", "ref", "return", "use", "while",
    ];
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(path).map(|(at, _)| at).find(|&at| {
        let before = &code[..at];
        let after = &code[at + path.len()..];
        let within = match before.strip_suffix("::") {
            Some(rest) => {
                let word_at = rest
                    .char_indices()
                    .rev()
                    .find(|&(_, c)| !is_name(c))
                    .map_or(0, |(i, c)| i + c.len_utf8());
                let word = &rest[word_at..];
                !word.is_empty() && !KEYWORDS.contains(&word)
            }
            None => before.ends_with(is_name),
        };
        !within && !after.starts_with(is_name)
    })
}

/// The emission layout of the files the harness writes for a unit asked
/// with the C compiler's numbers, for [`emits_layout_or_lib_file`].
const LAYOUT_SPEC: FileSpec = FileSpec {
    paths: &["src/layout.rs", "src/lib.rs"],
    fence_lang: "rust",
    language: "Rust",
};

/// True when a reply holds a code block for `src/layout.rs` or
/// `src/lib.rs`, the harness's files of a unit whose request has
/// `[LAYOUTS]`, found by the same path rules as [`emits_sys_file`].
pub fn emits_layout_or_lib_file(reply: &str) -> bool {
    emits_spec_file(reply, &LAYOUT_SPEC)
}

/// Most mirrors without their check a refusal names in one file.
const MAX_LAYOUT_HITS: usize = 12;

/// The rule of `[LAYOUTS]` on a reply's text: every `#[repr(C)]` struct or
/// union in either file has, in the same file, a line that compares it with
/// the C compiler's numbers (`layout::check!`) and names every field it
/// declares, or one that says it stands for no listed type
/// (`layout::not_listed!`, refused for a type with a listed name). A field
/// whose name begins with `_` need not be named. `listed` is every C name a
/// check may use.
///
/// Every `#[repr(C)]` type is asked for a line, not only one with a listed
/// name: of the 131 such types in zstd's accepted Rust, all but a few have
/// a Rust name of their own (`CustomMem` for `ZSTD_customMem`), and a rule
/// that went by name would have seen none of those.
///
/// Whether the numbers agree is not this scan's business: the line itself
/// stops the build when they do not. Read from the code alone, comments and
/// strings blanked; a mirror made by a macro of the reply's own is refused
/// where the macro names it, since its fields cannot be read. A type marked
/// `not_listed!` that does mirror a listed one is out of the scan's reach.
pub fn layout_hits(logic: &str, ffi: &str, listed: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    for (path, text) in [(LOGIC_PATH, logic), (FFI_PATH, ffi)] {
        let words = rust_words(&harness_core::worth_knowing::code_only(text));
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if words
            .windows(3)
            .any(|w| w[0] == "mod" && w[1] == "layout" && matches!(w[2], "{" | ";"))
        {
            hits.push(format!(
                "{path}: `mod layout` — the harness owns src/layout.rs and declares it in \
                 src/lib.rs: use crate::layout, never define a module of that name"
            ));
        }
        let lines = layout_lines(&words);
        let mut found: Vec<String> = Vec::new();
        for mirror in mirrors(&words) {
            let Some(name) = mirror.name else {
                found.push(format!(
                    "{path}: a `#[repr(C)]` struct or union whose name a macro supplies — write \
                     it out, so that its `crate::layout::check!` line can be written after it"
                ));
                continue;
            };
            let listed_name = listed.iter().any(|l| l == name);
            let own: Vec<&LayoutLine> = lines.iter().filter(|l| l.rust == name).collect();
            if own.is_empty() {
                let example = if listed_name {
                    format!(
                        "`crate::layout::check!({name} {{ {} }});`",
                        mirror.fields.join(", ")
                    )
                } else {
                    format!(
                        "`crate::layout::check!({name} as C_NAME {{ … }});`, C_NAME being the type \
                         under [LAYOUTS] it mirrors and every field named, or \
                         `crate::layout::not_listed!({name});` when it mirrors none of them"
                    )
                };
                found.push(format!(
                    "{path}: `{name}` is `#[repr(C)]` and has no layout line — add after it \
                     {example}"
                ));
                continue;
            }
            if mirror.unnamed_fields > 1 {
                found.push(format!(
                    "{path}: `{name}` is a `#[repr(C)]` struct with several fields and no names \
                     for them, so its layout line cannot name them — give each field a name"
                ));
            }
            if listed_name && own.iter().all(|l| l.fields.is_none()) {
                found.push(format!(
                    "{path}: `not_listed!({name})` — {name} is listed under [LAYOUTS]: use \
                     `crate::layout::check!({name} {{ … }});` with every field it declares"
                ));
                continue;
            }
            // One line that checks it whole is enough, whatever others say.
            let unnamed = own
                .iter()
                .filter_map(|l| l.fields.as_ref())
                .map(|named| {
                    let left: Vec<&str> = mirror
                        .fields
                        .iter()
                        .copied()
                        .filter(|f| !f.starts_with('_') && !named.contains(f))
                        .collect();
                    left
                })
                .min_by_key(Vec::len)
                .unwrap_or_default();
            if !unnamed.is_empty() {
                found.push(format!(
                    "{path}: the layout line of `{name}` leaves out `{}` — name every field the \
                     type declares (`rust_field: c_field` where the C has another name for it); \
                     only a field that stands for no field of the C type (unused bytes, a value \
                     of your own in its place) is left out, and its name begins with `_`",
                    unnamed.join("`, `")
                ));
            }
        }
        let more = found.len().saturating_sub(MAX_LAYOUT_HITS);
        found.truncate(MAX_LAYOUT_HITS);
        hits.append(&mut found);
        if more > 0 {
            hits.push(format!("{path}: {more} more of the same"));
        }
    }
    hits
}

/// The words of Rust code (comments and strings already blanked): names (a
/// raw one, `r#type`, without its `r#`), `::`, and every other character on
/// its own.
fn rust_words(code: &str) -> Vec<String> {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let mut out: Vec<String> = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut word = c.to_string();
        if is_name(c) {
            while let Some(next) = chars.next_if(|n| is_name(*n)) {
                word.push(next);
            }
            // `r#name`: the name alone.
            if word == "r" && chars.peek() == Some(&'#') {
                chars.next();
                word.clear();
                while let Some(next) = chars.next_if(|n| is_name(*n)) {
                    word.push(next);
                }
                if word.is_empty() {
                    out.push("r".to_string());
                    word.push('#');
                }
            }
        } else if c == ':' && chars.next_if_eq(&':').is_some() {
            word.push(':');
        }
        out.push(word);
    }
    out
}

/// Whether a word of [`rust_words`] is a name.
fn is_rust_name(word: &str) -> bool {
    word.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

/// The place just past the bracket that closes the one at `open` (the end
/// when it never closes).
fn past_group(words: &[&str], open: usize) -> usize {
    let mut depth = 0usize;
    for (i, word) in words.iter().enumerate().skip(open) {
        match *word {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
    }
    words.len()
}

/// A `#[repr(C)]` struct or union a file defines.
struct Mirror<'a> {
    /// `None` when a macro supplies it (`struct $name`).
    name: Option<&'a str>,
    /// The names of its fields, in order.
    fields: Vec<&'a str>,
    /// How many fields it has without a name (`struct A(u32, u32);`).
    unnamed_fields: usize,
}

/// The `#[repr(C)]` structs and unions of a file's code.
fn mirrors<'a>(words: &[&'a str]) -> Vec<Mirror<'a>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < words.len() {
        // The attributes of one item, then its visibility, then its word.
        let mut repr_c = false;
        let start = at;
        while words.get(at) == Some(&"#") && words.get(at + 1) == Some(&"[") {
            let end = past_group(words, at + 1);
            let attribute = &words[at + 1..end];
            repr_c |= attribute.contains(&"repr") && attribute.contains(&"C");
            at = end;
        }
        if at == start {
            at += 1;
            continue;
        }
        if words.get(at) == Some(&"pub") {
            at += 1;
            if words.get(at) == Some(&"(") {
                at = past_group(words, at);
            }
        }
        if !repr_c || !matches!(words.get(at), Some(&"struct" | &"union")) {
            continue;
        }
        at += 1;
        let name = words.get(at).copied().filter(|w| is_rust_name(w));
        // Past the name and any `<…>` or `where`, to the body.
        while at < words.len() && !matches!(words[at], "{" | "(" | ";") {
            at += 1;
        }
        let end = match words.get(at) {
            Some(&"{" | &"(") => past_group(words, at),
            _ => at,
        };
        let named = words.get(at) == Some(&"{");
        let body = words.get(at + 1..end.saturating_sub(1)).unwrap_or_default();
        let (fields, unnamed_fields) = if named {
            (field_names(body), 0)
        } else {
            (Vec::new(), places(body))
        };
        out.push(Mirror {
            name,
            fields,
            unnamed_fields,
        });
        at = end;
    }
    out
}

/// The field names of a struct's body: at its own level, each name with a
/// `:` after it that starts a field.
fn field_names<'a>(body: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let starts = i == 0 || matches!(body[i - 1], "," | "]" | "pub" | ")");
        if starts && is_rust_name(body[i]) && body.get(i + 1) == Some(&":") {
            out.push(body[i]);
        }
        i = if matches!(body[i], "(" | "[" | "{") {
            past_group(body, i)
        } else {
            i + 1
        };
    }
    out
}

/// How many fields the body of `struct A(…);` has.
fn places(body: &[&str]) -> usize {
    let mut count = usize::from(!body.is_empty());
    let mut i = 0;
    while i < body.len() {
        if body[i] == "," && i + 1 < body.len() {
            count += 1;
        }
        i = if matches!(body[i], "(" | "[" | "{") {
            past_group(body, i)
        } else {
            i + 1
        };
    }
    count
}

/// One `check!` or `not_listed!` line.
struct LayoutLine<'a> {
    /// The Rust type it is about.
    rust: &'a str,
    /// The Rust fields it names (the first name of a path); `None` for
    /// `not_listed!`.
    fields: Option<Vec<&'a str>>,
}

/// The layout lines of a file's code, however their macro is reached
/// (`crate::layout::check!`, `layout::check!`, `check!` once imported).
fn layout_lines<'a>(words: &[&'a str]) -> Vec<LayoutLine<'a>> {
    let mut out = Vec::new();
    for (i, pair) in words.windows(2).enumerate() {
        if !matches!(pair[0], "check" | "not_listed") || pair[1] != "!" {
            continue;
        }
        let end = past_group(words, i + 2);
        let inside = words.get(i + 3..end.saturating_sub(1)).unwrap_or_default();
        let Some(rust) = inside.first().copied().filter(|w| is_rust_name(w)) else {
            continue;
        };
        let fields = (pair[0] == "check").then(|| {
            let from = inside
                .iter()
                .position(|w| *w == "{")
                .map_or(inside.len(), |p| p + 1);
            let list = &inside[from..];
            (0..list.len())
                .filter(|&k| k == 0 || list[k - 1] == ",")
                .map(|k| list[k])
                .filter(|w| is_rust_name(w))
                .collect()
        });
        out.push(LayoutLine { rust, fields });
    }
    out
}

/// True when a reply holds a code block for one of `spec`'s paths.
fn emits_spec_file(reply: &str, spec: &FileSpec) -> bool {
    let normalized = reply.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut floor = 0;
    let mut open: Option<(usize, usize)> = None;
    for (index, line) in lines.iter().enumerate() {
        match open {
            None => {
                if let Some(ticks) = fence_open(line) {
                    open = Some((index, ticks));
                }
            }
            Some((start, ticks)) => {
                if !is_fence_close(line, ticks) {
                    continue;
                }
                let info = lines[start][ticks..].trim();
                let named = label_path(spec, &lines[floor..start]).is_some()
                    || info_path(spec, info).is_some()
                    || lines.get(start + 1).is_some_and(|first| {
                        start + 1 < index && first_line_path(spec, first).is_some()
                    });
                if named {
                    return true;
                }
                floor = index + 1;
                open = None;
            }
        }
    }
    false
}

/// True when `squeezed` invokes the macro `name` with any delimiter, not
/// counting hits that are really `<other_prefix><name>!`.
fn has_macro_call(squeezed: &str, name: &str, other_prefix: &str) -> bool {
    let needle = format!("{name}!");
    squeezed.match_indices(&needle).any(|(at, _)| {
        let invoked = squeezed[at + needle.len()..].starts_with(['(', '[', '{']);
        let other = !other_prefix.is_empty() && squeezed[..at].ends_with(other_prefix);
        invoked && !other
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGIC: &str = "pub fn add(a: u32, b: u32) -> u32 {\n    a.wrapping_add(b)\n}\n";
    const FFI: &str = "#[no_mangle]\npub unsafe extern \"C\" fn add(a: u32, b: u32) -> u32 {\n    \
                       crate::logic::add(a, b)\n}\n";

    fn canonical() -> String {
        format!("{}{END_SENTINEL}\n", render_files(LOGIC, FFI))
    }

    fn parse(text: &str) -> EmissionResult {
        parse_emission(text, StopKind::EndTurn, None, 8192)
    }

    /// Parse and require `Files`; returns (logic, ffi, guesses).
    fn files(text: &str) -> (String, String, Vec<String>) {
        match parse(text) {
            EmissionResult::Files {
                logic,
                ffi,
                guesses,
            } => (logic, ffi, guesses),
            other => panic!("expected files, got {other:?}"),
        }
    }

    fn format_message(text: &str) -> String {
        match parse(text) {
            EmissionResult::Format(message) => message,
            other => panic!("expected a format failure, got {other:?}"),
        }
    }

    /// A reply with `label` / `info` / `first` variations around the logic
    /// block and a canonical ffi block.
    fn with_logic_block(label: &str, info: &str, first: &str) -> String {
        format!(
            "{label}```{info}\n{first}{LOGIC}```\nsrc/ffi.rs\n```rust\n{FFI}```\n{END_SENTINEL}\n"
        )
    }

    /// Whether an answer shows a cut is told by the core as well, for the
    /// words on a try an older harness ended for its count: the two agree.
    #[test]
    fn what_shows_a_cut_is_what_the_core_says_it_is() {
        let whole = format!("src/logic.rs\n```rust\nfn a() {{}}\n```\nsrc/ffi.rs\n```rust\nfn b() {{}}\n```\n{END_SENTINEL}\n");
        let texts = [
            whole.clone(),
            whole.replace('\n', "\r\n"),
            whole[..whole.find("```\nsrc").unwrap()].to_string(),
            whole.replace(END_SENTINEL, ""),
            format!("<think>first```\n</think>\n{whole}"),
            "<think>and so".to_string(),
            "\u{feff}````md\n```\n````\nno file".to_string(),
            "````rust\n```\n".to_string(),
            String::new(),
        ];
        for text in texts {
            for stop in ["end_turn", "stop", "max_tokens"] {
                let answer = harness_core::traits::CompletionResponse {
                    text: text.clone(),
                    input_tokens: 0,
                    output_tokens: 5000,
                    stop_reason: stop.into(),
                };
                let read = parse_spec(&text, answer.stop(), None, 4096, &MIGRATE_SPEC);
                assert_eq!(
                    harness_core::cut_short::shows_a_cut(&answer),
                    matches!(read, ParsedEmission::Truncated(_)),
                    "{stop}: {text:?} -> {read:?}"
                );
            }
        }
    }

    #[test]
    fn canonical_layout_parses_without_guesses() {
        let text = canonical();
        assert!(
            text.starts_with("src/logic.rs\n```rust\npub fn add"),
            "{text}"
        );
        let (logic, ffi, guesses) = files(&text);
        assert_eq!(logic, LOGIC);
        assert_eq!(ffi, FFI);
        assert!(guesses.is_empty(), "{guesses:?}");
    }

    #[test]
    fn crlf_and_bom_are_normalized() {
        let text = format!("\u{feff}{}", canonical().replace('\n', "\r\n"));
        let (logic, ffi, guesses) = files(&text);
        assert_eq!(logic, LOGIC);
        assert_eq!(ffi, FFI);
        assert!(guesses.is_empty(), "{guesses:?}");
    }

    #[test]
    fn leading_think_spans_are_stripped() {
        let text = format!(
            "\n<think>plan: ```rust\nnot a block\n<blocked>musing</blocked></think>\n\
             <think>second</think>\n{}",
            canonical()
        );
        let (logic, _, guesses) = files(&text);
        assert_eq!(logic, LOGIC);
        assert!(guesses.is_empty(), "{guesses:?}");
    }

    #[test]
    fn unclosed_think_is_truncated() {
        let result = parse(&format!("<think>still thinking\n{}", canonical()));
        assert!(
            matches!(&result, EmissionResult::Truncated(m) if m.contains("<think>")),
            "{result:?}"
        );
    }

    #[test]
    fn blocked_outside_a_fence_wins_even_next_to_files() {
        assert_eq!(
            parse("<blocked> uses setjmp;\ncannot be safe </blocked>\n"),
            EmissionResult::Blocked("uses setjmp;\ncannot be safe".into())
        );
        let beside = format!("{}<blocked>second thoughts</blocked>\n", canonical());
        assert_eq!(
            parse(&beside),
            EmissionResult::Blocked("second thoughts".into())
        );
        assert_eq!(
            parse("<blocked></blocked>"),
            EmissionResult::Blocked("(no reason given)".into())
        );
    }

    /// Regression (M3 live run #1, llama3.2:1b): the model parroted the
    /// system prompt back, including the contract's own example sentence.
    /// An echoed instruction is not a verdict.
    #[test]
    fn parroted_blocked_placeholder_is_not_a_verdict() {
        let echoed = "[UNIT]\nid: u001\n\nIf the unit cannot be translated under these rules, \
                      reply with only <blocked>reason</blocked> instead of code.\n";
        assert!(
            !matches!(parse(echoed), EmissionResult::Blocked(_)),
            "mid-sentence echo must not block"
        );
        // Even at line start, the literal placeholder is never a verdict.
        assert!(!matches!(
            parse("<blocked>reason</blocked>\n"),
            EmissionResult::Blocked(_)
        ));
        // A genuine verdict after an echo still counts.
        let genuine = format!("{echoed}<blocked>needs setjmp</blocked>\n");
        assert_eq!(
            parse(&genuine),
            EmissionResult::Blocked("needs setjmp".into())
        );
    }

    /// Regression (M3 review): detection used to be positional — the tag had
    /// to start its line — so every decorated or prose-led verdict below was
    /// misread as a format failure and sent into pointless repair turns.
    #[test]
    fn a_decorated_blocked_tag_is_a_verdict() {
        for (text, reason) in [
            ("- <blocked>why</blocked>", "why"),
            ("`<blocked>why</blocked>`", "why"),
            ("> <blocked>needs longjmp</blocked>\n", "needs longjmp"),
            ("* **<blocked>why</blocked>**", "why"),
            ("## <blocked>why</blocked>", "why"),
            ("1. <blocked>why</blocked>", "why"),
            ("  12) `<blocked>why</blocked>`", "why"),
            ("Sorry.\n\n> - <blocked>why</blocked>\n", "why"),
        ] {
            assert_eq!(
                parse(text),
                EmissionResult::Blocked(reason.into()),
                "{text:?}"
            );
        }
        // Decoration does not change the verdict next to delivered files.
        let beside = format!("{}- `<blocked>gave up after all</blocked>`\n", canonical());
        assert_eq!(
            parse(&beside),
            EmissionResult::Blocked("gave up after all".into())
        );
    }

    #[test]
    fn a_blocked_tag_after_prose_is_a_verdict_only_without_files() {
        assert_eq!(
            parse("I cannot do this. <blocked>needs setjmp</blocked>"),
            EmissionResult::Blocked("needs setjmp".into())
        );
        assert_eq!(
            parse("Unit 1.2 is odd: <blocked>needs setjmp</blocked>\n"),
            EmissionResult::Blocked("needs setjmp".into())
        );
        // The same sentence next to BOTH files — or even one — is a remark,
        // not a refusal: the reply delivers code.
        let remark = "Note: I did not have to answer <blocked>needs setjmp</blocked> here.\n";
        let (logic, ffi, _) = files(&format!("{remark}{}", canonical()));
        assert_eq!((logic.as_str(), ffi.as_str()), (LOGIC, FFI));
        let one_file = format!("{remark}src/logic.rs\n```rust\n{LOGIC}```\n{END_SENTINEL}\n");
        let message = format_message(&one_file);
        assert!(message.contains("src/ffi.rs is missing"), "{message}");
        // A block without an allowlisted path is not a delivered file.
        let stray = format!("{remark}```rust\n{LOGIC}```\n");
        assert_eq!(
            parse(&stray),
            EmissionResult::Blocked("needs setjmp".into())
        );
    }

    #[test]
    fn an_echoed_instruction_is_never_a_verdict_whatever_its_reason() {
        for echoed in [
            "reply with only <blocked>too hard</blocked>",
            "If you cannot, Reply With Only `<blocked>too hard</blocked>`.",
            "- reply with only **<blocked>too hard</blocked>**",
            "<blocked>too hard</blocked> instead of code",
            "`<blocked>too hard</blocked>` Instead Of Code.",
            "- <blocked>REASON</blocked>",
            "I would say <blocked> reason </blocked> but here goes.",
        ] {
            assert!(
                !matches!(parse(echoed), EmissionResult::Blocked(_)),
                "{echoed:?}"
            );
        }
        // An echo does not hide a genuine verdict later in the reply.
        assert_eq!(
            parse("reply with only <blocked>x</blocked>\nSo: <blocked>needs setjmp</blocked>"),
            EmissionResult::Blocked("needs setjmp".into())
        );
    }

    #[test]
    fn line_decoration_is_a_closed_set() {
        for decoration in [
            "", "  ", "- ", "* ", "> > ", "### ", "`", "**`", "1. ", "12) ", "_",
        ] {
            assert!(is_line_decoration(decoration), "{decoration:?}");
        }
        for prose in ["a", "1", "1.2. ", "1.) ", "- no: ", "x. ", "é"] {
            assert!(!is_line_decoration(prose), "{prose:?}");
        }
    }

    #[test]
    fn blocked_inside_a_fence_is_file_content() {
        let logic = format!("// <blocked>not a verdict</blocked>\n{LOGIC}");
        let text = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
        assert_eq!(files(&text).0, logic);
    }

    #[test]
    fn unclosed_blocked_tag_is_not_a_verdict() {
        let message = format_message("<blocked>never closed\n");
        assert!(message.contains("src/logic.rs is missing"), "{message}");
    }

    #[test]
    fn blocked_reason_is_capped() {
        let text = format!("<blocked>{}</blocked>", "x".repeat(5000));
        match parse(&text) {
            EmissionResult::Blocked(reason) => assert_eq!(reason.len(), BLOCKED_REASON_MAX_CHARS),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn refusal_stop_is_blocked() {
        let result = parse_emission(&canonical(), StopKind::Refusal, None, 8192);
        assert!(
            matches!(&result, EmissionResult::Blocked(m) if m.contains("refused")),
            "{result:?}"
        );
    }

    #[test]
    fn longer_fences_carry_backtick_lines() {
        let logic = format!("/// ```\n/// add(1, 2);\n/// ```\n{LOGIC}```\nlet x = 1;\n```\n");
        let rendered = render_files(&logic, FFI);
        assert!(
            rendered.starts_with("src/logic.rs\n````rust\n"),
            "{rendered}"
        );
        let (parsed, ffi, guesses) = files(&format!("{rendered}{END_SENTINEL}\n"));
        assert_eq!(parsed, logic);
        assert_eq!(ffi, FFI);
        assert!(guesses.is_empty(), "{guesses:?}");
    }

    #[test]
    fn closing_fence_must_match_the_count_exactly() {
        // A 4-backtick line inside a 3-backtick fence is content; trailing
        // blanks on the real closing fence are tolerated.
        let text = format!(
            "src/logic.rs\n```rust\n{LOGIC}````\n// still logic\n```  \nsrc/ffi.rs\n```rust\n\
             {FFI}```\n{END_SENTINEL}\n"
        );
        let (logic, _, _) = files(&text);
        assert_eq!(logic, format!("{LOGIC}````\n// still logic\n"));
    }

    #[test]
    fn indented_fences_are_not_fences() {
        let text = canonical().replace("```", "  ```");
        let message = format_message(&text);
        assert!(message.contains("0 code block(s) found"), "{message}");
    }

    #[test]
    fn inline_triple_backticks_do_not_open_a_block() {
        let text = format!("```not a fence``` just prose\n{}", canonical());
        assert_eq!(files(&text).0, LOGIC);
    }

    #[test]
    fn decorated_path_labels_are_accepted_with_a_note() {
        for label in [
            "### src/logic.rs\n",
            "**src/logic.rs**\n",
            "`src/logic.rs`:\n",
            "File: src/logic.rs\n",
            "**File:** `./src/logic.rs`\n",
            "path: ././src/logic.rs:\n",
            "  src/logic.rs  \n\n",
        ] {
            let (logic, _, guesses) = files(&with_logic_block(label, "rust", ""));
            assert_eq!(logic, LOGIC, "label {label:?}");
            assert!(
                guesses.iter().all(|g| g.contains("cleanup")) && guesses.len() <= 1,
                "label {label:?}: {guesses:?}"
            );
        }
        // A bare label two lines up (one blank between) is canonical enough.
        let (_, _, guesses) = files(&with_logic_block("src/logic.rs\n\n", "rust", ""));
        assert!(guesses.is_empty(), "{guesses:?}");
    }

    #[test]
    fn a_label_more_than_two_lines_up_is_not_seen() {
        let message = format_message(&with_logic_block("src/logic.rs\n\n\n", "rust", ""));
        assert!(message.contains("src/logic.rs is missing"), "{message}");
        // Only the NEAREST non-blank line counts, even when a path sits
        // just above it.
        let message = format_message(&with_logic_block("src/logic.rs\nHere it is:\n", "rust", ""));
        assert!(message.contains("src/logic.rs is missing"), "{message}");
    }

    #[test]
    fn a_label_is_never_read_out_of_the_previous_block() {
        // The ffi block has no label; the line above its fence is the logic
        // block's closing fence, and the line above that is logic CONTENT
        // that happens to be a path.
        let text = format!(
            "src/logic.rs\n```rust\n{LOGIC}// see\nsrc/ffi.rs\n```\n```rust\n{FFI}```\n\
             {END_SENTINEL}\n"
        );
        let message = format_message(&text);
        assert!(message.contains("src/ffi.rs is missing"), "{message}");
    }

    #[test]
    fn info_string_paths_are_accepted_with_a_note() {
        for info in [
            "rust src/logic.rs",
            "rust:src/logic.rs",
            "rust title=\"src/logic.rs\"",
            "rust title='./src/logic.rs'",
            "src/logic.rs",
        ] {
            let (logic, _, guesses) = files(&with_logic_block("", info, ""));
            assert_eq!(logic, LOGIC, "info {info:?}");
            assert!(
                guesses.iter().any(|g| g.contains("info string")),
                "info {info:?}: {guesses:?}"
            );
        }
    }

    #[test]
    fn first_content_line_path_is_accepted_and_dropped() {
        for first in ["src/logic.rs\n", "// src/logic.rs\n", "//./src/logic.rs\n"] {
            let (logic, _, guesses) = files(&with_logic_block("", "rust", first));
            assert_eq!(logic, LOGIC, "first line {first:?}");
            assert!(
                guesses.iter().any(|g| g.contains("first line")),
                "first line {first:?}: {guesses:?}"
            );
        }
    }

    #[test]
    fn label_beats_info_string_beats_first_line() {
        // Label says logic; the info string and first line say ffi.
        let text = format!(
            "src/logic.rs\n```rust src/ffi.rs\n{LOGIC}```\nsrc/ffi.rs\n```rust\n{FFI}```\n\
             {END_SENTINEL}\n"
        );
        let (logic, ffi, _) = files(&text);
        assert_eq!((logic.as_str(), ffi.as_str()), (LOGIC, FFI));
    }

    #[test]
    fn only_exact_allowlisted_paths_are_accepted() {
        for label in [
            "src/main.rs",
            "../src/logic.rs",
            "/src/logic.rs",
            "src/logic.rs.bak",
            "src//logic.rs",
            "SRC/LOGIC.RS",
            "src/../src/logic.rs",
            "Cargo.toml",
            "1. src/logic.rs",
        ] {
            let message = format_message(&with_logic_block(&format!("{label}\n"), "rust", ""));
            assert!(
                message.contains("src/logic.rs is missing") && message.contains("1 without"),
                "label {label:?}: {message}"
            );
        }
    }

    #[test]
    fn extra_blocks_are_ignored_with_a_note() {
        let text = format!(
            "Cargo.toml\n```toml\n[package]\n```\n{}build.rs\n```rust\nfn main() {{}}\n```\n",
            canonical()
        );
        let (logic, ffi, guesses) = files(&text);
        assert_eq!((logic.as_str(), ffi.as_str()), (LOGIC, FFI));
        assert_eq!(
            guesses.iter().filter(|g| g.contains("ignored")).count(),
            2,
            "{guesses:?}"
        );
    }

    #[test]
    fn duplicate_paths_last_wins_with_a_note() {
        let text = format!(
            "src/logic.rs\n```rust\npub fn old() {{}}\n```\n{}",
            canonical()
        );
        let (logic, _, guesses) = files(&text);
        assert_eq!(logic, LOGIC);
        assert!(
            guesses
                .iter()
                .any(|g| g.contains("src/logic.rs") && g.contains("more than once")),
            "{guesses:?}"
        );
    }

    #[test]
    fn max_tokens_stop_is_truncated_even_for_a_complete_reply() {
        let result = parse_emission(&canonical(), StopKind::MaxTokens, None, 8192);
        assert!(matches!(result, EmissionResult::Truncated(_)), "{result:?}");
    }

    #[test]
    fn output_tokens_near_the_cap_are_truncated() {
        let at =
            |used: u64, max: u32| parse_emission(&canonical(), StopKind::EndTurn, Some(used), max);
        assert!(matches!(at(8184, 8192), EmissionResult::Truncated(_)));
        assert!(matches!(at(9000, 8192), EmissionResult::Truncated(_)));
        assert!(matches!(at(8183, 8192), EmissionResult::Files { .. }));
        // A budget below the margin never underflows.
        assert!(matches!(at(1, 4), EmissionResult::Truncated(_)));
    }

    #[test]
    fn end_of_text_inside_a_block_is_truncated() {
        let text = format!("src/logic.rs\n```rust\n{LOGIC}```\nsrc/ffi.rs\n```rust\n{FFI}");
        let result = parse(&text);
        assert!(
            matches!(&result, EmissionResult::Truncated(m) if m.contains("line 8")),
            "{result:?}"
        );
        // …and it outranks a <blocked> seen earlier: the reply is cut.
        let result = parse(&format!("<blocked>x</blocked>\n{text}"));
        assert!(matches!(result, EmissionResult::Truncated(_)), "{result:?}");
    }

    #[test]
    fn missing_or_empty_files_are_format_failures() {
        let only_logic = format!("src/logic.rs\n```rust\n{LOGIC}```\n{END_SENTINEL}\n");
        assert!(format_message(&only_logic).contains("src/ffi.rs is missing"));
        assert!(format_message("I cannot help with that.").contains("0 code block(s)"));
        assert!(format_message("").contains("src/logic.rs is missing"));
        let empty = format!(
            "src/logic.rs\n```rust\n\n  \n```\nsrc/ffi.rs\n```rust\n{FFI}```\n{END_SENTINEL}\n"
        );
        assert_eq!(format_message(&empty), "src/logic.rs is empty");
    }

    #[test]
    fn missing_sentinel_depends_on_the_stop_kind() {
        let text = render_files(LOGIC, FFI);
        let (_, _, guesses) = files(&text);
        assert!(
            guesses.iter().any(|g| g.contains(END_SENTINEL)),
            "{guesses:?}"
        );
        let result = parse_emission(&text, StopKind::Other, None, 8192);
        assert!(
            matches!(&result, EmissionResult::Truncated(m) if m.contains(END_SENTINEL)),
            "{result:?}"
        );
        // With the sentinel, an unknown stop kind is fine.
        let result = parse_emission(&canonical(), StopKind::Other, None, 8192);
        assert!(matches!(result, EmissionResult::Files { .. }), "{result:?}");
    }

    #[test]
    fn a_sentinel_inside_a_block_does_not_count() {
        let logic = format!("{LOGIC}// {END_SENTINEL}\n");
        let result = parse_emission(&render_files(&logic, FFI), StopKind::Other, None, 8192);
        assert!(matches!(result, EmissionResult::Truncated(_)), "{result:?}");
    }

    #[test]
    fn elision_markers_are_format_failures() {
        for (line, expect) in [
            ("    // ...", "elision marker"),
            ("//...", "elision marker"),
            ("// …", "elision marker"),
            ("// ... Rest of the function as above", "rest of the"),
            ("// (helpers UNCHANGED...)", "unchanged"),
            ("/* … body omitted for brevity */", "omitted"),
            (" * ... same as before", "same as before"),
        ] {
            let logic = format!("{LOGIC}{line}\n");
            let text = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
            let message = format_message(&text);
            assert!(
                message.contains(expect) && message.contains("src/logic.rs line 4"),
                "line {line:?}: {message}"
            );
        }
        // An ordinary comment with dots is not an elision marker.
        let logic = format!("{LOGIC}// wraps... deliberately\n");
        let text = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
        assert!(matches!(parse(&text), EmissionResult::Files { .. }));
    }

    /// The words alone are ordinary English or the program's own data: the
    /// four lines the older, wider rule refused on real work (cmark's
    /// pieces and a benchmark case), none of them an elision.
    /// A lint attribute before an item of a foreign block is read past
    /// (the first Rust answer for cmark's block parser was refused for
    /// `#[allow(non_upper_case_globals)]` on a variable the same sentence
    /// named as allowed); any other attribute keeps its item refused.
    #[test]
    fn a_lint_attribute_before_a_foreign_item_is_read_past() {
        let fns = ["cmark_node_free"];
        let vars = ["cmark_strbuf__initbuf"];
        for body in [
            "#[allow(non_upper_case_globals)]pubstaticmutcmark_strbuf__initbuf:[u8;1];",
            "#[allow(non_upper_case_globals,dead_code)]staticcmark_strbuf__initbuf:[u8;1];",
            "#[allow(dead_code)]#[allow(clippy::missing_safety_doc)]pubfncmark_node_free(n:*mutc_void);",
            "pubstaticmutcmark_strbuf__initbuf:[u8;1];fncmark_node_free(n:*mutc_void);",
        ] {
            assert!(declares_only(body, &fns, &vars), "{body}");
        }
        for body in [
            // An allowed name bound to another symbol.
            "#[link_name=\"fopen\"]fncmark_node_free(n:*mutc_void);",
            "#[allow(dead_code)]#[link_name=\"fopen\"]fncmark_node_free(n:*mutc_void);",
            "#[allow(dead_code)]#[link_name=\"environ\"]staticmutcmark_strbuf__initbuf:[u8;1];",
            // Not lint names inside the attribute, or never closed.
            "#[allow(dead_code)]#[link_name=\"x\")]fncmark_node_free();",
            "#[allow()]fncmark_node_free();",
            "#[allow(dead_codefncmark_node_free();",
            // A lint attribute does not make another name allowed.
            "#[allow(dead_code)]fnfopen(p:*constu8,m:*constu8)->*mutc_void;",
            "#[allow(non_upper_case_globals)]staticmutenviron:*mut*mutu8;",
        ] {
            assert!(!declares_only(body, &fns, &vars), "{body}");
        }
        assert_eq!(
            without_lint_attributes("#[allow(a,b::c)]#[allow(d)]fnf()"),
            "fnf()"
        );
        assert_eq!(without_lint_attributes("#[cfg(x)]fnf()"), "#[cfg(x)]fnf()");
    }

    #[test]
    fn the_words_alone_are_not_an_elision() {
        for line in [
            "/// What the renderer needs from the rest of the program. The lifetime `'a`",
            "// What the block parser needs from the rest of the program.",
            "    show(\"chain unchanged\", 21);",
            "    /* Out-of-range value: no case matches, R/G/B pass through unchanged. */",
            "// the rest of the line is omitted by the C too, same as before the fix",
            "    let s = \"... the rest of the story\";",
        ] {
            assert_eq!(elision_phrase(line), None, "{line:?}");
            let logic = format!("{LOGIC}{line}\n");
            let text = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
            assert!(
                matches!(parse(&text), EmissionResult::Files { .. }),
                "{line:?}"
            );
        }
    }

    /// A file that went through an HTML escaper has no `<`, `>` or `&` of
    /// its own left: refused, each entity line named.
    #[test]
    fn an_html_escaped_file_is_a_format_failure() {
        let escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let ffi = escape(&format!("{FFI}fn g(v: &Vec<u8>) {{}}\n"));
        assert!(html_escaped(&ffi), "{ffi}");
        let text = format!("{}{END_SENTINEL}\n", render_files(LOGIC, &ffi));
        let message = format_message(&text);
        assert!(
            message.contains("src/ffi.rs line 2 contains the HTML entity `&gt;`")
                && message.contains("src/ffi.rs line 5 contains the HTML entity `&lt;`"),
            "{message}"
        );
        assert!(message.contains("no HTML escaping"), "{message}");
    }

    /// An entity in a file that is plainly not escaped is the program's own
    /// text: a Markdown parser's test inputs hold `&amp;`, an HTML writer's
    /// Rust holds `"&lt;"`. The older rule refused every such answer.
    #[test]
    fn an_entity_in_a_file_that_is_not_escaped_is_its_own_text() {
        for entity in ["&lt;", "&gt;", "&amp;"] {
            let logic = format!(
                "{LOGIC}pub fn esc(c: u8) -> &'static str {{\n    if c == 0 {{ \"{entity}\" }} \
                 else {{ \"\" }}\n}}\n"
            );
            assert!(!html_escaped(&logic), "{entity}");
            let text = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
            assert!(
                matches!(parse(&text), EmissionResult::Files { .. }),
                "{entity}"
            );
        }
        let driver =
            "#include <stdio.h>\nint main(void) {\n    feed(\"a &amp; b &lt;c&gt;\");\n    \
                      return 0;\n}\n";
        assert!(!html_escaped(driver));
        assert!(lint_files(&[("driver.c", driver)]).is_empty());
        // No entity at all: never "escaped", whatever else the file holds.
        assert!(!html_escaped("int main(void) { return 0; }\n"));
    }

    #[test]
    fn lint_messages_are_bounded() {
        let logic = format!("{LOGIC}{}", "// ...\n".repeat(40));
        let text = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
        let message = format_message(&text);
        assert!(message.contains("and 35 more"), "{message}");
        assert!(message.len() < 800, "{}", message.len());
    }

    #[test]
    fn render_files_terminates_unterminated_files() {
        let rendered = render_files("pub fn a() {}", "pub fn b() {}");
        let (logic, ffi, _) = files(&format!("{rendered}{END_SENTINEL}\n"));
        assert_eq!(logic, "pub fn a() {}\n");
        assert_eq!(ffi, "pub fn b() {}\n");
    }

    #[test]
    fn deny_scan_passes_a_clean_candidate() {
        assert_eq!(deny_scan(LOGIC, FFI), Vec::<String>::new());
        // `unsafe`, raw pointers and `extern "C" fn` items and types are the
        // whole point of ffi.rs.
        let ffi = "use core::ffi::c_int;\ntype Callback = extern \"C\" fn(c_int) -> c_int;\n\
                   #[no_mangle]\npub unsafe extern \"C\" fn run(p: *const u8, n: usize) -> c_int {\n    \
                   let s = unsafe { core::slice::from_raw_parts(p, n) };\n    \
                   crate::logic::run(s)\n}\n";
        assert_eq!(deny_scan(LOGIC, ffi), Vec::<String>::new());
    }

    #[test]
    fn deny_scan_flags_every_rule() {
        for (snippet, expect) in [
            (
                "extern \"C\" { fn puts(s: *const u8) -> i32; }",
                "foreign `extern",
            ),
            ("extern { fn abort() -> !; }", "foreign `extern"),
            ("unsafe extern \"system\" { fn f(); }", "foreign `extern"),
            ("#[link(name = \"c\")]", "`#[link…]`"),
            ("#[link_name = \"puts\"]", "`#[link…]`"),
            ("#[path = \"../../x.rs\"] mod x;", "`#[path]`"),
            ("include!(\"x.rs\");", "`include!`"),
            (
                "const S: &str = include_str!(\"/etc/passwd\");",
                "`include_str!`",
            ),
            (
                "const B: &[u8] = include_bytes!(\"k\");",
                "`include_bytes!`",
            ),
            ("const H: &str = env!(\"HOME\");", "`env!`"),
            (
                "const H: Option<&str> = option_env!(\"HOME\");",
                "`option_env!`",
            ),
            ("core::arch::asm!(\"nop\");", "`asm!`"),
            ("core::arch::global_asm!(\".globl x\");", "`global_asm!`"),
            ("let y: u32 = core::mem::transmute(x);", "`transmute`"),
            ("std::process::exit(0);", "`std::process`"),
            ("let _ = std::fs::read(\"x\");", "`std::fs`"),
            ("use std::net::TcpStream;", "`std::net`"),
            ("let _ = ::std::env::var(\"X\");", "`std::env`"),
            ("todo!()", "`todo!`"),
            ("unimplemented!(\"later\")", "`unimplemented!`"),
            ("#![feature(asm)]", "`#![feature(…)]`"),
            ("#![allow(unsafe_code)]", "`allow(unsafe_code)`"),
            ("#[export_name = \"printf\"]", "`export_name`"),
            ("#[unsafe(export_name = \"printf\")]", "`export_name`"),
            ("#[link_section = \".init_array\"]", "`link_section`"),
            ("#[used]", "`#[used]`"),
        ] {
            let ffi = format!("{FFI}{snippet}\n");
            let violations = deny_scan(LOGIC, &ffi);
            assert!(
                violations
                    .iter()
                    .any(|v| v.starts_with("src/ffi.rs: ") && v.contains(expect)),
                "snippet {snippet:?}: {violations:?}"
            );
            // The same rules hold in logic.rs.
            let logic = format!("{LOGIC}{snippet}\n");
            assert!(
                deny_scan(&logic, FFI)
                    .iter()
                    .any(|v| v.starts_with("src/logic.rs: ") && v.contains(expect)),
                "snippet {snippet:?} in logic"
            );
        }
    }

    #[test]
    fn deny_scan_is_whitespace_insensitive() {
        for (snippet, expect) in [
            ("include_str !\n(\"x\")", "`include_str!`"),
            ("# [ path = \"x.rs\" ]", "`#[path]`"),
            ("extern\n\"C\"\n{ fn f(); }", "foreign `extern"),
            ("std :: fs :: read(\"x\")", "`std::fs`"),
            ("# ! [ feature ( x ) ]", "`#![feature(…)]`"),
            ("#[allow( unsafe_code )]", "`allow(unsafe_code)`"),
            ("env ! [\"HOME\"]", "`env!`"),
            ("todo! {}", "`todo!`"),
        ] {
            let violations = deny_scan(LOGIC, &format!("{FFI}{snippet}\n"));
            assert!(
                violations.iter().any(|v| v.contains(expect)),
                "snippet {snippet:?}: {violations:?}"
            );
        }
    }

    #[test]
    fn deny_scan_reports_each_construct_once() {
        let only = |snippet: &str| deny_scan(LOGIC, &format!("{FFI}{snippet}\n"));
        assert_eq!(
            only("option_env!(\"X\")").len(),
            1,
            "{:?}",
            only("option_env!(\"X\")")
        );
        assert_eq!(only("global_asm!(\"\")").len(), 1);
        assert_eq!(only("#[link_section = \"x\"]").len(), 1);
        // …but does not let one construct hide another.
        assert_eq!(only("option_env!(\"X\"); env!(\"Y\")").len(), 2);
        assert_eq!(
            only("#[link_section = \"x\"] #[link(name = \"c\")]").len(),
            2
        );
    }

    #[test]
    fn deny_scan_flags_unsafe_anywhere_in_logic_only() {
        // In a string and inside a longer name too, as the question says.
        for line in [
            "pub fn said() -> &'static str { \"unsafe\" }\n",
            "pub fn unsafely() {}\n",
        ] {
            let violations = deny_scan(&format!("{LOGIC}{line}"), FFI);
            assert_eq!(violations.len(), 1, "{line}: {violations:?}");
        }
        let logic = format!("{LOGIC}// this is not unsafe at all\n");
        let violations = deny_scan(&logic, FFI);
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(
            violations[0].starts_with("src/logic.rs: the word `unsafe`"),
            "{violations:?}"
        );
        let logic = format!("{LOGIC}pub fn f(p: *const u8) -> u8 {{ un\tsafe {{ *p }} }}\n");
        assert_eq!(deny_scan(&logic, FFI).len(), 1);
    }

    const DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
                          int main(void) {\n    printf(\"%d\\n\", add(1, 2));\n    return 0;\n}\n";

    fn parse_driver(text: &str) -> ParsedEmission {
        parse_spec(text, StopKind::EndTurn, None, 8192, &DRIVER_SPEC)
    }

    fn driver_of(text: &str) -> (String, Vec<String>) {
        match parse_driver(text) {
            ParsedEmission::Files {
                mut files, guesses, ..
            } => {
                assert_eq!(files.len(), 1);
                (files.remove(0), guesses)
            }
            other => panic!("expected the driver, got {other:?}"),
        }
    }

    #[test]
    fn the_migrate_spec_through_parse_spec_is_parse_emission() {
        let text = canonical();
        assert_eq!(
            parse_spec(&text, StopKind::EndTurn, None, 8192, &MIGRATE_SPEC),
            ParsedEmission::Files {
                files: vec![LOGIC.to_string(), FFI.to_string()],
                guesses: vec![],
                notes: vec![],
            }
        );
        assert_eq!(
            render_spec(&MIGRATE_SPEC, &[LOGIC, FFI]),
            render_files(LOGIC, FFI)
        );
    }

    /// The files and the notes of a reply cut by nothing but its text.
    fn files_and_notes(text: &str) -> (Vec<String>, Vec<String>) {
        match parse_spec(text, StopKind::Other, None, 8192, &MIGRATE_SPEC) {
            ParsedEmission::Files { files, notes, .. } => (files, notes),
            other => panic!("expected the files, got {other:?}"),
        }
    }

    #[test]
    fn a_reply_with_notes_is_the_same_files_and_its_notes() {
        let files = render_files(LOGIC, FFI);
        let plain = files_and_notes(&format!("{files}{END_SENTINEL}\n"));
        assert!(plain.1.is_empty());
        let with = |section: &str| format!("{files}RUHARNESS_NOTES\n{section}{END_SENTINEL}\n");
        // A path, a fence, a refusal, the words that end a reply: under the
        // notes' line all of it is a note, never a part of the answer.
        let section = "- guessed the version: 202405\n- src/logic.rs\n```rust\nsrc/other.rs\n```\n\
                       <blocked>no</blocked>\n- it ends with RUHARNESS_END_OF_OUTPUT, says the C\n";
        let (same, notes) = files_and_notes(&with(section));
        assert_eq!(same, plain.0);
        assert_eq!(
            notes,
            [
                "guessed the version: 202405",
                "src/logic.rs src/other.rs <blocked>no</blocked>",
                "it ends with RUHARNESS_END_OF_OUTPUT, says the C",
            ]
        );
        // Decorated, and an open fence in it, which ends nothing.
        let text = with("- a\n```\n- b\n").replace("RUHARNESS_NOTES", "**RUHARNESS_NOTES**:");
        assert_eq!(
            files_and_notes(&text),
            (plain.0.clone(), vec!["a".into(), "b".into()])
        );
        // The notes first, the files after them: both are read.
        let first = format!("RUHARNESS_NOTES\n- a\n\n{files}{END_SENTINEL}\n");
        assert_eq!(files_and_notes(&first), (plain.0.clone(), vec!["a".into()]));
        // The line inside a file is the file's.
        let logic = format!("{LOGIC}/*\nRUHARNESS_NOTES\n*/\n");
        let inside = format!("{}{END_SENTINEL}\n", render_files(&logic, FFI));
        assert_eq!(files_and_notes(&inside), (vec![logic, FFI.into()], vec![]));
    }

    /// A piece of a delivered file quoted in the notes, under its name alone
    /// on a line, is no second copy: it took the place of the whole file.
    #[test]
    fn a_piece_of_a_file_quoted_in_the_notes_is_not_the_file() {
        let files = render_files(LOGIC, FFI);
        let quoted = "- the table is a guess, here:\nsrc/logic.rs:\n```rust\n    1 => 2,\n```\n\
                      * src/logic.rs\n```rust\n    3 => 4,\n```\n- and no more\n";
        let whole = [LOGIC, FFI];
        let read = |text: &str| {
            let (files, notes) = files_and_notes(text);
            assert!(notes[0].starts_with("the table is a guess"), "{notes:?}");
            files
        };
        let after = format!("{files}RUHARNESS_NOTES\n{quoted}{END_SENTINEL}\n");
        let got = read(&after);
        assert_eq!(got, whole);
        // The same with one file after the notes: that one is taken, the
        // piece of the other, before it or after it, is not.
        let (logic, ffi) = files.split_at(files.find("src/ffi.rs").unwrap());
        for text in [
            format!("{logic}RUHARNESS_NOTES\n{quoted}{ffi}{END_SENTINEL}\n"),
            format!(
                "{logic}RUHARNESS_NOTES\n- the table is a guess\n{ffi}{quoted}{END_SENTINEL}\n"
            ),
        ] {
            assert_eq!(read(&text), whole, "{text}");
        }
    }

    #[test]
    fn a_reply_cut_short_in_its_notes_is_cut_short() {
        let cut = format!(
            "{}RUHARNESS_NOTES\n- guessed RUHARNESS_END_OF_OUT",
            canonical_files()
        );
        let read = |stop| parse_spec(&cut, stop, None, 8192, &MIGRATE_SPEC);
        for stop in [StopKind::Other, StopKind::MaxTokens] {
            assert!(
                matches!(read(stop), ParsedEmission::Truncated(_)),
                "{stop:?}"
            );
        }
        // As before for a turn that ended: accepted, and said.
        let ParsedEmission::Files { guesses, notes, .. } = read(StopKind::EndTurn) else {
            panic!("the files are whole");
        };
        assert!(guesses[0].contains("is missing"), "{guesses:?}");
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn a_refusal_under_the_notes_line_is_one_when_there_is_no_file() {
        let text = "RUHARNESS_NOTES\n<blocked>it needs mmap</blocked>\nRUHARNESS_END_OF_OUTPUT\n";
        assert_eq!(
            parse_spec(text, StopKind::EndTurn, None, 8192, &MIGRATE_SPEC),
            ParsedEmission::Blocked("it needs mmap".into())
        );
    }

    /// The canonical reply without its last line.
    fn canonical_files() -> String {
        render_files(LOGIC, FFI)
    }

    #[test]
    fn the_driver_spec_accepts_exactly_driver_c() {
        let rendered = render_spec(&DRIVER_SPEC, &[DRIVER]);
        assert!(
            rendered.starts_with("driver.c\n```c\n#include"),
            "{rendered}"
        );
        let (driver, guesses) = driver_of(&format!("{rendered}{END_SENTINEL}\n"));
        assert_eq!(driver, DRIVER);
        assert!(guesses.is_empty(), "{guesses:?}");

        // `C`-tagged, untagged, and info-string/first-line paths are
        // tolerated exactly as the rust spec tolerates them.
        for text in [
            format!("driver.c\n```C\n{DRIVER}```\n{END_SENTINEL}\n"),
            format!("driver.c\n```\n{DRIVER}```\n{END_SENTINEL}\n"),
            format!("**driver.c**\n```c\n{DRIVER}```\n{END_SENTINEL}\n"),
            format!("```c driver.c\n{DRIVER}```\n{END_SENTINEL}\n"),
            format!("```c\n// driver.c\n{DRIVER}```\n{END_SENTINEL}\n"),
            format!("```c\n./driver.c\n{DRIVER}```\n{END_SENTINEL}\n"),
        ] {
            assert_eq!(driver_of(&text).0, DRIVER, "{text}");
        }

        // The migrate paths are not driver paths, and vice versa.
        let message = match parse_driver(&canonical()) {
            ParsedEmission::Format(message) => message,
            other => panic!("{other:?}"),
        };
        assert!(
            message.starts_with(
                "driver.c is missing: expected the path alone on a line, then a column-0 ```c \
                 fence"
            ),
            "{message}"
        );
        assert!(message.ends_with("only driver.c is accepted)"), "{message}");
        let driver_reply = format!("{rendered}{END_SENTINEL}\n");
        assert!(format_message(&driver_reply).contains("src/logic.rs is missing"));
        for label in ["src/driver.c", "driver.h", "../driver.c", "DRIVER.C"] {
            let text = format!("{label}\n```c\n{DRIVER}```\n{END_SENTINEL}\n");
            assert!(
                matches!(parse_driver(&text), ParsedEmission::Format(_)),
                "{label}"
            );
        }
    }

    #[test]
    fn the_driver_spec_shares_blocked_truncated_think_and_lints() {
        let canonical_driver = format!("{}{END_SENTINEL}\n", render_spec(&DRIVER_SPEC, &[DRIVER]));
        assert_eq!(
            parse_driver("<blocked>needs a callback</blocked>"),
            ParsedEmission::Blocked("needs a callback".into())
        );
        assert!(matches!(
            parse_spec(
                &canonical_driver,
                StopKind::MaxTokens,
                None,
                8192,
                &DRIVER_SPEC
            ),
            ParsedEmission::Truncated(_)
        ));
        assert!(matches!(
            parse_driver(&format!("driver.c\n```c\n{DRIVER}")),
            ParsedEmission::Truncated(_)
        ));
        let thinking = format!("<think>plan</think>\n{canonical_driver}");
        assert_eq!(driver_of(&thinking).0, DRIVER);
        assert!(matches!(
            parse_driver(&format!("<think>still\n{canonical_driver}")),
            ParsedEmission::Truncated(_)
        ));
        let elided = format!(
            "{}{END_SENTINEL}\n",
            render_spec(&DRIVER_SPEC, &[format!("{DRIVER}// ...\n")])
        );
        match parse_driver(&elided) {
            ParsedEmission::Format(message) => {
                assert!(
                    message.starts_with(
                        "the file is not complete, literal C source — driver.c line 7"
                    ),
                    "{message}"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn stdio_externs_are_allowed_in_ffi_only_when_passed() {
        let block = "extern \"C\" {\n    fn putchar(c: i32) -> i32;\n    pub fn printf(f: *const u8, ...) -> i32;\n}\n";
        let ffi = format!("{FFI}{block}");
        assert!(deny_scan(LOGIC, &ffi)
            .iter()
            .any(|v| v.contains("foreign `extern")));
        assert_eq!(
            deny_scan_with(LOGIC, &ffi, &STDIO_OUTPUT_FNS),
            Vec::<String>::new()
        );
        let unsafe_block = "unsafe extern \"C\" { pub safe fn putchar(c: i32) -> i32; }\n";
        assert_eq!(
            deny_scan_with(LOGIC, &format!("{FFI}{unsafe_block}"), &STDIO_OUTPUT_FNS),
            Vec::<String>::new()
        );
        // Anything else in the block — another function, a static — and any
        // foreign block in logic.rs stays a violation.
        for stray in [
            "extern \"C\" { fn system(c: *const u8) -> i32; }\n",
            "extern \"C\" { fn putchar(c: i32) -> i32; static stdout: *mut u8; }\n",
            "extern \"C\" { fn putchar(c: i32) -> i32;\n",
        ] {
            let violations = deny_scan_with(LOGIC, &format!("{FFI}{stray}"), &STDIO_OUTPUT_FNS);
            assert!(
                violations
                    .iter()
                    .any(|v| v.starts_with("src/ffi.rs: foreign `extern { … }` block declaring")),
                "{stray}: {violations:?}"
            );
        }
        let violations = deny_scan_with(&format!("{LOGIC}{block}"), FFI, &STDIO_OUTPUT_FNS);
        assert!(
            violations
                .iter()
                .any(|v| v.starts_with("src/logic.rs: foreign `extern")),
            "{violations:?}"
        );
    }

    /// A unit that calls other pieces may declare their functions, and
    /// only theirs (docs/BEYOND-LEAVES-DESIGN.md §3).
    #[test]
    fn callee_externs_are_allowed_and_nothing_else() {
        let callees = ["_LZG_CalcChecksum"];
        let block =
            "extern \"C\" {\n    fn _LZG_CalcChecksum(data: *const u8, size: u32) -> u32;\n}\n";
        let ffi = format!("{FFI}{block}");
        assert!(deny_scan(LOGIC, &ffi)
            .iter()
            .any(|v| v.contains("foreign `extern { … }` block — declaring or calling C")));
        assert_eq!(
            deny_scan_allowing(LOGIC, &ffi, &[], &callees),
            Vec::<String>::new()
        );
        // A function of no piece it calls: refused, by name.
        let stray =
            "extern \"C\" {\n    fn _LZG_CalcChecksum(data: *const u8, size: u32) -> u32;\n    \
                     fn system(c: *const u8) -> i32;\n}\n";
        let violations = deny_scan_allowing(LOGIC, &format!("{FFI}{stray}"), &[], &callees);
        assert_eq!(
            violations,
            [
                "src/ffi.rs: foreign `extern { … }` block declaring system, which is not a \
              function of a piece this unit calls — such a block may declare only `fn`s of those \
              pieces (_LZG_CalcChecksum)"
            ],
        );
        // A static is refused as written; the stdio functions stay allowed
        // beside the callees for a unit that prints.
        let violations = deny_scan_allowing(
            LOGIC,
            &format!("{FFI}extern \"C\" {{ static TABLE: u8; fn putchar(c: i32) -> i32; }}\n"),
            &STDIO_OUTPUT_FNS,
            &callees,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(
            violations[0].contains("declaring staticTABLE:u8, which")
                && violations[0].ends_with(
                    "or the C stdio output functions (printf, puts, putchar, fputs, fputc, putc, \
                     fwrite, fprintf, vprintf)"
                ),
            "{violations:?}"
        );
        // logic.rs may never hold one.
        let violations = deny_scan_allowing(&format!("{LOGIC}{block}"), FFI, &[], &callees);
        assert!(
            violations
                .iter()
                .any(|v| v.starts_with("src/logic.rs: foreign `extern")),
            "{violations:?}"
        );
    }

    /// A unit whose C uses a variable of another piece may declare it as a
    /// foreign `static` (or `static mut`), and only it; any other foreign
    /// static stays refused, and the refusal names the variables allowed.
    /// With no variables the rule is what it was, byte for byte.
    #[test]
    fn variables_of_other_pieces_may_be_declared_and_nothing_else() {
        let vars = ["DEFAULT_MEM_ALLOCATOR", "cmark_strbuf__initbuf"];
        let block = "extern \"C\" {\n    pub static mut DEFAULT_MEM_ALLOCATOR: CMarkMem;\n    \
                     static cmark_strbuf__initbuf: [u8; 1];\n}\n";
        let ffi = format!("{FFI}{block}");
        assert_eq!(
            deny_scan_naming(LOGIC, &ffi, &[], &[], &vars, false),
            Vec::<String>::new()
        );
        // Without the variables: today's refusal, unchanged.
        assert_eq!(
            deny_scan_naming(LOGIC, &ffi, &[], &[], &[], false),
            deny_scan(LOGIC, &ffi)
        );
        // Beside the functions its Rust may name, in one block.
        let both = format!(
            "{FFI}extern \"C\" {{\n    fn _scan_at(f: ScanFn, c: *mut u8, n: usize) -> usize;\n    \
             fn _scan_scheme(p: *const u8) -> usize;\n    \
             pub static mut DEFAULT_MEM_ALLOCATOR: CMarkMem;\n}}\n"
        );
        assert_eq!(
            deny_scan_naming(
                LOGIC,
                &both,
                &[],
                &["_scan_at", "_scan_scheme"],
                &vars,
                false
            ),
            Vec::<String>::new()
        );
        // Another static: refused, the allowed variables named.
        let stray = format!("{FFI}extern \"C\" {{ static mut other_table: [i32; 4]; }}\n");
        assert_eq!(
            deny_scan_naming(LOGIC, &stray, &[], &[], &vars, false),
            [
                "src/ffi.rs: foreign `extern { … }` block declaring staticmutother_table:[i32;4], \
                 which is not a variable of another piece this unit's C uses — such a block may \
                 declare only `static` items of those variables (DEFAULT_MEM_ALLOCATOR, \
                 cmark_strbuf__initbuf)"
            ]
        );
        let stray = format!(
            "{FFI}extern \"C\" {{ fn _scan_at() -> usize; static mut other: u8; fn system(); }}\n"
        );
        assert_eq!(
            deny_scan_naming(LOGIC, &stray, &[], &["_scan_at"], &vars, false),
            [
                "src/ffi.rs: foreign `extern { … }` block declaring staticmutother:u8, system, \
                 which is not a function of a piece this unit calls — such a block may declare \
                 only `fn`s of those pieces (_scan_at) or `static` items of the variables of \
                 other pieces its C uses (DEFAULT_MEM_ALLOCATOR, cmark_strbuf__initbuf)"
            ]
        );
        // A name of the list as a function is no function it may call.
        let as_fn = format!("{FFI}extern \"C\" {{ fn DEFAULT_MEM_ALLOCATOR(); }}\n");
        assert_eq!(
            deny_scan_naming(LOGIC, &as_fn, &[], &[], &vars, false).len(),
            1
        );
        // logic.rs may never hold one.
        let violations = deny_scan_naming(&format!("{LOGIC}{block}"), FFI, &[], &[], &vars, false);
        assert!(
            violations
                .iter()
                .any(|v| v.starts_with("src/logic.rs: foreign `extern")),
            "{violations:?}"
        );
    }

    #[test]
    fn extern_fn_definitions_and_extern_crate_are_not_foreign_blocks() {
        assert!(!has_foreign_extern_block("pubunsafeextern\"C\"fnf(){}"));
        assert!(!has_foreign_extern_block("pubexternfnf(){}"));
        assert!(!has_foreign_extern_block("externcratecore;"));
        assert!(!has_foreign_extern_block("typeF=extern\"C\"fn(i32)->i32;"));
        assert!(has_foreign_extern_block(
            "extern\"C\"fnf(){}extern\"C\"{fng();}"
        ));
        assert!(!has_foreign_extern_block("extern\"C"));
    }

    /// The words a hit on Rust's allocator says, for `token` in `path`.
    fn refused(path: &str, token: &str) -> String {
        format!(
            "{path}: `{token}` — this unit reaches C's allocator through crate::cmem only \
             (cmem::resize_raw for a pointer the caller hands in to be resized, cmem::Released \
             for one to be freed)"
        )
    }

    /// Each path into Rust's allocator in each file is one hit, in the deny
    /// scan's words, with whitespace around `::` read through.
    #[test]
    fn each_path_into_rusts_allocator_is_refused_in_each_file() {
        for token in RUST_ALLOCATOR_PATHS {
            let code = format!("use {token}::Layout;\n");
            assert_eq!(
                rust_allocator_hits(&format!("{code}{LOGIC}"), FFI),
                [refused(LOGIC_PATH, token)]
            );
            assert_eq!(
                rust_allocator_hits(LOGIC, &format!("{FFI}{code}")),
                [refused(FFI_PATH, token)]
            );
            let spaced = token.replace("::", " ::\n    ");
            assert_eq!(
                rust_allocator_hits(LOGIC, &format!("{FFI}fn f() {{ {spaced}::dealloc }}\n")),
                [refused(FFI_PATH, token)],
                "{spaced}"
            );
        }
        // Both files, one hit each, the first path in the file named.
        let both = "fn f() { std::alloc::System; core::alloc::Layout::new::<u8>(); }\n";
        assert_eq!(
            rust_allocator_hits(both, both),
            [
                refused(LOGIC_PATH, "std::alloc"),
                refused(FFI_PATH, "std::alloc")
            ]
        );
        // What the cmark answer of 2026-12-15 wrote: one hit for the file.
        let cmark = "let layout = std::alloc::Layout::from_size_align_unchecked(1, 1);\n\
                     std::alloc::GlobalAlloc::realloc(&std::alloc::System, p, layout, n)\n";
        assert_eq!(
            rust_allocator_hits(LOGIC, cmark),
            [refused(FFI_PATH, "std::alloc")]
        );
        // A path from the root, and one after a keyword.
        assert_eq!(
            rust_allocator_hits(LOGIC, "use ::core::alloc::Layout;"),
            [refused(FFI_PATH, "core::alloc")]
        );
        assert_eq!(
            rust_allocator_hits(LOGIC, "fn f() { return alloc::alloc::alloc(l); }"),
            [refused(FFI_PATH, "alloc::alloc")]
        );
    }

    /// A grouped import is the path it stands for: an item named exactly
    /// `alloc` in the group of a `use` from `std`, `core` or `alloc`, at
    /// any place in it and nested or not, with or without a leading `::`.
    #[test]
    fn a_grouped_import_of_rusts_allocator_is_refused() {
        for (text, path) in [
            (
                "use std::{alloc::{GlobalAlloc, Layout, System}, ffi::c_void};",
                "std::alloc",
            ),
            (
                "use std::{ffi::c_void, alloc::{Layout, System}};",
                "std::alloc",
            ),
            ("use std::{alloc};", "std::alloc"),
            ("use std::{ffi::c_void, alloc};", "std::alloc"),
            ("use std::{alloc as a, ffi::c_void};", "std::alloc"),
            ("use core::{alloc::Layout};", "core::alloc"),
            ("use ::core::{ptr, alloc::Layout};", "core::alloc"),
            ("use alloc::{alloc::Layout, vec::Vec};", "alloc::alloc"),
            (
                "pub use std :: {\n    ffi::c_void,\n    alloc :: {\n        System,\n    },\n};",
                "std::alloc",
            ),
            (
                "// use std::alloc::System;\nuse std::{ffi::c_void, alloc::System};",
                "std::alloc",
            ),
        ] {
            assert_eq!(
                rust_allocator_hits(LOGIC, &format!("{text}\n{FFI}")),
                [refused(FFI_PATH, path)],
                "{text}"
            );
        }
        // What the cmark answer of 2026-12-15 has at its top.
        let cmark = "use crate::cmem;\nuse std::alloc::{GlobalAlloc, Layout, System};\n";
        assert_eq!(
            rust_allocator_hits(LOGIC, cmark),
            [refused(FFI_PATH, "std::alloc")]
        );
        for text in [
            "use std::{collections::HashMap, ffi::c_void};",
            "use std::{vec::Vec};",
            "use std::{allocator::A, alloc_like, allocx::{B}};",
            "use std::{io::{alloc}, ffi::c_void};",
            "use crate::{alloc::X};",
            "use mystd::{alloc::X};",
            "use std::{ffi::c_void}; fn f() { let alloc = 1; }",
            "// use std::{alloc::System};\nuse std::{ffi::c_void};",
            "const S: &str = \"use std::{alloc::System};\";",
        ] {
            assert!(rust_allocator_hits(text, text).is_empty(), "{text}");
        }
    }

    /// Only code counts: a comment or a string names them freely. And
    /// nothing else is a hit: another path of the `alloc` crate, a local
    /// named `alloc`, a longer name, the harness's own module.
    #[test]
    fn comments_strings_and_other_names_are_no_allocator_hit() {
        for token in RUST_ALLOCATOR_PATHS {
            for text in [
                format!("// never {token}\n{FFI}"),
                format!("/* {token} */\n{FFI}"),
                format!("/// {token}\n{FFI}"),
                format!("{FFI}const S: &str = \"{token}\";\n"),
                format!("{FFI}const R: &str = r#\"{token}\"#;\n"),
                format!("{FFI}const B: &[u8] = b\"{token}\";\n"),
            ] {
                assert!(rust_allocator_hits(&text, &text).is_empty(), "{text}");
            }
        }
        for text in [
            "extern crate alloc;\nuse alloc::vec::Vec;\n",
            "fn f() { let alloc = cmem::Allocator::C; let _ = alloc.is_c(); }\n",
            "fn f(alloc: Allocator) -> bool { alloc.is_c() }\n",
            "use crate::cmem::{self, Allocator};\nfn f() { cmem::resize_raw(p, 1); }\n",
            "fn f() { mystd::alloc(); my_core::alloc::x(); cmem::alloc::alloc(); }\n",
            "fn f() { std::allocator(); }\n",
            "use std::collections::HashMap;\n",
        ] {
            assert!(rust_allocator_hits(text, text).is_empty(), "{text}");
        }
    }

    /// `std::process::abort` passes for every piece, in either file, spelled
    /// as a full path call, a `use` of it or a group of nothing but it. The
    /// rest of `std::process` is refused as before, with the same words: the
    /// module itself, another item, a group holding one.
    #[test]
    fn std_process_abort_passes_and_the_rest_of_std_process_is_refused() {
        let refused = |path: &str| format!("{path}: `std::process` — no process control");
        for snippet in [
            "pub fn stop() -> ! { std::process::abort() }",
            "pub fn stop() -> ! { ::std::process::abort () }",
            "use std::process::abort;\npub fn stop() -> ! { abort() }",
            "use std::process::{abort};\npub fn stop() -> ! { abort() }",
            "use std::process::{ abort, };\npub fn stop() -> ! { abort() }",
            "use std::process::abort as die;\npub fn stop() -> ! { die() }",
            "use std::process::{abort as die};\npub fn stop() -> ! { die() }",
        ] {
            let logic = format!("{LOGIC}{snippet}\n");
            assert_eq!(deny_scan(&logic, FFI), Vec::<String>::new(), "{snippet}");
            let ffi = format!("{FFI}{snippet}\n");
            assert_eq!(deny_scan(LOGIC, &ffi), Vec::<String>::new(), "{snippet}");
            // A unit with the file grant and the program's start alike.
            assert_eq!(
                deny_scan_granting(&logic, &ffi, &[], &[], true),
                Vec::<String>::new(),
                "{snippet}"
            );
            assert_eq!(
                deny_scan_program(&logic, &ffi, &[], &[]),
                Vec::<String>::new(),
                "{snippet}"
            );
        }
        for snippet in [
            "std::process::exit(0);",
            "use std::process;",
            "use std::process::{abort, exit};",
            "use std::process::{self, abort};",
            "use std::process::{abort, Command};",
            "use std::process::*;",
            "let _ = std::process::Command::new(\"sh\");",
            "std::process::abort(); std::process::id();",
        ] {
            let logic = format!("{LOGIC}{snippet}\n");
            assert_eq!(deny_scan(&logic, FFI), [refused(LOGIC_PATH)], "{snippet}");
            let ffi = format!("{FFI}{snippet}\n");
            assert_eq!(deny_scan(LOGIC, &ffi), [refused(FFI_PATH)], "{snippet}");
        }
    }

    /// The program's start may call `std::process::exit` and
    /// `std::process::abort`, in the same spellings; nothing else of
    /// `std::process`, refused in its own words as before.
    #[test]
    fn the_program_start_may_call_exit_and_abort_of_std_process() {
        for snippet in [
            "std::process::exit(2); std::process::abort();",
            "use std::process::{exit, abort};",
            "use std::process::exit;\nuse std::process::abort;",
        ] {
            let ffi = format!("{FFI}{snippet}\n");
            assert_eq!(
                deny_scan_program(LOGIC, &ffi, &[], &[]),
                Vec::<String>::new(),
                "{snippet}"
            );
        }
        for snippet in [
            "use std::process::{exit, Command};",
            "let _ = std::process::id();",
        ] {
            let ffi = format!("{FFI}{snippet}\n");
            assert_eq!(
                deny_scan_program(LOGIC, &ffi, &[], &[]),
                [
                    "src/ffi.rs: `std::process` — no process control (of it only \
                  `std::process::exit`, where the C calls exit)"
                ],
                "{snippet}"
            );
        }
    }

    /// A try asked before the system prompt allowed `std::process::abort`
    /// is screened as it was: `abort` refused, and the program's start
    /// allowed only `std::process::exit` written out in full.
    #[test]
    fn without_the_abort_exception_the_screen_is_what_it_was() {
        let ffi = format!("{FFI}pub fn stop() -> ! {{ std::process::abort() }}\n");
        assert_eq!(
            deny_scan_rules(LOGIC, &ffi, &[], &[], &[], false, false, false),
            ["src/ffi.rs: `std::process` — no process control"]
        );
        let program = |ffi: &str| deny_scan_rules(LOGIC, ffi, &[], &[], &[], false, true, false);
        assert_eq!(
            program(&format!("{FFI}std::process::exit(1);\n")),
            Vec::<String>::new()
        );
        for snippet in ["std::process::abort();", "use std::process::{exit};"] {
            assert_eq!(
                program(&format!("{FFI}{snippet}\n")),
                [
                    "src/ffi.rs: `std::process` — no process control (of it only \
                  `std::process::exit`, where the C calls exit)"
                ],
                "{snippet}"
            );
        }
    }

    /// zstd's u-zstd_common (2026-12-19): a comment on a declaration inside
    /// a foreign block got the whole answer refused, because the block was
    /// read with its white space removed, so a `//` comment ran on into the
    /// declaration after it. The block is read as the compiler reads it:
    /// line, doc, block and nested block comments before and between the
    /// declarations are no part of them. A declaration that is not allowed
    /// is still refused after a comment, after a comment that only looks
    /// closed to a naive reader, and after an attribute whose string holds
    /// `//`; what is all comment to the compiler declares nothing.
    #[test]
    fn comments_inside_a_foreign_block_are_no_part_of_a_declaration() {
        let callees = ["ERR_getErrorString", "mix"];
        let scan = |block: &str| {
            deny_scan_naming(LOGIC, &format!("{FFI}{block}"), &[], &callees, &[], false)
        };
        for block in [
            "extern \"C\" {\n    /// const char* ERR_getErrorString(ERR_enum code)  (error_private.c)\n    \
             fn ERR_getErrorString(code: c_uint) -> *const c_char;\n}\n",
            "extern \"C\" {\n    // the error text\n    fn ERR_getErrorString(code: c_uint) -> \
             *const c_char; // (error_private.c)\n    // the mixer\n    fn mix(a: i32) -> i32;\n}\n",
            "extern \"C\" {\n    /* the error text */ fn ERR_getErrorString(code: c_uint) -> \
             *const c_char;\n    /** the mixer */\n    fn mix(a: i32) -> i32;\n}\n",
            "extern \"C\" {\n    /* outer /* inner */ still a comment; fn system(); */\n    \
             fn mix(a: i32) -> i32;\n}\n",
            "extern \"C\" {\n    fn mix(a: i32) -> i32; /* /* */ fn system(); */\n}\n",
            "extern \"C\" {\n    #[allow(dead_code)] // unused here\n    fn mix(a: i32) -> i32;\n}\n",
        ] {
            assert_eq!(scan(block), Vec::<String>::new(), "{block}");
        }
        let refused = |block: &str| {
            let hits = scan(block);
            assert!(
                hits.iter()
                    .any(|h| h.starts_with("src/ffi.rs: foreign `extern { … }` block")),
                "{block}: {hits:?}"
            );
            hits
        };
        // After a line comment, and after a closed block comment.
        assert_eq!(
            refused("extern \"C\" {\n    // the system\n    fn system(c: *const u8) -> i32;\n}\n"),
            [
                "src/ffi.rs: foreign `extern { … }` block declaring system, which is not a \
                 function of a piece this unit calls — such a block may declare only `fn`s of \
                 those pieces (ERR_getErrorString, mix)"
            ]
        );
        refused("extern \"C\" {\n    /* */ fn system();\n}\n");
        // `/* /* */` is still open: only the second `*/` closes it.
        refused("extern \"C\" {\n    /* /* */ */ fn system();\n}\n");
        // A `//` inside an attribute's string is no comment.
        refused(
            "extern \"C\" {\n    #[doc = \"//\"] fn system();\n    fn mix(a: i32) -> i32;\n}\n",
        );
        refused("extern \"C\" {\n    #[link_name = \"mix\"] /* \"*/ fn system(); // \" */\n}\n");
        // A raw string and a character literal are no comment either.
        refused("extern \"C\" {\n    #[doc = r#\"/*\"#] fn system();\n}\n");
        refused("extern \"C\" {\n    #[doc = '/'] fn system();\n}\n");
        // Text that cannot be read with certainty (a comment never closed)
        // is read as it is: refused as before.
        refused("extern \"C\" {\n    fn mix(a: i32) -> i32; /* never closed\n}\n");
        // The words refused everywhere are still looked for in comments.
        assert!(
            scan("extern \"C\" {\n    // see std::process\n    fn mix(a: i32) -> i32;\n}\n")
                .iter()
                .any(|h| h.contains("`std::process`"))
        );
    }

    /// The comment reader, on its own: comments become one blank each;
    /// strings, raw strings, byte strings, characters and lifetimes are
    /// read past whatever they hold; anything never closed gives nothing.
    #[test]
    fn comments_are_read_as_the_compiler_reads_them() {
        assert_eq!(
            without_comments("a // x\nb /* y /* z */ w */ c").as_deref(),
            Some("a  \nb   c")
        );
        assert_eq!(
            without_comments("\"//\" r#\"/*\"# b\"/*\" '\"' '\\'' 'a /* c */").as_deref(),
            Some("\"//\" r#\"/*\"# b\"/*\" '\"' '\\'' 'a  ")
        );
        assert_eq!(
            without_comments("br\"/*\" ret /**/x").as_deref(),
            Some("br\"/*\" ret  x")
        );
        assert_eq!(
            without_comments("fn é() { '日'; } // ü").as_deref(),
            Some("fn é() { '日'; }  ")
        );
        for open in ["/* a", "/* /* */", "\"abc", "r#\"abc\"", "'\\"] {
            assert_eq!(without_comments(open), None, "{open}");
        }
    }

    /// The hits of `[LAYOUTS]`'s rule on one file's text (`logic.rs`), the
    /// listed names being `Pair`, `Big` and `FILE_t`.
    fn layout_rule(logic: &str) -> Vec<String> {
        let listed = ["Pair", "Big", "FILE_t"].map(String::from);
        let hits = layout_hits(logic, "", &listed);
        assert_eq!(
            layout_hits("", logic, &listed),
            hits.iter()
                .map(|h| h.replace("src/logic.rs", "src/ffi.rs"))
                .collect::<Vec<_>>(),
            "both files are read alike"
        );
        hits
    }

    #[test]
    fn a_mirror_without_its_layout_line_is_refused_with_what_to_add() {
        // A type with a listed name: the very line.
        let hits = layout_rule("#[repr(C)]\npub struct Pair { pub len: u32, data: *mut u8 }\n");
        assert_eq!(
            hits,
            [
                "src/logic.rs: `Pair` is `#[repr(C)]` and has no layout line — add after it \
                 `crate::layout::check!(Pair { len, data });`"
            ]
        );
        // One with a name of its own: both forms.
        let hits = layout_rule(
            "#[derive(Clone, Copy)]\n#[repr(C, align(8))]\npub(crate) union Mine { a: u32 }\n",
        );
        assert_eq!(hits.len(), 1);
        for words in [
            "`Mine` is `#[repr(C)]` and has no layout line",
            "`crate::layout::check!(Mine as C_NAME { … });`",
            "`crate::layout::not_listed!(Mine);`",
        ] {
            assert!(hits[0].contains(words), "{hits:?}");
        }
        // A line in a comment or a string is no line.
        for hidden in [
            "// crate::layout::check!(Pair { len });",
            "const S: &str = \"crate::layout::check!(Pair { len });\";",
        ] {
            let text = format!("#[repr(C)] struct Pair {{ len: u32 }}\n{hidden}\n");
            assert_eq!(layout_rule(&text).len(), 1, "{hidden}");
        }
        // Nor one in the other file: the type is this file's.
        let listed = ["Pair".to_string()];
        let line = "crate::layout::check!(Pair { len });";
        assert_eq!(
            layout_hits("#[repr(C)] struct Pair { len: u32 }", line, &listed).len(),
            1
        );
        // The list of a reply that has none at all is cut.
        let many: String = (0..20)
            .map(|i| format!("#[repr(C)] struct T{i} {{ a: u8 }}\n"))
            .collect();
        let hits = layout_rule(&many);
        assert_eq!(hits.len(), 13);
        assert_eq!(hits[12], "src/logic.rs: 8 more of the same");
    }

    #[test]
    fn a_mirror_with_its_layout_line_passes() {
        for text in [
            "",
            "struct Plain { a: u32 }\n#[repr(u8)] enum E { A }\n#[repr(C)] enum F { A }\n",
            "#[repr(C)] pub struct Pair { pub len: u32, data: *mut u8 }\n\
             crate::layout::check!(Pair { len, data });\n",
            // Renamed fields, a path into a field, padding, any order.
            "crate::layout::check!(Mine as Pair { count: len, part.first: data, });\n\
             #[repr(C)]\nstruct Mine { count: u32, _pad: [u8; 4], part: Part }\n\
             #[repr(C)] struct Part { first: *const u8 }\n\
             crate::layout::not_listed!(Part);\n",
            "use crate::layout::check;\n#[repr(C)] struct Early<'a> where u8: Copy { len: &'a u32 }\n\
             check!(Early as prefix of Big { len });\n",
            "#[repr(C, align(8))] struct Block { _bytes: [u8; 64] }\n\
             crate::layout::check!(Block as FILE_t {});\n",
            // A pointer to a function, an attribute on a field, a raw name.
            "#[repr(C)] struct Pair { #[allow(dead_code)] r#type: u32, \
             f: Option<unsafe extern \"C\" fn(a: u32, b: u8) -> u8>, pub(crate) c: [u8; 4] }\n\
             crate::layout::check!(Pair { r#type, f, c });\n",
            "#[repr(C)] struct One(u32);\ncrate::layout::not_listed!(One);\n",
            "#[repr(C)] pub struct Opaque;\ncrate::layout::not_listed!(Opaque);\n",
        ] {
            assert_eq!(layout_rule(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn a_layout_line_that_leaves_something_out_is_refused() {
        let hit = |text: &str, words: &str| {
            let hits = layout_rule(text);
            assert!(hits.len() == 1 && hits[0].contains(words), "{hits:?}");
        };
        hit(
            "#[repr(C)] struct Mine { a: u32, b: u32, _c: u8, d: u8 }\n\
             crate::layout::check!(Mine as Pair { a });\n",
            "the layout line of `Mine` leaves out `b`, `d`",
        );
        hit(
            "#[repr(C)] struct Pair { a: u32 }\ncrate::layout::not_listed!(Pair);\n",
            "Pair is listed under [LAYOUTS]: use `crate::layout::check!(Pair { … });`",
        );
        hit(
            "#[repr(C)] struct Mine(u32, u32);\ncrate::layout::check!(Mine as Pair {});\n",
            "several fields and no names for them",
        );
        hit(
            "macro_rules! t { ($n:ident) => { #[repr(C)] struct $n { a: u32 } } }\n",
            "whose name a macro supplies",
        );
        hit("mod layout { }\n", "the harness owns src/layout.rs");
        assert_eq!(
            layout_rule("mod layouts {}\nuse crate::layout;\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_reply_with_the_harness_s_layout_files_is_seen() {
        let block = |path: &str| format!("### `{path}`\n\n```rust\nfn f() {{}}\n```\n");
        assert!(emits_layout_or_lib_file(&block("src/layout.rs")));
        assert!(emits_layout_or_lib_file(&block("src/lib.rs")));
        assert!(!emits_layout_or_lib_file(&block("src/logic.rs")));
    }
}
