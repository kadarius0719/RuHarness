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
use crate::diff_lines;
use crate::exec::{stderr_excerpt, RunFailure, RunOutput};
use crate::sanitizer_words::{is_report_line, stable, strip_pid};
use harness_core::verdict::{
    Check, BUILD_DEPENDENT_LEAD_IN, CMEM_PATH, C_PRINTS_OTHERWISE_CHECKED, MARKED_BY_THE_C_FAULT,
    SANITIZERS_RUST_CHECK, SANITIZERS_RUST_FAULTS,
};
use harness_core::worth_knowing::NOT_COMPARED_UNDER_THE_CHECKER;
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
    /// It could not be started.
    NotStarted,
    /// It printed past the output cap.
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
            Err(RunFailure::NotStarted(_)) => End::NotStarted,
            Err(RunFailure::Failed(_)) => End::Failed,
        }
    }

    /// The end in words, for a mismatch.
    pub(crate) fn words(&self) -> String {
        match self {
            End::Clean(_) => "exited 0".into(),
            End::Exited {
                code: Some(code), ..
            } => format!("exited {code}"),
            End::Exited { code: None, .. } => "was ended by a signal".into(),
            End::TimedOut => "timed out".into(),
            End::NotStarted => "could not be started".into(),
            End::Failed => "could not run to its end".into(),
        }
    }

    /// Two ends are the same: both clean (streams compared apart), or the
    /// same exit code with as much printed, or both timed out, or
    /// neither could be started, or both printed too much.
    pub(crate) fn same_as(&self, other: &End) -> bool {
        match (self, other) {
            (End::Clean(_), End::Clean(_)) => true,
            (a @ End::Exited { .. }, b @ End::Exited { .. }) => a == b,
            (End::TimedOut, End::TimedOut)
            | (End::NotStarted, End::NotStarted)
            | (End::Failed, End::Failed) => true,
            _ => false,
        }
    }

    /// The same end and, when both are clean, the same bytes on both
    /// streams.
    pub(crate) fn same_run(&self, other: &End) -> bool {
        match (self, other) {
            (End::Clean(a), End::Clean(b)) => a == b,
            _ => self.same_as(other),
        }
    }
}

/// How the plain runs of `differential-driver` ended: the test program
/// linked with the C, and linked with the Rust.
#[derive(Debug, Clone)]
pub(crate) struct Plain {
    /// Linked with the C.
    pub c: End,
    /// Linked with the Rust.
    pub rust: End,
}

/// The `sanitizers-rust` check from the sanitized run `san` of the test
/// program linked with the Rust, against the reference: the same test
/// program linked with the C, run under the same sanitizers (`None` when it
/// did not build). `plain` is how the plain runs ended.
///
/// The C can print differently under the sanitizers than plainly. When it
/// does, a red check says so after its own words, so a difference is not
/// laid at the Rust's door without that being known. And when the Rust-
/// linked runs print the same with the checker as without, as the plain C
/// does, while the C alone prints otherwise when checked, the difference
/// goes away with the piece's C: it comes from the piece's own C, which no
/// Rust can match, so the check is red with words that say the test program
/// is what must change ([`build_dependent`]). Nothing is excused: that case
/// is red too.
pub(crate) fn check(
    plain: &Plain,
    reference: Option<&Result<DriverRun, RunFailure>>,
    san: &Result<DriverRun, RunFailure>,
) -> Check {
    let Some(words) = red_words(reference, san) else {
        return Check {
            name: SANITIZERS_RUST_CHECK.into(),
            passed: true,
            detail: PASS_DETAIL.into(),
        };
    };
    let c_checked = reference.map(End::of);
    let c_words = c_checked
        .as_ref()
        .and_then(|checked| c_build_words(&plain.c, checked));
    let detail = match c_words {
        None => words,
        Some(c_words) if plain.rust.same_run(&plain.c) && End::of(san).same_run(&plain.rust) => {
            build_dependent(&c_words)
        }
        Some(c_words) => format!(
            "{words}; {C_PRINTS_OTHERWISE_CHECKED} ({c_words}), \
             so part of this may come from how the C is built, not from the Rust"
        ),
    };
    Check {
        name: SANITIZERS_RUST_CHECK.into(),
        passed: false,
        detail,
    }
}

/// `check` with its fault said for what it is when the checker stopped the
/// run on memory someone had marked off-limits ("use-after-poison") and the
/// C this piece reads marks memory itself (`places` say where): the Rust
/// then used memory of the C's own, and gave nothing back wrongly. Any other
/// check comes back as it is.
pub(crate) fn marked_by_the_c(mut check: Check, places: &str) -> Check {
    let [.., other] = SANITIZERS_RUST_FAULTS;
    if check.passed || !check.detail.contains("use-after-poison") {
        return check;
    }
    if let Some(rest) = check.detail.strip_prefix(other) {
        check.detail = format!("{MARKED_BY_THE_C_FAULT}{rest}; the C does that in {places}");
    }
    check
}

