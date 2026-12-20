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
        }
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

/// Whether a name is std's own thread start, under its platform layer
/// (`std::sys::thread::…`, `std::sys::pal::…::thread::…`), which
/// [`std_class`] puts in no class: what a candidate's crate calls when it
/// starts a thread, beside `std::thread`'s own names.
fn is_std_thread_start(normalized: &str) -> bool {
    match normalized.strip_prefix("_ZN3std3sys") {
        Some(rest) => rest.starts_with("6thread") || rest.contains("6thread6Thread3new"),
        None => normalized.starts_with("_R") && normalized.contains("_3std3sys6thread"),
    }
}

/// The words a red capabilities check leads with when a piece allowed to
/// start threads reads the environment through std and starts a thread:
/// `std::thread::spawn`, and a `Builder` without a
/// stack size, read `RUST_MIN_STACK` inside the standard library, in the
/// candidate's own object, where the check cannot tell it from the piece's
/// own read. The mangled names follow, for the record.
pub(crate) const THREAD_ENV_HINT: &str = "it starts a thread with std::thread::spawn (or a \
    Builder without a stack size), which reads an environment variable inside the standard \
    library: start each thread with std::thread::Builder::new().stack_size(…).spawn(…) instead \
    (2 MiB when the C sets no size); ";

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
    let mut starts_threads = false;
    let mut std_env_read = false;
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
        let std = std_class(name);
        let class = std
            .or_else(|| libc_class(name))
            .or_else(|| is_mach_trap(name).then_some("signal"));
        if class == Some("thread") || is_std_thread_start(name) {
            starts_threads = true;
        }
        if let Some(class) = class {
            if !allowed.contains(class) {
                offending.insert(name.to_string(), class);
                std_env_read |= std == Some("env");
            }
        }
    }

    let mut asm: Vec<String> = Vec::new();
    rust_sources(&crate_dir.join("src"), &mut |rel, text| {
        for m in asm_macros(text) {
            asm.push(format!("src/{rel} uses `{m}`"));
        }
    })?;

    let mut problems: Vec<String> = Vec::new();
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
        let lead = if starts_threads && std_env_read && allowed.contains("thread") {
            THREAD_ENV_HINT
        } else {
            ""
        };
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
            detail: format!("no capability beyond the C unit's (allowed: {allowed_note}); no asm"),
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

    /// Real toolchain: a piece allowed to start threads that starts one with
    /// `std::thread::spawn` is red for the environment read std makes inside
    /// it, and the detail says so in words before the mangled names; the
    /// same thread started with a stack size is green. Without the thread
    /// grant, the words are not said (starting threads is the fault).
    #[test]
    fn a_thread_started_without_a_stack_size_is_red_and_says_why() {
        let bench = ToolBench::new("caps-thread");
        let threads: BTreeSet<&'static str> = ["thread"].into_iter().collect();
        let plain = candidate(
            &bench,
            "spawn_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    \
             std::thread::spawn(move || a.wrapping_add(b)).join().unwrap_or(0)\n}\n",
            FFI,
        );
        let lib = bench.build(&plain);
        let check = capabilities_check(
            bench.runner(),
            &lib,
            &plain,
            &threads,
            &ProgramFns::default(),
        )
        .expect("runs");
        assert!(!check.passed, "{}", check.detail);
        assert!(
            check.detail.starts_with(THREAD_ENV_HINT),
            "{}",
            check.detail
        );
        assert!(check.detail.contains("_ZN3std3env"), "{}", check.detail);
        assert!(check.detail.contains("(env)"), "{}", check.detail);
        let check = capabilities_check(
            bench.runner(),
            &lib,
            &plain,
            &BTreeSet::new(),
            &ProgramFns::default(),
        )
        .expect("runs");
        assert!(!check.passed, "{}", check.detail);
        assert!(!check.detail.contains(THREAD_ENV_HINT), "{}", check.detail);
        assert!(check.detail.contains("(thread)"), "{}", check.detail);

        let sized = candidate(
            &bench,
            "sized_rs",
            "pub fn add(a: i32, b: i32) -> i32 {\n    \
             std::thread::Builder::new()\n        .stack_size(2 * 1024 * 1024)\n        \
             .spawn(move || a.wrapping_add(b))\n        .map(|h| h.join().unwrap_or(0))\n        \
             .unwrap_or(0)\n}\n",
            FFI,
        );
        let lib = bench.build(&sized);
        let check = capabilities_check(
            bench.runner(),
            &lib,
            &sized,
            &threads,
            &ProgramFns::default(),
        )
        .expect("runs");
        assert!(check.passed, "{}", check.detail);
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
                to: "sigaction".into(),
                resolved: false,
                refkind: "call".into(),
            }],
            ..Facts::default()
        };
        let plain: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"u.c\"]\nsymbols = [\"f\"]\n",
        )
        .expect("unit");
        assert!(unit_classes(&facts, &plain).contains("signal"));
        let opted: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"u.c\"]\nsymbols = [\"f\"]\n\
             [oracle]\nkind = \"c-abi-differential\"\nboundary = true\n",
        )
        .expect("unit");
        assert!(!unit_classes(&facts, &opted).contains("signal"));
        assert!(is_mach_trap("_kernelrpc_mach_vm_protect_trap") && is_mach_trap("mach_msg2_trap"));
        assert!(!is_mach_trap("mach_absolute_time"));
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
