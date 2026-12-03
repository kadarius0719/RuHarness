//! `harness perf run | init | save | show | budget | accept`
//! (docs/PERF-DESIGN.md §3.10, docs/SPEED-BUDGET-DESIGN.md): information
//! only — perf writes no verdict and no plan status, and `verify`,
//! `migrate`, `promote` and `bench check` never read it.

use crate::{lock_ledger, out, report, safe_ledger_dir, TargetArg};
use anyhow::{bail, Context, Result};
use harness_core::ledger::Ledger;
use harness_core::perf::budget::{self, Budget};
use harness_core::perf::results::{self as res, Row, RowKind};
use harness_core::perf::words::{self as words, Side};
use harness_core::perf::workloads::{self as wl, Workloads, WorkloadsState};
use harness_core::{Facts, Plan, TargetContext};
use std::path::{Path, PathBuf};

/// The ledger's `perf/`, resolved with links refused.
fn perf_dir(ctx: &TargetContext) -> Result<PathBuf> {
    safe_ledger_dir(ctx, &[harness_core::perf::PERF_DIR])
}

fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// `harness perf init`: the starter, never over an existing file.
pub(crate) fn cmd_init(target: TargetArg) -> Result<u8> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "perf init")?;
    let dir = perf_dir(&ctx)?;
    let path = dir.join(wl::WORKLOADS_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => bail!(
            "{} exists; `perf init` never overwrites it",
            shown(&ctx.root, &path)
        ),
        Err(e) => return Err(e).with_context(|| format!("inspecting {}", path.display())),
    }
    harness_core::ledger::write_atomic(&path, wl::STARTER.as_bytes())?;
    out(format!(
        "perf: wrote a starter to {} — add a [[workload]], then run `{}`",
        shown(&ctx.root, &path),
        crate::hint(&ctx, "perf run")
    ));
    Ok(0)
}

/// `harness perf save`: the new text on stdin, `--bytes` long, saved only
/// when it validates and the file on disk is still the one `--expect` names
/// (its blake3, or `none`). The input's existence and size are checked when
/// perf reads it (§3.1).
pub(crate) fn cmd_save(target: TargetArg, expect: String, bytes: u64) -> Result<u8> {
    use std::io::{IsTerminal, Read};
    if bytes > wl::MAX_WORKLOADS_BYTES {
        bail!(
            "--bytes {bytes} is more than the {} a workloads file may hold",
            wl::MAX_WORKLOADS_BYTES
        );
    }
    if std::io::stdin().is_terminal() {
        bail!("stdin is a terminal: pipe the new workloads file in");
    }
    let mut text = Vec::new();
    std::io::stdin()
        .lock()
        .take(bytes + 1)
        .read_to_end(&mut text)
        .context("reading the new workloads file from stdin")?;
    if text.len() as u64 != bytes {
        bail!(
            "{} bytes on stdin, not the {bytes} --bytes names: cut short or changed, not saved",
            text.len()
        );
    }
    let text = String::from_utf8(text).context("the workloads file must be UTF-8")?;
    if expect != "none" && !expect.starts_with(harness_core::hash::HASH_PREFIX) {
        bail!("--expect takes the blake3 of the file's current bytes, or `none`");
    }
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "perf save")?;
    let dir = perf_dir(&ctx)?;
    let path = dir.join(wl::WORKLOADS_FILE);
    let current = match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "none".to_string(),
        Ok(m) if m.file_type().is_file() => harness_core::hash::bytes_hash(
            &harness_core::ledger::read_regular(&path, wl::MAX_WORKLOADS_BYTES + 1)?,
        ),
        Ok(_) => bail!(
            "{} is not a regular file; replace it with one outside the harness",
            shown(&ctx.root, &path)
        ),
        Err(e) => return Err(e).with_context(|| format!("inspecting {}", path.display())),
    };
    if current != expect {
        bail!(
            "{} changed since the edit started; nothing was saved",
            shown(&ctx.root, &path)
        );
    }
    match wl::parse(&text, &path) {
        Ok(_) => {}
        Err(wl::ParseError::Rule(e)) => bail!("{e}"),
        Err(wl::ParseError::TooNew(e)) => return Err(e.into()),
    }
    harness_core::ledger::write_atomic(&path, text.as_bytes())?;
    out(format!("perf: saved {}", shown(&ctx.root, &path)));
    Ok(0)
}

/// The workloads, or the state's words as an error (exit 1, §3.1 States).
fn workloads(ctx: &TargetContext) -> Result<Workloads> {
    match wl::load(&Ledger::of(ctx))? {
        WorkloadsState::Ready(w) => Ok(w),
        state => bail!("{}", state.blocker(&ctx.ledger_rel()).unwrap_or_default()),
    }
}

/// The plan, or an empty one when there is none yet (the C alone can still
/// be measured on day one, §3.6).
fn plan(ledger: &Ledger) -> Result<Plan> {
    let path = ledger.plan_path();
    if !path.exists() {
        return Ok(Plan {
            schema_version: 1,
            target: String::new(),
            units: Vec::new(),
        });
    }
    Ok(Plan::load(&path)?)
}

