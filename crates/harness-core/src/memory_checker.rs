//! The judge's builds with the memory checker (AddressSanitizer and
//! UndefinedBehaviorSanitizer), as far as the project's C and its
//! `harness.toml` have a say in them.
//!
//! A C program can know that it is built with the checker, and do something
//! else then: zstd puts 128 spare bytes on each side of every block of its
//! working memory, and marks memory off-limits through the checker's own
//! interface. The judge's checked builds are then of another program than
//! the one the Rust replaces, and on the zstd run of 2026-12-21 three Rust
//! answers were paid for that no judge could accept. Two things follow:
//!
//! - [`Switches`]: names the person gives to the checked builds, and to no
//!   other build (`[oracle] memory_checker_defines`), which is how such C is
//!   told to stay the same program;
//! - [`Notice`]: what `harness plan` says of C that names the checker,
//!   where, and the switch it seems to offer. It is read from the text, so
//!   it says "seems", and the harness never sets a switch by itself.

use crate::c_code::{self, Kind};
use crate::config::{Form, TargetConfig};
use crate::plan::{Plan, Unit};
use crate::{Facts, TargetContext};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The key of `[oracle]` that holds the switches.
pub const SETTING: &str = "memory_checker_defines";

/// Most switches one project may give.
const MAX_SWITCHES: usize = 32;
/// Most characters of one switch.
const MAX_SWITCH_CHARS: usize = 200;

/// How a verdict's `inputs.toolchain` entry begins that says which switches
/// the checked builds were given. A verdict made without any holds none.
pub const SWITCHES_ENTRY_PREFIX: &str = "memory checker: built with ";

/// The `inputs.toolchain` entry of a test program's check that also held
/// what the C prints with the memory checker on to what it prints without
/// (since 2026-12-22); followed by the switches, when there were any
/// ([`Switches::compared_entry`]).
pub const COMPARED_ENTRY: &str = "memory checker: prints compared with the plain build";

/// `[oracle] memory_checker_defines`: what every build the judge makes with
/// the memory checker is given as `-D`, sorted, each once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Switches(Vec<String>);

impl Switches {
    /// The setting of `config`. `Err` is one sentence that says what is
    /// allowed; [`TargetConfig::load`] refuses such a file.
    pub fn of(config: &TargetConfig) -> Result<Switches, String> {
        let Some(value) = config.oracle.get(SETTING) else {
            return Ok(Switches::default());
        };
        let list: Option<Vec<&str>> = value
            .as_array()
            .and_then(|a| a.iter().map(toml::Value::as_str).collect());
        let Some(list) = list else {
            return Err(format!(
                "[oracle] {SETTING} must be a list of names in quotes, like \
                 {SETTING} = [\"NO_POISON\"]"
            ));
        };
        if list.len() > MAX_SWITCHES {
            return Err(format!(
                "[oracle] {SETTING} holds {} names; at most {MAX_SWITCHES} are allowed",
                list.len()
            ));
        }
        let mut switches: Vec<String> = Vec::new();
        for given in list {
            check_switch(given)?;
            let name = name_of(given);
            if let Some(other) = switches.iter().find(|s| name_of(s) == name && *s != given) {
                return Err(format!(
                    "[oracle] {SETTING} gives {name} twice, as `{other}` and as `{given}`; keep \
                     one"
                ));
            }
            switches.push(given.to_string());
        }
        switches.sort();
        switches.dedup();
        Ok(Switches(switches))
    }

    /// None are given.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The compiler's arguments for them.
    pub fn flags(&self) -> impl Iterator<Item = String> + '_ {
        self.0.iter().map(|s| format!("-D{s}"))
    }

    /// `A, B=1`.
    pub fn words(&self) -> String {
        self.0.join(", ")
    }

    /// The entry a verdict made with them carries; `None` without any, so a
    /// verdict of a project that gives none keeps its bytes.
    pub fn entry(&self) -> Option<String> {
        (!self.is_empty()).then(|| format!("{SWITCHES_ENTRY_PREFIX}{}", self.words()))
    }

    /// Whether a test program's check that recorded `toolchain` held the
    /// checked build to the plain one, under these very switches.
    pub fn compared(&self, toolchain: &[String]) -> bool {
        toolchain.contains(&self.compared_entry())
    }

    /// The entry the check of a test program carries when it held the
    /// checked build's print to the plain build's ([`COMPARED_ENTRY`]).
    pub fn compared_entry(&self) -> String {
        if self.is_empty() {
            COMPARED_ENTRY.to_string()
        } else {
            format!("{COMPARED_ENTRY}, built with {}", self.words())
        }
    }
}

/// The name of a switch `NAME` or `NAME=<integer>`.
fn name_of(switch: &str) -> &str {
    switch.split_once('=').map_or(switch, |(name, _)| name)
}

/// A switch is `NAME` or `NAME=<integer>`, so that nothing else can be
/// passed to the compiler through it: no option, no file, no other name for
/// a function. Nor may it be `NDEBUG`, which turns the C's own assertions
/// off, or a name that belongs to the compiler and the C library (it begins
/// with an underscore; the checker's own do).
fn check_switch(given: &str) -> Result<(), String> {
    let (name, value) = match given.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (given, None),
    };
    let integer = |v: &str| {
        let digits = v.strip_prefix('-').unwrap_or(v);
        let hex = digits
            .strip_prefix("0x")
            .or_else(|| digits.strip_prefix("0X"));
        match hex {
            Some(hex) => !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            None => !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
        }
    };
    let why = if given.len() > MAX_SWITCH_CHARS
        || !crate::config::flags::is_identifier(name)
        || !value.is_none_or(integer)
    {
        "which is not one it takes: write a C name alone, like \"NO_POISON\", or a C name and a \
         whole number, like \"NO_POISON=1\" (letters, digits and _, no digit first; no compiler \
         option, no other value)"
    } else if name == NO_ASSERTIONS {
        "which it does not take: that name turns the C's own assertions off, and it would do so in \
         the builds with the memory checker alone; leave it out"
    } else if name.starts_with('_') {
        "which it does not take: a name that begins with an underscore belongs to the compiler and \
         the C library, the memory checker's own names among them; use a name the project's C \
         asks for, or leave it out"
    } else {
        return Ok(());
    };
    Err(format!(
        "[oracle] {SETTING} holds `{}`, {why}",
        crate::text::safe_line(given)
            .chars()
            .take(80)
            .collect::<String>()
    ))
}

