//! The oracle sandbox (docs/SCHEMAS.md "Trust boundaries"): on macOS every
//! build and every run of target- or model-derived code is wrapped in
//! `/usr/bin/sandbox-exec` with a generated SBPL profile.
//!
//! Eight profiles, of two kinds. Four allow what they do not refuse; what
//! they all refuse beside their own is [`NO_STARTS_THROUGH_THE_SYSTEM`] and
//! [`PLAIN_REFUSALS`]:
//! - the **tool profile** ([`render_profile`]) for `cc`/`cargo`/`rustc`/`nm`:
//!   network denied, reads under the user's home denied except the target
//!   root, the Rust toolchain dirs and the harness's work folder (every tool
//!   child's working folder), writes confined to explicitly listed
//!   locations and temp;
//! - the **scorer build's profile** ([`render_scorer_build_profile`]) for the
//!   two builds of the benchmark's scorer, in which code of the crates it is
//!   made of runs: the tool profile with one temporary folder of the build's
//!   own in the place of the shared ones, and five lines more;
//! - the **map profile** ([`render_map_profile`], docs/PROJECT-MAP-DESIGN.md
//!   §3.9) for the project map's compiler: network denied, reads of
//!   `/Users`, `/Volumes`, `/private/tmp` and `/private/var/tmp` denied
//!   except the project root and one fresh folder, the cargo and rustup
//!   homes denied wherever they are, and writes only to that fresh folder;
//! - the **score profile** ([`render_score_profile`]) for the program that
//!   scores a benchmark case.
//!
//! Four refuse what they do not allow, on the same lists of acts
//! ([`ACTS_REFUSED`], [`ACTS_SHAPED`]):
//! - the **run profile** ([`render_run_profile`], M4 R1 run confinement) for a
//!   built test program: `exec` of nothing but the binary itself, no reads
//!   under any home folder, the mounted volumes, the shared and the person's
//!   temporary folders and the target root, except the binary, explicitly
//!   listed input files and the run's own fresh temp dir, and no writes but to
//!   that dir, `/dev/null` and the program's own output by its names in `/dev`.
//!   (It may read one thing more, there for the harness's own tests:
//!   [`TESTS_FOLDERS`].) A candidate can thereby no longer read an earlier
//!   run's output (e.g. the build dir's `drv_c.out`) and replay it;
//! - the **scenario profile** ([`render_scenario_profile`]) and the **perf
//!   profile** ([`render_perf_profile`]) for the whole program: the run
//!   profile's text ([`render_program_fence`]) without a second process, without
//!   its own faults sent to itself and without the folders of the harness's own
//!   tests, and with signals to and questions about itself alone ([`Job`]); in
//!   perf the launcher's second half may be started and read too;
//! - the **own-tests profile** ([`render_own_tests_profile`]) for a project's
//!   own test command, on a copy of the project.
//!
//! Profiles are rendered from canonical paths only; a path containing a
//! double quote or a backslash is rejected rather than escaped, so a hostile
//! directory name can never break out of an SBPL string literal.

use harness_core::error::Error;
use std::path::{Path, PathBuf};

/// Absolute path of the macOS sandbox wrapper.
pub(crate) const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// The sandbox mode this build of the oracle applies to child processes:
/// `"sandbox-exec"` when `/usr/bin/sandbox-exec` exists (macOS), otherwise
/// `"none"`. Recorded in every verdict as `sandbox: <mode>` in
/// `inputs.toolchain`; the CLI decides policy for `none`.
pub fn sandbox_mode() -> &'static str {
    if Path::new(SANDBOX_EXEC).exists() {
        "sandbox-exec"
    } else {
        "none"
    }
}

/// Host facts a profile is rendered against, all canonicalized.
#[derive(Debug, Clone)]
pub(crate) struct HostDirs {
    /// The user's home directory (reads beneath it are denied by default).
    pub home: PathBuf,
    /// `CARGO_HOME`, else `<home>/.cargo` — `None` when it does not exist.
    pub cargo_home: Option<PathBuf>,
    /// `RUSTUP_HOME`, else `<home>/.rustup` — `None` when it does not exist.
    pub rustup_home: Option<PathBuf>,
    /// `TMPDIR`, when set and existing.
    pub tmpdir: Option<PathBuf>,
    /// perf's launcher cache (docs/PERF-DESIGN.md §3.2): no profile may
    /// write under it (build note 5).
    pub perf_cache: PathBuf,
    /// The harness's work folder ([`work_root`]): every cargo, rustc and
    /// compiler child starts there. A read root of the toolchain profile;
    /// no profile may write it or any folder above it.
    pub work: PathBuf,
}

/// The harness's work folder under `home` (docs/PROJECT-MAP-DESIGN.md §3.7):
/// `~/Library/Caches/ruharness/work` on macOS (with `Library/Caches`
/// canonical when it exists), `~/.cache/ruharness/work` elsewhere. Tool
/// children start there, so a project's `.cargo/config.toml` and
/// `rust-toolchain.toml` (read from the working folder upward) are never
/// read.
pub(crate) fn work_root(home: &Path) -> PathBuf {
    let caches = if cfg!(target_os = "macos") {
        home.join("Library").join("Caches")
    } else {
        home.join(".cache")
    };
    caches
        .canonicalize()
        .unwrap_or(caches)
        .join("ruharness")
        .join("work")
}

/// perf's launcher cache root under `home`: `~/Library/Caches/ruharness/
/// perf`, with `Library/Caches` canonical when it exists.
pub(crate) fn perf_cache_root(home: &Path) -> PathBuf {
    let caches = home.join("Library").join("Caches");
    caches
        .canonicalize()
        .unwrap_or(caches)
        .join("ruharness")
        .join("perf")
}

/// A rule of the profiles that allow what they do not refuse, on reading what
/// `of` names (the filters, each with a space before it) and the same on a clone
/// of it: a file is cloned there only where it may be read. The two are written
/// together so that they read alike; [`PLAIN_REFUSALS`], after them, lets no
/// folder be cloned at all.
fn read_and_clone(rule: &str, of: &str) -> String {
    format!("({rule} file-read*{of})\n({rule} file-clone{of})\n")
}

/// The line every rendered profile ends its write rules with: nothing a
/// sandboxed child runs may write perf's launcher cache (build note 5), the
/// harness's work folder, or a folder between the work folder and the home
/// folder (a child that could move one could put a `.cargo/config.toml`
/// where cargo looks).
fn harness_dirs_tail(host: &HostDirs) -> Result<String, Error> {
    let mut out = format!(
        "(deny file-write* (subpath {}) (subpath {})",
        sbpl_string(&host.perf_cache)?,
        sbpl_string(&host.work)?
    );
    // Up to the home folder: no write rule reaches above it.
    for anc in host.work.ancestors().skip(1) {
        if anc.starts_with(&host.home) {
            out.push_str(&format!(" (literal {})", sbpl_string(anc)?));
        }
    }
    out.push_str(")\n");
    Ok(out)
}

impl HostDirs {
    /// Read `HOME`, `CARGO_HOME`, `RUSTUP_HOME` and `TMPDIR` from the process
    /// environment. Fails closed when `HOME` is unset or does not resolve: a
    /// profile that cannot name the home directory cannot protect it.
    pub(crate) fn from_env() -> Result<HostDirs, Error> {
        let home_raw = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| {
                Error::Invariant("sandbox: HOME is not set; cannot build a sandbox profile".into())
            })?;
        let home = home_raw
            .canonicalize()
            .map_err(|e| Error::io(&home_raw, e))?;
        let or_default = |key: &str, default: &str| -> Option<PathBuf> {
            let p = std::env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(default));
            p.canonicalize().ok()
        };
        Ok(HostDirs {
            perf_cache: perf_cache_root(&home),
            work: work_root(&home),
            cargo_home: or_default("CARGO_HOME", ".cargo"),
            rustup_home: or_default("RUSTUP_HOME", ".rustup"),
            tmpdir: std::env::var_os("TMPDIR")
                .filter(|v| !v.is_empty())
                .and_then(|v| PathBuf::from(v).canonicalize().ok()),
            home,
        })
    }
}

/// What one toolchain invocation (`cargo`, `rustc`, `cc`, `nm`) may touch. No
/// start with [`render_profile`]'s text is meant to run what was built
/// (docs/SCHEMAS.md lists the starts, and what could still run there). The build
/// scripts and the procedural macros of the crates the benchmark's scorer is
/// made of run in [`render_scorer_build_profile`]; the scorer in
/// [`render_score_profile`], a project's own tests in
/// [`render_own_tests_profile`], the rest in [`render_program_fence`].
#[derive(Debug, Clone)]
pub(crate) struct ProfileSpec<'a> {
    /// Host directories.
    pub host: &'a HostDirs,
    /// Canonical target root (always readable).
    pub target_root: &'a Path,
    /// Canonical directories the child may write beneath.
    pub write_dirs: &'a [PathBuf],
    /// Canonical single files the child may create or write.
    pub write_files: &'a [PathBuf],
}

/// Render the SBPL profile for `spec`. SBPL is last-match-wins, so each
/// `deny` is followed by the narrower `allow`s that carve exceptions from it.
pub(crate) fn render_profile(spec: &ProfileSpec<'_>) -> Result<String, Error> {
    tool_profile(spec, None)
}

/// The profile of a build of the benchmark's scorer: [`render_profile`]'s, but
/// that of the temporary folders it may write `own_tmp` alone, new for this
/// build and its `TMPDIR`, for code runs in it that is no tool's; and at the end
/// - no program that changes its user when it starts: such a process could not be
///   ended with the others of the build;
/// - no disk or folder put in the place of another: the launcher asks about two
///   folders by their paths ([`crate::held`]);
/// - no second name for a file that lies outside the folders it may write, under
///   which it could be written; macOS refused one without this line too, in the
///   one case that was tried;
/// - the home folder itself may not be read, also where the suite is that folder
///   or holds it: it is by that answer that the launcher tells a process of the
///   build from one in no confinement.
pub(crate) fn render_scorer_build_profile(
    spec: &ProfileSpec<'_>,
    own_tmp: &Path,
) -> Result<String, Error> {
    let mut out = tool_profile(spec, Some(own_tmp))?;
    let mut written = String::new();
    for dir in spec
        .write_dirs
        .iter()
        .map(PathBuf::as_path)
        .chain([own_tmp])
    {
        written.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
    }
    out.push_str(&format!(
        "(deny process-exec* (file-mode #o4000) (file-mode #o2000))\n\
         (deny file-mount file-unmount)\n\
         (deny file-link)\n(allow file-link{written})\n\
         (deny file-read-data (literal {}))\n",
        sbpl_string(&spec.host.home)?
    ));
    Ok(out)
}

/// The text of both: the temporary folder a child may write is `own_tmp`, or
/// the shared ones and the person's.
fn tool_profile(spec: &ProfileSpec<'_>, own_tmp: Option<&Path>) -> Result<String, Error> {
    let home = spec.host.home.as_path();
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n");
    out.push_str(&read_and_clone(
        "deny",
        &format!(" (subpath {})", sbpl_string(home)?),
    ));

    let mut read_roots: Vec<&Path> = vec![spec.target_root];
    // What a child may write it may read back: the harness's own folders
    // (a features map's random folder holds the probe header every compile
    // `-include`s) and the temp dir its compiler's own temp files go to —
    // under the home folder too (review: a TMPDIR there broke every build).
    // Only one the home denial hides and no read root holds already; never
    // a TMPDIR that is the home folder or holds it.
    let tmp = own_tmp.or(spec.host.tmpdir.as_deref());
    let tmp = tmp.filter(|t| !home.starts_with(t));
    for dir in spec.write_dirs.iter().map(PathBuf::as_path).chain(tmp) {
        if dir.starts_with(home) && !read_roots.iter().any(|r| dir.starts_with(r)) {
            read_roots.push(dir);
        }
    }
    // The work folder is every tool child's working folder (cargo
    // canonicalizes it), so it is read like the toolchain's own.
    if !read_roots.iter().any(|r| spec.host.work.starts_with(r)) {
        read_roots.push(&spec.host.work);
    }
    read_roots.extend(spec.host.cargo_home.as_deref());
    read_roots.extend(spec.host.rustup_home.as_deref());

    // Narrow exception 1 (found empirically): cargo and the rustup proxy
    // canonicalize the manifest/cwd paths, which lstat()s every ancestor
    // directory. With the home subtree denied that fails with EPERM
    // ("could not parse/generate dep info"), so allow METADATA ONLY — no
    // directory listing, no file contents — on the ancestors of the
    // readable roots that lie inside the home directory.
    let mut ancestors: Vec<PathBuf> = Vec::new();
    for root in &read_roots {
        for anc in root.ancestors().skip(1) {
            if anc.starts_with(home) && !ancestors.iter().any(|a| a == anc) {
                ancestors.push(anc.to_path_buf());
            }
        }
    }
    ancestors.sort();
    if !ancestors.is_empty() {
        out.push_str("(allow file-read-metadata");
        for anc in &ancestors {
            out.push_str(&format!(" (literal {})", sbpl_string(anc)?));
        }
        out.push_str(")\n");
    }

    // No exception for an ancestor `rust-toolchain(.toml)`: every tool
    // child starts in the work folder with `RUSTUP_TOOLCHAIN` pinned
    // (exec.rs, `tool_env`), so rustup never looks for one.

    let mut open = String::new();
    for root in &read_roots {
        open.push_str(&format!(" (subpath {})", sbpl_string(root)?));
    }
    out.push_str(&read_and_clone("allow", &open));
    if let Some(cargo_home) = &spec.host.cargo_home {
        // CARGO_HOME is readable for the toolchain's sake, but registry
        // tokens live there too. An offline, dependency-free build never
        // needs them, and target-controlled build steps (a hostile
        // `.cargo/config.toml` wrapper, a build script) must not see them.
        let mut closed = String::new();
        for name in ["credentials.toml", "credentials"] {
            closed.push_str(&format!(
                " (literal {})",
                sbpl_string(&cargo_home.join(name))?
            ));
        }
        out.push_str(&read_and_clone("deny", &closed));
    }

    out.push_str("(deny file-write* (subpath \"/\"))\n(allow file-write*");
    for dir in spec.write_dirs {
        out.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
    }
    for file in spec.write_files {
        out.push_str(&format!(" (literal {})", sbpl_string(file)?));
    }
    // Temp dirs (canonical spellings: /tmp and /var are symlinks into
    // /private on macOS) and the two device nodes toolchains write to.
    if own_tmp.is_none() {
        out.push_str(" (subpath \"/private/tmp\") (subpath \"/private/var/folders\")");
    }
    if let Some(tmp) = own_tmp.or(spec.host.tmpdir.as_deref()) {
        out.push_str(&format!(" (subpath {})", sbpl_string(tmp)?));
    }
    out.push_str(" (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))\n");
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
    out.push_str(PLAIN_REFUSALS);
    Ok(out)
}

/// The places the map profile denies reading, whole, wherever the project
/// lies: every person's home folder and `/Users/Shared`, mounted volumes,
/// and the shared temporary folders (`/tmp` is a link to the first;
/// `/private/var/tmp` is world-writable and kept across restarts).
const MAP_DENIED_READS: [&str; 4] = ["/Users", "/Volumes", "/private/tmp", "/private/var/tmp"];

/// What the project map's compiler may touch (docs/PROJECT-MAP-DESIGN.md
/// §3.9).
#[derive(Debug, Clone)]
pub(crate) struct MapSpec<'a> {
    /// Host directories.
    pub host: &'a HostDirs,
    /// Canonical project root: readable, never writable.
    pub project_root: &'a Path,
    /// The map's fresh, canonical folder: the only writable place (its
    /// objects and dependency lists; `TMPDIR` points at it).
    pub fresh: &'a Path,
}

/// The map profile, its own renderer (the tool profile always adds the
/// temporary folders to its writable list): network denied; reads of
/// `/Users`, `/Volumes`, `/private/tmp`, `/private/var/tmp` and the home
/// folder denied except the project root, the fresh folder and the work
/// folder (the compiler's working folder, empty), with metadata only on
/// the folders above them;
/// `/private/var/folders` stays readable (the system's per-user caches);
/// the cargo and rustup homes denied wherever they are (a custom
/// `CARGO_HOME` holds credentials; `cc` needs neither); writes only to the
/// fresh folder and two device nodes; nothing started through the system.
pub(crate) fn render_map_profile(spec: &MapSpec<'_>) -> Result<String, Error> {
    let home = spec.host.home.as_path();
    let mut denied: Vec<&Path> = MAP_DENIED_READS.iter().map(Path::new).collect();
    if !denied.iter().any(|d| home.starts_with(d)) {
        denied.push(home);
    }
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n");
    let mut closed = String::new();
    for dir in &denied {
        closed.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
    }
    out.push_str(&read_and_clone("deny", &closed));

    let read_roots: [&Path; 3] = [spec.project_root, spec.fresh, &spec.host.work];
    let mut ancestors: Vec<&Path> = Vec::new();
    for root in read_roots {
        for anc in root.ancestors().skip(1) {
            if denied.iter().any(|d| anc.starts_with(d)) && !ancestors.contains(&anc) {
                ancestors.push(anc);
            }
        }
    }
    ancestors.sort();
    if !ancestors.is_empty() {
        out.push_str("(allow file-read-metadata");
        for anc in &ancestors {
            out.push_str(&format!(" (literal {})", sbpl_string(anc)?));
        }
        out.push_str(")\n");
    }
    let mut open = String::new();
    for root in read_roots {
        open.push_str(&format!(" (subpath {})", sbpl_string(root)?));
    }
    out.push_str(&read_and_clone("allow", &open));
    let homes: Vec<&Path> = [&spec.host.cargo_home, &spec.host.rustup_home]
        .into_iter()
        .flatten()
        .map(PathBuf::as_path)
        .collect();
    if !homes.is_empty() {
        let mut closed = String::new();
        for dir in homes {
            closed.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
        }
        out.push_str(&read_and_clone("deny", &closed));
    }
    out.push_str(&format!(
        "(deny file-write* (subpath \"/\"))\n(allow file-write* (subpath {}) \
         (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))\n",
        sbpl_string(spec.fresh)?
    ));
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
    out.push_str(PLAIN_REFUSALS);
    Ok(out)
}