fn fresh_facts(ctx: &TargetContext, ledger: &Ledger) -> Result<Facts> {
    let facts = crate::load_facts(ctx, ledger)?;
    if crate::stale_fact_files(ctx, &facts) > 0
        || harness_core::features::program_digest_now(ctx, &facts)
            == harness_core::features::STALE_PROGRAM
    {
        bail!("the program's C changed since the scan: scan the project first, then measure");
    }
    Ok(facts)
}

/// `--as-it-stands-only` with fewer than two measurable units, refused
/// before the launcher, the C or any crate is built (§3.10: "says why"):
/// the measurable units, and each verified unit left out with why, as the
/// run's own line names them ("u-tree left out: verify it first"; ten
/// named, the rest counted). A plan over perf's size is refused by its size
/// first, as the run refuses it.
fn as_it_stands_needs_two(ctx: &TargetContext, plan: &Plan, facts: &Facts) -> Result<()> {
    match harness_oracle::perf_selection(ctx, plan, facts)?.needs_two() {
        Some(words) => bail!("{words}"),
        None => Ok(()),
    }
}

/// `harness perf run` (§3.10).
pub(crate) fn cmd_run(
    target: TargetArg,
    units: Vec<String>,
    workload_ids: Vec<String>,
    runs: Option<u32>,
    as_it_stands_only: bool,
    c_only: bool,
) -> Result<u8> {
    // Refused before anything else: the flags ask for two different runs.
    if c_only && (!units.is_empty() || as_it_stands_only) {
        bail!("{}", harness_oracle::PERF_C_ONLY_ALONE);
    }
    if !cfg!(target_os = "macos") {
        bail!("perf runs on macOS only for now — the Linux launcher is not built yet");
    }
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, harness_core::perf::PERF_RUN_LOCK)?;
    let workloads = workloads(&ctx)?;
    let facts = fresh_facts(&ctx, &ledger)?;
    let plan = plan(&ledger)?;
    if as_it_stands_only {
        as_it_stands_needs_two(&ctx, &plan, &facts)?;
    }
    let dir = perf_dir(&ctx)?;
    let request = harness_oracle::PerfRequest {
        units,
        workloads: workload_ids,
        runs,
        as_it_stands_only,
        c_only,
        // Read before anything is built: the run warns once when the
        // computer is busy now, and measures all the same.
        load_now: harness_oracle::load_now(),
    };
    let mut progress = Progress {
        workloads: &workloads,
        root: ctx.root.clone(),
        ledger_rel: ctx.ledger_rel(),
    };
    let summary = harness_oracle::perf_run(
        &ctx,
        &plan,
        &facts,
        &workloads,
        &dir,
        &request,
        &mut progress,
    )?;
    let rows = |n: usize| if n == 1 { "row" } else { "rows" };
    out(format!(
        "perf: measured {} {}, {} too short, {} behave{} differently — wrote {} (commit it to keep \
         a history; perf compares what the program prints and how it ends)",
        summary.measured,
        rows(summary.measured),
        summary.too_short,
        summary.behaves_differently,
        if summary.behaves_differently == 1 { "s" } else { "" },
        shown(&ctx.root, &dir)
    ));
    Ok(0)
}

/// A row's label: `the C`, `the program as it stands`, or the unit's id.
fn label(side: harness_oracle::RowSide<'_>) -> (String, Side<'_>, RowKind) {
    match side {
        harness_oracle::RowSide::C => ("the C".into(), Side::C, RowKind::CAlone),
        harness_oracle::RowSide::Program => (
            "the program as it stands".into(),
            Side::AsItStands,
            RowKind::AsItStands,
        ),
        harness_oracle::RowSide::Unit(id) => (id.to_string(), Side::Unit(id), RowKind::Unit),
    }
}

/// The "measure again with 31 runs" command for a row's side (§3.8).
fn more_runs_command(side: Side<'_>, workload: &str, tool: Option<&str>) -> String {
    let run = match side {
        Side::Unit(id) => format!("perf run --unit {id} --workload {workload} --runs 31"),
        _ => format!("perf run --as-it-stands-only --workload {workload} --runs 31"),
    };
    harness_core::runtime_view::command_line(&run, tool)
}

/// About how long the "31 runs" command for a row's side takes (§6): its
/// 65 runs at the C's clock time, the first execs, the C's compile and
/// link, the crates built and the row's link. The words follow a run (or
/// `perf show`), so the launcher counts as built.
fn seconds_a_row(row: &Row, side: Side<'_>) -> u64 {
    use harness_core::perf::estimate::{c_clock, Estimate, Job};
    let crates = match side {
        Side::AsItStands => row.inputs.units.as_ref().map_or(0, Vec::len) as u32,
        _ => 1,
    };
    let job = Job {
        workloads: vec![(31, Some(c_clock(row).unwrap_or(1.0)))],
        c_alone: false,
        rows: 1,
        crates,
        links: 1,
    };
    match job.estimate() {
        Estimate::Seconds(s) => s,
        Estimate::Runs { .. } => 0,
    }
}