/// The name that turns C's `assert` off.
const NO_ASSERTIONS: &str = "NDEBUG";

/// Whether the switches a verdict was made under are not today's: its
/// checked builds were of C built otherwise.
pub fn switches_changed(toolchain: &[String], now: &Switches) -> bool {
    let recorded = toolchain
        .iter()
        .find(|t| t.starts_with(SWITCHES_ENTRY_PREFIX));
    recorded != now.entry().as_ref()
}

/// [`Switches::compared_entry`] of the switches a verdict that recorded
/// `toolchain` was made under.
pub(crate) fn as_compared(toolchain: &[String]) -> String {
    (toolchain.iter())
        .find_map(|t| t.strip_prefix(SWITCHES_ENTRY_PREFIX))
        .map_or_else(
            || COMPARED_ENTRY.to_string(),
            |words| format!("{COMPARED_ENTRY}, built with {words}"),
        )
}

/// Whether a test program's check that recorded `toolchain` held the checked
/// build to the plain one, under whatever switches.
pub fn was_compared(toolchain: &[String]) -> bool {
    toolchain.iter().any(|t| t.starts_with(COMPARED_ENTRY))
}

/// The project's `harness.toml` that holds the settings, as the person finds
/// it from the project's root.
pub fn config_rel(ctx: &TargetContext) -> String {
    match ctx.tool {
        Some(_) => format!("{}/{}", ctx.ledger_rel(), crate::config::CONFIG_FILE),
        None => crate::config::CONFIG_FILE.to_string(),
    }
}

// ---------- C that names the checker ----------

/// Which checker a name is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Of {
    /// One the judge builds with (addresses, undefined behaviour), or every
    /// one of them.
    Judges,
    /// Another (uninitialized memory, threads): the judge never builds with
    /// it.
    Another,
}

/// The names of the checkers' own interface, each by how it begins.
const INTERFACE: [(&str, Of); 8] = [
    ("__asan_", Of::Judges),
    ("__lsan_", Of::Judges),
    ("__ubsan_", Of::Judges),
    ("__sanitizer_", Of::Judges),
    ("ASAN_POISON_MEMORY_REGION", Of::Judges),
    ("ASAN_UNPOISON_MEMORY_REGION", Of::Judges),
    ("__msan_", Of::Another),
    ("__tsan_", Of::Another),
];

/// The names a compiler answers with when asked whether a checker is on:
/// gcc's own, and the words of `__has_feature(…)`.
const ASKED: [(&str, Of); 6] = [
    ("__SANITIZE_ADDRESS__", Of::Judges),
    ("address_sanitizer", Of::Judges),
    ("undefined_behavior_sanitizer", Of::Judges),
    ("leak_sanitizer", Of::Judges),
    ("memory_sanitizer", Of::Another),
    ("thread_sanitizer", Of::Another),
];

/// A line of C that names the checker, or a name the C defines from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The project's file, repo-relative (the file a part was cut from).
    pub file: String,
    /// The line, from 1.
    pub line: u32,
}

/// A name an `#if` line asks not to be defined, with that line. On the
/// checker's own line it is what the C seems to offer to stay the same
/// program under the checker; on a line around it, it may be such a switch,
/// and it may be something else, such as the name of a platform (`WIN32`),
/// as a second name on the checker's own line may be too. So the line is
/// always shown with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The name.
    pub name: String,
    /// The first line that asks for it.
    pub at: Place,
    /// That line, as the C has it, safe to show.
    pub text: String,
}

impl Asked {
    /// "`#if A && !defined(B)` (src/a.h line 8)".
    fn shown(&self) -> String {
        format!(
            "`{}` ({} line {})",
            self.text,
            crate::text::safe_line(&self.at.file),
            self.at.line
        )
    }
}

/// C that names the memory checker's interface.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notice {
    /// Where: the files that do something with it first, then the most
    /// lines first.
    pub places: Vec<Place>,
    /// The pieces that read a file with one that does more than ask or
    /// declare (every piece that reads one, when none does), in the plan's
    /// order.
    pub pieces: Vec<String>,
    /// `pieces` read C that seems to do more than ask or declare.
    pub seems_to_do: bool,
    /// The switches it seems to offer, on the very `#if` lines that ask for
    /// the checker.
    pub offered: Vec<Asked>,
    /// When it offers none there: the names the lines around ask for.
    pub around: Vec<Asked>,
    /// Every line is about a checker the judge does not build with.
    pub another_only: bool,
}

/// One line that names a checker.
struct Hit {
    line: u32,
    of: Of,
    /// It does more than ask or declare: it stands in a function's body, or
    /// what its `#if` lets in or leaves out holds one, a type or a table.
    does: bool,
}

/// One file read for the checker's names.
#[derive(Default)]
struct Read {
    hits: Vec<Hit>,
    /// Names its `#if` lines hold as switched off by.
    guards: Vec<Guard>,
    /// What it `#define`s where the checker is on (or off, in the same
    /// chain): the project's own names for it.
    derived: BTreeMap<String, Of>,
    /// Everything it `#define`s, with the first line that does.
    defined: BTreeMap<String, u32>,
}

/// A name an `#if` line asks not to be defined.
#[derive(Clone)]
struct Guard {
    name: String,
    line: u32,
    /// The line, on one line and cut short.
    text: String,
    /// That very line names the checker too.
    names_the_checker: bool,
}

/// One open `#if`: what its conditions so far name, and the names they ask
/// not to be defined.
#[derive(Default, Clone)]
struct Open {
    of: Option<Of>,
    guards: Vec<Guard>,
    /// The hits of its own `#if` and `#elif` lines, by their place in the
    /// list.
    hits: Vec<usize>,
    /// It holds a `{`.
    braces: bool,
}

