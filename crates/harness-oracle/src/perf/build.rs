//! perf's builds (docs/PERF-DESIGN.md §3.2): as verify builds them — the C
//! with `-O2 -ffp-contract=off` through the same `cc` invocation, its
//! objects compiled once into `.perf/obj/`, each side one link into its
//! slot; every object, staticlib and binary hashed after its build, each
//! object and staticlib checked before every link that uses it and each
//! binary before every run; the scratch folders made by helpers that
//! refuse links.

use crate::exec::Runner;
use crate::{inside, Base, CcInvocation, FileArgs};
use harness_core::error::Error;
use harness_core::ledger::Ledger;
use std::path::{Path, PathBuf};

/// perf's scratch folder in `migration/build/`, made fresh each run.
pub(crate) const PERF_BUILD_DIR: &str = ".perf";
/// The kept outputs of behaves-differently rows, in `migration/build/`.
pub(crate) const PERF_OUT_DIR: &str = harness_core::perf::PERF_OUT_DIR;
/// The runs' logs, in `migration/build/` (build note 29): never recreated
/// by the `.perf` helper, the last [`KEPT_LOGS`] kept.
pub(crate) const PERF_LOGS_DIR: &str = "perf-logs";
/// How many run logs are kept.
pub(crate) const KEPT_LOGS: usize = 20;
/// Most units a plan may hold for perf's slots: the results files' own cap
/// on a list of units, so the two cannot drift.
pub(crate) const MAX_SLOTS: usize = harness_core::perf::results::MAX_UNITS;

/// A plan of more than [`MAX_SLOTS`] units is refused by name, before
/// anything is selected or built (§3.2): no slot, no results row and no
/// left-out list can then outgrow the cap.
pub(crate) fn check_plan_size(units: usize) -> Result<(), Error> {
    if units > MAX_SLOTS {
        return Err(Error::InvalidPlan(format!(
            "perf measures a plan of at most {MAX_SLOTS} units — this plan has {units}"
        )));
    }
    Ok(())
}

/// The ledger's `build/` resolved inside the target root (made when
/// missing).
fn build_root(ledger: &Ledger) -> Result<PathBuf, Error> {
    let raw = ledger.build_dir();
    std::fs::create_dir_all(&raw).map_err(|e| Error::io(&raw, e))?;
    inside("perf", "ledger build dir", &raw, ledger.target_root())
}

/// A folder in `migration/build/`: a link or a non-folder in its place is
/// removed; `fresh` empties it too. Canonical and contained.
fn build_folder(ledger: &Ledger, name: &str, fresh: bool) -> Result<PathBuf, Error> {
    let build_root = build_root(ledger)?;
    let raw = build_root.join(name);
    match std::fs::symlink_metadata(&raw) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
            std::fs::remove_file(&raw).map_err(|e| Error::io(&raw, e))?
        }
        Ok(_) if fresh => std::fs::remove_dir_all(&raw).map_err(|e| Error::io(&raw, e))?,
        Ok(_) => {}
        Err(_) => {}
    }
    if !raw.is_dir() {
        std::fs::create_dir(&raw).map_err(|e| Error::io(&raw, e))?;
    }
    inside("perf", name, &raw, &build_root)
}

/// `migration/build/.perf/`, made fresh.
pub(crate) fn perf_scratch(ledger: &Ledger) -> Result<PathBuf, Error> {
    build_folder(ledger, PERF_BUILD_DIR, true)
}

/// `migration/build/.perf-out/`, kept between runs.
pub(crate) fn perf_out(ledger: &Ledger) -> Result<PathBuf, Error> {
    build_folder(ledger, PERF_OUT_DIR, false)
}

/// `migration/build/perf-logs/`, kept between runs; the oldest logs past
/// [`KEPT_LOGS`] are removed.
pub(crate) fn perf_logs(ledger: &Ledger) -> Result<PathBuf, Error> {
    let dir = build_folder(ledger, PERF_LOGS_DIR, false)?;
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)
        .map_err(|e| Error::io(&dir, e))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    logs.sort();
    let extra = logs.len().saturating_sub(KEPT_LOGS.saturating_sub(1));
    for (_, path) in logs.into_iter().take(extra) {
        let _ = std::fs::remove_file(path);
    }
    Ok(dir)
}