/// The words of one row, with the 31-run offer when it applies.
fn row_words(
    row: &Row,
    side: Side<'_>,
    input: Option<&str>,
    tool: Option<&str>,
) -> words::RowWords {
    let mut w = words::words(
        row,
        &words::Context {
            side,
            workload: &row.workload,
            input,
            tool,
        },
    );
    if w.offers_more_runs {
        w.headline = format!(
            "{} {}",
            w.headline,
            words::more_runs_words(
                &more_runs_command(side, &row.workload, tool),
                seconds_a_row(row, side)
            )
        );
    }
    w
}

/// The progress of a run: human lines and `perf-row` events (§3.10).
struct Progress<'a> {
    workloads: &'a Workloads,
    root: PathBuf,
    /// The ledger, root-relative (`migration`, or a tool's).
    ledger_rel: String,
}

impl harness_oracle::PerfProgress for Progress<'_> {
    fn message(&mut self, text: &str) {
        out(format!("perf: {text}"));
    }

    fn row(&mut self, side: harness_oracle::RowSide<'_>, row: &Row) {
        let (label, words_side, _) = label(side);
        let input = self
            .workloads
            .get(&row.workload)
            .and_then(|w| w.input.as_deref());
        let tool = harness_core::runtime_view::tool_of(&self.ledger_rel);
        let mut w = row_words(row, words_side, input, tool);
        if row.outcome == "behaves-differently"
            && row
                .first_difference
                .as_ref()
                .is_some_and(|d| !d.kept.is_empty())
        {
            let ledger = &self.ledger_rel;
            let folder = match side {
                harness_oracle::RowSide::Unit(id) => {
                    format!("{ledger}/build/.perf-out/units/{id}/")
                }
                _ => format!("{ledger}/build/.perf-out/program/"),
            };
            w.details.push(format!("both outputs are kept in {folder}"));
        }
        let _ = &self.root;
        for line in words::cli_lines(&label, &row.workload, &w) {
            out(line);
        }
        #[derive(serde::Serialize)]
        struct RowEvent<'a> {
            k: &'static str,
            side: &'static str,
            #[serde(skip_serializing_if = "Option::is_none")]
            unit: Option<&'a str>,
            workload: &'a str,
            outcome: &'a str,
            words: &'a str,
        }
        let (side_name, unit) = match side {
            harness_oracle::RowSide::C => ("c", None),
            harness_oracle::RowSide::Program => ("program", None),
            harness_oracle::RowSide::Unit(id) => ("unit", Some(id)),
        };
        report::event(&RowEvent {
            k: "perf-row",
            side: side_name,
            unit,
            workload: &row.workload,
            outcome: &row.outcome,
            words: &w.headline,
        });
    }
}

/// A folder `perf show` reads, every part checked with lstat: `None` when
/// it is not there, refused when a part is a link or not a folder (§3.9:
/// links are refused on read too). It creates nothing.
fn stored_dir(root: &Path, parts: &[&str]) -> Result<Option<PathBuf>> {
    let mut cur = root.to_path_buf();
    for part in parts {
        cur = cur.join(part);
        match std::fs::symlink_metadata(&cur) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => bail!(
                "{}: must be a directory (a link is refused)",
                shown(root, &cur)
            ),
            Err(e) => return Err(e).with_context(|| format!("inspecting {}", cur.display())),
        }
    }
    Ok(Some(cur))
}

/// One unit's stored rows as `perf show` reads them.
struct StoredUnit {
    id: String,
    rows: Vec<Row>,
    /// The unit's `replaces` today; `None` when it is no longer in the plan
    /// (its rows are then not shown).
    replaces: Option<Vec<String>>,
}

/// Every unit's results file in `units_dir` (checked by [`stored_dir`]), in
/// id order; a name that is not a clean unit id is not read. A unit still
/// in the plan has its file read strictly; one no longer in the plan is
/// named without being read, as the cockpit does. A file (or the folder)
/// that cannot be read is kept as its error, beside the units that read:
/// one bad file hides no other row (the cockpit shows the rest too), and
/// `perf show` reports it after the rows.
fn stored_units(
    root: &Path,
    units_dir: &Path,
    plan: &Plan,
) -> (Vec<StoredUnit>, Vec<anyhow::Error>) {
    let entries = match std::fs::read_dir(units_dir) {
        Ok(entries) => entries,
        Err(e) => {
            return (
                Vec::new(),
                vec![anyhow::anyhow!("{}: {e}", shown(root, units_dir))],
            )
        }
    };
    let mut ids: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .map(str::to_string)
        })
        .filter(|id| harness_core::plan::is_clean_segment(id))
        .collect();
    ids.sort();
    let mut units = Vec::new();
    let mut bad = Vec::new();
    for id in ids {
        let Some(unit) = plan.units.iter().find(|u| u.id == id) else {
            units.push(StoredUnit {
                id,
                rows: Vec::new(),
                replaces: None,
            });
            continue;
        };
        let file = match res::read_unit(&units_dir.join(format!("{id}.json")), &id) {
            Ok(Some(file)) => file,
            Ok(None) => continue,
            Err(e) => {
                bad.push(anyhow::Error::from(e));
                continue;
            }
        };
        units.push(StoredUnit {
            id,
            rows: file.rows,
            replaces: Some(unit.oracle_param_list("replaces")),
        });
    }
    (units, bad)
}