/// The checker `name` stands for: the interface's, a compiler's answer, or
/// one of the project's own names for it (`own`).
fn checker_of(name: &str, own: &BTreeMap<String, Of>) -> Option<Of> {
    INTERFACE
        .iter()
        .find(|(p, _)| name.starts_with(p))
        .or_else(|| ASKED.iter().find(|(n, _)| *n == name))
        .map(|(_, of)| *of)
        .or_else(|| own.get(name).copied())
}

/// The words of a directive after its own, with every `!defined(NAME)`.
fn words_of(text: &[u8]) -> (Vec<String>, Vec<String>) {
    let tokens = c_code::tokens(text);
    let word = |i: usize| {
        tokens
            .get(i)
            .filter(|t| t.kind == Kind::Word)
            .map(|t| String::from_utf8_lossy(&text[t.span.clone()]).into_owned())
    };
    let is = |i: usize, sign: &[u8]| tokens.get(i).is_some_and(|t| &text[t.span.clone()] == sign);
    let words = (0..tokens.len()).filter_map(word).collect();
    let mut not_defined = Vec::new();
    for i in 0..tokens.len() {
        if is(i, b"!") && word(i + 1).as_deref() == Some("defined") {
            let at = if is(i + 2, b"(") { i + 3 } else { i + 2 };
            not_defined.extend(word(at));
        }
    }
    (words, not_defined)
}

/// A directive on one line, its spaces single, cut at [`SHOWN_CHARS`].
fn on_one_line(directive: &[u8]) -> String {
    let text = String::from_utf8_lossy(directive).replace("\\\n", " ");
    let mut line = crate::text::safe_line(&text.split_whitespace().collect::<Vec<_>>().join(" "));
    if let Some((at, _)) = line.char_indices().nth(SHOWN_CHARS) {
        line.truncate(at);
        line.push_str("...");
    }
    line
}

/// Most characters of a line of C that is shown.
const SHOWN_CHARS: usize = 100;

