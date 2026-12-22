//! The piece holding `main` migrated by the model (DECISIONS 2026-12-13):
//! on the two-piece fixture with `u-main`, both other pieces in Rust, a
//! scripted model answers with the program's two files and the real judge
//! — cargo alone, the samples, the scenarios, the real inputs — decides. A
//! green first answer; a wrong first answer whose evidence reaches the
//! repair request, then a green repair.

mod common;

use common::{two, TempDir};
use harness_core::ledger::Ledger;
use harness_core::traits::{CompletionRequest, CompletionResponse, ProviderAdapter};
use harness_core::{Error, Facts, Plan, TargetContext};
use harness_llm::emission::{render_files, END_SENTINEL};
use harness_llm::{run_migration, MigrateParams, ResolvedProvider};
use harness_oracle::ProgramDifferential;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;

/// A model that answers from a script and keeps every request it got.
struct Scripted {
    /// The answers, in order.
    replies: RefCell<VecDeque<String>>,
    /// Every request seen.
    seen: Rc<RefCell<Vec<CompletionRequest>>>,
}

impl ProviderAdapter for Scripted {
    fn name(&self) -> &'static str {
        "scripted"
    }
    fn complete(&self, req: &CompletionRequest) -> Result<CompletionResponse, Error> {
        self.seen.borrow_mut().push(req.clone());
        let text = self
            .replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| Error::Invariant("script exhausted".into()))?;
        Ok(CompletionResponse {
            text,
            input_tokens: 0,
            output_tokens: 0,
            stop_reason: "end_turn".into(),
        })
    }
}

/// The program's two files as the model answers them.
fn answer(ffi_rs: &str) -> String {
    format!(
        "{}{END_SENTINEL}\n",
        render_files(two::MAIN_LOGIC_RS, ffi_rs)
    )
}

/// The fixture with both other pieces accepted and `u-main` pending, with
/// no program crate yet.
fn ready(root: &Path) -> TargetContext {
    let target = two::lay_out(root);
    two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    two::set_plan_with_main(root, "verified", "verified", "pending");
    target
}

/// Migrate `u-main` with `replies`; the outcome and the requests.
fn migrate(
    root: &Path,
    target: &TargetContext,
    replies: Vec<String>,
) -> (harness_llm::MigrationOutcome, Vec<CompletionRequest>) {
    let ledger = Ledger::of(target);
    let facts = Facts::load(&ledger.facts_path()).expect("facts");
    let plan = Plan::load(&ledger.plan_path()).expect("plan");
    let seen = Rc::default();
    let provider = ResolvedProvider {
        adapter: Box::new(Scripted {
            replies: RefCell::new(replies.into()),
            seen: Rc::clone(&seen),
        }),
        profile: "scripted".into(),
        kind: "anthropic".into(),
        context_tokens: None,
        live: false,
    };
    let traces = root.join("migration/units/u-main/traces");
    let params = MigrateParams {
        as_built: None,
        layouts: None,
        requester: None,
        answer_key: None,
        provider: &provider,
        model: "fixture-model",
        max_tokens: 8192,
        max_repairs: 2,
        traces_dir: &traces,
        retry: false,
        attempt: None,
        steer: None,
    };
    let outcome = run_migration(
        &params,
        &ProgramDifferential,
        target,
        &facts,
        &plan,
        plan.unit("u-main").expect("u-main"),
        &[],
    )
    .expect("the migration runs");
    let requests = seen.borrow().clone();
    (outcome, requests)
}

#[test]
fn the_models_program_start_is_judged_green_as_the_whole_program() {
    let tmp = TempDir::new("main-migrate-green");
    let root = tmp.path();
    let target = ready(root);
    let (outcome, requests) = migrate(root, &target, vec![answer(&two::main_ffi_rs())]);
    let record = &outcome.record;
    let checks: Vec<String> = outcome
        .verdict
        .as_ref()
        .map(|v| v.checks.iter().map(|c| format!("{c:?}")).collect())
        .unwrap_or_default();
    assert_eq!(record.outcome, "green", "{checks:#?}");
    assert_eq!(record.driver, "");
    assert_eq!(requests.len(), 1);
    assert!(requests[0].user.contains("\n[PROGRAM]\n"));
    let verdict = outcome.verdict.expect("a verdict");
    let names: Vec<&str> = verdict.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.first(), Some(&"whole-program:sample_text.txt"));
    assert_eq!(names.last(), Some(&"real-inputs"));
    let candidate = outcome.candidate_dir.expect("a candidate");
    assert!(candidate.join("src/main.rs").is_file());
    assert!(!candidate.join("src/lib.rs").exists());
    assert_eq!(
        record.candidate_digest,
        harness_core::program::candidate_digest(&candidate).unwrap()
    );
}

#[test]
fn a_wrong_program_start_is_red_and_its_evidence_reaches_the_repair() {
    let tmp = TempDir::new("main-migrate-repair");
    let root = tmp.path();
    let target = ready(root);
    let (outcome, requests) = migrate(
        root,
        &target,
        vec![
            answer(&two::main_ffi_rs_wrong()),
            answer(&two::main_ffi_rs()),
        ],
    );
    let record = &outcome.record;
    assert_eq!(record.outcome, "green");
    let results: Vec<&str> = record.turns.iter().map(|t| t.result.as_str()).collect();
    assert_eq!(results, ["oracle", "green"]);
    assert_eq!(requests.len(), 2);
    let repair = &requests[1].user;
    let evidence = &repair[repair.find("\n[EVIDENCE]\n").expect("evidence")..];
    assert!(
        evidence.contains("check `whole-program:sample_text.txt` failed:"),
        "{evidence}"
    );
    assert!(
        evidence.contains("check `real-inputs` failed:"),
        "{evidence}"
    );
}