/// One thing `perf show` prints, in its order.
enum Shown {
    /// A stored row, with why it is out of date today.
    Row {
        /// `the C`, `the program as it stands`, or the unit's id.
        label: String,
        /// The unit, on a unit's row.
        unit: Option<String>,
        /// Which list it is in.
        kind: RowKind,
        /// The row.
        row: Box<Row>,
        /// Its out-of-date reasons, in words (empty: current as far as
        /// the read could tell).
        why: Vec<String>,
    },
    /// A results file of a unit no longer in the plan.
    Orphan(String),
}

/// Everything stored for the open program, with today's currency: what
/// `perf show`, `perf budget`, `perf accept` and `state status` read.
struct Stored {
    /// The lines said before the rows ("computer not checked", …), each
    /// starting `perf: `.
    notes: Vec<String>,
    /// The rows and the orphans, in the order `perf show` prints them.
    shown: Vec<Shown>,
    /// What could not be read.
    bad: Vec<anyhow::Error>,
    /// The workloads file, when it is ready.
    workloads: Option<Workloads>,
    /// The units measurable today (`None`: not judged).
    measurable: Option<Vec<String>>,
    /// Each unit with rows: the digest of its Rust today.
    crates_now: std::collections::BTreeMap<String, String>,
    /// `perf/`, when it exists.
    dir: Option<PathBuf>,
    /// The C was judged (facts read): without, no row is judged against
    /// the budget.
    facts_ok: bool,
}

