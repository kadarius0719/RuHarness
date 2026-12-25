//! `harness project map` (docs/PROJECT-MAP-DESIGN.md §3.6, §3.8): map the
//! whole project — every folder's C files, their compiles and symbols, the
//! programs and the files each needs, the link checks — write
//! `migration/map/project-map.json` (`ruharness-project-map` v1) and show
//! it. Nothing becomes a tool until `harness project accept <id>`.
//!
//! The command takes the project lock (`migration/map/.lock`), and on a
//! folder-form project that target's ledger lock too (the map's folder sits
//! inside its ledger). The first map writes `migration/.gitignore`, never
//! over an existing one.
//!
//! Every string from the project is printed through
//! [`harness_core::text::safe_line`] (newlines and tabs too: a file name can
//! hold a newline, and the review gate must not be forged); `--json` events
//! carry them raw, escaped by [`report::event`].

use crate::{lock_ledger, out, report, require_sandbox};
use anyhow::{bail, Result};
use harness_core::adopt;
use harness_core::ledger::{Ledger, WriterLock, MIGRATION_DIR};
use harness_core::text::safe_line;
use harness_oracle::projectmap::evidence::CompileCommands;
use harness_oracle::projectmap::groups::{self, Group};
use harness_oracle::projectmap::mapfile::{
    self, ClosureRec, CompiledRec, DuplicateRec, LinkedRec, MadeByRec, MapFile, ProgramRec,
};
use harness_oracle::projectmap::{self, Compiled, FileFacts, FolderMap, MapOptions};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// `harness project map --target DIR`: map the whole project at `DIR` and
/// write its map. Exit 0 when the map was written in full (its closures may
/// still be incomplete: that is a fact in it); 1 refused or cut short (no C
/// found; a cap hit — the file facts are still written; no sandbox unless
/// allowed; a root that is or holds the home folder or the cargo or rustup
/// home; a ledger made elsewhere not adopted; the lock held).
///
/// With `flags` (`--flags`), the build statement `migration/map/config.toml`
/// is written first, from the example the map proposes with these flags,
/// then the project is mapped under it (a statement of that same shape is
/// replaced): refused, nothing written, when the
/// file states more than flags or a flag is outside the configuration's rules.
pub(crate) fn cmd_map(
    target: PathBuf,
    allow_unsandboxed: bool,
    configuration: Option<String>,
    flags: Option<String>,
    all: bool,
) -> Result<u8> {
    if !target.is_dir() {
        bail!(
            "{} is not a folder: point --target at a C project's folder",
            safe_line(&target.display().to_string())
        );
    }
    let root = target.canonicalize()?;
    // The folder may hold no harness.toml, so no `TargetContext::load` runs
    // the adoption check for this command: it runs here.
    adopt::check(&root)?;
    projectmap::refuse_root(&root)?;
    require_sandbox(allow_unsandboxed, "project map")?;
    // Before anything is written: a folder with no C is refused untouched.
    if !projectmap::holds_c(&root) {
        bail!(
            "no C files (.c or .h) were found in {}: point --target at a folder that holds a C \
             project",
            safe_line(&root.display().to_string())
        );
    }
    let had_migration = std::fs::symlink_metadata(root.join(MIGRATION_DIR)).is_ok();
    let result = map_locked(&root, configuration, flags.as_deref(), all);
    if result.is_err() && !had_migration {
        // A refusal leaves nothing this run created but what it wrote on
        // purpose (a map cut short at a limit keeps its file facts).
        undo_created(&root);
    }
    result
}

/// Remove `migration/map/.lock`, then `migration/map/` and `migration/`
/// when they hold nothing else: what a refused first run made.
fn undo_created(root: &Path) {
    let map_dir = root.join(harness_core::ledger::MAP_DIR);
    let only_lock = std::fs::read_dir(&map_dir)
        .map(|names| names.flatten().all(|e| e.file_name() == ".lock"))
        .unwrap_or(false);
    if only_lock {
        let _ = std::fs::remove_file(map_dir.join(".lock"));
        let _ = std::fs::remove_dir(&map_dir);
    }
    // Only when empty.
    let _ = std::fs::remove_dir(root.join(MIGRATION_DIR));
}

/// The map under the project lock (and a folder-form target's ledger
/// lock), written and shown: with `all`, every program and file; without,
/// the project's own tests, examples and benchmarks one line each.
fn map_locked(
    root: &Path,
    configuration: Option<String>,
    flags: Option<&str>,
    all: bool,
) -> Result<u8> {
    // The project lock, then a folder-form target's ledger lock (§3.7).
    let _project = WriterLock::acquire_project(root, "project map")?;
    let _ledger = if root.join("harness.toml").is_file() {
        Some(lock_ledger(&Ledger::new(root), "project map")?)
    } else {
        None
    };
    let Some(raw) = flags else {
        return map_under_lock(root, configuration, all);
    };
    let (wrote, before) = state_build(root, raw)?;
    let result = map_under_lock(root, configuration, all);
    if result.is_err() {
        // The statement goes with a map that did not finish: the next run
        // with --flags starts from where this one did (the statement it
        // replaced, if any, is put back).
        match before {
            Some(text) => {
                let _ = std::fs::write(&wrote, text);
            }
            None => {
                let _ = std::fs::remove_file(&wrote);
            }
        }
    }
    result
}

/// `--flags`: write the build statement the map proposes, with the words of
/// `raw` as its flags, after checking them by the configuration's own
/// rules. A statement of that same simple shape (only its flags its own)
/// is replaced; any other is refused, nothing written. Returns the file
/// written and the statement it replaced.
fn state_build(root: &Path, raw: &str) -> Result<(PathBuf, Option<Vec<u8>>)> {
    use projectmap::config::{self, CONFIG_FILE};
    use std::io::Write;
    let path = root.join(CONFIG_FILE);
    let from = config::example_from(&projectmap::build_files(root));
    let meta = std::fs::symlink_metadata(&path).ok();
    let exists = meta.is_some();
    // Only a plain file is replaced, never one reached through a link.
    let simple = meta.is_some_and(|m| m.file_type().is_file())
        && config::simple_statement_flags(root, from).is_some();
    if exists && !simple {
        bail!(
            "{CONFIG_FILE} already states how the project is built in more than flags, so \
             --flags writes nothing: change the flags there, or remove the file and run this \
             again"
        );
    }
    let words = projectmap::accept::flag_words(raw);
    config::check_flags(root, &words).map_err(|why| {
        anyhow::anyhow!("--flags: {why}; nothing was written and the project was not mapped")
    })?;
    let text = config::statement(from, &words);
    // The statement passes the file's own check before it is written.
    config::check_text(root, &text).map_err(|why| anyhow::anyhow!("--flags: {why}"))?;
    let before = if exists {
        Some(std::fs::read(&path)?)
    } else {
        None
    };
    let mut file = if exists {
        // A regular file of the simple shape (it was read as one above).
        std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&path)?
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?
    };
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    // The person's statement, never one that came with the project.
    harness_core::adopt::record_stated_config(root)?;
    let flags = if words.is_empty() {
        "no flags".to_string()
    } else {
        format!("flags {}", safe_line(&words.join(" ")))
    };
    out(format!(
        "project map: wrote {CONFIG_FILE} (configuration {}, {flags}); mapping under it",
        if from == "stated" { "plain" } else { from }
    ));
    Ok((path, before))
}

