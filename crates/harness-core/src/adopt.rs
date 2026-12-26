//! Adoption of a ledger made elsewhere (docs/PROJECT-MAP-DESIGN.md §3.7).
//!
//! A download can ship a ready-made `migration/` — green verdicts, a promoted
//! crate with a build script, a `target/` folder. Nothing inside the project
//! can prove who made it, so trust is decided once per checkout (each folder
//! on this computer, by its canonical path: a second worktree of the same
//! project is asked again) and kept OUTSIDE the project, in the **adoption
//! file**: `$RUHARNESS_ADOPTED` when set, else
//! `~/Library/Application Support/ruharness/adopted.toml` (the same spelling
//! on Linux). It lists the canonical roots whose ledgers the harness created
//! on this computer and the roots the person adopted, each with a random
//! token also written into the project (`<root>/migration/.ruharness-adopted`
//! for a project, `<suite>/.ruharness-adopted` for a benchmark suite), so a
//! different tree unpacked at the same path is not trusted by its path alone.
//!
//! [`check`] is the one test every reader goes through
//! ([`TargetContext::load`](crate::TargetContext::load) calls it): a ledger
//! whose root is not listed, or whose token is missing or different, is
//! refused with [`Error::NotAdopted`]; a `migration/` that holds no results
//! (only hand-written tool files and the map's `config.toml`) needs no
//! adoption, and one that is not the harness's at all is refused as the
//! project's own first. [`adopt`] and [`adopt_suite`] are the person's
//! `--adopt` (a project's adoption always writes a fresh token);
//! [`record_created`] is the first command that makes a ledger. An adoption
//! lists the verdicts that came with the project; each is shown as made
//! elsewhere until `harness verify` runs it here ([`made_before_adoption`]);
//! and the reports of the two checks of the whole program ([`report_made`]).
//! The same file holds each yes of the person's to what a piece's Rust may
//! do (`harness allow`, [`say_yes`], [`said_here`]): a yes in a plan alone
//! may have come with the project, and counts only when it is here too.
//! The ledger alone still holds everything needed to resume; only the trust
//! question is asked once per checkout.

use crate::error::Error;
use crate::ledger::{read_regular, write_atomic, MIGRATION_DIR};
use crate::plan::{Plan, UnitStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The environment variable naming the adoption file (tests point it at a
/// temporary file; the person may move theirs).
pub const ADOPTED_ENV: &str = "RUHARNESS_ADOPTED";

/// The token file's name: inside `migration/` for a project, at the top of
/// a benchmark suite.
pub const TOKEN_FILE: &str = ".ruharness-adopted";

/// The ledger's fixed names (docs/SCHEMAS.md "The ledger's fixed names"): a
/// `migration/` holding anything else is the project's own.
pub const FIXED_NAMES: &[&str] = &[
    "facts.jsonl",
    "plan.toml",
    "DECISIONS.md",
    "observer",
    "units",
    "features",
    "perf",
    "inputs",
    "inputs-check.json",
    crate::own_tests::DIR,
    "cut",
    crate::export::RECORD_FILE,
    "map",
    "tools",
    "build",
    ".lock",
    ".gitignore",
    TOKEN_FILE,
];

/// A `migration/` is the harness's only when it holds one of these.
const HARNESS_MARKERS: &[&str] = &["facts.jsonl", "plan.toml", "map", "tools"];

/// Finder's folder file, ignored wherever it appears.
const IGNORED: &str = ".DS_Store";

/// The adoption file's schema version.
pub const ADOPTED_SCHEMA_VERSION: u64 = 1;

const MAX_ADOPTED_BYTES: u64 = 4 << 20;
const MAX_TOKEN_BYTES: u64 = 256;
const MAX_PLAN_BYTES: u64 = 64 << 20;
/// How deep a suite's `cases/` folder is searched for ledgers.
const MAX_CASE_DEPTH: usize = 6;

/// What an adopted root covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// One project: the ledger at `<root>/migration/`, its token inside it.
    Project,
    /// A benchmark suite: every ledger under the root, the token at
    /// `<suite>/.ruharness-adopted`.
    Suite,
}

/// How a root came to be listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    /// A command on this computer created its first ledger.
    Created,
    /// The person adopted it (`--adopt`, or the cockpit's dialog).
    Adopted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    token: String,
    scope: Scope,
    how: How,
    /// The hash of the `migration/map/config.toml` the project held when a
    /// command first recorded it (`how = created`): a configuration that
    /// came with the project, which the map shows as proposed while the
    /// file keeps that hash. Never set by the person's `--adopt`, which
    /// states it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shipped_config: Option<String>,
    /// When the person adopted it, in milliseconds since 1970 (UTC): a
    /// verdict written before this was made elsewhere.
    /// Absent for a root made here, and for an adoption recorded before the
    /// time was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    adopted_ms: Option<u64>,
    /// `came_with` says of the reports of the two checks of the whole program
    /// too ([`is_report`]): one it has no word on was not there, or was made
    /// here since. Absent in what a harness from before 2026-12-26 wrote: it
    /// never looked for them, and leaves this out when it writes the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    reports_listed: bool,
    /// What came with the project when the person adopted it and says that
    /// something was checked or written ([`came_with`]): each file by its
    /// path from here, with the digest of its bytes. One that still has them
    /// was made elsewhere ([`made_before_adoption`]); one made here since is
    /// taken out ([`made_here`]). Absent for a root made here, and until the
    /// next change of the adoption file for one adopted before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    came_with: Option<BTreeMap<String, String>>,
}

impl Entry {
    /// Whether [`Entry::came_with`] was made by a harness that looks for the
    /// two reports ([`is_report`]) too.
    fn lists_reports(&self) -> bool {
        self.reports_listed && self.came_with.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AdoptedFile {
    schema_version: u64,
    #[serde(default, rename = "root")]
    roots: Vec<Entry>,
    /// The person's yeses, said on this computer ([`say_yes`]). (A harness
    /// from before 2026-12-21 leaves them out when it writes the file: the
    /// pieces then ask again, and nothing is let through.)
    #[serde(default, rename = "yes", skip_serializing_if = "Vec::is_empty")]
    yeses: Vec<Yes>,
}

/// One yes of the person's: what one piece's Rust may do
/// ([`crate::allowed::Permission`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Yes {
    /// The project's canonical root.
    path: PathBuf,
    /// The mapped tool whose plan holds the piece; absent for the project's
    /// own plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tool: Option<String>,
    /// The piece's id.
    piece: String,
    /// The permission's word.
    allowed: String,
    /// The token of the root that covered the project when it was said (the
    /// project's, or its benchmark suite's): another tree at the same path,
    /// or the same one adopted anew, is asked again.
    token: String,
    /// For a piece that is a part of a cut file: which text of its C the yes
    /// was for ([`crate::cut::text_of_parts`]). A cut made again can move
    /// other functions into the part, and the yes then no longer counts.
    /// Absent for any other piece, and in a yes recorded before 2026-12-22,
    /// which counts for a part no more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

impl Yes {
    /// Whether this is the same yes as `other`, whatever text of the piece
    /// each was for.
    fn same_as(&self, other: &Yes) -> bool {
        let key = |y: &Yes| {
            (
                y.path.clone(),
                y.tool.clone(),
                y.piece.clone(),
                y.allowed.clone(),
                y.token.clone(),
            )
        };
        key(self) == key(other)
    }
}

impl Default for AdoptedFile {
    fn default() -> Self {
        AdoptedFile {
            schema_version: ADOPTED_SCHEMA_VERSION,
            roots: Vec::new(),
            yeses: Vec::new(),
        }
    }
}

/// What [`adopt`] or [`adopt_suite`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adoption {
    /// The canonical root.
    pub root: PathBuf,
    /// `false` when the root was already listed with its token (nothing was
    /// deleted), or held no ledger at all (nothing to adopt).
    pub newly: bool,
    /// The root holds a ledger (for a suite: at least one case does).
    pub had_ledger: bool,
    /// The build folders deleted (paths; a link is deleted, never its target).
    pub deleted: Vec<PathBuf>,
    /// Units in the plan(s).
    pub units: usize,
    /// Of which verified or merged.
    pub verified: usize,
    /// A folder with no results whose `migration/map/config.toml` came with
    /// the project: this `--adopt` stated it as the person's.
    pub stated_config: bool,
    /// The yeses the adopted plans hold ([`crate::plan::Unit::allowed`]):
    /// nobody said them on this computer, so each piece asks again. Empty
    /// unless `newly`.
    pub asks_again: Vec<AsksAgain>,
    /// The settings that came with the folder and give the judge's builds
    /// with the memory checker switches of their own
    /// ([`crate::memory_checker::Switches`]), each in words. Empty unless
    /// `newly`.
    pub checker_switches: Vec<String>,
}

/// A yes that came with an adopted folder and does not count here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsksAgain {
    /// The project's root, when the adopted root is a benchmark suite.
    pub case: Option<PathBuf>,
    /// The mapped tool whose plan holds the piece.
    pub tool: Option<String>,
    /// The piece's id.
    pub piece: String,
    /// What the plan says was allowed.
    pub permission: crate::allowed::Permission,
}

impl AsksAgain {
    /// What the plan says, in words, with no command: "u-fileio: no test
    /// ever sends a signal; the plan says this was allowed, but no yes of
    /// yours is recorded on this computer: its C says what happens when a
    /// signal arrives, or raises one".
    pub fn words(&self) -> String {
        let unseen = match self.permission {
            crate::allowed::Permission::Environment => "",
            crate::allowed::Permission::Signals => "no test ever sends a signal; ",
        };
        format!(
            "{}: {unseen}{}: its C {}",
            self.piece,
            crate::allowed::SAID_ELSEWHERE_WORDS,
            self.permission.does()
        )
    }
}

impl Adoption {
    /// The lines a command prints for it, in plain words; `tool` is the
    /// mapped tool the command opens, so the commands it names run as
    /// printed.
    pub fn describe(&self, tool: Option<&str>) -> Vec<String> {
        let root = self.root.display();
        if !self.had_ledger && self.stated_config {
            return vec![format!(
                "adopt: {root} holds a migration/map/config.toml that came with the project; \
                 adopting states it as yours"
            )];
        }
        if !self.had_ledger {
            return vec![format!(
                "adopt: {root} holds no migration results yet; nothing to adopt"
            )];
        }
        if !self.newly {
            return vec![format!(
                "adopt: {root} is already trusted on this computer; nothing deleted"
            )];
        }
        let mut lines = vec![format!(
            "adopt: {root} is now trusted on this computer ({})",
            counted(self.units, self.verified)
        )];
        // Each half only when it is true: deletions when something was
        // deleted, claims when something is verified.
        if !self.deleted.is_empty() {
            let n = self.deleted.len();
            let s = if n == 1 { "" } else { "s" };
            lines.push(format!(
                "adopt: deleted {n} build folder{s} made elsewhere; the harness builds what it \
                 needs again here"
            ));
        }
        if self.verified > 0 {
            let (n, s) = (self.verified, if self.verified == 1 { "" } else { "s" });
            lines.push(format!(
                "adopt: {n} verified unit{s} came with it, marked \"made elsewhere\" until you run \
                 `{}` here (`{}` lists them)",
                crate::runtime_view::command_line("verify --made-elsewhere", tool),
                crate::runtime_view::command_line("state status", tool),
            ));
        }
        for asks in &self.asks_again {
            let mut command = crate::runtime_view::command_line(
                &format!("allow {} {}", asks.piece, asks.permission.word()),
                asks.tool.as_deref(),
            );
            if let Some(case) = &asks.case {
                command.push_str(&format!(
                    " --target {}",
                    crate::runtime_view::shell_quote(&case.display().to_string())
                ));
            }
            lines.push(format!(
                "adopt: {}. It asks you again: `{command}`",
                asks.words()
            ));
        }
        lines.extend(self.checker_switches.iter().map(|s| format!("adopt: {s}")));
        lines
    }
}

/// Who a not-adopted refusal speaks to: each reader is told only its own
/// way to adopt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// A `harness` command: add `--adopt` once.
    Command,
    /// The cockpit away from a terminal: start it in one and answer.
    Cockpit,
    /// An agent (harness-mcp): ask the person; an agent never adopts.
    Agent,
}

/// The not-adopted refusal, one sentence: the folder, what it claims, and
/// what `way`'s reader does next.
pub fn refusal(root: &Path, units: usize, verified: usize, way: Way) -> String {
    let head = made_elsewhere(root, units, verified);
    match way {
        Way::Command => format!("{head}: to trust them here, add `--adopt` once"),
        Way::Cockpit => format!(
            "{head}: to trust them here, start the cockpit in a terminal and answer its question"
        ),
        Way::Agent => agent_refusal(root, units, verified, None),
    }
}

/// The refusal an agent (harness-mcp) meets: ask the person, with the
/// command spelled for the server's own `--tool` so it runs as printed.
pub fn agent_refusal(root: &Path, units: usize, verified: usize, tool: Option<&str>) -> String {
    let mut command = format!(
        "harness state status --adopt --target {}",
        crate::runtime_view::shell_quote(&root.display().to_string())
    );
    if let Some(id) = tool {
        command.push_str(&format!(" --tool {id}"));
    }
    format!(
        "{}: ask the person to adopt it (`{command}`, or the cockpit's question); an agent never \
         adopts",
        made_elsewhere(root, units, verified)
    )
}

/// The refusal's first half: the folder and what its ledger claims.
pub fn made_elsewhere(root: &Path, units: usize, verified: usize) -> String {
    format!(
        "{}: this folder already holds migration results made elsewhere ({})",
        root.display(),
        counted(units, verified)
    )
}

/// `3 units, 1 verified` (the refusal's words).
pub fn counted(units: usize, verified: usize) -> String {
    let s = if units == 1 { "" } else { "s" };
    format!("{units} unit{s}, {verified} verified")
}

/// The adoption file's path: `$RUHARNESS_ADOPTED` when set (and not empty),
/// else `~/Library/Application Support/ruharness/adopted.toml`.
pub fn adoption_file() -> Result<PathBuf, Error> {
    if let Some(path) = std::env::var_os(ADOPTED_ENV).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            Error::Invariant(
                "cannot find the adoption file: neither $RUHARNESS_ADOPTED nor $HOME is set; \
                 set one of them"
                    .into(),
            )
        })?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("ruharness")
        .join("adopted.toml"))
}

/// Where a root's token lives.
pub fn token_path(root: &Path, scope: Scope) -> PathBuf {
    match scope {
        Scope::Project => root.join(MIGRATION_DIR).join(TOKEN_FILE),
        Scope::Suite => root.join(TOKEN_FILE),
    }
}