/// Read every stored row and judge its currency (§3.9): the computer and
/// the compilers only when `check` (and a row is stored); never anything
/// else started. A results file that cannot be read is kept in `bad`, beside
/// the rows that read. It writes nothing.
fn read_stored(ctx: &TargetContext, check: bool, allow_unsandboxed: bool) -> Result<Stored> {
    let ledger = Ledger::of(ctx);
    let mut perf_parts = ctx.ledger_parts();
    perf_parts.push(harness_core::perf::PERF_DIR.to_string());
    let perf_parts: Vec<&str> = perf_parts.iter().map(String::as_str).collect();
    let dir = stored_dir(&ctx.root, &perf_parts)?;
    let mut notes = Vec::new();
    // What cannot be read is named after the rows that read (exit 1): the
    // program's file, the units' folder, each unit's file.
    let mut bad: Vec<anyhow::Error> = Vec::new();
    let program = match &dir {
        Some(dir) => res::read_program(&res::program_path(dir)).unwrap_or_else(|e| {
            bad.push(e.into());
            None
        }),
        None => None,
    };
    // The units' folder is checked the same way: a linked one would show
    // another folder's files as this target's rows.
    let units_dir = match &dir {
        Some(_) => stored_dir(&ctx.root, &[&perf_parts[..], &[res::UNITS_DIR]].concat())
            .unwrap_or_else(|e| {
                bad.push(e);
                None
            }),
        None => None,
    };
    let workloads = match wl::load(&ledger)? {
        WorkloadsState::Ready(w) => Some(w),
        state => {
            notes.push(format!(
                "perf: {}",
                state.blocker(&ctx.ledger_rel()).unwrap_or_default()
            ));
            None
        }
    };
    let facts = Facts::load(&ledger.facts_path()).ok();
    let plan = plan(&ledger)?;
    let units = match &units_dir {
        Some(units_dir) => {
            let (units, bad_units) = stored_units(&ctx.root, units_dir, &plan);
            bad.extend(bad_units);
            units
        }
        None => Vec::new(),
    };
    // The rows to judge (a unit no longer in the plan shows none): with
    // none, no check is worth its runs (§3.9).
    let to_judge = program
        .as_ref()
        .map_or(0, |p| p.c_alone.len() + p.as_it_stands.len())
        + units
            .iter()
            .filter(|u| u.replaces.is_some())
            .map(|u| u.rows.len())
            .sum::<usize>();
    let check = check && to_judge > 0;
    // `None`: no facts (none, or unreadable), so the C cannot be hashed.
    let program_digest = facts
        .as_ref()
        .map(|f| harness_core::features::program_digest_now(ctx, f));
    let name = harness_core::features::program_name(&ctx.config);
    // `None` (no facts, or the units could not be read): which units the
    // program as it stands holds today is not judged — said below.
    let measurable = facts
        .as_ref()
        .map(|f| harness_oracle::perf_measurable_for_currency(ctx, &plan, f));
    let (measurable, measurable_error) = match measurable {
        Some(Ok(ids)) => (Some(ids), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let as_it_stands_stored = program.as_ref().is_some_and(|p| !p.as_it_stands.is_empty());
    let computer = if check {
        harness_oracle::perf_computer_if_cached()
    } else {
        None
    };
    let compilers = if check {
        harness_oracle::perf_compilers(ctx, allow_unsandboxed)
    } else {
        None
    };
    if check && computer.is_none() {
        notes.push(format!(
            "perf: computer not checked — run {} once",
            crate::hint(ctx, "perf run")
        ));
    }
    if check && compilers.is_none() {
        notes.push("perf: compilers not checked".into());
    }
    // Said once for the show. Without facts the units the program as it
    // stands holds cannot be checked either ("left out now", "accepted
    // since", the plan's order): a row of it would read current unjudged.
    if to_judge > 0 && program_digest.is_none() {
        let scan = crate::hint(ctx, "scan");
        notes.push(if as_it_stands_stored {
            format!(
                "perf: the C and the units the program as it stands holds not checked: no \
                 facts — run {scan}"
            )
        } else {
            format!("perf: the C not checked: no facts — run {scan}")
        });
    } else if let (true, Some(e)) = (as_it_stands_stored, &measurable_error) {
        notes.push(format!(
            "perf: the units the program as it stands holds not checked: {e}"
        ));
    }
    let crate_digest = |id: &str| -> Option<String> {
        let unit = plan.units.iter().find(|u| u.id == id)?;
        let krate = unit.oracle_param_str("rust_crate")?;
        harness_core::hash::unit_crate_file_set_hash(&ctx.root, &ledger.unit_dir(id).join(krate))
            .ok()
    };
    // Each workload's digest is worked out once, however many rows used the
    // workload: every piece has a row per workload, and an input may be tens
    // of megabytes (on lz4, twenty rows of one 41 MB file were read and
    // hashed twenty times: ten seconds of every `perf show`, `perf accept`
    // and `state status`).
    let workload_digests: std::cell::RefCell<std::collections::BTreeMap<String, Option<String>>> =
        std::cell::RefCell::default();
    let workload_digest = |id: &str| -> Option<String> {
        if let Some(known) = workload_digests.borrow().get(id) {
            return known.clone();
        }
        let digest = workloads.as_ref().and_then(|ws| ws.get(id)).and_then(|w| {
            let bytes = match &w.input {
                Some(rel) => Some(wl::read_input(&ctx.root, rel).ok()?),
                None => None,
            };
            Some(wl::digest(w, bytes.as_deref()))
        });
        workload_digests
            .borrow_mut()
            .insert(id.to_string(), digest.clone());
        digest
    };
    let mut shown = Vec::new();
    let judge = |rows: &[Row],
                 unit: Option<&str>,
                 kind: RowKind,
                 label: &str,
                 replaces: Option<Vec<String>>|
     -> Vec<Shown> {
        let mut out = Vec::new();
        for row in rows {
            let today_workload = workload_digest(&row.workload);
            // Without facts only the C's comparison is skipped (said once
            // above), as the cockpit does: the row is held to its own
            // program digest, and the rest is still judged.
            let program_today = program_digest.as_deref().unwrap_or(&row.inputs.program);
            let today = harness_core::perf::currency::Today {
                workload: today_workload.as_deref(),
                program: program_today,
                crate_digest: &crate_digest,
                replaces: replaces.as_deref(),
                program_name: &name,
                measurable: measurable.as_deref(),
                computer: computer.as_ref(),
                compilers: compilers.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
            };
            out.push(Shown::Row {
                label: label.to_string(),
                unit: unit.map(str::to_string),
                kind,
                row: Box::new(row.clone()),
                why: harness_core::perf::currency::out_of_date(row, kind, &today),
            });
        }
        out
    };
    if let Some(p) = &program {
        shown.extend(judge(&p.c_alone, None, RowKind::CAlone, "the C", None));
        shown.extend(judge(
            &p.as_it_stands,
            None,
            RowKind::AsItStands,
            "the program as it stands",
            None,
        ));
    }
    let mut crates_now = std::collections::BTreeMap::new();
    for unit in &units {
        match &unit.replaces {
            Some(replaces) => {
                if let Some(d) = crate_digest(&unit.id) {
                    crates_now.insert(unit.id.clone(), d);
                }
                shown.extend(judge(
                    &unit.rows,
                    Some(&unit.id),
                    RowKind::Unit,
                    &unit.id,
                    Some(replaces.clone()),
                ))
            }
            None => shown.push(Shown::Orphan(unit.id.clone())),
        }
    }
    Ok(Stored {
        notes,
        shown,
        bad,
        workloads,
        measurable,
        crates_now,
        dir,
        facts_ok: program_digest.is_some(),
    })
}

impl Stored {
    /// The rows of every unit and of the program as it stands, with their
    /// currency, for the budget's judging function.
    fn program_now(&self) -> budget::ProgramNow<'_> {
        let mut workloads: Vec<&str> = self
            .workloads
            .iter()
            .flat_map(|w| w.workloads.iter().map(|w| w.id.as_str()))
            .collect();
        let mut as_it_stands = Vec::new();
        let mut units: Vec<budget::UnitNow<'_>> = Vec::new();
        for s in &self.shown {
            let Shown::Row {
                unit,
                kind,
                row,
                why,
                ..
            } = s
            else {
                continue;
            };
            if *kind == RowKind::CAlone {
                continue;
            }
            if !workloads.contains(&row.workload.as_str()) {
                workloads.push(&row.workload);
            }
            // Without facts (or without the units held today, for the
            // program as it stands) a row is not known to be current: it
            // is never judged against the budget.
            let mut out_of_date = why.clone();
            if !self.facts_ok {
                out_of_date.push("the C not checked (no facts)".into());
            } else if *kind == RowKind::AsItStands && self.measurable.is_none() {
                out_of_date.push("the pieces it holds not checked".into());
            }
            let now = budget::RowNow { row, out_of_date };
            match (kind, unit) {
                (RowKind::Unit, Some(id)) => match units.iter_mut().find(|u| u.id == id) {
                    Some(u) => u.rows.push(now),
                    None => units.push(budget::UnitNow {
                        id,
                        rows: vec![now],
                        crate_now: self.crates_now.get(id).map(String::as_str),
                    }),
                },
                _ => as_it_stands.push(now),
            }
        }
        budget::ProgramNow {
            workloads,
            as_it_stands,
            units,
            measurable: self.measurable.as_deref(),
        }
    }

    /// Whether a unit's or the program as it stands's row is stored.
    fn compares(&self) -> bool {
        self.shown
            .iter()
            .any(|s| matches!(s, Shown::Row { kind, .. } if *kind != RowKind::CAlone))
    }

    /// The budget file, or none (the normal state).
    fn budget(&self) -> Result<Budget> {
        Ok(match &self.dir {
            Some(dir) => budget::read_budget(&budget::budget_path(dir))?.unwrap_or_default(),
            None => Budget::default(),
        })
    }

    /// The errors of what did not read, as one error (`None`: all read).
    fn errors(&mut self) -> Option<anyhow::Error> {
        let mut bad = std::mem::take(&mut self.bad).into_iter();
        let first = bad.next()?;
        let rest: Vec<String> = bad.map(|e| format!("{e:#}")).collect();
        if rest.is_empty() {
            return Some(first);
        }
        Some(anyhow::anyhow!("{first:#}\n{}", rest.join("\n")))
    }
}

/// Print one `perf: …` line wrapped as the rows are (80 columns, a 6-space
/// hanging indent).
fn say(line: String) {
    for l in words::wrap(&line) {
        out(l);
    }
}

/// The `perf-budget` event (`--json`): the same facts as the lines.
fn budget_event(a: &budget::Assessment, tool: Option<&str>) {
    #[derive(serde::Serialize)]
    struct Cost<'a> {
        unit: &'a str,
        estimate: f64,
        accepted: bool,
    }
    #[derive(serde::Serialize)]
    struct Reading<'a> {
        workload: &'a str,
        reading: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        estimate: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        low: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        high: Option<f64>,
        costs: Vec<Cost<'a>>,
        words: String,
    }
    #[derive(serde::Serialize)]
    struct Unit<'a> {
        unit: &'a str,
        standing: &'static str,
        words: String,
    }
    #[derive(serde::Serialize)]
    struct Event<'a> {
        k: &'static str,
        percent: Option<u32>,
        readings: Vec<Reading<'a>>,
        units: Vec<Unit<'a>>,
    }
    let two = |v: f64| (v * 100.0).round() / 100.0;
    report::event(&Event {
        k: "perf-budget",
        percent: a.percent,
        readings: a
            .workloads
            .iter()
            .map(|w| Reading {
                workload: &w.workload,
                reading: w.reading.token(),
                reason: match &w.reading {
                    budget::Reading::NotJudged(why) => Some(why.token()),
                    _ => None,
                },
                estimate: w.band.as_ref().map(|b| two(b.figure.estimate)),
                low: w.band.as_ref().map(|b| two(b.figure.low)),
                high: w.band.as_ref().map(|b| two(b.figure.high)),
                costs: w
                    .costs
                    .iter()
                    .map(|c| Cost {
                        unit: &c.unit,
                        estimate: two(c.estimate),
                        accepted: c.accepted,
                    })
                    .collect(),
                words: budget::reading_line(w, a.percent.unwrap_or(0), tool),
            })
            .collect(),
        units: a
            .units
            .iter()
            .map(|u| Unit {
                unit: &u.unit,
                standing: u.standing.token(),
                words: budget::unit_line(u, a.percent),
            })
            .collect(),
    });
}