/// The map itself, the locks held.
fn map_under_lock(root: &Path, configuration: Option<String>, all: bool) -> Result<u8> {
    let options = MapOptions {
        configuration,
        ..MapOptions::default()
    };
    let mut map = projectmap::map_root(root, &options)?;
    if map.files.is_empty() {
        bail!(
            "no C files (.c or .h) were found in {}: point --target at a folder that holds a C \
             project",
            safe_line(&root.display().to_string())
        );
    }
    let analysis = mapfile::analyze(&mut map)?;
    let analysis = if map.closures_possible() {
        analysis
    } else {
        None
    };
    let (mut file, mut bytes) = mapfile::render_bounded(&mut map, analysis.as_ref())?;
    // What changed for each accepted tool, recorded in the file (§3.6): read
    // against the map this one replaces, before it is replaced.
    if map.limits_hit.is_empty() {
        let before = mapfile::previous(root);
        file.accepted_tools = mapfile::what_changed(&map, &file, before.as_ref());
        if !file.accepted_tools.is_empty() {
            bytes = mapfile::to_bytes(&file);
        }
    }
    let wrote_ignore = mapfile::write_gitignore(root)?;
    mapfile::write_bytes(root, &bytes)?;
    let json = report::mode() == report::Mode::Json;
    if let Some(hit) = map.limits_hit.first() {
        if json {
            for f in &map.files {
                report::event(&file_event(f));
            }
            show_build(&map, &file, true);
        }
        let because = match hit.limit {
            "files" | "depth" => "files past the limit were not visited",
            "symbols" => "files past the limit were not compiled",
            "budget" => {
                "the time ran out before every file was compiled and every program link-checked"
            }
            _ => "the whole map would have been larger",
        };
        bail!(
            "the map stopped at its {} limit of {}: {} holds the file facts only and no \
             programs, because {because}; map a smaller folder",
            hit.limit,
            hit.at,
            mapfile::MAP_FILE
        );
    }
    show(&map, &file, json, all);
    show_changes(&map, &file, json);
    // A folder-form ledger left behind by a harness.toml that is gone: no
    // command reads it while the project is mapped.
    if !root.join("harness.toml").exists() && Ledger::new(root).plan_path().is_file() {
        out(format!(
            "note: {MIGRATION_DIR}/ still holds the ledger of a folder-form target whose \
             harness.toml is gone (its plan and units); no command reads it while the project is \
             mapped: put that harness.toml back to use it, or move it away"
        ));
    }
    let mut wrote = mapfile::MAP_FILE.to_string();
    if wrote_ignore {
        wrote.push_str(&format!(" and {}", mapfile::GITIGNORE));
    }
    out(closing_line(root, &wrote, &file));
    Ok(0)
}

/// One accepted tool's record, as the `--json` stream carries it.
#[derive(Serialize)]
struct ToolChangedEvent<'a> {
    k: &'static str,
    id: &'a str,
    changed: &'a str,
    says: &'a str,
}

