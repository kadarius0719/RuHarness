//! What the project's own tests found, as the record of `harness own-tests run`
//! tells it, and what holds the write of the finished program back with it. The
//! cockpit runs none of the suites and has no view of them: it says a finding
//! where the program is written, in the words the command line has for it.

use harness_core::config::TargetContext;
use harness_core::inputs_check as ic;
use harness_core::ledger::Ledger;
use harness_core::own_tests::{self as ot, SuitesFile};
use harness_core::reach::OwnTests;
use harness_core::status::HeldBack;
use std::cell::OnceCell;

/// The pieces in Rust and their crates' digests ([`ic::pieces_now`]), hashed at
/// most once in a read of the project, and only when a report is there to hold
/// to them.
pub type PiecesNow = OnceCell<Vec<(String, String)>>;

/// What one read of the project knows of its own tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnTestsRead {
    /// What the record says of each suite today.
    pub own: OwnTests,
    /// The person's file names a suite, so there is one to run again.
    pub can_run: bool,
}

impl Default for OwnTestsRead {
    fn default() -> Self {
        OwnTestsRead {
            own: OwnTests::NoReport(SuitesFile::Missing),
            can_run: false,
        }
    }
}

/// The read of `ctx`'s record. It never fails: a record that cannot be read
/// holds no finding.
pub fn read(ctx: &TargetContext, ledger: &Ledger, now: &PiecesNow) -> OwnTestsRead {
    let file = ot::suites_file(ledger);
    let can_run = file.names_a_suite();
    // Nothing is hashed for a record that is not there.
    let there = std::fs::symlink_metadata(ot::report_path(ledger));
    let today = match there {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ot::Today::None,
        _ => ot::today(ctx, now.get_or_init(|| ic::pieces_now(ctx))),
    };
    OwnTestsRead {
        own: OwnTests::of(&today, file, &ctx.ledger_rel()),
        can_run,
    }
}

/// What `held` holds, in the words of the run's end: `no real-input run could be
/// compared; 1 suite of the project's own tests …`. Empty when nothing is held.
pub fn reasons(held: &[HeldBack]) -> String {
    let each: Vec<String> = held
        .iter()
        .map(|h| match h {
            HeldBack::NothingCompared(nothing) => {
                nothing.replacen("no run", "no real-input run", 1)
            }
            HeldBack::OwnTests(found) => found.clone(),
        })
        .collect();
    each.join("; ")
}

/// The finding among `held`, in its own words.
pub fn finding(held: &[HeldBack]) -> Option<&str> {
    held.iter().find_map(|h| match h {
        HeldBack::OwnTests(found) => Some(found.as_str()),
        HeldBack::NothingCompared(_) => None,
    })
}