/// `harness perf show` (§3.9): every stored row's words, rebuilt, with why
/// it is out of date; the computer checked only when the launcher cache is
/// current, the compilers only as tool runs (sandboxed; without a sandbox
/// only with `--allow-unsandboxed`); `--no-check` skips both, and with no
/// row stored there is nothing to judge, so neither is checked or said —
/// "nothing measured yet" is the line. Without facts the C cannot be
/// hashed: it is not judged (said once), never "the C changed" on every
/// row; nor are the units the program as it stands holds, said in the same
/// line when such a row is stored. A results file that cannot be read (the
/// program's or a unit's), or a units folder that is not one, hides no
/// other row: the rows that read are shown, then every error is named and
/// the show exits 1. When a unit's or the program as it stands's row is
/// stored (or a budget is set or a piece accepted), the rows are followed
/// by the speed budget's lines. It writes nothing.
pub(crate) fn cmd_show(target: TargetArg, no_check: bool, allow_unsandboxed: bool) -> Result<u8> {
    let ctx = target.load()?;
    let mut stored = read_stored(&ctx, !no_check, allow_unsandboxed)?;
    for note in &stored.notes {
        out(note.clone());
    }
    let tool = ctx.tool.as_deref();
    let mut printed = 0;
    for s in &stored.shown {
        match s {
            Shown::Row {
                label,
                unit,
                kind,
                row,
                why,
            } => {
                let side = match kind {
                    RowKind::CAlone => Side::C,
                    RowKind::AsItStands => Side::AsItStands,
                    RowKind::Unit => Side::Unit(unit.as_deref().unwrap_or(label)),
                };
                let input = stored
                    .workloads
                    .as_ref()
                    .and_then(|w| w.get(&row.workload))
                    .and_then(|w| w.input.as_deref());
                let mut w = row_words(row, side, input, tool);
                if !why.is_empty() {
                    w.details.push(format!("out of date: {}", why.join("; ")));
                }
                for line in words::cli_lines(label, &row.workload, &w) {
                    out(line);
                }
                printed += 1;
            }
            Shown::Orphan(id) => out(format!("perf: {id} — no longer in the plan")),
        }
    }
    // The speed budget's lines, after the rows: once a comparison is
    // stored, or a budget or an acceptance is.
    let budget = stored.budget();
    let set = budget.as_ref().map_or(true, |b| !b.is_empty());
    if printed > 0 && (stored.compares() || set) {
        match &budget {
            Ok(b) if stored.bad.is_empty() => {
                let a = budget::assess(&stored.program_now(), b);
                for line in budget::lines(&a, tool) {
                    say(format!("perf: {line}"));
                }
                budget_event(&a, tool);
            }
            Ok(_) => out(
                "perf: the speed budget is not judged while a results file cannot be read \
                          (below)"
                    .into(),
            ),
            Err(_) => {}
        }
    }
    if let Err(e) = budget {
        stored.bad.push(e);
    }
    // The rows that read are shown; then each thing that did not read is
    // named, one a line, and the show fails (exit 1).
    if let Some(e) = stored.errors() {
        return Err(e);
    }
    // With no usable workloads file, `perf run` would refuse as the line
    // above says: that line is the next step, not a run.
    if printed == 0 && stored.workloads.is_some() {
        out(format!(
            "perf: nothing measured yet — run {}",
            crate::hint(&ctx, "perf run")
        ));
    }
    Ok(0)
}

