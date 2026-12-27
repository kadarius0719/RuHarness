//! What holds the write of the finished program back
//! ([`harness_core::status::holds_the_write_back`]), as the cockpit reads and
//! says it: a check on real inputs that compared nothing, and a finding of the
//! project's own tests. Both records are written here, no check is run.

use super::inputs::with_report;
use harness_core::inputs_check::{self as ic, Report};
use harness_core::ledger::Ledger;
use harness_core::own_tests as ot;
use harness_core::status::HeldBack;

/// The finding, as `harness export` says it.
pub(crate) const FOUND: &str = "1 suite of the project's own tests passed with the C and did not \
                                pass with the Rust";

/// Every run skipped: nothing was compared.
pub(crate) fn all_skipped(r: &mut Report) {
    r.counts.identical = 0;
    r.counts.identical_both_error = 0;
    r.counts.skipped.insert("c-timed-out".into(), r.counts.runs);
}

/// A record of one suite, `cli`, that came to `outcome` with the pieces of
/// `root` as they are now, and the file that names it when `in_file`.
pub(crate) fn write_own_tests(root: &std::path::Path, outcome: &str, in_file: bool) {
    let ctx = harness_core::config::TargetContext::open(root, None).unwrap();
    let ledger = Ledger::of(&ctx);
    let accepted: Vec<_> = ic::pieces_now(&ctx)
        .into_iter()
        .map(|(unit, rust)| serde_json::json!({"unit": unit, "rust": rust, "in_use": "rust"}))
        .collect();
    let report = serde_json::json!({
        "schema": ot::SCHEMA_NAME, "schema_version": ot::SCHEMA_VERSION, "tool": null,
        "suites": [{
            "suite": {"name": "cli", "first": [], "run": "sh t.sh {program}",
                      "program": null, "env": {}, "minutes": 30},
            "ran_at": harness_core::ledger::now_utc(), "outcome": outcome,
            "program": "p", "pieces": accepted.len(), "accepted": accepted, "runs": []
        }]
    });
    let path = ot::report_path(&ledger);
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(&path, report.to_string()).unwrap();
    if in_file {
        std::fs::write(
            dir.join(ot::SUITES_FILE),
            "schema_version = 1\n\n[[suite]]\nname = \"cli\"\nrun = \"sh t.sh {program}\"\n",
        )
        .unwrap();
    }
}

/// A read of the project knows what holds the write back: from the record of the
/// project's own tests as it is on disk, and from a report on real inputs only
/// where it tells how the program does here and now.
#[test]
fn a_read_knows_what_holds_the_write_back() {
    let base = super::inputs::start_in_rust("held-read");
    let root = base.config.target.clone();
    let app = with_report(&base, |_| {});
    assert_eq!(app.snapshot.held_back(), []);
    assert!(!app.snapshot.own_tests.can_run);
    let nothing = HeldBack::NothingCompared("no run could be compared");
    let app = with_report(&base, all_skipped);
    assert_eq!(app.snapshot.held_back(), std::slice::from_ref(&nothing));
    // Out of date, it tells nothing of the program as it is.
    let app = with_report(&base, |r| {
        all_skipped(r);
        r.pieces[0].rust = "blake3:older".into();
    });
    assert_eq!(app.snapshot.held_back(), []);

    write_own_tests(&root, "passes", true);
    let app = with_report(&base, |_| {});
    assert_eq!(app.snapshot.held_back(), []);
    assert!(app.snapshot.own_tests.can_run);
    write_own_tests(&root, "rust-does-not-pass", true);
    let app = with_report(&base, all_skipped);
    assert_eq!(
        app.snapshot.held_back(),
        [nothing, HeldBack::OwnTests(FOUND.into())]
    );
    // With no report on real inputs at all.
    let report = ic::report_path(&Ledger::new(&root));
    std::fs::rename(&report, report.with_extension("aside")).unwrap();
    let app = crate::app::tests::app_of_path(&root);
    assert_eq!(app.snapshot.held_back(), [HeldBack::OwnTests(FOUND.into())]);
}