/// The "what changed" report (§3.6): each accepted tool's record, as the
/// map file holds it (`state status`, the cockpit and harness-mcp say the
/// same sentence); the tools whose harness.toml cannot be read; and, while
/// any tool exists, the programs not accepted as tools.
fn show_changes(map: &FolderMap, file: &MapFile, json: bool) {
    for c in &file.accepted_tools {
        if json {
            report::event(&ToolChangedEvent {
                k: "project-tool-changed",
                id: &c.id,
                changed: &c.changed,
                says: &c.says,
            });
        }
        // The record's own words say what changed: the line names the tool
        // once and gives them.
        out(format!(
            "accepted tool {}: {}",
            safe_line(&c.id),
            safe_line(&c.says)
        ));
    }
    for id in mapfile::unreadable_tools(&map.root) {
        out(format!(
            "accepted tool {}: its harness.toml could not be read, so nothing is compared",
            safe_line(&id)
        ));
    }
    let tools = harness_core::config::mapped_tools(&map.root);
    if !tools.is_empty() {
        let rest = mapfile::not_accepted(&map.root, file);
        if !rest.is_empty() {
            out(format!(
                "programs not accepted as tools: {}; accept one with `harness project accept \
                 <id>`",
                rest.iter()
                    .map(|(id, path)| format!("{} ({})", safe_line(id), safe_line(path)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
}

/// The closing sentence (§3.6): what was written, and the next step. While
/// the configuration is not stated, the next step is to state it — the
/// lines of `config.toml` shown, `ask --build` named — and `accept` is not
/// named; once stated, `harness project accept <id>`, with `ask` named only
/// when a choice is held.
fn closing_line(root: &Path, wrote: &str, file: &MapFile) -> String {
    let held: Vec<String> = {
        let mut sets: Vec<String> = file
            .closures
            .iter()
            .flat_map(|c| c.questions.iter().cloned())
            .collect();
        sets.sort_by_key(|s| mapfile::index_numbers(s));
        sets.dedup();
        sets
    };
    let libraries = file.libraries.len();
    let head = format!(
        "project map: wrote {wrote} ({} program(s), {libraries} librar{}; the project's own \
         files were not changed)",
        file.programs.len(),
        if libraries == 1 { "y" } else { "ies" },
    );
    let head = match missing_headers_line(file) {
        Some(first) => format!("{head}; {first}"),
        None => head,
    };
    let c = &file.configuration;
    if c.proposed {
        return format!(
            "{head}; next, state the configuration that came with the project: run `harness \
             project map --adopt` once (or write your own {}), then accept",
            projectmap::config::CONFIG_FILE
        );
    }
    if c.name == projectmap::config::GUESSED_NAME {
        // The example is the one the cockpit's "Write the build
        // configuration" starts from: one text for both.
        let example: String = projectmap::config::example(projectmap::config::example_from(
            &file.build_evidence.build_files,
        ))
        .lines()
        .map(|l| format!("  {l}\n"))
        .collect();
        // Nothing at all behind the guess, and a program links with no
        // settings: it can be accepted as it builds (`project accept`
        // states the build as adding none).
        let builds = builds_as_they_are(root, file);
        if let Some(first) = builds.first() {
            let (ids, which) = if builds.len() == 1 {
                (
                    format!("{first} links"),
                    format!("it as it builds with `harness project accept {first}`"),
                )
            } else {
                (
                    format!("{} programs (such as {first}) link", builds.len()),
                    "one as it builds with `harness project accept <id>`".to_string(),
                )
            };
            return format!(
                "{head}; nothing says how the project is built yet, and {ids} with no settings of \
                 the project's own: accept {which} (that states the build as adding no flags), \
                 or, if the project's build passes its own -D or -I flags, state them first in \
                 {}, for example\n{example}then run `harness project map` again (or have a model \
                 propose one: `harness project ask --build`)",
                projectmap::config::CONFIG_FILE
            );
        }
        return format!(
            "{head}; the configuration is a guess, so nothing can be accepted yet: next, state \
             the build in {}, for example\n{example}then run `harness project map` again (or \
             have a model propose one: `harness project ask --build`)",
            projectmap::config::CONFIG_FILE
        );
    }
    if c.source == "guessed" {
        return format!(
            "{head}; the configuration is still a guess (its files compile with different \
             flags, or a file is in no compile_commands.json entry): next, state one build in \
             {} and run `harness project map` again",
            projectmap::config::CONFIG_FILE
        );
    }
    let mut line = format!(
        "{head}; next, make a program or library a tool with `harness project accept <id>`"
    );
    if !held.is_empty() {
        line.push_str(&format!(
            "; the held choices ({}) are yours to make: name the file to keep with --keep \
             <set>=<index or path> (`harness project ask` advises)",
            held.join(", ")
        ));
    }
    line
}

/// The `main` programs `project accept` takes as they build
/// ([`projectmap::accept::as_it_builds`]): nothing states how the project at
/// `root` is built (no `config.toml` at all, the map's guess made with no
/// flags and nothing behind it) and the program's link check passed with no
/// choice held. In id order.
fn builds_as_they_are(root: &Path, file: &MapFile) -> Vec<String> {
    let c = &file.configuration;
    let bare = c.name == projectmap::config::GUESSED_NAME
        && c.source == "guessed"
        && c.from == harness_core::config::ConfigurationFrom::Stated
        && c.flags.is_empty()
        && !c.proposed
        && std::fs::symlink_metadata(root.join(projectmap::config::CONFIG_FILE)).is_err();
    if !bare {
        return Vec::new();
    }
    let mains: BTreeSet<&str> = file
        .programs
        .iter()
        .filter(|p| p.kind == "main")
        .map(|p| p.id.as_str())
        .collect();
    file.closures
        .iter()
        .filter(|c| {
            mains.contains(c.program.as_str())
                && c.questions.is_empty()
                && matches!(c.linked, Some(mapfile::LinkedRec::Ok(_)))
        })
        .map(|c| c.program.clone())
        .collect()
}

/// When a `main` file did not compile for a header that is nowhere in the
/// project: the sentence that comes before any other step — which headers
/// are missing (every one the compiles reported, then the ones a template
/// makes that no compile reached yet), what says the project's build makes
/// them, and the way out.
fn missing_headers_line(file: &MapFile) -> Option<String> {
    let not_in = |c: &CompiledRec| match c {
        CompiledRec::Failed {
            reason: "missing-header",
            header: Some(h),
            made_by_build,
            ..
        } if made_by_build.is_some() || !mapfile::header_in_project(file, h) => {
            Some((h.clone(), made_by_build.clone()))
        }
        _ => None,
    };
    let programs: BTreeSet<&str> = file
        .programs_not_compiled
        .iter()
        .map(String::as_str)
        .collect();
    let blocked: Vec<String> = file
        .files
        .iter()
        .filter(|f| programs.contains(f.path.as_str()))
        .filter(|f| f.compiled.as_ref().and_then(not_in).is_some())
        .map(|f| f.path.clone())
        .collect();
    if blocked.is_empty() {
        return None;
    }
    let mut headers: Vec<String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    for (h, m) in file
        .files
        .iter()
        .filter_map(|f| f.compiled.as_ref().and_then(not_in))
    {
        if !headers.contains(&h) {
            headers.push(h);
        }
        if let Some(m) = m.as_ref().map(made_by_words) {
            if !evidence.contains(&m) {
                evidence.push(m);
            }
        }
    }
    for b in &file.build_made_headers {
        if !headers.contains(&b.header) {
            headers.push(b.header.clone());
        }
        let m = made_by_words(&MadeByRec::Template(b.template.clone()));
        if !evidence.contains(&m) {
            evidence.push(m);
        }
    }
    let one = headers.len() == 1;
    let (is, them) = if one { ("is", "it") } else { ("are", "them") };
    let named = and_list(&headers.iter().map(|h| safe_line(h)).collect::<Vec<_>>());
    let makes = if evidence.is_empty() {
        format!(
            "the project's own build may make {them}, or {} to a library that is not on this \
             computer",
            if one { "it belongs" } else { "they belong" }
        )
    } else {
        format!(
            "the project's own build makes {them} ({})",
            evidence.join("; ")
        )
    };
    let shown: Vec<String> = blocked.iter().take(3).map(|p| safe_line(p)).collect();
    let programs = match blocked.len() {
        0..=3 => and_list(&shown),
        n => format!("{} and {} more programs", shown.join(", "), n - 3),
    };
    Some(format!(
        "{programs} did not compile: {named} {is} not in the project — {makes}; first, \
         make {them} by running the project's own build once and copying {them} into a folder of \
         the project (for example generated/), or write {them} by hand, then run `harness \
         project map` again"
    ))
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// ---------- the `--json` events ----------

/// One file, as the `--json` stream carries it.
#[derive(Serialize)]
struct FileEvent<'a> {
    k: &'static str,
    path: &'a str,
    kind: &'static str,
    compiled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    header: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    too_large: bool,
    include_dirs: &'a [String],
    ambiguous: Vec<AmbiguousEvent<'a>>,
    defined: usize,
    needed: usize,
    outside_includes: bool,
    #[serde(skip_serializing_if = "is_zero")]
    withheld: usize,
    #[serde(skip_serializing_if = "is_zero")]
    odd_names: usize,
}

#[derive(Serialize)]
struct AmbiguousEvent<'a> {
    header: &'a str,
    candidates: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    used: Option<&'a str>,
}

/// Whether a count is left out of an event.
pub(crate) fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn file_event(f: &FileFacts) -> FileEvent<'_> {
    let (reason, header, detail, at) = match &f.compiled {
        Some(Compiled::Failed {
            reason,
            header,
            detail,
            at,
        }) => (
            Some(reason.as_str()),
            header.as_deref().and_then(mapfile::clean_header),
            *detail,
            at.as_deref(),
        ),
        _ => (None, None, None, None),
    };
    FileEvent {
        k: "project-file",
        path: &f.path,
        kind: f.kind.as_str(),
        compiled: f.compiled == Some(Compiled::Ok),
        reason,
        header,
        detail,
        at,
        too_large: f.too_large,
        include_dirs: &f.include_dirs,
        ambiguous: f
            .ambiguous
            .iter()
            .map(|a| AmbiguousEvent {
                header: &a.header,
                candidates: &a.candidates,
                used: a.used.as_deref(),
            })
            .collect(),
        defined: f.defined.len(),
        needed: f.needed.len(),
        outside_includes: f.outside_includes,
        withheld: f.withheld_names,
        odd_names: f.odd_names,
    }
}

/// One program (§3.8).
#[derive(Serialize)]
struct ProgramEvent<'a> {
    k: &'static str,
    id: &'a str,
    path: &'a str,
    kind: &'static str,
    kind_guess: &'static str,
    files: &'a [String],
    outside: &'a [String],
    incomplete: bool,
    held: &'a [String],
}

/// One link check (§3.8): `ok`, or what was missing and doubled.
#[derive(Serialize)]
struct LinkEvent<'a> {
    k: &'static str,
    id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    doubled: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_checked: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_compiled: Option<&'a [String]>,
}

/// The configuration, the build evidence, as `--json` carries them.
#[derive(Serialize)]
struct BuildEvent<'a> {
    k: &'static str,
    configuration: &'a str,
    from: harness_core::config::ConfigurationFrom,
    source: &'static str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    proposed: bool,
    flags: &'a [String],
    system_headers: &'a [String],
    digest: &'a str,
    compile_commands: Option<&'a str>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    also_found: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    not_in_compile_commands: &'a [String],
    ignored_entries: usize,
    unfound_entries: &'a [String],
    build_files: &'a [String],
    flags_differ: Vec<&'a str>,
    ignored_flags: Vec<(&'a str, &'a str, usize)>,
    ignored_flag_count: usize,
    set_aside: Vec<(&'a str, &'static str, usize)>,
    limits_hit: Vec<&'static str>,
}

// ---------- the screen ----------

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items
            .iter()
            .map(|i| safe_line(i))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Most items a screen list names before "… and N more".
const MAX_LISTED: usize = 24;

/// `items` like [`list`], at most [`MAX_LISTED`] of them named, so one
/// line stays readable.
fn capped(items: &[String]) -> String {
    if items.len() <= MAX_LISTED {
        return list(items);
    }
    format!(
        "{} … and {} more",
        list(&items[..MAX_LISTED]),
        items.len() - MAX_LISTED
    )
}

/// A configuration's `from`, as `config.toml` spells it.
fn from_word(from: harness_core::config::ConfigurationFrom) -> &'static str {
    use harness_core::config::ConfigurationFrom as F;
    match from {
        F::Make => "make",
        F::Meson => "meson",
        F::Cmake => "cmake",
        F::CompileCommands => "compile_commands",
        F::Stated => "stated",
    }
}