/// A folder inside a resolved folder (a link or file in its place
/// removed), canonical and contained.
pub(crate) fn sub_folder(parent: &Path, name: &str) -> Result<PathBuf, Error> {
    let raw = parent.join(name);
    match std::fs::symlink_metadata(&raw) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
            std::fs::remove_file(&raw).map_err(|e| Error::io(&raw, e))?
        }
        _ => {}
    }
    if !raw.is_dir() {
        std::fs::create_dir_all(&raw).map_err(|e| Error::io(&raw, e))?;
    }
    inside("perf", name, &raw, parent)
}

/// A side's slot (§3.2): `.perf/bin/<slot>/<name>`, four characters each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// `p000`: the C.
    C,
    /// `p001`…`p999`: the unit at that 1-based plan position.
    Unit(usize),
    /// `pall`: the program as it stands.
    AsItStands,
}

impl Slot {
    /// The slot's folder name; a plan position past [`MAX_SLOTS`] is refused
    /// by name.
    pub(crate) fn name(self) -> Result<String, Error> {
        match self {
            Slot::C => Ok("p000".into()),
            Slot::AsItStands => Ok("pall".into()),
            Slot::Unit(n) if (1..=MAX_SLOTS).contains(&n) => Ok(format!("p{n:03}")),
            Slot::Unit(_) => Err(Error::InvalidPlan(format!(
                "perf measures a plan of at most {MAX_SLOTS} units"
            ))),
        }
    }
}

/// A file perf built, with its bytes' blake3 taken right after the build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hashed {
    pub path: PathBuf,
    pub digest: String,
}

impl Hashed {
    /// Hash `path` now.
    pub(crate) fn new(path: &Path) -> Result<Hashed, Error> {
        Ok(Hashed {
            path: path.to_path_buf(),
            digest: harness_core::hash::file_hash(path)?,
        })
    }

    /// Refuse when the file changed since it was built.
    pub(crate) fn check(&self) -> Result<(), Error> {
        let now = harness_core::hash::file_hash(&self.path)?;
        if now == self.digest {
            Ok(())
        } else {
            Err(Error::Invariant(format!(
                "{} changed after perf built it — measure again",
                self.path.display()
            )))
        }
    }
}

/// How a build's compiles and link run: the judge's own flags (a level,
/// the sanitizers) for every compile and the link, and whether a failure is
/// an `Err` (a harness-side build) or evidence (`Ok(Err(first lines))`).
#[derive(Clone, Copy)]
pub(crate) struct Compile<'a> {
    pub runner: &'a Runner,
    pub cflags: &'a [String],
    pub strict: bool,
}

impl Compile<'_> {
    fn cc(&self, inv: &CcInvocation<'_>) -> Result<Result<(), String>, Error> {
        if self.strict {
            crate::cc_compile(self.runner, inv).map(Ok)
        } else {
            crate::cc_outcome(self.runner, inv)
        }
    }
}

/// verify's whole-program build: every `.c` of `inputs` compiled to an
/// object with its own arguments ([`Base::file_args`]), then one link with
/// the other inputs and the target's `extra_link_args` (shared by verify's
/// whole-program and feature steps and by perf). A failure is an `Err`.
pub(crate) fn whole_cc_into(
    base: &Base,
    link_args: &[String],
    runner: &Runner,
    out: &Path,
    inputs: &[PathBuf],
) -> Result<(), Error> {
    let compile = Compile {
        runner,
        cflags: &[],
        strict: true,
    };
    build_program(&compile, base, link_args, out, inputs, &|c| {
        base.file_args(c)
    })?
    .map_err(Error::Invariant)
}

/// `out`'s folder and file name; `Err` when it names no file.
fn out_parts(out: &Path) -> Result<(&Path, &str), Error> {
    match (out.parent(), out.file_name().and_then(|n| n.to_str())) {
        (Some(parent), Some(name)) => Ok((parent, name)),
        _ => Err(Error::Invariant(format!(
            "{}: not a file to build",
            out.display()
        ))),
    }
}

/// The scratch folder of the build of `out`: `<out>.obj/`, made when
/// missing. [`build_program`] compiles its objects there and removes it
/// once the link succeeds; a caller may put a harness-written source there
/// first (the test program's [`crate::stdout_by_line`]), gone with it.
pub(crate) fn object_folder(out: &Path) -> Result<PathBuf, Error> {
    let (parent, name) = out_parts(out)?;
    sub_folder(parent, &format!("{name}.obj"))
}

