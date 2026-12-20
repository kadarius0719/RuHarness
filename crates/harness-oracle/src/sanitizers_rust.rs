//! The `sanitizers-rust` check: the test program linked with the Rust, run
//! under the sanitizers, for a candidate that holds the harness's memory
//! module ([`harness_core::verdict::CMEM_PATH`]).
//!
//! With that module the Rust takes and gives back memory through C's own
//! allocator, and whether a release is right is decided in the model's code:
//! a block given back twice, used after its release, or given back while
//! the C side still holds it are faults only a run shows. The Rust itself is
//! not instrumented (stable Rust has no AddressSanitizer), but
//! AddressSanitizer replaces `malloc` and `free` for the whole process, so a
//! wrong `free()` from the Rust is caught all the same.
//!
//! The check passes when no sanitizer reported anything and the sanitized
//! run ends, and prints, as the same test program linked with the C does
//! under the same sanitizers (the reference run, made in the same step).
//!
//! Why the reference is the C under the sanitizers and not the plain
//! Rust-linked run: a C project can know it is built with AddressSanitizer
//! (zstd does: `__has_feature(address_sanitizer)` in its headers gives its
//! work areas guard bytes), so what the test program prints can depend on
//! the build: a size another piece still in C reports, for one. The
//! Rust-linked build under the sanitizers holds those other pieces built the
//! same way, so it is held to the C-linked build made with the same flags,
//! like with like; held to the plain run, no Rust could ever pass. The plain
//! comparison of C and Rust (`differential-driver`) stays what it is: both
//! sides plain.

use crate::confine::DriverRun;
use crate::exec::{stderr_excerpt, RunFailure, RunOutput};
use harness_core::verdict::{Check, CMEM_PATH, SANITIZERS_RUST_CHECK, SANITIZERS_RUST_FAULTS};
use std::path::Path;

/// The detail of a passing check.
pub(crate) const PASS_DETAIL: &str = "asan+ubsan clean with the Rust linked";

/// The sanitized run's own environment, on top of the confinement's
/// `TMPDIR`: the sanitizers never start another program (`atos`, denied by
/// the run profile and a password prompt on a Mac without developer mode)
/// and never report leaks (a block the test program keeps to its end is not
/// a fault of the Rust's).
pub(crate) const ENV: [(&str, &str); 2] = [
    ("ASAN_OPTIONS", "symbolize=0:detect_leaks=0"),
    ("UBSAN_OPTIONS", "symbolize=0"),
];

/// At most this many lines of the sanitizer's report go into the detail,
/// from its first line on, its stack frames left out: with `symbolize=0`
/// they hold addresses and library paths, never a function's name.
const REPORT_LINES: usize = 3;

/// True when the candidate crate at `crate_dir` holds the memory module as
/// a regular file (a symlink or a folder of that name does not count).
pub(crate) fn holds_cmem(crate_dir: &Path) -> bool {
    std::fs::symlink_metadata(crate_dir.join(CMEM_PATH)).is_ok_and(|m| m.is_file())
}

/// How a run of the test program ended: the reference's end, which the
/// sanitized Rust-linked run is held to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum End {
    /// It exited 0, with these streams.
    Clean(RunOutput),
    /// It ran to its end and ended badly.
    Exited {
        /// Its exit code; `None` when a signal ended it.
        code: Option<i32>,
        /// How many bytes it printed on stdout.
        stdout_len: usize,
    },
    /// It was stopped at the time limit.
    TimedOut,
    /// It could not be started, or printed past the output cap.
    Failed,
}

impl End {
    /// How `run` ended.
    pub(crate) fn of(run: &Result<DriverRun, RunFailure>) -> End {
        match run {
            Ok(run) => End::Clean(run.out.clone()),
            Err(RunFailure::Exited {
                code, stdout_len, ..
            }) => End::Exited {
                code: *code,
                stdout_len: *stdout_len,
            },
            Err(RunFailure::TimedOut { .. }) => End::TimedOut,
            Err(RunFailure::Failed(_)) => End::Failed,
        }
    }