/// What one run of a built binary may touch (R1 run confinement).
#[derive(Debug, Clone)]
pub(crate) struct RunSpec<'a> {
    /// Host directories (the home directory is denied).
    pub host: &'a HostDirs,
    /// Canonical target root (denied, wherever it lives).
    pub target_root: &'a Path,
    /// Canonical path of the binary: the only program the run may `exec`,
    /// and readable (the loader maps it).
    pub bin: &'a Path,
    /// Canonical input files the run may read (a whole-program sample).
    pub read_files: &'a [PathBuf],
    /// The fresh, canonical per-run temp dir: the only place in which files
    /// may be written.
    pub tmpdir: &'a Path,
}

/// The run profile: what a built test program runs in ([`render_program_fence`]).
pub(crate) fn render_run_profile(spec: &RunSpec<'_>) -> Result<String, Error> {
    render_program_fence(&ProgramFence {
        host: spec.host,
        target_root: spec.target_root,
        programs: &[spec.bin],
        read_files: spec.read_files,
        tmpdir: spec.tmpdir,
        job: Job::Test,
    })
}

/// What a run of one program is for: where the profiles made of the one fence
/// ([`render_program_fence`]) differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    /// A built test program, with the C or the Rust of a piece in it. It may
    /// make a second process, and signal and wait for what it made; and it may
    /// have its own faults sent to itself, for the boundary check says of a
    /// Rust piece that did so that it "tampered with the guard": where it could
    /// not, nothing would be there to be seen, and a verdict would change
    /// (`tests/boundary.rs`, "each integrity check catches its own tamper").
    Test,
    /// A whole program in one of the person's features, or beside the C on one
    /// of their files: the C's or the one with the Rust in it, both in the same
    /// fence. One process, which signals only itself: what outlived a run could
    /// disturb the next.
    Whole,
    /// The same program while its speed is measured, started by the launcher's
    /// second half (`perfgo.c`), which the run may start and read as well. A
    /// fork ends it on the spot: what a second process costs is in no figure.
    Measured,
}

impl Job {
    /// The rules only this job has, a line each; and the processes it may signal
    /// and ask about.
    fn rules(self) -> (&'static str, &'static str) {
        match self {
            Job::Test => (
                "(allow process-fork)\n(allow mach-task-exception-port-set (target self))",
                "same-sandbox",
            ),
            Job::Whole => ("(deny process-fork)", "self"),
            Job::Measured => ("(deny process-fork (with send-signal SIGKILL))", "self"),
        }
    }
}

/// How the folders begin, beside a run's own, in which the harness's own tests
/// lay what they tell a run (`Turns` of `tests/common/mod.rs`): one is to wait
/// for ever, as on a busy machine, the next to go on. A test program may read
/// there, by this rule and for those tests (`sanitizers_rust`, `mini_target`,
/// `program_main`, `validate_driver`; of the command `threads` and
/// `memory_checker`; of the MCP server `e2e`): Rust under test has no other door they could knock at.
/// Nothing but those tests makes a folder of this name.
const TESTS_FOLDERS: &str = "ruharness-turns-";

/// What one run of one program under test may touch: all in which the profiles
/// made of it differ.
struct ProgramFence<'a> {
    host: &'a HostDirs,
    /// Not the run's to read, wherever it lies.
    target_root: &'a Path,
    /// The only programs it may start, which it may read too.
    programs: &'a [&'a Path],
    /// The files it may read beside its own folder's.
    read_files: &'a [PathBuf],
    /// Its own folder: the only place in which it may write files.
    tmpdir: &'a Path,
    job: Job,
}

/// The confinement of one program under test: everything macOS can refuse is
/// refused, on the lists of the own-tests profile ([`ACTS_REFUSED`],
/// [`ACTS_SHAPED`], [`folders_fenced`], [`fence_tail`]; how such a text is read
/// is said at [`render_own_tests_profile`]). The rule it keeps: a program built
/// from the project can do nothing to what lies outside its run, and learn
/// nothing of it but what is said here.
///
/// Allowed, and what fails without it. A line is one of `sandbox/works.c`; each
/// act was taken out alone on macOS 27.0.1:
/// - `process-exec*` of the programs given: the run itself; what a job may do
///   beside is at [`Job`]: "forks", "ends its child";
/// - `file-read*` (data and metadata) but for the folders fenced: every
///   program, for the system's libraries; "time zone", "locale", "devices". Of
///   the folders above its own their metadata: "folders above";
/// - `file-test-existence` in the same shape: "not there" (fenced by a file's
///   other names too, as an own-tests run's is);
/// - `file-map-executable` in the shape of `file-read*`: a program linked with
///   a library that is not the system's (`/opt/homebrew`), or a memory
///   checker's; "a library given", "a library of its own folder";
/// - `file-write*`, `file-link` and `file-lock` in its own folder: "files",
///   "names", "locks". Beside it only `/dev/null` may be written ("devices")
///   and, for `file-write-data` alone, what the program has open already, by the
///   names macOS has for that: `/dev/stdout`, `/dev/stderr` and what is under
///   `/dev/fd` ("its own output by name", for `-o /dev/stdout`). Such a name
///   stands for whatever file is open under the number, so no other change is
///   allowed by it: not the mode, the times or the owner of a file outside that
///   the program has open for reading. (With `file-write*` allowed there macOS
///   27.0.1 refused those too, by the file behind the name: tried by hand);
/// - `file-clone` and `file-read-xattr` of what it may read, in the shape of
///   `file-read*`: "copies", "a copy over a file", "a system file copied",
///   "input copied", "attributes". Rust's `std::fs::copy` makes a clone first,
///   and where that is not permitted Rust reads and writes nothing instead: it
///   gives the error back. In this fence no clone was made with either of the
///   two acts taken out. (What macOS asks when a file is cloned is not known in
///   full: docs/SCHEMAS.md, "Left open in the three", says what was seen.)
///   A clone keeps a file's flags too, so one
///   of a locked file stays behind in the run's folder. A folder is cloned only
///   inside its own ("a folder of its own cloned"): macOS asks about the folder
///   named and not about what is in it, so a clone of one that holds a folder
///   fenced brings that one with it, to be read in the copy. Seen by the test
///   `a_clone_of_the_folder_above_brings_the_closed_one`, which builds the case
///   under the score profile with the refusal taken out; not tried in run,
///   scenario and perf, where every place a test may write is fenced whole, nor
///   on any folder of the person's;
/// - `fs-info`: "the disk's facts"; `system-fcntl`, `syscall-unix`,
///   `syscall-mach`, `syscall-mig` but for the numbers refused: no program
///   starts without; `system-mac-syscall`: a memory checker's build;
/// - `sysctl-read` but for other programs' arguments: "system facts";
/// - `signal`, `system-sched`, `process-info-pidinfo` and `process-info-rusage`
///   of itself (the first and the third of its own forks, where it may make
///   any): "signals to itself", "own priority", "own program", "own use", and
///   "ends its child", "its child's path and facts";
/// - `ipc-posix-sem-*`: "a named semaphore", the only one C has on macOS for
///   its threads (`sem_init` is not there). It reaches other programs' too, by
///   their names;
/// - one service of the system, `com.apple.system.opendirectoryd.libinfo`
///   (`mach-lookup`, and `mach-derive-port`, with which macOS 27 hands it out):
///   "own account", for C's `getpwuid` asks there. It answers with an account's
///   whole record: the login name, the full name, the home folder's path, the
///   groups. On a computer joined to a company's directory a question may go
///   on to that directory's server.
///
/// Held against the own-tests profile's text, rule by rule. Beyond it:
/// - this service; `process-info-rusage` of itself; `file-read-xattr` of what it
///   may read;
/// - a clone of any file it may read (not of a folder), outside its own folder
///   too;
/// - the programs and files it is given, to read, ask about, map and clone where
///   they lie, in a folder fenced too (an own-tests run has its program in its
///   own folder);
/// - its own folder whole, itself included, to write and link in (there three
///   folders inside the run's);
/// - of a test program, its own faults and the folders of the harness's own
///   tests ([`TESTS_FOLDERS`]).
///
/// Less than it:
/// - every program but those given;
/// - for a whole program and a measured one a second process, and signals to and
///   questions about any process but itself; for all three the priority of any
///   but itself;
/// - `process-codesigning` and `process-info-codesignature`;
/// - writing to `/dev/zero` and `/dev/dtracehelper`;
/// - the files of macOS's `diff` in `/private/tmp`, and the metadata of that
///   folder and whether it is there;
/// - whether `/System/Volumes/Data` itself is there;
/// - for a `TMPDIR` in the home folder, the metadata of the folders above the
///   run's from the home folder down, and whether they are there.
///
/// The line that refuses writing to the harness's own folders
/// ([`harness_dirs_tail`]) stands in this text alone; the own-tests text has no
/// line that opens them.
fn render_program_fence(fence: &ProgramFence<'_>) -> Result<String, Error> {
    let tmp = sbpl_string(fence.tmpdir)?;
    let fenced = folders_fenced(fence.host, fence.target_root)?;
    let (mut programs, mut given) = (String::new(), String::new());
    for program in fence.programs {
        programs.push_str(&format!(" (literal {})", sbpl_string(program)?));
    }
    for file in fence.read_files {
        given.push_str(&format!(" (literal {})", sbpl_string(file)?));
    }
    // The folders above its own, never one of the home folder (for a `TMPDIR`
    // there). A rule with nothing named would be a rule for everything: the
    // first folder is always named.
    let mut above = String::from(" (literal \"/\")");
    for dir in fence.tmpdir.ancestors().skip(1) {
        if dir != Path::new("/") && !dir.starts_with(&fence.host.home) {
            above.push_str(&format!(" (literal {})", sbpl_string(dir)?));
        }
    }
    // What it may read, clone and ask about of the folders fenced.
    let readable = format!("{programs}{given} (subpath {tmp})");
    let told = match (fence.job, fence.tmpdir.parent()) {
        (Job::Test, Some(beside)) => format!(
            "(allow file-read* file-test-existence (prefix {}))\n",
            sbpl_string(&beside.join(TESTS_FOLDERS))?
        ),
        _ => String::new(),
    };
    let (rules, whose) = fence.job.rules();
    let tail = fence_tail(whose, "process-info-pidinfo");
    let harness_dirs = harness_dirs_tail(fence.host)?;
    Ok(format!(
        r#"(version 1)
(deny default)
(deny {ACTS_REFUSED})
(deny {ACTS_SHAPED})
(deny {PROGRAM_REFUSED})
(allow {PROGRAM_ALLOWED})
{rules}
(allow mach-lookup mach-derive-port (global-name "com.apple.system.opendirectoryd.libinfo"))
(allow process-info-rusage system-sched (target self))
(allow file-lock (subpath {tmp}))
(allow file-read-xattr)
(deny file-read-xattr{fenced})
(allow file-read-xattr{readable})
(allow file-read*)
(allow file-test-existence)
(deny file-test-existence{fenced})
(allow file-test-existence{readable}{above})
(deny file-test-existence (subpath "/System/Volumes/Data") (subpath "/.vol"))
(allow file-map-executable)
(deny file-map-executable{fenced})
(allow file-map-executable{readable})
(deny network*)
(deny file-read*{fenced})
(allow file-read-metadata{above})
(allow file-read*{readable})
{told}(deny process-exec*)
(allow process-exec*{programs})
(allow file-clone)
(deny file-clone{fenced})
(allow file-clone{readable})
(deny file-clone (vnode-type DIRECTORY))
(allow file-clone (subpath {tmp}))
(deny file-link)
(allow file-link (subpath {tmp}))
(deny file-write* (subpath "/"))
(allow file-write* (subpath {tmp}) (literal "/dev/null"))
(allow file-write-data (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
{harness_dirs}{tail}"#
    ))
}

/// The acts a program may do as they are; [`render_program_fence`] says why
/// each is here.
const PROGRAM_ALLOWED: &str = "\
     fs-info ipc-posix-sem-create ipc-posix-sem-open ipc-posix-sem-post \
     ipc-posix-sem-unlink ipc-posix-sem-wait syscall-mach syscall-mig syscall-unix \
     sysctl-read system-fcntl system-mac-syscall";

/// What a project's own tests may do as it is and one program may not: no line
/// of what a program must be able to do needs it.
const PROGRAM_REFUSED: &str = "process-codesigning";

/// The benchmark scorer's profile, for the corpus's own runner
/// ([`crate::bench`]) and no other program: the one confinement of a program
/// under test that still allows what it does not refuse. It is what the run
/// profile was before that was turned. The runner starts itself a second time
/// and the two talk through a service it registers with the system (the crates
/// `procspawn` and `ipc-channel` of `heldout/Cargo.lock`); what that takes of
/// macOS can only be seen by running it, and it cannot be built from the
/// repository alone: `procspawn` is there (`heldout/tools/cando2/procspawn`),
/// `ipc-channel` and the rest are fetched once by hand (`.scorer-vendor`).
/// - `exec` of anything but the runner is denied;
/// - reads under the home folder and under the target root are denied, except
///   the runner, the listed files and its own temp dir;
/// - writes are denied everywhere but that temp dir and two device nodes.
pub(crate) fn render_score_profile(spec: &RunSpec<'_>) -> Result<String, Error> {
    let bin = sbpl_string(spec.bin)?;
    let tmp = sbpl_string(spec.tmpdir)?;
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n");
    out.push_str("(deny process-exec*)\n");
    out.push_str(&format!("(allow process-exec (literal {bin}))\n"));
    out.push_str(&read_and_clone(
        "deny",
        &format!(
            " (subpath {}) (subpath {})",
            sbpl_string(&spec.host.home)?,
            sbpl_string(spec.target_root)?
        ),
    ));
    let mut open = format!(" (literal {bin})");
    for file in spec.read_files {
        open.push_str(&format!(" (literal {})", sbpl_string(file)?));
    }
    open.push_str(&format!(" (subpath {tmp})"));
    out.push_str(&read_and_clone("allow", &open));
    out.push_str(&format!(
        "(deny file-write* (subpath \"/\"))\n(allow file-write* (subpath {tmp}) \
         (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))\n"
    ));
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
    out.push_str(PLAIN_REFUSALS);
    Ok(out)
}

/// What one perf run may touch (docs/PERF-DESIGN.md §3.4).
#[derive(Debug, Clone)]
pub(crate) struct PerfSpec<'a> {
    /// Host directories (the home directory is denied).
    pub host: &'a HostDirs,
    /// Canonical target root (denied, wherever it lives).
    pub target_root: &'a Path,
    /// Canonical path of the side's program.
    pub bin: &'a Path,
    /// Canonical path of perfgo, in the launcher cache.
    pub perfgo: &'a Path,
    /// The run's fresh, canonical temp dir: the only place in which files may
    /// be written.
    pub tmpdir: &'a Path,
}

/// The perf profile (§3.4; [`render_program_fence`]): the scenario profile with
/// `exec` and reads of exactly perfgo and the side's program, and a fork killed
/// on trying. A given input is a copy in the run's temp dir.
pub(crate) fn render_perf_profile(spec: &PerfSpec<'_>) -> Result<String, Error> {
    render_program_fence(&ProgramFence {
        host: spec.host,
        target_root: spec.target_root,
        programs: &[spec.bin, spec.perfgo],
        read_files: &[],
        tmpdir: spec.tmpdir,
        job: Job::Measured,
    })
}

/// What stops a sandboxed program from having the system start a program
/// for it — started by launchd, outside the sandbox and the program's group,
/// so it would outlive the run with the person's own rights: opening an app,
/// a document or a web address (LaunchServices), sending Apple events, and
/// submitting a launchd job are denied, and so is reaching the services
/// that do them (LaunchServices and Core Services, the Apple event server,
/// login items and helper registration). A plain C or Rust program uses
/// none of them; other same-user services stay reachable (named in
/// SCHEMAS). The profiles that allow what they do not refuse end with it.
pub(crate) const NO_STARTS_THROUGH_THE_SYSTEM: &str = "\
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") \
(global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") \
(global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") \
(global-name \"com.apple.xpc.loginitemregisterd\"))
";

/// The scenario run's profile (docs/FEATURES-DESIGN.md §4.1 step 4;
/// [`render_program_fence`]): the run profile without what [`Job::Whole`] leaves
/// out, a second process first of all; applied to the C side and the mixed side
/// alike.
pub(crate) fn render_scenario_profile(spec: &RunSpec<'_>) -> Result<String, Error> {
    render_program_fence(&ProgramFence {
        host: spec.host,
        target_root: spec.target_root,
        programs: &[spec.bin],
        read_files: spec.read_files,
        tmpdir: spec.tmpdir,
        job: Job::Whole,
    })
}

/// What one run of a project's own tests may touch
/// (docs/SCHEMAS.md "`<ledger>/own-tests/`").
#[derive(Debug, Clone)]
pub(crate) struct OwnTestsSpec<'a> {
    /// Host directories (the home directory is denied).
    pub host: &'a HostDirs,
    /// Canonical target root: the project itself is not the run's to read,
    /// wherever it lives; the run has a copy.
    pub target_root: &'a Path,
    /// Canonical scratch folder of the run: [`OWN_TESTS_WRITTEN`] may be
    /// written, the rest of it only read (the program under test).
    pub run: &'a Path,
}