/// The oracle's one build of a program from several inputs
/// (docs/PROJECT-MAP-DESIGN.md §3.7): each `.c` of `inputs` compiled alone
/// into `<out>.obj/` with the arguments `args_of` gives it, then one link
/// of the inputs in their order — objects in their sources' places, the
/// other inputs (staticlibs, objects built before) as they are — with
/// `link_args` after them. `<out>.obj/` is removed once the link succeeds.
/// The compiles run [`crate::pool::build_workers`] at a time, each with
/// its own arguments; a failure is the first failing file's in file order,
/// as one compile after another would give it.
pub(crate) fn build_program(
    compile: &Compile<'_>,
    base: &Base,
    link_args: &[String],
    out: &Path,
    inputs: &[PathBuf],
    args_of: &dyn Fn(&Path) -> Result<FileArgs, Error>,
) -> Result<Result<(), String>, Error> {
    let how = How {
        prebuilt: &|_| None,
        workers: crate::pool::build_workers(),
        objects_after: AfterLink::Remove,
    };
    Ok(build_program_with(compile, base, link_args, out, inputs, args_of, &how)?.map(|_| ()))
}

/// What becomes of `<out>.obj/` once the link succeeds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AfterLink {
    /// Removed, as every build but the kept C program's does.
    Remove,
    /// Left for the caller (the kept C program moves it,
    /// [`crate::kept_c`]).
    Keep,
}

/// How [`build_program_with`] gets each object.
pub(crate) struct How<'a> {
    /// An object compiled before for a C file, with its digest: copied into
    /// `<out>.obj/` under the name this build gives it, never compiled again
    /// (the kept C program's, [`crate::kept_c`]).
    pub prebuilt: &'a dyn Fn(&Path) -> Option<Hashed>,
    /// How many compiles run at once ([`pool`]).
    pub workers: usize,
    /// What becomes of `<out>.obj/` after a successful link.
    pub objects_after: AfterLink,
}