/// `root` holds a ledger: `<root>/migration` exists (as anything — a link
/// to a folder counts too).
pub fn has_ledger(root: &Path) -> bool {
    std::fs::symlink_metadata(root.join(MIGRATION_DIR)).is_ok()
}

/// `root` holds results: its `migration/` exists and is not one that holds
/// none ([`holds_no_results`]). Only such a folder is asked about.
pub fn holds_results(root: &Path) -> bool {
    has_ledger(root) && !holds_no_results(&root.join(MIGRATION_DIR))
}

/// Does `dir` (a `migration/` folder) hold no results? It does when it is a
/// real folder holding only what a person writes by hand —
/// `tools/<id>/harness.toml` files and `map/config.toml` — and the
/// harness's bookkeeping (`.gitignore`, the writer locks, the token, the
/// cockpit's run log alone in `build/`; `.DS_Store` ignored): no facts,
/// plan, units, map file or verdicts. Such a folder is the project's own
/// ledger, made here; an empty one too.
pub fn holds_no_results(dir: &Path) -> bool {
    let only_files = |dir: &Path, allowed: &[&str]| {
        is_real_dir(dir)
            && names_in(dir).is_some_and(|names| {
                names
                    .iter()
                    .all(|(name, path)| allowed.contains(&name.as_str()) && is_real_file(path))
            })
    };
    if !is_real_dir(dir) {
        return false;
    }
    let Some(names) = names_in(dir) else {
        return false;
    };
    names.iter().all(|(name, path)| match name.as_str() {
        ".gitignore" | ".lock" | TOKEN_FILE => is_real_file(path),
        "map" => only_files(path, &["config.toml", ".lock"]),
        // The cockpit's diary (docs/RUN-LOG-DESIGN.md §1) and its record of
        // its last plan run are the things the cockpit writes here, and no
        // result; anything else built is.
        "build" => only_files(
            path,
            &[
                crate::ledger::COCKPIT_LOG_FILE,
                crate::ledger::PLAN_RUN_FILE,
            ],
        ),
        "tools" => {
            is_real_dir(path)
                && names_in(path).is_some_and(|tools| {
                    tools
                        .iter()
                        .all(|(_, tool)| only_files(tool, &["harness.toml", ".lock"]))
                })
        }
        _ => false,
    })
}

/// The entries of `dir` with their paths, `.DS_Store` left out; `None` when
/// it cannot be read or holds a name that is not UTF-8.
fn names_in(dir: &Path) -> Option<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if name != IGNORED {
            out.push((name, entry.path()));
        }
    }
    Some(out)
}

fn is_real_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// Is `dir` (a `migration/` folder) the harness's? It is when it is a real
/// folder holding `facts.jsonl`, `plan.toml`, `map/` or `tools/` and nothing
/// outside [`FIXED_NAMES`] (`.DS_Store` ignored); otherwise it is the
/// project's own.
pub fn is_harness_ledger(dir: &Path) -> bool {
    if !is_real_dir(dir) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut marker = false;
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return false;
        };
        if name == IGNORED {
            continue;
        }
        if !FIXED_NAMES.contains(&name) {
            return false;
        }
        marker |= HARNESS_MARKERS.contains(&name);
    }
    marker
}

// ---------- the roots trusted for this process ----------

