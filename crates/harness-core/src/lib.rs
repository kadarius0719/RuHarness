//! RuHarness core: the language-neutral fact model, ledger schemas, plan
//! handling, content-bound verdicts, the deterministic planner, and the
//! extension traits.
//!
//! Everything here implements the normative spec in `docs/SCHEMAS.md` (v1).
//! This crate does no I/O beyond the filesystem and knows nothing about any
//! LLM provider or language frontend.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod adopt;
pub mod allowed;
pub mod attempts;
pub mod bench;
pub mod beside;
pub mod build_to;
pub mod c_code;
pub mod config;
pub mod cut;
pub mod cut_short;
pub mod deps;
pub mod did_not_end;
pub mod driver;
pub mod driver_calls;
pub mod error;
pub mod export;
pub mod facts;
pub mod features;
pub mod file_names;
pub mod found_to_vary;
pub mod grants;
pub mod hash;
pub mod in_build;
pub mod inputs_check;
pub mod layouts;
pub mod ledger;
pub mod memory_checker;
pub mod not_judged;
pub mod observer;
pub mod own_tests;
pub mod perf;
pub mod plan;
pub mod plan_run;
pub mod planner;
pub mod program;
pub mod reach;
pub mod risk;
pub mod ruled_out;
pub mod runtime_view;
pub mod rust_varied;
pub mod signal_target;
pub mod sources;
pub mod status;
#[doc(hidden)]
pub mod test_folders;
pub mod test_program;
pub mod text;
pub mod threads;
pub mod timings;
pub mod traces;
pub mod traits;
pub mod verdict;
pub mod waiting;
pub mod walk;
pub mod watched;
pub mod worth_knowing;
pub mod writer_notes;

pub use config::{TargetConfig, TargetContext};
pub use error::Error;
pub use facts::Facts;
pub use plan::{Plan, Unit, UnitStatus};
pub use verdict::Verdict;
