//! The harness-owned C that stands for `signal` and `raise` in every build of
//! the test program of a piece the person allowed to handle signals
//! ([`harness_core::allowed::Permission::Signals`]).
//!
//! The judge never sends a signal: when one arrives, relative to everything
//! else a program does, is no run's to repeat. What it can compare is what
//! comes before and after that. In a test program's build the calls of the
//! piece, C or Rust, reach this stand-in, which installs nothing, sends
//! nothing and writes each call down in order; the test program prints that
//! record, and may have the handler set for a signal called, as if the
//! signal had arrived just then. So the judge compares which signals the C
//! and the Rust set, clear and raise and in what order, and what a handler
//! does when it runs between two other things. What it never shows is a
//! handler that interrupts other work.
//!
//! A handler often ends the program. `exit` stands here too, for that alone:
//! called from a handler the test program asked for, it says the exit status
//! on stdout and ends the run as one that ended well, so that the judge,
//! which takes no other end from a test program, compares the status.
//!
//! No build of the project's own program holds any of this
//! (`whole-program`, `features`, real inputs, perf, `harness build`,
//! `harness export`): there `signal` is C's own.

use crate::shape::ObjectSymbols;
use harness_core::allowed::{holds, Permission};
use harness_core::driver_calls::{DRIVER_SIGNAL_CALLS, SIGNAL_RECORD};
use harness_core::{Facts, Unit};

/// The stand-in's text, compiled as the test program is.
pub(crate) const SOURCE: &str = include_str!("signals/ruharness_signals.c");

/// The variable that silences the stand-in for one run: it records nothing
/// and calls no handler. The judge sets it for the runs under the memory
/// checker when the piece's own C handles signals differently because it is
/// built with that checker (zstd leaves its stack printing out there), which
/// no Rust can match. Only after the Rust has run under the checker with the
/// stand-in at work and without a report: a memory fault inside a handler is
/// still red ([`crate::sanitizers_rust::ask_again_silent`]).
pub(crate) const OFF: (&str, &str) = ("RUHARNESS_SIGNALS", "off");

/// The person allowed this unit to handle signals, and its C does: its test
/// program is built with the stand-in.
pub(crate) fn stood_for(facts: &Facts, unit: &Unit) -> bool {
    holds(facts, unit, Permission::Signals)
}

/// The names a test program of the unit may use beside the common list: the
/// unit's own, and the stand-in's three where it is there.
pub(crate) fn driver_links(facts: &Facts, unit: &Unit) -> Vec<String> {
    let mut names = unit.link_exports();
    if stood_for(facts, unit) {
        names.extend(DRIVER_SIGNAL_CALLS.map(|call| call.name.to_string()));
    }
    names
}

/// The `driver-shape` refusal of a test program that never reads the record:
/// nothing of what the unit does with signals would be compared, and every
/// line that says what is compared would be wrong.
pub(crate) const NEVER_READ: &str = "the unit handles signals, and this test program never looks \
                                     at what it did with them: it must declare `const char \
                                     *ruharness_signal_record(void);` and print what it returns \
                                     after the unit's calls";

/// [`NEVER_READ`], for the object `syms` of the unit's test program.
pub(crate) fn never_read(syms: &ObjectSymbols, facts: &Facts, unit: &Unit) -> Option<String> {
    (stood_for(facts, unit) && syms.too_large.is_none() && !syms.undefined.contains(SIGNAL_RECORD))
        .then(|| NEVER_READ.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stand-in defines what the question tells of, and nothing else a
    /// project could trip over.
    #[test]
    fn the_stand_in_defines_what_the_question_names() {
        let tmp = crate::testutil::TempDir::new("signals-stand-in");
        let src = tmp.path().join("s.c");
        std::fs::write(&src, SOURCE).expect("write");
        for flags in [
            &["-std=c99"][..],
            &["-std=gnu11", "-O2"],
            &["-D_GNU_SOURCE=1"],
        ] {
            let obj = tmp.path().join("s.o");
            let status = std::process::Command::new("cc")
                .args(["-c", "-Wall", "-Wextra", "-Werror", "-o"])
                .arg(&obj)
                .args(flags)
                .arg(&src)
                .status()
                .expect("cc runs");
            assert!(status.success(), "{flags:?}");
            let syms = crate::shape::object_symbols(&obj).expect("reads");
            let mut names: Vec<&str> = syms.defined.iter().map(String::as_str).collect();
            names.sort_unstable();
            let mut told: Vec<&str> = DRIVER_SIGNAL_CALLS.iter().map(|c| c.name).collect();
            told.extend(["exit", "raise", "signal"]);
            told.sort_unstable();
            assert_eq!(names, told);
        }
    }
}