/// `harness perf budget [N|none]`: without a value, the budget's line and
/// every reading (the stored rows judged without starting anything: the
/// computer and the compilers are not checked); with one, sets the budget
/// (2 to 1000 %) or removes it (`none`; the accepted pieces stay), under
/// the writer lock.
pub(crate) fn cmd_budget(target: TargetArg, value: Option<String>) -> Result<u8> {
    let ctx = target.load()?;
    let tool = ctx.tool.as_deref();
    let Some(value) = value else {
        let mut stored = read_stored(&ctx, false, false)?;
        let b = stored.budget()?;
        if let Some(e) = stored.errors() {
            return Err(
                e.context("the speed budget is not judged while a results file cannot be read")
            );
        }
        let a = budget::assess(&stored.program_now(), &b);
        for line in budget::lines(&a, tool) {
            say(format!("perf: {line}"));
        }
        budget_event(&a, tool);
        return Ok(0);
    };
    let percent = if value == "none" {
        None
    } else {
        let n: i64 = value.parse().map_err(|_| {
            anyhow::anyhow!(
                "{value:?} is not a budget: give a whole percent from {} to {} ({}), or none to \
                 remove it",
                budget::MIN_BUDGET_PERCENT,
                budget::MAX_BUDGET_PERCENT,
                crate::hint(&ctx, "perf budget 20")
            )
        })?;
        Some(budget::check_percent(n).map_err(|why| {
            anyhow::anyhow!(
                "{why} — give {} or more, or none for no budget",
                budget::MIN_BUDGET_PERCENT
            )
        })?)
    };
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "perf budget")?;
    let dir = perf_dir(&ctx)?;
    let path = budget::budget_path(&dir);
    let mut b = budget::read_budget(&path)?.unwrap_or_default();
    if percent.is_none() && b.percent.is_none() {
        out("perf: no speed budget is set — nothing to remove".into());
        return Ok(0);
    }
    b.percent = percent;
    let wrote = save_budget(&ctx, &path, &b)?;
    say(match percent {
        Some(p) => format!(
            "perf: set the speed budget to {} — {wrote}",
            budget::amount(p)
        ),
        None => format!("perf: removed the speed budget (the accepted pieces stay) — {wrote}"),
    });
    out(format!("perf: {}", budget::budget_line(percent)));
    Ok(0)
}

/// Write `b` to `path`, or remove the file when nothing is left in it (no
/// file is the normal state); what was done, in words.
fn save_budget(ctx: &TargetContext, path: &Path, b: &Budget) -> Result<String> {
    if b.is_empty() {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("removing {}", path.display())),
        }
        return Ok(format!(
            "removed {} (nothing else was in it)",
            shown(&ctx.root, path)
        ));
    }
    budget::write_budget(path, b)?;
    Ok(format!("wrote {}", shown(&ctx.root, path)))
}