/// [`build_program`] with its objects got as `how` says. `Ok(Ok(objects))`
/// (one per C source of `inputs`, in their order) when it linked.
pub(crate) fn build_program_with(
    compile: &Compile<'_>,
    base: &Base,
    link_args: &[String],
    out: &Path,
    inputs: &[PathBuf],
    args_of: &dyn Fn(&Path) -> Result<FileArgs, Error>,
    how: &How<'_>,
) -> Result<Result<Vec<Hashed>, String>, Error> {
    out_parts(out)?;
    let mut sources: Vec<(PathBuf, FileArgs)> = Vec::new();
    for input in inputs.iter().filter(|p| is_c_source(p)) {
        sources.push((input.clone(), args_of(input)?));
    }
    let (objects, obj_dir) = if sources.is_empty() {
        (Vec::new(), None)
    } else {
        let obj_dir = object_folder(out)?;
        match objects_for(compile, &sources, &obj_dir, how)? {
            Ok(objects) => (objects, Some(obj_dir)),
            Err(words) => return Ok(Err(words)),
        }
    };
    for built in &objects {
        built.check()?;
    }
    let mut next = objects.iter();
    let mut link_inputs = Vec::with_capacity(inputs.len());
    for input in inputs {
        if is_c_source(input) {
            if let Some(object) = next.next() {
                link_inputs.push(object.path.clone());
            }
        } else {
            link_inputs.push(input.clone());
        }
    }
    // Several staticlibs (a unit's and the pieces it calls,
    // docs/BEYOND-LEAVES-DESIGN.md §2) are grouped where the linker is GNU
    // ld's kind, as perf's program as it stands is.
    let (link_inputs, mut tail) = if cfg!(target_os = "macos") {
        (link_inputs, Vec::new())
    } else {
        split_staticlibs(link_inputs)?
    };
    tail.extend(link_args.iter().cloned());
    let args = base.link_file_args();
    let linked = compile.cc(&CcInvocation {
        args: &args,
        cflags: compile.cflags,
        quiet: true,
        out,
        inputs: &link_inputs,
        libs: &tail,
    })?;
    // The objects served their one link: a successful build leaves no copy
    // of the program's objects behind (a failed one keeps them to look at),
    // unless the caller keeps them.
    if let (Ok(()), Some(dir), AfterLink::Remove) = (&linked, &obj_dir, how.objects_after) {
        std::fs::remove_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    Ok(linked.map(|()| objects))
}

/// The objects of `sources` in `obj_dir`, in their order: a prebuilt one
/// copied in under the name this build gives it (its digest kept, so the
/// check before the link compares the copy with the object as it was
/// built), every other one compiled, `how.workers` at a time.
fn objects_for(
    compile: &Compile<'_>,
    sources: &[(PathBuf, FileArgs)],
    obj_dir: &Path,
    how: &How<'_>,
) -> Result<Result<Vec<Hashed>, String>, Error> {
    let mut slots: Vec<Option<Hashed>> = Vec::with_capacity(sources.len());
    let mut to_compile: Vec<usize> = Vec::new();
    for (i, (c, _)) in sources.iter().enumerate() {
        match (how.prebuilt)(c) {
            Some(kept) => {
                let copy = obj_dir.join(object_name(i, c)?);
                // A copy, never a link: a later step that may write this
                // folder cannot reach the kept object through it.
                let _ = std::fs::remove_file(&copy);
                std::fs::copy(&kept.path, &copy).map_err(|e| Error::io(&copy, e))?;
                slots.push(Some(Hashed {
                    path: copy,
                    digest: kept.digest,
                }));
            }
            None => {
                slots.push(None);
                to_compile.push(i);
            }
        }
    }
    let cflags = compile_cflags(compile);
    let compiled = pool(to_compile.len(), how.workers, &|j| {
        let i = to_compile[j];
        let (c, args) = &sources[i];
        compile_one(compile, &cflags, i, c, args, obj_dir)
    })?;
    match compiled {
        Ok(objects) => {
            for (i, object) in to_compile.into_iter().zip(objects) {
                slots[i] = Some(object);
            }
            Ok(Ok(slots.into_iter().flatten().collect()))
        }
        Err(words) => Ok(Err(words)),
    }
}

/// The judge's pool, results in job order, the first failure in job order
/// ([`crate::pool::in_order`]).
pub(crate) use crate::pool::in_order as pool;

/// `-Wl,--start-group <libs…> -Wl,--end-group`: GNU ld then searches the
/// staticlibs again until nothing new resolves, whatever their order.
fn group_args(libs: &[PathBuf]) -> Result<Vec<String>, Error> {
    let mut tail = vec!["-Wl,--start-group".to_string()];
    for lib in libs {
        tail.push(crate::path_str(lib)?.to_string());
    }
    tail.push("-Wl,--end-group".into());
    Ok(tail)
}

/// `inputs` without its staticlibs, and the staticlibs grouped
/// ([`group_args`]) — when there are two or more; else as they were.
fn split_staticlibs(inputs: Vec<PathBuf>) -> Result<(Vec<PathBuf>, Vec<String>), Error> {
    let is_lib = |p: &PathBuf| p.extension().and_then(|e| e.to_str()) == Some("a");
    if inputs.iter().filter(|p| is_lib(p)).count() < 2 {
        return Ok((inputs, Vec::new()));
    }
    let (libs, rest): (Vec<PathBuf>, Vec<PathBuf>) = inputs.into_iter().partition(is_lib);
    Ok((rest, group_args(&libs)?))
}

/// A C source the build compiles to an object first.
pub(crate) fn is_c_source(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()) == Some("c")
}

/// Compile each C file once into `obj_dir` (`<n>-<stem>.o`, `n` its place
/// in `c_files` from 001), with the arguments [`Base::file_args`] gives it;
/// `Ok(Err(first lines))` when the compiler ran and failed — a set-up
/// failure of the C, in its own words. The place keeps two files with one
/// base name (a top-level link to a same-named file in a subfolder) apart,
/// as verify's single compile does.
pub(crate) fn compile_objects(
    base: &Base,
    runner: &Runner,
    c_files: &[PathBuf],
    obj_dir: &Path,
) -> Result<Result<Vec<Hashed>, String>, Error> {
    let mut sources = Vec::with_capacity(c_files.len());
    for c in c_files {
        sources.push((c.clone(), base.file_args(c)?));
    }
    let compile = Compile {
        runner,
        cflags: &[],
        strict: false,
    };
    compile_objects_with(&compile, &sources, obj_dir)
}

/// [`compile_objects`] with each file's arguments given and `compile`'s
/// flags: every object hashed right after its build.
pub(crate) fn compile_objects_with(
    compile: &Compile<'_>,
    sources: &[(PathBuf, FileArgs)],
    obj_dir: &Path,
) -> Result<Result<Vec<Hashed>, String>, Error> {
    let mut out = Vec::with_capacity(sources.len());
    let cflags = compile_cflags(compile);
    for (i, (c, args)) in sources.iter().enumerate() {
        match compile_one(compile, &cflags, i, c, args, obj_dir)? {
            Ok(object) => out.push(object),
            Err(words) => return Ok(Err(words)),
        }
    }
    Ok(Ok(out))
}

