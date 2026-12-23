//! Extension seams (§13.1 of the briefing). Kept deliberately minimal —
//! adding a method later is easy; removing one is a breaking change.
//!
//! At M1 only [`LanguageFrontend`] and [`OracleStrategy`] exist. The planner
//! is a plain function ([`crate::planner::compute_units`]) until a second
//! strategy exists; `Detector` and `ProviderAdapter` are defined at the
//! milestones that implement them (M2/M3).

use crate::config::TargetContext;
use crate::error::Error;
use crate::facts::Facts;
use crate::features::FeatureSnapshot;
use crate::plan::Unit;
use crate::timings::{RunTimes, Stopwatch};
use crate::verdict::Verdict;

/// Scans a target codebase into the language-neutral fact model.
pub trait LanguageFrontend {
    /// Frontend identifier recorded in the facts header (e.g. `c-tree-sitter`).
    fn name(&self) -> &'static str;
    /// Produce facts for the target. Deterministic: identical trees yield
    /// byte-identical canonical facts.
    fn scan(&self, target: &TargetContext) -> Result<Facts, Error>;
}

/// Verifies one migration unit and returns content-bound evidence.
pub trait OracleStrategy {
    /// The `[unit.oracle] kind` string this strategy handles.
    fn kind(&self) -> &'static str;
    /// Run the oracle for `unit` under the person's features as the caller
    /// loaded them (docs/FEATURES-DESIGN.md §2.2: once per judged run, and a
    /// replay's `None`). Implementations own every `[unit.oracle]` key other
    /// than `kind`, and must compute verdict input digests from the tree they
    /// actually tested.
    fn verify_with(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<Verdict, Error>;

    /// [`OracleStrategy::verify_with`], and beside its verdict where the
    /// run's time went ([`crate::timings`]): never inside the verdict, which
    /// is stored and replayed. A strategy that does not time its checks
    /// gives the run's total alone.
    fn verify_timed(
        &self,
        target: &TargetContext,
        unit: &Unit,
        features: &FeatureSnapshot,
    ) -> Result<(Verdict, RunTimes), Error> {
        let watch = Stopwatch::start();
        let verdict = self.verify_with(target, unit, features)?;
        Ok((verdict, watch.finish()))
    }

    /// [`OracleStrategy::verify_with`] under the features as they are now —
    /// loaded here, so no caller can skip them by forgetting to pass them.
    fn verify(&self, target: &TargetContext, unit: &Unit) -> Result<Verdict, Error> {
        self.verify_with(target, unit, &FeatureSnapshot::load(target))
    }
}

/// Flags hazards in the scanned source (M2, docs/SCHEMAS.md findings).
pub trait Detector {
    /// Detector-suite identifier recorded in the findings header.
    fn name(&self) -> &'static str;
    /// Produce findings. Deterministic: identical trees yield identical
    /// findings (canonical ids included). No plan-derived data.
    fn detect(
        &self,
        target: &TargetContext,
        facts: &Facts,
    ) -> Result<Vec<crate::observer::Finding>, Error>;
}

/// A plain LLM completion request (provider-agnostic, §13.1).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CompletionRequest {
    /// Model identifier (provider-specific string from config).
    pub model: String,
    /// System prompt (trusted, harness-generated only).
    pub system: String,
    /// User content (may embed untrusted material per the injection posture).
    pub user: String,
    /// Response token budget: what a call the harness makes itself is given.
    /// The file of a question handed off names it so that nobody who answers
    /// it takes it for a limit of theirs; it is this same field.
    #[serde(alias = "max_tokens_if_called_directly")]
    pub max_tokens: u32,
}

/// A completion response with usage accounting (§16.3).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CompletionResponse {
    /// Concatenated text output.
    pub text: String,
    /// Input tokens billed.
    pub input_tokens: u64,
    /// Output tokens billed.
    pub output_tokens: u64,
    /// Provider stop reason (e.g. `end_turn`).
    pub stop_reason: String,
}

/// Normalized stop kind, DERIVED from the raw provider `stop_reason` string so
/// the serialized trace format never changes (docs/SCHEMAS.md M3 additions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    /// The model finished its turn normally.
    EndTurn,
    /// Output hit the token cap (or the context window) — treat as truncated.
    MaxTokens,
    /// The provider declined or filtered the request.
    Refusal,
    /// Anything else (raw string preserved on the response).
    Other,
}

impl StopKind {
    /// Union table over the providers' raw stop strings.
    pub fn from_raw(raw: &str) -> StopKind {
        match raw {
            "end_turn" | "stop" => StopKind::EndTurn,
            "max_tokens" | "length" | "model_context_window_exceeded" => StopKind::MaxTokens,
            "refusal" | "content_filter" => StopKind::Refusal,
            _ => StopKind::Other,
        }
    }
}

impl CompletionResponse {
    /// The normalized stop kind of this response.
    pub fn stop(&self) -> StopKind {
        StopKind::from_raw(&self.stop_reason)
    }
}

/// A model provider behind a plain completion interface (§13.1). Capability
/// metadata is deferred until a consumer exists (recorded in DECISIONS.md).
pub trait ProviderAdapter {
    /// Adapter identifier (e.g. `anthropic`, `replay`, `external`).
    fn name(&self) -> &'static str;
    /// Execute one completion.
    fn complete(&self, req: &CompletionRequest) -> Result<CompletionResponse, Error>;
}