/// `harness perf accept <unit> [--undo]`: record the unit as accepted as
/// it is, with today's figures (or remove the entry), under the writer
/// lock.
pub(crate) fn cmd_accept(target: TargetArg, unit: String, undo: bool) -> Result<u8> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let plan = plan(&ledger)?;
    if !plan.units.iter().any(|u| u.id == unit) {
        bail!(
            "{unit} is not a piece in the plan — {} lists them",
            crate::hint(&ctx, "state status")
        );
    }
    let _lock = lock_ledger(&ledger, "perf accept")?;
    let dir = perf_dir(&ctx)?;
    let path = budget::budget_path(&dir);
    let mut b = budget::read_budget(&path)?.unwrap_or_default();
    if undo {
        if !b.unaccept(&unit) {
            bail!("{unit} is not accepted — there is nothing to undo");
        }
        let wrote = save_budget(&ctx, &path, &b)?;
        say(format!(
            "perf: {unit} is no longer accepted — it is raised again while it is slower than \
             the C — {wrote}"
        ));
        return Ok(0);
    }
    let mut stored = read_stored(&ctx, false, false)?;
    if let Some(e) = stored.errors() {
        return Err(e.context(format!(
            "{unit} is not accepted while a results file cannot be read"
        )));
    }
    let program = stored.program_now();
    let empty = budget::UnitNow {
        id: &unit,
        rows: Vec::new(),
        crate_now: None,
    };
    let u = program
        .units
        .iter()
        .find(|u| u.id == unit)
        .unwrap_or(&empty);
    let today = harness_core::ledger::now_utc();
    let entry = match budget::accept_entry(u, &today[..10]) {
        Ok(e) => e,
        Err(budget::AcceptRefusal::NotMeasured) => bail!(
            "{unit} has no current speed measurement — measure it first: {}",
            crate::hint(&ctx, &format!("perf run --unit {unit}"))
        ),
        Err(budget::AcceptRefusal::NotSlower) => {
            bail!("nothing to accept: {unit} is not slower than the C")
        }
    };
    let said = budget::accepted_words(&entry);
    b.accept(entry);
    let wrote = save_budget(&ctx, &path, &b)?;
    say(format!("perf: {said}"));
    out(format!("perf: {wrote}"));
    Ok(0)
}

/// The speed note of `unit` (docs/SPEED-BUDGET-DESIGN.md §4), written from
/// the stored rows without starting anything — the computer and the
/// compilers not checked, as `perf accept` judges currency — or the
/// refusal in words, with its way out. A results file that cannot be read
/// is an error.
pub(crate) fn speed_note(
    ctx: &TargetContext,
    unit: &str,
    earlier: &[harness_core::perf::note::FailedTry],
) -> Result<std::result::Result<String, String>> {
    use harness_core::perf::note;
    let mut stored = read_stored(ctx, false, false)?;
    if let Some(e) = stored.errors() {
        return Err(e.context(format!(
            "no speed note for {unit} while a results file cannot be read"
        )));
    }
    let program = stored.program_now();
    let empty = budget::UnitNow {
        id: unit,
        rows: Vec::new(),
        crate_now: None,
    };
    let u = program
        .units
        .iter()
        .find(|u| u.id == unit)
        .unwrap_or(&empty);
    // An input's size, read from its metadata alone (never through a link).
    let input_bytes = |rel: &str| -> Option<u64> {
        let meta = std::fs::symlink_metadata(ctx.root.join(rel)).ok()?;
        meta.file_type().is_file().then_some(meta.len())
    };
    Ok(
        note::speed_note(u, stored.workloads.as_ref(), &input_bytes, earlier)
            .map_err(|why| why.words(unit, ctx.tool.as_deref())),
    )
}

/// `state status`'s speed line (after "status: "): read from the stored
/// results without starting any process and without the computer or
/// compiler checks. `None` when there is nothing to say (no perf folder; no
/// budget, nothing raised or accepted). A results file that cannot be read
/// is said.
pub(crate) fn status_line(ctx: &TargetContext) -> Option<String> {
    let perf = ctx.ledger.join(harness_core::perf::PERF_DIR);
    std::fs::symlink_metadata(&perf).ok()?;
    let see = format!("see {}", crate::hint(ctx, "perf show"));
    let Ok(mut stored) = read_stored(ctx, false, false) else {
        return Some(format!("speed: the speed results cannot be read — {see}"));
    };
    let b = match stored.budget() {
        Ok(b) => b,
        Err(_) => {
            return Some(format!(
                "speed: the speed budget file cannot be read — {see}"
            ))
        }
    };
    if stored.errors().is_some() {
        return Some(format!(
            "speed: a speed results file cannot be read — {see}"
        ));
    }
    let a = budget::assess(&stored.program_now(), &b);
    let line = budget::status_line(&a, ctx.tool.as_deref())?;
    budget_event(&a, ctx.tool.as_deref());
    Some(line)
}
