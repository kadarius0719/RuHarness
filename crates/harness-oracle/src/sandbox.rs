//! The oracle sandbox (docs/SCHEMAS.md "Trust boundaries"): on macOS every
//! build and every run of target- or model-derived code is wrapped in
//! `/usr/bin/sandbox-exec` with a generated SBPL profile.
//!
//! Two profile shapes:
//! - the **tool profile** ([`render_profile`]) for `cc`/`cargo`/`rustc`/`nm`:
//!   network denied, reads under the user's home denied except the target
//!   root, the Rust toolchain dirs and the harness's work folder (every tool
//!   child's working folder), writes confined to explicitly listed
//!   locations and temp;
//! - the **map profile** ([`render_map_profile`], docs/PROJECT-MAP-DESIGN.md
//!   §3.9) for the project map's compiler: network denied, reads of
//!   `/Users`, `/Volumes`, `/private/tmp` and `/private/var/tmp` denied
//!   except the project root and one fresh folder, the cargo and rustup
//!   homes denied wherever they are, and writes only to that fresh folder;
//! - the **run profile** ([`render_run_profile`], M4 R1 run confinement) for
//!   every binary the oracle built: network denied, `exec` of nothing but
//!   the binary itself, reads denied under the user's home AND under the
//!   target root except the binary and explicitly listed input files, and
//!   writes confined to one fresh per-run temp dir. A candidate can thereby
//!   no longer read an earlier run's output (e.g. the build dir's
//!   `drv_c.out`) and replay it.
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

/// What one class of child process may touch.
#[derive(Debug, Clone)]
pub(crate) struct ProfileSpec<'a> {
    /// Host directories.
    pub host: &'a HostDirs,
    /// Canonical target root (always readable).
    pub target_root: &'a Path,
    /// True for toolchain invocations (`cargo`, `rustc`, `cc`, `nm`): also
    /// allows reading the Rust toolchain dirs and the narrow rustup/cargo
    /// path-walk exceptions. False for built binaries, which need neither.
    pub toolchain: bool,
    /// Canonical directories the child may write beneath.
    pub write_dirs: &'a [PathBuf],
    /// Canonical single files the child may create or write.
    pub write_files: &'a [PathBuf],
}