    /// The end in words, for a mismatch.
    fn words(&self) -> String {
        match self {
            End::Clean(_) => "exited 0".into(),
            End::Exited {
                code: Some(code), ..
            } => format!("exited {code}"),
            End::Exited { code: None, .. } => "was ended by a signal".into(),
            End::TimedOut => "timed out".into(),
            End::Failed => "could not run to its end".into(),
        }
    }

    /// Two ends are the same: both clean (streams compared apart), or the
    /// same exit code with as much printed, or both timed out, or both
    /// failed to run.
    fn same_as(&self, other: &End) -> bool {
        match (self, other) {
            (End::Clean(_), End::Clean(_)) => true,
            (a @ End::Exited { .. }, b @ End::Exited { .. }) => a == b,
            (End::TimedOut, End::TimedOut) | (End::Failed, End::Failed) => true,
            _ => false,
        }
    }
}

/// The `sanitizers-rust` check from the sanitized run `san` of the test
/// program linked with the Rust, against the reference: the same test
/// program linked with the C, run under the same sanitizers (`None` when it
/// did not build).
pub(crate) fn check(
    reference: Option<&Result<DriverRun, RunFailure>>,
    san: Result<DriverRun, RunFailure>,
) -> Check {
    let failed = |detail: String| Check {
        name: SANITIZERS_RUST_CHECK.into(),
        passed: false,
        detail,
    };
    let stderr: &[u8] = match &san {
        Ok(run) => &run.out.stderr,
        Err(RunFailure::Exited { stderr, .. }) => stderr,
        Err(_) => &[],
    };
    if let Some(words) = report_words(stderr) {
        return failed(words);
    }
    let Some(reference) = reference else {
        return failed(NO_REFERENCE.into());
    };
    let c_end = End::of(reference);
    if let Err(RunFailure::TimedOut { .. }) = &san {
        if c_end != End::TimedOut {
            return failed(format!(
                "the run with the memory checker on {}",
                san.as_ref()
                    .err()
                    .map(ToString::to_string)
                    .unwrap_or_default()
            ));
        }
    }
    let san_end = End::of(&san);
    if !san_end.same_as(&c_end) {
        return failed(format!(
            "with the memory checker on, the test program linked with the Rust {}, where \
             linked with the C it {}{}",
            san_end.words(),
            c_end.words(),
            match &san {
                Err(e @ (RunFailure::Exited { .. } | RunFailure::Failed(_))) => format!(": {e}"),
                _ => String::new(),
            }
        ));
    }
    if let (End::Clean(c_out), End::Clean(rust_out)) = (&c_end, &san_end) {
        let streams = crate::run_diff_check(SANITIZERS_RUST_CHECK, c_out, rust_out);
        if !streams.passed {
            return failed(format!(
                "with the memory checker on, the test program printed differently linked with \
                 the Rust than linked with the C: {}",
                streams.detail
            ));
        }
    }
    Check {
        name: SANITIZERS_RUST_CHECK.into(),
        passed: true,
        detail: PASS_DETAIL.into(),
    }
}

/// The detail when the reference did not build.
const NO_REFERENCE: &str = "the test program linked with the C did not build with the memory \
                            checker on, so the run linked with the Rust has nothing to be held \
                            to";

/// The failed check's words for a sanitizer report in `stderr`: what kind
/// of fault it was, in plain words, then the report's first lines (the
/// process id prefix `==123==` taken off, stack frames and separator lines
/// left out, joined by `; `, capped as a run's stderr is);
/// `None` when no sanitizer reported anything.
fn report_words(stderr: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| is_report_line(l))?;
    let head: Vec<&str> = lines[start..]
        .iter()
        .map(|l| strip_pid(l))
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("=="))
        .take(REPORT_LINES)
        .collect();
    let head = stderr_excerpt(head.join("; ").as_bytes());
    Some(format!("{} ({head})", fault_words(lines[start])))
}

