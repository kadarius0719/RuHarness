//! The words of a failed `sanitizers` check: what the sanitizer said, short
//! and the same on every run.
//!
//! Until 2026-12-21 the check said only "sanitizer reported errors", so the
//! writer of the test program had to guess the fault and its place (zstd's
//! `u-zstd_compress_superblock`). A report is long and holds what differs
//! from run to run (addresses, the process id, thread numbers, a dump of
//! memory), and the words of a check end up in the next question, whose
//! identity must not change when the same test program is checked again: so
//! the lines that say what happened are kept, an address reads `<address>`,
//! and the rest is left out.
//!
//! No symbolizer runs (`symbolize=0`: on macOS it would start `atos`, which
//! asks the person for a password). AddressSanitizer then gives each stack
//! frame as a position in the program, and the harness looks the function
//! up itself in the program's own symbol table (`nm`, which reads the file
//! and touches no process).

use crate::exec::{RunFailure, RunOutput, Runner};
use crate::scrub::Scrubber;
use harness_core::error::Error;
use harness_core::verdict::Check;
use std::path::Path;

/// The environment of a run under the sanitizers that is judged on their
/// report alone: no symbolizer. Nothing else is set, so what is reported is
/// what always was.
pub(crate) const ENV: [(&str, &str); 2] = [
    ("ASAN_OPTIONS", "symbolize=0"),
    ("UBSAN_OPTIONS", "symbolize=0"),
];

/// What a failed check's detail leads with when a sanitizer reported.
const LEAD: &str = "sanitizer reported errors";

/// At most this many lines of a report are shown.
const MAX_LINES: usize = 8;
/// At most this many characters of one line (machine paths already short).
const MAX_LINE: usize = 300;
/// At most this many functions of one stack.
const MAX_FRAMES: usize = 4;
/// At most this many characters in all: under the bound of a check's detail
/// in a repair question, so its end is never cut there.
const MAX_WORDS: usize = 900;

/// The `sanitizers` check of `run`, the test program `bin` built with the
/// sanitizers and linked with the C: it passes when the run ended well.
pub(crate) fn check(
    runner: &Runner,
    bin: &Path,
    run: Result<RunOutput, RunFailure>,
) -> Result<Check, Error> {
    let (passed, detail) = match run {
        Ok(_) => (true, "asan+ubsan clean".to_string()),
        Err(RunFailure::Exited { code, stderr, .. }) => {
            let functions = if reported(&stderr) {
                functions_of(runner, bin)?
            } else {
                Vec::new()
            };
            // Machine paths go before any line is cut, so where a line is cut
            // does not depend on where the project lies.
            let text = Scrubber::from_env(&runner.root).apply(&String::from_utf8_lossy(&stderr));
            (false, failure_words(code, &text, bin, &functions))
        }
        Err(timeout @ RunFailure::TimedOut { .. }) => (false, timeout.to_string()),
        Err(other @ (RunFailure::NotStarted(_) | RunFailure::Failed(_))) => {
            (false, format!("with the sanitizers on, {other}"))
        }
    };
    Ok(Check {
        name: "sanitizers".into(),
        passed,
        detail,
    })
}

/// Whether a sanitizer reported anything in `stderr`.
pub(crate) fn reported(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).lines().any(is_report_line)
}

/// How AddressSanitizer names what it stops a program for when that is a
/// wrong use of memory; what is not here is none for sure (memory or stack
/// that ran out, a signal the program sent itself).
const MEMORY_FAULTS: [&str; 14] = [
    "buffer-overflow",
    "buffer-underflow",
    "container-overflow",
    "intra-object-overflow",
    "use-after",
    "double-free",
    "attempting free",
    "mismatch",
    "negative-size-param",
    "param-overlap",
    "bad-malloc_usable_size",
    "unknown-crash",
    "SEGV",
    "BUS",
];

