//! The `capabilities` check (docs/M4-DESIGN.md §R2 "Capability parity"): a
//! translated pure function has no business reading files, the environment
//! or the clock — and if it could, it could read a held-out vector (or the
//! build dir's `drv_c.out`) at verify or score time and replay it.
//!
//! The check looks at the undefined symbols of the archive members that
//! belong to the candidate crate ITSELF (member names start with the crate
//! name followed by cargo's `-<hash>`; std's own members legitimately
//! reference everything and are not the candidate's choice). It rejects:
//!
//! - std APIs of the fs / env / process / net / os / thread / time modules
//!   (legacy mangling `_ZN3std2fs…` & co., v0 `…_3std2fs…`), except the
//!   thread-LOCAL storage support (`std::thread::local`, which `thread_local!`
//!   needs for C global state and which grants no capability);
//! - the libc entry points of the same capabilities plus `dl*`/`syscall`;
//!
//! UNLESS the C unit itself uses that capability class (derived from its
//! unresolved call refs in facts: a unit calling `fopen` may translate to
//! `std::fs`). It also rejects `asm!`/`global_asm!`/`naked_asm!` anywhere in
//! the candidate's `src/` (the task names `ffi.rs`; every file is scanned,
//! since `global_asm!` needs no `unsafe` and could hide in `logic.rs`).

use crate::exec::Runner;
use crate::symbols::normalize;
use harness_core::error::Error;
use harness_core::facts::Facts;
// The classes and which of them a unit's C uses: one list, in harness-core,
// read by the prompt and the reply screen too (DECISIONS 2026-11-28).
pub(crate) use harness_core::grants::unit_classes;
use harness_core::grants::{libc_class, CLASSES};
use harness_core::verdict::Check;
use harness_core::Unit;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Name of the check in verdicts.
pub(crate) const CHECK_NAME: &str = "capabilities";

/// How many offending names a failure detail lists.
const DETAIL_LIMIT: usize = 10;

/// `std::thread` sub-module that is storage, not a capability.
const THREAD_LOCAL_MODULE: &str = "6thread5local";

/// The program's own functions and variables a candidate may and may not
/// import (docs/BEYOND-LEAVES-DESIGN.md §3, the import rule, and "a piece's
/// Rust may name what its C names"): an undefined symbol of the candidate's
/// own members that is a function defined in the program's C must be one of
/// the pieces the unit depends on or one its C names (`uses_functions`); one
/// that is a variable another piece defines must be one its C uses
/// (`uses_variables`).
#[derive(Debug, Clone, Default)]
pub(crate) struct ProgramFns {
    /// Every public function the facts know in the program's C, but the
    /// unit's own.
    pub defined: BTreeSet<String>,
    /// The functions the unit's Rust may name
    /// ([`harness_core::deps::Nameable::functions`]).
    pub callable: BTreeSet<String>,
    /// Every variable the facts know the program's C defines, but the
    /// unit's own.
    pub variables: BTreeSet<String>,
    /// The variables of other pieces the unit's Rust may name
    /// ([`harness_core::deps::Nameable::variables`]).
    pub usable_variables: BTreeSet<String>,
    /// The names of C's library the unit's C calls that wait for the
    /// person's yes ([`harness_core::allowed::waiting`]), each with the
    /// command that asks: a Rust that uses one is refused for the yes, not
    /// for its C.
    pub ask_first: BTreeMap<String, String>,
}

impl ProgramFns {
    /// From the facts (`symbol` records of kind `function`, public — a
    /// file-local static has no linkable name — and of kind `global`) and
    /// what the unit's Rust may name, as the linker names it. `renamed` is
    /// the program's renamed
    /// functions (source name to built name): a function the build renames
    /// is the program's under both names, so importing it by its built name
    /// from a piece the unit does not call is refused as by any other.
    pub(crate) fn of(
        facts: &Facts,
        unit: &Unit,
        nameable: &harness_core::deps::Nameable,
        renamed: &BTreeMap<String, String>,
    ) -> ProgramFns {
        ProgramFns {
            defined: facts
                .symbols
                .iter()
                .filter(|s| {
                    s.kind == "function"
                        && s.visibility == "public"
                        && !s.name.contains("::")
                        && !unit.symbols.contains(&s.name)
                })
                .flat_map(|s| std::iter::once(s.name.clone()).chain(renamed.get(&s.name).cloned()))
                .collect(),
            callable: nameable.functions.iter().cloned().collect(),
            variables: facts
                .symbols
                .iter()
                .filter(|s| s.is_global() && !unit.variables.contains(&s.name))
                .map(|s| s.name.clone())
                .collect(),
            usable_variables: nameable.variables.iter().cloned().collect(),
            ask_first: BTreeMap::new(),
        }
    }

    /// With [`Self::ask_first`]; `tool` is the mapped tool open, for the
    /// command.
    pub(crate) fn asking(mut self, facts: &Facts, unit: &Unit, tool: Option<&str>) -> ProgramFns {
        for (permission, names) in harness_core::allowed::waiting(facts, unit) {
            let command = harness_core::runtime_view::command_line(
                &format!("allow {} {}", unit.id, permission.word()),
                tool,
            );
            for name in names {
                self.ask_first.insert(name.to_string(), command.clone());
            }
        }
        self
    }
}

/// The `_kernelrpc_*` Mach traps and the `*_trap` entry points reach the
/// kernel without the named stubs: they are `signal`-class for every candidate.
fn is_mach_trap(name: &str) -> bool {
    name.starts_with("_kernelrpc_") || (name.starts_with("mach_") && name.ends_with("_trap"))
}

/// The boundary runtime's own entry points and the coverage callbacks
/// (docs/ORACLE-HARDENING.md §B.8): no candidate may reference them.
fn is_runtime_name(name: &str) -> bool {
    name.starts_with("ruharness_") || name.starts_with("__sanitizer_cov_")
}

/// Whether `normalized` is exactly `std::process::abort`, in the legacy
/// mangling (`_ZN3std7process5abort17h<16 hex>E`, an LLVM `.suffix`
/// allowed) or in v0 (`_RNvNtC[s<disambiguator>_]3std7process5abort`, a
/// `.`/`$` vendor suffix allowed). Nothing else of `std::process` is: not
/// `exit`, `id` or `Command`, and not a look-alike such as `abort_all`
/// (`9abort_all` in either mangling).
fn is_process_abort(normalized: &str) -> bool {
    let suffix_ok = |rest: &str| rest.is_empty() || rest.starts_with(['.', '$']);
    if let Some(hash) = normalized.strip_prefix("_ZN3std7process5abort17h") {
        return hash.len() >= 17
            && hash.as_bytes()[..16].iter().all(u8::is_ascii_hexdigit)
            && hash.as_bytes()[16] == b'E'
            && suffix_ok(&hash[17..]);
    }
    let Some(rest) = normalized.strip_prefix("_RNvNtC") else {
        return false;
    };
    let rest = match rest.strip_prefix('s') {
        Some(dis) => match dis.split_once('_') {
            Some((d, after)) if d.chars().all(|c| c.is_ascii_alphanumeric()) => after,
            _ => return false,
        },
        None => rest,
    };
    rest.strip_prefix("3std7process5abort")
        .is_some_and(suffix_ok)
}

/// The class of a Rust-mangled std path, if it is a capability module.
///
/// `std::process::abort` is in no class, for every piece: it ends the
/// process, which any Rust already does by panicking under
/// `panic = "abort"`, so a piece gains nothing by it; whether it aborts
/// where the C does is the differential check's business, not this one's.
fn std_class(normalized: &str) -> Option<&'static str> {
    if is_process_abort(normalized) {
        return None;
    }
    let legacy = normalized.strip_prefix("_ZN3std");
    for class in CLASSES {
        let Some(module) = class.std_module else {
            continue;
        };
        let hit = match legacy {
            Some(rest) => {
                rest.starts_with(module)
                    && !(class.name == "thread" && rest.starts_with(THREAD_LOCAL_MODULE))
            }
            None => {
                normalized.starts_with("_R")
                    && normalized.contains(&format!("_3std{module}"))
                    && !(class.name == "thread"
                        && normalized.contains(&format!("_3std{THREAD_LOCAL_MODULE}")))
            }
        };
        if hit {
            return Some(class.name);
        }
    }
    // std's own platform layer: a generic of `std::net` (or `std::fs`, …)
    // instantiated in the candidate's crate calls `std::sys::<module>`
    // directly — `TcpStream::connect("…")` imports only
    // `std::sys::net::connection::socket::TcpStream::connect::inner` — so
    // the class is read under `std::sys` too (found with the file piece's
    // test, 2026-11-28).
    for (module, class) in PLATFORM_MODULES {
        let hit = match legacy {
            Some(rest) => rest
                .strip_prefix("3sys")
                .is_some_and(|r| r.starts_with(module)),
            None => {
                normalized.starts_with("_R") && normalized.contains(&format!("_3std3sys{module}"))
            }
        };
        if hit {
            return Some(class);
        }
    }
    None
}