/// The configuration line: its name, what it stands for, whose it is and
/// its flags, in words.
fn configuration_line(map: &FolderMap, file: &MapFile) -> String {
    let c = &file.configuration;
    let flags = if c.flags.is_empty() {
        "none".to_string()
    } else {
        list(&c.flags)
    };
    let from = from_word(c.from);
    let headers = if c.system_headers.is_empty() {
        String::new()
    } else {
        format!(", system headers {}", list(&c.system_headers))
    };
    if c.name == projectmap::config::GUESSED_NAME && !c.proposed {
        let what = if map.evidence.has_compile_commands() {
            "from compile_commands: each file compiles with its own entry's flags".to_string()
        } else {
            format!("flags {flags}")
        };
        return format!(
            "configuration: a guess (no {}), {what}; failed compiles are expected until that \
             file states the build",
            projectmap::config::CONFIG_FILE
        );
    }
    let name = safe_line(&c.name);
    if c.proposed {
        return format!(
            "configuration: {name}, from {from}, flags {flags}{headers}; it came with the \
             project, so it is proposed, not yours yet: run once with --adopt to state it, or \
             edit {}",
            projectmap::config::CONFIG_FILE
        );
    }
    let whose = match c.source {
        "compile_commands" => "read from compile_commands.json",
        "stated" => "stated in config.toml",
        _ if !map.evidence.has_compile_commands() => {
            "still a guess: no compile_commands.json was read"
        }
        _ => "still a guess: a file is listed with other flags, or not listed at all",
    };
    let optimization: Vec<&str> = c
        .flags
        .iter()
        .filter(|f| matches!(f.as_str(), "-O0" | "-O1" | "-O2" | "-O3"))
        .map(String::as_str)
        .collect();
    let recorded = if optimization.is_empty() {
        String::new()
    } else {
        format!(
            "; {} is recorded only, never applied (every compile keeps the harness's own)",
            optimization.join(" ")
        )
    };
    format!("configuration: {name}, from {from} ({whose}), flags {flags}{headers}{recorded}")
}

/// The configuration, what the build says and what was set aside.
fn show_build(map: &FolderMap, file: &MapFile, json: bool) {
    let c = &file.configuration;
    let ev = &map.evidence;
    let cc_path = match &ev.compile_commands {
        CompileCommands::Present { path } => Some(path.as_str()),
        _ => None,
    };
    if json {
        report::event(&BuildEvent {
            k: "project-build",
            configuration: &c.name,
            from: c.from,
            source: c.source,
            proposed: c.proposed,
            flags: &c.flags,
            system_headers: &c.system_headers,
            digest: &c.digest,
            compile_commands: cc_path,
            also_found: &ev.also_found,
            not_in_compile_commands: &ev.not_in_compile_commands,
            ignored_entries: ev.ignored_entries,
            unfound_entries: &ev.unfound_entries,
            build_files: &ev.build_files,
            flags_differ: ev.flags_differ.iter().map(|f| f.path.as_str()).collect(),
            ignored_flags: ev
                .ignored_flags
                .iter()
                .map(|f| (f.flag.as_str(), f.why.as_str(), f.count))
                .collect(),
            ignored_flag_count: ev.ignored_flag_count,
            set_aside: map
                .set_aside
                .iter()
                .map(|s| (s.folder.as_str(), s.lang, s.count))
                .collect(),
            limits_hit: map.limits_hit.iter().map(|h| h.limit).collect(),
        });
        return;
    }
    out(configuration_line(map, file));
    match &ev.compile_commands {
        CompileCommands::Absent => {}
        CompileCommands::Present { path } => out(format!(
            "  compile_commands.json read from {}: {} entries ignored, {} flags not used by the \
             map, {} files it names not found",
            safe_line(path),
            ev.ignored_entries,
            ev.ignored_flag_count,
            ev.unfound_entries.len()
        )),
        CompileCommands::Unreadable { path, why } => out(format!(
            "  compile_commands.json at {} not read: {}",
            safe_line(path),
            safe_line(why)
        )),
    }
    if !ev.also_found.is_empty() {
        out(format!(
            "  also found, not read (only the first is): {}",
            capped(&ev.also_found)
        ));
    }
    if !ev.ignored_flags.is_empty() {
        let named: Vec<String> = ev
            .ignored_flags
            .iter()
            .map(|f| format!("{} ({}×)", f.flag, f.count))
            .collect();
        out(format!(
            "  flags not used by the map (outside the flags it allows, docs/SCHEMAS.md): {}",
            capped(&named)
        ));
    }
    if !ev.not_in_compile_commands.is_empty() {
        out(format!(
            "  not in compile_commands.json, so compiled with the configuration's flags alone: {}",
            capped(&ev.not_in_compile_commands)
        ));
    }
    for f in &ev.flags_differ {
        out(format!(
            "  flags differ: {} is listed {} times with different flags",
            safe_line(&f.path),
            f.flags.len()
        ));
    }
    if !ev.build_files.is_empty() {
        out(format!("  build files: {}", list(&ev.build_files)));
    }
}