/// The folders of an own-tests run it may write: its copy of the project,
/// its `HOME` and its `TMPDIR`. What it may write elsewhere is in
/// [`OWN_TESTS_ELSEWHERE`].
pub(crate) const OWN_TESTS_WRITTEN: [&str; 3] = ["project", "home", "tmp"];

/// Render the profile of a run of a project's own tests. It is turned, as the
/// run, scenario and perf profiles are ([`render_program_fence`]) and the tool,
/// map and score profiles are not: everything macOS can refuse is refused, and
/// an act is allowed only because a line that must work fails without it. The
/// lines are harness-cli's `tests/fixtures/own-tests-needs.sh`; each act was
/// taken out alone on macOS 27.0.1 (`mach-lookup` and the like never put in).
///
/// How such a text is read, found by trying it on scratch files, and nothing
/// here may be changed without it:
/// - a rule on ONE act holds against every rule on a group of acts (`mach*`,
///   `file-read*`), whatever their order. Of rules on the same name, one that
///   says of what (a path, a target) holds against one that does not, whatever
///   their order too, and the last wins among those that say. So reading,
///   writing and starting programs are allowed by their group, for the group's
///   refusals below to hold; an act allowed by its own name has its refusals by
///   its own name too;
/// - `(deny default)` leaves some fifty acts open that the profile's version
///   brings along. So every act not needed is refused by its own name as well
///   ([`ACTS_REFUSED`]), and a test asks the system about each.
///
/// Allowed, and what fails without it:
/// - `file-read*` (data and metadata; no extended attributes) and
///   `file-test-existence`, but for the folders denied: the shell itself;
///   `file-map-executable`, the same: every library, so `perl`, `cc`, Python.
///   Whether a file is there is refused by the file's other names too, the
///   disk's other name (`/System/Volumes/Data/Users/…`) and its number
///   (`/.vol/<disk>/<number>`): by those macOS answered "No such file" for one
///   that is not there and "not permitted" for one that is, and so told a run
///   what lies in folders it may not read. (The one folder
///   `/System/Volumes/Data` itself may be asked about: `df` does);
/// - `process-exec*` but for those folders, `process-exec-interpreter` (a
///   script's first line), `process-fork`: the shell;
/// - `file-write*` in the run's three folders (to create, fill, remove and date
///   files, set their mode, owner and extended attributes: `mkdir`, `cmp`,
///   `rm`, `utimes`, `chmod`, `tar`). Allowed by the group for a second
///   reason: with each act under its own name instead, `touch -t` was refused.
///   Flags, access rules, Finder's marks and set-user-id bits are not;
/// - `file-link`, `file-clone` and `file-lock` within the run (`ln`, `cp -c`,
///   `flock`); `fs-info`, what `statfs` tells of any disk (`cp`, `tar`);
///   `system-fcntl` (the loader);
/// - `ipc-posix-sem-*`, named semaphores: Python's `multiprocessing`;
/// - `syscall-unix`, `syscall-mach`, `syscall-mig` but for the numbers below:
///   no program runs without; `system-mac-syscall`: `cc`;
/// - `sysctl-read` but for other programs' arguments: `xargs`, `sort`, `cc`;
/// - `process-codesigning`, and of the run's own processes
///   `process-info-codesignature` and `process-info-pidinfo`: `perl`,
///   `mktemp`, `cc`;
/// - `signal` and `system-sched` to the run's own processes: `kill`, `nice`.
///
/// What is closed, and why each line below stays although the list above it
/// refuses most of it already: a line says what must hold whatever a later
/// change allows.
/// - no terminal and no pseudo-terminal, so nothing can ask the person;
/// - no set-user-id program (`sudo`, `ps`, `at`): it would run as another
///   user, whom the sandbox could not hold to a signal rule; and none from the
///   folders it may not read;
/// - no control of ANY other process, one of the same run included, in any
///   kind (its task port to control, read, inspect or name it; its special
///   and exception ports). A debugger, `leaks --atExit` or a sanitizer's
///   `atos` asks for that of a process it started itself; let through here,
///   macOS decides, outside the sandbox, and may put its password dialog on
///   the person's screen. So `mach*` is denied whole, and each kind by its own
///   name (asked of macOS 27 with `sandbox_check`: `mach*` alone left three
///   open). No rule may ever allow one, a process of the same run included: the
///   helper's question before each run does not see such an exception, only
///   this profile's pinned text does. NEVER test this lock by trying it;
/// - the system's own process inspectors are not started either, by their
///   exact paths: a project may have a test program called `sample`;
/// - and the same refused at the door: stopping another process and letting it
///   go on, and, by number, the system calls and traps that ask for control of
///   one, so that nothing rests on the order in which macOS makes its checks.
///   These lines are not tried either, only pinned and (the first) asked about;
/// - no signal to a process outside the run's own sandbox, and no change of its
///   priority; of such a process not its arguments, its environment, its
///   program's path or anything else macOS counts as `process-info*`. The
///   system's plain list (`KERN_PROC_ALL`: numbers, names, owners) stays
///   readable, for test programs ask it about themselves;
/// - no second name (a hard link) but for a file of the three written folders,
///   and no clone but of a file in the run's own folder. A link's rule looks at
///   both names, a clone's at the file that is cloned (tried on macOS 27).
///   There, macOS also refuses by itself a link whose new name would allow what
///   the old one does not, which alone keeps a file outside out; these lines
///   say it, so that it does not rest on that;
/// - no system service at all (`mach*` again): the compiler, `make` and Python
///   need none, and without them no application, clipboard, keychain,
///   notification, job or Apple event is in reach;
/// - no old-style (System V) shared memory, semaphores and queues: `ipcrm` in
///   a test could remove a database's, and what a run made would stay in the
///   system's small tables until a restart. `ipc-sysv*` refuses the use and
///   the removal of a piece and lets a new one be made, so the calls are
///   refused by number too, the three old ones that lead to all the others
///   (`shmsys`, `semsys`, `msgsys`) included; each answers `EPERM`.
///   Of the other kind (`ipc-posix*`) the named semaphores stay open, for
///   Python's `multiprocessing` needs them: a run can reach other programs'
///   by name;
/// - no device driver, no mounting, no search of the disk's own list of names
///   (`searchfs` would answer with names of files the run may not see), no
///   taking a terminal from the others that use it (`revoke`), and no file flag
///   and no access rule that would keep the harness from removing the copy.
///
/// A macOS that does not know one of these names starts nothing in this
/// profile: the helper then says so and no run is made.
///
/// Allowed beside its own folders, each because a tool needs it: metadata on
/// the folders above the run's (`getcwd`, `make`), the device nodes a shell
/// redirects to, and the ONE exception to where a run may write: the
/// temporary file macOS's own `diff` makes in `/tmp`, whatever `TMPDIR` says,
/// when it is given another command's output (`cmd | diff - file`). It is
/// `/tmp/diff.XXXXXXXX`, eight letters and digits, removed as soon as it is
/// open; the class is written eight times because the sandbox's patterns
/// know no `{8}`, and `diff` first asks for the metadata of `/tmp` itself
/// (not its list, which stays closed).
pub(crate) fn render_own_tests_profile(spec: &OwnTestsSpec<'_>) -> Result<String, Error> {
    let run = sbpl_string(spec.run)?;
    let fenced = folders_fenced(spec.host, spec.target_root)?;
    let (mut above, mut written) = (String::new(), String::new());
    for dir in spec.run.ancestors().skip(1) {
        above.push_str(&format!(" (literal {})", sbpl_string(dir)?));
    }
    for dir in OWN_TESTS_WRITTEN {
        written.push_str(&format!(" (subpath {})", sbpl_string(&spec.run.join(dir))?));
    }
    let tail = fence_tail(
        "same-sandbox",
        "process-info-pidinfo process-info-codesignature",
    );
    // A program may be started, and a file cloned, without being read: the
    // folders that may not be read are named for each.
    Ok(format!(
        r#"(version 1)
(deny default)
(deny {ACTS_REFUSED})
(deny {ACTS_SHAPED})
(allow {OWN_TESTS_ALLOWED})
(allow file-lock (subpath {run}))
(allow system-sched (target same-sandbox))
(allow file-read*)
(allow process-exec*)
(allow file-test-existence)
(deny file-test-existence{fenced})
(allow file-test-existence (subpath {run}){above} (literal "/private/tmp") {OWN_TESTS_DIFF})
(deny file-test-existence (subpath "/System/Volumes/Data"))
(allow file-test-existence (literal "/System/Volumes/Data"))
(deny file-test-existence (subpath "/.vol"))
(allow file-map-executable)
(deny file-map-executable{fenced})
(allow file-map-executable (subpath {run}))
(deny network*)
(deny file-read*{fenced})
(allow file-read-metadata{above})
(allow file-read* (subpath {run}))
(deny process-exec*{fenced})
(allow process-exec* (subpath {run}))
(deny file-clone{fenced})
(allow file-clone (subpath {run}))
(deny file-link)
(allow file-link{written})
(deny file-write* (subpath "/"))
(allow file-write*{written}{OWN_TESTS_ELSEWHERE}{tail}"#
    ))
}

/// The folders a turned profile lets nothing of be read, started, mapped or
/// asked about, but for what it names: every person's home folder, mounted
/// volumes, the temporary folders, and the project wherever it lies.
fn folders_fenced(host: &HostDirs, target_root: &Path) -> Result<String, Error> {
    let mut denied: Vec<&Path> = MAP_DENIED_READS.iter().map(Path::new).collect();
    denied.push(Path::new("/private/var/folders"));
    let homes = [
        Some(&host.home),
        host.cargo_home.as_ref(),
        host.rustup_home.as_ref(),
        host.tmpdir.as_ref(),
    ];
    for dir in homes
        .into_iter()
        .flatten()
        .map(PathBuf::as_path)
        .chain([target_root])
    {
        if !denied.iter().any(|d| dir.starts_with(d)) {
            denied.push(dir);
        }
    }
    let mut fenced = String::new();
    for dir in &denied {
        fenced.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
    }
    Ok(fenced)
}

/// Every act macOS 27 can refuse that no line of a project's own tests was seen
/// to need, each by its own name: the ground of every turned profile.
/// `(deny default)` is not enough: of these it left some fifty open (asked with
/// `sandbox_check`), for a profile's version brings allowances of its own, and a
/// rule on one name holds against every rule on a group of names (`mach*`),
/// whatever the order.
pub(crate) const ACTS_REFUSED: &str = "\
     appleevent-send asr-parser-enter authorization-right-obtain boot-arg-set \
     coalition-info consume-extension device-camera device-microphone \
     darwin-notification-post distributed-notification-post dynamic-code-generation \
     file-chroot file-graft file-ioctl file-issue-extension file-mknod file-mount \
     file-mount-update file-read-xattr file-revoke file-search file-ungraft file-unmount \
     file-write-acl file-write-finderinfo file-write-flags file-write-setugid fs-quota* \
     fs-quota-get fs-quota-on fs-quota-off fs-quota-set* fs-quota-set-limits \
     fs-quota-set-usage fs-quota-stat fs-quota-sync fs-rename fs-snapshot-create \
     fs-snapshot-delete fs-snapshot-mount fs-snapshot-revert generic-issue-extension \
     hid-control iokit-get-properties iokit-issue-extension iokit-open-user-client \
     iokit-open-service iokit-set-properties ipc-posix-shm-read-data \
     ipc-posix-shm-write-create ipc-posix-shm-write-data ipc-posix-shm-write-unlink \
     ipc-sysv-msg ipc-sysv-sem ipc-sysv-shm isp-command-send job-creation lsopen \
     mach-bootstrap mach-cross-domain-lookup mach-derive-port \
     mach-host-exception-port-set mach-host-special-port-set mach-issue-extension \
     mach-lookup mach-priv-host-port mach-priv-task-port mach-register \
     mach-task-exception-port-set mach-task-inspect mach-task-name mach-task-read \
     mach-task-special-port* mach-task-special-port-get mach-task-special-port-set \
     necp-client-open network-inbound network-bind network-outbound nvram* nvram-delete \
     nvram-get nvram-set opendirectory-user-modify process-info-dirtycontrol \
     process-info-ledger process-info-listpids process-info-pidfdinfo \
     process-info-pidfileportinfo process-info-rusage process-info-sandbox-container \
     process-info-setcontrol process-iopolicy* process-iopolicy-get process-iopolicy-set \
     process-legacy-codesigning-blob-get process-legacy-codesigning-cdhash-get \
     process-legacy-codesigning-entitlements-blob-get \
     process-legacy-codesigning-entitlements-der-blob-get \
     process-legacy-codesigning-identity-get process-legacy-codesigning-status-get \
     process-legacy-codesigning-status-set process-legacy-codesigning-teamid-get \
     process-legacy-codesigning-text-offset-get pseudo-tty qtn-exec \
     qtn-exec-no-quarantine qtn-user sandbox-check socket-ioctl socket-option-get \
     socket-option-set sysctl-write system-acct system-audit system-automount \
     system-debug system-fsctl system-info system-kas-info system-kext-load \
     system-kext-unload system-kext-query system-mac-label system-memorystatus-control \
     system-necp-client-action system-nfssvc system-package-check system-privilege \
     system-reboot system-set-time system-socket system-suspend-resume system-swap \
     user-preference-read managed-preference-read user-preference-write \
     exception-entitlement process-exec-update-label";

/// The acts a run may do as they are, for no rule could shape them further
/// or none needs to; [`render_own_tests_profile`] says why each is here.
const OWN_TESTS_ALLOWED: &str = "\
     fs-info ipc-posix-sem-create ipc-posix-sem-open ipc-posix-sem-post \
     ipc-posix-sem-unlink ipc-posix-sem-wait process-codesigning process-fork \
     syscall-mach syscall-mig syscall-unix sysctl-read system-fcntl system-mac-syscall";

/// The names of the temporary files macOS's `diff` makes in `/tmp`; the same in
/// [`OWN_TESTS_ELSEWHERE`].
const OWN_TESTS_DIFF: &str = r##"(regex #"^/private/tmp/diff\.[0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z]$")"##;

/// The acts allowed again further down, in one shape each.
const ACTS_SHAPED: &str =
    "file-clone file-lock process-info-codesignature process-info-pidinfo system-sched";

/// What the folders a run may write are followed by: the device nodes a shell
/// redirects to (of the names of what a program has open already the data
/// alone, as in [`render_program_fence`]), and the one file of macOS's `diff`.
const OWN_TESTS_ELSEWHERE: &str = r##" (literal "/dev/null") (literal "/dev/zero") (literal "/dev/dtracehelper"))
(allow file-write-data (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
(allow file-read-metadata (literal "/private/tmp"))
(allow file-read* file-write* (regex #"^/private/tmp/diff\.[0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z]$"))
"##;

/// The refusals the profiles that still allow what they do not refuse have
/// beside those of their own, all four: the toolchain's, that of the build of
/// the benchmark's scorer (which is made from it), the map's compiler's and the
/// scorer's. Each is an act that reaches outside and that no
/// compiler, linker or `cargo` makes. Asked about, with `sandbox_check` on macOS
/// 27.0.1, before it was refused here (yes, but where said) and by a test since
/// (no): the acts refused by name; of the terminal's devices reading, writing
/// and setting `/dev/tty` and reading `/dev/console`; of the clipboard's service
/// one name; and the clone of a small folder of the system and of a run's own.
/// Not asked about: `/dev/ptmx`, the other devices whose names begin with `tty`,
/// `pty` or `cu`, writing and setting `/dev/console`, and signals; nor the calls
/// refused by number, which cannot be asked about.
/// Tried by a test: signal 0, between two processes of its own, in all four that
/// end with these lines; and, under the score profile, the clone of a folder the
/// test makes. Tried by hand, in the tool, the map and the score profile: the
/// clone of a small folder of the system, of which the test only asks. Nothing
/// else was tried. `cargo` ends the compilers it
/// started, in the same confinement: that signal stays.
/// - a signal to a process outside;
/// - control of a process, by name and by number;
/// - the person's terminal: reading, writing and its settings (a tool's words
///   reach the harness through pipes);
/// - the clipboard's service;
/// - System V shared memory, semaphores and queues, which outlive a run;
/// - the camera, the microphone, taking a terminal from who has it open, and
///   the search of a whole disk by file names;
/// - asking the system for an administrator's right, on which macOS may put
///   its password dialog on the person's screen;
/// - changing a person's account (macOS said no to that before, and with no
///   confinement too);
/// - the clone of a whole folder: it brings what may not be read in it. Seen by
///   the test `a_clone_of_the_folder_above_brings_the_closed_one`, under the
///   score profile without that line; with it the clone is refused. Never tried
///   on a folder of the person's. (A file is cloned only where it may be read:
///   [`read_and_clone`].)
///
/// What else reaches outside is listed in docs/SCHEMAS.md and left: that a
/// tool never needs it is not plain.
const PLAIN_REFUSALS: &str = r##"(deny signal)
(allow signal (target same-sandbox))
(deny mach-priv-task-port mach-task-inspect mach-task-name mach-task-read system-suspend-resume)
(deny syscall-unix (syscall-number SYS_ptrace SYS_pid_suspend SYS_pid_resume SYS_pid_hibernate SYS_pid_shutdown_sockets SYS_task_inspect_for_pid SYS_task_read_for_pid))
(deny syscall-mach (machtrap-number MSC_task_for_pid MSC_task_name_for_pid MSC_debug_control_port_for_pid))
(deny file-read* file-write* file-ioctl (literal "/dev/console") (literal "/dev/ptmx") (regex #"^/dev/(tty|pty|cu)"))
(deny mach-lookup (global-name-prefix "com.apple.pasteboard."))
(deny ipc-sysv*)
(deny syscall-unix (syscall-number SYS_shmsys SYS_semsys SYS_msgsys SYS_shmget SYS_shmat SYS_shmdt SYS_shmctl SYS_semget SYS_semop SYS_semctl SYS_msgget SYS_msgsnd SYS_msgrcv SYS_msgctl))
(deny device-camera device-microphone file-revoke file-search authorization-right-obtain opendirectory-user-modify)
(deny file-clone (vnode-type DIRECTORY))
"##;

/// What every turned profile ends with, whatever its middle allows. `whose`:
/// the processes it may signal and ask about (`self`, `same-sandbox`: those of
/// its own run); `told`: what it may ask of them.
fn fence_tail(whose: &str, told: &str) -> String {
    format!(
        r##"(deny file-write-flags file-write-acl file-mount file-unmount)
(deny file-read* file-write* file-ioctl (literal "/dev/console") (literal "/dev/ptmx") (regex #"^/dev/(tty|pty|cu)"))
(deny pseudo-tty)
(deny process-exec* (file-mode #o4000) (file-mode #o2000))
(deny process-exec* (literal "/usr/bin/leaks") (literal "/usr/bin/sample") (literal "/usr/bin/heap") (literal "/usr/bin/vmmap") (literal "/usr/bin/atos") (literal "/usr/bin/lldb") (literal "/usr/sbin/dtrace"))
(deny signal)
(allow signal (target {whose}))
(deny mach*)
(deny mach-task-special-port-get mach-task-special-port-set mach-task-exception-port-set)
(deny system-suspend-resume)
(deny syscall-unix (syscall-number SYS_ptrace SYS_pid_suspend SYS_pid_resume SYS_pid_hibernate SYS_pid_shutdown_sockets SYS_task_inspect_for_pid SYS_task_read_for_pid))
(deny syscall-mach (machtrap-number MSC_task_for_pid MSC_task_name_for_pid MSC_debug_control_port_for_pid))
(deny process-info*)
(allow {told} (target {whose}))
(deny sysctl-read (sysctl-name-prefix "kern.procargs"))
(deny ipc-sysv*)
(deny syscall-unix (syscall-number SYS_shmsys SYS_semsys SYS_msgsys SYS_shmget SYS_shmat SYS_shmdt SYS_shmctl SYS_semget SYS_semop SYS_semctl SYS_msgget SYS_msgsnd SYS_msgrcv SYS_msgctl))
(deny iokit-open*)
(deny lsopen appleevent-send job-creation)
"##
    )
}

/// Quote a path as an SBPL string literal. Paths must be absolute UTF-8 and
/// free of `"`, `\` and control characters — such a path is refused outright
/// (never escaped), so profile text cannot be injected through a directory
/// name.
pub(crate) fn sbpl_string(path: &Path) -> Result<String, Error> {
    let s = path.to_str().ok_or_else(|| {
        Error::Invariant(format!(
            "sandbox: non-UTF-8 path cannot appear in a profile: {}",
            path.display()
        ))
    })?;
    if !path.is_absolute() {
        return Err(Error::Invariant(format!(
            "sandbox: profile paths must be absolute, got {s:?}"
        )));
    }
    if let Some(bad) = s
        .chars()
        .find(|c| *c == '"' || *c == '\\' || c.is_control())
    {
        return Err(Error::Invariant(format!(
            "sandbox: path {s:?} contains {bad:?}, which cannot be represented safely in a \
             sandbox profile; move the target to a path without quotes, backslashes or \
             control characters"
        )));
    }
    Ok(format!("\"{s}\""))
}

/// Wrap `argv` for execution under `profile`:
/// `["/usr/bin/sandbox-exec", "-p", <profile>, <argv…>]`. `sandbox-exec`
/// applies the profile and then `exec`s the command in place, so the child's
/// pid, exit status and signals are the wrapped command's own.
pub(crate) fn wrap(profile: &str, argv: &[String]) -> Vec<String> {
    let mut wrapped = Vec::with_capacity(argv.len() + 3);
    wrapped.push(SANDBOX_EXEC.to_string());
    wrapped.push("-p".to_string());
    wrapped.push(profile.to_string());
    wrapped.extend(argv.iter().cloned());
    wrapped
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn host() -> HostDirs {
        HostDirs {
            home: PathBuf::from("/Users/u"),
            cargo_home: Some(PathBuf::from("/Users/u/.cargo")),
            rustup_home: Some(PathBuf::from("/Users/u/.rustup")),
            tmpdir: Some(PathBuf::from("/private/var/folders/xy/T")),
            perf_cache: PathBuf::from("/Users/u/Library/Caches/ruharness/perf"),
            work: PathBuf::from("/Users/u/Library/Caches/ruharness/work"),
        }
    }

    /// The perf profile (docs/PERF-DESIGN.md §3.4): exec of exactly perfgo
    /// and the side's program, reads of exactly those and the temp dir,
    /// writes only the temp dir and never the launcher cache, no signal out,
    /// a fork killed, nothing opened or started through the system (what
    /// macOS does with these rules is tested live in `perf::launcher`).
    #[test]
    fn the_perf_profile() {
        let host = host();
        let text = render_perf_profile(&PerfSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            bin: Path::new("/Users/u/t/migration/build/.perf/bin/p001/tool"),
            perfgo: Path::new("/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo"),
            tmpdir: Path::new("/private/var/folders/xy/T/ruharness-perf-1"),
        })
        .expect("renders");
        let expected = format!(
            r##"(version 1)
(deny default)
(deny {ACTS_REFUSED})
(deny file-clone file-lock process-info-codesignature process-info-pidinfo system-sched)
(deny process-codesigning)
(allow fs-info ipc-posix-sem-create ipc-posix-sem-open ipc-posix-sem-post ipc-posix-sem-unlink ipc-posix-sem-wait syscall-mach syscall-mig syscall-unix sysctl-read system-fcntl system-mac-syscall)
(deny process-fork (with send-signal SIGKILL))
(allow mach-lookup mach-derive-port (global-name "com.apple.system.opendirectoryd.libinfo"))
(allow process-info-rusage system-sched (target self))
(allow file-lock (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(allow file-read-xattr)
(deny file-read-xattr (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-read-xattr (literal "/Users/u/t/migration/build/.perf/bin/p001/tool") (literal "/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo") (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(allow file-read*)
(allow file-test-existence)
(deny file-test-existence (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-test-existence (literal "/Users/u/t/migration/build/.perf/bin/p001/tool") (literal "/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo") (subpath "/private/var/folders/xy/T/ruharness-perf-1") (literal "/") (literal "/private/var/folders/xy/T") (literal "/private/var/folders/xy") (literal "/private/var/folders") (literal "/private/var") (literal "/private"))
(deny file-test-existence (subpath "/System/Volumes/Data") (subpath "/.vol"))
(allow file-map-executable)
(deny file-map-executable (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-map-executable (literal "/Users/u/t/migration/build/.perf/bin/p001/tool") (literal "/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo") (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(deny network*)
(deny file-read* (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-read-metadata (literal "/") (literal "/private/var/folders/xy/T") (literal "/private/var/folders/xy") (literal "/private/var/folders") (literal "/private/var") (literal "/private"))
(allow file-read* (literal "/Users/u/t/migration/build/.perf/bin/p001/tool") (literal "/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo") (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(deny process-exec*)
(allow process-exec* (literal "/Users/u/t/migration/build/.perf/bin/p001/tool") (literal "/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo"))
(allow file-clone)
(deny file-clone (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-clone (literal "/Users/u/t/migration/build/.perf/bin/p001/tool") (literal "/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo") (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(deny file-clone (vnode-type DIRECTORY))
(allow file-clone (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(deny file-link)
(allow file-link (subpath "/private/var/folders/xy/T/ruharness-perf-1"))
(deny file-write* (subpath "/"))
(allow file-write* (subpath "/private/var/folders/xy/T/ruharness-perf-1") (literal "/dev/null"))
(allow file-write-data (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
(deny file-write* (subpath "/Users/u/Library/Caches/ruharness/perf") (subpath "/Users/u/Library/Caches/ruharness/work") (literal "/Users/u/Library/Caches/ruharness") (literal "/Users/u/Library/Caches") (literal "/Users/u/Library") (literal "/Users/u"))
{}"##,
            // How every such profile ends is written out in the run profile's
            // text, from this line on.
            run_profile_by_hand()
                .split_once("(deny file-write-flags ")
                .map(|(_, end)| format!("(deny file-write-flags {end}"))
                .expect("the ending")
                .replace("(target same-sandbox)", "(target self)")
        );
        assert_eq!(text, expected);
    }

    /// What the texts below end with, by hand.
    const PLAIN_BY_HAND: &str = r##"(deny signal)
(allow signal (target same-sandbox))
(deny mach-priv-task-port mach-task-inspect mach-task-name mach-task-read system-suspend-resume)
(deny syscall-unix (syscall-number SYS_ptrace SYS_pid_suspend SYS_pid_resume SYS_pid_hibernate SYS_pid_shutdown_sockets SYS_task_inspect_for_pid SYS_task_read_for_pid))
(deny syscall-mach (machtrap-number MSC_task_for_pid MSC_task_name_for_pid MSC_debug_control_port_for_pid))
(deny file-read* file-write* file-ioctl (literal "/dev/console") (literal "/dev/ptmx") (regex #"^/dev/(tty|pty|cu)"))
(deny mach-lookup (global-name-prefix "com.apple.pasteboard."))
(deny ipc-sysv*)
(deny syscall-unix (syscall-number SYS_shmsys SYS_semsys SYS_msgsys SYS_shmget SYS_shmat SYS_shmdt SYS_shmctl SYS_semget SYS_semop SYS_semctl SYS_msgget SYS_msgsnd SYS_msgrcv SYS_msgctl))
(deny device-camera device-microphone file-revoke file-search authorization-right-obtain opendirectory-user-modify)
(deny file-clone (vnode-type DIRECTORY))
"##;

    #[test]
    fn mode_matches_wrapper_presence() {
        let expected = if Path::new(SANDBOX_EXEC).exists() {
            "sandbox-exec"
        } else {
            "none"
        };
        assert_eq!(sandbox_mode(), expected);
    }

    #[test]
    fn tool_profile_has_the_normative_rules_in_last_match_wins_order() {
        let host = host();
        let write_dirs = vec![
            PathBuf::from("/Users/u/t/migration/build/u1"),
            PathBuf::from("/Users/u/t/migration/units/u1/c/target"),
        ];
        let write_files = vec![PathBuf::from("/Users/u/t/migration/units/u1/c/Cargo.lock")];
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            write_dirs: &write_dirs,
            write_files: &write_files,
        })
        .expect("renders");
        let expected = "\
(version 1)
(allow default)
(deny network*)
(deny file-read* (subpath \"/Users/u\"))
(deny file-clone (subpath \"/Users/u\"))
(allow file-read-metadata (literal \"/Users/u\") (literal \"/Users/u/Library\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library/Caches/ruharness\"))
(allow file-read* (subpath \"/Users/u/t\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))
(allow file-clone (subpath \"/Users/u/t\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))
(deny file-read* (literal \"/Users/u/.cargo/credentials.toml\") (literal \"/Users/u/.cargo/credentials\"))
(deny file-clone (literal \"/Users/u/.cargo/credentials.toml\") (literal \"/Users/u/.cargo/credentials\"))
(deny file-write* (subpath \"/\"))
(allow file-write* (subpath \"/Users/u/t/migration/build/u1\") (subpath \"/Users/u/t/migration/units/u1/c/target\") (literal \"/Users/u/t/migration/units/u1/c/Cargo.lock\") (subpath \"/private/tmp\") (subpath \"/private/var/folders\") (subpath \"/private/var/folders/xy/T\") (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))
(deny file-write* (subpath \"/Users/u/Library/Caches/ruharness/perf\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library\") (literal \"/Users/u\"))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") (global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") (global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") (global-name \"com.apple.xpc.loginitemregisterd\"))
".to_string() + PLAIN_BY_HAND;
        assert_eq!(text, expected);
    }

    /// The scorer build's text is the tool profile's but for the temporary
    /// folders and its last five lines.
    #[test]
    fn the_scorer_build_s_profile_is_pinned() {
        let host = host();
        let write_dirs = vec![PathBuf::from("/Users/u/t/.bench/scorer-target-0123")];
        let spec = ProfileSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            write_dirs: &write_dirs,
            write_files: &[],
        };
        let shared = "(subpath \"/private/tmp\") (subpath \"/private/var/folders\") \
                      (subpath \"/private/var/folders/xy/T\")";
        let tool = render_profile(&spec).expect("renders");
        assert_eq!(tool.matches(shared).count(), 1, "{tool}");
        let last = "\
(deny process-exec* (file-mode #o4000) (file-mode #o2000))
(deny file-mount file-unmount)
(deny file-link)
(allow file-link (subpath \"/Users/u/t/.bench/scorer-target-0123\") (subpath \"/private/var/folders/xy/T/ruharness-scorer-build-1\"))
(deny file-read-data (literal \"/Users/u\"))
";
        let own = "/private/var/folders/xy/T/ruharness-scorer-build-1";
        let expected = tool.replace(shared, &format!("(subpath \"{own}\")")) + last;
        let text = render_scorer_build_profile(&spec, Path::new(own)).expect("renders");
        assert_eq!(text, expected);
        // Under the home folder it may be read back; the person's is not named.
        let mut host = host.clone();
        host.tmpdir = Some(PathBuf::from("/Users/u/tmp"));
        let (spec, own) = (
            ProfileSpec {
                host: &host,
                ..spec
            },
            "/Users/u/tmp/one",
        );
        let text = render_scorer_build_profile(&spec, Path::new(own)).expect("renders");
        assert!(
            text.contains(
                "(allow file-read* (subpath \"/Users/u/t\") (subpath \"/Users/u/tmp/one\")"
            ),
            "{text}"
        );
        assert!(!text.contains("(subpath \"/Users/u/tmp\")"), "{text}");
    }

    /// Review: a TMPDIR under the home folder, and a write dir outside the
    /// target there (the features map's random folder), are readable — the
    /// compiler reads back its own temp files and the probe header.
    #[test]
    fn a_tool_reads_back_what_it_writes_under_home() {
        let mut host = host();
        host.tmpdir = Some(PathBuf::from("/Users/u/tmp"));
        let write_dirs = vec![PathBuf::from("/Users/u/tmp/ruharness-map-0123456789abcdef")];
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            write_dirs: &write_dirs,
            write_files: &[],
        })
        .expect("renders");
        assert!(
            text.contains(
                "(allow file-read* (subpath \"/Users/u/t\") (subpath \"/Users/u/tmp/ruharness-map-0123456789abcdef\") (subpath \"/Users/u/tmp\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (subpath \"/Users/u/.cargo\")"
            ),
            "{text}"
        );
        // A TMPDIR that is the home folder opens nothing.
        host.tmpdir = Some(PathBuf::from("/Users/u"));
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            write_dirs: &[],
            write_files: &[],
        })
        .expect("renders");
        assert!(
            text.contains(
                "(allow file-read* (subpath \"/Users/u/t\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn ancestors_outside_home_get_no_rules() {
        let host = host();
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/private/tmp/t"),
            write_dirs: &[],
            write_files: &[],
        })
        .expect("renders");
        // Only the toolchain dirs' and the work folder's ancestors need
        // metadata.
        assert!(
            text.contains(
                "(allow file-read-metadata (literal \"/Users/u\") (literal \"/Users/u/Library\") \
                 (literal \"/Users/u/Library/Caches\") \
                 (literal \"/Users/u/Library/Caches/ruharness\"))\n"
            ),
            "{text}"
        );
        assert!(!text.contains("rust-toolchain"), "{text}");
    }

    #[test]
    fn nested_target_lists_every_home_ancestor_once() {
        let host = host();
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/Users/u/code/repo/targets/z"),
            write_dirs: &[],
            write_files: &[],
        })
        .expect("renders");
        assert!(
            text.contains(
                "(allow file-read-metadata (literal \"/Users/u\") (literal \"/Users/u/Library\") \
                 (literal \"/Users/u/Library/Caches\") \
                 (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/code\") \
                 (literal \"/Users/u/code/repo\") (literal \"/Users/u/code/repo/targets\"))\n"
            ),
            "{text}"
        );
        // No ancestor's rust-toolchain file is readable any more: tools
        // start in the work folder with the toolchain pinned.
        assert!(!text.contains("rust-toolchain"), "{text}");
        // Nothing above the home directory is mentioned.
        assert!(!text.contains("(literal \"/Users\")"), "{text}");
    }

    #[test]
    fn hostile_path_characters_are_rejected_not_escaped() {
        for bad in ["/t/a\"b", "/t/a\\b", "/t/a\nb"] {
            let err = sbpl_string(Path::new(bad)).expect_err("must be rejected");
            assert!(err.to_string().contains("sandbox"), "{err}");
        }
        let err = sbpl_string(Path::new("relative/p")).expect_err("relative rejected");
        assert!(err.to_string().contains("absolute"), "{err}");
        assert_eq!(
            sbpl_string(Path::new("/ok/with space")).expect("plain path"),
            "\"/ok/with space\""
        );

        let host = host();
        let write_dirs = vec![PathBuf::from("/t/x\") (subpath \"/")];
        let err = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/t"),
            write_dirs: &write_dirs,
            write_files: &[],
        })
        .expect_err("injection attempt must fail");
        assert!(err.to_string().contains("sandbox"), "{err}");
    }

    /// The run profile of the test below, by hand but for the long list of acts
    /// refused by name, which `own_tests_profile_is_pinned` has written out.
    fn run_profile_by_hand() -> String {
        format!(
            r##"(version 1)
(deny default)
(deny {ACTS_REFUSED})
(deny file-clone file-lock process-info-codesignature process-info-pidinfo system-sched)
(deny process-codesigning)
(allow fs-info ipc-posix-sem-create ipc-posix-sem-open ipc-posix-sem-post ipc-posix-sem-unlink ipc-posix-sem-wait syscall-mach syscall-mig syscall-unix sysctl-read system-fcntl system-mac-syscall)
(allow process-fork)
(allow mach-task-exception-port-set (target self))
(allow mach-lookup mach-derive-port (global-name "com.apple.system.opendirectoryd.libinfo"))
(allow process-info-rusage system-sched (target self))
(allow file-lock (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(allow file-read-xattr)
(deny file-read-xattr (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-read-xattr (literal "/Users/u/t/migration/build/u1/drv_rs") (literal "/Users/u/t/migration/build/u1/sample_text.txt") (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(allow file-read*)
(allow file-test-existence)
(deny file-test-existence (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-test-existence (literal "/Users/u/t/migration/build/u1/drv_rs") (literal "/Users/u/t/migration/build/u1/sample_text.txt") (subpath "/private/var/folders/xy/T/ruharness-run-1-0") (literal "/") (literal "/private/var/folders/xy/T") (literal "/private/var/folders/xy") (literal "/private/var/folders") (literal "/private/var") (literal "/private"))
(deny file-test-existence (subpath "/System/Volumes/Data") (subpath "/.vol"))
(allow file-map-executable)
(deny file-map-executable (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-map-executable (literal "/Users/u/t/migration/build/u1/drv_rs") (literal "/Users/u/t/migration/build/u1/sample_text.txt") (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(deny network*)
(deny file-read* (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-read-metadata (literal "/") (literal "/private/var/folders/xy/T") (literal "/private/var/folders/xy") (literal "/private/var/folders") (literal "/private/var") (literal "/private"))
(allow file-read* (literal "/Users/u/t/migration/build/u1/drv_rs") (literal "/Users/u/t/migration/build/u1/sample_text.txt") (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(allow file-read* file-test-existence (prefix "/private/var/folders/xy/T/ruharness-turns-"))
(deny process-exec*)
(allow process-exec* (literal "/Users/u/t/migration/build/u1/drv_rs"))
(allow file-clone)
(deny file-clone (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-clone (literal "/Users/u/t/migration/build/u1/drv_rs") (literal "/Users/u/t/migration/build/u1/sample_text.txt") (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(deny file-clone (vnode-type DIRECTORY))
(allow file-clone (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(deny file-link)
(allow file-link (subpath "/private/var/folders/xy/T/ruharness-run-1-0"))
(deny file-write* (subpath "/"))
(allow file-write* (subpath "/private/var/folders/xy/T/ruharness-run-1-0") (literal "/dev/null"))
(allow file-write-data (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
(deny file-write* (subpath "/Users/u/Library/Caches/ruharness/perf") (subpath "/Users/u/Library/Caches/ruharness/work") (literal "/Users/u/Library/Caches/ruharness") (literal "/Users/u/Library/Caches") (literal "/Users/u/Library") (literal "/Users/u"))
(deny file-write-flags file-write-acl file-mount file-unmount)
(deny file-read* file-write* file-ioctl (literal "/dev/console") (literal "/dev/ptmx") (regex #"^/dev/(tty|pty|cu)"))
(deny pseudo-tty)
(deny process-exec* (file-mode #o4000) (file-mode #o2000))
(deny process-exec* (literal "/usr/bin/leaks") (literal "/usr/bin/sample") (literal "/usr/bin/heap") (literal "/usr/bin/vmmap") (literal "/usr/bin/atos") (literal "/usr/bin/lldb") (literal "/usr/sbin/dtrace"))
(deny signal)
(allow signal (target same-sandbox))
(deny mach*)
(deny mach-task-special-port-get mach-task-special-port-set mach-task-exception-port-set)
(deny system-suspend-resume)
(deny syscall-unix (syscall-number SYS_ptrace SYS_pid_suspend SYS_pid_resume SYS_pid_hibernate SYS_pid_shutdown_sockets SYS_task_inspect_for_pid SYS_task_read_for_pid))
(deny syscall-mach (machtrap-number MSC_task_for_pid MSC_task_name_for_pid MSC_debug_control_port_for_pid))
(deny process-info*)
(allow process-info-pidinfo (target same-sandbox))
(deny sysctl-read (sysctl-name-prefix "kern.procargs"))
(deny ipc-sysv*)
(deny syscall-unix (syscall-number SYS_shmsys SYS_semsys SYS_msgsys SYS_shmget SYS_shmat SYS_shmdt SYS_shmctl SYS_semget SYS_semop SYS_semctl SYS_msgget SYS_msgsnd SYS_msgrcv SYS_msgctl))
(deny iokit-open*)
(deny lsopen appleevent-send job-creation)
"##
        )
    }

    /// The whole run profile, by hand but for the long list of acts refused by
    /// name, which `own_tests_profile_is_pinned` has written out: exec only the
    /// binary, no reads under home, the target root or the temporary folders
    /// beyond the binary, the listed inputs and the run's temp dir, writes only
    /// to that temp dir.
    #[test]
    fn the_run_profile_confines_a_built_binary() {
        let host = host();
        let bin = PathBuf::from("/Users/u/t/migration/build/u1/drv_rs");
        let inputs = vec![PathBuf::from(
            "/Users/u/t/migration/build/u1/sample_text.txt",
        )];
        let text = render_run_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            bin: &bin,
            read_files: &inputs,
            tmpdir: Path::new("/private/var/folders/xy/T/ruharness-run-1-0"),
        })
        .expect("renders");
        assert_eq!(text, run_profile_by_hand());

        // The scenario profile: a whole program makes no second process, signals
        // only itself, has no guard to tamper with and no test beside it.
        let text = render_scenario_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            bin: &bin,
            read_files: &inputs,
            tmpdir: Path::new("/private/var/folders/xy/T/ruharness-run-1-0"),
        })
        .expect("renders");
        let mut expected = run_profile_by_hand();
        for (of_the_run, of_a_scenario) in [
            ("(allow process-fork)\n", "(deny process-fork)\n"),
            ("(allow mach-task-exception-port-set (target self))\n", ""),
            (
                "(allow file-read* file-test-existence (prefix \
                 \"/private/var/folders/xy/T/ruharness-turns-\"))\n",
                "",
            ),
            (
                "(allow signal (target same-sandbox))\n",
                "(allow signal (target self))\n",
            ),
            (
                "(allow process-info-pidinfo (target same-sandbox))\n",
                "(allow process-info-pidinfo (target self))\n",
            ),
        ] {
            assert!(expected.contains(of_the_run), "{of_the_run}");
            expected = expected.replace(of_the_run, of_a_scenario);
        }
        assert_eq!(text, expected);

        // A target root outside the home directory is denied just the same.
        let text = render_run_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/opt/target"),
            bin: Path::new("/opt/target/b"),
            read_files: &[],
            tmpdir: Path::new("/private/var/folders/xy/T/run"),
        })
        .expect("renders");
        for act in [
            "read*",
            "read-xattr",
            "test-existence",
            "map-executable",
            "clone",
        ] {
            let rule = format!(
                "(deny file-{act} (subpath \"/Users\") (subpath \"/Volumes\") (subpath \
                 \"/private/tmp\") (subpath \"/private/var/tmp\") (subpath \
                 \"/private/var/folders\") (subpath \"/opt/target\"))\n"
            );
            assert!(text.contains(&rule), "{rule}{text}");
        }

        // A run's folder under the home folder: of the folders above it, those
        // of the home folder are not named.
        let text = render_run_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/opt/target"),
            bin: Path::new("/opt/target/b"),
            read_files: &[],
            tmpdir: Path::new("/Users/u/tmp/run"),
        })
        .expect("renders");
        assert!(
            text.contains("(allow file-read-metadata (literal \"/\") (literal \"/Users\"))\n"),
            "{text}"
        );

        // Hostile characters are refused here too.
        let bad = PathBuf::from("/t/x\") (subpath \"/");
        assert!(render_run_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/t"),
            bin: Path::new("/t/b"),
            read_files: std::slice::from_ref(&bad),
            tmpdir: Path::new("/tmp/r"),
        })
        .is_err());
    }

    /// The whole score profile, by hand: it allows what it does not refuse, so
    /// every refusal it makes is here.
    #[test]
    fn the_score_profile_is_pinned() {
        let host = host();
        let text = render_score_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/opt/suite"),
            bin: Path::new("/opt/suite/runner"),
            read_files: &[PathBuf::from("/opt/suite/v.json")],
            tmpdir: Path::new("/private/var/folders/xy/T/ruharness-score-1-0"),
        })
        .expect("renders");
        assert_eq!(
            text,
            r##"(version 1)
(allow default)
(deny network*)
(deny process-exec*)
(allow process-exec (literal "/opt/suite/runner"))
(deny file-read* (subpath "/Users/u") (subpath "/opt/suite"))
(deny file-clone (subpath "/Users/u") (subpath "/opt/suite"))
(allow file-read* (literal "/opt/suite/runner") (literal "/opt/suite/v.json") (subpath "/private/var/folders/xy/T/ruharness-score-1-0"))
(allow file-clone (literal "/opt/suite/runner") (literal "/opt/suite/v.json") (subpath "/private/var/folders/xy/T/ruharness-score-1-0"))
(deny file-write* (subpath "/"))
(allow file-write* (subpath "/private/var/folders/xy/T/ruharness-score-1-0") (literal "/dev/null") (literal "/dev/dtracehelper"))
(deny file-write* (subpath "/Users/u/Library/Caches/ruharness/perf") (subpath "/Users/u/Library/Caches/ruharness/work") (literal "/Users/u/Library/Caches/ruharness") (literal "/Users/u/Library/Caches") (literal "/Users/u/Library") (literal "/Users/u"))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix "com.apple.coreservices.") (global-name-prefix "com.apple.CoreServices.") (global-name "com.apple.coreservicesd") (global-name-prefix "com.apple.lsd.") (global-name "com.apple.xpc.smd") (global-name "com.apple.xpc.loginitemregisterd"))
(deny signal)
(allow signal (target same-sandbox))
(deny mach-priv-task-port mach-task-inspect mach-task-name mach-task-read system-suspend-resume)
(deny syscall-unix (syscall-number SYS_ptrace SYS_pid_suspend SYS_pid_resume SYS_pid_hibernate SYS_pid_shutdown_sockets SYS_task_inspect_for_pid SYS_task_read_for_pid))
(deny syscall-mach (machtrap-number MSC_task_for_pid MSC_task_name_for_pid MSC_debug_control_port_for_pid))
(deny file-read* file-write* file-ioctl (literal "/dev/console") (literal "/dev/ptmx") (regex #"^/dev/(tty|pty|cu)"))
(deny mach-lookup (global-name-prefix "com.apple.pasteboard."))
(deny ipc-sysv*)
(deny syscall-unix (syscall-number SYS_shmsys SYS_semsys SYS_msgsys SYS_shmget SYS_shmat SYS_shmdt SYS_shmctl SYS_semget SYS_semop SYS_semctl SYS_msgget SYS_msgsnd SYS_msgrcv SYS_msgctl))
(deny device-camera device-microphone file-revoke file-search authorization-right-obtain opendirectory-user-modify)
(deny file-clone (vnode-type DIRECTORY))
"##
        );
    }

    /// Live (macOS, sandbox-exec): a program under any of verify's profiles
    /// — the run profile, the scenario profile built on it, and the tool
    /// profile — can have nothing started for it by the system either: the
    /// gap the perf review found in these profiles, closed by the same rule.
    /// Each profile is asked on its own: their texts are pinned, and only a run
    /// shows what macOS makes of them.
    #[test]
    fn a_run_cannot_open_or_start_anything_through_the_system() {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return;
        }
        let tmp = crate::testutil::TempDir::new("run-no-open");
        let dir = tmp.path().canonicalize().expect("tmp");
        let src = dir.join("opener.c");
        std::fs::write(
            &src,
            "#include <servers/bootstrap.h>\n#include <stdio.h>\n#include <unistd.h>\n\
             int sandbox_check(pid_t pid, const char *operation, int type, ...);\n\
             int main(void) {\n\
             const char *ops[] = { \"lsopen\", \"appleevent-send\", \"job-creation\" };\n\
             for (int i = 0; i < 3; i++) printf(\"%s %d\\n\", ops[i], sandbox_check(getpid(), ops[i], 0));\n\
             mach_port_t p = MACH_PORT_NULL;\n\
             printf(\"lsd %d\\n\", bootstrap_look_up(bootstrap_port, \"com.apple.lsd.open\", &p) == BOOTSTRAP_NOT_PRIVILEGED);\n\
             return 0; }\n",
        )
        .expect("source");
        let bin = dir.join("opener");
        let cc = std::process::Command::new("/usr/bin/cc")
            .args(["-w", "-o"])
            .arg(&bin)
            .arg(&src)
            .status()
            .expect("cc");
        assert!(cc.success());
        let host = HostDirs::from_env().expect("host");
        let run_tmp = dir.join("run");
        std::fs::create_dir(&run_tmp).expect("run dir");
        let run = RunSpec {
            host: &host,
            target_root: &dir,
            bin: &bin,
            read_files: &[],
            tmpdir: &run_tmp,
        };
        let tool = ProfileSpec {
            host: &host,
            target_root: &dir,
            write_dirs: std::slice::from_ref(&run_tmp),
            write_files: &[],
        };
        // Under a turned profile a program may not even ask: the system is asked
        // about it from outside, in the test below.
        let (asked, unasked) = ("1", "-1");
        for (name, profile, answer) in [
            ("run", render_run_profile(&run), unasked),
            ("scenario", render_scenario_profile(&run), unasked),
            ("tool", render_profile(&tool), asked),
        ] {
            let profile = profile.expect("renders");
            let argv = wrap(&profile, &[bin.to_string_lossy().into_owned()]);
            let out = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .output()
                .expect("sandbox-exec");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                format!(
                    "lsopen {answer}\nappleevent-send {answer}\njob-creation {answer}\nlsd 1\n"
                ),
                "the {name} profile: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    /// A program in a confinement: says so, and waits to be ended.
    const HELD: &str = "#include <stdio.h>\n#include <unistd.h>\n\
         int main(void) { puts(\"in\"); fflush(stdout); for (;;) pause(); }\n";

    /// Asks the system, from outside, what a process may do: only asks.
    /// `asks <pid> (<act> - | <act> path <path> | <act> service <name>)...`,
    /// a line for each: 0 let through, 1 refused, -1 no such act.
    const ASKS: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\
         #include <unistd.h>\n\
         extern int sandbox_check(pid_t pid, const char *act, int type, ...);\n\
         extern const int SANDBOX_CHECK_NO_REPORT;\n\
         int main(int c, char **v) {\n\
         int quiet = SANDBOX_CHECK_NO_REPORT;\n\
         for (int i = 2; i + 1 < c;) {\n\
         const char *act = v[i], *how = v[i + 1];\n\
         int plain = strcmp(how, \"-\") == 0, path = strcmp(how, \"path\") == 0;\n\
         printf(\"%d\\n\", plain ? sandbox_check(atoi(v[1]), act, quiet)\n\
         : sandbox_check(atoi(v[1]), act, (path ? 1 : 2) | quiet, v[i + 2]));\n\
         i += plain ? 2 : 3; }\n\
         return 0; }\n";

    /// The questions of the test below to which macOS says no of an ordinary
    /// program in no confinement too: it keeps these acts from everyone but its
    /// own. Of any other question a no in a confinement is the confinement's.
    /// (Every path asked about must be there: of one that is not macOS says no
    /// to any program, whatever the act, and the question would prove nothing.)
    const KEPT_BY_MACOS: [&str; 6] = [
        "boot-arg-set",
        "mach-host-exception-port-set",
        "mach-host-special-port-set",
        "opendirectory-user-modify",
        "system-kas-info",
        "system-nfssvc",
    ];

    /// The questions answered no, each in words.
    fn said_no(asked: &[[String; 3]], answers: &[bool]) -> Vec<String> {
        (asked.iter().zip(answers))
            .filter(|(_, yes)| !**yes)
            .map(|(asked, _)| asked.join(" ").replace(" - ", ""))
            .collect()
    }

    /// Live (macOS): the system's own answers about a program in the run, the
    /// scenario and the perf profile, and after them in the four that allow what
    /// they do not refuse. Asked plainly about each act on the lists of what the
    /// first three refuse ([`ACTS_REFUSED`], [`ACTS_SHAPED`],
    /// [`PROGRAM_REFUSED`]) it says no, but for two: a clone and extended
    /// attributes are allowed everywhere but in the folders fenced, so plainly the
    /// answer is yes. Two acts refused by a line of their own are not asked about
    /// plainly: a second name is by path, and a signal not at all (it is tried,
    /// below).
    /// Where the profile says of what, it is asked of what. ASKED only, never
    /// tried: a terminal, the clipboard, the home folder and other processes are
    /// not touched. The same questions about a program in no confinement are
    /// answered yes, so the asking works; but for six ([`KEPT_BY_MACOS`]), whose
    /// no in a confinement proves nothing, and some names of `/dev`.
    #[test]
    fn the_system_says_no_to_every_act_a_program_may_not_do() {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return;
        }
        let (tmp, runs) = (
            crate::testutil::TempDir::new("run-asks"),
            crate::testutil::TempDir::new("run-asks-runs"),
        );
        let dir = tmp.path().canonicalize().expect("tmp");
        let build = |name: &str, source: &str| {
            let (src, bin) = (dir.join(format!("{name}.c")), dir.join(name));
            std::fs::write(&src, source).expect("source");
            let mut cc = std::process::Command::new("/usr/bin/cc");
            assert!(cc
                .args([Path::new("-o"), &bin, &src])
                .status()
                .expect("cc")
                .success());
            bin
        };
        let (held, asks) = (build("held", HELD), build("asks", ASKS));
        let input = dir.join("input.txt");
        let (own, other) = (runs.path().join("own"), runs.path().join("other"));
        std::fs::write(&input, "input\n").expect("input");
        for run in [&own, &other] {
            std::fs::create_dir(run).expect("run dir");
            std::fs::write(run.join("file"), "x\n").expect("file");
        }
        let host = HostDirs::from_env().expect("host");
        let spec = RunSpec {
            host: &host,
            target_root: &dir,
            bin: &held,
            read_files: std::slice::from_ref(&input),
            tmpdir: &own,
        };
        let answers = |profile: Option<&str>, questions: &[[String; 3]]| -> Vec<bool> {
            let mut argv = vec![held.to_string_lossy().into_owned()];
            if let Some(profile) = profile {
                argv = wrap(profile, &argv);
            }
            let mut child = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .current_dir(&own)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("starts");
            let mut said = [0u8; 3];
            let out = child.stdout.as_mut().expect("piped");
            let is_in = std::io::Read::read_exact(out, &mut said);
            let asked = std::process::Command::new(&asks)
                .arg(child.id().to_string())
                .args(questions.iter().flatten().filter(|word| !word.is_empty()))
                .output();
            let _ = (child.kill(), child.wait());
            is_in.expect("the program says it is in");
            let said = String::from_utf8(asked.expect("asks").stdout).expect("text");
            said.lines()
                .map(|answer| match answer {
                    "0" => true,
                    "1" => false,
                    other => panic!("{other}: the system knows no such act"),
                })
                .collect()
        };
        let question = |act: &str, how: &str, of: &str| [act, how, of].map(str::to_string);
        // Each act refused by its name, asked as it is.
        let refused: Vec<&str> = [ACTS_REFUSED, ACTS_SHAPED, PROGRAM_REFUSED]
            .iter()
            .flat_map(|acts| acts.split_whitespace())
            .collect();
        // Of what: the answer in a confinement is this one, by hand.
        let path = |p: &Path| p.to_str().expect("utf-8").to_string();
        let (home, secret) = (path(&host.home), path(&dir.join("held.c")));
        let (mine, theirs) = (path(&own.join("file")), path(&other.join("file")));
        let (program, given) = (path(&held), path(&input));
        let shaped = [
            ("file-read-data", home.clone(), false),
            ("file-test-existence", home.clone(), false),
            ("file-write-create", home.clone(), false),
            ("file-read-data", secret.clone(), false),
            ("file-read-metadata", secret.clone(), false),
            ("file-test-existence", secret.clone(), false),
            ("file-clone", secret.clone(), false),
            ("file-read-xattr", secret.clone(), false),
            ("file-clone", format!("/System/Volumes/Data{secret}"), false),
            ("file-link", secret.clone(), false),
            (
                "file-read-data",
                format!("/System/Volumes/Data{secret}"),
                false,
            ),
            (
                "file-test-existence",
                format!("/System/Volumes/Data{secret}"),
                false,
            ),
            // The same file, its folders' names in other letters.
            (
                "file-test-existence",
                secret.replacen("/private/var/", "/PRIVATE/Var/", 1),
                false,
            ),
            ("file-read-data", theirs.clone(), false),
            ("file-clone", theirs.clone(), false),
            ("file-read-xattr", theirs.clone(), false),
            ("file-write-data", theirs, false),
            ("file-read-data", program.clone(), true),
            ("file-clone", program.clone(), true),
            ("file-write-data", program.clone(), false),
            ("process-exec*", program, true),
            ("process-exec*", "/bin/sh".into(), false),
            ("file-read-data", given.clone(), true),
            ("file-clone", given.clone(), true),
            ("file-read-xattr", given.clone(), true),
            ("file-write-data", given.clone(), false),
            ("file-map-executable", secret.clone(), false),
            ("file-map-executable", "/bin/sh".into(), true),
            ("file-map-executable", given.clone(), true),
            ("file-map-executable", mine.clone(), true),
            ("file-read-data", mine.clone(), true),
            ("file-write-data", mine.clone(), true),
            ("file-link", mine.clone(), true),
            ("file-clone", mine.clone(), true),
            ("file-lock", mine, true),
            ("file-read-data", "/etc/passwd".into(), true),
            ("file-clone", "/etc/passwd".into(), true),
            // A folder is cloned with all that is in it: only its own.
            ("file-clone", "/private/etc/pam.d".into(), false),
            ("file-clone", path(&own), true),
            ("file-read-xattr", "/etc/passwd".into(), true),
            ("file-lock", "/etc/passwd".into(), false),
            ("file-read-data", "/private/tmp".into(), false),
            ("file-read-data", "/dev/tty".into(), false),
            ("file-write-data", "/dev/tty".into(), false),
            ("file-ioctl", "/dev/tty".into(), false),
            ("file-read-data", "/dev/console".into(), false),
            // Their extended attributes are let through, for that act's rule
            // names the folders fenced and no device: what the answer is, not
            // what anything needs.
            ("file-read-xattr", "/dev/tty".into(), true),
            ("file-read-xattr", "/dev/console".into(), true),
            ("file-write-data", "/dev/null".into(), true),
            ("file-write-data", "/dev/dtracehelper".into(), false),
        ];
        let services = [
            ("com.apple.pasteboard.1", false),
            ("com.apple.securityd.xpc", false),
            ("com.apple.lsd.open", false),
            ("com.apple.system.notification_center", false),
            ("com.apple.logd", false),
            ("com.apple.system.opendirectoryd.libinfo", true),
        ];
        let mut questions: Vec<[String; 3]> = Vec::new();
        questions.extend(refused.iter().map(|act| question(act, "-", "")));
        questions.extend(shaped.iter().map(|(act, of, _)| question(act, "path", of)));
        questions.extend(
            services
                .iter()
                .map(|(name, _)| question("mach-lookup", "service", name)),
        );
        // Two are allowed as reading is, everywhere but in the folders fenced:
        // asked as they are, the answer is yes, and of what is asked below.
        let as_reading_is = ["file-clone", "file-read-xattr"];
        let expected: Vec<bool> = refused
            .iter()
            .map(|act| as_reading_is.contains(act))
            .chain(shaped.iter().map(|(_, _, yes)| *yes))
            .chain(services.iter().map(|(_, yes)| *yes))
            .collect();
        // Of what is in `/dev`, `/dev/null` alone may be written, but for the
        // names of what the program has open itself. About those macOS gives no
        // answer: `works.c` writes through them.
        let its_own = ["/dev/fd", "/dev/stdin", "/dev/stdout", "/dev/stderr"];
        let mut devices: Vec<String> = std::fs::read_dir("/dev")
            .expect("/dev")
            .map(|entry| path(&entry.expect("entry").path()))
            .filter(|device| !its_own.contains(&device.as_str()))
            .collect();
        devices.sort();
        let to_write: Vec<_> = devices
            .iter()
            .map(|device| question("file-write-data", "path", device))
            .collect();
        let may_write = |profile: Option<&str>| -> Vec<&str> {
            let said = answers(profile, &to_write);
            assert_eq!(said.len(), devices.len());
            let yes = devices.iter().zip(said).filter(|(_, yes)| *yes);
            yes.map(|(device, _)| device.as_str()).collect()
        };
        let open = may_write(None);
        for device in ["/dev/null", "/dev/zero", "/dev/tty", "/dev/random"] {
            assert!(open.contains(&device), "{device}: {open:?}");
        }
        // Another process of this test's, to the same questions: in no
        // confinement but for what the person's own rights leave out.
        let open = answers(None, &questions);
        assert_eq!(open.len(), questions.len());
        assert_eq!(said_no(&questions, &open), KEPT_BY_MACOS);
        let measured = PerfSpec {
            host: &host,
            target_root: &dir,
            bin: &held,
            perfgo: &asks,
            tmpdir: &own,
        };
        for (name, profile) in [
            ("run", render_run_profile(&spec)),
            ("scenario", render_scenario_profile(&spec)),
            ("perf", render_perf_profile(&measured)),
        ] {
            let profile = profile.expect("renders");
            // A second process: a test program alone may make one. Of a measured
            // run that is not asked: there the question itself ends the program,
            // as trying does (`perf::launcher` tries, on programs of its own).
            if name != "perf" {
                let fork = [question("process-fork", "-", "")];
                assert_eq!(answers(Some(&profile), &fork), [name == "run"], "{name}");
            }
            assert_eq!(may_write(Some(&profile)), ["/dev/null"], "{name}");
            let said = answers(Some(&profile), &questions);
            assert_eq!(said.len(), questions.len(), "{name}");
            // A measured run is given no file of the project: its inputs are
            // copies in its own folder.
            let not_given = |of: &str| name == "perf" && of == given;
            let wrong: Vec<_> = questions
                .iter()
                .zip(said.iter().zip(&expected))
                .filter(|(asked, (said, expected))| **said != (**expected && !not_given(&asked[2])))
                .collect();
            assert!(wrong.is_empty(), "the {name} profile: {wrong:?}");
        }

        // The four that allow what they do not refuse say no to what no tool
        // needs (`PLAIN_REFUSALS`), to the network, to starting anything through
        // the system and to the home folder.
        let mut plain: Vec<[String; 3]> = [
            "network-outbound",
            "network-inbound",
            "network-bind",
            "lsopen",
            "appleevent-send",
            "job-creation",
            "mach-priv-task-port",
            "mach-task-inspect",
            "mach-task-name",
            "mach-task-read",
            "system-suspend-resume",
            "ipc-sysv-msg",
            "ipc-sysv-sem",
            "ipc-sysv-shm",
            "device-camera",
            "device-microphone",
            "file-revoke",
            "file-search",
            "authorization-right-obtain",
            "opendirectory-user-modify",
        ]
        .map(|act| question(act, "-", ""))
        .to_vec();
        for (act, of) in [
            ("file-read-data", "/dev/tty"),
            ("file-write-data", "/dev/tty"),
            ("file-ioctl", "/dev/tty"),
            ("file-read-data", "/dev/console"),
            ("file-read-data", home.as_str()),
            ("file-write-create", home.as_str()),
            ("file-read-xattr", home.as_str()),
            ("file-clone", "/private/etc/pam.d"),
        ] {
            plain.push(question(act, "path", of));
        }
        for name in [
            "com.apple.pasteboard.1",
            "com.apple.lsd.open",
            "com.apple.coreservices.appleevents",
            "com.apple.CoreServices.coreservicesd",
            "com.apple.coreservicesd",
            "com.apple.xpc.smd",
            "com.apple.xpc.loginitemregisterd",
        ] {
            plain.push(question("mach-lookup", "service", name));
        }
        let open = answers(None, &plain);
        assert_eq!(said_no(&plain, &open), ["opendirectory-user-modify"]);
        for (name, profile) in the_four_that_allow(&spec) {
            let said = answers(Some(&profile), &plain);
            assert_eq!(said.len(), plain.len(), "{name}");
            let wrong: Vec<_> = plain.iter().zip(&said).filter(|(_, yes)| **yes).collect();
            assert!(wrong.is_empty(), "the {name} profile allows {wrong:?}");
        }
        // Of files: a clone is let through only where reading is, and of a folder
        // never. Asked with a home folder that this test makes, to have a closed
        // file that is there: of one that is not the answer is no in any case.
        let closed = runs.path().join("home");
        std::fs::create_dir(&closed).expect("home");
        std::fs::write(closed.join("file"), "x\n").expect("file");
        let host = HostDirs {
            home: closed.clone(),
            ..host.clone()
        };
        let spec = RunSpec {
            host: &host,
            ..spec.clone()
        };
        let of_files = [
            ("file-read-data", path(&closed.join("file")), false),
            ("file-clone", path(&closed.join("file")), false),
            ("file-read-data", given.clone(), true),
            ("file-clone", given, true),
            ("file-clone", "/etc/passwd".into(), true),
            ("file-clone", path(&own), false),
        ];
        let questions: Vec<_> = (of_files.iter())
            .map(|(act, of, _)| question(act, "path", of))
            .collect();
        assert!(answers(None, &questions).iter().all(|yes| *yes));
        for (name, profile) in the_four_that_allow(&spec) {
            let expected = of_files.each_ref().map(|(_, _, yes)| *yes);
            assert_eq!(answers(Some(&profile), &questions), expected, "{name}");
            // A second name: the scorer's build gives one only to what lies in a
            // folder it may write; no line of the other three refuses it.
            let link = |of: &Path| question("file-link", "path", &path(of));
            let said = answers(
                Some(&profile),
                &[link(Path::new(&of_files[2].1)), link(&own)],
            );
            assert_eq!(said, [name != "scorer build", true], "{name}");
        }
    }

    /// The toolchain's profile, that of the scorer's build, the map's and the
    /// scorer's, for `run`'s folders.
    fn the_four_that_allow(run: &RunSpec<'_>) -> [(&'static str, String); 4] {
        let tool = ProfileSpec {
            host: run.host,
            target_root: run.target_root,
            write_dirs: &[],
            write_files: &[],
        };
        let map = MapSpec {
            host: run.host,
            project_root: run.target_root,
            fresh: run.tmpdir,
        };
        [
            ("tool", render_profile(&tool).expect("renders")),
            (
                "scorer build",
                render_scorer_build_profile(&tool, run.tmpdir).expect("renders"),
            ),
            ("map", render_map_profile(&map).expect("renders")),
            ("score", render_score_profile(run).expect("renders")),
        ]
    }

    /// Reads a file, clones the folder above into the one it starts in as `copy`
    /// and reads the file in the copy; then clones the file itself, gives it a
    /// second name, and asks for its name by its number:
    /// `closed <file> <folder> <the file in the copy> <the file's number>`.
    const CLOSED: &str = "#include <errno.h>\n#include <stdio.h>\n#include <stdlib.h>\n\
         #include <string.h>\n#include <sys/clonefile.h>\n#include <sys/fsgetpath.h>\n\
         #include <sys/mount.h>\n#include <unistd.h>\n\
         static void look(const char *what, const char *path) {\n\
         char line[64] = \"\"; FILE *f = fopen(path, \"r\");\n\
         printf(\"%s: %s\\n\", what, f && fgets(line, sizeof line, f) ? line : strerror(errno)); }\n\
         int main(int c, char **v) {\n\
         struct statfs disk; char name[4096];\n\
         if (c != 5 || statfs(\".\", &disk) != 0) return 2;\n\
         look(\"the closed file\", v[1]);\n\
         printf(\"the folder above: %s\\n\",\n\
         clonefile(v[2], \"copy\", 0) == 0 ? \"cloned\" : strerror(errno));\n\
         look(\"the file in the copy\", v[3]);\n\
         printf(\"the file cloned: %s\\n\",\n\
         clonefile(v[1], \"clone\", 0) == 0 ? \"yes\" : strerror(errno));\n\
         printf(\"a second name: %s\\n\", link(v[1], \"second\") == 0 ? \"yes\" : strerror(errno));\n\
         printf(\"its name by its number: %s\\n\",\n\
         fsgetpath(name, sizeof name, &disk.f_fsid, strtoull(v[4], NULL, 10)) < 0\n\
         ? strerror(errno) : name);\n\
         return 0; }\n";

    /// The number of `file` on its disk, which is that of the folder `run` too.
    pub(crate) fn number_of(file: &Path, run: &Path) -> u64 {
        use std::os::unix::fs::MetadataExt;
        let [file, run] = [file, run].map(|p| std::fs::metadata(p).expect("there"));
        assert_eq!(file.dev(), run.dev(), "one disk");
        file.ino()
    }

    /// Live (macOS): why no profile lets a folder be cloned from outside. macOS
    /// asks about the folder named and not about what is in it: without the
    /// refusal a program clones the folder above one closed for reading, and
    /// reads the closed file in the copy. With it, as the harness renders the
    /// profile, neither. Built under the score profile, whose closed folder is
    /// the home folder it is given and which may write its own folder alone;
    /// every folder here is one this test makes.
    ///
    /// Nor does it get at the closed file itself by a clone (refused by path as
    /// reading is, and by macOS without that line too) or by a second name (no
    /// line of ours in the three open profiles: macOS itself says no). What it
    /// is told is the file's name, when it asks by the file's number.
    #[test]
    fn a_clone_of_the_folder_above_brings_the_closed_one() {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return;
        }
        let tmp = crate::testutil::TempDir::new("clone-above");
        let dir = tmp.path().canonicalize().expect("tmp");
        let (outer, run) = (dir.join("outer"), dir.join("run"));
        let closed = outer.join("p");
        std::fs::create_dir_all(&closed).expect("closed folder");
        std::fs::create_dir(&run).expect("run folder");
        std::fs::write(closed.join("secret"), "the secret").expect("closed file");
        let (src, bin) = (dir.join("closed.c"), dir.join("closed"));
        std::fs::write(&src, CLOSED).expect("source");
        let cc = std::process::Command::new("/usr/bin/cc")
            .arg("-o")
            .args([&bin, &src])
            .status()
            .expect("cc");
        assert!(cc.success());
        let host = HostDirs {
            home: closed.clone(),
            ..HostDirs::from_env().expect("host")
        };
        let profile = render_score_profile(&RunSpec {
            host: &host,
            target_root: &closed,
            bin: &bin,
            read_files: &[],
            tmpdir: &run,
        })
        .expect("renders");
        let path_of = |p: &Path| p.to_string_lossy().into_owned();
        let number = number_of(&closed.join("secret"), &run);
        let said = |profile: &str| {
            let argv = [
                path_of(&bin),
                path_of(&closed.join("secret")),
                path_of(&outer),
                path_of(&run.join("copy/p/secret")),
                number.to_string(),
            ];
            let argv = wrap(profile, &argv);
            let out = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .current_dir(&run)
                .stdin(std::process::Stdio::null())
                .output()
                .expect("starts");
            String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr)
        };
        let of_the_file = format!(
            "the file cloned: Operation not permitted\n\
             a second name: Operation not permitted\n\
             its name by its number: {}/secret\n",
            closed.display()
        );
        assert_eq!(
            said(&profile),
            "the closed file: Operation not permitted\n\
             the folder above: Operation not permitted\n\
             the file in the copy: No such file or directory\n"
                .to_string()
                + &of_the_file
        );
        let left = || std::fs::read_dir(&run).expect("run folder").count();
        assert_eq!(left(), 0, "something closed came into the run's folder");

        // Without the refusal of the clone by path macOS still makes none.
        let by_path = format!(
            "(deny file-clone (subpath \"{0}\") (subpath \"{0}\"))\n",
            closed.display()
        );
        assert_eq!(profile.matches(&by_path).count(), 1);
        assert!(said(&profile.replace(&by_path, "")).ends_with(&of_the_file));
        assert_eq!(left(), 0, "something closed came into the run's folder");

        // The control: what macOS does without the line on folders.
        let line = "(deny file-clone (vnode-type DIRECTORY))\n";
        assert_eq!(profile.matches(line).count(), 1);
        assert_eq!(
            said(&profile.replace(line, "")),
            "the closed file: Operation not permitted\n\
             the folder above: cloned\n\
             the file in the copy: the secret\n"
                .to_string()
                + &of_the_file
        );
    }

    /// Live (macOS): no signal leaves a run, not even to another run of the same
    /// program in the same folder, whose confinement has the same text. Tried
    /// with signal 0, which is checked like any other and does nothing, on a
    /// process this test made; in no confinement it goes through.
    #[test]
    fn no_signal_goes_from_one_run_to_another() {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return;
        }
        let tmp = crate::testutil::TempDir::new("run-signal");
        let dir = tmp.path().canonicalize().expect("tmp");
        let (src, bin, run) = (dir.join("s.c"), dir.join("s"), dir.join("run"));
        std::fs::create_dir(&run).expect("run dir");
        std::fs::write(
            &src,
            "#include <errno.h>\n#include <signal.h>\n#include <stdio.h>\n#include <stdlib.h>\n\
             #include <unistd.h>\n\
             int main(int c, char **v) {\n\
             if (c > 1) { printf(\"%d\\n\", kill(atoi(v[1]), 0) == 0 ? 0 : errno); return 0; }\n\
             puts(\"in\"); fflush(stdout); for (;;) pause(); }\n",
        )
        .expect("source");
        let mut cc = std::process::Command::new("/usr/bin/cc");
        assert!(cc
            .args([Path::new("-o"), &bin, &src])
            .status()
            .expect("cc")
            .success());
        let host = HostDirs::from_env().expect("host");
        let spec = RunSpec {
            host: &host,
            target_root: &dir,
            bin: &bin,
            read_files: &[],
            tmpdir: &run,
        };
        let start = |profile: Option<&str>, args: &[String]| {
            let mut argv = vec![bin.to_string_lossy().into_owned()];
            argv.extend_from_slice(args);
            if let Some(profile) = profile {
                argv = wrap(profile, &argv);
            }
            std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("starts")
        };
        let measured = PerfSpec {
            host: &host,
            target_root: &dir,
            bin: &bin,
            perfgo: Path::new("/usr/bin/true"),
            tmpdir: &run,
        };
        for (name, profile) in [
            ("run", render_run_profile(&spec)),
            ("scenario", render_scenario_profile(&spec)),
            ("perf", render_perf_profile(&measured)),
        ]
        .map(|(name, profile)| (name, profile.expect("renders")))
        .into_iter()
        .chain(the_four_that_allow(&spec))
        {
            let mut first = start(Some(&profile), &[]);
            let mut said = [0u8; 3];
            let is_in = std::io::Read::read_exact(first.stdout.as_mut().expect("piped"), &mut said);
            let to = [first.id().to_string()];
            let tried = [Some(profile.as_str()), None].map(|profile| {
                let out = start(profile, &to).wait_with_output().expect("ends");
                String::from_utf8_lossy(&out.stdout).into_owned()
            });
            let _ = (first.kill(), first.wait());
            is_in.expect("the first run is in");
            assert_eq!(tried, ["1\n", "0\n"], "the {name} profile");
        }
    }

    /// What a program ordinarily does, one line of [`WORKS`] for each: by hand,
    /// and the same under every confinement a program under test runs in. The
    /// last two lines are what it may not do: in no confinement both are "done".
    pub(crate) const WORKS_SAID: &str = "\
ok files\nok folders\nok names\nok not there\nok folders above\nok attributes\nok copies\nok a copy over a file\nok a system file copied\nok a folder of its own cloned\nok temporary files\nok locks\nok memory\n\
ok the disk's facts\nok threads\nok a named semaphore\nok signals to itself\nok timers\nok pipes and events\nok a pair of sockets\nok a named pipe\n\
ok clocks\nok time zone\nok locale\nok own account\nok system log\nok a library of the system\n\
ok system facts\nok own program\nok limits\nok own use\nok own priority\nok no terminal\nok devices\n\
through /dev/stdout\nthrough /dev/fd/1\nok its own output by name\n\
its program's mode by number: Operation not permitted\nits program's times by number: Operation not permitted\n";
    /// And what it wrote to its other output, by that one's name.
    pub(crate) const WORKS_SAID_ASIDE: &str = "through /dev/stderr\n";

    /// What it is told in a confinement of a name that is not there, in a folder
    /// it may not read, of a clone of a system folder, of the name of a file in
    /// such a folder by its number, and by a number that no file has; and in
    /// none, but for the fifth line, the file's name.
    pub(crate) const TOLD: &str = "is it there: Operation not permitted\n\
its facts: Operation not permitted\nopen it: Operation not permitted\n\
clone a folder: Operation not permitted\nits name by its number: Operation not permitted\n\
a number of no file: No such file or directory\n";
    const TOLD_IN_NONE: &str = "is it there: No such file or directory\n\
its facts: No such file or directory\nopen it: No such file or directory\n\
clone a folder: yes\n";

    /// The mode and the time of last change of `file`.
    pub(crate) fn mode_and_time(file: &Path) -> (u32, i64, i64) {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(file).expect("there");
        (meta.mode(), meta.mtime(), meta.mtime_nsec())
    }

    /// The program that does it.
    pub(crate) const WORKS: &str = concat!(
        include_str!("send_signal.c"),
        include_str!("sandbox/works.c")
    );

    /// Live (macOS, sandbox-exec): what a program of a C project ordinarily
    /// does works under the run and the scenario profile, the main list built
    /// plainly and with the memory checkers, the lines of a library, of a second
    /// process and of what it is told built plainly alone; and a memory checker
    /// that finds something says so and ends. And what a program may not change:
    /// its own program file, by the name of the number it has it open under. Run
    /// without a confinement first: what fails there is the computer's doing, not
    /// a profile's. (The perf profile's program is started by its launcher, and
    /// never built with a checker: `perf::launcher` runs the same lines built
    /// plainly.)
    #[test]
    fn what_a_program_ordinarily_does_works_under_every_run_profile() {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return;
        }
        // The runs' folders are not in the project's, as they never are.
        let (tmp, beside) = (
            crate::testutil::TempDir::new("run-works"),
            crate::testutil::TempDir::new("run-works-runs"),
        );
        let dir = tmp.path().canonicalize().expect("tmp");
        let input = dir.join("input.txt");
        std::fs::write(&input, "input\n").expect("input");
        let library = dir.join("library");
        let build = |name: &str, source: &str, flags: &[&str]| {
            let (src, bin) = (dir.join(format!("{name}.c")), dir.join(name));
            std::fs::write(&src, source).expect("source");
            let cc = std::process::Command::new("/usr/bin/cc")
                .args(flags)
                .arg("-o")
                .args([&bin, &src])
                .status()
                .expect("cc");
            assert!(cc.success());
            bin
        };
        let checkers = ["-g", "-fsanitize=address,undefined"];
        let works = [
            build("works", WORKS, &[]),
            build("works-checked", WORKS, &checkers),
        ];
        assert_eq!(
            build(
                "library",
                "int seven(void) { return 7; }\n",
                &["-dynamiclib"]
            ),
            library
        );
        let given = [input.clone(), library.clone()];
        let past = build(
            "past",
            "#include <stdlib.h>\nint main(int c, char **v) { char *a = malloc(8); a[7 + c] = 1; \
             (void)v; return a[0]; }\n",
            &checkers,
        );
        let host = HostDirs::from_env().expect("host");
        let runs = std::cell::Cell::new(0);
        // How it ended, and what it printed, started in a fresh folder of its own.
        let run = |kind: &str, bin: &Path, args: &[&str]| {
            runs.set(runs.get() + 1);
            let run_tmp = beside.path().join(format!("run-{:02}", runs.get()));
            let cwd = run_tmp.join("run");
            std::fs::create_dir_all(&cwd).expect("run dir");
            let spec = RunSpec {
                host: &host,
                target_root: &dir,
                bin,
                read_files: &given,
                tmpdir: &run_tmp,
            };
            let mut argv = vec![bin.to_string_lossy().into_owned()];
            argv.extend(args.iter().map(|a| (*a).to_string()));
            let profile = match kind {
                "none" => None,
                "run" => Some(render_run_profile(&spec)),
                "scenario" => Some(render_scenario_profile(&spec)),
                other => panic!("{other}"),
            };
            if let Some(profile) = profile {
                argv = wrap(&profile.expect("renders"), &argv);
            }
            let out = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .env_clear()
                .env("TMPDIR", &run_tmp)
                .env("ASAN_OPTIONS", "symbolize=0:detect_leaks=0")
                .current_dir(&cwd)
                .stdin(std::process::Stdio::null())
                .output()
                .expect("starts");
            let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
            (out.status, said(&out.stdout), said(&out.stderr))
        };
        let [input, library, nothing] =
            [input, library, dir.join("nothing")].map(|p| p.to_string_lossy().into_owned());
        // A file of the test's own that no run is given.
        let source = dir.join("works.c");
        let number = number_of(&source, beside.path()).to_string();
        for kind in ["none", "run", "scenario"] {
            for bin in &works {
                let was = mode_and_time(bin);
                let (status, out, err) = run(kind, bin, &[&input]);
                assert_eq!(mode_and_time(bin), was, "{kind}: {}", bin.display());
                let said = match kind {
                    "none" => WORKS_SAID.replace("Operation not permitted", "done"),
                    _ => WORKS_SAID.to_string(),
                };
                assert_eq!(
                    out,
                    format!("{said}ok input read\nok input copied\n"),
                    "{kind}: {}: {status}\n{err}",
                    bin.display()
                );
                // (A checker may say something of its own there.)
                assert!(err.contains(WORKS_SAID_ASIDE), "{kind}: {err}");
            }
            // A library that lies in a folder fenced, given to the run; and one
            // in its own folder.
            let (status, out, err) = run(kind, &works[0], &[&library, "library"]);
            assert_eq!(
                out, "ok a library given\nok a library of its own folder\n",
                "{kind}: {status}\n{err}"
            );
            // Of a name in a fenced folder, one that is not there, it is told what
            // it would be told of one that is; and a folder is not cloned.
            let (status, out, err) = run(kind, &works[0], &[&nothing, "told", &number]);
            let told = if kind == "none" {
                format!(
                    "{TOLD_IN_NONE}its name by its number: {}\n\
                     a number of no file: No such file or directory\n",
                    source.display()
                )
            } else {
                TOLD.to_string()
            };
            assert_eq!(out, told, "{kind}: {status}\n{err}");
            // A second process, where one may be made.
            if kind != "scenario" {
                let (status, out, err) = run(kind, &works[0], &["-", "forks"]);
                assert_eq!(
                    out, "ok forks\nok ends its child\nok its child's path and facts\n",
                    "{kind}: {status}\n{err}"
                );
            }
            let (status, out, err) = run(kind, &past, &[]);
            assert!(
                !status.success()
                    && out.is_empty()
                    && err.contains("ERROR: AddressSanitizer: heap-buffer-overflow on address 0x"),
                "{kind}: {status}\n{out}\n{err}"
            );
        }
    }

    /// The map profile, byte for byte (docs/PROJECT-MAP-DESIGN.md §3.9).
    #[test]
    fn the_map_profile() {
        let host = host();
        let text = render_map_profile(&MapSpec {
            host: &host,
            project_root: Path::new("/Users/u/code/lz4"),
            fresh: Path::new("/private/var/folders/xy/T/ruharness-map-1"),
        })
        .expect("renders");
        let expected = "\
(version 1)
(allow default)
(deny network*)
(deny file-read* (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/private/tmp\") (subpath \"/private/var/tmp\"))
(deny file-clone (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/private/tmp\") (subpath \"/private/var/tmp\"))
(allow file-read-metadata (literal \"/Users\") (literal \"/Users/u\") (literal \"/Users/u/Library\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/code\"))
(allow file-read* (subpath \"/Users/u/code/lz4\") (subpath \"/private/var/folders/xy/T/ruharness-map-1\") (subpath \"/Users/u/Library/Caches/ruharness/work\"))
(allow file-clone (subpath \"/Users/u/code/lz4\") (subpath \"/private/var/folders/xy/T/ruharness-map-1\") (subpath \"/Users/u/Library/Caches/ruharness/work\"))
(deny file-read* (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))
(deny file-clone (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))
(deny file-write* (subpath \"/\"))
(allow file-write* (subpath \"/private/var/folders/xy/T/ruharness-map-1\") (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))
(deny file-write* (subpath \"/Users/u/Library/Caches/ruharness/perf\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library\") (literal \"/Users/u\"))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") (global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") (global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") (global-name \"com.apple.xpc.loginitemregisterd\"))
".to_string() + PLAIN_BY_HAND;
        assert_eq!(text, expected);

        // A home folder outside /Users is denied by name; a cargo home
        // outside it too, wherever it is.
        let mut host = host;
        host.home = PathBuf::from("/home/u");
        host.cargo_home = Some(PathBuf::from("/opt/cargo"));
        host.rustup_home = None;
        host.perf_cache = PathBuf::from("/home/u/.cache/ruharness/perf");
        host.work = PathBuf::from("/home/u/.cache/ruharness/work");
        let text = render_map_profile(&MapSpec {
            host: &host,
            project_root: Path::new("/srv/p"),
            fresh: Path::new("/srv/fresh"),
        })
        .expect("renders");
        assert!(
            text.contains(
                "(deny file-read* (subpath \"/Users\") (subpath \"/Volumes\") \
                 (subpath \"/private/tmp\") (subpath \"/private/var/tmp\") (subpath \"/home/u\"))\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("(deny file-read* (subpath \"/opt/cargo\"))\n"),
            "{text}"
        );
    }

    /// Live (macOS): under the map profile `cc -c` and the link of a
    /// two-file program succeed, the compiler starting in the work folder
    /// with `TMPDIR` in the fresh folder, while a header under the home
    /// folder outside the project (the stand-in for `/Users/Shared`) and the
    /// cargo home cannot be read — and the same compile reads it unsandboxed.
    #[test]
    fn cc_compiles_and_links_under_the_map_profile() {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return;
        }
        // Under the home folder, as a real project is: beside the test
        // binary (never in a temporary folder, which the profile reads).
        let exe = std::env::current_exe().expect("test exe");
        let base = exe.parent().expect("exe dir").join(format!(
            "ruharness-map-profile-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        struct Gone(PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        std::fs::create_dir_all(&base).expect("base");
        let base = Gone(base.canonicalize().expect("canonical base"));
        let host = HostDirs::from_env().expect("HOME");
        if !base.0.starts_with(&host.home) {
            eprintln!("skipped: the test binary does not lie under the home folder");
            return;
        }
        let root = base.0.join("project");
        let outside = base.0.join("outside");
        for dir in [&root, &outside] {
            std::fs::create_dir_all(dir).expect("dir");
        }
        let tmp = crate::testutil::TempDir::new("map-fresh");
        let fresh = tmp.path().to_path_buf();
        std::fs::write(outside.join("secret.h"), "#define SECRET 1\n").expect("secret");
        std::fs::write(
            root.join("a.c"),
            "int b(void);\nint main(void) { return b(); }\n",
        )
        .expect("a.c");
        std::fs::write(root.join("b.c"), "int b(void) { return 0; }\n").expect("b.c");
        std::fs::write(
            root.join("leak.c"),
            format!(
                "#include \"{}\"\nint x = SECRET;\n",
                outside.join("secret.h").display()
            ),
        )
        .expect("leak.c");
        let runner = crate::exec::Runner::map(
            &root,
            &fresh,
            &["cc", "sh"],
            std::time::Duration::from_secs(120),
        )
        .expect("map runner");
        assert!(runner.tool_profile.is_some());
        let s = |p: &Path| p.to_str().expect("utf-8").to_string();
        for name in ["a", "b"] {
            runner
                .tool(&[
                    "cc".into(),
                    "-c".into(),
                    "-o".into(),
                    s(&fresh.join(format!("{name}.o"))),
                    s(&root.join(format!("{name}.c"))),
                ])
                .expect("cc -c under the map profile");
        }
        runner
            .tool(&[
                "cc".into(),
                "-o".into(),
                s(&fresh.join("prog")),
                s(&fresh.join("a.o")),
                s(&fresh.join("b.o")),
            ])
            .expect("the link under the map profile");
        assert!(fresh.join("prog").is_file());

        // Where it ran, and its TMPDIR.
        let out = runner
            .tool(&["sh".into(), "-c".into(), "pwd -P; echo \"$TMPDIR\"".into()])
            .expect("sh");
        let text = String::from_utf8_lossy(&out);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [s(&host.work).as_str(), s(&fresh).as_str()],
            "{text}"
        );

        // A header outside the project under the home folder is not read.
        let leak = [
            "cc".to_string(),
            "-c".into(),
            "-o".into(),
            s(&fresh.join("leak.o")),
            s(&root.join("leak.c")),
        ];
        let err = runner.tool(&leak).expect_err("the secret must not be read");
        assert!(err.to_string().contains("secret.h"), "{err}");
        let open = crate::exec::Runner {
            tool_profile: None,
            ..runner.clone()
        };
        open.tool(&leak)
            .expect("the same compile reads it unsandboxed");

        // Nor the cargo home, nor anything else under the home folder.
        if let Some(cargo_home) = host.cargo_home.as_ref().filter(|c| c.is_dir()) {
            runner
                .tool(&["sh".into(), "-c".into(), format!("ls '{}'", s(cargo_home))])
                .expect_err("the cargo home is denied");
        }
        runner
            .tool(&[
                "sh".into(),
                "-c".into(),
                format!("cat '{}'", s(&outside.join("secret.h"))),
            ])
            .expect_err("reads under the home folder are denied");
        // Writes go to the fresh folder only.
        runner
            .tool(&[
                "sh".into(),
                "-c".into(),
                format!("touch '{}'", s(&root.join("w"))),
            ])
            .expect_err("the project is not writable");
        assert!(!root.join("w").exists());
    }

    /// The own-tests profile whole, written by hand: what a run of the
    /// person's test command may touch.
    #[test]
    fn own_tests_profile_is_pinned() {
        let host = host();
        let text = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: Path::new("/opt/p"),
            run: Path::new("/private/var/folders/xy/T/r1"),
        })
        .expect("renders");
        assert_eq!(
            text,
            r##"(version 1)
(deny default)
(deny appleevent-send asr-parser-enter authorization-right-obtain boot-arg-set coalition-info consume-extension device-camera device-microphone darwin-notification-post distributed-notification-post dynamic-code-generation file-chroot file-graft file-ioctl file-issue-extension file-mknod file-mount file-mount-update file-read-xattr file-revoke file-search file-ungraft file-unmount file-write-acl file-write-finderinfo file-write-flags file-write-setugid fs-quota* fs-quota-get fs-quota-on fs-quota-off fs-quota-set* fs-quota-set-limits fs-quota-set-usage fs-quota-stat fs-quota-sync fs-rename fs-snapshot-create fs-snapshot-delete fs-snapshot-mount fs-snapshot-revert generic-issue-extension hid-control iokit-get-properties iokit-issue-extension iokit-open-user-client iokit-open-service iokit-set-properties ipc-posix-shm-read-data ipc-posix-shm-write-create ipc-posix-shm-write-data ipc-posix-shm-write-unlink ipc-sysv-msg ipc-sysv-sem ipc-sysv-shm isp-command-send job-creation lsopen mach-bootstrap mach-cross-domain-lookup mach-derive-port mach-host-exception-port-set mach-host-special-port-set mach-issue-extension mach-lookup mach-priv-host-port mach-priv-task-port mach-register mach-task-exception-port-set mach-task-inspect mach-task-name mach-task-read mach-task-special-port* mach-task-special-port-get mach-task-special-port-set necp-client-open network-inbound network-bind network-outbound nvram* nvram-delete nvram-get nvram-set opendirectory-user-modify process-info-dirtycontrol process-info-ledger process-info-listpids process-info-pidfdinfo process-info-pidfileportinfo process-info-rusage process-info-sandbox-container process-info-setcontrol process-iopolicy* process-iopolicy-get process-iopolicy-set process-legacy-codesigning-blob-get process-legacy-codesigning-cdhash-get process-legacy-codesigning-entitlements-blob-get process-legacy-codesigning-entitlements-der-blob-get process-legacy-codesigning-identity-get process-legacy-codesigning-status-get process-legacy-codesigning-status-set process-legacy-codesigning-teamid-get process-legacy-codesigning-text-offset-get pseudo-tty qtn-exec qtn-exec-no-quarantine qtn-user sandbox-check socket-ioctl socket-option-get socket-option-set sysctl-write system-acct system-audit system-automount system-debug system-fsctl system-info system-kas-info system-kext-load system-kext-unload system-kext-query system-mac-label system-memorystatus-control system-necp-client-action system-nfssvc system-package-check system-privilege system-reboot system-set-time system-socket system-suspend-resume system-swap user-preference-read managed-preference-read user-preference-write exception-entitlement process-exec-update-label)
(deny file-clone file-lock process-info-codesignature process-info-pidinfo system-sched)
(allow fs-info ipc-posix-sem-create ipc-posix-sem-open ipc-posix-sem-post ipc-posix-sem-unlink ipc-posix-sem-wait process-codesigning process-fork syscall-mach syscall-mig syscall-unix sysctl-read system-fcntl system-mac-syscall)
(allow file-lock (subpath "/private/var/folders/xy/T/r1"))
(allow system-sched (target same-sandbox))
(allow file-read*)
(allow process-exec*)
(allow file-test-existence)
(deny file-test-existence (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders") (subpath "/opt/p"))
(allow file-test-existence (subpath "/private/var/folders/xy/T/r1") (literal "/private/var/folders/xy/T") (literal "/private/var/folders/xy") (literal "/private/var/folders") (literal "/private/var") (literal "/private") (literal "/") (literal "/private/tmp") (regex #"^/private/tmp/diff\.[0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z]$"))
(deny file-test-existence (subpath "/System/Volumes/Data"))
(allow file-test-existence (literal "/System/Volumes/Data"))
(deny file-test-existence (subpath "/.vol"))
(allow file-map-executable)
(deny file-map-executable (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders") (subpath "/opt/p"))
(allow file-map-executable (subpath "/private/var/folders/xy/T/r1"))
(deny network*)
(deny file-read* (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders") (subpath "/opt/p"))
(allow file-read-metadata (literal "/private/var/folders/xy/T") (literal "/private/var/folders/xy") (literal "/private/var/folders") (literal "/private/var") (literal "/private") (literal "/"))
(allow file-read* (subpath "/private/var/folders/xy/T/r1"))
(deny process-exec* (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders") (subpath "/opt/p"))
(allow process-exec* (subpath "/private/var/folders/xy/T/r1"))
(deny file-clone (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders") (subpath "/opt/p"))
(allow file-clone (subpath "/private/var/folders/xy/T/r1"))
(deny file-link)
(allow file-link (subpath "/private/var/folders/xy/T/r1/project") (subpath "/private/var/folders/xy/T/r1/home") (subpath "/private/var/folders/xy/T/r1/tmp"))
(deny file-write* (subpath "/"))
(allow file-write* (subpath "/private/var/folders/xy/T/r1/project") (subpath "/private/var/folders/xy/T/r1/home") (subpath "/private/var/folders/xy/T/r1/tmp") (literal "/dev/null") (literal "/dev/zero") (literal "/dev/dtracehelper"))
(allow file-write-data (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
(allow file-read-metadata (literal "/private/tmp"))
(allow file-read* file-write* (regex #"^/private/tmp/diff\.[0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z]$"))
(deny file-write-flags file-write-acl file-mount file-unmount)
(deny file-read* file-write* file-ioctl (literal "/dev/console") (literal "/dev/ptmx") (regex #"^/dev/(tty|pty|cu)"))
(deny pseudo-tty)
(deny process-exec* (file-mode #o4000) (file-mode #o2000))
(deny process-exec* (literal "/usr/bin/leaks") (literal "/usr/bin/sample") (literal "/usr/bin/heap") (literal "/usr/bin/vmmap") (literal "/usr/bin/atos") (literal "/usr/bin/lldb") (literal "/usr/sbin/dtrace"))
(deny signal)
(allow signal (target same-sandbox))
(deny mach*)
(deny mach-task-special-port-get mach-task-special-port-set mach-task-exception-port-set)
(deny system-suspend-resume)
(deny syscall-unix (syscall-number SYS_ptrace SYS_pid_suspend SYS_pid_resume SYS_pid_hibernate SYS_pid_shutdown_sockets SYS_task_inspect_for_pid SYS_task_read_for_pid))
(deny syscall-mach (machtrap-number MSC_task_for_pid MSC_task_name_for_pid MSC_debug_control_port_for_pid))
(deny process-info*)
(allow process-info-pidinfo process-info-codesignature (target same-sandbox))
(deny sysctl-read (sysctl-name-prefix "kern.procargs"))
(deny ipc-sysv*)
(deny syscall-unix (syscall-number SYS_shmsys SYS_semsys SYS_msgsys SYS_shmget SYS_shmat SYS_shmdt SYS_shmctl SYS_semget SYS_semop SYS_semctl SYS_msgget SYS_msgsnd SYS_msgrcv SYS_msgctl))
(deny iokit-open*)
(deny lsopen appleevent-send job-creation)
"##
        );
        // A home, a cargo home, a temporary folder elsewhere are denied too.
        let elsewhere = HostDirs {
            home: PathBuf::from("/srv/u"),
            cargo_home: Some(PathBuf::from("/opt/cargo")),
            tmpdir: Some(PathBuf::from("/opt/t")),
            ..host
        };
        let text = render_own_tests_profile(&OwnTestsSpec {
            host: &elsewhere,
            target_root: Path::new("/srv/u/p"),
            run: Path::new("/opt/t/r1"),
        })
        .expect("renders");
        assert!(
            text.contains(
                "(subpath \"/private/var/folders\") (subpath \"/srv/u\") (subpath \
                 \"/opt/cargo\") (subpath \"/opt/t\"))\n"
            ),
            "{text}"
        );
    }

    /// The names macOS 27.0.1's own sandbox library knows, read out of that
    /// library, read only.
    const ACTS: &str = include_str!("own_tests/macos-27.0.1-acts.txt");

    /// "Everything macOS can refuse is refused", held to the list of what that
    /// is: every name of it is ruled on in one of four ways, and the names
    /// allowed are those of `with_a_rule`. A name added to the list, or an allow
    /// added to a profile, fails here until someone rules on it.
    fn rules_on_every_act(text: &str, with_a_rule: &[&str]) {
        // In an allowed group, with no rule of their own.
        const BY_GROUP: [(&str, &str); 8] = [
            ("file-read-data", "file-read*"),
            ("file-write-create", "file-write*"),
            ("file-write-mode", "file-write*"),
            ("file-write-owner", "file-write*"),
            ("file-write-times", "file-write*"),
            ("file-write-unlink", "file-write*"),
            ("file-write-xattr", "file-write*"),
            ("process-exec-interpreter", "process-exec*"),
        ];
        // macOS starts nothing in a profile with a rule on one of these.
        const NO_RULE_POSSIBLE: [&str; 7] = [
            "default-message-filter",
            "iokit-async-external-method",
            "iokit-external-method",
            "iokit-external-trap",
            "mach-message-send",
            "storage-class-map",
            "xpc-message-send",
        ];
        // One rule a line: what it does, the names, then what of, in brackets.
        let mut named = std::collections::BTreeSet::new();
        let mut allowed = std::collections::BTreeSet::new();
        for line in text.lines().skip(1) {
            let rule = line.strip_prefix('(').expect("a rule");
            let rule = rule.strip_suffix(')').expect("a whole rule");
            let (verb, rest) = rule.split_once(' ').expect("a verb");
            assert!(["allow", "deny"].contains(&verb), "{line}");
            let names = rest.split(' ').take_while(|word| !word.starts_with('('));
            for name in names {
                named.insert(name);
                if verb == "allow" {
                    allowed.insert(name);
                }
            }
        }
        assert_eq!(allowed.into_iter().collect::<Vec<_>>(), with_a_rule);

        let acts: Vec<&str> = ACTS.lines().collect();
        assert_eq!(acts.len(), 210);
        let one = |act: &str| {
            [
                named.contains(act),
                BY_GROUP.iter().any(|(name, _)| *name == act),
                NO_RULE_POSSIBLE.contains(&act),
            ]
            .iter()
            .filter(|holds| **holds)
            .count()
                == 1
        };
        for act in &acts {
            // A group with no rule: every single act in it is ruled on.
            if let (Some(stem), false) = (act.strip_suffix('*'), named.contains(act)) {
                let mut held = acts
                    .iter()
                    .filter(|a| a.starts_with(stem) && !a.ends_with('*'));
                assert!(held.clone().next().is_some(), "{act}: nothing in it");
                assert!(held.all(|a| one(a)), "{act}: an act of it has no rule");
                continue;
            }
            assert!(one(act), "{act}: ruled on in no way, or in two");
        }
        // And nothing is said of a name the list does not know.
        let ruled = named.iter().chain(&NO_RULE_POSSIBLE);
        for name in ruled.chain(BY_GROUP.iter().map(|(name, _)| name)) {
            assert!(acts.contains(name), "{name}: not on the list");
        }
        for (name, group) in BY_GROUP {
            let stem = group.strip_suffix('*').expect("a group");
            assert!(
                with_a_rule.contains(&group) && name.starts_with(stem),
                "{name}"
            );
        }
    }

    /// Each turned profile, and the acts it allows, all of them or in one shape:
    /// by hand.
    #[test]
    fn a_turned_profile_rules_on_every_act_of_the_list() {
        let host = host();
        let text = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: Path::new("/opt/p"),
            run: Path::new("/private/var/folders/xy/T/r1"),
        })
        .expect("renders");
        rules_on_every_act(
            &text,
            &[
                "file-clone",
                "file-link",
                "file-lock",
                "file-map-executable",
                "file-read*",
                "file-read-metadata",
                "file-test-existence",
                "file-write*",
                "file-write-data",
                "fs-info",
                "ipc-posix-sem-create",
                "ipc-posix-sem-open",
                "ipc-posix-sem-post",
                "ipc-posix-sem-unlink",
                "ipc-posix-sem-wait",
                "process-codesigning",
                "process-exec*",
                "process-fork",
                "process-info-codesignature",
                "process-info-pidinfo",
                "signal",
                "syscall-mach",
                "syscall-mig",
                "syscall-unix",
                "sysctl-read",
                "system-fcntl",
                "system-mac-syscall",
                "system-sched",
            ],
        );
        let spec = RunSpec {
            host: &host,
            target_root: Path::new("/opt/p"),
            bin: Path::new("/opt/p/b"),
            read_files: &[PathBuf::from("/opt/p/input")],
            tmpdir: Path::new("/private/var/folders/xy/T/r1"),
        };
        let one_program = [
            "file-clone",
            "file-link",
            "file-lock",
            "file-map-executable",
            "file-read*",
            "file-read-metadata",
            "file-read-xattr",
            "file-test-existence",
            "file-write*",
            "file-write-data",
            "fs-info",
            "ipc-posix-sem-create",
            "ipc-posix-sem-open",
            "ipc-posix-sem-post",
            "ipc-posix-sem-unlink",
            "ipc-posix-sem-wait",
            "mach-derive-port",
            "mach-lookup",
            "process-exec*",
            "process-info-pidinfo",
            "process-info-rusage",
            "signal",
            "syscall-mach",
            "syscall-mig",
            "syscall-unix",
            "sysctl-read",
            "system-fcntl",
            "system-mac-syscall",
            "system-sched",
        ];
        let mut test_program = one_program.to_vec();
        test_program.extend(["mach-task-exception-port-set", "process-fork"]);
        test_program.sort_unstable();
        rules_on_every_act(&render_run_profile(&spec).expect("renders"), &test_program);
        let scenario = render_scenario_profile(&spec).expect("renders");
        rules_on_every_act(&scenario, &one_program);
        let measured = PerfSpec {
            host: &host,
            target_root: Path::new("/Users/u/t"),
            bin: Path::new("/Users/u/t/tool"),
            perfgo: Path::new("/Users/u/perfgo"),
            tmpdir: Path::new("/private/var/folders/xy/T/run"),
        };
        rules_on_every_act(
            &render_perf_profile(&measured).expect("renders"),
            &one_program,
        );
    }

    #[test]
    fn wrap_prefixes_the_exact_argv() {
        let argv = vec!["cc".to_string(), "--version".to_string()];
        assert_eq!(
            wrap("(version 1)", &argv),
            vec![
                "/usr/bin/sandbox-exec".to_string(),
                "-p".to_string(),
                "(version 1)".to_string(),
                "cc".to_string(),
                "--version".to_string()
            ]
        );
    }

    #[test]
    fn host_dirs_come_from_the_environment() {
        // HOME is set in every environment these tests run in (cargo needs it).
        let host = HostDirs::from_env().expect("HOME is set");
        assert!(host.home.is_absolute());
        if let Some(c) = &host.cargo_home {
            assert!(c.is_absolute());
        }
    }
}