/// Roots whose ledger this very process created (they held none when it
/// started): trusted until the process records them in the adoption file.
static CREATED_HERE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Note that `root` held no ledger when this command started: what the
/// command itself writes there is trusted for the rest of the process (the
/// command records it with [`record_created`] when it ends).
pub fn note_created_here(root: &Path) {
    let root = canonical(root);
    if let Ok(mut roots) = CREATED_HERE.lock() {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
}

fn created_here(root: &Path) -> bool {
    CREATED_HERE
        .lock()
        .map(|roots| root.ancestors().any(|a| roots.iter().any(|r| r == a)))
        .unwrap_or(false)
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

// ---------- the check ----------

/// The one check every reader of a ledger goes through: `Ok` when `root`
/// holds no results ([`holds_results`]), or its root (or a benchmark suite
/// above it) is listed in the adoption file with the token the project
/// holds; else [`Error::ForeignMigration`] when its `migration/` is not the
/// harness's at all (said before any adoption question), else
/// [`Error::NotAdopted`], saying how many units and verified units the
/// ledger claims.
pub fn check(root: &Path) -> Result<(), Error> {
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    if !holds_results(&root) || created_here(&root) {
        return Ok(());
    }
    let file = read_adopted(&adoption_file()?)?;
    if trusted(&file, &root) {
        return Ok(());
    }
    if !is_harness_ledger(&root.join(MIGRATION_DIR)) {
        return Err(Error::ForeignMigration { root });
    }
    let (units, verified) = count_units(&root);
    Err(Error::NotAdopted {
        root,
        units,
        verified,
    })
}

/// [`check`] for a benchmark suite: `Ok` when no case under it holds a
/// ledger, or the suite is listed with its token; else
/// [`Error::NotAdopted`] with the cases' totals.
pub fn check_suite(suite: &Path) -> Result<(), Error> {
    let suite = suite.canonicalize().map_err(|e| Error::io(suite, e))?;
    let cases = case_ledgers(&suite);
    if cases.is_empty() || created_here(&suite) {
        return Ok(());
    }
    let file = read_adopted(&adoption_file()?)?;
    if listed(&file, &suite, Scope::Suite) {
        return Ok(());
    }
    let (units, verified) = cases.iter().fold((0, 0), |(u, v), case| {
        let (cu, cv) = count_units(case);
        (u + cu, v + cv)
    });
    Err(Error::NotAdopted {
        root: suite,
        units,
        verified,
    })
}

/// Whether `suite` holds a case with a ledger.
pub fn suite_has_ledger(suite: &Path) -> bool {
    !case_ledgers(&canonical(suite)).is_empty()
}

fn trusted(file: &AdoptedFile, root: &Path) -> bool {
    listed(file, root, Scope::Project)
        || root
            .ancestors()
            .any(|a| a != root && listed(file, a, Scope::Suite))
}

/// `root` is listed with `scope` and the token its project holds.
fn listed(file: &AdoptedFile, root: &Path, scope: Scope) -> bool {
    let Some(token) = read_token(&token_path(root, scope)) else {
        return false;
    };
    file.roots
        .iter()
        .any(|e| e.scope == scope && e.path == root && e.token == token)
}

/// The token a project holds, when it is a well-formed one (32 lowercase
/// hex digits in a regular file, never read through a link).
fn read_token(path: &Path) -> Option<String> {
    let bytes = read_regular(path, MAX_TOKEN_BYTES).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let token = text.trim();
    (token.len() == 32
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    .then(|| token.to_string())
}

/// Units and verified units the project's ledgers claim: the root's
/// `migration/` and each mapped tool's under `migration/tools/` (0, 0 for a
/// ledger with no readable plan).
fn count_units(root: &Path) -> (usize, usize) {
    let migration = root.join(MIGRATION_DIR);
    std::iter::once(migration.clone())
        .chain(real_dirs(&migration.join(crate::config::TOOLS_DIR)))
        .map(|ledger| count_plan(&ledger.join("plan.toml")))
        .fold((0, 0), |(u, v), (cu, cv)| (u + cu, v + cv))
}

/// Units and verified units one plan claims.
fn count_plan(path: &Path) -> (usize, usize) {
    let Ok(bytes) = read_regular(path, MAX_PLAN_BYTES) else {
        return (0, 0);
    };
    let Ok(plan) = Plan::parse(path, &String::from_utf8_lossy(&bytes)) else {
        return (0, 0);
    };
    let verified = plan
        .units
        .iter()
        .filter(|u| matches!(u.status, UnitStatus::Verified | UnitStatus::Merged))
        .count();
    (plan.units.len(), verified)
}

/// The case roots under `<suite>/cases/` that hold a ledger (real folders
/// only; a case's own folders are not searched below its ledger).
fn case_ledgers(suite: &Path) -> Vec<PathBuf> {
    all_case_ledgers(suite).0
}

/// [`case_ledgers`], and the first folder on the way that could not be
/// listed, whole or one thing in it.
fn all_case_ledgers(suite: &Path) -> (Vec<PathBuf>, Option<Error>) {
    fn walk(dir: &Path, depth: usize, out: &mut (Vec<PathBuf>, Option<Error>)) {
        if has_ledger(dir) {
            out.0.push(dir.to_path_buf());
            return;
        }
        if depth == 0 {
            return;
        }
        let mut dirs = Vec::new();
        let mut failed = |e| {
            out.1.get_or_insert(Error::io(dir, e));
        };
        match std::fs::read_dir(dir) {
            Ok(entries) => {
                for entry in entries {
                    match entry.and_then(|e| Ok((e.file_type()?.is_dir(), e.path()))) {
                        Ok((true, path)) => dirs.push(path),
                        Ok(_) => {}
                        Err(e) => failed(e),
                    }
                }
            }
            Err(e) => failed(e),
        }
        dirs.sort();
        for d in dirs {
            walk(&d, depth - 1, out);
        }
    }
    let mut out = (Vec::new(), None);
    let cases = suite.join(crate::bench::CASES_DIR);
    if std::fs::symlink_metadata(&cases).is_ok_and(|m| m.file_type().is_dir()) {
        walk(&cases, MAX_CASE_DEPTH, &mut out);
    }
    out
}

/// Whether [`case_ledgers`] looks at `case`, a folder under `suite`.
fn is_a_case_place(suite: &Path, case: &Path) -> bool {
    let Ok(under) = case.strip_prefix(suite.join(crate::bench::CASES_DIR)) else {
        return false;
    };
    let above = case.ancestors().skip(1).take_while(|a| *a != suite);
    under.components().count() <= MAX_CASE_DEPTH && above.into_iter().all(|a| !has_ledger(a))
}

// ---------- the adoption file ----------

fn read_adopted(path: &Path) -> Result<AdoptedFile, Error> {
    // The person's own file, outside every project, replaced whole by a
    // rename while others read it: one open, then a bounded read of that
    // handle (never a look-then-open, which a concurrent rename would fail).
    let bytes = match std::fs::File::open(path) {
        Ok(f) => {
            use std::io::Read;
            let mut bytes = Vec::new();
            f.take(MAX_ADOPTED_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| Error::io(path, e))?;
            if bytes.len() as u64 > MAX_ADOPTED_BYTES {
                return Err(Error::parse(
                    path,
                    format!("longer than {MAX_ADOPTED_BYTES} bytes; fix or delete the file"),
                ));
            }
            bytes
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AdoptedFile::default()),
        Err(e) => return Err(Error::io(path, e)),
    };
    let text = String::from_utf8(bytes)
        .map_err(|_| Error::parse(path, "not UTF-8; fix or delete the file"))?;
    let file: AdoptedFile = toml::from_str(&text)
        .map_err(|e| Error::parse(path, format!("{e}; fix or delete the file")))?;
    if file.schema_version > ADOPTED_SCHEMA_VERSION {
        return Err(Error::SchemaTooNew {
            path: path.into(),
            found: file.schema_version,
            supported: ADOPTED_SCHEMA_VERSION,
        });
    }
    Ok(file)
}

/// Give every adopted entry the list of what came with it, where the harness
/// that wrote it made none, or none of the reports ([`Entry::lists_reports`]):
/// its files' times are read once more, and never again. Where its folders
/// cannot be listed, they go on being asked.
fn complete_lists(file: &mut AdoptedFile) {
    for e in file.roots.iter_mut().filter(|e| e.how == How::Adopted) {
        if e.lists_reports() {
            continue;
        }
        let Ok(there) = came_with(&e.path, e.scope) else {
            continue;
        };
        let (reports, others): (BTreeMap<_, _>, _) =
            there.into_iter().partition(|(name, _)| is_report(name));
        let mut came = e.came_with.take().unwrap_or_else(|| {
            let elsewhere = |name: &str, digest: &str| {
                digest == NO_DIGEST || !written_since(&e.path.join(name), e.adopted_ms)
            };
            let others = others.into_iter();
            others.filter(|(n, d)| elsewhere(n, d)).collect()
        });
        // A report there now that no list has a word on: nobody looked for it
        // that day, so it is never said to have come with the project, only
        // that its own time does not show a run made here.
        for name in reports.into_keys() {
            let report = e.path.join(&name);
            if !came.contains_key(&name) && !ran_since(&report, e.adopted_ms) {
                came.insert(name, NO_DIGEST.to_string());
            }
        }
        e.came_with = Some(came);
        e.reports_listed = true;
    }
}

/// Hold the adoption file's lock (an exclusive `flock` on
/// `<file>.lock`, waited for) while `change` edits the file; entries whose
/// root no longer exists are dropped, and the file is replaced atomically.
fn update<T>(change: impl FnOnce(&mut AdoptedFile) -> Result<T, Error>) -> Result<T, Error> {
    let path = adoption_file()?;
    let dir = path
        .parent()
        .ok_or_else(|| Error::Invariant(format!("{} has no parent folder", path.display())))?;
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let mut lock_name = path.file_name().unwrap_or_default().to_os_string();
    lock_name.push(".lock");
    let lock_path = dir.join(lock_name);
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| Error::io(&lock_path, e))?;
    lock.lock().map_err(|e| Error::io(&lock_path, e))?;
    let mut file = read_adopted(&path)?;
    file.roots
        .retain(|e| std::fs::symlink_metadata(&e.path).is_ok());
    complete_lists(&mut file);
    let out = change(&mut file)?;
    // A yes goes with the root it was said under.
    let tokens: Vec<String> = file.roots.iter().map(|e| e.token.clone()).collect();
    file.yeses.retain(|y| tokens.contains(&y.token));
    file.yeses.sort();
    file.yeses.dedup();
    file.schema_version = ADOPTED_SCHEMA_VERSION;
    let mut text = String::from(
        "# RuHarness: the folders whose migration results this computer trusts.\n\
         # Written by the harness (`--adopt`, and the first command that makes a ledger).\n\
         # Each [[yes]] is one of yours to `harness allow`.\n",
    );
    text.push_str(
        &toml::to_string(&file)
            .map_err(|e| Error::Invariant(format!("cannot write the adoption file: {e}")))?,
    );
    write_atomic(&path, text.as_bytes())?;
    drop(lock);
    Ok(out)
}

/// A fresh random token written at `path`, replacing any there: what the
/// person's `--adopt` of a project and the first command that makes a
/// project's ledger record, so a token a download shipped is never trusted.
fn fresh_token(path: &Path) -> Result<String, Error> {
    let token = crate::hash::random_hex(16);
    write_atomic(path, format!("{token}\n").as_bytes())?;
    Ok(token)
}

/// The token at `path` when well formed, else a new one written there —
/// made only when no file is there, so processes racing on one fixture
/// agree on one token. Only the test helper and a benchmark suite's
/// adoption (whose trust is `corpus.lock`) keep a token already there.
fn ensure_token(path: &Path) -> Result<String, Error> {
    if let Some(token) = read_token(path) {
        return Ok(token);
    }
    use std::io::Write;
    let token = crate::hash::random_hex(16);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    // Created only when nothing is there (never through a link): the one
    // that creates it writes its 33 bytes; another that finds it reads it
    // once written.
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => {
            file.write_all(format!("{token}\n").as_bytes())
                .map_err(|e| Error::io(path, e))?;
            Ok(token)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            for _ in 0..100 {
                if let Some(theirs) = read_token(path) {
                    return Ok(theirs);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // A file there that is no token: replaced.
            fresh_token(path)
        }
        Err(e) => Err(Error::io(path, e)),
    }
}

/// The token a root is recorded with: a project's is always fresh; a
/// benchmark suite keeps the one it holds.
fn token_for(root: &Path, scope: Scope) -> Result<String, Error> {
    match scope {
        Scope::Project => fresh_token(&token_path(root, scope)),
        Scope::Suite => ensure_token(&token_path(root, scope)),
    }
}

fn upsert(
    file: &mut AdoptedFile,
    root: &Path,
    token: String,
    scope: Scope,
    how: How,
) -> Result<(), Error> {
    // What came with one the person adopts: every verdict there is now is
    // shown as made elsewhere until `verify` runs it here.
    let came = match how {
        How::Adopted => Some(came_with(root, scope)?),
        How::Created => None,
    };
    listed_as(file, root, token, scope, came);
    Ok(())
}

/// List `root`, in the place of what was listed of it: adopted, with what
/// `came_with` it, or made here.
fn listed_as(
    file: &mut AdoptedFile,
    root: &Path,
    token: String,
    scope: Scope,
    came_with: Option<BTreeMap<String, String>>,
) {
    let (how, adopted_ms) = match came_with {
        Some(_) => (How::Adopted, Some(now_ms())),
        None => (How::Created, None),
    };
    file.roots.retain(|e| e.path != root);
    file.roots.push(Entry {
        path: root.to_path_buf(),
        token,
        scope,
        how,
        // At first sight, a project's `config.toml` came with it.
        shipped_config: match (scope, how) {
            (Scope::Project, How::Created) => map_config_hash(root),
            _ => None,
        },
        adopted_ms,
        reports_listed: came_with.is_some(),
        came_with,
    });
    file.roots.sort_by(|a, b| a.path.cmp(&b.path));
}

// ---------- the person's yeses ----------

/// The project's root and its mapped tool, from where its plan is:
/// `<root>/migration/plan.toml`, or `<root>/migration/tools/<id>/plan.toml`.
/// `None` for a plan anywhere else.
fn plan_place(plan: &Path) -> Option<(PathBuf, Option<String>)> {
    let named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n == name);
    let folder = plan.parent().filter(|_| named(plan, "plan.toml"))?;
    let (migration, tool) = if named(folder, MIGRATION_DIR) {
        (folder, None)
    } else {
        let tools = folder
            .parent()
            .filter(|t| named(t, crate::config::TOOLS_DIR))?;
        let tool = folder.file_name()?.to_str()?.to_string();
        (tools.parent()?, Some(tool))
    };
    let root = migration
        .parent()
        .filter(|_| named(migration, MIGRATION_DIR))?;
    // `migration/plan.toml` as a relative path has the empty root.
    let root = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    Some((root.canonicalize().ok()?, tool))
}

/// The token this computer trusts `root` by: the project's own, or that of
/// a benchmark suite above it. `None` for a root it does not trust.
fn covering_token(file: &AdoptedFile, root: &Path) -> Option<String> {
    root.ancestors().find_map(|a| {
        let scope = if a == root {
            Scope::Project
        } else {
            Scope::Suite
        };
        listed(file, a, scope)
            .then(|| read_token(&token_path(a, scope)))
            .flatten()
    })
}

/// The yeses the person said on this computer for the pieces of the plan at
/// `plan` ([`say_yes`]): piece and permission, and whether each counts for
/// the piece as `units` has it. One said for a part of a cut file counts for
/// that text of it alone ([`crate::cut::text_of_parts`]). Empty when there is
/// none, and when the record cannot be read (a yes that cannot be shown does
/// not count).
pub fn said_here(
    plan: &Path,
    units: &[crate::Unit],
) -> Vec<(
    String,
    crate::allowed::Permission,
    Result<(), crate::allowed::Earlier>,
)> {
    use crate::allowed::{Earlier, Permission};
    let said = || -> Option<Vec<_>> {
        let (root, tool) = plan_place(plan)?;
        let file = read_adopted(&adoption_file().ok()?).ok()?;
        let token = covering_token(&file, &root)?;
        let ours = |y: &&Yes| y.path == root && y.tool == tool && y.token == token;
        Some(
            (file.yeses.iter().filter(ours))
                .filter_map(|y| {
                    let unit = units.iter().find(|u| u.id == y.piece)?;
                    let permission = Permission::from_word(&y.allowed)?;
                    let now = crate::cut::text_of_parts(&root, unit);
                    let counts = match (&y.text, now) {
                        (said, Ok(now)) if *said == now => Ok(()),
                        (None, _) => Err(Earlier::NoText),
                        (Some(_), _) => Err(Earlier::OtherText),
                    };
                    Some((y.piece.clone(), permission, counts))
                })
                .collect(),
        )
    };
    said().unwrap_or_default()
}

/// Record, on this computer and outside the project, the person's yes to
/// `permission` for `piece` of the plan at `plan`; with `yes` false, take it
/// out. Returns whether the record changed. A project this computer has not
/// listed yet is listed first, as the first command that makes its ledger
/// does.
pub fn say_yes(
    plan: &Path,
    piece: &str,
    permission: crate::allowed::Permission,
    yes: bool,
) -> Result<bool, Error> {
    let Some((root, tool)) = plan_place(plan) else {
        return Err(Error::Invariant(format!(
            "{} is not where a project keeps its plan: no yes can be recorded for it",
            plan.display()
        )));
    };
    check(&root)?;
    // A yes to a part of a cut file is for the text the part has now.
    let text = match yes {
        true => crate::cut::text_of_parts(&root, Plan::load(plan)?.unit(piece)?)?,
        false => None,
    };
    update(|file| {
        let token = match covering_token(file, &root) {
            Some(token) => token,
            None if !yes => return Ok(false),
            None => {
                let token = token_for(&root, Scope::Project)?;
                upsert(file, &root, token.clone(), Scope::Project, How::Created)?;
                token
            }
        };
        let said = Yes {
            path: root.clone(),
            tool: tool.clone(),
            piece: piece.to_string(),
            allowed: permission.word().to_string(),
            token,
            text,
        };
        let before = file.yeses.clone();
        if yes && before.contains(&said) {
            return Ok(false);
        }
        // One for another text is replaced, never kept beside it.
        file.yeses.retain(|y| !y.same_as(&said));
        if yes {
            file.yeses.push(said);
        }
        Ok(file.yeses != before)
    })
}

/// The yeses the plans under `root` hold: the project's own plan and each
/// mapped tool's.
fn yeses_in_plans(root: &Path, case: bool) -> Vec<AsksAgain> {
    let migration = root.join(MIGRATION_DIR);
    let tools = real_dirs(&migration.join(crate::config::TOOLS_DIR));
    let mut out = Vec::new();
    for ledger in std::iter::once(migration).chain(tools) {
        let path = ledger.join("plan.toml");
        let Some(plan) = read_regular(&path, MAX_PLAN_BYTES)
            .ok()
            .and_then(|bytes| Plan::parse(&path, &String::from_utf8_lossy(&bytes)).ok())
        else {
            continue;
        };
        let tool = plan_place(&path).and_then(|(_, tool)| tool);
        // Not of a piece set aside: nothing is asked of it while it is.
        let asked = |u: &&crate::Unit| u.status != crate::UnitStatus::Blocked;
        for unit in plan.units.iter().filter(asked) {
            let said = unit.allowed.iter();
            out.extend(
                said.filter_map(|w| crate::allowed::Permission::from_word(w))
                    .map(|permission| AsksAgain {
                        case: case.then(|| root.to_path_buf()),
                        tool: tool.clone(),
                        piece: unit.id.clone(),
                        permission,
                    }),
            );
        }
    }
    out
}

/// What the project's settings (`harness.toml`, and each mapped tool's)
/// give the judge's builds with the memory checker, in words that name each
/// file from `adopted`. A file the harness refuses anyway says nothing here.
fn checker_switches(root: &Path, adopted: &Path) -> Vec<String> {
    let tools = real_dirs(&root.join(MIGRATION_DIR).join(crate::config::TOOLS_DIR));
    std::iter::once(root.to_path_buf())
        .chain(tools)
        .filter_map(|dir| {
            let file = dir.join(crate::config::CONFIG_FILE);
            let config = crate::TargetConfig::load_file(&file, root).ok()?;
            let switches = crate::memory_checker::Switches::of(&config).ok()?;
            (!switches.is_empty()).then(|| {
                format!(
                    "{} came with the project and gives the judge's builds with the memory \
                     checker {} ({}): the checker may see less of the C because of it; take that \
                     line out if you do not want it",
                    file.strip_prefix(adopted).unwrap_or(&file).display(),
                    switches.words(),
                    crate::memory_checker::SETTING
                )
            })
        })
        .collect()
}

// ---------- the map's configuration that came with the project ----------

/// The map's configuration file, relative to the project root.
const MAP_CONFIG: &str = "map/config.toml";

/// The hash (`blake3:<hex>` of its bytes) of `root`'s
/// `migration/map/config.toml` when it is a regular file of at most 1 MiB.
fn map_config_hash(root: &Path) -> Option<String> {
    let path = root.join(MIGRATION_DIR).join(MAP_CONFIG);
    read_regular(&path, 1 << 20)
        .ok()
        .map(|b| crate::hash::bytes_hash(&b))
}

/// The person stated the project's `config.toml` (`--adopt`): the hash
/// recorded at first sight is dropped.
fn state_config(file: &mut AdoptedFile, root: &Path) {
    for e in file.roots.iter_mut().filter(|e| e.path == root) {
        e.shipped_config = None;
    }
}

/// The person wrote `root`'s `config.toml` with a command of theirs (`project
/// map --flags`): the root is recorded as made here if it is not listed yet
/// (its `migration/` must exist), and the file is the person's, never one
/// that came with the project. Nothing for a root under an adopted suite,
/// which is the person's already.
pub fn record_stated_config(root: &Path) -> Result<(), Error> {
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    if !has_ledger(&root) {
        return Ok(());
    }
    update(|file| {
        if !listed(file, &root, Scope::Project) {
            if trusted(file, &root) {
                return Ok(());
            }
            let token = token_for(&root, Scope::Project)?;
            upsert(file, &root, token, Scope::Project, How::Created)?;
        }
        state_config(file, &root);
        Ok(())
    })
}

/// The hash of the `migration/map/config.toml` that came with the project
/// at `root` (docs/PROJECT-MAP-DESIGN.md §3.2): for a root this computer
/// has recorded with its token, the file's hash when it was first recorded
/// (`None` when it held none then, or the person's `--adopt` stated it);
/// for a root not recorded yet, the file's hash now — it is being seen for
/// the first time. While the file still has this hash, the map shows its
/// configuration as proposed by the project, never as the person's.
pub fn shipped_config_hash(root: &Path) -> Option<String> {
    let root = canonical(root);
    let Ok(file) = adoption_file().and_then(|p| read_adopted(&p)) else {
        return map_config_hash(&root);
    };
    if listed(&file, &root, Scope::Project) {
        return file
            .roots
            .iter()
            .find(|e| e.scope == Scope::Project && e.path == root)
            .and_then(|e| e.shipped_config.clone());
    }
    if trusted(&file, &root) {
        // Under an adopted suite: the person's.
        return None;
    }
    map_config_hash(&root)
}

/// Milliseconds since 1970 now (0 on a clock set before 1970).
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// What [`came_with`] says of a file it did not read: behind a link, not a
/// file, or not readable. Nothing has this digest, so whatever stands there
/// later is made elsewhere until it is made here.
const NO_DIGEST: &str = "";

/// The files under the adopted `root` that say something was checked or
/// written: the latest verdict of every piece, the record of the Rust
/// program's last write and the reports of the two checks of the whole
/// program ([`is_report`]), in each of its ledgers, a mapped tool's too, linked
/// ones as well. Each by its path from `root`, with the digest of its bytes
/// or [`NO_DIGEST`]. A folder that cannot be listed is an error: what it
/// holds would read as made here.
fn came_with(root: &Path, scope: Scope) -> Result<BTreeMap<String, String>, Error> {
    let projects = match scope {
        Scope::Project => vec![root.to_path_buf()],
        Scope::Suite => match all_case_ledgers(root) {
            (_, Some(e)) => return Err(e),
            (cases, None) => cases,
        },
    };
    let mut came = BTreeMap::new();
    for project in projects {
        let own = project.join(MIGRATION_DIR);
        let mut ledgers = inside(&own.join(crate::config::TOOLS_DIR))?;
        ledgers.push(own);
        for ledger in ledgers {
            let units = inside(&ledger.join("units"))?;
            let verdicts = units.iter().map(|u| u.join("oracle-latest.json"));
            let of_the_program = [
                ledger.join(crate::export::RECORD_FILE),
                ledger.join(crate::inputs_check::REPORT_FILE),
                (ledger.join(crate::own_tests::DIR)).join(crate::own_tests::REPORT_FILE),
            ];
            for path in verdicts.chain(of_the_program).filter(|p| !is_absent(p)) {
                // A name that is not UTF-8 is on no list, and never made here.
                let name = path.strip_prefix(root).ok().and_then(Path::to_str);
                if let Some(name) = name {
                    let digest = name_of(root, root, &path)
                        .and_then(|_| crate::hash::file_hash(&path).ok())
                        .unwrap_or_else(|| NO_DIGEST.to_string());
                    came.insert(name.to_string(), digest);
                }
            }
        }
    }
    Ok(came)
}

/// Whether the file listed under `name` ([`came_with`]) is the report of a
/// check of the whole program: on many real inputs, or the project's own
/// tests. Such a report says when it ran, which a verdict never does.
fn is_report(name: &str) -> bool {
    let name = Path::new(name);
    let own = Path::new(crate::own_tests::DIR).join(crate::own_tests::REPORT_FILE);
    name.ends_with(crate::inputs_check::REPORT_FILE) || name.ends_with(own)
}

/// When each result in the report at `path` was made, as it says itself: one
/// time in the report on real inputs, one for each suite of own tests. `None`
/// when it cannot be read.
fn ran_at(path: &Path) -> Option<Vec<String>> {
    if path.ends_with(crate::inputs_check::REPORT_FILE) {
        return Some(vec![crate::inputs_check::load_at(path)?.ran_at]);
    }
    let report = crate::own_tests::Report::load(path, None).ok()?;
    Some(report.suites.into_iter().map(|s| s.ran_at).collect())
}

/// Whether every result in the report at `path` was made since `adopted_ms`,
/// by the times it holds; no when that cannot be told.
fn ran_since(path: &Path, adopted_ms: Option<u64>) -> bool {
    ran_at(path).is_some_and(|times| times.iter().all(|t| is_since(t, adopted_ms)))
}

/// Whether the time a result says it was made at is not before `adopted_ms`,
/// to the second a report keeps, nor still to come. No when there is no
/// `adopted_ms`, or it is no time.
fn is_since(ran_at: &str, adopted_ms: Option<u64>) -> bool {
    match (crate::ledger::utc_secs(ran_at), adopted_ms) {
        (Some(ran), Some(adopted)) => (adopted / 1000..=now_ms() / 1000).contains(&ran),
        _ => false,
    }
}

/// Everything directly inside `dir`, read through links; nothing when there
/// is no such folder.
fn inside(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::read_dir(dir) {
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(Vec::new()),
        entries => entries
            .and_then(|all| all.map(|e| Ok(e?.path())).collect())
            .map_err(|e| Error::io(dir, e)),
    }
}

/// Whether nothing at all is at `path` (a link to nothing is something).
fn is_absent(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    std::fs::symlink_metadata(path).is_err_and(|e| matches!(e.kind(), NotFound | NotADirectory))
}

/// The name [`came_with`] lists the file at `path` under: its path from
/// `base`, an adopted folder at or above `root` (both canonical), as the disk
/// spells it. `None` when it is a link or no file, when a folder between
/// `root` and it is a link, and when that cannot be told.
fn name_of(base: &Path, root: &Path, path: &Path) -> Option<String> {
    let is_root = |a: &&Path| a.canonicalize().is_ok_and(|a| a == root);
    // The outermost: a link further in may lead back to the root.
    let given = path.ancestors().filter(is_root).last()?;
    let mut at = root.to_path_buf();
    for part in path.strip_prefix(given).ok()?.components() {
        let std::path::Component::Normal(part) = part else {
            return None;
        };
        at.push(part);
        if std::fs::symlink_metadata(&at).ok()?.is_symlink() {
            return None;
        }
    }
    let spelt = at.canonicalize().ok().filter(|at| at.is_file())?;
    Some(spelt.strip_prefix(base).ok()?.to_str()?.to_string())
}

/// The first folder on the way from `root` to the file at `path` that is a
/// link: what is checked behind one always reads as made elsewhere
/// ([`made_before_adoption`]), for it is not only this project's.
pub fn linked_folder(root: &Path, path: &Path) -> Option<PathBuf> {
    let folders = path.parent()?.strip_prefix(root).ok()?;
    let mut at = root.to_path_buf();
    folders.components().find_map(|part| {
        at.push(part);
        let linked = std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_symlink());
        linked.then(|| at.clone())
    })
}

/// What is said of `unit`, whose verdict is behind the link `folder`
/// ([`linked_folder`], as the person finds it from the project's folder): no
/// check of it here can read as made here, and the way out.
pub fn linked_words(folder: &str, unit: &str) -> String {
    format!(
        "{} is a link, so every check of {unit} reads as made elsewhere: put the folder itself \
         there",
        crate::text::safe_line(folder)
    )
}

/// The entry of the root that covers `root` (the project itself, or a
/// benchmark suite above it), listed with the token it holds.
fn covering<'a>(file: &'a AdoptedFile, root: &Path) -> Option<&'a Entry> {
    root.ancestors().find_map(|a| {
        let scope = if a == root {
            Scope::Project
        } else {
            Scope::Suite
        };
        listed(file, a, scope)
            .then(|| file.roots.iter().find(|e| e.path == a && e.scope == scope))
            .flatten()
    })
}