/// The flags every object's compile gets: `compile`'s, then `-c`.
fn compile_cflags(compile: &Compile<'_>) -> Vec<String> {
    let mut cflags = compile.cflags.to_vec();
    cflags.push("-c".to_string());
    cflags
}

/// The object of the C file `c` at place `i` (from 0) of a build's C
/// files: `<NNN>-<stem>.o`, `NNN` from 001.
pub(crate) fn object_name(i: usize, c: &Path) -> Result<String, Error> {
    let stem = c
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| Error::Invariant(format!("{}: not a UTF-8 name", c.display())))?;
    Ok(format!("{:03}-{stem}.o", i + 1))
}

/// Compile `c` (place `i`) into `obj_dir` with `cflags` (from
/// [`compile_cflags`]) and its `args`; the object hashed right after.
fn compile_one(
    compile: &Compile<'_>,
    cflags: &[String],
    i: usize,
    c: &Path,
    args: &FileArgs,
    obj_dir: &Path,
) -> Result<Result<Hashed, String>, Error> {
    let obj = obj_dir.join(object_name(i, c)?);
    let input = c.to_path_buf();
    let inv = CcInvocation {
        args,
        cflags,
        quiet: true,
        out: &obj,
        inputs: std::slice::from_ref(&input),
        libs: &[],
    };
    if let Err(words) = compile.cc(&inv)? {
        return Ok(Err(words));
    }
    Ok(Ok(Hashed::new(&obj)?))
}

/// Link one side into `slot_dir/<name>`: `objects` and `libs` (staticlibs,
/// in order) with the target's `extra_link_args`; `group` wraps the
/// staticlibs in `--start-group … --end-group` (GNU ld). Every object and
/// staticlib is first checked against the hash taken right after its build
/// (§3.2 *Build* step 2): one that a later build step changed is refused
/// ("… changed after perf built it — measure again"). `Ok(Err(first
/// lines))` when the link ran and failed.
pub(crate) fn link_side(
    base: &Base,
    link_args: &[String],
    runner: &Runner,
    out: &Path,
    objects: &[Hashed],
    libs: &[Hashed],
    group: bool,
) -> Result<Result<Hashed, String>, Error> {
    for built in objects.iter().chain(libs) {
        built.check()?;
    }
    let mut inputs: Vec<PathBuf> = objects.iter().map(|h| h.path.clone()).collect();
    let mut tail: Vec<String> = Vec::new();
    let lib_paths: Vec<PathBuf> = libs.iter().map(|h| h.path.clone()).collect();
    if group && libs.len() > 1 {
        tail = group_args(&lib_paths)?;
    } else {
        inputs.extend(lib_paths);
    }
    tail.extend(link_args.iter().cloned());
    let args = base.link_file_args();
    let inv = CcInvocation {
        args: &args,
        cflags: &[],
        quiet: true,
        out,
        inputs: &inputs,
        libs: &tail,
    };
    match crate::cc_outcome(runner, &inv)? {
        Ok(()) => Ok(Ok(Hashed::new(out)?)),
        Err(words) => Ok(Err(words)),
    }
}