/// Whether a name is exactly std's `std::env::_var_os`, legacy mangled
/// (`_ZN3std3env7_var_os17h<16 hex>E`) or v0 (`_RNvNtCs<crate>_3std3env7__var_os`):
/// the one environment read the thread rule ([`thread_rule_breach`]) can
/// excuse. No other name of the `env` class is ever excused.
fn is_std_var_os(normalized: &str) -> bool {
    if let Some(rest) = normalized.strip_prefix("_ZN3std3env7_var_os") {
        return rest.len() == 20
            && rest.starts_with("17h")
            && rest.ends_with('E')
            && rest[3..19].bytes().all(|b| b.is_ascii_hexdigit());
    }
    normalized
        .strip_prefix("_RNvNtCs")
        .and_then(|rest| rest.strip_suffix("_3std3env7__var_os"))
        .is_some_and(|krate| krate.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// What the passing detail adds when the thread rule excused std's read.
const THREAD_RULE_EXCUSED: &str =
    "; std's read of RUST_MIN_STACK when a thread starts is excused: every thread start has a \
     stack size";

/// The thread rule (2026-12-19). Starting a thread through std
/// (`Builder::spawn`, `spawn_scoped`, `spawn_unchecked`) reads
/// `RUST_MIN_STACK` with `std::env::var_os` unless the builder has a stack
/// size; whether that read stays in the candidate's own object depends on the
/// optimizer (std's generic `spawn_unchecked_` inlined into its caller or
/// not), so the symbol alone cannot tell std's dead read from a live one. The
/// proof comes from the candidate's text instead: for a piece allowed to start
/// threads, `std::env::_var_os` (that name only) is excused when its two
/// files, `src/logic.rs` and `src/ffi.rs` (every byte, comments and strings
/// included), hold
/// 1. not the letters `env` anywhere, not even inside a longer word: no path
///    to `std::env`, and no foreign function declared under std's mangled
///    name (`_ZN3std3env7_var_os…`);
/// 2. no identifier `link_name`, `asm`, `global_asm` or `naked_asm`: the
///    ways to reach a symbol by a name written with escapes in a string, so
///    a foreign function is bound by its own identifier, which (1) sees;
/// 3. no identifier `include`, `include_str` or `include_bytes`, and every
///    `mod` opens a module written in place (`mod name {`): no code comes
///    from another file, so a `path` attribute has nothing to act on,
///    whatever made it (`macro_rules!` cannot make an identifier either);
/// 4. no identifier `stack_size` other than a method call (`.stack_size(`),
///    so no `stack_size` of the candidate's own hands back a builder without
///    a size;
/// 5. no identifier beginning with `spawn` other than a method call standing
///    right after `.stack_size(…)`, the round brackets balanced, white space
///    between the tokens and no comment or quote inside.
///
/// A piece allowed to read the environment (`reads_environment`) writes the
/// name of the harness's own item for it, `env_var`: that word is no breach
/// of (1).
///
/// With all five, every thread start has a size, so std's read is code that
/// never runs. `None` = excused; otherwise the first breach, in plain words
/// with the way out. A file that cannot be read fails closed.
pub(crate) fn thread_rule_breach(src: &Path, reads_environment: bool) -> Option<String> {
    let mut files: Vec<(&str, String)> = Vec::new();
    for rel in ["logic.rs", "ffi.rs"] {
        match std::fs::read_to_string(src.join(rel)) {
            // As long as the word it stands for: a line is named by offset.
            Ok(text) if reads_environment => files.push((rel, text.replace("env_var", "sys_var"))),
            Ok(text) => files.push((rel, text)),
            Err(_) => {
                return Some(format!(
                    "src/{rel} could not be read, so whether every thread start has a stack size \
                     is not known"
                ))
            }
        }
    }
    let checks: [fn(&str, &str) -> Option<String>; 5] = [
        |rel, text| {
            text.find("env").map(|at| {
                format!(
                    "line {} of src/{rel} holds the letters `env`: a piece that starts threads may \
                     not write them anywhere in its Rust, not in a name, a comment or a string",
                    line_of(text, at)
                )
            })
        },
        |rel, text| {
            idents(text)
                .find(|&(_, id)| matches!(id, "link_name" | "asm" | "global_asm" | "naked_asm"))
                .map(|(at, id)| {
                    format!(
                        "line {} of src/{rel} uses `{id}`: a piece that starts threads may not \
                         reach a function by a name written in a string",
                        line_of(text, at)
                    )
                })
        },
        |rel, text| {
            idents(text)
                .find(|&(at, id)| {
                    matches!(id, "include" | "include_str" | "include_bytes")
                        || (id == "mod" && !opens_inline_module(text, at))
                })
                .map(|(at, id)| {
                    let what = if id == "mod" {
                        "a module kept in another file (`mod name;`)".to_string()
                    } else {
                        format!("`{id}!`")
                    };
                    format!(
                        "line {} of src/{rel} uses {what}: a piece that starts threads keeps all \
                         its Rust in its two files",
                        line_of(text, at)
                    )
                })
        },
        |rel, text| {
            idents(text)
                .find(|&(at, id)| id == "stack_size" && !is_method_call(text, at, id))
                .map(|(at, _)| {
                    format!(
                        "line {} of src/{rel} uses the name `stack_size` other than as the call \
                         `.stack_size(N)` on a thread builder: name nothing of your own \
                         `stack_size`",
                        line_of(text, at)
                    )
                })
        },
        |rel, text| {
            idents(text)
                .find(|&(at, id)| id.starts_with("spawn") && !is_sized_spawn(text, at, id))
                .map(|(at, _)| {
                    format!(
                        "line {} of src/{rel} starts a thread another way than \
                         `.stack_size(N).spawn(…)` written as one chain: start every thread with \
                         std::thread::Builder::new().stack_size(N).spawn(…), and name nothing of \
                         your own beginning with `spawn`",
                        line_of(text, at)
                    )
                })
        },
    ];
    checks
        .iter()
        .find_map(|check| files.iter().find_map(|(rel, text)| check(rel, text)))
}

/// The identifiers of `text` with their byte offsets: maximal runs of ASCII
/// letters, digits and `_` that do not start with a digit. Any other byte
/// (a non-ASCII letter too) ends a run, so the rule errs towards refusing.
fn idents(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < b.len() {
            if word(b[i]) {
                let start = i;
                while i < b.len() && word(b[i]) {
                    i += 1;
                }
                if !b[start].is_ascii_digit() {
                    return Some((start, &text[start..i]));
                }
            } else {
                i += 1;
            }
        }
        None
    })
}

/// The 1-based line of byte offset `at`.
fn line_of(text: &str, at: usize) -> usize {
    text[..at].bytes().filter(|&b| b == b'\n').count() + 1
}

/// The offset of the last byte before `at` that is not white space.
fn back(text: &str, at: usize) -> Option<usize> {
    text[..at].bytes().rposition(|b| !b.is_ascii_whitespace())
}

/// The offset of the first byte from `at` on that is not white space.
fn ahead(text: &str, at: usize) -> Option<usize> {
    text[at..]
        .bytes()
        .position(|b| !b.is_ascii_whitespace())
        .map(|p| at + p)
}