/// The same of UndefinedBehaviorSanitizer, which stops a program for much
/// that is no use of memory at all: only its words for a read or a write
/// where there is no such object.
const UNDEFINED_MEMORY_FAULTS: [&str; 5] = [
    "load of null pointer",
    "store to null pointer",
    "within null pointer",
    "with insufficient space",
    "out of bounds",
];

/// Whether `stderr` holds a report of a wrong use of memory: the one thing
/// that lets the judge's words speak of a fault in memory.
pub(crate) fn memory_fault(stderr: &[u8]) -> bool {
    let kinds: [(&str, &[&str]); 2] = [
        ("ERROR: AddressSanitizer: ", &MEMORY_FAULTS),
        (": runtime error: ", &UNDEFINED_MEMORY_FAULTS),
    ];
    String::from_utf8_lossy(stderr).lines().any(|line| {
        kinds.iter().any(|(lead, faults)| {
            (line.split_once(lead)).is_some_and(|(_, what)| faults.iter().any(|f| what.contains(f)))
        })
    })
}

/// The words of a run that ended badly: the report, or, when no sanitizer
/// reported, how the run ended and the last thing it said.
fn failure_words(code: Option<i32>, text: &str, bin: &Path, functions: &[(u64, String)]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if let Some(start) = lines.iter().position(|l| is_report_line(l)) {
        return format!(
            "{LEAD}:\n{}",
            report_lines(&lines[start..], bin, functions).join("\n")
        );
    }
    let ended = match code {
        Some(code) => format!("ended with exit status {code}"),
        None => "was ended by a signal".to_string(),
    };
    let last = lines.iter().rev().map(|l| l.trim()).find(|l| !l.is_empty());
    match last {
        Some(last) => format!(
            "with the sanitizers on the program {ended}, and no sanitizer said why; the last \
             line on its error stream: {}",
            cut(&stable(last))
        ),
        None => format!(
            "with the sanitizers on the program {ended}, and no sanitizer said why; its error \
             stream was empty"
        ),
    }
}

/// A line that starts a sanitizer's report.
pub(crate) fn is_report_line(line: &str) -> bool {
    (line.contains("ERROR: ") && line.contains("Sanitizer"))
        || line.contains(": runtime error: ")
        || line.starts_with("SUMMARY: ")
}

/// `line` without a leading `==<pid>==`.
pub(crate) fn strip_pid(line: &str) -> &str {
    let Some(rest) = line.strip_prefix("==") else {
        return line;
    };
    match rest.find("==") {
        Some(end) if end > 0 && rest[..end].bytes().all(|b| b.is_ascii_digit()) => &rest[end + 2..],
        _ => line,
    }
}

/// The lines of the report that `lines` starts with which say what
/// happened, each made the same on every run; a stack is one line of
/// function names.
fn report_lines(lines: &[&str], bin: &Path, functions: &[(u64, String)]) -> Vec<String> {
    let first = strip_pid(lines[0]).trim();
    // UndefinedBehaviorSanitizer: one line holds the place, what happened
    // and the values; what may follow is a dump of memory.
    if first.contains(": runtime error: ") {
        return vec![cut(&stable(first))];
    }
    // The registers' values at the fault say nothing a writer can use.
    let head = first.strip_prefix("ERROR: ").unwrap_or(first);
    let head = [" at pc 0x", " (pc 0x"]
        .iter()
        .filter_map(|tail| head.find(tail))
        .min()
        .map_or(head, |at| &head[..at]);
    let mut out = vec![cut(&stable(head))];
    let mut stack: Vec<&str> = Vec::new();
    for line in &lines[1..] {
        let line = strip_pid(line).trim();
        if line.starts_with('#') {
            stack.push(line);
            continue;
        }
        out.extend(stack_words(&std::mem::take(&mut stack), bin, functions));
        if line.starts_with("SUMMARY: ") || line.starts_with("Shadow bytes") {
            break;
        }
        // A variable of a stack frame, only when it is the one overrun; the
        // rest is general advice.
        let variable = line.starts_with('[') && !line.contains("<==");
        let advice = line.starts_with("HINT: ")
            || line.starts_with("(longjmp")
            || line.starts_with("This frame has")
            || line.contains("can not provide additional info");
        if !line.is_empty() && !variable && !advice {
            out.push(cut(&stable(line)));
        }
    }
    out.extend(stack_words(&stack, bin, functions));
    out.truncate(MAX_LINES);
    let mut total = 0;
    out.retain(|l| {
        total += l.len() + 1;
        total <= MAX_WORDS
    });
    out
}