/// A line that starts a sanitizer's report.
fn is_report_line(line: &str) -> bool {
    (line.contains("ERROR: ") && line.contains("Sanitizer"))
        || line.contains(": runtime error: ")
        || line.starts_with("SUMMARY: ")
}

/// `line` without a leading `==<pid>==`.
fn strip_pid(line: &str) -> &str {
    let Some(rest) = line.strip_prefix("==") else {
        return line;
    };
    match rest.find("==") {
        Some(end) if end > 0 && rest[..end].bytes().all(|b| b.is_ascii_digit()) => &rest[end + 2..],
        _ => line,
    }
}

/// What kind of fault the report's first line says, in plain words.
fn fault_words(line: &str) -> &'static str {
    let [twice, after, never, outside, other] = SANITIZERS_RUST_FAULTS;
    if line.contains("attempting double-free") {
        twice
    } else if line.contains("heap-use-after-free") {
        after
    } else if line.contains("not malloc()-ed") || line.contains("bad-free") {
        never
    } else if line.contains("buffer-overflow") || line.contains("buffer-underflow") {
        outside
    } else {
        other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::left::Left;

    fn clean(stdout: &str, stderr: &str) -> Result<DriverRun, RunFailure> {
        Ok(DriverRun {
            out: RunOutput {
                stdout: stdout.as_bytes().to_vec(),
                stderr: stderr.as_bytes().to_vec(),
            },
            left: Left::Entries(Vec::new()),
        })
    }

    fn exited(code: Option<i32>, stdout_len: usize, stderr: &str) -> Result<DriverRun, RunFailure> {
        Err(RunFailure::Exited {
            words: format!("`<target>/drv_rs_san` failed (exit status: 1):\n{stderr}"),
            code,
            stdout_len,
            stderr: stderr.as_bytes().to_vec(),
        })
    }

    const DOUBLE_FREE: &str = "=================================================================\n\
==4242==ERROR: AddressSanitizer: attempting double-free on 0x602000000010 in thread T0:\n\
    #0 0x1000 in free+0x98 (libclang_rt.asan_osx_dynamic.dylib:arm64e+0x5000)\n\
    #1 0x2000 in unit_release+0x10 (drv_rs_san:arm64+0x2000)\n\
\n\
0x602000000010 is located 0 bytes inside of 8-byte region\n\
freed by thread T0 here:\n\
    #0 0x1000 in free+0x98\n\
SUMMARY: AddressSanitizer: double-free\n";

    #[test]
    fn a_clean_run_matching_the_c_under_the_checker_passes() {
        let c = check(Some(&clean("hi\n", "")), clean("hi\n", ""));
        assert!(c.passed, "{c:?}");
        assert_eq!(c.name, "sanitizers-rust");
        assert_eq!(c.detail, PASS_DETAIL);
        // The C prints a size the memory checker grows: the Rust-linked run
        // under the checker prints the same, and that is like with like.
        let c = check(Some(&clean("size 48\n", "")), clean("size 48\n", ""));
        assert!(c.passed, "{c:?}");
        // Held to the C under the checker, a Rust that prints the plain
        // size there is red.
        let c = check(Some(&clean("size 48\n", "")), clean("size 32\n", ""));
        assert!(!c.passed, "{c:?}");
    }

    #[test]
    fn no_reference_is_red_and_says_why() {
        let c = check(None, clean("hi\n", ""));
        assert!(!c.passed);
        assert_eq!(
            c.detail,
            "the test program linked with the C did not build with the memory checker on, so \
             the run linked with the Rust has nothing to be held to"
        );
        // A sanitizer's report still comes first.
        let c = check(None, exited(Some(1), 0, DOUBLE_FREE));
        assert!(c.detail.starts_with("a block was given back twice ("));
    }

    #[test]
    fn a_report_leads_with_plain_words_then_the_report_head() {
        let plain = clean("hi\n", "");
        let c = check(Some(&plain), exited(Some(1), 3, DOUBLE_FREE));
        assert!(!c.passed);
        assert!(
            c.detail.starts_with(
                "a block was given back twice (ERROR: AddressSanitizer: attempting double-free on"
            ),
            "{}",
            c.detail
        );
        assert!(!c.detail.contains("4242"), "{}", c.detail);
        assert!(!c.detail.contains("#1 0x2000"), "{}", c.detail);
        assert_eq!(
            c.detail,
            "a block was given back twice (ERROR: AddressSanitizer: attempting double-free on \
             0x602000000010 in thread T0:; 0x602000000010 is located 0 bytes inside of 8-byte \
             region; freed by thread T0 here:)"
        );
    }

    #[test]
    fn each_fault_has_its_words() {
        for (line, words) in [
            (
                "==1==ERROR: AddressSanitizer: heap-use-after-free on address 0x1",
                "memory was used after it was given back",
            ),
            (
                "==1==ERROR: AddressSanitizer: attempting free on address which was not \
                 malloc()-ed: 0x1 in thread T0",
                "a block was given back that C's allocator never handed out",
            ),
            (
                "==1==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x1",
                "memory was read or written outside its block",
            ),
            (
                "==1==ERROR: AddressSanitizer: SEGV on unknown address 0x0",
                "the memory checker stopped the run",
            ),
            (
                "unit.c:3:9: runtime error: signed integer overflow",
                "the memory checker stopped the run",
            ),
        ] {
            let c = check(Some(&clean("", "")), exited(Some(1), 0, line));
            assert!(!c.passed);
            assert!(c.detail.starts_with(&format!("{words} (")), "{}", c.detail);
        }
    }

    #[test]
    fn a_report_on_a_clean_exit_still_fails() {
        let c = check(Some(&clean("", "")), clean("", DOUBLE_FREE));
        assert!(!c.passed);
        assert!(c.detail.starts_with("a block was given back twice"));
    }

    #[test]
    fn a_different_end_or_output_fails_without_a_report() {
        let reference = clean("hi\n", "");
        let c = check(Some(&reference), clean("ho\n", ""));
        assert!(!c.passed);
        assert!(
            c.detail.starts_with(
                "with the memory checker on, the test program printed differently linked with \
                 the Rust than linked with the C: outputs differ"
            ),
            "{}",
            c.detail
        );
        let c = check(Some(&reference), exited(Some(3), 0, "boom"));
        assert!(!c.passed);
        assert!(
            c.detail.starts_with(
                "with the memory checker on, the test program linked with the Rust exited 3, \
                 where linked with the C it exited 0: "
            ),
            "{}",
            c.detail
        );
        // The same bad end as the C's, with no report: nothing new.
        let crashed = exited(None, 2, "");
        assert!(check(Some(&crashed), exited(None, 2, "")).passed);
        assert!(!check(Some(&crashed), exited(None, 5, "")).passed);
    }

    #[test]
    fn a_time_out_the_c_does_not_share_is_red() {
        let timed_out = || {
            Err(RunFailure::TimedOut {
                secs: 9,
                stdout_len: 0,
                ending: String::new(),
                by_line: true,
            })
        };
        let c = check(Some(&clean("hi\n", "")), timed_out());
        assert!(!c.passed);
        assert!(
            c.detail
                .starts_with("the run with the memory checker on timed out after 9s"),
            "{}",
            c.detail
        );
        assert!(check(Some(&timed_out()), timed_out()).passed);
    }

    #[test]
    fn the_pid_prefix_comes_off_only_when_it_is_one() {
        assert_eq!(strip_pid("==12==ERROR: x"), "ERROR: x");
        assert_eq!(strip_pid("=====ab"), "=====ab");
        assert_eq!(strip_pid("plain"), "plain");
    }
}