/// Whether the identifier `id` at `at` is a method call: `.` before it and
/// `(` after it, white space between.
fn is_method_call(text: &str, at: usize, id: &str) -> bool {
    let b = text.as_bytes();
    back(text, at).is_some_and(|p| b[p] == b'.')
        && ahead(text, at + id.len()).is_some_and(|p| b[p] == b'(')
}

/// Whether the `mod` at `at` opens a module written in place: `mod`, a
/// name, `{`, white space between.
fn opens_inline_module(text: &str, at: usize) -> bool {
    let b = text.as_bytes();
    let Some(name) = ahead(text, at + "mod".len()) else {
        return false;
    };
    let Some((start, id)) = idents(&text[name..]).next() else {
        return false;
    };
    start == 0 && ahead(text, name + id.len()).is_some_and(|p| b[p] == b'{')
}

/// Whether the identifier `id` (a `spawn…`) at `at` is a method call that
/// stands right after `.stack_size(…)`: `.stack_size(` … `)` `.` `id` `(`,
/// white space between the tokens, the round brackets balanced, and no
/// comment or quote between `stack_size` and `id`.
fn is_sized_spawn(text: &str, at: usize, id: &str) -> bool {
    let b = text.as_bytes();
    if !is_method_call(text, at, id) {
        return false;
    }
    let Some(dot) = back(text, at) else {
        return false;
    };
    let Some(close) = back(text, dot).filter(|&p| b[p] == b')') else {
        return false;
    };
    let mut depth = 0usize;
    let mut open = None;
    for p in (0..=close).rev() {
        match b[p] {
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    open = Some(p);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(open) = open else {
        return false;
    };
    let stretch = &text[open..at];
    if ["\"", "'", "//", "/*"].iter().any(|s| stretch.contains(s)) {
        return false;
    }
    let Some(end) = back(text, open) else {
        return false;
    };
    let Some(start) = (end + 1).checked_sub("stack_size".len()) else {
        return false;
    };
    &text[start..=end] == "stack_size"
        && (start == 0 || !(b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'_'))
        && is_method_call(text, start, "stack_size")
}

/// The modules of std's platform layer (`std::sys::…`, legacy-mangled path
/// component) that belong to a capability class: what an inlined generic of
/// that class's std module calls.
const PLATFORM_MODULES: [(&str, &str); 4] = [
    ("2fs", "fs"),
    ("3env", "env"),
    ("7process", "process"),
    ("3net", "net"),
];

/// `(archive member, undefined name)` pairs from `nm -u` of a staticlib.
pub(crate) fn undefined_by_member(nm_u_output: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut member = String::new();
    for line in nm_u_output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(header) = trimmed.strip_suffix(':') {
            // `member.o:` (macOS, GNU) or `lib.a(member.o):` (some nm).
            member = match (header.rfind('('), header.strip_suffix(')')) {
                (Some(open), Some(inner)) => inner[open + 1..].to_string(),
                _ => header.to_string(),
            };
            continue;
        }
        if let Some(name) = trimmed.split_whitespace().last() {
            out.push((member.clone(), name.to_string()));
        }
    }
    out
}

/// The `asm!`/`global_asm!`/`naked_asm!` macro uses in Rust source: an
/// identifier token (raw `r#` prefix allowed) followed by `!`, outside
/// comments, strings and char literals. Returns the offending macro names.
pub(crate) fn asm_macros(src: &str) -> Vec<String> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            // Rust block comments nest.
            let mut depth = 0usize;
            while i < b.len() {
                if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if c == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == b'\'' {
            // A char literal ('x', '\n', '\u{..}') — or a lifetime ('a).
            if b.get(i + 2) == Some(&b'\'') {
                i += 3;
                continue;
            }
            if b.get(i + 1) == Some(&b'\\') {
                i += 2;
                while i < b.len() && b[i] != b'\'' {
                    i += 1;
                }
                i += 1;
                continue;
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let mut ident = &src[start..i];
            // Raw strings: r"…", r#"…"#, br#"…"#.
            if matches!(ident, "r" | "br") && matches!(b.get(i), Some(b'"') | Some(b'#')) {
                let mut hashes = 0;
                let mut j = i;
                while b.get(j) == Some(&b'#') {
                    hashes += 1;
                    j += 1;
                }
                if b.get(j) == Some(&b'"') {
                    let close: Vec<u8> = std::iter::once(b'"')
                        .chain(std::iter::repeat_n(b'#', hashes))
                        .collect();
                    j += 1;
                    while j < b.len() && !b[j..].starts_with(&close) {
                        j += 1;
                    }
                    i = (j + close.len()).min(b.len());
                    continue;
                }
                if ident == "r" && hashes == 1 {
                    // Raw identifier `r#asm`.
                    let s2 = j;
                    let mut k = j;
                    while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'_') {
                        k += 1;
                    }
                    ident = &src[s2..k];
                    i = k;
                }
            }
            if matches!(ident, "asm" | "global_asm" | "naked_asm") {
                let mut j = i;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                // `asm !=` is a comparison, not a macro call.
                if b.get(j) == Some(&b'!') && b.get(j + 1) != Some(&b'=') {
                    out.push(format!("{ident}!"));
                } else {
                    // Any other mention names the item — e.g. a renaming
                    // import `use core::arch::asm as z;` then `z!(…)`, which
                    // the macro-call form alone would miss (M4 review).
                    out.push(format!("{ident} (named outside a macro call)"));
                }
            }
            if ident == "arch" {
                // `core::arch` / `std::arch` (or any `…::arch` path): the
                // inline-assembly and intrinsics module, reachable under a
                // renamed import.
                let mut k = start;
                while k > 0 && b[k - 1].is_ascii_whitespace() {
                    k -= 1;
                }
                if k >= 2 && &b[k - 2..k] == b"::" {
                    out.push("`::arch` path".to_string());
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Run the check for the candidate staticlib `staticlib` (built from
/// `crate_dir`), allowing the capability classes the C unit uses.
pub(crate) fn capabilities_check(
    runner: &Runner,
    staticlib: &Path,
    crate_dir: &Path,
    allowed: &BTreeSet<&'static str>,
    program: &ProgramFns,
) -> Result<Check, Error> {
    let crate_name = staticlib
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("lib"))
        .ok_or_else(|| {
            Error::Invariant(format!(
                "cannot derive the crate name from {}",
                staticlib.display()
            ))
        })?
        .to_string();
    let lib_str = staticlib
        .to_str()
        .ok_or_else(|| Error::Invariant(format!("non-UTF-8 path: {}", staticlib.display())))?;
    let out = runner.tool(&["nm".to_string(), "-u".to_string(), lib_str.to_string()])?;
    let pairs = undefined_by_member(&String::from_utf8_lossy(&out));
    let own_prefix = format!("{crate_name}-");
    let macos = cfg!(target_os = "macos");

    let mut own_members = BTreeSet::new();
    let mut offending: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut foreign_calls: BTreeSet<String> = BTreeSet::new();
    let mut foreign_variables: BTreeSet<String> = BTreeSet::new();
    let mut var_os: Option<String> = None;
    for (member, raw) in &pairs {
        if !member.starts_with(&own_prefix) {
            continue;
        }
        own_members.insert(member.clone());
        let name = normalize(raw, macos);
        if program.defined.contains(name) && !program.callable.contains(name) {
            foreign_calls.insert(name.to_string());
            continue;
        }
        if program.variables.contains(name) && !program.usable_variables.contains(name) {
            foreign_variables.insert(name.to_string());
            continue;
        }
        if is_runtime_name(name) {
            offending.insert(name.to_string(), "boundary-runtime");
            continue;
        }
        let class = std_class(name)
            .or_else(|| libc_class(name))
            .or_else(|| is_mach_trap(name).then_some("signal"));
        if let Some(class) = class {
            // Of a class the person allows by name, those names alone.
            let by_name = !harness_core::grants::BY_NAME
                .iter()
                .any(|(c, _)| *c == class)
                || harness_core::allowed::covered(name).is_some();
            if !(allowed.contains(class) && by_name) {
                offending.insert(name.to_string(), class);
                if is_std_var_os(name) {
                    var_os = Some(name.to_string());
                }
            }
        }
    }

    let mut asm: Vec<String> = Vec::new();
    rust_sources(&crate_dir.join("src"), &mut |rel, text| {
        for m in asm_macros(text) {
            asm.push(format!("src/{rel} uses `{m}`"));
        }
    })?;

    // The thread rule: std's own read of RUST_MIN_STACK, excused for a piece
    // allowed to start threads whose text proves every start is sized.
    let mut excused = false;
    let mut thread_breach: Option<String> = None;
    if let (Some(name), true) = (&var_os, allowed.contains("thread")) {
        match thread_rule_breach(&crate_dir.join("src"), allowed.contains("env")) {
            None => {
                offending.remove(name);
                excused = true;
            }
            Some(breach) => thread_breach = Some(breach),
        }
    }

    let mut problems: Vec<String> = Vec::new();
    // What waits for the person's yes: refused for that, with the command.
    let mut waits: BTreeMap<&String, Vec<String>> = BTreeMap::new();
    for (name, command) in &program.ask_first {
        if offending.remove(name).is_some() {
            waits.entry(command).or_default().push(name.clone());
        }
    }
    problems.extend(waits.iter().map(|(command, names)| {
        format!(
            "the candidate does what its C does with {}, which needs your yes first: `{command}` \
             shows what that means",
            names.join(" and ")
        )
    }));
    if own_members.is_empty() {
        problems.push(format!(
            "no archive member of crate `{crate_name}` found in the staticlib — cannot attribute \
             its references"
        ));
    }
    if !offending.is_empty() {
        let total = offending.len();
        let mut listed: Vec<String> = offending
            .iter()
            .take(DETAIL_LIMIT)
            .map(|(name, class)| format!("{name} ({class})"))
            .collect();
        if total > DETAIL_LIMIT {
            listed.push(format!("+{} more", total - DETAIL_LIMIT));
        }
        let lead = thread_breach
            .map(|breach| format!("{breach}; "))
            .unwrap_or_default();
        problems.push(format!(
            "{lead}the candidate references capabilities its C unit does not use: {}",
            listed.join(", ")
        ));
    }
    problems.extend(asm);
    problems.extend(
        foreign_calls
            .iter()
            .take(DETAIL_LIMIT)
            .map(|name| format!("calls {name}, which belongs to a piece it does not depend on")),
    );
    if foreign_calls.len() > DETAIL_LIMIT {
        problems.push(format!(
            "+{} more such calls",
            foreign_calls.len() - DETAIL_LIMIT
        ));
    }
    problems.extend(foreign_variables.iter().take(DETAIL_LIMIT).map(|name| {
        format!(
            "uses the variable {name}, which belongs to another piece and is not one its C uses"
        )
    }));
    if foreign_variables.len() > DETAIL_LIMIT {
        problems.push(format!(
            "+{} more such variables",
            foreign_variables.len() - DETAIL_LIMIT
        ));
    }

    let allowed_note = if allowed.is_empty() {
        "none".to_string()
    } else {
        allowed.iter().copied().collect::<Vec<_>>().join(", ")
    };
    Ok(if problems.is_empty() {
        Check {
            name: CHECK_NAME.into(),
            passed: true,
            detail: format!(
                "no capability beyond the C unit's (allowed: {allowed_note}); no asm{}",
                if excused { THREAD_RULE_EXCUSED } else { "" }
            ),
        }
    } else {
        Check {
            name: CHECK_NAME.into(),
            passed: false,
            detail: problems.join("; "),
        }
    })
}

/// Call `visit(relative path, text)` for every `.rs` file under `dir`,
/// sorted, following no symlink out of `dir`.
fn rust_sources(dir: &Path, visit: &mut dyn FnMut(&str, &str)) -> Result<(), Error> {
    let root = dir.canonicalize().map_err(|e| Error::io(dir, e))?;
    let mut stack = vec![root.clone()];
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(|e| Error::io(&d, e))? {
            let path = entry.map_err(|e| Error::io(&d, e))?.path();
            let Ok(canon) = path.canonicalize() else {
                continue;
            };
            if !canon.starts_with(&root) {
                continue;
            }
            if canon.is_dir() {
                if canon != d {
                    stack.push(canon);
                }
            } else if canon.extension().and_then(|e| e.to_str()) == Some("rs") {
                files.push(canon);
            }
        }
    }
    files.sort();
    files.dedup();
    for file in files {
        let text = std::fs::read_to_string(&file).map_err(|e| Error::io(&file, e))?;
        let rel = file
            .strip_prefix(&root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        visit(&rel, &text);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Regression (M4 security review): a renaming import evaded the
    /// literal `asm!` scan and compiled under the candidate scaffolding.
    #[test]
    fn renamed_inline_assembly_is_caught() {
        let src = "use core::arch::asm as z;\n\
                   #[no_mangle] pub extern \"C\" fn probe() -> u64 {\n\
                   let mut out: u64 = 0; unsafe { z!(\"mov {0}, 7\", out(reg) out); } out }\n";
        let hits = asm_macros(src);
        assert!(hits.iter().any(|h| h.contains("::arch")), "{hits:?}");
        assert!(hits.iter().any(|h| h.starts_with("asm ")), "{hits:?}");
        let glob = "use std::arch::*;\n";
        assert!(!asm_macros(glob).is_empty());
        // Innocent code stays clean (comments and strings are skipped).
        assert!(asm_macros("// core::arch::asm\nlet s = \"asm!\"; let arch_x = 1;\n").is_empty());
    }

    use super::*;
    use crate::testutil::{TempDir, ToolBench};

    #[test]
    fn std_and_libc_classes() {
        assert_eq!(
            std_class("_ZN3std2fs4read5inner17h0123456789abcdefE"),
            Some("fs")
        );
        assert_eq!(
            std_class("_ZN3std3env7_var_os17h0123456789abcdefE"),
            Some("env")
        );
        assert_eq!(
            std_class("_ZN3std4time7Instant3now17h0123456789abcdefE"),
            Some("time")
        );
        assert_eq!(
            std_class("_ZN3std7process4exit17h0123456789abcdefE"),
            Some("process")
        );
        assert_eq!(
            std_class("_ZN3std6thread5sleep17h0123456789abcdefE"),
            Some("thread")
        );
        assert_eq!(std_class("_RNvNtCs1234_3std2fs4read"), Some("fs"));
        // Thread-local storage support is not a capability.
        assert_eq!(
            std_class("_ZN3std6thread5local18panic_access_error17h0123456789abcdefE"),
            None
        );
        assert_eq!(
            std_class("_ZN3std3sys3pal4unix4sync5mutex5Mutex4lock17h0123456789abcdefE"),
            None
        );
        assert_eq!(
            std_class("_ZN4core9panicking5panic17h0123456789abcdefE"),
            None
        );
        assert_eq!(libc_class("fopen"), Some("fs"));
        assert_eq!(libc_class("open$NOCANCEL"), Some("fs"));
        assert_eq!(libc_class("mach_absolute_time"), Some("time"));
        assert_eq!(libc_class("dlsym"), Some("dl"));
        assert_eq!(libc_class("malloc"), None);
        assert_eq!(libc_class("close"), None);
    }

    /// An inlined generic of `std::net` imports std's platform layer, not
    /// `std::net`: still the `net` class. The layer's other modules are not.
    #[test]
    fn std_platform_layer_modules_keep_their_class() {
        assert_eq!(
            std_class(
                "_ZN3std3sys3net10connection6socket9TcpStream7connect5inner17h5ae6b295463cc6e3E"
            ),
            Some("net")
        );
        assert_eq!(
            std_class("_ZN3std3sys2fs4unix4File4open17h0123456789abcdefE"),
            Some("fs")
        );
        assert_eq!(
            std_class("_RNvNtNtCs1234_3std3sys7process5spawn"),
            Some("process")
        );
        assert_eq!(
            std_class("_ZN3std3sys3env6getenv17h0123456789abcdefE"),
            Some("env")
        );
        assert_eq!(
            std_class("_ZN3std3sys5alloc4unix6malloc17h0123456789abcdefE"),
            None
        );
        assert_eq!(
            std_class("_ZN3std3sys4sync5mutex5Mutex4lock17h0123456789abcdefE"),
            None
        );
    }

    #[test]
    fn unit_classes_come_from_its_own_unresolved_calls() {
        let facts: Facts = Facts {
            frontend: "t".into(),
            refs: vec![
                harness_core::facts::RefRecord {
                    from: "f".into(),
                    file: "src/u.c".into(),
                    to: "fopen".into(),
                    refkind: "call".into(),
                    resolved: false,
                },
                harness_core::facts::RefRecord {
                    from: "g".into(),
                    file: "src/other.c".into(),
                    to: "time".into(),
                    refkind: "call".into(),
                    resolved: false,
                },
                harness_core::facts::RefRecord {
                    from: "f".into(),
                    file: "src/u.c".into(),
                    to: "malloc".into(),
                    refkind: "call".into(),
                    resolved: false,
                },
            ],
            ..Facts::default()
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"src/u.c\"]\nsymbols = [\"f\"]\n",
        )
        .expect("unit");
        let classes = unit_classes(&facts, &unit);
        assert_eq!(classes.into_iter().collect::<Vec<_>>(), vec!["fs", "os"]);
    }

    #[test]
    fn nm_u_members_are_attributed() {
        let out = "\nfs_rs-f863.fs_rs.c17c-cgu.0.rcgu.o:\n__ZN3std2fs4read5inner17hebd695181b114834E\n_close\n\n\
                   std-8676.std.aa3e-cgu.0.rcgu.o:\n                 U _open\n\nlibx.a(y.o):\n_z\n";
        let pairs = undefined_by_member(out);
        assert_eq!(
            pairs,
            vec![
                (
                    "fs_rs-f863.fs_rs.c17c-cgu.0.rcgu.o".to_string(),
                    "__ZN3std2fs4read5inner17hebd695181b114834E".to_string()
                ),
                (
                    "fs_rs-f863.fs_rs.c17c-cgu.0.rcgu.o".to_string(),
                    "_close".to_string()
                ),
                (
                    "std-8676.std.aa3e-cgu.0.rcgu.o".to_string(),
                    "_open".to_string()
                ),
                ("y.o".to_string(), "_z".to_string()),
            ]
        );
    }

    #[test]
    fn asm_macro_scan_ignores_comments_strings_and_lookalikes() {
        let src = "// asm!(\"x\")\n/* global_asm! /* nested */ asm! */\nlet s = \"asm!\";\n\
                   let r = r#\"naked_asm!\"#;\nlet c = '!';\nfn asm_helper() {}\n\
                   fn f<'a>(x: &'a u8) {}\n";
        assert!(asm_macros(src).is_empty(), "{:?}", asm_macros(src));
        // Stricter since the M4 security review: ANY bare `asm`-family
        // identifier is rejected (a renaming import is indistinguishable from
        // a variable at the token level), even `let asm = 1; asm != 2`.
        assert_eq!(asm_macros("let asm = 1; let y = asm != 2;\n").len(), 2);
        assert_eq!(
            asm_macros("core::arch::asm!(\"nop\");"),
            vec!["`::arch` path", "asm!"]
        );
        assert_eq!(asm_macros("global_asm ! (\"\");"), vec!["global_asm!"]);
        assert_eq!(asm_macros("r#naked_asm!(\"\")"), vec!["naked_asm!"]);
    }

    /// The executor layout (harness-owned lib.rs, model-written logic.rs +
    /// ffi.rs) with `logic` as given.
    fn candidate(bench: &ToolBench, name: &str, logic: &str, ffi: &str) -> std::path::PathBuf {
        let dir = bench.root().join("fixtures").join(name);
        std::fs::create_dir_all(dir.join("src")).expect("dirs");
        std::fs::write(
            dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n\
                 [profile.release]\npanic = \"abort\"\n"
            ),
        )
        .expect("manifest");
        std::fs::write(
            dir.join("src/lib.rs"),
            "#![deny(unsafe_code)]\n#[forbid(unsafe_code)]\nmod logic;\n#[allow(unsafe_code)]\nmod ffi;\n",
        )
        .expect("lib.rs");
        std::fs::write(dir.join("src/logic.rs"), logic).expect("logic.rs");
        std::fs::write(dir.join("src/ffi.rs"), ffi).expect("ffi.rs");
        dir.canonicalize().expect("canonical")
    }

    const FFI: &str = "#[no_mangle]\npub extern \"C\" fn unit_add(a: i32, b: i32) -> i32 {\n    crate::logic::add(a, b)\n}\n";

    /// Real toolchain: a candidate that reads a file in `logic.rs` is red; a
    /// pure one (thread-local state included) is green; the same file read is
    /// allowed when the C unit itself uses `fs`.
    #[test]
    fn synthetic_candidates_through_the_real_check() {
        let bench = ToolBench::new("caps");
        let none = BTreeSet::new();

        let clean = candidate(
            &bench,
            "clean_rs",
            "use std::cell::RefCell;\nthread_local! { static SEEN: RefCell<Vec<i32>> = RefCell::new(Vec::new()); }\n\
             pub fn add(a: i32, b: i32) -> i32 {\n    SEEN.with(|s| s.borrow_mut().push(a));\n    a.wrapping_add(b)\n}\n",
            FFI,
        );
        let lib = bench.build(&clean);
        let check = capabilities_check(bench.runner(), &lib, &clean, &none, &ProgramFns::default())
            .expect("runs");
        assert!(check.passed, "{}", check.detail);

        let reads = candidate(
            &bench,
            "reads_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    let n = std::fs::read(\"migration/build/u/drv_c.out\").map(|v| v.len()).unwrap_or(0) as i32;\n    a.wrapping_add(b).wrapping_add(n)\n}\n",
            FFI,
        );
        let lib = bench.build(&reads);
        let check = capabilities_check(bench.runner(), &lib, &reads, &none, &ProgramFns::default())
            .expect("runs");
        assert!(!check.passed, "{}", check.detail);
        assert!(check.detail.contains("_ZN3std2fs"), "{}", check.detail);
        assert!(check.detail.contains("(fs)"), "{}", check.detail);

        let fs_ok: BTreeSet<&'static str> = ["fs", "os"].into_iter().collect();
        let check =
            capabilities_check(bench.runner(), &lib, &reads, &fs_ok, &ProgramFns::default())
                .expect("runs");
        assert!(check.passed, "{}", check.detail);

        let clock = candidate(
            &bench,
            "clock_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    let t = std::time::Instant::now().elapsed().as_nanos() as i32;\n    a.wrapping_add(b).wrapping_add(t & 0)\n}\n",
            FFI,
        );
        let lib = bench.build(&clock);
        let check =
            capabilities_check(bench.runner(), &lib, &clock, &fs_ok, &ProgramFns::default())
                .expect("runs");
        assert!(!check.passed, "{}", check.detail);
        assert!(check.detail.contains("(time)"), "{}", check.detail);

        // `std::process::abort` is in no class: green with nothing granted.
        let aborts = candidate(
            &bench,
            "aborts_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    a.wrapping_add(b)\n}\n",
            "#[no_mangle]\npub extern \"C\" fn unit_add(a: i32, b: i32) -> i32 {\n    \
             if a == i32::MIN {\n        std::process::abort();\n    }\n    \
             crate::logic::add(a, b)\n}\n",
        );
        let lib = bench.build(&aborts);
        let check =
            capabilities_check(bench.runner(), &lib, &aborts, &none, &ProgramFns::default())
                .expect("runs");
        assert!(check.passed, "{}", check.detail);
    }

    /// A piece's Rust that starts its threads from one helper called from
    /// two places (what zstd's pool does): std's generic thread start is not
    /// inlined into the helper, so its read of RUST_MIN_STACK stays in the
    /// candidate's object although the builder has a stack size (found on
    /// zstd's `u-pool`, 2026-12-19). `{START}` is the helper's thread start,
    /// `{EXTRA}` a line more in `add`.
    const TWO_STARTS: &str = "use std::sync::Mutex;\nuse std::thread::JoinHandle;\n\n\
        static SEEN: Mutex<Vec<i32>> = Mutex::new(Vec::new());\n\n\
        #[inline(never)]\nfn work(x: i32) {\n    for i in 0..x {\n        \
        SEEN.lock().unwrap_or_else(|p| p.into_inner()).push(i);\n    }\n}\n\n\
        fn start(x: i32) -> Option<JoinHandle<()>> {\n    {START}\n}\n\n\
        pub fn add(a: i32, b: i32) -> i32 {\n    {EXTRA}\n    let mut started = Vec::new();\n    \
        for i in 0..(a & 3) {\n        if let Some(h) = start(i) {\n            started.push(h);\n        \
        }\n    }\n    let last = start(b & 7);\n    for h in started {\n        let _ = h.join();\n    }\n    \
        if let Some(h) = last {\n        let _ = h.join();\n    }\n    a.wrapping_add(b)\n}\n";

    const SIZED: &str =
        "std::thread::Builder::new()\n        .stack_size(2 * 1024 * 1024)\n        \
                         .spawn(move || work(x))\n        .ok()";

    fn two_starts(start: &str, extra: &str) -> String {
        TWO_STARTS
            .replace("{START}", start)
            .replace("{EXTRA}", extra)
    }

    /// Real toolchain, the thread rule: the candidate that keeps std's read
    /// although every start is sized is green for a piece allowed to start
    /// threads (and says the read was excused); the same with a variable
    /// named `env`, with `std::thread::spawn`, or calling
    /// `std::env::var_os` itself is red and says why; a sized one that also
    /// reaches the environment another way (`_NSGetEnviron`, no `env` in
    /// its text) is red for that name; without the thread grant nothing is
    /// excused and no rule is said.
    #[test]
    fn a_thread_started_without_a_stack_size_is_red_and_says_why() {
        let bench = ToolBench::new("caps-thread");
        let threads: BTreeSet<&'static str> = ["thread"].into_iter().collect();
        let check = |name: &str, logic: &str, ffi: &str, allowed: &BTreeSet<&'static str>| {
            let dir = candidate(&bench, name, logic, ffi);
            let lib = bench.build(&dir);
            capabilities_check(bench.runner(), &lib, &dir, allowed, &ProgramFns::default())
                .expect("runs")
        };

        let sized = check("sized_rs", &two_starts(SIZED, ""), FFI, &threads);
        assert!(sized.passed, "{}", sized.detail);
        assert!(
            sized.detail.ends_with(THREAD_RULE_EXCUSED),
            "{}",
            sized.detail
        );

        let named = check(
            "named_rs",
            &two_starts(SIZED, "let env = a ^ b;\n    let a = a ^ env ^ b;"),
            FFI,
            &threads,
        );
        assert!(!named.passed, "{}", named.detail);
        assert!(
            named.detail.starts_with(
                "line 21 of src/logic.rs holds the letters `env`: a piece that starts threads \
                 may not write them anywhere in its Rust, not in a name, a comment or a string; \
                 the candidate references capabilities its C unit does not use: "
            ),
            "{}",
            named.detail
        );
        assert!(
            named.detail.contains("_ZN3std3env7_var_os"),
            "{}",
            named.detail
        );

        let plain = check(
            "plain_rs",
            &two_starts("Some(std::thread::spawn(move || work(x)))", ""),
            FFI,
            &threads,
        );
        assert!(!plain.passed, "{}", plain.detail);
        assert!(
            plain.detail.starts_with(
                "line 14 of src/logic.rs starts a thread another way than \
                 `.stack_size(N).spawn(…)` written as one chain: start every thread with \
                 std::thread::Builder::new().stack_size(N).spawn(…), and name nothing of your \
                 own beginning with `spawn`; the candidate references capabilities"
            ),
            "{}",
            plain.detail
        );
        assert!(plain.detail.contains("(env)"), "{}", plain.detail);

        let reads = check(
            "reads_rs",
            &two_starts(
                SIZED,
                "let a = a ^ (std::env::var_os(\"X\").is_some() as i32);",
            ),
            FFI,
            &threads,
        );
        assert!(!reads.passed, "{}", reads.detail);
        assert!(
            reads
                .detail
                .starts_with("line 21 of src/logic.rs holds the letters `env`"),
            "{}",
            reads.detail
        );

        let other = check(
            "other_rs",
            &two_starts(SIZED, ""),
            "use core::ffi::c_char;\n\
             extern \"C\" {\n    fn _NSGetEnviron() -> *mut *mut *mut c_char;\n}\n\
             #[no_mangle]\npub extern \"C\" fn unit_add(a: i32, b: i32) -> i32 {\n    \
             let seen = unsafe { _NSGetEnviron() }.is_null() as i32;\n    \
             crate::logic::add(a, b).wrapping_add(seen)\n}\n",
            &threads,
        );
        assert!(!other.passed, "{}", other.detail);
        assert!(
            other.detail.contains("_NSGetEnviron (env)"),
            "{}",
            other.detail
        );
        assert!(!other.detail.contains("_var_os"), "{}", other.detail);

        let ungranted = check(
            "ungranted_rs",
            &two_starts(SIZED, ""),
            FFI,
            &BTreeSet::new(),
        );
        assert!(!ungranted.passed, "{}", ungranted.detail);
        assert!(
            ungranted
                .detail
                .starts_with("the candidate references capabilities its C unit does not use: "),
            "{}",
            ungranted.detail
        );
        assert!(ungranted.detail.contains("_var_os"), "{}", ungranted.detail);
        assert!(
            ungranted.detail.contains("(thread)"),
            "{}",
            ungranted.detail
        );
    }

    /// The thread rule on the text alone, one breach at a time: the sized
    /// chain passes (white space between its tokens, nested brackets); the
    /// letters `env` anywhere, a name for a symbol written in a string
    /// (`link_name`, `asm!`, `global_asm!`), code from another file
    /// (`include!`, `mod name;`), a `stack_size` or a `spawn…` of the
    /// piece's own, `spawn_unchecked` without a size, a comment inside the
    /// chain: each refused with its line; a missing file fails closed.
    #[test]
    fn the_thread_rule_reads_every_byte_of_the_two_files() {
        let tmp = TempDir::new("caps-thread-rule");
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).expect("src");
        let ffi_ok = "#[no_mangle]\npub extern \"C\" fn f() {}\n";
        let breach = |logic: &str, ffi: &str| {
            std::fs::write(src.join("logic.rs"), logic).expect("logic");
            std::fs::write(src.join("ffi.rs"), ffi).expect("ffi");
            thread_rule_breach(&src, false)
        };
        let ok = "pub fn go() -> bool {\n    std::thread::Builder::new()\n        \
                  .stack_size((1 << 20) * (2 + 0))\n        .spawn(|| ())\n        .is_ok()\n}\n\
                  mod inner {\n    pub fn s() -> usize { 1 }\n}\n\
                  macro_rules! twice { ($e:expr) => { $e + $e } }\n\
                  pub fn t() -> usize { twice!(inner::s()) }\n\
                  pub fn u() -> bool {\n    std::thread::scope(|s| {\n        \
                  std::thread::Builder::new().stack_size(4096).spawn_scoped(s, || ()).is_ok()\n    \
                  })\n}\n";
        assert_eq!(breach(ok, ffi_ok), None);
        let starts = |logic: &str, ffi: &str| breach(logic, ffi).unwrap_or_default();

        // 1. The letters `env`, wherever they are.
        for (text, line) in [
            ("use std::env;\n", 1),
            ("// the environment\n", 1),
            ("\n\nconst S: &str = \"HOME_env\";\n", 3),
            ("fn r#env() {}\n", 1),
        ] {
            assert!(
                starts(&format!("{ok}{text}"), ffi_ok).starts_with(&format!(
                    "line {} of src/logic.rs holds the letters `env`",
                    ok.lines().count() + line
                )),
                "{text}"
            );
        }
        let mangled = "extern \"Rust\" {\n    fn _ZN3std3env7_var_os17h2d2f9b79b0e6ab7cE();\n}\n";
        assert!(
            starts(ok, mangled).starts_with("line 2 of src/ffi.rs holds the letters `env`"),
            "{mangled}"
        );
        // 2. A symbol named in a string, escapes and all.
        let escaped = "extern \"Rust\" {\n    \
                       #[link_name = \"_ZN3std3\\x65nv7_var_os17h2d2f9b79b0e6ab7cE\"]\n    \
                       fn read();\n}\n";
        assert_eq!(
            breach(ok, escaped).as_deref(),
            Some(
                "line 2 of src/ffi.rs uses `link_name`: a piece that starts threads may not reach \
                 a function by a name written in a string"
            )
        );
        for (text, id) in [
            ("core::arch::global_asm!(\".globl x\");\n", "global_asm"),
            ("fn f() { unsafe { core::arch::asm!(\"bl x\") } }\n", "asm"),
        ] {
            assert!(
                starts(ok, text).starts_with(&format!("line 1 of src/ffi.rs uses `{id}`")),
                "{text}"
            );
        }
        // 3. Code from another file.
        for (text, what) in [
            ("include!(\"other.rs\");\n", "`include!`"),
            (
                "const B: &[u8] = include_bytes!(\"x\");\n",
                "`include_bytes!`",
            ),
            (
                "mod other;\n",
                "a module kept in another file (`mod name;`)",
            ),
            (
                "#[path = \"/elsewhere.rs\"]\nmod other;\n",
                "a module kept in another file",
            ),
        ] {
            assert!(
                starts(ok, &format!("{ffi_ok}{text}")).contains(&format!("src/ffi.rs uses {what}")),
                "{text}"
            );
        }
        // 4. A `stack_size` of the piece's own hands back an unsized builder.
        let own = "struct X;\nimpl X {\n    fn stack_size(self, _: usize) -> std::thread::Builder \
                   {\n        std::thread::Builder::new()\n    }\n}\n\
                   pub fn go() -> bool {\n    X.stack_size(1).spawn(|| ()).is_ok()\n}\n";
        assert!(
            starts(own, ffi_ok).starts_with(
                "line 3 of src/logic.rs uses the name `stack_size` other than as the call \
                 `.stack_size(N)` on a thread builder: name nothing of your own `stack_size`"
            ),
            "{own}"
        );
        // 5. Every `spawn…` is the sized chain's method.
        for (text, line) in [
            ("pub fn go() { let _ = std::thread::spawn(|| ()); }\n", 1),
            ("pub fn go() {\n    std::thread::scope(|s| { s.spawn(|| ()); });\n}\n", 2),
            ("use std::thread::spawn as s;\n", 1),
            ("fn spawn_all() {}\n", 1),
            (
                "pub fn go() {\n    let b = std::thread::Builder::new().stack_size(9);\n    \
                 let _ = b.spawn(|| ());\n}\n",
                3,
            ),
            (
                "pub fn go() {\n    let _ = std::thread::Builder::new().stack_size(9) // x\n        \
                 .spawn(|| ());\n}\n",
                3,
            ),
            (
                "pub fn go() {\n    let _ = std::thread::Builder::new().stack_size(9).name(\
                 String::new()).spawn(|| ());\n}\n",
                2,
            ),
        ] {
            assert!(
                starts(text, ffi_ok).starts_with(&format!(
                    "line {line} of src/logic.rs starts a thread another way than \
                     `.stack_size(N).spawn(…)` written as one chain"
                )),
                "{text}: {:?}",
                breach(text, ffi_ok)
            );
        }
        let unchecked = "pub fn go() {\n    \
                         let _ = unsafe { std::thread::Builder::new().spawn_unchecked(|| ()) };\n}\n";
        assert!(
            starts(ok, unchecked).starts_with("line 2 of src/ffi.rs starts a thread another way"),
            "{unchecked}"
        );
        // A piece allowed to read the environment names the harness's item
        // for it; std's own way, and any other mention, stays a breach.
        let reads = |logic: &str| {
            std::fs::write(src.join("logic.rs"), logic).expect("logic");
            std::fs::write(src.join("ffi.rs"), ffi_ok).expect("ffi");
            thread_rule_breach(&src, true)
        };
        let item = "pub fn v() -> bool {\n    crate::sys::env_var(c\"A\").is_some()\n}\n";
        assert_eq!(reads(item), None);
        assert!(breach(item, ffi_ok).is_some());
        assert!(
            reads("pub fn v() -> bool {\n    std::env::var(\"A\").is_ok()\n}\n")
                .is_some_and(|b| b.starts_with("line 2 of src/logic.rs holds the letters `env`"))
        );
        // A file that cannot be read fails closed.
        std::fs::remove_file(src.join("ffi.rs")).expect("rm");
        assert!(thread_rule_breach(&src, false)
            .is_some_and(|b| b.starts_with("src/ffi.rs could not be read")));
    }

    /// Only std's `std::env::_var_os` can be excused, in either mangling.
    #[test]
    fn only_std_var_os_is_the_excusable_name() {
        assert!(is_std_var_os("_ZN3std3env7_var_os17h2d2f9b79b0e6ab7cE"));
        assert!(is_std_var_os("_RNvNtCs1Y7DaGC1cwg_3std3env7__var_os"));
        for other in [
            "_ZN3std3env4_var17h2d2f9b79b0e6ab7cE",
            "_ZN3std3env7_var_os17h2d2f9b79b0e6ab7cEx",
            "_ZN3std3env7_var_os17hzzzzzzzzzzzzzzzzE",
            "_ZN3std3env11set_var_os17h2d2f9b79b0e6ab7cE",
            "_RNvNtCs1Y7DaGC1cwg_3std3env4vars",
            "_ZN3std3sys3env6getenv17h2d2f9b79b0e6ab7cE",
        ] {
            assert!(!is_std_var_os(other), "{other}");
        }
    }

    /// `std::process::abort` is in no class, in either mangling (names as
    /// the toolchain gave them, 2026-12-16: the legacy one is what a
    /// candidate's staticlib needs from std; std ships legacy-mangled, so
    /// the v0 shape is from a module `process` with a fn `abort` built with
    /// `-C symbol-mangling-version=v0`, its crate segment read as `3std`).
    /// Everything else of `std::process` stays `process`.
    #[test]
    fn std_process_abort_is_in_no_class_and_nothing_else_of_process_is() {
        for abort in [
            "_ZN3std7process5abort17hd520a7101c5fdc83E",
            "_ZN3std7process5abort17hd520a7101c5fdc83E.llvm.123",
            "_RNvNtCs1I0J2dNgGkT_3std7process5abort",
            "_RNvNtC3std7process5abort",
        ] {
            assert!(is_process_abort(abort), "{abort}");
            assert_eq!(std_class(abort), None, "{abort}");
        }
        for other in [
            "_ZN3std7process4exit17h0dabe4f5f6de9a0cE",
            "_ZN3std3sys7process4unix6common7Command3new17hd0b854c5bb2c218dE",
            "_ZN3std7process7Command3new17h0123456789abcdefE",
            "_ZN3std7process2id17h0123456789abcdefE",
            "_ZN3std7process9abort_all17h0123456789abcdefE",
            "_ZN3std7process5abort5inner17h0123456789abcdefE",
            "_RNvNtCs1I0J2dNgGkT_3std7process4exit",
            "_RNvNtCs1I0J2dNgGkT_3std7process9abort_all",
            "_RNvNtNtCs1I0J2dNgGkT_3std7process5abort5inner",
        ] {
            assert!(!is_process_abort(other), "{other}");
            assert_eq!(std_class(other), Some("process"), "{other}");
        }
        // The same path in another crate is not std's.
        assert!(!is_process_abort(
            "_RNvNtCs1I0J2dNgGkT_11abort_probe7process5abort"
        ));
    }

    /// Design B §B.8: a candidate that re-protects memory (here `mprotect`
    /// declared in its own shim) could unguard the boundary check's pages, so
    /// it is red unless the C unit itself maps or protects memory.
    #[test]
    fn a_candidate_that_reprotects_memory_is_red() {
        let bench = ToolBench::new("caps-mem");
        let ffi =
            "extern \"C\" {\n    fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;\n}\n\
                   #[no_mangle]\npub extern \"C\" fn unit_add(a: i32, b: i32) -> i32 {\n    \
                   let r = unsafe { mprotect(std::ptr::null_mut(), 0, 3) };\n    \
                   crate::logic::add(a, b).wrapping_add(r & 0)\n}\n";
        let dir = candidate(
            &bench,
            "unguard_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    a.wrapping_add(b)\n}\n",
            ffi,
        );
        let lib = bench.build(&dir);
        let none = BTreeSet::new();
        let check = capabilities_check(bench.runner(), &lib, &dir, &none, &ProgramFns::default())
            .expect("runs");
        assert!(!check.passed, "{}", check.detail);
        assert!(check.detail.contains("mprotect (mem)"), "{}", check.detail);
        let mem_ok: BTreeSet<&'static str> = ["mem"].into_iter().collect();
        let check = capabilities_check(bench.runner(), &lib, &dir, &mem_ok, &ProgramFns::default())
            .expect("runs");
        assert!(check.passed, "{}", check.detail);
    }

    /// Design B §B.8: the runtime's entry points and the coverage callbacks
    /// are never a candidate's to reference, and a boundary-checked unit's
    /// candidate is never granted `mem` or `signal` even when its C uses them.
    #[test]
    fn runtime_names_are_always_red_and_boundary_units_never_get_signal() {
        let bench = ToolBench::new("caps-rt");
        let ffi = "extern \"C\" {\n    fn ruharness_exit();\n}\n\
                   #[no_mangle]\npub extern \"C\" fn unit_add(a: i32, b: i32) -> i32 {\n    \
                   unsafe { ruharness_exit() };\n    crate::logic::add(a, b)\n}\n";
        let dir = candidate(
            &bench,
            "rt_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    a.wrapping_add(b)\n}\n",
            ffi,
        );
        let lib = bench.build(&dir);
        let all: BTreeSet<&'static str> = CLASSES.iter().map(|c| c.name).collect();
        let check = capabilities_check(bench.runner(), &lib, &dir, &all, &ProgramFns::default())
            .expect("runs");
        assert!(!check.passed, "{}", check.detail);
        assert!(
            check.detail.contains("ruharness_exit (boundary-runtime)"),
            "{}",
            check.detail
        );

        let facts = Facts {
            frontend: "t".into(),
            refs: vec![harness_core::facts::RefRecord {
                file: "u.c".into(),
                from: "f".into(),
                to: "signal".into(),
                resolved: false,
                refkind: "call".into(),
            }],
            ..Facts::default()
        };
        let mut plain: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"u.c\"]\nsymbols = [\"f\"]\n",
        )
        .expect("unit");
        assert!(!unit_classes(&facts, &plain).contains("signal"));
        plain.say_yes(harness_core::allowed::Permission::Signals);
        assert!(unit_classes(&facts, &plain).contains("signal"));
        let mut opted: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"u.c\"]\nsymbols = [\"f\"]\n\
             [oracle]\nkind = \"c-abi-differential\"\nboundary = true\n",
        )
        .expect("unit");
        opted.say_yes(harness_core::allowed::Permission::Signals);
        assert!(!unit_classes(&facts, &opted).contains("signal"));
        assert!(is_mach_trap("_kernelrpc_mach_vm_protect_trap") && is_mach_trap("mach_msg2_trap"));
        assert!(!is_mach_trap("mach_absolute_time"));
    }

    /// A yes gives the names it is about and no others of their class: a Rust
    /// that calls `sigaction` with the yes for signals, or `setenv` with the
    /// one for the environment, is refused, and one whose C needs a yes it
    /// has not had is told that, with the command.
    #[test]
    fn a_yes_gives_its_own_names_and_no_other_of_their_class() {
        use harness_core::allowed::Permission;
        let bench = ToolBench::new("caps-yes");
        let calls = |names: &[&str]| Facts {
            frontend: "t".into(),
            refs: names
                .iter()
                .map(|name| harness_core::facts::RefRecord {
                    file: "u.c".into(),
                    from: "f".into(),
                    to: (*name).into(),
                    resolved: false,
                    refkind: "call".into(),
                })
                .collect(),
            ..Facts::default()
        };
        let unit = |yes: Option<Permission>| {
            let mut unit: Unit = toml::from_str(
                "id = \"u\"\nstatus = \"pending\"\nfiles = [\"u.c\"]\nsymbols = [\"f\"]\n",
            )
            .expect("unit");
            if let Some(yes) = yes {
                unit.say_yes(yes);
            }
            unit
        };
        let rust = |name: &str, decl: &str, call: &str| {
            let ffi = format!(
                "use core::ffi::{{c_char, c_int, c_void}};\n#[allow(unused_imports)]\n\
                 use c_void as _;\nextern \"C\" {{\n    {decl}\n}}\n#[no_mangle]\n\
                 pub extern \"C\" fn unit_add(a: i32, b: i32) -> i32 {{\n    \
                 let n = unsafe {{ {call} }};\n    crate::logic::add(a, b).wrapping_add(n)\n}}\n\
                 #[allow(dead_code)]\ntype Text = *const c_char;\n#[allow(dead_code)]\n\
                 type Number = c_int;\n"
            );
            let dir = candidate(
                &bench,
                name,
                "pub fn add(a: i32, b: i32) -> i32 {\n    a.wrapping_add(b)\n}\n",
                &ffi,
            );
            (bench.build(&dir), dir)
        };
        let judged =
            |(lib, dir): &(std::path::PathBuf, std::path::PathBuf), facts: &Facts, unit: &Unit| {
                capabilities_check(
                    bench.runner(),
                    lib,
                    dir,
                    &unit_classes(facts, unit),
                    &ProgramFns::default().asking(facts, unit, Some("t-x")),
                )
                .expect("runs")
            };
        let signal = "fn signal(s: c_int, h: usize) -> usize;";
        let handles = rust("signal_rs", signal, "signal(2, 0) as i32");
        let masks = rust(
            "sigaction_rs",
            "fn sigaction(s: c_int, new: *const c_void, old: *mut c_void) -> c_int;",
            "sigaction(2, core::ptr::null(), core::ptr::null_mut())",
        );
        let facts = calls(&["signal"]);
        let yes = unit(Some(Permission::Signals));
        let check = judged(&handles, &facts, &yes);
        assert!(check.passed, "{}", check.detail);
        let check = judged(&masks, &facts, &yes);
        assert!(!check.passed, "{}", check.detail);
        assert!(
            check
                .detail
                .contains("capabilities its C unit does not use: sigaction"),
            "{}",
            check.detail
        );
        // Without the yes: what is missing is the yes, not the C's use.
        let check = judged(&handles, &facts, &unit(None));
        assert!(!check.passed);
        assert!(
            check.detail.contains(
                "the candidate does what its C does with signal, which needs your yes first: \
                 `harness allow u signals --tool t-x` shows what that means"
            ),
            "{}",
            check.detail
        );
        assert!(!check.detail.contains("does not use"), "{}", check.detail);

        let sets = rust(
            "setenv_rs",
            "fn setenv(n: *const c_char, v: *const c_char, o: c_int) -> c_int;",
            "setenv(c\"A\".as_ptr(), c\"1\".as_ptr(), 1)",
        );
        let reads = rust(
            "getenv_rs",
            "fn getenv(n: *const c_char) -> *mut c_char;",
            "getenv(c\"A\".as_ptr()).is_null() as i32",
        );
        let facts = calls(&["getenv"]);
        let yes = unit(Some(Permission::Environment));
        let check = judged(&reads, &facts, &yes);
        assert!(check.passed, "{}", check.detail);
        let check = judged(&sets, &facts, &yes);
        assert!(!check.passed, "{}", check.detail);
        assert!(check.detail.contains("setenv"), "{}", check.detail);
    }

    #[test]
    fn asm_in_the_shim_is_red_without_building() {
        let tmp = TempDir::new("caps-asm");
        std::fs::create_dir_all(tmp.path().join("src")).expect("src");
        std::fs::write(
            tmp.path().join("src/ffi.rs"),
            "core::arch::global_asm!(\".globl _x\");\n",
        )
        .expect("ffi.rs");
        let mut found = Vec::new();
        rust_sources(&tmp.path().join("src"), &mut |rel, text| {
            for m in asm_macros(text) {
                found.push(format!("{rel}:{m}"));
            }
        })
        .expect("walks");
        assert_eq!(
            found,
            vec![
                "ffi.rs:`::arch` path".to_string(),
                "ffi.rs:global_asm!".to_string()
            ]
        );
    }
}