/// A pass of the runs made with the stand-in for signals silent
/// ([`ask_again_silent`]), saying what they did not compare.
pub(crate) fn not_compared(mut pass: Check) -> Check {
    pass.detail = format!("{}; {NOT_COMPARED_UNDER_THE_CHECKER}", pass.detail);
    pass
}

/// Whether the two sides are run once more under the checker with the
/// stand-in for signals silent: the Rust-linked runs `runs` did not match
/// `reference`, but each ended well and without a report, and the C itself
/// does not print there what it prints plainly. The C may then handle
/// signals differently because it is built with the checker (zstd leaves its
/// stack printing out there), which no Rust can match. The Rust's handlers
/// have run under the checker by then: a fault inside one is a report, and
/// red.
pub(crate) fn ask_again_silent(
    plain: &Plain,
    reference: Option<&Result<DriverRun, RunFailure>>,
    runs: &[Result<DriverRun, RunFailure>],
) -> bool {
    reference.is_some_and(|c| !plain.c.same_run(&End::of(c)))
        && runs.iter().any(|run| red_words(reference, run).is_some())
        && runs
            .iter()
            .all(|run| matches!(run, Ok(run) if report_words(&run.out.stderr).is_none()))
}

/// The words of a red check, before anything is said of the C: a
/// sanitizer's report, no reference, or a run that ends or prints otherwise
/// than the reference; `None` when it passes.
fn red_words(
    reference: Option<&Result<DriverRun, RunFailure>>,
    san: &Result<DriverRun, RunFailure>,
) -> Option<String> {
    let stderr: &[u8] = match san {
        Ok(run) => &run.out.stderr,
        Err(RunFailure::Exited { stderr, .. }) => stderr,
        Err(_) => &[],
    };
    if let Some(words) = report_words(stderr) {
        return Some(words);
    }
    let Some(reference) = reference else {
        return Some(NO_REFERENCE.into());
    };
    let c_end = End::of(reference);
    if let Err(e @ RunFailure::TimedOut { .. }) = san {
        if let Some(differs) = crate::stopped_after_another_line(reference, san) {
            return Some(format!(
                "with the memory checker on, linked with the Rust, {differs}; {e}"
            ));
        }
        if c_end != End::TimedOut {
            return Some(format!("the run with the memory checker on {e}"));
        }
    }
    let san_end = End::of(san);
    if !san_end.same_as(&c_end) {
        return Some(format!(
            "with the memory checker on, the test program linked with the Rust {}, where \
             linked with the C it {}{}",
            san_end.words(),
            c_end.words(),
            match san {
                Err(
                    e @ (RunFailure::Exited { .. }
                    | RunFailure::NotStarted(_)
                    | RunFailure::Failed(_)),
                ) => format!(": {e}"),
                _ => String::new(),
            }
        ));
    }
    if let (End::Clean(c_out), End::Clean(rust_out)) = (&c_end, &san_end) {
        let streams = crate::run_diff_check(SANITIZERS_RUST_CHECK, c_out, rust_out);
        if !streams.passed {
            return Some(format!(
                "with the memory checker on, the test program printed differently linked with \
                 the Rust than linked with the C: {}",
                streams.detail
            ));
        }
    }
    None
}

/// The two runs of the test program linked with the C, as a difference
/// between them is said.
const C_RUNS: diff_lines::Sides<'static> = diff_lines::Sides {
    a: "the plain run",
    b: "the checked run",
};

/// Where the test program linked with the C differs between its plain run
/// and its run under the sanitizers (`checked`), in words (each differing
/// stream with its lines, or how the two ended); `None` when it does not.
fn c_build_words(plain: &End, checked: &End) -> Option<String> {
    if let (End::Clean(p), End::Clean(c)) = (plain, checked) {
        let parts: Vec<String> = [
            ("stdout", &p.stdout, &c.stdout),
            ("stderr", &p.stderr, &c.stderr),
        ]
        .into_iter()
        .filter(|(_, a, b)| a != b)
        .map(|(stream, a, b)| format!("{stream} {}", diff_lines::words(a, b, C_RUNS)))
        .collect();
        return (!parts.is_empty()).then(|| parts.join("; "));
    }
    (!plain.same_as(checked)).then(|| {
        format!(
            "the checked run {}, where the plain run {}",
            checked.words(),
            plain.words()
        )
    })
}