/// Whether the file at `path` was last written after `ms` (milliseconds
/// since 1970), by its time. No time to compare with, one that cannot be
/// read and one still to come say no.
fn written_since(path: &Path, ms: Option<u64>) -> bool {
    let Some(ms) = ms else {
        return false;
    };
    let adopted = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|written| written > adopted && written <= std::time::SystemTime::now())
}

/// Was the verdict (or the record of the program's last write) at `path` made
/// elsewhere, as far as this computer can tell? Every doubt says yes; only
/// where nothing is at `path` there is nothing to say it of.
///
/// In a project the person adopted it was when it is one of the files listed
/// then, byte for byte ([`came_with`]). A verdict records no time of its own
/// (it binds content, never timestamps: docs/SCHEMAS.md "Verdicts"), and its
/// file's time says when the project was copied, checked out or restored, so
/// neither is asked. Only for a root adopted by an earlier harness, which
/// listed nothing, the file's time stands in, until the next change of the
/// adoption file lists what it says then.
pub fn made_before_adoption(root: &Path, path: &Path) -> bool {
    !is_absent(path) && !known_made_here(root, path).unwrap_or(false)
}

/// Where a result in a report of a check of the whole program was made, as
/// far as this computer can tell ([`report_made`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// On this computer: in a project made here, or since the person adopted
    /// it.
    Here,
    /// It came with the project: the adoption lists the report, and it is
    /// still the same byte for byte.
    CameWith,
    /// That cannot be told, so it is not known to have been made on this
    /// computer.
    NotKnown,
}

/// What is known of a report, before the time of a result in it is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known {
    /// Whatever the time says.
    Made(Made),
    /// The project was adopted at this time, and the report is not one that
    /// came with it.
    AdoptedAt(u64),
}

/// The report at [`report_made`]'s path, for the time of each result in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportMade(Known);

impl ReportMade {
    /// Where the result that says it was made at `ran_at` was made.
    pub fn at(self, ran_at: &str) -> Made {
        match self.0 {
            Known::Made(made) => made,
            Known::AdoptedAt(ms) if is_since(ran_at, Some(ms)) => Made::Here,
            Known::AdoptedAt(_) => Made::NotKnown,
        }
    }
}

/// Where the report at `path` of a check of the whole program (`<ledger>/
/// inputs-check.json`, `<ledger>/own-tests/report.json`) was made. It came
/// with an adopted project only when the adoption's list says so. Any other
/// there is held to the time each of its results says it was made at: an
/// earlier harness listed no report and took none out of the list, and one
/// brought in after the adoption is on no list. Where the adoption's own time
/// was not kept, only [`made_here`] tells. It reads, and writes nothing.
pub fn report_made(root: &Path, path: &Path) -> ReportMade {
    ReportMade(known_of_report(root, path).unwrap_or(Known::Made(Made::NotKnown)))
}

/// [`report_made`]; `None` when it cannot be told.
fn known_of_report(root: &Path, path: &Path) -> Option<Known> {
    let root = root.canonicalize().ok()?;
    let file = read_adopted(&adoption_file().ok()?).ok()?;
    let Some(entry) = covering(&file, &root) else {
        return created_here(&root).then_some(Known::Made(Made::Here));
    };
    if entry.how == How::Created {
        return Some(Known::Made(Made::Here));
    }
    if entry.scope == Scope::Suite && !is_a_case_place(&entry.path, &root) {
        return None;
    }
    let name = name_of(&entry.path, &root, path)?;
    let now = crate::hash::file_hash(path).ok()?;
    let listed = entry.came_with.as_ref().and_then(|came| came.get(&name));
    if listed.is_some_and(|then| *then == now) {
        return Some(Known::Made(Made::CameWith));
    }
    match entry.adopted_ms {
        Some(ms) => Some(Known::AdoptedAt(ms)),
        // Taken out of the list when it was written here, or never on it.
        None if entry.lists_reports() && listed.is_none() => Some(Known::Made(Made::Here)),
        None => None,
    }
}

/// Whether the file at `path` was made here; `None` when that cannot be told.
fn known_made_here(root: &Path, path: &Path) -> Option<bool> {
    if path.to_str().is_some_and(is_report) {
        let made = report_made(root, path);
        let times = match made.0 {
            Known::Made(made) => return Some(made == Made::Here),
            Known::AdoptedAt(_) => ran_at(path)?,
        };
        return Some(times.iter().all(|t| made.at(t) == Made::Here));
    }
    let root = root.canonicalize().ok()?;
    let file = read_adopted(&adoption_file().ok()?).ok()?;
    let Some(entry) = covering(&file, &root) else {
        // Not trusted at all, unless this very command makes its ledger.
        return Some(created_here(&root));
    };
    if entry.how == How::Created {
        return Some(true);
    }
    if entry.scope == Scope::Suite && !is_a_case_place(&entry.path, &root) {
        // A ledger there was on no list.
        return None;
    }
    let name = name_of(&entry.path, &root, path)?;
    let now = crate::hash::file_hash(path).ok()?;
    Some(match &entry.came_with {
        Some(came) => (came.get(&name)).is_none_or(|then| then != NO_DIGEST && *then != now),
        None => written_since(path, entry.adopted_ms),
    })
}

/// The file at `path` was just written here: it is no longer one that came
/// with `root`, though it may be the same byte for byte
/// ([`made_before_adoption`]). Nothing for one under a linked folder: what
/// that folder holds is not only this project's.
pub fn made_here(root: &Path, path: &Path) -> Result<(), Error> {
    let Ok(root) = root.canonicalize() else {
        return Ok(());
    };
    let file = read_adopted(&adoption_file()?)?;
    let Some(entry) = covering(&file, &root).filter(|e| e.how == How::Adopted) else {
        return Ok(());
    };
    let Some(name) = name_of(&entry.path, &root, path) else {
        return Ok(());
    };
    // A list that never looked for the reports has no word on this one: the
    // change below makes it look, and takes this one out.
    let told = !is_report(&name) || entry.lists_reports();
    if told && (entry.came_with.as_ref()).is_some_and(|came| !came.contains_key(&name)) {
        return Ok(());
    }
    update(|file| {
        for e in file.roots.iter_mut().filter(|e| e.path == entry.path) {
            if let Some(came) = &mut e.came_with {
                came.remove(&name);
            }
        }
        Ok(())
    })
}

/// Record that a command on this computer created `root`'s first ledger
/// (for a suite: its cases' first ledgers): a fresh token is written into
/// the project (a suite keeps its own) and the root listed. Nothing when it
/// is already listed, or holds no ledger after all.
pub fn record_created(root: &Path, scope: Scope) -> Result<(), Error> {
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    let holds = match scope {
        Scope::Project => has_ledger(&root),
        Scope::Suite => suite_has_ledger(&root),
    };
    if !holds {
        return Ok(());
    }
    update(|file| {
        if listed(file, &root, scope) {
            return Ok(());
        }
        let token = token_for(&root, scope)?;
        upsert(file, &root, token, scope, How::Created)?;
        Ok(())
    })
}

/// The person's `--adopt` for one project: a root already listed with its
/// token is left as it is (nothing deleted); a `migration/` that is the
/// project's own is refused ([`Error::ForeignMigration`]); one that holds no
/// results has nothing to adopt (the command records it as made here);
/// otherwise the harness's build folders made elsewhere are deleted (see
/// [`delete_build_folders`]) and the root recorded with a fresh token,
/// replacing any the folder holds.
pub fn adopt(root: &Path) -> Result<Adoption, Error> {
    adopt_inner(root, Scope::Project, true)
}

/// The person's `--adopt` for a benchmark suite: the suite root adopted as
/// one root covering every case ledger under it, with the token the suite
/// holds (else a new one).
pub fn adopt_suite(suite: &Path) -> Result<Adoption, Error> {
    adopt_inner(suite, Scope::Suite, true)
}

fn adopt_inner(root: &Path, scope: Scope, delete: bool) -> Result<Adoption, Error> {
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    let ledgers = match scope {
        Scope::Project => {
            if holds_results(&root) {
                vec![root.clone()]
            } else {
                Vec::new()
            }
        }
        Scope::Suite => case_ledgers(&root),
    };
    let (units, verified) = ledgers.iter().fold((0, 0), |(u, v), r| {
        let (cu, cv) = count_units(r);
        (u + cu, v + cv)
    });
    let mut adoption = Adoption {
        root: root.clone(),
        newly: false,
        had_ledger: !ledgers.is_empty(),
        deleted: Vec::new(),
        units,
        verified,
        stated_config: false,
        asks_again: Vec::new(),
        checker_switches: Vec::new(),
    };
    // The person's `--adopt` also states a `config.toml` that came with the
    // project (§3.2), even in a folder that holds no results yet.
    let states_config = scope == Scope::Project && map_config_hash(&root).is_some();
    if ledgers.is_empty() {
        if states_config {
            // Read before it is stated, for the words only.
            adoption.stated_config = shipped_config_hash(&root).is_some();
            update(|file| {
                if listed(file, &root, scope) {
                    state_config(file, &root);
                } else {
                    let token = token_for(&root, scope)?;
                    upsert(file, &root, token, scope, How::Adopted)?;
                }
                Ok(())
            })?;
        }
        return Ok(adoption);
    }
    update(|file| {
        if listed(file, &root, scope) {
            state_config(file, &root);
            return Ok(());
        }
        for ledger_root in &ledgers {
            if !is_harness_ledger(&ledger_root.join(MIGRATION_DIR)) {
                return Err(Error::ForeignMigration {
                    root: ledger_root.clone(),
                });
            }
        }
        // Before anything is deleted: a folder that cannot be read ends it.
        let came = came_with(&root, scope)?;
        if delete {
            for ledger_root in &ledgers {
                adoption
                    .deleted
                    .extend(delete_build_folders(&ledger_root.join(MIGRATION_DIR))?);
            }
        }
        let token = token_for(&root, scope)?;
        listed_as(file, &root, token, scope, Some(came));
        adoption.newly = true;
        adoption.asks_again = ledgers
            .iter()
            .flat_map(|r| yeses_in_plans(r, scope == Scope::Suite))
            .collect();
        adoption.checker_switches = ledgers
            .iter()
            .flat_map(|r| checker_switches(r, &root))
            .collect();
        Ok(())
    })?;
    Ok(adoption)
}

/// Delete the build folders a ledger made elsewhere may carry, and only
/// those: `migration/build/`, each unit crate's `target/`, each attempt's
/// `candidate/target/` and every `units/<id>/.promote-*/`, in the root's
/// ledger and in each mapped tool's under `migration/tools/`. A link in any
/// of those places is deleted itself, never its target; a linked folder is
/// never descended into. Returns what was deleted.
pub fn delete_build_folders(migration: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut deleted = delete_ledger_builds(migration)?;
    for tool in real_dirs(&migration.join(crate::config::TOOLS_DIR)) {
        deleted.extend(delete_ledger_builds(&tool)?);
    }
    Ok(deleted)
}