/// The functions of one stack that belong to the program `bin`, innermost
/// first, as one line, a Rust function as Rust writes it; `None` when no
/// frame could be named.
fn stack_words(frames: &[&str], bin: &Path, functions: &[(u64, String)]) -> Option<String> {
    let bin = bin.file_name()?.to_str()?;
    let names: Vec<Option<&str>> = frames
        .iter()
        .map(|f| frame_offset(f, bin).and_then(|at| function_at(functions, at)))
        .collect();
    let first = names.iter().position(Option::is_some)?;
    let named: Vec<&str> = names[first..].iter().flatten().copied().collect();
    let shown: Vec<String> = (named.iter().take(MAX_FRAMES))
        .map(|name| crate::rust_names::readable(name).unwrap_or_else(|| name.to_string()))
        .collect();
    let shown = shown.join(", called from ");
    Some(format!(
        "  {}{shown}{}",
        if first == 0 {
            "in "
        } else {
            "in a C library function called from "
        },
        if named.len() > MAX_FRAMES {
            ", and further out"
        } else {
            ""
        }
    ))
}

/// The position in the program `bin` a frame names: `#0 0x10051c9c8
/// (<path>/<bin>:arm64+0x1000009c8)`; `None` for a frame of a library.
fn frame_offset(frame: &str, bin: &str) -> Option<u64> {
    let module = &frame[frame.rfind(&format!("/{bin}"))? + 1 + bin.len()..];
    if !module.starts_with([':', '+']) {
        return None;
    }
    let digits = module.split("+0x").nth(1)?;
    let end = digits
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(digits.len());
    u64::from_str_radix(&digits[..end], 16).ok()
}

/// The function whose machine code holds the position `at`.
fn function_at(functions: &[(u64, String)], at: u64) -> Option<&str> {
    let after = functions.partition_point(|(start, _)| *start <= at);
    functions
        .get(after.checked_sub(1)?)
        .map(|(_, name)| name.as_str())
}

/// The functions of the program `bin` by where their machine code starts,
/// read from its symbol table by `nm`; empty when `nm` cannot read it (the
/// report is then shown without them).
fn functions_of(runner: &Runner, bin: &Path) -> Result<Vec<(u64, String)>, Error> {
    let Some(path) = bin.to_str() else {
        return Ok(Vec::new());
    };
    let argv = ["nm".to_string(), path.to_string()];
    Ok(match runner.tool_outcome(&argv)? {
        Ok(listing) => parse_nm(
            &String::from_utf8_lossy(&listing),
            cfg!(target_os = "macos"),
        ),
        Err(_) => Vec::new(),
    })
}

/// `nm`'s lines `<address> <t or T> <name>`, in order of address; on macOS
/// without the leading `_` of a C name.
fn parse_nm(listing: &str, macho: bool) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = listing
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let at = u64::from_str_radix(words.next()?, 16).ok()?;
            if !matches!(words.next()?, "t" | "T") {
                return None;
            }
            let name = words.next()?;
            let name = if macho { name.strip_prefix('_')? } else { name };
            Some((at, name.to_string()))
        })
        .collect();
    out.sort();
    out
}