/// Render the SBPL profile for `spec`. SBPL is last-match-wins, so each
/// `deny` is followed by the narrower `allow`s that carve exceptions from it.
pub(crate) fn render_profile(spec: &ProfileSpec<'_>) -> Result<String, Error> {
    let home = spec.host.home.as_path();
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n");
    out.push_str(&format!(
        "(deny file-read* (subpath {}))\n",
        sbpl_string(home)?
    ));

    let mut read_roots: Vec<&Path> = vec![spec.target_root];
    // What a child may write it may read back: the harness's own folders
    // (a features map's random folder holds the probe header every compile
    // `-include`s) and the temp dir its compiler's own temp files go to —
    // under the home folder too (review: a TMPDIR there broke every build).
    // Only one the home denial hides and no read root holds already; never
    // a TMPDIR that is the home folder or holds it.
    let tmp = spec.host.tmpdir.as_deref().filter(|t| !home.starts_with(t));
    for dir in spec.write_dirs.iter().map(PathBuf::as_path).chain(tmp) {
        if dir.starts_with(home) && !read_roots.iter().any(|r| dir.starts_with(r)) {
            read_roots.push(dir);
        }
    }
    if spec.toolchain {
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
    }

    out.push_str("(allow file-read*");
    for root in &read_roots {
        out.push_str(&format!(" (subpath {})", sbpl_string(root)?));
    }
    out.push_str(")\n");
    if spec.toolchain {
        if let Some(cargo_home) = &spec.host.cargo_home {
            // CARGO_HOME is readable for the toolchain's sake, but registry
            // tokens live there too. An offline, dependency-free build never
            // needs them, and target-controlled build steps (a hostile
            // `.cargo/config.toml` wrapper, a build script) must not see them.
            out.push_str("(deny file-read*");
            for name in ["credentials.toml", "credentials"] {
                out.push_str(&format!(
                    " (literal {})",
                    sbpl_string(&cargo_home.join(name))?
                ));
            }
            out.push_str(")\n");
        }
    }

    out.push_str("(deny file-write* (subpath \"/\"))\n(allow file-write*");
    for dir in spec.write_dirs {
        out.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
    }
    for file in spec.write_files {
        out.push_str(&format!(" (literal {})", sbpl_string(file)?));
    }
    // Temp dirs (canonical spellings: /tmp and /var are symlinks into
    // /private on macOS) and the three device nodes toolchains write to.
    out.push_str(" (subpath \"/private/tmp\") (subpath \"/private/var/folders\")");
    if let Some(tmp) = &spec.host.tmpdir {
        out.push_str(&format!(" (subpath {})", sbpl_string(tmp)?));
    }
    out.push_str(
        " (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))\n",
    );
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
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
/// fresh folder and three device nodes; nothing started through the system.
pub(crate) fn render_map_profile(spec: &MapSpec<'_>) -> Result<String, Error> {
    let home = spec.host.home.as_path();
    let mut denied: Vec<&Path> = MAP_DENIED_READS.iter().map(Path::new).collect();
    if !denied.iter().any(|d| home.starts_with(d)) {
        denied.push(home);
    }
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n(deny file-read*");
    for dir in &denied {
        out.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
    }
    out.push_str(")\n");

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
    out.push_str("(allow file-read*");
    for root in read_roots {
        out.push_str(&format!(" (subpath {})", sbpl_string(root)?));
    }
    out.push_str(")\n");
    let homes: Vec<&Path> = [&spec.host.cargo_home, &spec.host.rustup_home]
        .into_iter()
        .flatten()
        .map(PathBuf::as_path)
        .collect();
    if !homes.is_empty() {
        out.push_str("(deny file-read*");
        for dir in homes {
            out.push_str(&format!(" (subpath {})", sbpl_string(dir)?));
        }
        out.push_str(")\n");
    }
    out.push_str(&format!(
        "(deny file-write* (subpath \"/\"))\n(allow file-write* (subpath {}) \
         (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))\n",
        sbpl_string(spec.fresh)?
    ));
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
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
    /// The fresh, canonical per-run temp dir: the only writable location.
    pub tmpdir: &'a Path,
}

/// Render the run profile for `spec`. SBPL is last-match-wins, so each deny
/// precedes the narrower allows that carve its exceptions:
/// - `exec` of anything but the binary is denied (the allow is also what
///   lets `sandbox-exec` start it);
/// - reads under the home directory and under the target root are denied,
///   except the binary, the listed inputs and the run's own temp dir;
/// - writes are denied everywhere but the run's temp dir and three device
///   nodes (`/dev/null`, `/dev/tty`, `/dev/dtracehelper`).
pub(crate) fn render_run_profile(spec: &RunSpec<'_>) -> Result<String, Error> {
    let bin = sbpl_string(spec.bin)?;
    let tmp = sbpl_string(spec.tmpdir)?;
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n");
    out.push_str("(deny process-exec*)\n");
    out.push_str(&format!("(allow process-exec (literal {bin}))\n"));
    out.push_str(&format!(
        "(deny file-read* (subpath {}) (subpath {}))\n",
        sbpl_string(&spec.host.home)?,
        sbpl_string(spec.target_root)?
    ));
    out.push_str(&format!("(allow file-read* (literal {bin})"));
    for file in spec.read_files {
        out.push_str(&format!(" (literal {})", sbpl_string(file)?));
    }
    out.push_str(&format!(" (subpath {tmp}))\n"));
    out.push_str(&format!(
        "(deny file-write* (subpath \"/\"))\n(allow file-write* (subpath {tmp}) \
         (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))\n"
    ));
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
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
    /// The run's fresh, canonical temp dir: the only writable location.
    pub tmpdir: &'a Path,
}

/// The perf profile (§3.4): the scenario profile with `exec` allowed for
/// exactly perfgo and the side's program, reads of exactly those two and
/// the run's temp dir under the home folder and the target, no signal but
/// to itself, a fork killed on trying, and no program started for it by the
/// system ([`NO_STARTS_THROUGH_THE_SYSTEM`]).
pub(crate) fn render_perf_profile(spec: &PerfSpec<'_>) -> Result<String, Error> {
    let bin = sbpl_string(spec.bin)?;
    let perfgo = sbpl_string(spec.perfgo)?;
    let tmp = sbpl_string(spec.tmpdir)?;
    let mut out = String::new();
    out.push_str("(version 1)\n(allow default)\n(deny network*)\n");
    out.push_str("(deny process-exec*)\n");
    out.push_str(&format!(
        "(allow process-exec (literal {perfgo}) (literal {bin}))\n"
    ));
    out.push_str(&format!(
        "(deny file-read* (subpath {}) (subpath {}))\n",
        sbpl_string(&spec.host.home)?,
        sbpl_string(spec.target_root)?
    ));
    out.push_str(&format!(
        "(allow file-read* (literal {bin}) (literal {perfgo}) (subpath {tmp}))\n"
    ));
    out.push_str(&format!(
        "(deny file-write* (subpath \"/\"))\n(allow file-write* (subpath {tmp}) \
         (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))\n"
    ));
    out.push_str(&harness_dirs_tail(spec.host)?);
    out.push_str(
        "(deny signal)\n(allow signal (target self))\n(deny process-fork (with send-signal SIGKILL))\n",
    );
    out.push_str(NO_STARTS_THROUGH_THE_SYSTEM);
    Ok(out)
}

/// What stops a sandboxed program from having the system start a program
/// for it — started by launchd, outside the sandbox and the program's group,
/// so it would outlive the run with the person's own rights: opening an app,
/// a document or a web address (LaunchServices), sending Apple events, and
/// submitting a launchd job are denied, and so is reaching the services
/// that do them (LaunchServices and Core Services, the Apple event server,
/// login items and helper registration). A plain C or Rust program uses
/// none of them; other same-user services stay reachable (named in
/// SCHEMAS' perf trust boundaries). The perf profile ends with it.
pub(crate) const NO_STARTS_THROUGH_THE_SYSTEM: &str = "\
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") \
(global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") \
(global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") \
(global-name \"com.apple.xpc.loginitemregisterd\"))
";

/// The scenario run's profile (docs/FEATURES-DESIGN.md §4.1 step 4): the run
/// profile, plus no signal to any process but itself (`(target others)`
/// alone would mean "outside the run's process group", which the run can
/// change) and no fork — applied to the C side and the mixed side alike.
pub(crate) fn render_scenario_profile(spec: &RunSpec<'_>) -> Result<String, Error> {
    let mut out = render_run_profile(spec)?;
    out.push_str(SCENARIO_PROFILE_TAIL);
    Ok(out)
}

/// What a scenario run's profile adds to the run profile.
pub(crate) const SCENARIO_PROFILE_TAIL: &str =
    "(deny signal)\n(allow signal (target self))\n(deny process-fork)\n";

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
/// its `HOME` and its `TMPDIR`. The one file it may write elsewhere is in
/// [`OWN_TESTS_ELSEWHERE`].
pub(crate) const OWN_TESTS_WRITTEN: [&str; 3] = ["project", "home", "tmp"];

/// Render the profile of a run of a project's own tests. It is turned the other
/// way round from the other profiles here: everything macOS can refuse is
/// refused, and an act is allowed only because a line that must work fails
/// without it. The lines are harness-cli's `tests/fixtures/own-tests-needs.sh`;
/// each act was taken out alone on macOS 27.0.1 (`mach-lookup` and the like
/// never put in).
///
/// How such a text is read, found by trying it on scratch files, and nothing
/// here may be changed without it:
/// - a rule on ONE act holds against every rule on a group of acts (`mach*`,
///   `file-read*`), whatever their order. Of rules on the same name, one that
///   says of what (a path, a target) holds against one that does not, whatever
///   their order too, and the last wins among those that say. So reading, writing and starting programs are allowed
///   by their group, for the group's refusals below to hold; an act allowed by
///   its own name has its refusals by its own name too;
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
/// redirects to, and the one file of macOS's `diff`.
const OWN_TESTS_ELSEWHERE: &str = r##" (literal "/dev/null") (literal "/dev/zero") (literal "/dev/dtracehelper") (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
(allow file-read-metadata (literal "/private/tmp"))
(allow file-read* file-write* (regex #"^/private/tmp/diff\.[0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z][0-9A-Za-z]$"))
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
        let expected = "\
(version 1)
(allow default)
(deny network*)
(deny process-exec*)
(allow process-exec (literal \"/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo\") (literal \"/Users/u/t/migration/build/.perf/bin/p001/tool\"))
(deny file-read* (subpath \"/Users/u\") (subpath \"/Users/u/t\"))
(allow file-read* (literal \"/Users/u/t/migration/build/.perf/bin/p001/tool\") (literal \"/Users/u/Library/Caches/ruharness/perf/perf-launcher-1-ab/perfgo\") (subpath \"/private/var/folders/xy/T/ruharness-perf-1\"))
(deny file-write* (subpath \"/\"))
(allow file-write* (subpath \"/private/var/folders/xy/T/ruharness-perf-1\") (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))
(deny file-write* (subpath \"/Users/u/Library/Caches/ruharness/perf\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library\") (literal \"/Users/u\"))
(deny signal)
(allow signal (target self))
(deny process-fork (with send-signal SIGKILL))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") (global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") (global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") (global-name \"com.apple.xpc.loginitemregisterd\"))
";
        assert_eq!(text, expected);
    }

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
            toolchain: true,
            write_dirs: &write_dirs,
            write_files: &write_files,
        })
        .expect("renders");
        let expected = "\
(version 1)
(allow default)
(deny network*)
(deny file-read* (subpath \"/Users/u\"))
(allow file-read-metadata (literal \"/Users/u\") (literal \"/Users/u/Library\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library/Caches/ruharness\"))
(allow file-read* (subpath \"/Users/u/t\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))
(deny file-read* (literal \"/Users/u/.cargo/credentials.toml\") (literal \"/Users/u/.cargo/credentials\"))
(deny file-write* (subpath \"/\"))
(allow file-write* (subpath \"/Users/u/t/migration/build/u1\") (subpath \"/Users/u/t/migration/units/u1/c/target\") (literal \"/Users/u/t/migration/units/u1/c/Cargo.lock\") (subpath \"/private/tmp\") (subpath \"/private/var/folders\") (subpath \"/private/var/folders/xy/T\") (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))
(deny file-write* (subpath \"/Users/u/Library/Caches/ruharness/perf\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library\") (literal \"/Users/u\"))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") (global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") (global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") (global-name \"com.apple.xpc.loginitemregisterd\"))
";
        assert_eq!(text, expected);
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
            toolchain: true,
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
            toolchain: false,
            write_dirs: &[],
            write_files: &[],
        })
        .expect("renders");
        assert!(
            text.contains("(allow file-read* (subpath \"/Users/u/t\"))\n"),
            "{text}"
        );
    }

    #[test]
    fn a_non_toolchain_profile_reads_only_the_target_root() {
        let host = host();
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/Users/u/code/t"),
            toolchain: false,
            write_dirs: &[],
            write_files: &[],
        })
        .expect("renders");
        assert!(text.contains("(deny network*)"), "{text}");
        assert!(!text.contains("process-exec"), "{text}");
        assert!(
            text.contains("(allow file-read* (subpath \"/Users/u/code/t\"))\n"),
            "{text}"
        );
        assert!(!text.contains(".cargo"), "{text}");
        assert!(!text.contains(".rustup"), "{text}");
        assert!(!text.contains("file-read-metadata"), "{text}");
        assert!(!text.contains("rust-toolchain"), "{text}");
    }

    #[test]
    fn ancestors_outside_home_get_no_rules() {
        let host = host();
        let text = render_profile(&ProfileSpec {
            host: &host,
            target_root: Path::new("/private/tmp/t"),
            toolchain: true,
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
            toolchain: true,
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
            toolchain: false,
            write_dirs: &write_dirs,
            write_files: &[],
        })
        .expect_err("injection attempt must fail");
        assert!(err.to_string().contains("sandbox"), "{err}");
    }

    /// The whole run profile, byte for byte: exec only the binary, no reads
    /// under home or the target root beyond the binary, the listed inputs and
    /// the run's temp dir, writes only to that temp dir.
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
        let expected = "\
(version 1)
(allow default)
(deny network*)
(deny process-exec*)
(allow process-exec (literal \"/Users/u/t/migration/build/u1/drv_rs\"))
(deny file-read* (subpath \"/Users/u\") (subpath \"/Users/u/t\"))
(allow file-read* (literal \"/Users/u/t/migration/build/u1/drv_rs\") (literal \"/Users/u/t/migration/build/u1/sample_text.txt\") (subpath \"/private/var/folders/xy/T/ruharness-run-1-0\"))
(deny file-write* (subpath \"/\"))
(allow file-write* (subpath \"/private/var/folders/xy/T/ruharness-run-1-0\") (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))
(deny file-write* (subpath \"/Users/u/Library/Caches/ruharness/perf\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library\") (literal \"/Users/u\"))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") (global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") (global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") (global-name \"com.apple.xpc.loginitemregisterd\"))
";
        assert_eq!(text, expected);

        // A target root outside the home directory is denied just the same.
        let text = render_run_profile(&RunSpec {
            host: &host,
            target_root: Path::new("/private/var/folders/xy/T/target"),
            bin: Path::new("/private/var/folders/xy/T/target/b"),
            read_files: &[],
            tmpdir: Path::new("/private/var/folders/xy/T/run"),
        })
        .expect("renders");
        assert!(
            text.contains("(subpath \"/private/var/folders/xy/T/target\"))\n"),
            "{text}"
        );
        assert!(!text.contains("/private/tmp"), "{text}");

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

    /// Live (macOS, sandbox-exec): a program under any of verify's profiles
    /// — the run profile, the scenario profile built on it, and the tool
    /// profile — can have nothing started for it by the system either: the
    /// gap the perf review found in these profiles, closed by the same rule.
    /// Each profile is asked on its own: the scenario profile's text has no
    /// golden of its own, so only this run shows it keeps the rule.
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
            toolchain: false,
            write_dirs: std::slice::from_ref(&run_tmp),
            write_files: &[],
        };
        for (name, profile) in [
            ("run", render_run_profile(&run)),
            ("scenario", render_scenario_profile(&run)),
            ("tool", render_profile(&tool)),
        ] {
            let profile = profile.expect("renders");
            let argv = wrap(&profile, &[bin.to_string_lossy().into_owned()]);
            let out = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .output()
                .expect("sandbox-exec");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                "lsopen 1\nappleevent-send 1\njob-creation 1\nlsd 1\n",
                "the {name} profile: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    /// What a program ordinarily does, one line of [`WORKS`] for each: by hand,
    /// and the same under every confinement a program under test runs in.
    pub(crate) const WORKS_SAID: &str = "\
ok files\nok folders\nok names\nok not there\nok folders above\nok attributes\nok copies\nok temporary files\nok locks\nok memory\n\
ok the disk's facts\nok threads\nok signals to itself\nok timers\nok pipes and events\n\
ok clocks\nok time zone\nok locale\nok own account\nok system log\nok a library of the system\n\
ok system facts\nok own program\nok limits\nok own use\nok own priority\nok no terminal\nok devices\n";

    /// The program that does it.
    pub(crate) const WORKS: &str = include_str!("sandbox/works.c");

    /// Live (macOS, sandbox-exec): what a program of a C project ordinarily
    /// does works under every profile such a program runs in, built plainly and
    /// with the memory checkers; and a memory checker that finds something says
    /// so and ends. Run without a confinement first: what fails there is the
    /// computer's doing, not a profile's. (The perf profile's program is
    /// started by its launcher: `perf::launcher` has the same test.)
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
                read_files: std::slice::from_ref(&input),
                tmpdir: &run_tmp,
            };
            let mut argv = vec![bin.to_string_lossy().into_owned()];
            argv.extend(args.iter().map(|a| (*a).to_string()));
            let profile = match kind {
                "none" => None,
                "run" => Some(render_run_profile(&spec)),
                "scenario" => Some(render_scenario_profile(&spec)),
                "tool" => Some(render_profile(&ProfileSpec {
                    host: &host,
                    target_root: &dir,
                    toolchain: false,
                    write_dirs: std::slice::from_ref(&run_tmp),
                    write_files: &[],
                })),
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
        let input = input.to_string_lossy().into_owned();
        for kind in ["none", "run", "scenario", "tool"] {
            for bin in &works {
                let (status, out, err) = run(kind, bin, &[&input]);
                assert_eq!(
                    out,
                    format!("{WORKS_SAID}ok input read\nok input copied\n"),
                    "{kind}: {}: {status}\n{err}",
                    bin.display()
                );
            }
            // A second process, where one may be made.
            if kind != "scenario" {
                let (status, out, err) = run(kind, &works[0], &["-", "forks"]);
                assert_eq!(
                    out, "ok forks\nok ends its child\n",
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
(allow file-read-metadata (literal \"/Users\") (literal \"/Users/u\") (literal \"/Users/u/Library\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/code\"))
(allow file-read* (subpath \"/Users/u/code/lz4\") (subpath \"/private/var/folders/xy/T/ruharness-map-1\") (subpath \"/Users/u/Library/Caches/ruharness/work\"))
(deny file-read* (subpath \"/Users/u/.cargo\") (subpath \"/Users/u/.rustup\"))
(deny file-write* (subpath \"/\"))
(allow file-write* (subpath \"/private/var/folders/xy/T/ruharness-map-1\") (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))
(deny file-write* (subpath \"/Users/u/Library/Caches/ruharness/perf\") (subpath \"/Users/u/Library/Caches/ruharness/work\") (literal \"/Users/u/Library/Caches/ruharness\") (literal \"/Users/u/Library/Caches\") (literal \"/Users/u/Library\") (literal \"/Users/u\"))
(deny lsopen appleevent-send job-creation)
(deny mach-lookup (global-name-prefix \"com.apple.coreservices.\") (global-name-prefix \"com.apple.CoreServices.\") (global-name \"com.apple.coreservicesd\") (global-name-prefix \"com.apple.lsd.\") (global-name \"com.apple.xpc.smd\") (global-name \"com.apple.xpc.loginitemregisterd\"))
";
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
(allow file-write* (subpath "/private/var/folders/xy/T/r1/project") (subpath "/private/var/folders/xy/T/r1/home") (subpath "/private/var/folders/xy/T/r1/tmp") (literal "/dev/null") (literal "/dev/zero") (literal "/dev/dtracehelper") (literal "/dev/stdout") (literal "/dev/stderr") (subpath "/dev/fd"))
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
    /// allowed are those written here. A name added to the list, or an allow
    /// added to the profile, fails here until someone rules on it.
    #[test]
    fn own_tests_profile_rules_on_every_act_of_the_list() {
        // In an allowed group, with no rule of their own.
        const BY_GROUP: [(&str, &str); 9] = [
            ("file-read-data", "file-read*"),
            ("file-write-create", "file-write*"),
            ("file-write-data", "file-write*"),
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
        const ALLOWED: [&str; 27] = [
            "file-clone",
            "file-link",
            "file-lock",
            "file-map-executable",
            "file-read*",
            "file-read-metadata",
            "file-test-existence",
            "file-write*",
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
        ];
        let host = host();
        let text = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: Path::new("/opt/p"),
            run: Path::new("/private/var/folders/xy/T/r1"),
        })
        .expect("renders");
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
        assert_eq!(allowed.into_iter().collect::<Vec<_>>(), ALLOWED);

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
            assert!(ALLOWED.contains(&group) && name.starts_with(stem), "{name}");
        }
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