/// [`delete_build_folders`] for one ledger folder.
fn delete_ledger_builds(migration: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut deleted = Vec::new();
    remove(&migration.join("build"), &mut deleted)?;
    for unit in real_dirs(&migration.join("units")) {
        let Ok(entries) = std::fs::read_dir(&unit) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(".promote-") {
                remove(&path, &mut deleted)?;
            } else if name == "attempts" || name == crate::waiting::DROPPED_DIR {
                // The tries' build folders: [`delete_try_builds`], below.
            } else if is_real_dir(&path) {
                remove(&path.join("target"), &mut deleted)?;
            }
        }
        deleted.extend(delete_try_builds(&unit)?);
    }
    Ok(deleted)
}

/// Delete the build folder (`candidate/target/`) of every try of the piece
/// whose folder is `unit_dir` — the tries under `attempts/` and those set
/// aside — and nothing else: each try's sources, requests, answers and
/// records stay, and so does the piece's own crate. A try is built again
/// when it is checked again. A link in place of `target` (or of a try's
/// `candidate`, `attempts` or set-aside folder, or of `unit_dir` itself) is
/// never followed: a `target` link is deleted itself, the others are left
/// alone. Returns what was deleted.
pub fn delete_try_builds(unit_dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut deleted = Vec::new();
    if !is_real_dir(unit_dir) {
        return Ok(deleted);
    }
    for folder in ["attempts", crate::waiting::DROPPED_DIR] {
        for attempt in real_dirs(&unit_dir.join(folder)) {
            let candidate = attempt.join("candidate");
            if is_real_dir(&candidate) {
                remove(&candidate.join("target"), &mut deleted)?;
            }
        }
    }
    Ok(deleted)
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// The real folders directly inside `dir` (none when `dir` is a link).
fn real_dirs(dir: &Path) -> Vec<PathBuf> {
    if !is_real_dir(dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_real_dir(p))
        .collect();
    out.sort();
    out
}

/// Remove `path`: a link or a file itself, a folder with everything in it
/// (`remove_dir_all` never follows a link inside).
fn remove(path: &Path, deleted: &mut Vec<PathBuf>) -> Result<(), Error> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::io(path, e)),
    };
    if meta.file_type().is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| Error::io(path, e))?;
    } else {
        std::fs::remove_file(path).map_err(|e| Error::io(path, e))?;
    }
    deleted.push(path.to_path_buf());
    Ok(())
}

/// The test suite's adoption (docs/PROJECT-MAP-DESIGN.md §3.7): every test
/// that opens a ledger goes through here, so no test ever writes the
/// person's own adoption file.
pub mod testing {
    use super::*;
    use std::sync::OnceLock;

    static FILE: OnceLock<PathBuf> = OnceLock::new();

