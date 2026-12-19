//! Content-bound oracle verdicts (docs/SCHEMAS.md "Verdicts"): every verdict
//! records blake3 digests of what was actually tested — never timestamps —
//! so `verified` is a checkable claim, not an assertion.

use crate::error::Error;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Version of the verdict schema this build understands.
pub const VERDICT_SCHEMA_VERSION: u64 = 1;
/// Value of the `schema` envelope field.
pub const VERDICT_SCHEMA_NAME: &str = "ruharness-verdict";

/// Lead-in of a failed `boundary` check's detail when the C side — the
/// driver, the unit's C, its interface lines or the toolchain — could not be
/// measured (docs/ORACLE-HARDENING.md §B.R-5): never candidate evidence.
pub const BOUNDARY_C_SIDE_LEAD_IN: &str = "boundary driver invalid (C side): ";

/// Lead-in of a failed `differential-driver` check's detail when the C
/// side's test program does not link (docs/BEYOND-LEAVES-DESIGN.md §2): a
/// build problem on the harness's side, never the Rust's.
pub const DIFFERENTIAL_C_SIDE_LEAD_IN: &str = "the C side does not link: ";

/// The name of the check that runs the test program linked with the Rust
/// under the sanitizers, for a candidate holding the harness's memory
/// module ([`CMEM_PATH`]): a fault it finds is the Rust's, in how it takes
/// or gives back memory through C's allocator.
pub const SANITIZERS_RUST_CHECK: &str = "sanitizers-rust";

/// The candidate crate's path of the harness-owned memory module: a crate
/// holding it (a regular file) is also judged by [`SANITIZERS_RUST_CHECK`].
pub const CMEM_PATH: &str = "src/cmem.rs";

/// The plain words a failed [`SANITIZERS_RUST_CHECK`]'s detail leads with
/// when a sanitizer reported a fault, followed by ` (` and the report's
/// first lines: a block given back twice, used after its release, given
/// back although C's allocator never handed it out, read or written outside
/// its block, and anything else.
pub const SANITIZERS_RUST_FAULTS: [&str; 5] = [
    "a block was given back twice",
    "memory was used after it was given back",
    "a block was given back that C's allocator never handed out",
    "memory was read or written outside its block",
    "the memory checker stopped the run",
];

/// How a timed-out run's words say none of its output had arrived, after
/// the leading `timed out after <N>s` (harness-oracle's
/// `RunFailure::TimedOut`); then one of [`TIMED_OUT_NONE_ENDS`].
pub const TIMED_OUT_NONE: &str = "; none of its output had arrived by then";

/// How [`TIMED_OUT_NONE`]'s words end: for a run of the project's own
/// program, whose output may be held back in a buffer; then for a unit's
/// test program, whose output the harness makes arrive line by line.
pub const TIMED_OUT_NONE_ENDS: [&str; 2] = [
    " (a program holds some output back, so it may have printed a little)",
    " (its output arrives line by line, so it had printed no complete line)",
];

/// How a timed-out run's words end when some output had arrived (`…
/// ending: "<line>"` or `… only blank lines`), as [`TIMED_OUT_NONE_ENDS`]:
/// the project's own program, then a unit's test program.
pub const TIMED_OUT_SOME_ENDS: [&str; 2] = [
    " (a program holds some output back, so it had got at least that far)",
    " (its output arrives line by line, so it had printed no complete line after that)",
];

/// A check's name in the words a person reads (the cockpit's, and `harness
/// demo`'s); the raw name stays in the details.
pub fn check_words(name: &str) -> String {
    match name {
        "symbol-set" => "same exports".into(),
        "capabilities" => "allowed calls only".into(),
        "driver-shape" => "test program shape".into(),
        "rust-build" => "the Rust builds".into(),
        "differential-driver" => "same outputs as C".into(),
        "sanitizers" => "sanitizers".into(),
        "sanitizers-rust" => "sanitizers with the Rust".into(),
        "boundary" => "boundary calls".into(),
        n if n.starts_with("whole-program") => "whole program".into(),
        // A feature's scenario: "scenario compress/text" (fix 22 of the
        // newcomer walk: no internal prefix on the main line).
        n => match n.strip_prefix("feature:") {
            Some(s) => format!("scenario {s}"),
            None => n.into(),
        },
    }
}

/// One oracle check's outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// Check name (e.g. `differential-driver`).
    pub name: String,
    /// Whether it passed.
    pub passed: bool,
    /// Human-readable evidence (byte counts, first-diff offset, …).
    pub detail: String,
}