/// The C files a unit's program keeps: every one of `c_files` but the
/// unit's `replaces` — or the (0-based) index of the first entry that
/// names no file among them, which would make the program the C alone
/// (verify's whole-program and feature steps refuse it the same way).
pub(crate) fn kept_c_files(
    c_files: &[PathBuf],
    replaces: &[PathBuf],
) -> Result<Vec<PathBuf>, usize> {
    if let Some(i) = replaces.iter().position(|r| !c_files.contains(r)) {
        return Err(i);
    }
    Ok(c_files
        .iter()
        .filter(|c| !replaces.contains(c))
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C built from objects compiled once and linked into a slot runs
    /// as verify's one-step build does; a unit's program links its
    /// staticlib in place of its `replaces`.
    #[test]
    fn objects_once_then_a_link_per_side() {
        let bench = crate::testutil::ToolBench::new("perf-build");
        let root = bench.root().canonicalize().expect("root");
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(&p, text).expect("write");
        };
        put(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        );
        put(
            "src/main.c",
            "#include <stdio.h>\nint unit(int);\nint main(void) { printf(\"%d\\n\", unit(41)); return 0; }\n",
        );
        put("src/unit.c", "int unit(int x) { return x + 1; }\n");
        harness_core::adopt::testing::adopt(&root);
        let target = harness_core::TargetContext::load(&root).expect("target");
        let base = Base::resolve(&target, "perf", &["cc"]).expect("base");
        let scratch = perf_scratch(&harness_core::ledger::Ledger::new(&root)).expect("scratch");
        let obj = sub_folder(&scratch, "obj").expect("obj");
        let c_files = crate::program_c_files_in(&base, "perf").expect("c files");
        let objects = compile_objects(&base, bench.runner(), &c_files, &obj)
            .expect("runs")
            .expect("compiles");
        assert_eq!(objects.len(), 2);
        let slot =
            sub_folder(&scratch, &format!("bin/{}", Slot::C.name().expect("slot"))).expect("slot");
        let c = link_side(
            &base,
            &[],
            bench.runner(),
            &slot.join("tool"),
            &objects,
            &[],
            false,
        )
        .expect("runs")
        .expect("links");
        c.check().expect("unchanged");
        let whole = scratch.join("whole");
        whole_cc_into(&base, &[], bench.runner(), &whole, &c_files).expect("verify's build");
        let run = |p: &Path| std::process::Command::new(p).output().expect("runs").stdout;
        assert_eq!(run(&c.path), b"42\n");
        assert_eq!(run(&c.path), run(&whole));
        // A unit's program: unit.c out, a staticlib in.
        let crate_dir = crate::testutil::fixture_crate(
            &root,
            "unit_rs",
            true,
            "#[no_mangle] pub extern \"C\" fn unit(x: i32) -> i32 { x + 2 }\n",
        );
        let lib = Hashed::new(&bench.build(&crate_dir)).expect("hash");
        let unit_c = root.join("src/unit.c").canonicalize().expect("unit.c");
        let kept = kept_c_files(&c_files, std::slice::from_ref(&unit_c)).expect("kept");
        // Objects pair with their C files by place, as perf's run does.
        let kept_objects: Vec<Hashed> = c_files
            .iter()
            .zip(&objects)
            .filter(|(c, _)| kept.contains(c))
            .map(|(_, o)| o.clone())
            .collect();
        let slot = sub_folder(
            &scratch,
            &format!("bin/{}", Slot::Unit(1).name().expect("slot")),
        )
        .expect("slot");
        let unit = link_side(
            &base,
            &[],
            bench.runner(),
            &slot.join("tool"),
            &kept_objects,
            std::slice::from_ref(&lib),
            false,
        )
        .expect("runs")
        .expect("links");
        assert_eq!(run(&unit.path), b"43\n");
        // A link that fails is evidence, with the linker's words.
        let broken = link_side(
            &base,
            &[],
            bench.runner(),
            &slot.join("broken"),
            &kept_objects,
            &[],
            false,
        )
        .expect("runs");
        assert!(broken.is_err(), "unit() is missing");
        // An object a later build step rewrote (a crate's build script, say)
        // is refused before the link, by its hash.
        std::fs::write(&objects[0].path, b"not the C's object").expect("rewrite");
        let refused = link_side(
            &base,
            &[],
            bench.runner(),
            &slot.join("again"),
            &objects,
            &[],
            false,
        )
        .expect_err("refused");
        assert!(
            refused
                .to_string()
                .contains("changed after perf built it — measure again"),
            "{refused}"
        );
        assert!(!slot.join("again").exists(), "nothing linked");
        // A staticlib the same.
        std::fs::write(&lib.path, b"!<arch>\n").expect("rewrite");
        let refused = link_side(
            &base,
            &[],
            bench.runner(),
            &slot.join("again"),
            &[],
            std::slice::from_ref(&lib),
            false,
        )
        .expect_err("refused");
        assert!(refused.to_string().contains("changed after perf built it"));
    }

    /// Two top-level C files with one base name — `b.c` a link to
    /// `sub/a.c` beside `a.c` — each get their own object, so perf's C
    /// links and prints what verify's single compile prints.
    #[test]
    fn two_files_with_one_base_name_keep_their_own_objects() {
        let bench = crate::testutil::ToolBench::new("perf-stems");
        let root = bench.root().canonicalize().expect("root");
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(&p, text).expect("write");
        };
        put(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        );
        put(
            "src/a.c",
            "#include <stdio.h>\nint sub_fn(void);\nint main(void) { printf(\"%d\\n\", sub_fn()); return 0; }\n",
        );
        put("src/sub/a.c", "int sub_fn(void) { return 3; }\n");
        std::os::unix::fs::symlink("sub/a.c", root.join("src/b.c")).expect("link");
        harness_core::adopt::testing::adopt(&root);
        let target = harness_core::TargetContext::load(&root).expect("target");
        let base = Base::resolve(&target, "perf", &["cc"]).expect("base");
        let scratch = perf_scratch(&harness_core::ledger::Ledger::new(&root)).expect("scratch");
        let obj = sub_folder(&scratch, "obj").expect("obj");
        let c_files = crate::program_c_files_in(&base, "perf").expect("c files");
        assert_eq!(c_files.len(), 2, "{c_files:?}");
        let objects = compile_objects(&base, bench.runner(), &c_files, &obj)
            .expect("runs")
            .expect("compiles");
        assert_ne!(objects[0].path, objects[1].path, "one object each");
        let slot = sub_folder(&scratch, "bin/p000").expect("slot");
        let c = link_side(
            &base,
            &[],
            bench.runner(),
            &slot.join("tool"),
            &objects,
            &[],
            false,
        )
        .expect("runs")
        .expect("links");
        let whole = scratch.join("whole");
        whole_cc_into(&base, &[], bench.runner(), &whole, &c_files).expect("verify's build");
        let run = |p: &Path| std::process::Command::new(p).output().expect("runs").stdout;
        assert_eq!(run(&c.path), b"3\n");
        assert_eq!(run(&c.path), run(&whole));
    }

    /// A program whose C files compile a few at a time fails with the
    /// first broken file's words in file order, as one compile after
    /// another gives them, and builds the same program when none is broken.
    #[test]
    fn compiles_side_by_side_fail_as_one_after_another() {
        let bench = crate::testutil::ToolBench::new("perf-side-by-side");
        let root = bench.root().canonicalize().expect("root");
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(&p, text).expect("write");
        };
        put(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"tool\"\nsource_dir = \"src\"\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        );
        put(
            "src/main.c",
            "#include <stdio.h>\nint f1(void); int f2(void); int f3(void); int f4(void);\n\
             int main(void) { printf(\"%d\\n\", f1() + f2() + f3() + f4()); return 0; }\n",
        );
        for i in 1..=4 {
            put(
                &format!("src/f{i}.c"),
                &format!("int f{i}(void) {{ return {i}; }}\n"),
            );
        }
        harness_core::adopt::testing::adopt(&root);
        let target = harness_core::TargetContext::load(&root).expect("target");
        let base = Base::resolve(&target, "perf", &["cc"]).expect("base");
        let scratch = perf_scratch(&harness_core::ledger::Ledger::new(&root)).expect("scratch");
        let c_files = crate::program_c_files_in(&base, "perf").expect("c files");
        let compile = Compile {
            runner: bench.runner(),
            cflags: &[],
            strict: false,
        };
        let build = |jobs: usize, name: &str| {
            crate::pool::with_build_jobs(jobs, || {
                build_program(&compile, &base, &[], &scratch.join(name), &c_files, &|c| {
                    base.file_args(c)
                })
            })
            .expect("runs")
        };
        build(1, "one").expect("builds");
        build(4, "four").expect("builds");
        let run = |p: &Path| std::process::Command::new(p).output().expect("runs").stdout;
        assert_eq!(run(&scratch.join("one")), b"10\n");
        assert_eq!(run(&scratch.join("four")), b"10\n");
        // Two broken files: the words are the first one's, either way.
        put("src/f2.c", "int f2(void) { return first_broken; }\n");
        put("src/f4.c", "int f4(void) { return second_broken; }\n");
        let one = build(1, "one-broken").expect_err("f2 is broken");
        let four = build(4, "four-broken").expect_err("f2 is broken");
        assert!(one.contains("first_broken"), "{one}");
        assert!(!one.contains("second_broken"), "{one}");
        assert_eq!(
            one.replace("one-broken", ""),
            four.replace("four-broken", "")
        );
    }

    /// Two staticlibs or more leave the inputs for a group in the tail
    /// (GNU ld); one stays in place.
    #[test]
    fn several_staticlibs_are_grouped() {
        let p = |s: &str| PathBuf::from(s);
        let (rest, tail) = split_staticlibs(vec![
            p("drv.o"),
            p("libcaller.a"),
            p("x.o"),
            p("libcallee.a"),
        ])
        .expect("split");
        assert_eq!(rest, [p("drv.o"), p("x.o")]);
        assert_eq!(
            tail,
            [
                "-Wl,--start-group",
                "libcaller.a",
                "libcallee.a",
                "-Wl,--end-group"
            ]
        );
        let (rest, tail) = split_staticlibs(vec![p("drv.o"), p("libone.a")]).expect("split");
        assert_eq!(rest, [p("drv.o"), p("libone.a")]);
        assert!(tail.is_empty());
    }

    #[test]
    fn slots_are_four_characters_and_bounded() {
        assert_eq!(Slot::C.name().expect("slot"), "p000");
        assert_eq!(Slot::Unit(1).name().expect("slot"), "p001");
        assert_eq!(Slot::Unit(12).name().expect("slot"), "p012");
        assert_eq!(Slot::Unit(999).name().expect("slot"), "p999");
        assert_eq!(Slot::AsItStands.name().expect("slot"), "pall");
        assert!(Slot::Unit(1000).name().is_err());
        assert!(Slot::Unit(0).name().is_err());
    }

    #[test]
    fn kept_files_and_a_mismatched_entry() {
        let c = |n: &str| PathBuf::from(format!("/t/src/{n}"));
        let files = vec![c("a.c"), c("b.c"), c("main.c")];
        assert_eq!(
            kept_c_files(&files, &[c("b.c")]),
            Ok(vec![c("a.c"), c("main.c")])
        );
        assert_eq!(kept_c_files(&files, &[c("b.c"), c("gone.c")]), Err(1));
        assert_eq!(kept_c_files(&files, &[]), Ok(files.clone()));
    }

    #[test]
    fn a_changed_build_is_refused() {
        let dir =
            std::env::temp_dir().join(format!("perf-h-{}", harness_core::hash::random_hex(6)));
        std::fs::create_dir_all(&dir).expect("dir");
        let f = dir.join("bin");
        std::fs::write(&f, b"one").expect("write");
        let h = Hashed::new(&f).expect("hash");
        h.check().expect("unchanged");
        std::fs::write(&f, b"two").expect("write");
        assert!(h.check().is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_folders_refuse_links_and_keep_twenty_logs() {
        let base =
            std::env::temp_dir().join(format!("perf-f-{}", harness_core::hash::random_hex(6)));
        let root = base.join("t");
        std::fs::create_dir_all(root.join("migration/build")).expect("dir");
        std::fs::create_dir_all(base.join("elsewhere")).expect("dir");
        let root = root.canonicalize().expect("canonical");
        // A link in .perf's place is removed, never followed.
        std::os::unix::fs::symlink(base.join("elsewhere"), root.join("migration/build/.perf"))
            .expect("link");
        let scratch = perf_scratch(&harness_core::ledger::Ledger::new(&root)).expect("scratch");
        assert!(scratch.starts_with(&root));
        assert!(!std::fs::symlink_metadata(&scratch)
            .expect("meta")
            .file_type()
            .is_symlink());
        std::fs::write(scratch.join("old"), b"x").expect("write");
        let again = perf_scratch(&harness_core::ledger::Ledger::new(&root)).expect("scratch");
        assert!(!again.join("old").exists(), "made fresh");
        // .perf-out is kept.
        let out = perf_out(&harness_core::ledger::Ledger::new(&root)).expect("out");
        std::fs::write(out.join("keep"), b"x").expect("write");
        assert!(perf_out(&harness_core::ledger::Ledger::new(&root))
            .expect("out")
            .join("keep")
            .exists());
        // Logs: the oldest past 20 go.
        let logs = perf_logs(&harness_core::ledger::Ledger::new(&root)).expect("logs");
        for i in 0..25 {
            std::fs::write(logs.join(format!("{i:02}.log")), b"x").expect("write");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let logs = perf_logs(&harness_core::ledger::Ledger::new(&root)).expect("logs");
        let left = std::fs::read_dir(&logs).expect("read").count();
        assert_eq!(left, KEPT_LOGS - 1, "room for this run's log");
        assert!(!logs.join("00.log").exists() && logs.join("24.log").exists());
        std::fs::remove_dir_all(&base).ok();
    }
}