    /// Point `$RUHARNESS_ADOPTED` at a temporary file, once per test process
    /// (children the test starts inherit it); its path.
    pub fn adoption_file() -> &'static Path {
        FILE.get_or_init(|| {
            // One folder per test process, all under one parent: a process
            // cannot remove its own when it exits (no safe exit hook, and
            // the crates forbid unsafe code), so the next process removes
            // those older than a day.
            let parent = std::env::temp_dir().join(TEST_PARENT);
            let dir = parent.join(format!(
                "{}-{}",
                std::process::id(),
                crate::hash::random_hex(4)
            ));
            // A test utility: a temp folder that cannot be made is a broken
            // test machine, and the test must stop there.
            std::fs::create_dir_all(&dir).expect("make the test adoption folder");
            remove_old_siblings(&parent, &dir);
            let file = dir.join("adopted.toml");
            std::env::set_var(ADOPTED_ENV, &file);
            // RuHarness's committed fixtures, adopted as they stand for this
            // test process: zopfli and the benchmark suite. Their tokens are
            // not committed (a person adopts them once per computer); the
            // first test process to need one writes it, and every other
            // process, running at the same time, records that same token.
            let targets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets");
            let fixtures = [
                ("zopfli", MIGRATION_DIR, Scope::Project),
                ("tractor", crate::bench::CASES_DIR, Scope::Suite),
            ];
            for (fixture, inside, scope) in fixtures {
                let root = targets.join(fixture);
                if is_real_dir(&root.join(inside)) {
                    record(&root, scope);
                }
            }
            file
        })
    }

    /// The folder in the temporary folder that holds every test process's
    /// adoption folder, `<pid>-<hex>`.
    pub const TEST_PARENT: &str = "ruharness-adopted-test";

    /// Remove the other test processes' adoption folders under `parent`
    /// older than one day (their modification time): only real folders
    /// (never a link) named `<pid>-<hex>`, never `own`; errors ignored.
    fn remove_old_siblings(parent: &Path, own: &Path) {
        let day = std::time::Duration::from_secs(24 * 60 * 60);
        let Ok(entries) = std::fs::read_dir(parent) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let shaped = name
                .to_str()
                .and_then(|n| n.split_once('-'))
                .is_some_and(|(pid, hex)| {
                    !pid.is_empty()
                        && pid.bytes().all(|b| b.is_ascii_digit())
                        && !hex.is_empty()
                        && hex.bytes().all(|b| b.is_ascii_hexdigit())
                });
            let old = std::fs::symlink_metadata(&path).is_ok_and(|m| {
                m.file_type().is_dir()
                    && m.modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > day)
            });
            if shaped && old && path != own {
                crate::test_folders::remove(&path);
            }
        }
    }

    /// List `root` with the token it holds (or a new one, made only when no
    /// other process made one first), deleting nothing.
    fn record(root: &Path, scope: Scope) {
        let root = root.canonicalize().expect("the fixture root exists");
        update(|file| {
            if !listed(file, &root, scope) {
                let token = ensure_token(&token_path(&root, scope))?;
                upsert(file, &root, token, scope, How::Adopted)?;
                // The repository's own: no verdict of it is somebody else's.
                for e in file.roots.iter_mut().filter(|e| e.path == root) {
                    e.came_with = Some(BTreeMap::new());
                    e.reports_listed = true;
                }
            }
            Ok(())
        })
        .expect("adopt the test fixture");
    }

    /// Adopt the fixture at `root` for this test process, through the same
    /// file and token rules as the person's `--adopt` but deleting nothing
    /// (tests share the repository's fixtures): a root under a folder that
    /// holds a suite token (`targets/tractor`) adopts that suite; a root
    /// with no ledger yet gets an empty `migration/` holding its token, as
    /// the first command that makes a ledger would leave it.
    pub fn adopt(root: impl AsRef<Path>) {
        adoption_file();
        let root = root
            .as_ref()
            .canonicalize()
            .expect("the fixture root exists");
        if let Some(suite) = root
            .ancestors()
            .find(|a| a.join(TOKEN_FILE).is_file() && a.join(crate::bench::CASES_DIR).is_dir())
        {
            record(suite, Scope::Suite);
            return;
        }
        if !has_ledger(&root) {
            std::fs::create_dir_all(root.join(MIGRATION_DIR)).expect("make migration/");
        }
        // Always under the lock, also when it is listed already: a command
        // that holds the lock may be about to drop the entry, because the
        // folder was not there when it looked (DECISIONS 2026-12-23).
        record(&root, Scope::Project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ruharness-adopt-{tag}-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        crate::test_folders::register(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// The tests' own helper lists a folder that is listed already only
    /// once nobody else holds the list: a command that found the folder gone
    /// drops its entry and writes the list a little later, and a helper that
    /// looked without the lock in between left the folder unlisted.
    #[test]
    fn the_tests_helper_waits_for_whoever_is_changing_the_list() {
        let root = tmp("helper-lock");
        std::fs::create_dir_all(root.join(MIGRATION_DIR)).unwrap();
        testing::adopt(&root);
        let (done, ended) = std::sync::mpsc::channel();
        let helper = update(|file| {
            let again = root.clone();
            let helper = std::thread::spawn(move || {
                testing::adopt(&again);
                let _ = done.send(());
            });
            // The list is held: the helper cannot be through, however long
            // this waits.
            let wait = std::time::Duration::from_millis(500);
            assert!(ended.recv_timeout(wait).is_err(), "it did not wait");
            file.roots.retain(|e| e.path != root);
            Ok(helper)
        })
        .unwrap();
        helper.join().unwrap();
        let file = read_adopted(testing::adoption_file()).unwrap();
        assert!(listed(&file, &root, Scope::Project));
    }

    /// A ledger as another computer would ship it: a plan with two units,
    /// one verified, build folders, a crate's target and a candidate's.
    fn shipped(root: &Path) {
        let m = root.join("migration");
        std::fs::create_dir_all(m.join("build/x")).unwrap();
        std::fs::write(m.join("facts.jsonl"), "").unwrap();
        std::fs::write(
            m.join("plan.toml"),
            "schema_version = 1\n\n[[unit]]\nid = \"u1\"\nsymbols = [\"a\"]\nfiles = []\n\
             status = \"verified\"\n\n[[unit]]\nid = \"u2\"\nsymbols = [\"b\"]\nfiles = []\n\
             status = \"pending\"\n",
        )
        .unwrap();
        let unit = m.join("units/u1");
        std::fs::create_dir_all(unit.join("u1_rs/target/debug")).unwrap();
        std::fs::create_dir_all(unit.join("u1_rs/src")).unwrap();
        std::fs::write(unit.join("u1_rs/src/lib.rs"), "").unwrap();
        std::fs::create_dir_all(unit.join("attempts/a-1/candidate/target")).unwrap();
        std::fs::create_dir_all(unit.join("attempts/a-1/candidate/src")).unwrap();
        std::fs::create_dir_all(unit.join(".promote-a-1")).unwrap();
        std::fs::write(unit.join("contract.md"), "keep").unwrap();
    }

    #[test]
    fn a_ledger_at_an_unlisted_root_is_refused_with_the_sentence() {
        testing::adoption_file();
        let root = tmp("unlisted");
        shipped(&root);
        let err = check(&root).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "{}: this folder already holds migration results made elsewhere (2 units, 1 \
                 verified): to trust them here, add `--adopt` once",
                root.display()
            )
        );
        // Each reader is told its own way, and an agent never adopts.
        let Error::NotAdopted {
            units, verified, ..
        } = err
        else {
            panic!("not the refusal");
        };
        assert!(refusal(&root, units, verified, Way::Cockpit).ends_with(
            "to trust them here, start the cockpit in a terminal and answer its question"
        ));
        let agent = refusal(&root, units, verified, Way::Agent);
        assert!(
            agent.ends_with(&format!(
                "ask the person to adopt it (`harness state status --adopt --target {}`, or the \
                 cockpit's question); an agent never adopts",
                root.display()
            )),
            "{agent}"
        );
        // The server's tool is spelled, so the command runs as printed in a
        // project with several tools.
        assert!(
            agent_refusal(&root, units, verified, Some("t-lzg")).ends_with(&format!(
                "(`harness state status --adopt --target {} --tool t-lzg`, or the cockpit's \
             question); an agent never adopts",
                root.display()
            ))
        );
        // A folder with no ledger has nothing to trust.
        assert!(check(&tmp("empty")).is_ok());
    }

    #[test]
    fn adopting_records_the_root_and_deletes_only_the_build_folders() {
        testing::adoption_file();
        let root = tmp("adopt");
        shipped(&root);
        // A link where a crate's target would be: the link goes, its target stays.
        let outside = tmp("outside");
        std::fs::write(outside.join("precious"), "x").unwrap();
        let unit = root.join("migration/units/u1");
        std::fs::create_dir_all(unit.join("v_rs")).unwrap();
        std::os::unix::fs::symlink(&outside, unit.join("v_rs/target")).unwrap();
        let done = adopt(&root).unwrap();
        assert!(done.newly);
        assert_eq!((done.units, done.verified), (2, 1));
        let m = root.join("migration");
        assert!(!m.join("build").exists());
        assert!(!unit.join("u1_rs/target").exists());
        assert!(unit.join("u1_rs/src/lib.rs").exists());
        assert!(!unit.join("attempts/a-1/candidate/target").exists());
        assert!(unit.join("attempts/a-1/candidate/src").exists());
        assert!(!unit.join(".promote-a-1").exists());
        assert!(std::fs::symlink_metadata(unit.join("v_rs/target")).is_err());
        assert!(outside.join("precious").exists());
        assert!(unit.join("contract.md").exists());
        assert!(m.join("facts.jsonl").exists());
        assert_eq!(done.deleted.len(), 5, "{:?}", done.deleted);
        // The token is in the project and in the file; the check passes.
        let token = read_token(&m.join(TOKEN_FILE)).unwrap();
        let file = read_adopted(testing::adoption_file()).unwrap();
        assert!(file
            .roots
            .iter()
            .any(|e| e.path == root && e.token == token && e.how == How::Adopted));
        check(&root).unwrap();
        // A second adoption deletes nothing.
        std::fs::create_dir_all(m.join("build/y")).unwrap();
        let again = adopt(&root).unwrap();
        assert!(!again.newly);
        assert!(again.deleted.is_empty());
        assert!(m.join("build/y").exists());
    }

    /// The build folders of one piece's tries go, those of tries set aside
    /// too; the tries' sources and records, the piece's own crate and its
    /// build, another piece's tries and whatever a link points at stay.
    #[test]
    fn a_pieces_try_builds_are_deleted_and_nothing_else() {
        let root = tmp("try-builds");
        let units = root.join("migration/units");
        let unit = units.join("u1");
        let other = units.join("u2");
        let outside = tmp("try-builds-outside");
        std::fs::write(outside.join("precious"), "x").unwrap();
        let candidate = |unit: &Path, folder: &str, id: &str| {
            let c = unit.join(folder).join(id).join("candidate");
            std::fs::create_dir_all(c.join("src")).unwrap();
            std::fs::write(c.join("src/logic.rs"), "keep").unwrap();
            std::fs::write(c.join("Cargo.toml"), "keep").unwrap();
            std::fs::write(unit.join(folder).join(id).join("attempt.json"), "{}").unwrap();
            c
        };
        // Two built tries, one never built, one set aside and built.
        let a1 = candidate(&unit, "attempts", "a-1");
        std::fs::create_dir_all(a1.join("target/release/deps")).unwrap();
        std::fs::write(a1.join("target/release/libu1.a"), "lib").unwrap();
        let a2 = candidate(&unit, "attempts", "a-2");
        std::fs::create_dir_all(a2.join("target")).unwrap();
        let a3 = candidate(&unit, "attempts", "a-3");
        let dropped = candidate(&unit, crate::waiting::DROPPED_DIR, "a-4");
        std::fs::create_dir_all(dropped.join("target/release")).unwrap();
        // A link in place of a try's `target`: the link goes, not what it
        // points at.
        let a5 = candidate(&unit, "attempts", "a-5");
        std::os::unix::fs::symlink(&outside, a5.join("target")).unwrap();
        // A try folder that is a link, to a built try elsewhere: never
        // descended into.
        let elsewhere = tmp("try-builds-elsewhere");
        let linked = candidate(&elsewhere, "attempts", "a-6");
        std::fs::create_dir_all(linked.join("target")).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("attempts/a-6"), unit.join("attempts/a-6"))
            .unwrap();
        // The piece's own crate, its record of a promotion under way, and
        // another piece's try.
        std::fs::create_dir_all(unit.join("u1_rs/target/release")).unwrap();
        std::fs::create_dir_all(unit.join("u1_rs/src")).unwrap();
        std::fs::create_dir_all(unit.join(".promote-a-1/u1_rs/target")).unwrap();
        let theirs = candidate(&other, "attempts", "a-7");
        std::fs::create_dir_all(theirs.join("target")).unwrap();

        let mut deleted = delete_try_builds(&unit).unwrap();
        deleted.sort();
        let mut expected = vec![
            a1.join("target"),
            a2.join("target"),
            a5.join("target"),
            dropped.join("target"),
        ];
        expected.sort();
        assert_eq!(deleted, expected);
        for c in [&a1, &a2, &a3, &a5, &dropped] {
            assert!(
                std::fs::symlink_metadata(c.join("target")).is_err(),
                "{c:?}"
            );
            assert!(c.join("src/logic.rs").is_file(), "{c:?}");
            assert!(c.join("Cargo.toml").is_file(), "{c:?}");
            assert!(c.parent().unwrap().join("attempt.json").is_file(), "{c:?}");
        }
        assert!(outside.join("precious").is_file());
        assert!(linked.join("target").is_dir());
        assert!(unit.join("u1_rs/target/release").is_dir());
        assert!(unit.join(".promote-a-1/u1_rs/target").is_dir());
        assert!(theirs.join("target").is_dir());

        // Once more: nothing left to delete.
        assert!(delete_try_builds(&unit).unwrap().is_empty());
        // A piece with no tries, or no folder at all: nothing, no error.
        std::fs::create_dir_all(units.join("u3")).unwrap();
        assert!(delete_try_builds(&units.join("u3")).unwrap().is_empty());
        assert!(delete_try_builds(&units.join("u-missing"))
            .unwrap()
            .is_empty());
        // A linked `attempts` folder or piece folder is not followed.
        let u4 = units.join("u4");
        std::fs::create_dir_all(&u4).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("attempts"), u4.join("attempts")).unwrap();
        assert!(delete_try_builds(&u4).unwrap().is_empty());
        std::os::unix::fs::symlink(&elsewhere, units.join("u5")).unwrap();
        assert!(delete_try_builds(&units.join("u5")).unwrap().is_empty());
        assert!(linked.join("target").is_dir());

        for dir in [&root, &outside, &elsewhere] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_different_tree_at_the_same_path_is_refused_again() {
        testing::adoption_file();
        let root = tmp("swap");
        shipped(&root);
        adopt(&root).unwrap();
        check(&root).unwrap();
        // Another tree unpacked in its place, with its own token.
        std::fs::remove_dir_all(root.join("migration")).unwrap();
        shipped(&root);
        std::fs::write(
            root.join("migration").join(TOKEN_FILE),
            format!("{}\n", "0".repeat(32)),
        )
        .unwrap();
        assert!(matches!(check(&root), Err(Error::NotAdopted { .. })));
        // And with no token at all.
        std::fs::remove_file(root.join("migration").join(TOKEN_FILE)).unwrap();
        assert!(matches!(check(&root), Err(Error::NotAdopted { .. })));
        // Adopting a root that shipped a token writes a fresh one over it:
        // a later tree shipped with the same token is not trusted.
        let shipped_token = "1".repeat(32);
        std::fs::write(
            root.join("migration").join(TOKEN_FILE),
            format!("{shipped_token}\n"),
        )
        .unwrap();
        adopt(&root).unwrap();
        let fresh = read_token(&root.join("migration").join(TOKEN_FILE)).unwrap();
        assert_ne!(fresh, shipped_token);
        check(&root).unwrap();
        std::fs::remove_dir_all(root.join("migration")).unwrap();
        shipped(&root);
        std::fs::write(
            root.join("migration").join(TOKEN_FILE),
            format!("{shipped_token}\n"),
        )
        .unwrap();
        assert!(matches!(check(&root), Err(Error::NotAdopted { .. })));
    }

    /// The first command that makes a ledger also writes a fresh token over
    /// one a download shipped beside hand-written files.
    #[test]
    fn a_ledger_made_here_never_keeps_a_shipped_token() {
        testing::adoption_file();
        let root = tmp("made-here");
        let m = root.join("migration");
        std::fs::create_dir_all(m.join("tools/t-a")).unwrap();
        std::fs::write(m.join("tools/t-a/harness.toml"), "schema_version = 2\n").unwrap();
        let shipped_token = "2".repeat(32);
        std::fs::write(m.join(TOKEN_FILE), format!("{shipped_token}\n")).unwrap();
        record_created(&root, Scope::Project).unwrap();
        assert_ne!(read_token(&m.join(TOKEN_FILE)).unwrap(), shipped_token);
    }

    /// The map's `config.toml` that came with the project: its hash is
    /// recorded when the root is first recorded, stays "shipped" while the
    /// file keeps it, and the person's `--adopt` states it.
    #[test]
    fn a_config_toml_that_came_with_the_project_is_remembered_until_adopted() {
        testing::adoption_file();
        let root = tmp("shipped-config");
        let config = root.join("migration/map/config.toml");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "[[configuration]]\nname = \"x\"\n").unwrap();
        let first = crate::hash::bytes_hash(&std::fs::read(&config).unwrap());
        // Not recorded yet: seen for the first time, it came with the project.
        assert_eq!(shipped_config_hash(&root), Some(first.clone()));
        // The first command that makes the ledger records that hash.
        record_created(&root, Scope::Project).unwrap();
        assert_eq!(shipped_config_hash(&root), Some(first.clone()));
        // The person's edit gives another hash: the map compares and finds
        // it is theirs (the recorded hash stays as it was).
        std::fs::write(&config, "[[configuration]]\nname = \"y\"\n").unwrap();
        assert_eq!(shipped_config_hash(&root), Some(first));
        // `--adopt` states it, even in a folder that holds no results, and
        // says so.
        let done = adopt(&root).unwrap();
        assert_eq!(shipped_config_hash(&root), None);
        assert_eq!(
            done.describe(None),
            [format!(
                "adopt: {} holds a migration/map/config.toml that came with the project; \
                 adopting states it as yours",
                root.canonicalize().unwrap().display()
            )]
        );
        // Adopted again, it is the person's already: nothing to adopt.
        assert!(adopt(&root).unwrap().describe(None)[0].ends_with("nothing to adopt"));

        // A root first recorded with no config.toml has none shipped.
        let plain = tmp("no-shipped-config");
        std::fs::create_dir_all(plain.join("migration")).unwrap();
        record_created(&plain, Scope::Project).unwrap();
        std::fs::create_dir_all(plain.join("migration/map")).unwrap();
        std::fs::write(plain.join("migration/map/config.toml"), "mine\n").unwrap();
        assert_eq!(shipped_config_hash(&plain), None);
    }

    /// A `migration/` holding only hand-written tool files and the map's
    /// configuration holds no results: no adoption question, nothing to
    /// adopt, and no "claims" line. Anything more is asked about.
    #[test]
    fn hand_written_tools_hold_no_results() {
        testing::adoption_file();
        let root = tmp("hand-written");
        let m = root.join("migration");
        std::fs::create_dir_all(m.join("tools/t-a")).unwrap();
        std::fs::create_dir_all(m.join("map")).unwrap();
        std::fs::write(m.join("tools/t-a/harness.toml"), "schema_version = 2\n").unwrap();
        std::fs::write(m.join("map/config.toml"), "").unwrap();
        std::fs::write(m.join(".DS_Store"), "x").unwrap();
        assert!(holds_no_results(&m) && !holds_results(&root));
        check(&root).unwrap();
        // Adopting such a folder (a copy: adopting states its config.toml,
        // which records the root) has nothing to adopt.
        let copy = tmp("hand-written-adopted");
        std::fs::create_dir_all(copy.join("migration/map")).unwrap();
        std::fs::write(copy.join("migration/map/config.toml"), "").unwrap();
        let done = adopt(&copy).unwrap();
        assert!(!done.newly && !done.had_ledger);
        assert!(!done
            .describe(None)
            .iter()
            .any(|l| l.contains("verified unit")));
        // An empty migration/ holds none either.
        let empty = tmp("empty-ledger");
        std::fs::create_dir_all(empty.join("migration")).unwrap();
        check(&empty).unwrap();
        // The cockpit's run log alone in build/ is a diary, no result
        // (docs/RUN-LOG-DESIGN.md §1); a build/ holding anything else is.
        std::fs::create_dir_all(m.join("build")).unwrap();
        std::fs::write(
            m.join("build").join(crate::ledger::COCKPIT_LOG_FILE),
            "{}\n",
        )
        .unwrap();
        assert!(holds_no_results(&m) && !holds_results(&root));
        check(&root).unwrap();
        // So is the cockpit's record of its last plan run beside it.
        std::fs::write(m.join("build").join(crate::ledger::PLAN_RUN_FILE), "{}\n").unwrap();
        assert!(holds_no_results(&m) && !holds_results(&root));
        std::fs::write(m.join("build/u-a.o"), "").unwrap();
        assert!(holds_results(&root));
        assert!(matches!(check(&root), Err(Error::NotAdopted { .. })));
        std::fs::remove_dir_all(m.join("build")).unwrap();
        // A tool's plan, the map file, or facts are results.
        for (path, body) in [
            ("tools/t-a/plan.toml", "schema_version = 1\n"),
            ("map/project-map.json", "{}"),
            ("facts.jsonl", ""),
        ] {
            std::fs::write(m.join(path), body).unwrap();
            assert!(holds_results(&root), "{path}");
            assert!(
                matches!(check(&root), Err(Error::NotAdopted { .. })),
                "{path}"
            );
            std::fs::remove_file(m.join(path)).unwrap();
        }
        check(&root).unwrap();
        // A link in place of a tool's file is no hand-written file.
        std::fs::remove_file(m.join("tools/t-a/harness.toml")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), m.join("tools/t-a/harness.toml"))
            .unwrap();
        assert!(holds_results(&root));
    }

    /// A `migration/` that is not the harness's is refused as the project's
    /// own before any adoption question.
    #[test]
    fn the_projects_own_migration_folder_is_named_before_adoption() {
        testing::adoption_file();
        let root = tmp("own-first");
        std::fs::create_dir_all(root.join("migration")).unwrap();
        std::fs::write(root.join("migration/001_init.sql"), "create table").unwrap();
        assert!(matches!(check(&root), Err(Error::ForeignMigration { .. })));
    }

    /// The adoption line speaks of deletions only when something was
    /// deleted, and of verified units only when some came with it; the
    /// commands it names carry the tool.
    #[test]
    fn the_adoption_line_says_only_what_is_true() {
        let quiet = Adoption {
            root: PathBuf::from("/p"),
            newly: true,
            had_ledger: true,
            deleted: Vec::new(),
            units: 4,
            verified: 0,
            stated_config: false,
            asks_again: Vec::new(),
            checker_switches: Vec::new(),
        };
        assert_eq!(
            quiet.describe(None),
            ["adopt: /p is now trusted on this computer (4 units, 0 verified)"]
        );
        let deleted = Adoption {
            deleted: vec![PathBuf::from("/p/migration/build")],
            ..quiet.clone()
        };
        assert_eq!(
            deleted.describe(None)[1],
            "adopt: deleted 1 build folder made elsewhere; the harness builds what it needs \
             again here"
        );
        assert_eq!(deleted.describe(None).len(), 2);
        let verified = Adoption {
            verified: 2,
            ..quiet.clone()
        };
        assert_eq!(
            verified.describe(Some("t-lzg")),
            [
                "adopt: /p is now trusted on this computer (4 units, 2 verified)".to_string(),
                "adopt: 2 verified units came with it, marked \"made elsewhere\" until you run \
                 `harness verify --made-elsewhere --tool t-lzg` here (`harness state status \
                 --tool t-lzg` \
                 lists them)"
                    .to_string(),
            ]
        );
    }

    /// Switches for the memory checker's builds that came with the project
    /// are named when it is adopted, the mapped tool's too, and said once.
    #[test]
    fn adopting_names_the_memory_checkers_switches_that_came_with_it() {
        testing::adoption_file();
        let root = tmp("checker-switches");
        shipped(&root);
        let settings = "schema_version = 1\n[target]\nname = \"a\"\nsource_dir = \"src\"\n\
                        [oracle]\nmemory_checker_defines = [\"NO_MARKS\", \"LEVEL=2\"]\n";
        std::fs::write(root.join("harness.toml"), settings).unwrap();
        let tool = root.join("migration/tools/t-a");
        std::fs::create_dir_all(&tool).unwrap();
        std::fs::write(tool.join("harness.toml"), settings.replace("LEVEL=2", "B")).unwrap();
        let said = adopt(&root).unwrap().describe(None);
        let line = |file: &str, words: &str| {
            format!(
                "adopt: {file} came with the project and gives the judge's builds with the \
                 memory checker {words} (memory_checker_defines): the checker may see less of \
                 the C because of it; take that line out if you do not want it"
            )
        };
        for line in [
            line("harness.toml", "LEVEL=2, NO_MARKS"),
            line("migration/tools/t-a/harness.toml", "B, NO_MARKS"),
        ] {
            assert!(said.contains(&line), "{said:?}");
        }
        assert_eq!(adopt(&root).unwrap().describe(None).len(), 1, "said once");
    }

    /// An adoption lists what came with the project; a verdict in the list is
    /// made elsewhere until one is stored here, though it says the same byte
    /// for byte and whatever the files' times say. A root made here lists
    /// nothing; one an earlier harness adopted goes by the times until the
    /// adoption file is next written.
    #[test]
    fn a_verdict_older_than_the_adoption_is_made_elsewhere() {
        testing::adoption_file();
        let root = tmp("made-elsewhere");
        shipped(&root);
        let verdict = root.join("migration/units/u1/oracle-latest.json");
        std::fs::create_dir_all(verdict.parent().unwrap()).unwrap();
        std::fs::write(&verdict, "{}").unwrap();
        let other = root.join("migration/units/u2/oracle-latest.json");
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, "{}").unwrap();
        assert!(made_before_adoption(&root, &verdict), "not even adopted");
        adopt(&root).unwrap();
        let at = |path: &Path, secs: u64| {
            let file = std::fs::File::options().append(true).open(path).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        let late = now_ms() / 1000 + 3600;
        for secs in [1_000, late] {
            at(&verdict, secs);
            assert!(made_before_adoption(&root, &verdict), "{secs}");
        }
        std::fs::write(&verdict, "{}").unwrap();
        made_here(&root, &verdict).unwrap();
        for secs in [1_000, late] {
            at(&verdict, secs);
            assert!(!made_before_adoption(&root, &verdict), "{secs}");
        }
        std::fs::write(&other, "{} ").unwrap();
        assert!(!made_before_adoption(&root, &other), "another one by now");
        std::fs::write(&other, "{}").unwrap();

        // As an earlier harness left it, with no list: the next change of
        // the file lists what the times say, once. A time still to come says
        // nothing, and neither does an adoption without its own.
        std::fs::write(&verdict, "{}").unwrap();
        at(&other, 1_000);
        update(|file| {
            for e in file.roots.iter_mut().filter(|e| e.path == root) {
                e.came_with = None;
            }
            Ok(())
        })
        .unwrap();
        assert!(made_before_adoption(&root, &other));
        assert!(!made_before_adoption(&root, &verdict));
        at(&other, late);
        assert!(made_before_adoption(&root, &other), "a time still to come");
        update(|_| Ok(())).unwrap();
        std::fs::write(&other, "{}").unwrap();
        assert!(made_before_adoption(&root, &other));
        at(&verdict, 1_000);
        assert!(!made_before_adoption(&root, &verdict));

        // A ledger made here: nothing made elsewhere.
        let here = tmp("made-here");
        std::fs::create_dir_all(here.join("migration/units/u1")).unwrap();
        let old = here.join("migration/units/u1/oracle-latest.json");
        std::fs::write(&old, "{}").unwrap();
        std::fs::write(here.join("migration/facts.jsonl"), "").unwrap();
        record_created(&here, Scope::Project).unwrap();
        assert!(!made_before_adoption(&here, &old));
    }

    /// A project adopted here that brought its reports along: the check on
    /// real inputs and its own tests, of the project and of a mapped tool.
    #[test]
    fn a_report_that_came_with_the_project_was_not_made_here() {
        testing::adoption_file();
        let root = tmp("reports-came");
        shipped(&root);
        let reports = [
            "migration/inputs-check.json",
            "migration/own-tests/report.json",
            "migration/tools/t-a/inputs-check.json",
            "migration/tools/t-a/own-tests/report.json",
        ]
        .map(|r| root.join(r));
        for report in &reports {
            std::fs::create_dir_all(report.parent().unwrap()).unwrap();
            std::fs::write(report, "{}").unwrap();
        }
        adopt(&root).unwrap();
        for report in &reports {
            assert!(made_before_adoption(&root, report), "{}", report.display());
            assert_eq!(report_made(&root, report).at(&long_ago()), Made::CameWith);
        }
        // Written here, though it be the same byte for byte: that one alone.
        made_here(&root, &reports[1]).unwrap();
        assert_ne!(report_made(&root, &reports[1]).at(&now()), Made::CameWith);
        assert_eq!(report_made(&root, &reports[1]).at(&now()), Made::Here);
        assert_eq!(report_made(&root, &reports[0]).at(&now()), Made::CameWith);
        assert_eq!(report_made(&root, &reports[3]).at(&now()), Made::CameWith);
        // Another brought in since, of a run from before the adoption, is on
        // no list, and its time tells; of a newer run it cannot be told.
        assert_eq!(
            report_made(&root, &reports[1]).at(&long_ago()),
            Made::NotKnown
        );
        // One made here is made here, whatever its time says.
        let here = tmp("reports-here");
        std::fs::create_dir_all(here.join("migration")).unwrap();
        std::fs::write(here.join("migration/facts.jsonl"), "").unwrap();
        let report = here.join("migration/inputs-check.json");
        std::fs::write(&report, "{}").unwrap();
        assert_eq!(report_made(&here, &report).at(&now()), Made::NotKnown);
        record_created(&here, Scope::Project).unwrap();
        assert_eq!(report_made(&here, &report).at(&long_ago()), Made::Here);
        assert!(!made_before_adoption(&here, &report));
    }

    fn now() -> String {
        crate::ledger::now_utc()
    }

    fn long_ago() -> String {
        "2020-01-01T00:00:00Z".to_string()
    }

    fn still_to_come() -> String {
        crate::ledger::rfc3339_utc(now_ms() / 1000 + 86_400)
    }

    /// The report of own tests, a suite for each time.
    fn suites_ran(path: &Path, times: &[String]) {
        let suites: Vec<_> = times
            .iter()
            .enumerate()
            .map(|(i, at)| {
                serde_json::json!({
                    "suite": {"name": format!("s{i}"), "first": [], "run": "sh t.sh {program}",
                              "program": null, "env": {}, "minutes": 30},
                    "ran_at": at, "outcome": "passes", "program": "p", "pieces": 1,
                    "accepted": [], "runs": []
                })
            })
            .collect();
        let report = serde_json::json!({
            "schema": "ruharness-own-tests", "schema_version": 1, "tool": null, "suites": suites
        });
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, report.to_string()).unwrap();
    }

    /// The entry of `root` as a harness from before the reports were listed
    /// leaves it.
    fn as_listed_before(root: &Path, adopted_ms: Option<u64>) {
        update(|file| {
            for e in file.roots.iter_mut().filter(|e| e.path == root) {
                let came = e.came_with.as_mut().unwrap();
                came.retain(|name, _| !is_report(name));
                e.reports_listed = false;
                e.adopted_ms = adopted_ms;
            }
            Ok(())
        })
        .unwrap();
    }

    fn entry_of(root: &Path) -> Entry {
        let file = read_adopted(&adoption_file().unwrap()).unwrap();
        file.roots.into_iter().find(|e| e.path == root).unwrap()
    }

    /// A list an earlier harness made has no word on the reports. Each result
    /// is then held to its own time, one by one, and none is said to have come
    /// with the project.
    #[test]
    fn a_report_an_earlier_harness_never_listed_goes_by_its_own_time() {
        testing::adoption_file();
        let root = tmp("reports-unlisted");
        shipped(&root);
        let report = root.join("migration/own-tests/report.json");
        suites_ran(&report, &[long_ago()]);
        let verdict = root.join("migration/units/u1/oracle-latest.json");
        std::fs::create_dir_all(verdict.parent().unwrap()).unwrap();
        std::fs::write(&verdict, "{}").unwrap();
        adopt(&root).unwrap();
        let adopted = entry_of(&root).adopted_ms;
        as_listed_before(&root, adopted);

        let made = report_made(&root, &report);
        assert_eq!(
            [now(), long_ago(), still_to_come(), "yesterday".into()].map(|t| made.at(&t)),
            [Made::Here, Made::NotKnown, Made::NotKnown, Made::NotKnown]
        );
        // The whole report: every suite of it.
        assert!(made_before_adoption(&root, &report));
        suites_ran(&report, &[now(), now()]);
        assert!(!made_before_adoption(&root, &report));
        std::fs::write(&report, "{ damaged").unwrap();
        assert!(made_before_adoption(&root, &report));

        // What a change of the file then writes down, on a copy of the entry:
        // the other tests of this process change the file itself.
        let completed = |times: &[String]| {
            suites_ran(&report, times);
            let mut entry = entry_of(&root);
            entry.reports_listed = false;
            entry
                .came_with
                .as_mut()
                .unwrap()
                .retain(|n, _| !is_report(n));
            let mut file = AdoptedFile {
                roots: vec![entry],
                ..AdoptedFile::default()
            };
            complete_lists(&mut file);
            assert!(file.roots[0].reports_listed);
            file.roots[0].came_with.take().unwrap()
        };
        let verdict_name = "migration/units/u1/oracle-latest.json".to_string();
        let came = completed(&[now(), now()]);
        assert_eq!(came.keys().collect::<Vec<_>>(), [&verdict_name]);
        let came = completed(&[now(), long_ago()]);
        assert_eq!(came.len(), 2);
        assert_eq!(came["migration/own-tests/report.json"], NO_DIGEST);
        assert_ne!(came[&verdict_name], NO_DIGEST);
        // Written whole here: off the list, whoever made the list.
        made_here(&root, &report).unwrap();
        let entry = entry_of(&root);
        assert!(entry.reports_listed);
        assert_eq!(
            entry.came_with.unwrap().keys().collect::<Vec<_>>(),
            [&verdict_name]
        );
    }

    /// An adoption that did not keep its time leaves a report's time nothing
    /// to be held to: only a report written here since is made here.
    #[test]
    fn where_the_adoptions_time_was_not_kept_only_a_report_written_here_is_ours() {
        testing::adoption_file();
        let root = tmp("reports-no-time");
        shipped(&root);
        let own = root.join("migration/own-tests/report.json");
        let inputs = root.join("migration/inputs-check.json");
        suites_ran(&own, &[long_ago()]);
        std::fs::write(&inputs, "{}").unwrap();
        adopt(&root).unwrap();
        as_listed_before(&root, None);
        suites_ran(&own, &[now()]);
        assert_eq!(report_made(&root, &own).at(&now()), Made::NotKnown);
        made_here(&root, &own).unwrap();
        assert_eq!(report_made(&root, &own).at(&now()), Made::Here);
        assert!(!made_before_adoption(&root, &own));
        assert_eq!(report_made(&root, &inputs).at(&now()), Made::NotKnown);
        assert_ne!(report_made(&root, &inputs).at(&now()), Made::CameWith);
    }

    /// The file's reader passes over a key it does not know, so a harness
    /// from before `reports_listed` reads a file that holds it; one that
    /// writes the file leaves it out, and the reports then go by their times.
    #[test]
    fn a_key_the_reader_does_not_know_is_passed_over() {
        testing::adoption_file();
        let root = tmp("unknown-key");
        let path = root.join("adopted.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n[[root]]\npath = \"/p\"\ntoken = \"t\"\nscope = \"project\"\n\
             how = \"adopted\"\nadopted_ms = 5\nof_a_later_harness = true\n[root.came_with]\n",
        )
        .unwrap();
        let file = read_adopted(&path).unwrap();
        assert_eq!(file.roots[0].adopted_ms, Some(5));
        assert!(!file.roots[0].reports_listed);
        assert!(!toml::to_string(&file).unwrap().contains("later_harness"));
    }

    /// In a question of trust every doubt answers "made elsewhere": a linked
    /// verdict, a verdict in a linked piece folder, and one that cannot be
    /// read. A verdict stored here in the place of a link is made here; one
    /// under a linked folder never is, whoever wrote it.
    #[test]
    fn a_verdict_behind_a_link_or_unreadable_is_made_elsewhere() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        testing::adoption_file();
        let root = tmp("made-elsewhere-links");
        shipped(&root);
        let units = root.join("migration/units");
        let kept = root.join("kept/u2");
        for dir in [units.join("u1"), units.join("u3"), kept.clone()] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let of = |unit: &str| units.join(unit).join("oracle-latest.json");
        std::fs::write(root.join("kept/u1.json"), "{}").unwrap();
        symlink("../../../kept/u1.json", of("u1")).unwrap();
        std::fs::write(kept.join("oracle-latest.json"), "{}").unwrap();
        symlink("../../kept/u2", units.join("u2")).unwrap();
        std::fs::write(of("u3"), "{}").unwrap();
        let mode = |path: &Path, mode: u32| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(&of("u3"), 0o000);
        adopt(&root).unwrap();
        let read_as_ours = || {
            let units = ["u1", "u2", "u3"].into_iter();
            let ours = units.filter(|u| !made_before_adoption(&root, &of(u)));
            ours.collect::<Vec<_>>()
        };
        assert_eq!(read_as_ours(), [""; 0]);
        assert!(
            !made_before_adoption(&root, &of("u4")),
            "nothing there claims nothing"
        );
        // Readable since, and the link another one: still not ours.
        mode(&of("u3"), 0o644);
        std::fs::remove_file(units.join("u2")).unwrap();
        symlink("../../kept", units.join("u2")).unwrap();
        std::fs::write(root.join("kept/oracle-latest.json"), "{} ").unwrap();
        assert_eq!(read_as_ours(), [""; 0], "later");
        // Stored here: the link is replaced by the file.
        write_atomic(&of("u1"), b"{}").unwrap();
        write_atomic(&of("u2"), b"{}").unwrap();
        for unit in ["u1", "u2", "u3"] {
            made_here(&root, &of(unit)).unwrap();
        }
        assert_eq!(read_as_ours(), ["u1", "u3"], "u2 is a linked folder's");
        let linked = ["u1", "u2", "u3"].map(|u| linked_folder(&root, &of(u)));
        assert_eq!(linked, [None, Some(units.join("u2")), None]);
        // The linked folder made a real one: its verdict came with it.
        std::fs::remove_file(units.join("u2")).unwrap();
        std::fs::create_dir(units.join("u2")).unwrap();
        std::fs::write(of("u2"), "{\"other\": 1}").unwrap();
        assert!(made_before_adoption(&root, &of("u2")), "no longer linked");
    }

    /// Adopting deletes each mapped tool's build folders too: its `build/`,
    /// its crates' `target/`, an attempt's `candidate/target/`, a
    /// `.promote-*/`.
    #[test]
    fn adopting_deletes_a_tools_build_folders() {
        testing::adoption_file();
        let root = tmp("tool-builds");
        shipped(&root);
        let tool = root.join("migration/tools/t-a");
        std::fs::create_dir_all(tool.join("build/obj")).unwrap();
        std::fs::write(tool.join("harness.toml"), "schema_version = 2\n").unwrap();
        let unit = tool.join("units/u9");
        std::fs::create_dir_all(unit.join("u9_rs/target/debug")).unwrap();
        std::fs::create_dir_all(unit.join("u9_rs/src")).unwrap();
        std::fs::create_dir_all(unit.join("attempts/a-2/candidate/target")).unwrap();
        std::fs::create_dir_all(unit.join(".promote-a-2")).unwrap();
        let done = adopt(&root).unwrap();
        assert!(done.newly);
        assert!(!tool.join("build").exists());
        assert!(!unit.join("u9_rs/target").exists());
        assert!(unit.join("u9_rs/src").exists());
        assert!(!unit.join("attempts/a-2/candidate/target").exists());
        assert!(!unit.join(".promote-a-2").exists());
        assert!(tool.join("harness.toml").exists());
        assert!(
            done.deleted.contains(&tool.join("build")),
            "{:?}",
            done.deleted
        );
    }

    /// A folder that cannot be read ends the adoption before anything of it is
    /// deleted, and it is not adopted.
    #[test]
    fn what_cannot_be_listed_stops_an_adoption_before_it_deletes() {
        use std::os::unix::fs::PermissionsExt;
        testing::adoption_file();
        let root = tmp("unreadable-first");
        shipped(&root);
        let tool = root.join("migration/tools/t-a");
        std::fs::create_dir_all(tool.join("units")).unwrap();
        std::fs::write(tool.join("harness.toml"), "schema_version = 2\n").unwrap();
        let mode = |mode: u32| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(tool.join("units"), mode).unwrap();
        };
        mode(0o000);
        let refused = adopt(&root);
        mode(0o755);
        assert!(refused.unwrap_err().to_string().contains("units"));
        assert!(root.join("migration/build").exists(), "nothing deleted");
        assert!(check(&root).is_err(), "not adopted");
        assert!(!adopt(&root).unwrap().deleted.is_empty());
    }

    /// Test processes racing on one fixture agree on one token.
    #[test]
    fn racing_helpers_agree_on_one_token() {
        let root = tmp("race-token");
        let path = root.join("migration").join(TOKEN_FILE);
        let tokens: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..16)
                .map(|_| s.spawn(|| ensure_token(&path).unwrap()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(tokens.iter().all(|t| *t == tokens[0]), "{tokens:?}");
        assert_eq!(read_token(&path).as_ref(), Some(&tokens[0]));
        // Nothing is left beside it.
        let names: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["migration"]);
    }

    #[test]
    fn the_projects_own_migration_folder_is_refused_for_adoption() {
        testing::adoption_file();
        let root = tmp("own");
        shipped(&root);
        std::fs::write(root.join("migration/0001_users.sql"), "create table").unwrap();
        let err = adopt(&root).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "{}/migration is the project's own folder, and the harness needs that name for \
                 its ledger: rename the folder, or run the harness on a copy of the project with \
                 it renamed",
                root.display()
            )
        );
        assert!(root.join("migration/build").exists(), "nothing deleted");
        // A folder with only fixed names but none of the harness's markers.
        let bare = tmp("bare");
        std::fs::create_dir_all(bare.join("migration/units")).unwrap();
        assert!(!is_harness_ledger(&bare.join("migration")));
        assert!(matches!(adopt(&bare), Err(Error::ForeignMigration { .. })));
    }

    #[test]
    fn finders_folder_file_is_ignored() {
        let root = tmp("dsstore");
        shipped(&root);
        std::fs::write(root.join("migration/.DS_Store"), "x").unwrap();
        assert!(is_harness_ledger(&root.join("migration")));
        std::fs::write(root.join("migration/other"), "x").unwrap();
        assert!(!is_harness_ledger(&root.join("migration")));
    }

    /// The export's record (`export.json`) is the harness's own: a ledger
    /// holding it is still the harness's.
    #[test]
    fn the_export_record_is_no_stranger() {
        let root = tmp("export-record");
        shipped(&root);
        std::fs::write(root.join("migration/export.json"), "{}").unwrap();
        assert!(is_harness_ledger(&root.join("migration")));
    }

    /// The plan of [`shipped`] with a yes on `u2`, whose C handles signals.
    fn plan_with_a_yes(root: &Path) -> PathBuf {
        let path = root.join("migration/plan.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}allowed = [\"signals\"]\n")).unwrap();
        path
    }

    fn u2(plan: &Path) -> crate::Unit {
        Plan::load(plan).unwrap().unit("u2").unwrap().clone()
    }

    /// A yes that arrives inside a project is not the person's: adopting
    /// names the piece and asks again; the yes said here counts, for this
    /// piece and this permission alone, and goes when it is taken back or
    /// the folder is adopted anew.
    #[test]
    fn a_yes_that_came_with_the_project_is_asked_again_and_one_said_here_counts() {
        use crate::allowed::{standing, Permission, Standing};
        testing::adoption_file();
        let said = |plan: &Path| said_here(plan, &Plan::load(plan).unwrap().units);
        let root = tmp("yes-came-with-it");
        shipped(&root);
        let plan = plan_with_a_yes(&root);
        // Nothing is recorded for a folder this computer does not trust.
        assert!(say_yes(&plan, "u2", Permission::Signals, true).is_err());
        let done = adopt(&root).unwrap();
        let lines = done.describe(None);
        assert_eq!(
            lines.last().unwrap(),
            "adopt: u2: no test ever sends a signal; the plan says this was allowed, but no yes of yours is recorded on this computer: its \
             C says what happens when a signal arrives, or raises one. It asks you again: \
             `harness allow u2 signals`"
        );
        assert_eq!(
            standing(&u2(&plan), Permission::Signals),
            Standing::SaidElsewhere
        );
        assert!(said(&plan).is_empty());

        assert!(say_yes(&plan, "u2", Permission::Signals, true).unwrap());
        assert!(!say_yes(&plan, "u2", Permission::Signals, true).unwrap());
        assert_eq!(
            said(&plan),
            [("u2".to_string(), Permission::Signals, Ok(()))]
        );
        assert_eq!(standing(&u2(&plan), Permission::Signals), Standing::Said);
        // A plan read from anywhere but where it is kept has no yes.
        let text = std::fs::read_to_string(&plan).unwrap();
        let read = Plan::parse(&plan, &text).unwrap();
        assert_eq!(
            standing(read.unit("u2").unwrap(), Permission::Signals),
            Standing::SaidElsewhere
        );
        // Another folder with the same plan, one inside it included, is not
        // this one.
        let other = tmp("yes-other");
        shipped(&other);
        let theirs = plan_with_a_yes(&other);
        adopt(&other).unwrap();
        assert!(said(&theirs).is_empty());
        // The yes stays when another folder is recorded.
        assert_eq!(said(&plan).len(), 1);
        // The plan alone is not enough, and neither is the record alone.
        std::fs::write(&plan, text.replace("allowed = [\"signals\"]\n", "")).unwrap();
        assert_eq!(standing(&u2(&plan), Permission::Signals), Standing::NotSaid);
        std::fs::write(&plan, &text).unwrap();
        // A new token (the folder replaced by another at the same path).
        std::fs::remove_file(root.join("migration").join(TOKEN_FILE)).unwrap();
        adopt(&root).unwrap();
        assert_eq!(
            standing(&u2(&plan), Permission::Signals),
            Standing::SaidElsewhere
        );

        assert!(say_yes(&plan, "u2", Permission::Signals, true).unwrap());
        assert!(say_yes(&plan, "u2", Permission::Signals, false).unwrap());
        assert!(said(&plan).is_empty());
    }

    /// A yes to a part of a cut file is for the text it had: another text,
    /// or a yes from before the text was kept, does not count, says why, and
    /// goes from the plan and the record when the plan is made again. The
    /// lines that say where the text came from are not its text.
    #[test]
    fn a_yes_to_a_part_is_for_the_text_it_had() {
        use crate::allowed::{standing, status_lines, waiting, Permission, Recorded, Standing};
        testing::adoption_file();
        let root = tmp("yes-part");
        shipped(&root);
        let plan = root.join("migration/plan.toml");
        let part = "migration/cut/src/a.c/a-2.c";
        let write = |status: &str, allowed: &str| {
            let text = format!(
                "schema_version = 2\n\n[[unit]]\nid = \"u2\"\nsymbols = [\"b\"]\n\
                 files = [\"{part}\"]\nstatus = \"{status}\"\ncut_from = \"src/a.c\"\n{allowed}"
            );
            std::fs::write(&plan, text).unwrap();
        };
        let c = |of: usize, line: usize, more: &str| {
            let head = "Made by the harness from that file: do not edit it.";
            let text = format!(
                "/* Part 2 of {of} of src/a.c. {head} */\n#line 1 \"src/a.c\"\nint a(void);\n\
                 #line {line}\nvoid b(void) {{ signal(2, 0); }}\n{more}"
            );
            std::fs::create_dir_all(root.join(part).parent().unwrap()).unwrap();
            std::fs::write(root.join(part), text).unwrap();
        };
        let facts = crate::Facts {
            frontend: "t".into(),
            refs: vec![crate::facts::RefRecord {
                from: "b".into(),
                file: part.into(),
                to: "signal".into(),
                refkind: "call".into(),
                resolved: false,
            }],
            ..crate::Facts::default()
        };
        let yes = "allowed = [\"signals\"]\n";
        write("pending", yes);
        c(3, 40, "");
        adopt(&root).unwrap();
        assert!(say_yes(&plan, "u2", Permission::Signals, true).unwrap());
        assert_eq!(standing(&u2(&plan), Permission::Signals), Standing::Said);
        // Cut into more parts, and standing lower in its file.
        c(5, 52, "");
        assert_eq!(standing(&u2(&plan), Permission::Signals), Standing::Said);
        // Only the harness's own lines are left out.
        for more in ["#line 9 \"a\" b\"\n", "#line x\n", "void more(void) {}\n"] {
            c(3, 40, more);
            let now = standing(&u2(&plan), Permission::Signals);
            assert_eq!(now, Standing::SaidElsewhere, "{more}");
        }
        // Until the plan is made again it waits, and says why.
        let unit = u2(&plan);
        assert_eq!(waiting(&facts, &unit).len(), 1);
        let lines = status_lines(&facts, &unit, &Recorded::default(), str::to_string);
        assert_eq!(
            lines.join("\n"),
            "no test ever sends a signal; its C says what happens when a signal arrives, or \
             raises one (signal): you allowed this for its C as it was then, before its file was \
             cut again, and that yes does not cover its C as it is now, so it stays in C until \
             you allow it, with `allow u2 signals`"
        );
        let again = |facts: &crate::Facts| {
            let text = std::fs::read_to_string(&plan).unwrap();
            crate::plan::yeses_for_other_text(&plan, text, facts).unwrap()
        };
        let (text, gone, said) = again(&facts);
        assert_eq!(gone.len(), 1);
        assert!(!text.contains("allowed"), "{text}");
        assert_eq!(
            said,
            [
                "unit u2: the yes it had (signals) was for its C as it was then, and its C is \
              another now that its file was cut again. It stays in C until you allow it too"
            ]
        );
        let (_, _, said) = again(&crate::Facts::default());
        assert!(said[0].ends_with("Its C does not do that now"), "{said:?}");
        write("verified", yes);
        let (_, _, said) = again(&facts);
        assert!(
            said[0].ends_with(
                "Its Rust stays in use, and while it does that too it is not checked again until \
                 you allow it"
            ),
            "{said:?}"
        );
        // Said again, it is for the text of now, and there is one yes.
        assert!(say_yes(&plan, "u2", Permission::Signals, true).unwrap());
        let held = || said_here(&plan, &Plan::load(&plan).unwrap().units);
        assert_eq!(held().len(), 1);
        assert_eq!(standing(&u2(&plan), Permission::Signals), Standing::Said);

        // As a harness that did not keep the text recorded it.
        let ours = root.canonicalize().unwrap();
        update(|file| {
            for y in file.yeses.iter_mut().filter(|y| y.path == ours) {
                y.text = None;
            }
            Ok(())
        })
        .unwrap();
        write("pending", yes);
        assert_eq!(
            standing(&u2(&plan), Permission::Signals),
            Standing::SaidElsewhere
        );
        let (_, gone, said) = again(&facts);
        assert_eq!(
            said,
            [
                "unit u2: the yes it had (signals) was recorded before the harness kept which C a \
              yes to a part of a file was for, so you are asked once more. It stays in C until \
              you allow it too"
            ]
        );
        let gone = &gone[0];
        assert!(say_yes(&plan, &gone.unit, gone.permission, false).unwrap());
        assert!(held().is_empty());
    }

    /// The folder is trusted already and its plan changes on disk (a pulled
    /// change, a hand edit): the yes it now holds does not count either. A
    /// mapped tool's plan is its own.
    #[test]
    fn a_plan_edited_to_hold_a_yes_gives_none() {
        use crate::allowed::{standing, Permission, Standing};
        testing::adoption_file();
        let root = tmp("yes-pulled");
        shipped(&root);
        adopt(&root).unwrap();
        let plan = plan_with_a_yes(&root);
        assert_eq!(
            standing(&u2(&plan), Permission::Signals),
            Standing::SaidElsewhere
        );
        let tool = root.join("migration/tools/t-a");
        std::fs::create_dir_all(&tool).unwrap();
        std::fs::copy(&plan, tool.join("plan.toml")).unwrap();
        say_yes(&plan, "u2", Permission::Signals, true).unwrap();
        assert_eq!(standing(&u2(&plan), Permission::Signals), Standing::Said);
        assert_eq!(
            standing(&u2(&tool.join("plan.toml")), Permission::Signals),
            Standing::SaidElsewhere
        );
        say_yes(&tool.join("plan.toml"), "u2", Permission::Signals, true).unwrap();
        assert_eq!(
            standing(&u2(&tool.join("plan.toml")), Permission::Signals),
            Standing::Said
        );
    }

    #[test]
    fn a_missing_roots_entry_is_dropped_on_the_next_write() {
        testing::adoption_file();
        let gone = tmp("gone");
        shipped(&gone);
        adopt(&gone).unwrap();
        std::fs::remove_dir_all(&gone).unwrap();
        let other = tmp("other");
        shipped(&other);
        adopt(&other).unwrap();
        let file = read_adopted(testing::adoption_file()).unwrap();
        assert!(file.roots.iter().all(|e| e.path != gone));
        assert!(file.roots.iter().any(|e| e.path == other));
    }

    #[test]
    fn a_suite_adopted_once_covers_every_case() {
        testing::adoption_file();
        let suite = tmp("suite");
        for case in ["Public/a_lib", "Hidden/b_lib"] {
            shipped(&suite.join("cases").join(case));
        }
        assert!(matches!(
            check_suite(&suite),
            Err(Error::NotAdopted {
                units: 4,
                verified: 2,
                ..
            })
        ));
        assert!(check(&suite.join("cases/Public/a_lib")).is_err());
        let done = adopt_suite(&suite).unwrap();
        assert!(done.newly);
        assert!(suite.join(TOKEN_FILE).is_file());
        check_suite(&suite).unwrap();
        check(&suite.join("cases/Public/a_lib")).unwrap();
        check(&suite.join("cases/Hidden/b_lib")).unwrap();
        assert!(!suite.join("cases/Hidden/b_lib/migration/build").exists());
    }

    #[test]
    fn two_adopters_at_once_lose_no_entry() {
        testing::adoption_file();
        let roots: Vec<PathBuf> = (0..16)
            .map(|i| {
                let r = tmp(&format!("race{i}"));
                shipped(&r);
                r
            })
            .collect();
        std::thread::scope(|s| {
            for r in &roots {
                s.spawn(move || adopt(r).unwrap());
            }
        });
        for r in &roots {
            check(r).unwrap();
        }
    }
}