/// Read one file's text; `own` are the names the project defines from the
/// checker, as known so far.
fn read(text: &[u8], own: &BTreeMap<String, Of>) -> Read {
    let mut out = Read::default();
    let mut open: Vec<Open> = Vec::new();
    let (mut line, mut upto) = (1u32, 0usize);
    let bodies = c_code::function_bodies(text);
    let strongest = |a: Option<Of>, b: Option<Of>| match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    for token in c_code::tokens(text) {
        line += text[upto..token.span.start]
            .iter()
            .filter(|b| **b == b'\n')
            .count() as u32;
        upto = token.span.start;
        let bytes = &text[token.span.clone()];
        let mut hit = None;
        let mut asks = false;
        match token.kind {
            Kind::Sign if bytes == b"{" => {
                if let Some(top) = open.last_mut() {
                    top.braces = true;
                }
            }
            Kind::Word => {
                hit = checker_of(&String::from_utf8_lossy(bytes), own);
            }
            Kind::Directive => {
                let word = c_code::directive_word(bytes);
                let rest = &c_code::after_mark(bytes)[word.len()..];
                match word {
                    "include" => {
                        let name = String::from_utf8_lossy(rest);
                        if name.trim_start().starts_with("<sanitizer/") {
                            hit = Some(Of::Judges);
                        }
                    }
                    "if" | "ifdef" | "ifndef" | "elif" | "elifdef" | "elifndef" => {
                        let (words, mut not_defined) = words_of(rest);
                        if word.ends_with("ndef") {
                            not_defined.extend(words.first().cloned());
                        }
                        hit = words.iter().filter_map(|w| checker_of(w, own)).min();
                        let found: Vec<_> = not_defined
                            .into_iter()
                            .map(|name| Guard {
                                name,
                                line,
                                text: on_one_line(bytes),
                                names_the_checker: hit.is_some(),
                            })
                            .collect();
                        asks = true;
                        if word.starts_with("if") {
                            open.push(Open::default());
                        }
                        if let Some(top) = open.last_mut() {
                            top.of = strongest(top.of, hit);
                            if word.starts_with("if") {
                                top.guards = found;
                            } else {
                                top.guards.extend(found);
                            }
                        }
                    }
                    "endif" => {
                        if let Some(closed) = open.pop().filter(|o| o.braces) {
                            for hit in closed.hits {
                                out.hits[hit].does = true;
                            }
                            if let Some(outer) = open.last_mut() {
                                outer.braces = true;
                            }
                        }
                    }
                    "define" => {
                        let (words, _) = words_of(rest);
                        if let Some(name) = words.first() {
                            out.defined.entry(name.clone()).or_insert(line);
                            // The innermost `#if` alone: what is defined
                            // further in is defined for another reason.
                            if let Some(of) = open.last().and_then(|o| o.of) {
                                out.derived.insert(name.clone(), of);
                            }
                            hit = words
                                .iter()
                                .skip(1)
                                .filter_map(|w| checker_of(w, own))
                                .min();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if let Some(of) = hit {
            let at = token.span.start;
            let does = bodies.iter().any(|b| b.span.contains(&at));
            match out.hits.last_mut().filter(|h| h.line == line) {
                Some(last) => {
                    last.of = last.of.min(of);
                    last.does |= does;
                }
                None => out.hits.push(Hit { line, of, does }),
            }
            if asks {
                let last = out.hits.len() - 1;
                open.iter_mut()
                    .rev()
                    .take(1)
                    .for_each(|o| o.hits.push(last));
            }
            if of == Of::Judges {
                out.guards
                    .extend(open.iter().flat_map(|o| o.guards.iter().cloned()));
            }
        }
    }
    out
}

/// The files of `units` read for the checker's names; the project's own
/// names for it are looked for until no more are found.
fn read_files(
    root: &Path,
    files: &BTreeSet<String>,
) -> (BTreeMap<String, Read>, BTreeMap<String, Of>) {
    let texts: Vec<(&String, Vec<u8>)> = files
        .iter()
        .filter_map(|f| {
            let path = root.join(f);
            crate::ledger::read_regular(&path, crate::sources::MAX_SOURCE_BYTES)
                .ok()
                .map(|text| (f, text))
        })
        .collect();
    let mut own: BTreeMap<String, Of> = BTreeMap::new();
    loop {
        let reads: BTreeMap<String, Read> = texts
            .iter()
            .map(|(f, text)| ((*f).clone(), read(text, &own)))
            .collect();
        let before = own.len();
        for (name, of) in reads.values().flat_map(|r| &r.derived) {
            let of = own.get(name).map_or(*of, |was| (*was).min(*of));
            own.insert(name.clone(), of);
        }
        if own.len() == before {
            return (reads, own);
        }
    }
}

/// The names the `#if` lines of the checker ask not to be defined: those on
/// a line that names the checker itself, which are offered; when there is
/// none, those of an `#if` around such a line that nothing in the project
/// defines (an include guard and a default are defined right there), which
/// may be anything. Never the project's own name for the checker, nor a name
/// no switch may have ([`check_switch`]), nor one the project's flags give.
fn offered(
    reads: &BTreeMap<String, Read>,
    own: &BTreeMap<String, Of>,
    given: &dyn Fn(&str) -> bool,
) -> (Vec<Asked>, Vec<Asked>) {
    let of = |on_the_line: bool| {
        let mut found: BTreeMap<&str, Asked> = BTreeMap::new();
        for (file, read) in reads {
            for guard in &read.guards {
                let name = guard.name.as_str();
                let defined = || reads.values().any(|r| r.defined.contains_key(name));
                if guard.names_the_checker != on_the_line
                    || own.contains_key(name)
                    || check_switch(name).is_err()
                    || given(name)
                    || (!on_the_line && defined())
                {
                    continue;
                }
                found.entry(name).or_insert(Asked {
                    name: name.to_string(),
                    at: Place {
                        file: file.clone(),
                        line: guard.line,
                    },
                    text: guard.text.clone(),
                });
            }
        }
        found.into_values().collect::<Vec<_>>()
    };
    let on_the_line = of(true);
    if on_the_line.is_empty() {
        return (Vec::new(), of(false));
    }
    (on_the_line, Vec::new())
}

/// `place` in the file a part was cut from: the same line of its text, by
/// its words; the part's own when the text there has no such line.
fn in_the_original(root: &Path, original: Option<&String>, place: Place) -> Place {
    let read = |rel: &str| {
        crate::ledger::read_regular(&root.join(rel), crate::sources::MAX_SOURCE_BYTES).ok()
    };
    let found = original.and_then(|original| {
        let part = read(&place.file)?;
        let index = usize::try_from(place.line.checked_sub(1)?).ok()?;
        let line = part.split(|b| *b == b'\n').nth(index)?;
        let whole = read(original)?;
        let at = whole.split(|b| *b == b'\n').position(|l| l == line)?;
        Some(Place {
            file: original.clone(),
            line: u32::try_from(at).ok()? + 1,
        })
    });
    found.unwrap_or(place)
}

/// Whether the project's own compiler flags define `name`.
fn in_the_projects_flags(ctx: &TargetContext, name: &str) -> bool {
    let flags: &[String] = match &ctx.config.target.form {
        Form::FileList(list) => &list.configuration.flags,
        Form::Folder(_) => &[],
    };
    flags
        .iter()
        .filter_map(|f| f.strip_prefix("-D"))
        .any(|d| name_of(d) == name)
}

/// The files `unit` reads: its own C, and the project's headers.
fn files_of(facts: &Facts, unit: &Unit) -> Vec<String> {
    facts.include_closure(&unit.files)
}

/// What the C of `units` says of the memory checker, `None` when it names
/// none.
fn notice_of(ctx: &TargetContext, facts: &Facts, units: &[&Unit]) -> Option<Notice> {
    let of_unit: Vec<(&Unit, BTreeSet<String>)> = units
        .iter()
        .map(|u| (*u, files_of(facts, u).into_iter().collect()))
        .collect();
    let all: BTreeSet<String> = of_unit
        .iter()
        .flat_map(|(_, f)| f.iter().cloned())
        .collect();
    let (reads, own) = read_files(&ctx.root, &all);
    let judges = |r: &Read| r.hits.iter().any(|h| h.of == Of::Judges);
    let another_only = !reads.values().any(judges);
    let of_note = |h: &&Hit| another_only || h.of == Of::Judges;
    let shown: BTreeMap<&String, Vec<u32>> = reads
        .iter()
        .map(|(file, read)| {
            let hits = read.hits.iter().filter(of_note);
            (file, hits.map(|h| h.line).collect::<Vec<_>>())
        })
        .filter(|(_, lines)| !lines.is_empty())
        .collect();
    let does = |file: &String| {
        (reads.get(file)).is_some_and(|r| r.hits.iter().filter(of_note).any(|h| h.does))
    };
    let some_does = shown.keys().any(|f| does(f));
    if shown.is_empty() {
        return None;
    }
    // A name the project's own flags already define is no switch to add.
    let given = |name: &str| in_the_projects_flags(ctx, name);
    let cut_from: BTreeMap<&String, &String> = units
        .iter()
        .filter(|u| !u.cut_from.is_empty())
        .filter_map(|u| Some((u.files.first()?, &u.cut_from)))
        .collect();
    let original = |place: Place| {
        let from = cut_from.get(&place.file).copied();
        in_the_original(&ctx.root, from, place)
    };
    let mut files: Vec<(&String, &Vec<u32>)> = shown.iter().map(|(f, l)| (*f, l)).collect();
    files.sort_by_key(|(file, lines)| {
        (!does(file), std::cmp::Reverse(lines.len()), (*file).clone())
    });
    let mut places: Vec<Place> = Vec::new();
    for (file, lines) in files {
        for line in lines {
            let place = original(Place {
                file: file.clone(),
                line: *line,
            });
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    let pieces = of_unit
        .iter()
        .filter(|(_, files)| {
            (files.iter()).any(|f| shown.contains_key(f) && (does(f) || !some_does))
        })
        .map(|(u, _)| u.id.clone())
        .collect();
    let (offered, around) = match another_only {
        true => Default::default(),
        false => offered(&reads, &own, &given),
    };
    let offered = offered.into_iter().map(|o| Asked {
        at: original(o.at),
        ..o
    });
    let around = around.into_iter().map(|a| Asked {
        at: original(a.at),
        ..a
    });
    Some(Notice {
        places,
        pieces,
        seems_to_do: some_does,
        offered: offered.collect(),
        around: around.collect(),
        another_only,
    })
}

/// What the program's C says of the memory checker, for every piece of
/// `plan`; `None` when it names none.
pub fn notice(ctx: &TargetContext, facts: &Facts, plan: &Plan) -> Option<Notice> {
    notice_of(ctx, facts, &plan.units.iter().collect::<Vec<_>>())
}

/// [`notice`] of the C one piece reads.
pub fn notice_of_unit(ctx: &TargetContext, facts: &Facts, unit: &Unit) -> Option<Notice> {
    notice_of(ctx, facts, &[unit])
}

/// [`notice`] of the C the pieces `units` read.
pub fn notice_of_units(ctx: &TargetContext, facts: &Facts, units: &[&Unit]) -> Option<Notice> {
    notice_of(ctx, facts, units)
}

/// The other way on when the test program of `unit` prints something else
/// with the memory checker on: the switch the C it reads seems to offer
/// against that and that is not given yet. `None` when there is none. For
/// after "the C": `seems to offer a switch against that: …`.
pub fn switch_against_it(ctx: &TargetContext, facts: &Facts, unit: &Unit) -> Option<String> {
    let switches = Switches::of(&ctx.config).ok()?;
    let how = notice_of_unit(ctx, facts, unit)?.how_to_give(ctx, &switches)?;
    Some(format!("seems to offer a switch against that: {how}"))
}

/// What `harness plan` says of a switch that is given and that the project
/// defines itself: it is taken, and the project's own value may be the one
/// that counts.
pub fn defined_by_the_project(
    ctx: &TargetContext,
    facts: &Facts,
    plan: &Plan,
    switches: &Switches,
) -> Vec<String> {
    if switches.is_empty() {
        return Vec::new();
    }
    let files: BTreeSet<String> = plan.units.iter().flat_map(|u| files_of(facts, u)).collect();
    let (reads, _) = read_files(&ctx.root, &files);
    let mut lines = Vec::new();
    for name in switches.0.iter().map(|s| name_of(s)) {
        let found = (reads.iter()).find_map(|(file, r)| Some((file, r.defined.get(name)?)));
        if let Some((file, line)) = found {
            lines.push(format!(
                "{name}, given to the builds with the memory checker, is a name the project's C \
                 defines itself ({} line {line}): where it does, its own value may be the one \
                 that counts",
                crate::text::safe_line(file)
            ));
        } else if in_the_projects_flags(ctx, name) {
            lines.push(format!(
                "{name}, given to the builds with the memory checker, is a name the project's own \
                 compiler flags give to every build already"
            ));
        }
    }
    lines
}

/// Most files, lines of one file, and pieces a line names.
const NAMED: (usize, usize, usize) = (3, 3, 5);

/// `a, b and 3 more`: at most `most` of `all`.
pub fn some_of(all: &[String], most: usize) -> String {
    let named: Vec<&str> = all.iter().take(most).map(String::as_str).collect();
    match (named.as_slice(), all.len().saturating_sub(most)) {
        ([rest @ .., last], 0) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        (_, 0) => named.join(", "),
        (_, more) => format!("{} and {more} more", named.join(", ")),
    }
}

impl Notice {
    /// Where the C names the checker: `lib/a.h (lines 3, 9 and 2 more) and
    /// lib/b.c (line 4)`.
    pub fn places_words(&self) -> String {
        let mut files: Vec<(&str, Vec<u32>)> = Vec::new();
        for place in &self.places {
            match files.iter_mut().find(|(f, _)| *f == place.file) {
                Some((_, lines)) => lines.push(place.line),
                None => files.push((&place.file, vec![place.line])),
            }
        }
        let words: Vec<String> = files
            .iter()
            .map(|(file, lines)| {
                let numbers: Vec<String> = lines.iter().map(u32::to_string).collect();
                format!(
                    "{} (line{} {})",
                    crate::text::safe_line(file),
                    if lines.len() == 1 { "" } else { "s" },
                    some_of(&numbers, NAMED.1)
                )
            })
            .collect();
        let more = words.len().saturating_sub(NAMED.0);
        match more {
            0 => some_of(&words, NAMED.0),
            _ => format!(
                "{} and {more} more file{}",
                words[..NAMED.0].join(", "),
                if more == 1 { "" } else { "s" }
            ),
        }
    }

    /// The line of `harness.toml` that gives the switches the C seems to
    /// offer, beside those given already (`switches`); `None` when it seems
    /// to offer none, or none that is not given.
    pub fn setting_line(&self, switches: &Switches) -> Option<String> {
        let mut names: Vec<&str> = switches.0.iter().map(String::as_str).collect();
        let before = names.len();
        names.extend(self.not_given(switches).map(|o| o.name.as_str()));
        let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
        (names.len() > before).then(|| format!("{SETTING} = [{}]", quoted.join(", ")))
    }

    /// How to give the switches the C seems to offer and that are not given
    /// yet, with the lines of C they stand on: `have … under [oracle] in
    /// harness.toml (…)`. `None` as [`Self::setting_line`].
    pub fn how_to_give(&self, ctx: &TargetContext, switches: &Switches) -> Option<String> {
        let line = self.setting_line(switches)?;
        let on: Vec<String> = (self.not_given(switches)).map(Asked::shown).collect();
        Some(format!(
            "have {line} under [oracle] in {} (the C asks for it in {}: read that first, since a \
             name there can also be a platform's; `{}` says what it may cost)",
            config_rel(ctx),
            some_of(&on, NAMED.0),
            crate::runtime_view::command_line("plan", ctx.tool.as_deref())
        ))
    }

    /// The switches it seems to offer that `switches` does not hold.
    fn not_given<'a>(&'a self, switches: &'a Switches) -> impl Iterator<Item = &'a Asked> + 'a {
        let given = |name: &str| switches.0.iter().any(|s| name_of(s) == name);
        self.offered.iter().filter(move |o| !given(&o.name))
    }

    /// The C seems to offer at least one switch, and every one it offers is
    /// given.
    pub fn all_given(&self, switches: &Switches) -> bool {
        !self.offered.is_empty() && self.not_given(switches).next().is_none()
    }

    /// When the C offers no switch on the checker's own lines: what the
    /// lines around them ask for, shown as the C has it, with no advice to
    /// give any of it. `None` when they ask for nothing either.
    pub fn around_words(&self) -> Option<String> {
        let shown: Vec<String> = self.around.iter().map(Asked::shown).collect();
        (!shown.is_empty()).then(|| {
            format!(
                "it stands inside {}, which may be such a switch and may be something else, such \
                 as the name of a platform: read the C there before you give it",
                some_of(&shown, NAMED.0)
            )
        })
    }

    /// What `harness plan` says, in plain words, one entry a line.
    pub fn lines(&self, ctx: &TargetContext, switches: &Switches) -> Vec<String> {
        let what = match self.seems_to_do {
            true => "the C there that seems to do more than ask is read by",
            false => "it is read by",
        };
        let read_by = match self.pieces.as_slice() {
            [one] => format!("{what} {one}"),
            many => format!("{what} {} pieces: {}", many.len(), some_of(many, NAMED.2)),
        };
        let places = self.places_words();
        if self.another_only {
            return vec![format!(
                "this C names a checker the judge does not build with (one for uninitialized \
                 memory or for threads), so nothing changes for it: {places}; {read_by}"
            )];
        }
        let mut lines = vec![format!(
            "this C names the memory checker the judge builds it with, itself or through a \
             name of its own for it, so it may do something \
             else in that build, which is then not the program the Rust replaces: {places}; \
             {read_by}"
        )];
        if !switches.is_empty() {
            lines.push(format!(
                "the builds with the memory checker, and no others, are given {} ({SETTING} in \
                 {})",
                switches.words(),
                config_rel(ctx)
            ));
        }
        let Some(setting) = self.setting_line(switches) else {
            if switches.is_empty() {
                let refused = "where a test program prints what that build changes (a size, an \
                               address), it is refused and asked not to";
                lines.push(match self.around_words() {
                    Some(around) => format!(
                        "it offers no switch for it on the lines that ask for the checker; \
                         {around}. {}{}",
                        refused[..1].to_uppercase(),
                        &refused[1..]
                    ),
                    None => format!("it seems to offer no switch for it: {refused}"),
                });
            }
            return lines;
        };
        let names: Vec<String> = (self.not_given(switches))
            .map(|o| format!("{}, in {}", o.name, o.shown()))
            .collect();
        lines.push(format!(
            "it seems to offer a switch against that: {}. Read that line first: a name there can \
             also be a platform's, which is no such switch. To give it to the builds with the \
             memory checker, and to no others, {} under [oracle] in {}: {setting}",
            some_of(&names, names.len()),
            match switches.is_empty() {
                true => "add this line",
                false => "have this line",
            },
            config_rel(ctx)
        ));
        lines.push(
            "what that may cost: the checker may no longer see what the C marks for it itself, so \
             a fault there may go unseen. The harness never sets it: it is yours to decide"
                .into(),
        );
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::FileRecord;
    use std::path::PathBuf;

    fn config(oracle: &str) -> TargetConfig {
        toml::from_str(&format!(
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n[oracle]\n{oracle}\n"
        ))
        .expect("config")
    }

    /// Only a C name, alone or with a whole number, passes; everything a
    /// compiler could read otherwise is refused with what is allowed.
    #[test]
    fn a_switch_is_a_c_name_and_nothing_else() {
        let of = |list: &str| Switches::of(&config(&format!("memory_checker_defines = {list}")));
        let good = of("[\"NO_POISON\", \"B=-1\", \"A=0x1F\", \"NO_POISON\"]").expect("good");
        assert_eq!(good.words(), "A=0x1F, B=-1, NO_POISON");
        assert_eq!(
            good.flags().collect::<Vec<_>>(),
            ["-DA=0x1F", "-DB=-1", "-DNO_POISON"]
        );
        assert_eq!(
            good.entry().as_deref(),
            Some("memory checker: built with A=0x1F, B=-1, NO_POISON")
        );
        assert!(Switches::of(&config("")).expect("none").is_empty());
        assert_eq!(of("[]").expect("empty").entry(), None);
        for bad in [
            "",
            "=1",
            "1A",
            "A=",
            "A=b",
            "malloc=my_malloc",
            "A=1 -O3",
            "-DA",
            "-fno-sanitize=address",
            "A B",
            "A(x)=1",
            "A=1.0",
            "A=0x",
            "A\\n-O3",
        ] {
            let said = of(&format!("[\"{bad}\"]")).expect_err(bad);
            assert!(
                said.starts_with("[oracle] memory_checker_defines holds `")
                    && said.contains("write a C name alone, like \"NO_POISON\"")
                    && !said.contains('\n'),
                "{said}"
            );
        }
        assert!(of("\"A\"").expect_err("no list").contains("must be a list"));
        assert!(of("[1]").expect_err("no text").contains("must be a list"));
        assert!(of("[\"A=1\", \"A\"]")
            .expect_err("twice")
            .contains("gives A twice"));
        assert!(of(&format!("[\"{}\"]", "A".repeat(300))).is_err());
    }

    #[test]
    fn a_verdict_is_of_other_switches_when_its_entry_is_not_todays() {
        let none = Switches::default();
        let one = Switches(vec!["A".into()]);
        let made = |s: &Switches| s.entry().into_iter().collect::<Vec<_>>();
        assert!(!switches_changed(&made(&none), &none));
        assert!(!switches_changed(&made(&one), &one));
        assert!(switches_changed(&made(&none), &one));
        assert!(switches_changed(&made(&one), &none));
        assert_ne!(one.compared_entry(), none.compared_entry());
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A project of `files`, one piece for every `.c`, each reading the
    /// headers it includes by name.
    fn project(files: &[(&str, &str)], oracle: &str) -> (Tmp, TargetContext, Facts, Plan) {
        let root = std::env::temp_dir().join(format!(
            "ruharness-checker-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let mut facts = Facts::default();
        let mut plan = String::from("schema_version = 1\ntarget = \"t\"\n");
        for (path, text) in files {
            let at = root.join(path);
            std::fs::create_dir_all(at.parent().expect("parent")).expect("dir");
            std::fs::write(&at, text).expect("file");
            let includes = files
                .iter()
                .map(|(p, _)| *p)
                .filter(|p| text.contains(&format!("\"{}\"", p.trim_start_matches("src/"))))
                .map(str::to_string)
                .collect();
            facts.files.push(FileRecord {
                path: path.to_string(),
                hash: String::new(),
                includes,
            });
            if let Some(stem) = path.strip_suffix(".c") {
                let id = stem.trim_start_matches("src/");
                plan.push_str(&format!(
                    "[[unit]]\nid = \"u-{id}\"\nstatus = \"pending\"\nfiles = [\"{path}\"]\n\
                     symbols = [\"{id}\"]\nsource_hash = \"\"\n"
                ));
            }
        }
        let plan = Plan::parse(Path::new("plan.toml"), &plan).expect("plan");
        let ctx = TargetContext::folder_form(root.clone(), config(oracle));
        (Tmp(root), ctx, facts, plan)
    }

    const HEADER: &str = "\
#ifndef PAD_H
#define PAD_H
/* __asan_poison_memory_region is only named here */
#ifndef PAD_CHECKED
# if defined(__has_feature)
#  if __has_feature(address_sanitizer)
#   define PAD_CHECKED 1
#  endif
# elif defined(__SANITIZE_ADDRESS__)
#  define PAD_CHECKED 1
# endif
#endif
#ifndef PAD_CHECKED
# define PAD_CHECKED 0
#endif
static inline int padded(int n) {
#if PAD_CHECKED && !defined (PAD_NOT_CHECKED)
    return n + 16;
#else
    return n;
#endif
}
#endif
";

    /// The place the C asks for the checker, the pieces that read it and the
    /// switch on the same `#if`; never the include guard, never the
    /// project's own name for the checker, never a comment.
    #[test]
    fn c_that_names_the_checker_is_said_with_the_switch_it_seems_to_offer() {
        let files = [
            ("src/pad.h", HEADER),
            (
                "src/a.c",
                "#include \"pad.h\"\nint a(int n) { return padded(n); }\n",
            ),
            (
                "src/b.c",
                "#include \"pad.h\"\nint b(int n) { return padded(n) + 1; }\n",
            ),
            ("src/c.c", "int c(void) { return 1; }\n"),
        ];
        let (_tmp, ctx, facts, plan) = project(&files, "");
        let notice = notice(&ctx, &facts, &plan).expect("named");
        assert_eq!(notice.pieces, ["u-a", "u-b"]);
        assert_eq!(
            notice.offered,
            [Asked {
                name: "PAD_NOT_CHECKED".into(),
                at: Place {
                    file: "src/pad.h".into(),
                    line: 17
                },
                text: "#if PAD_CHECKED && !defined (PAD_NOT_CHECKED)".into(),
            }]
        );
        let said = notice.lines(&ctx, &Switches::default());
        assert_eq!(
            said[0],
            "this C names the memory checker the judge builds it with, itself or through a \
             name of its own for it, so it may do something \
             else in that build, which is then not the program the Rust replaces: src/pad.h \
             (lines 4, 6, 9 and 2 more); the C there that seems to do more than ask is read by \
             2 pieces: u-a and u-b"
        );
        assert_eq!(
            said[1],
            "it seems to offer a switch against that: PAD_NOT_CHECKED, in `#if PAD_CHECKED && \
             !defined (PAD_NOT_CHECKED)` (src/pad.h line 17). Read that line first: a name there \
             can also be a platform's, which is no such switch. To give it to the builds with the \
             memory checker, and to no others, add this line under [oracle] in harness.toml: \
             memory_checker_defines = [\"PAD_NOT_CHECKED\"]"
        );
        assert!(said[2].starts_with("what that may cost: the checker may no longer see"));
        let unit = plan.unit("u-c").expect("unit");
        assert_eq!(notice_of_unit(&ctx, &facts, unit), None);

        // With the setting in place: which are in use, and no advice.
        let (_tmp, ctx, facts, plan) =
            project(&files, "memory_checker_defines = [\"PAD_NOT_CHECKED\"]");
        let switches = Switches::of(&ctx.config).expect("switches");
        let said = super::notice(&ctx, &facts, &plan)
            .expect("named")
            .lines(&ctx, &switches);
        assert_eq!(said.len(), 2, "{said:?}");
        assert_eq!(
            said[1],
            "the builds with the memory checker, and no others, are given PAD_NOT_CHECKED \
             (memory_checker_defines in harness.toml)"
        );
    }

    /// Each name of the interface counts, a name that only looks like one
    /// does not, and C that names none is not spoken of.
    #[test]
    fn the_names_of_the_checkers_interface() {
        let said = |c: &str| {
            let (_tmp, ctx, facts, plan) = project(&[("src/a.c", c)], "");
            notice(&ctx, &facts, &plan).map(|n| (n.places.len(), n.another_only, n.offered))
        };
        for c in [
            "void f(void *p) { __asan_poison_memory_region(p, 8); }\n",
            "void f(void *p) { ASAN_UNPOISON_MEMORY_REGION(p, 8); }\n",
            "#include <sanitizer/asan_interface.h>\nint a;\n",
            "#ifdef __SANITIZE_ADDRESS__\nint a;\n#endif\n",
            "int f(void) { return __sanitizer_get_ownership(0); }\n",
        ] {
            assert_eq!(said(c), Some((1, false, Vec::new())), "{c}");
        }
        for c in [
            "int asan_level; const char *s = \"__asan_poison_memory_region\";\n",
            "// __SANITIZE_ADDRESS__\nint a;\n",
            "#include \"sanitizer.h\"\nint a;\n",
        ] {
            assert_eq!(said(c), None, "{c}");
        }
        // Another checker's: said to change nothing here, no switch.
        assert_eq!(
            said("#ifndef NO_MSAN\nvoid f(void *p) { __msan_poison(p, 8); }\n#endif\n"),
            Some((1, true, Vec::new()))
        );
        // An outer `#ifndef` is shown when nothing in the project defines
        // it, and never offered.
        let outer = |more: &str| {
            said(&format!(
                "{more}#ifndef NO_MARKS\nvoid f(void *p) {{ __asan_poison_memory_region(p, 8); \
                 }}\n#endif\n"
            ))
        };
        assert_eq!(outer(""), Some((1, false, Vec::new())));
        assert_eq!(outer("#define NO_MARKS 1\n"), Some((1, false, Vec::new())));
    }

    /// A name found only on a line around the checker's may be the name of a
    /// platform: its line is shown, and nothing is ready to paste.
    #[test]
    fn a_name_on_a_line_around_is_shown_and_not_offered() {
        let c = "#if !defined(WIN32) \\\n   && defined(USE_IT)\n# ifdef __SANITIZE_ADDRESS__\n\
                 void f(void *p) { __asan_poison_memory_region(p, 8); }\n# endif\n#endif\n";
        let (_tmp, ctx, facts, plan) = project(&[("src/a.c", c)], "");
        let notice = notice(&ctx, &facts, &plan).expect("named");
        assert_eq!(notice.offered, Vec::new());
        assert_eq!(
            notice.around_words().as_deref(),
            Some(
                "it stands inside `#if !defined(WIN32) && defined(USE_IT)` (src/a.c line 1), \
                 which may be such a switch and may be something else, such as the name of a \
                 platform: read the C there before you give it"
            )
        );
        let none = Switches::default();
        assert_eq!(notice.setting_line(&none), None);
        let said = notice.lines(&ctx, &none).join("\n");
        assert!(
            said.contains("offers no switch for it on the lines that ask for the checker")
                && said.contains("#if !defined(WIN32)")
                && !said.contains(SETTING),
            "{said}"
        );
    }

    /// Names no switch may have, and names the project defines itself.
    #[test]
    fn a_switch_is_no_name_of_the_compilers_and_leaves_assertions_on() {
        let of =
            |name: &str| Switches::of(&config(&format!("memory_checker_defines = [\"{name}\"]")));
        for (bad, why) in [
            ("NDEBUG", "turns the C's own assertions off"),
            ("NDEBUG=1", "turns the C's own assertions off"),
            ("__SANITIZE_ADDRESS__", "begins with an underscore"),
            ("_FORTIFY_SOURCE=0", "begins with an underscore"),
            ("_x", "begins with an underscore"),
        ] {
            let said = of(bad).expect_err(bad);
            assert!(
                said.contains(why) && said.contains("leave it out"),
                "{said}"
            );
        }
        let files = [
            (
                "src/a.c",
                "#ifndef DEPTH\n#define DEPTH 3\n#endif\nint a(void) { return DEPTH; }\n",
            ),
            ("src/b.c", "int b(void) { return 1; }\n"),
        ];
        let (_tmp, ctx, facts, plan) =
            project(&files, "memory_checker_defines = [\"DEPTH=1\", \"OTHER\"]");
        let switches = Switches::of(&ctx.config).expect("taken");
        assert_eq!(
            defined_by_the_project(&ctx, &facts, &plan, &switches),
            [
                "DEPTH, given to the builds with the memory checker, is a name the project's C \
              defines itself (src/a.c line 2): where it does, its own value may be the one that \
              counts"
            ]
        );
    }

    /// With one switch given and another offered, the line holds both.
    #[test]
    fn a_switch_not_given_yet_is_offered_beside_the_given_ones() {
        let c = "#if defined(__SANITIZE_ADDRESS__) && !defined(NO_A) && !defined(NO_B)\n\
                 void f(void *p) { __asan_poison_memory_region(p, 8); }\n#endif\n";
        let (_tmp, ctx, facts, plan) =
            project(&[("src/a.c", c)], "memory_checker_defines = [\"NO_B=1\"]");
        let notice = notice(&ctx, &facts, &plan).expect("named");
        let switches = Switches::of(&ctx.config).expect("switches");
        assert_eq!(
            notice.setting_line(&switches).as_deref(),
            Some("memory_checker_defines = [\"NO_B=1\", \"NO_A\"]")
        );
        let both = Switches(vec!["NO_A".into(), "NO_B".into()]);
        assert_eq!(notice.setting_line(&both), None);
        assert!(notice.all_given(&both) && !notice.all_given(&switches));
        // The line of C is shown beside what is offered, wherever it is: a
        // platform's name on it is then seen for what it is.
        let how = notice.how_to_give(&ctx, &switches).expect("offered");
        assert_eq!(
            how,
            "have memory_checker_defines = [\"NO_B=1\", \"NO_A\"] under [oracle] in \
             harness.toml (the C asks for it in `#if defined(__SANITIZE_ADDRESS__) && \
             !defined(NO_A) && !defined(NO_B)` (src/a.c line 1): read that first, since a name \
             there can also be a platform's; `harness plan` says what it may cost)"
        );
        // A switch given where the C offers none is not all of them.
        let (_tmp, ctx, facts, plan) = project(
            &[("src/a.c", "#ifdef __SANITIZE_ADDRESS__\nint a;\n#endif\n")],
            "memory_checker_defines = [\"UNRELATED\"]",
        );
        let notice = super::notice(&ctx, &facts, &plan).expect("named");
        assert!(!notice.all_given(&Switches::of(&ctx.config).unwrap()));
    }
}