/// The detail when the difference comes from the piece's own C: the
/// test program prints something that depends on how the C is built.
fn build_dependent(c_words: &str) -> String {
    format!(
        "{BUILD_DEPENDENT_LEAD_IN}linked with \
         the C it prints differently with the memory checker on than without it ({c_words}), \
         while linked with the Rust it prints the same either way, as the plain C does. The \
         difference goes away when this piece's C is replaced, so it comes from the piece's \
         own C, and no Rust can match it: the test program is what must change, so that it \
         does not print what the C works out differently when it is checked (a size, an \
         address, a count of bytes it keeps)"
    )
}

/// The detail when the reference did not build.
const NO_REFERENCE: &str = "the test program linked with the C did not build with the memory \
                            checker on, so the run linked with the Rust has nothing to be held \
                            to";

/// The failed check's words for a sanitizer report in `stderr`: what kind
/// of fault it was, in plain words, then the report's first lines (the
/// process id prefix `==123==` taken off, addresses as `<address>` so the
/// words are the same on every run, stack frames and separator lines left
/// out, joined by `; `, capped as a run's stderr is);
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
    let head = stderr_excerpt(stable(&head.join("; ")).as_bytes());
    Some(format!("{} ({head})", fault_words(lines[start])))
}

/// What kind of fault the report's first line says, in plain words.
fn fault_words(line: &str) -> &'static str {
    let [twice, after, never, outside, _marked, other] = SANITIZERS_RUST_FAULTS;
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

    /// [`super::check`] where both plain runs ended as the reference did:
    /// the C prints the same with the memory checker as without.
    fn check(
        reference: Option<&Result<DriverRun, RunFailure>>,
        san: Result<DriverRun, RunFailure>,
    ) -> Check {
        let end = reference.map_or(End::Failed, End::of);
        super::check(
            &Plain {
                c: end.clone(),
                rust: end,
            },
            reference,
            &san,
        )
    }

    /// Plain runs that both printed `out` on stdout.
    fn plain(out: &str) -> Plain {
        Plain {
            c: End::of(&clean(out, "")),
            rust: End::of(&clean(out, "")),
        }
    }

    #[test]
    fn a_clean_run_matching_the_c_under_the_checker_passes() {
        let c = check(Some(&clean("hi\n", "")), clean("hi\n", ""));
        assert!(c.passed, "{c:?}");
        assert_eq!(c.name, "sanitizers-rust");
        assert_eq!(c.detail, PASS_DETAIL);
        // The C prints a size the memory checker grows (another piece's,
        // still in C): the Rust-linked run under the checker prints the
        // same, and that is like with like.
        let c = super::check(
            &plain("size 32\n"),
            Some(&clean("size 48\n", "")),
            &clean("size 48\n", ""),
        );
        assert!(c.passed, "{c:?}");
    }

    /// The C handles signals differently when it is built with the checker:
    /// both are run again with the stand-in silent, unless the Rust's own
    /// run said something bad; a pass says what was not compared, and a red
    /// quotes the C's run with the stand-in at work, never the silent one.
    #[test]
    fn a_c_that_handles_signals_differently_under_the_checker_is_said() {
        let both = plain("signal 2 handler 2\nsize 32\n");
        let heard = clean("signal 2 handler 1\nsize 32\n", "");
        let rust = clean("signal 2 handler 2\nsize 32\n", "");
        assert!(ask_again_silent(&both, Some(&heard), &[rust]));
        // Not when they match as they are, nor when the C prints the same
        // either way, nor over a fault or a bad end.
        assert!(!ask_again_silent(
            &both,
            Some(&heard),
            &[clean("signal 2 handler 1\nsize 32\n", "")]
        ));
        let same = clean("signal 2 handler 2\nsize 32\n", "");
        assert!(!ask_again_silent(&both, Some(&same), &[clean("x\n", "")]));
        for bad in [
            exited(Some(1), 0, DOUBLE_FREE),
            exited(None, 4, ""),
            clean("signal 2 handler 2\nsize 32\n", DOUBLE_FREE),
        ] {
            assert!(!ask_again_silent(&both, Some(&heard), &[bad]));
        }

        // The silent runs are taken only as a pass, and it says what they
        // did not compare.
        let quiet = clean("size 32\n", "");
        let c = super::check(&both, Some(&quiet), &clean("size 32\n", ""));
        assert_eq!(
            not_compared(c).detail,
            "asan+ubsan clean with the Rust linked; the C handles signals differently when built \
             with the memory checker, so what the Rust does with them was not compared in this \
             check; it ran there all the same, and no memory fault was reported"
        );
    }

    /// A C that also prints a size the checker grows: the silent runs differ
    /// too, so the first runs are judged, and the advice is about the size.
    #[test]
    fn a_difference_that_is_not_only_of_signals_is_judged_on_the_first_runs() {
        let both = plain("signal 2 handler 2\nsize 32\n");
        let heard = clean("signal 2 handler 1\nsize 48\n", "");
        let rust = clean("signal 2 handler 2\nsize 32\n", "");
        assert!(ask_again_silent(
            &both,
            Some(&heard),
            std::slice::from_ref(&rust)
        ));
        assert!(
            !super::check(
                &both,
                Some(&clean("size 48\n", "")),
                &clean("size 32\n", "")
            )
            .passed
        );
        let c = super::check(&both, Some(&heard), &rust);
        assert!(!c.passed);
        assert!(
            c.detail
                .contains("the test program is what must change, so that it does not print"),
            "{}",
            c.detail
        );
        assert!(!c.detail.contains("handles signals differently"));
    }

    #[test]
    fn a_red_check_says_when_the_c_itself_prints_differently_under_the_checker() {
        // The Rust prints something else again: red, and the C's own
        // difference is said after the check's words.
        let c = super::check(
            &plain("n 1\nsize 32\n"),
            Some(&clean("n 1\nsize 48\n", "")),
            &clean("n 1\nsize 40\n", ""),
        );
        assert!(!c.passed);
        assert_eq!(
            c.detail,
            "with the memory checker on, the test program printed differently linked with the \
             Rust than linked with the C: outputs differ (lens 12 vs 12, first diff at byte 10) at \
             line 2, after \"n 1\": the C side printed \"size 48\", the Rust side \"size 40\"; \
             the C itself prints differently with the memory checker on (stdout at line 2, \
             after \"n 1\": the plain run printed \"size 32\", the checked run \"size 48\"), so \
             part of this may come from how the C is built, not from the Rust"
        );
        // A sanitizer's report keeps its plain words first.
        let c = super::check(
            &plain("size 32\n"),
            Some(&clean("size 48\n", "")),
            &exited(Some(1), 0, DOUBLE_FREE),
        );
        assert!(c.detail.starts_with("a block was given back twice ("));
        assert!(c.detail.ends_with(
            "; the C itself prints differently with the memory checker on (stdout at line 1: \
             the plain run printed \"size 32\", the checked run \"size 48\"), so part of this may \
             come from how the C is built, not from the Rust"
        ));
        // How the C ended can differ too.
        let c = super::check(
            &plain("size 32\n"),
            Some(&exited(Some(1), 0, "")),
            &clean("size 32\n", "x\n"),
        );
        assert!(
            c.detail.ends_with(
                "; the C itself prints differently with the memory checker on (the checked run \
                 exited 1, where the plain run exited 0), so part of this may come from how the \
                 C is built, not from the Rust"
            ),
            "{}",
            c.detail
        );
        // A C that prints the same either way adds nothing.
        let c = check(Some(&clean("size 32\n", "")), clean("size 40\n", ""));
        assert!(!c.detail.contains("the C itself"), "{}", c.detail);
    }

    #[test]
    fn a_difference_only_the_pieces_own_c_makes_is_the_test_programs_to_fix() {
        // Plainly both print 32; checked, the C prints 48 and the Rust 32:
        // the difference goes with the piece's C.
        let c = super::check(
            &plain("size 32\n"),
            Some(&clean("size 48\n", "")),
            &clean("size 32\n", ""),
        );
        assert!(!c.passed, "never excused");
        assert_eq!(
            c.detail,
            "the test program prints something that depends on how the C is built: linked with \
             the C it prints differently with the memory checker on than without it (stdout at \
             line 1: the plain run printed \"size 32\", the checked run \"size 48\"), while \
             linked with the Rust it prints the same either way, as the plain C does. The \
             difference goes away when this piece's C is replaced, so it comes from the piece's \
             own C, and no Rust can match it: the test program is what must change, so that it \
             does not print what the C works out differently when it is checked (a size, an \
             address, a count of bytes it keeps)"
        );
        // Not when the plain Rust already differs from the plain C: that is
        // the Rust's to explain, with the C's difference said beside it.
        let c = super::check(
            &Plain {
                c: End::of(&clean("size 32\n", "")),
                rust: End::of(&clean("size 33\n", "")),
            },
            Some(&clean("size 48\n", "")),
            &clean("size 33\n", ""),
        );
        assert!(
            c.detail.starts_with("with the memory checker on,"),
            "{}",
            c.detail
        );
        assert!(c.detail.contains("; the C itself prints"), "{}", c.detail);
        // Nor when the Rust prints differently checked than plainly.
        let c = super::check(
            &plain("size 32\n"),
            Some(&clean("size 48\n", "")),
            &clean("size 40\n", ""),
        );
        assert!(
            c.detail.starts_with("with the memory checker on,"),
            "{}",
            c.detail
        );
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
             <address> in thread T0:; <address> is located 0 bytes inside of 8-byte \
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
                printed: Vec::new(),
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