/// Digests of everything the oracle consumed, computed from the tree it
/// actually tested.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VerdictInputs {
    /// File-set hash of the unit's files plus transitive project includes.
    pub unit_source: String,
    /// Hash of the differential driver (empty when the kind has none).
    #[serde(default)]
    pub driver: String,
    /// File-set hash of the unit's Rust crate tree.
    #[serde(default)]
    pub rust_crate: String,
    /// Source files replaced at link time.
    #[serde(default)]
    pub replaces: Vec<String>,
    /// Toolchain identifiers (e.g. `rustc -V`, `cc --version` first lines).
    #[serde(default)]
    pub toolchain: Vec<String>,
    /// The `features` digest the scenario checks ran under
    /// (docs/FEATURES-DESIGN.md §3), `invalid` when the features file could
    /// not be used; absent without a features file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub features: String,
    /// The `program` digest (§2.4); absent without a features file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub program: String,
    /// Scenario checks that did not run, each `<feature>/<scenario>:
    /// <reason>` with the reason from a closed set (§3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features_skipped: Vec<String>,
    /// The pieces the unit calls, transitively, as the builds linked them —
    /// each one's Rust once accepted, else its C
    /// (docs/BEYOND-LEAVES-DESIGN.md §4); absent for a unit that calls none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<crate::deps::Dependency>,
    /// The exported variables the "same exports" check expected of the
    /// Rust (the plan's `variables` for the unit when it was judged),
    /// sorted; absent for a unit that owns none and for a verdict that
    /// judged no Rust (docs/BEYOND-LEAVES-DESIGN.md, exported variables).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<String>,
}

impl VerdictInputs {
    /// `variables` as a verdict records them: sorted, each name once.
    pub fn variables_of(variables: &[String]) -> Vec<String> {
        let mut out = variables.to_vec();
        out.sort();
        out.dedup();
        out
    }

    /// This verdict judged a Rust crate under another list of exported
    /// variables than `variables` (the unit's today), compared as sets: a
    /// green verdict of this kind says nothing of a variable the plan gained
    /// since. A verdict that judged no Rust (a test program checked C
    /// against C) never differs, so a validated test program stays valid
    /// when the plan gains a variable.
    pub fn exports_differ(&self, variables: &[String]) -> bool {
        !self.rust_crate.is_empty()
            && VerdictInputs::variables_of(&self.variables)
                != VerdictInputs::variables_of(variables)
    }
}

/// A complete oracle verdict for one unit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verdict {
    /// Envelope: always [`VERDICT_SCHEMA_NAME`].
    pub schema: String,
    /// Envelope version.
    pub schema_version: u64,
    /// Unit id this verdict is bound to.
    pub unit: String,
    /// True iff every check passed.
    pub green: bool,
    /// What was tested.
    pub inputs: VerdictInputs,
    /// Individual check outcomes.
    pub checks: Vec<Check>,
}

impl Verdict {
    /// Build a verdict; `green` is derived from the checks.
    pub fn new(unit: impl Into<String>, inputs: VerdictInputs, checks: Vec<Check>) -> Verdict {
        let green = !checks.is_empty() && checks.iter().all(|c| c.passed);
        Verdict {
            schema: VERDICT_SCHEMA_NAME.to_string(),
            schema_version: VERDICT_SCHEMA_VERSION,
            unit: unit.into(),
            green,
            inputs,
            checks,
        }
    }

    /// Write as pretty JSON (deterministic field order, trailing newline,
    /// atomic replace).
    pub fn store(&self, path: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize verdict: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(path, text.as_bytes())
    }

    /// Load a verdict, refusing newer schema versions.
    pub fn load(path: &Path) -> Result<Verdict, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        let v: Verdict =
            serde_json::from_str(&text).map_err(|e| Error::parse(path, e.to_string()))?;
        if v.schema != VERDICT_SCHEMA_NAME {
            return Err(Error::parse(path, "not a ruharness-verdict file"));
        }
        if v.schema_version > VERDICT_SCHEMA_VERSION {
            return Err(Error::SchemaTooNew {
                path: path.into(),
                found: v.schema_version,
                supported: VERDICT_SCHEMA_VERSION,
            });
        }
        Ok(v)
    }

    /// Render the human-readable markdown view (no timestamps — run logs with
    /// wall-clock time belong in the gitignored build dir).
    pub fn render_md(&self) -> String {
        let mut md = format!(
            "# Oracle verdict — {}\n\nVerdict: **{}**\n\nInputs tested:\n- unit_source: `{}`\n- rust_crate: `{}`\n- driver: `{}`\n- toolchain: {}\n",
            self.unit,
            if self.green { "GREEN" } else { "RED" },
            self.inputs.unit_source,
            self.inputs.rust_crate,
            self.inputs.driver,
            self.inputs.toolchain.join("; "),
        );
        for dep in &self.inputs.dependencies {
            md.push_str(&format!(
                "- dependency: {} ({}) `{}`\n",
                dep.unit,
                match dep.kind {
                    crate::deps::DependencyKind::C => "c",
                    crate::deps::DependencyKind::Rust => "rust",
                },
                dep.digest
            ));
        }
        for name in &self.inputs.variables {
            md.push_str(&format!("- exported variable: `{name}`\n"));
        }
        if !self.inputs.features.is_empty() {
            md.push_str(&format!(
                "- features: `{}`\n- program: `{}`\n",
                self.inputs.features, self.inputs.program
            ));
            for skipped in &self.inputs.features_skipped {
                md.push_str(&format!("- feature scenario skipped: {skipped}\n"));
            }
        }
        md.push_str("\nChecks:\n");
        for c in &self.checks {
            md.push_str(&format!(
                "- **{}**: {} — {}\n",
                c.name,
                if c.passed { "PASS" } else { "FAIL" },
                c.detail
            ));
        }
        md
    }
}