/// `files` grouped by folder: `./ a.c, b.h; lib/ x.c`.
fn by_folder(files: &[String]) -> String {
    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for f in files {
        let (folder, name) = f.rsplit_once('/').unwrap_or((".", f));
        groups.entry(folder).or_default().push(name);
    }
    groups
        .iter()
        .map(|(folder, names)| {
            format!(
                "{}/ {}",
                safe_line(folder),
                names
                    .iter()
                    .map(|n| safe_line(n))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Whether the place a compile stopped (`<path>:<line>`) is an `#error`
/// directive: the line is read to tell, never shown or kept.
fn is_error_directive(root: &Path, at: &str) -> bool {
    let Some((path, line)) = at.rsplit_once(':') else {
        return false;
    };
    let Ok(n) = line.parse::<usize>() else {
        return false;
    };
    let abs = root.join(path);
    let small = std::fs::symlink_metadata(&abs)
        .is_ok_and(|m| m.is_file() && m.len() <= projectmap::MAX_SOURCE_BYTES);
    if n == 0 || !small {
        return false;
    }
    let Ok(bytes) = std::fs::read(&abs) else {
        return false;
    };
    let Some(text) = bytes.split(|b| *b == b'\n').nth(n - 1) else {
        return false;
    };
    let text = String::from_utf8_lossy(text);
    text.trim_start()
        .strip_prefix('#')
        .is_some_and(|rest| rest.trim_start().starts_with("error"))
}

/// Where the project's own build is seen to make a header, in words:
/// "its own build makes it (src/CMakeLists.txt)" or "… (from x.h.in)".
fn made_by_words(m: &MadeByRec) -> String {
    match m {
        MadeByRec::Template(t) => format!("from {}", safe_line(t)),
        MadeByRec::NamedIn(f) => safe_line(f),
    }
}

/// Why a `.c` did not compile, in words.
fn not_compiled_words(root: &Path, file: &MapFile, c: &CompiledRec) -> String {
    let CompiledRec::Failed {
        reason,
        header,
        detail,
        at,
        made_by_build,
    } = c
    else {
        return "compiled".into();
    };
    let at_words = |a: &Option<String>| {
        a.as_deref()
            .map(|a| format!(" at {}", safe_line(a)))
            .unwrap_or_default()
    };
    match *reason {
        "missing-header" => {
            let lead = format!(
                "a header was not found{}{}",
                header
                    .as_deref()
                    .map(|h| format!(" ({})", safe_line(h)))
                    .unwrap_or_default(),
                at_words(at)
            );
            match (made_by_build, header) {
                (Some(m), _) => format!(
                    "{lead} — it is not in the project: its own build makes it ({})",
                    made_by_words(m)
                ),
                (None, Some(h)) if !mapfile::header_in_project(file, h) => format!(
                    "{lead} — it is not in the project: its own build may make it, or it \
                     belongs to a library that is not on this computer"
                ),
                _ => lead,
            }
        }
        "syntax" => match at {
            Some(a) if is_error_directive(root, a) => {
                format!("stopped at an #error directive{}", at_words(at))
            }
            _ => format!("a compile error{}", at_words(at)),
        },
        _ => format!(
            "the compile did not finish{}",
            detail.map(|d| format!(" ({d})")).unwrap_or_default()
        ),
    }
}

/// How a duplicate set stands for its program: settled, held, held without
/// any link tried (over the limit), none of its choices linking, or not
/// link-checked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SetState {
    Held,
    NotTried,
    NoneLinks,
    Open,
}

/// A held program whose choices the map never linked: more definers or
/// combinations than linking tries (`closure::MAX_DEFINERS`,
/// `MAX_CHOICES`). It is held with no link result and no set of it records
/// a choice that linked.
fn not_tried(c: &ClosureRec) -> bool {
    !c.questions.is_empty() && c.linked.is_none() && c.duplicates.iter().all(|d| d.links.is_empty())
}

fn duplicate_line(d: &DuplicateRec, state: SetState) -> String {
    let name = |index: &str| {
        d.definers
            .iter()
            .find(|x| x.index == index)
            .map(|x| format!("{} {}", x.index, safe_line(&x.path)))
            .unwrap_or_else(|| index.to_string())
    };
    let under = match d.under.as_slice() {
        [] => String::new(),
        [one] if d.choice.is_some() => format!(", reached because {one} is kept"),
        some => format!(", reached only when {} is kept", some.join(" or ")),
    };
    let what = format!("duplicate set {} ({}{under})", d.set, capped(&d.symbols));
    if let Some(choice) = &d.choice {
        return format!("{what}: settled by linking, keeps {}", name(&choice.keep));
    }
    let all: Vec<String> = d.definers.iter().map(|x| name(&x.index)).collect();
    match state {
        // The choice is the person's: no definer is suggested.
        SetState::Held => format!(
            "{what}: held, linking cannot tell {} apart, so the choice is yours",
            all.join(" from ")
        ),
        SetState::NotTried => format!(
            "{what}: held, the map did not link these choices (too many to try), so the choice \
             is yours: {}",
            all.join(", ")
        ),
        SetState::NoneLinks => format!(
            "{what}: neither choice links ({}); the link check below is the closest one",
            all.join(", ")
        ),
        SetState::Open => format!("{what}: {}", all.join(", ")),
    }
}

/// A runtime or compiler name (`__stack_chk_guard`, `__chkstk_darwin`,
/// `__stderrp`): reserved for the implementation, not the project's.
fn is_runtime_name(sym: &str) -> bool {
    sym.starts_with("__")
}

/// The outside symbols: the project's own first, the compiler's and
/// runtime's folded into a count.
fn outside_words(outside: &[String]) -> String {
    let (runtime, own): (Vec<String>, Vec<String>) =
        outside.iter().cloned().partition(|s| is_runtime_name(s));
    let mut s = capped(&own);
    if !runtime.is_empty() {
        let n = runtime.len();
        let names = if n == 1 { "name" } else { "names" };
        s = if own.is_empty() {
            format!("{n} compiler or runtime {names}")
        } else {
            format!("{s}, and {n} compiler or runtime {names}")
        };
    }
    s
}

fn linked_words(l: &Option<LinkedRec>) -> String {
    match l {
        None => "not link-checked".into(),
        Some(LinkedRec::Ok(_)) => "linked".into(),
        Some(LinkedRec::Failed {
            missing,
            doubled,
            not_checked,
            not_compiled,
        }) => {
            let mut s = "did not link".to_string();
            if !not_compiled.is_empty() {
                s.push_str(&format!(
                    "; a file did not compile for the link: {}",
                    capped(not_compiled)
                ));
            }
            if !missing.is_empty() {
                s.push_str(&format!("; missing {}", capped(missing)));
            }
            if !doubled.is_empty() {
                s.push_str(&format!("; defined twice {}", capped(doubled)));
            }
            if !not_checked.is_empty() {
                s.push_str(&format!(
                    "; not checked (the probe budget ran out): {}",
                    capped(not_checked)
                ));
            }
            if missing.is_empty()
                && doubled.is_empty()
                && not_compiled.is_empty()
                && not_checked.is_empty()
            {
                s.push_str(
                    ", for a reason the map does not read (the linker's own words are never kept)",
                );
            }
            s
        }
    }
}

fn incomplete_words(c: &ClosureRec) -> Vec<String> {
    c.incomplete_why
        .iter()
        .map(|i| {
            let path = i.path.as_deref().map(safe_line).unwrap_or_default();
            let syms = list(&i.symbols);
            match i.why {
                "pending" => format!("a duplicate set is still open ({syms})"),
                "may-be-defined-in" => {
                    format!("{path} did not compile and may define {syms}")
                }
                "unread" => format!("{path} could not be read and may define {syms}"),
                "unreadable-folder" => format!("the folder {path} could not be read"),
                other => format!("{other} {path}"),
            }
        })
        .collect()
}

/// One program with its closure.
/// A closure's files and every project file their includes reach (the
/// headers it compiles with, and the `.c` files those pull in).
fn program_text<'a>(c: &'a ClosureRec, file: &'a MapFile) -> BTreeSet<&'a str> {
    let includes: BTreeMap<&str, &[String]> = file
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.includes.as_slice()))
        .collect();
    let mut seen: BTreeSet<&str> = c.files.iter().map(String::as_str).collect();
    let mut todo: Vec<&str> = seen.iter().copied().collect();
    while let Some(f) = todo.pop() {
        for next in includes.get(f).copied().unwrap_or_default() {
            if seen.insert(next.as_str()) {
                todo.push(next.as_str());
            }
        }
    }
    seen
}

fn show_program(p: &ProgramRec, c: Option<&ClosureRec>, file: &MapFile) {
    let index = p
        .index
        .as_deref()
        .map(|i| format!("{i} "))
        .unwrap_or_default();
    out(format!(
        "  {index}{} — {} ({}; kind guess from its folder: {})",
        safe_line(&p.id),
        safe_line(&p.path),
        p.kind,
        p.kind_guess
    ));
    if p.kind == "driver" {
        out(format!(
            "      a fuzz driver serving {}: never linked alone, each fuzzer is linked with it",
            list(&p.serves)
        ));
        for f in &p.serves {
            let fuzzer = file.programs.iter().find(|q| &q.path == f);
            let linked = fuzzer
                .and_then(|q| file.closures.iter().find(|c| c.program == q.id))
                .map(|c| linked_words(&c.linked))
                .unwrap_or_else(|| "not link-checked".into());
            out(format!("      fuzzer {}: {linked}", safe_line(f)));
        }
        return;
    }
    let Some(c) = c else { return };
    out(format!("      files: {}", by_folder(&c.files)));
    let libs = projectmap::link::guess_libs(&c.outside, true, cfg!(target_vendor = "apple"));
    // Said only of an including file that is this program's own (one of
    // its files, or a header they include): a file outside it (zstd's
    // build/single_file_libs/zstd-in.c) is no concern of this program.
    let own = program_text(c, file);
    for t in &c.included_as_text {
        let by: Vec<String> =
            t.by.iter()
                .filter(|b| own.contains(b.as_str()))
                .cloned()
                .collect();
        if by.is_empty() {
            continue;
        }
        out(format!(
            "      {} is included as text by {}: it is compiled inside them, so it is no unit \
             of its own",
            safe_line(&t.file),
            capped(&by)
        ));
    }
    for t in &c.text_includers_left_out {
        out(format!(
            "      {} only includes {} as text: {} kept, it is left out",
            safe_line(&t.file),
            match t.includes.as_slice() {
                [one] => format!("this program's {}", safe_line(one)),
                many => format!("{} of this program's files", many.len()),
            },
            if t.includes.len() == 1 {
                "that file is"
            } else {
                "those files are"
            }
        ));
    }
    for s in &c.stand_ins_left_out {
        let names: Vec<String> = s.names.iter().map(|n| safe_line(n)).collect();
        let named = match names.len() {
            0..=3 => and_list(&names),
            n => format!("{} and {} more", names[..3].join(", "), n - 3),
        };
        let folder = match Group::of_path(&s.file) {
            Group::Examples => "an example folder",
            Group::Benchmarks => "a benchmark folder",
            _ => "a test folder",
        };
        out(format!(
            "      {} defines {named}, which the system provides: the system's {} used; the file \
             is in {folder} and is left out",
            safe_line(&s.file),
            if names.len() == 1 { "is" } else { "are" }
        ));
    }
    out(format!(
        "      outside symbols: {}; guessed libraries: {}",
        outside_words(&c.outside),
        if libs.is_empty() {
            "none".into()
        } else {
            libs.join(" ")
        }
    ));
    let link = if not_tried(c) {
        format!(
            "not linked: the map did not link these choices (too many to try) while {} is open",
            c.questions.join(", ")
        )
    } else if c.linked.is_none() && !c.questions.is_empty() {
        format!("not linked while {} is open", c.questions.join(", "))
    } else {
        linked_words(&c.linked)
    };
    out(format!("      link check: {link}"));
    if c.incomplete {
        out(format!(
            "      incomplete: {}",
            incomplete_words(c).join("; ")
        ));
    }
    for d in &c.duplicates {
        let state = if c.questions.contains(&d.set) && not_tried(c) {
            SetState::NotTried
        } else if c.questions.contains(&d.set) {
            SetState::Held
        } else if matches!(c.linked, Some(LinkedRec::Failed { .. })) {
            SetState::NoneLinks
        } else {
            SetState::Open
        };
        out(format!("      {}", duplicate_line(d, state)));
    }
    for s in &c.strong_over_weak {
        out(format!(
            "      {} is defined weakly in {} and strongly in {}: the strong one defines it, so \
             the closure holds it",
            safe_line(&s.sym),
            capped(&s.weak),
            capped(&s.strong)
        ));
    }
    for n in &c.needs_from {
        out(format!(
            "      needs {} from {}'s files",
            safe_line(&n.sym),
            safe_line(&n.program)
        ));
    }
    for x in &c.collisions {
        out(format!(
            "      {} is defined by {} (a collision)",
            safe_line(&x.sym),
            x.definers
                .iter()
                .map(|d| safe_line(d))
                .collect::<Vec<_>>()
                .join(" and ")
        ));
    }
    for a in &c.ambiguous_unsettled {
        out(format!(
            "      ambiguous include {}: {}; {}; settle it in migration/map/config.toml (-I or \
             system_headers)",
            safe_line(&a.header),
            list(&a.candidates),
            match &a.used {
                Some(u) => format!("the compile used {}", safe_line(u)),
                None => "none was used".into(),
            }
        ));
    }
    if !c.flags_differ.is_empty() {
        out(format!(
            "      flags differ between its files, so the configuration stays a guess: {}",
            c.flags_differ
                .iter()
                .map(|f| format!("{} [{}]", safe_line(&f.path), list(&f.flags)))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    if !file.build_evidence.build_files.is_empty() {
        out(format!(
            "      the project's build ({}) may link more than these files; the map never runs it",
            list(&file.build_evidence.build_files)
        ));
    }
}

/// The group a program's lines are in: by the map's guess.
fn program_group(p: &ProgramRec) -> Group {
    Group::of_word(p.kind_guess)
}

/// One folded group's line (`--all` not given): how many programs, where,
/// how they stand, its libraries; e.g. `tests: 43 programs under fuzzing/
/// and tests/ (20 linked, 2 did not link, 21 did not compile); list them
/// with --all`. `None` when the group holds nothing.
fn group_line(file: &MapFile, g: Group) -> Option<String> {
    let programs: Vec<&ProgramRec> = file
        .programs
        .iter()
        .filter(|p| program_group(p) == g)
        .collect();
    let not_compiled: Vec<&String> = file
        .programs_not_compiled
        .iter()
        .filter(|p| Group::of_path(p) == g)
        .collect();
    let libraries: Vec<&mapfile::LibraryRec> = file
        .libraries
        .iter()
        .filter(|l| l.files.first().is_some_and(|f| Group::of_path(f) == g))
        .collect();
    let n = programs.len() + not_compiled.len();
    if n + libraries.len() == 0 {
        return None;
    }
    let failed: BTreeSet<&str> = file
        .files
        .iter()
        .filter(|f| matches!(f.compiled, Some(CompiledRec::Failed { .. })))
        .map(|f| f.path.as_str())
        .collect();
    // Each program's state, in the words its own lines use.
    let (mut linked, mut held, mut not_linked, mut unchecked, mut fuzzers, mut drivers) =
        (0, 0, 0, 0, 0, 0);
    let mut did_not_compile = not_compiled.len();
    for p in &programs {
        let c = file.closures.iter().find(|c| c.program == p.id);
        match (p.kind, c) {
            ("fuzz", _) => fuzzers += 1,
            ("driver", _) => drivers += 1,
            (_, Some(c)) if c.files.iter().any(|f| failed.contains(f.as_str())) => {
                did_not_compile += 1
            }
            (_, Some(c)) if !c.questions.is_empty() => held += 1,
            (
                _,
                Some(ClosureRec {
                    linked: Some(LinkedRec::Ok(_)),
                    ..
                }),
            ) => linked += 1,
            (
                _,
                Some(ClosureRec {
                    linked: Some(LinkedRec::Failed { .. }),
                    ..
                }),
            ) => not_linked += 1,
            _ => unchecked += 1,
        }
    }
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let states: Vec<String> = [
        (linked, plural(linked, "linked", "linked")),
        (held, plural(held, "held on a choice", "held on a choice")),
        (
            not_linked,
            plural(not_linked, "did not link", "did not link"),
        ),
        (
            unchecked,
            plural(unchecked, "not link-checked", "not link-checked"),
        ),
        (
            did_not_compile,
            plural(did_not_compile, "did not compile", "did not compile"),
        ),
        (fuzzers, plural(fuzzers, "fuzzer", "fuzzers")),
        (drivers, plural(drivers, "fuzz driver", "fuzz drivers")),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(_, w)| w)
    .collect();
    let folders = groups::first_folders(
        programs
            .iter()
            .map(|p| p.path.as_str())
            .chain(not_compiled.iter().map(|p| p.as_str()))
            .chain(
                libraries
                    .iter()
                    .filter_map(|l| l.files.first().map(String::as_str)),
            ),
    );
    let folders = and_list(&folders.iter().map(|f| safe_line(f)).collect::<Vec<_>>());
    let libraries = plural(libraries.len(), "library", "libraries");
    let (what, them) = match (n, libraries.starts_with("0 ")) {
        (0, _) => (format!("{libraries} under {folders}"), "them"),
        (_, true) => (
            format!(
                "{} under {folders} ({})",
                plural(n, "program", "programs"),
                states.join(", ")
            ),
            if n == 1 { "it" } else { "them" },
        ),
        (_, false) => (
            format!(
                "{} under {folders} ({}) and {libraries}",
                plural(n, "program", "programs"),
                states.join(", ")
            ),
            "them",
        ),
    };
    let them = if what.starts_with("1 library") {
        "it"
    } else {
        them
    };
    Some(format!("{}: {what}; list {them} with --all", g.plural()))
}

/// The screen (§3.6, §3.8): events under `--json`, lines otherwise; the
/// lines of the programs in the project's test, example and benchmark
/// folders folded into one line per group unless `all`.
fn show(map: &FolderMap, file: &MapFile, json: bool, all: bool) {
    if json {
        for f in &map.files {
            report::event(&file_event(f));
        }
        show_build(map, file, true);
        let empty: Vec<String> = Vec::new();
        for p in &file.programs {
            let c = file.closures.iter().find(|c| c.program == p.id);
            report::event(&ProgramEvent {
                k: "project-program",
                id: &p.id,
                path: &p.path,
                kind: p.kind,
                kind_guess: p.kind_guess,
                files: c.map(|c| c.files.as_slice()).unwrap_or(&empty),
                outside: c.map(|c| c.outside.as_slice()).unwrap_or(&empty),
                incomplete: c.is_some_and(|c| c.incomplete),
                held: c.map(|c| c.questions.as_slice()).unwrap_or(&empty),
            });
            if let Some(linked) = c.and_then(|c| c.linked.as_ref()) {
                report::event(&match linked {
                    LinkedRec::Ok(_) => LinkEvent {
                        k: "project-link",
                        id: &p.id,
                        ok: Some(true),
                        missing: None,
                        doubled: None,
                        not_checked: None,
                        not_compiled: None,
                    },
                    LinkedRec::Failed {
                        missing,
                        doubled,
                        not_checked,
                        not_compiled,
                    } => LinkEvent {
                        k: "project-link",
                        id: &p.id,
                        ok: None,
                        missing: Some(missing),
                        doubled: Some(doubled),
                        not_checked: (!not_checked.is_empty()).then_some(not_checked.as_slice()),
                        not_compiled: (!not_compiled.is_empty()).then_some(not_compiled.as_slice()),
                    },
                });
            }
        }
        return;
    }
    out(format!(
        "project map of {}: compiled with {} ({}); the harness's own flags on every compile: {}",
        safe_line(&map.root.display().to_string()),
        safe_line(&map.toolchain.cc),
        safe_line(&map.toolchain.target),
        map.toolchain.cflags.join(" ")
    ));
    show_build(map, file, false);

    let fuzzers = file.programs.iter().filter(|p| p.kind == "fuzz").count();
    let drivers = file.programs.iter().filter(|p| p.kind == "driver").count();
    let mut kinds = Vec::new();
    if fuzzers > 0 {
        kinds.push(format!(
            "{fuzzers} fuzzer{}",
            if fuzzers == 1 { "" } else { "s" }
        ));
    }
    if drivers > 0 {
        kinds.push(format!(
            "{drivers} driver{}",
            if drivers == 1 { "" } else { "s" }
        ));
    }
    out(format!(
        "programs: {}{}",
        file.programs.len(),
        if kinds.is_empty() {
            String::new()
        } else {
            format!(" ({})", kinds.join(", "))
        }
    ));
    // A path whose lines are shown: every one with --all, else those
    // outside the project's test, example and benchmark folders.
    let shown_path = |path: &str| all || Group::of_path(path) == Group::Likely;
    // Shown in path order (a `main` program's index follows it).
    let mut programs: Vec<&ProgramRec> = file
        .programs
        .iter()
        .filter(|p| all || program_group(p) == Group::Likely)
        .collect();
    programs.sort_by(|a, b| a.path.cmp(&b.path));
    for p in programs {
        let c = file.closures.iter().find(|c| c.program == p.id);
        show_program(p, c, file);
    }
    if !all {
        for g in Group::FOLDED {
            if let Some(line) = group_line(file, g) {
                out(line);
            }
        }
    }
    if !file.programs.is_empty() {
        out(
            "what the link check proves: each linked program's files, with this configuration \
             and the guessed libraries, define every symbol it needs exactly once; it does not \
             prove the program is a tool rather than a test, that the right file was kept when \
             several link, that this is the configuration the project's own build uses, or that \
             the program runs"
                .into(),
        );
    }
    for s in &file.shared {
        out(format!(
            "shared file: {} (in {})",
            safe_line(&s.file),
            list(&s.programs)
        ));
    }
    for l in file
        .libraries
        .iter()
        .filter(|l| l.files.first().is_none_or(|f| shown_path(f)))
    {
        let needs = if l.needs_from_outside.is_empty() {
            String::new()
        } else {
            format!("; needs {}", list(&l.needs_from_outside))
        };
        out(format!(
            "library {}: {}{needs}",
            safe_line(&l.id),
            by_folder(&l.files)
        ));
        // A `.c` another file includes as text: warned before it is offered.
        for f in file.files.iter().filter(|f| l.files.contains(&f.path)) {
            if !f.included_by.is_empty() {
                out(format!(
                    "  warning: {} is included as text by {}: moving it to Rust leaves them \
                     compiling its C text, so it is no library of its own",
                    safe_line(&f.path),
                    capped(&f.included_by)
                ));
            }
        }
    }
    // A function defined only in the folded groups' files: counted, not
    // listed.
    let mut folded_duplicates = 0;
    for d in &file.between_program_duplicates {
        if !d.definers.iter().any(|f| shown_path(f)) {
            folded_duplicates += 1;
            continue;
        }
        out(format!(
            "defined in two programs' files that never meet (listed, never asked): {} in {}",
            safe_line(&d.sym),
            list(&d.definers)
        ));
    }
    if folded_duplicates > 0 {
        out(format!(
            "defined in two programs' files that never meet (listed, never asked): {} more \
             function{} defined only in test, example or benchmark folders; list {} with --all",
            folded_duplicates,
            if folded_duplicates == 1 { "" } else { "s" },
            if folded_duplicates == 1 { "it" } else { "them" }
        ));
    }
    for p in file.programs_not_compiled.iter().filter(|p| shown_path(p)) {
        out(format!("a program that did not compile: {}", safe_line(p)));
    }
    // Every `.c` no program, closure or library holds.
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    reached.extend(file.programs.iter().map(|p| p.path.as_str()));
    reached.extend(file.programs_not_compiled.iter().map(String::as_str));
    for c in &file.closures {
        reached.extend(c.files.iter().map(String::as_str));
        // A duplicate's definers are its program's alternatives.
        for d in &c.duplicates {
            reached.extend(d.definers.iter().map(|x| x.path.as_str()));
        }
    }
    for l in &file.libraries {
        reached.extend(l.files.iter().map(String::as_str));
    }
    let unreached: Vec<String> = file
        .files
        .iter()
        .filter(|f| f.kind == "c" && !reached.contains(f.path.as_str()))
        .map(|f| f.path.clone())
        .collect();
    if !unreached.is_empty() {
        out(format!(
            "unreached: {} .c file(s) in no program or library: {}",
            unreached.len(),
            list(&unreached)
        ));
    }
    let mut folded_failures = 0;
    for f in &file.files {
        if let Some(c @ CompiledRec::Failed { .. }) = &f.compiled {
            if !shown_path(&f.path) {
                folded_failures += 1;
                continue;
            }
            out(format!(
                "did not compile: {} — {}",
                safe_line(&f.path),
                not_compiled_words(&map.root, file, c)
            ));
        }
        if f.too_large {
            out(format!(
                "too large to read (over {} MiB): {}",
                projectmap::MAX_SOURCE_BYTES >> 20,
                safe_line(&f.path)
            ));
        }
        if f.outside_includes {
            out(format!(
                "read files outside the project, so its {} symbol names are withheld: {}",
                f.withheld_names,
                safe_line(&f.path)
            ));
        }
    }
    if folded_failures > 0 {
        out(format!(
            "did not compile: {folded_failures} more file{} in test, example or benchmark \
             folders; list {} with --all",
            if folded_failures == 1 { "" } else { "s" },
            if folded_failures == 1 { "it" } else { "them" }
        ));
    }
    let mut ambiguous: BTreeMap<(&str, &[String]), Option<&str>> = BTreeMap::new();
    for f in &file.files {
        for a in &f.ambiguous_includes {
            ambiguous
                .entry((a.header.as_str(), a.candidates.as_slice()))
                .or_insert(a.used.as_deref());
        }
    }
    for ((header, candidates), used) in &ambiguous {
        out(format!(
            "ambiguous include {}: {}{}",
            safe_line(header),
            list(candidates),
            used.map(|u| format!("; the compile used {}", safe_line(u)))
                .unwrap_or_default()
        ));
    }
    for s in &map.set_aside {
        out(format!(
            "set aside in {}: {} {} file(s), not read",
            safe_line(&s.folder),
            s.count,
            s.lang
        ));
    }
    for s in &map.skipped_folders {
        let count = format!(
            "{}{} C files",
            if s.complete { "" } else { "at least " },
            s.files
        );
        let why = if s.path == harness_core::ledger::MIGRATION_DIR {
            "the harness's own files".to_string()
        } else if s
            .path
            .rsplit('/')
            .next()
            .is_some_and(|n| n.starts_with('.'))
        {
            format!("a dot-folder, {count}")
        } else {
            count
        };
        out(format!("skipped folder: {} ({why})", safe_line(&s.path)));
    }
    for issue in &map.walk_issues {
        out(format!(
            "not walked: {} — {}",
            safe_line(&issue.path),
            safe_line(&issue.why)
        ));
    }
}