/// `text` with what differs between two runs of one program made the same:
/// an address (`0x…`) reads `<address>`, but for one of the first 64 KiB,
/// which is a null pointer's and says so; a thread other than the first
/// reads `T<n>` (which of a pool's threads it was is chance).
pub(crate) fn stable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("0x") {
        let digits = &rest[at + 2..];
        let end = digits
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(digits.len());
        out.push_str(&rest[..at]);
        match u64::from_str_radix(&digits[..end], 16) {
            Ok(small) if small < 0x1_0000 => out.push_str(&format!("0x{small:x}")),
            _ if end == 0 => out.push_str("0x"),
            _ => out.push_str("<address>"),
        }
        rest = &digits[end..];
    }
    out.push_str(rest);
    out.split_inclusive(' ')
        .map(|word| {
            let bare = word.trim_end_matches([' ', ':', ',', ')', ';']);
            let numbered = bare
                .strip_prefix('T')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if numbered && bare != "T0" {
                format!("T<n>{}", &word[bare.len()..])
            } else {
                word.to_string()
            }
        })
        .collect()
}

/// At most [`MAX_LINE`] characters of `line`.
fn cut(line: &str) -> String {
    if line.chars().count() <= MAX_LINE {
        return line.to_string();
    }
    line.chars().take(MAX_LINE).chain("...".chars()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAP: &str = "case 1\n=====\n\
==97703==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x60200000093a at pc 0x00010051c9cc bp 0x00016f8e26a0 sp 0x00016f8e2698\n\
READ of size 1 at 0x60200000093a thread T0\n    \
#0 0x00010051c9c8  (/x/dv/drv_san:arm64+0x1000009c8)\n    \
#1 0x00010051c888  (/x/dv/drv_san:arm64+0x100000888)\n    \
#2 0x00019416fe7c  (/usr/lib/dyld:arm64e+0x31e7c)\n\n\
0x60200000093a is located 0 bytes after 10-byte region [0x602000000930,0x60200000093a)\n\
allocated by thread T0 here:\n    \
#0 0x000100ca5274  (/lib/libclang_rt.asan_osx_dynamic.dylib:arm64e+0x41274)\n    \
#1 0x00010051c86c  (/x/dv/drv_san:arm64+0x10000086c)\n\n\
SUMMARY: AddressSanitizer: heap-buffer-overflow (/x/dv/drv_san:arm64+0x1000009c8)\n\
Shadow bytes around the buggy address:\n  0x602000000680: fa fa 00 00\n";

    fn functions() -> Vec<(u64, String)> {
        parse_nm(
            "0000000100000950 T _unit_sum\n0000000100000800 t _check_one\n\
             0000000100008000 b _table\n                 U _malloc\n",
            true,
        )
    }

    fn words(stderr: &str) -> String {
        failure_words(Some(1), stderr, Path::new("/x/dv/drv_san"), &functions())
    }

    #[test]
    fn only_a_report_of_a_wrong_use_of_memory_is_a_fault_in_memory() {
        let undefined = |what: &str| format!("lib/a.c:26:9: runtime error: {what}\n");
        for (text, is) in [
            (HEAP.to_string(), true),
            (undefined("store to null pointer of type 'BYTE'"), true),
            (undefined("index 9 out of bounds for type 'int[4]'"), true),
            (undefined("signed integer overflow: 1 + 2147483647"), false),
            (undefined("applying zero offset to null pointer"), false),
            (
                "==1==ERROR: AddressSanitizer: stack-overflow on address 0x1".to_string(),
                false,
            ),
            ("no report\n".to_string(), false),
        ] {
            assert_eq!(memory_fault(text.as_bytes()), is, "{text}");
        }
    }

    #[test]
    fn a_report_says_what_where_and_the_same_on_every_run() {
        let said = words(HEAP);
        assert_eq!(
            said,
            "sanitizer reported errors:\n\
             AddressSanitizer: heap-buffer-overflow on address <address>\n\
             READ of size 1 at <address> thread T0\n  \
             in unit_sum, called from check_one\n\
             <address> is located 0 bytes after 10-byte region [<address>,<address>)\n\
             allocated by thread T0 here:\n  \
             in a C library function called from check_one"
        );
        // Another run: other addresses, another process.
        let again = HEAP
            .replace("97703", "4")
            .replace("0x6020", "0x6120")
            .replace("0x00010051c", "0x000104f1c");
        assert_eq!(words(&again), said);
    }

    /// A Rust function in a stack reads as Rust writes it; one whose name
    /// cannot be read, and C's, stay as they are.
    #[test]
    fn a_rust_function_in_a_stack_reads_as_rust_writes_it() {
        let functions = parse_nm(
            "0000000100000950 T __ZN9u_hash_rs5logic5start17h0123456789abcdefE\n\
             0000000100000800 t __ZN3foo3barEv\n",
            true,
        );
        let said = failure_words(Some(1), HEAP, Path::new("/x/dv/drv_san"), &functions);
        assert!(
            said.contains("  in u_hash_rs::logic::start, called from _ZN3foo3barEv\n"),
            "{said}"
        );
    }

    #[test]
    fn a_runtime_error_is_its_first_line_and_a_stack_overrun_names_the_variable() {
        assert_eq!(
            words(
                "/p/src/u.c:7:3: runtime error: load of misaligned address 0x00016dcda66a for \
                 type 'int'\n0x00016dcda66a: note: pointer points here\n 00 41 ad\n     ^\n\
                 SUMMARY: UndefinedBehaviorSanitizer: undefined-behavior /p/src/u.c:7:3\n"
            ),
            "sanitizer reported errors:\n/p/src/u.c:7:3: runtime error: load of misaligned \
             address <address> for type 'int'"
        );
        let said = words(
            "==9==ERROR: AddressSanitizer: stack-buffer-overflow on address 0x00016dcda66a at pc \
             0x1 bp 0x2 sp 0x3\nWRITE of size 1 at 0x00016dcda66a thread T3\n\n\
             Address 0x00016dcda66a is located in stack of thread T3 at offset 42 in frame\n    \
             #0 0x000102124864  (/x/dv/drv_san:arm64+0x100000864)\n\n  \
             This frame has 2 object(s):\n    [16, 20) 'n' (line 2)\n    \
             [32, 42) 'buf' (line 3) <== Memory access at offset 42 overflows this variable\n\
             HINT: this may be a false positive\n      (longjmp and C++ exceptions *are* supported)\n\
             SUMMARY: AddressSanitizer: stack-buffer-overflow\n",
        );
        assert_eq!(
            said,
            "sanitizer reported errors:\n\
             AddressSanitizer: stack-buffer-overflow on address <address>\n\
             WRITE of size 1 at <address> thread T<n>\n\
             Address <address> is located in stack of thread T<n> at offset 42 in frame\n  \
             in check_one\n\
             [32, 42) 'buf' (line 3) <== Memory access at offset 42 overflows this variable"
        );
    }

    #[test]
    fn a_null_pointer_keeps_its_address_and_a_long_report_is_bounded() {
        let said = words(
            "==9==ERROR: AddressSanitizer: SEGV on unknown address 0x000000000008 (pc \
             0x000104 bp 0x2 sp 0x3 T0)\n==9==The signal is caused by a READ memory access.\n",
        );
        assert_eq!(
            said,
            "sanitizer reported errors:\nAddressSanitizer: SEGV on unknown address 0x8\nThe \
             signal is caused by a READ memory access."
        );
        let long = format!(
            "==9==ERROR: AddressSanitizer: x\n{}",
            format!("{}\n", "y".repeat(5000)).repeat(50)
        );
        let said = words(&long);
        assert!(said.len() <= MAX_WORDS + LEAD.len() + 2, "{}", said.len());
    }

    #[test]
    fn a_bad_end_without_a_report_is_not_called_one() {
        assert_eq!(
            words("one\nAssertion failed: (n > 0), function f, file u.c, line 3.\n\n"),
            "with the sanitizers on the program ended with exit status 1, and no sanitizer said \
             why; the last line on its error stream: Assertion failed: (n > 0), function f, file \
             u.c, line 3."
        );
        assert!(words("").ends_with("its error stream was empty"));
    }
}
