//! The files too large for one question, cut into parts that are the same
//! program ([`harness_core::cut`]): made, checked, and written down.
//!
//! The cutter works on the text alone (`harness_scan::cut_file`); nothing it
//! says is taken on its word. A cut is taken only when, in the sandbox and
//! with the file's own arguments, at the judge's optimisation level and with
//! the optimiser off:
//!
//! 1. every part compiles, with no warning the file does not give;
//! 2. the parts together give other files the names the file gave them, and
//!    the private names the cutter says it had to share, each once and none
//!    of them known to another file of the program;
//! 3. no private variable the program can change is in more parts than the
//!    file had of it (read without the optimiser, which gives them names of
//!    its own): two copies would be two variables;
//! 4. the whole program, all in C, built with the parts in the file's place,
//!    does what the original does on every scenario of the tool, and on the
//!    input files the real-inputs check runs it on, for at most
//!    [`INPUT_RUNS_SECS`].
//!
//! A cut stays as it is once someone worked on a part. Before that it is
//! made again when the file, a header or an argument changed.

use crate::confine::Confinement;
use crate::exec::{ChildEnd, Runner};
use crate::features::{c_side_problem, place, scenario_check};
use crate::inputs_check::{fresh_dir_for, run_all, Outcome, Runs};
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::{objsyms, path_str, Base, CcInvocation, FileArgs, InputsProgress};
use harness_core::config::TargetContext;
use harness_core::cut::{self, Checked, CutFile, CutPart, Cuts, MadeFrom, Refused};
use harness_core::error::Error;
use harness_core::facts::Facts;
use harness_core::features::FeatureSnapshot;
use harness_core::inputs_check::{self as ic, thousands};
use harness_core::ledger::Ledger;
use harness_core::plan::{Plan, UnitStatus};
use harness_core::sources::Resolver;
use harness_scan::cut_file::{self, Decided};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The folder of the checks under `<ledger>/build/`.
const CUT_BUILD_DIR: &str = ".cut";
/// How long the runs on input files may take for one cut: past it no further
/// input is started, and the record says how many were run.
pub const INPUT_RUNS_SECS: u64 = 120;
/// How many input files are run between two looks at the clock.
const INPUTS_AT_ONCE: usize = 8;

/// What a plan is told of the cuts.
#[derive(Debug, Default)]
pub struct CutsKept {
    /// A cut was made, made again or let go: the target's files are not what
    /// they were, and are to be scanned again.
    pub changed: bool,
    /// One line per cut that was made, made again or let go.
    pub changes: Vec<String>,
    /// One line per file that is too large and stays one piece, and per cut
    /// that is out of date and stays: why.
    pub notes: Vec<String>,
}

/// Bring the cuts of `ctx` up to date: every listed C file above
/// `[plan] cut_files_above_bytes` that nobody worked on is cut, every cut
/// nobody worked on is made again when what it was made from changed.
///
/// `facts` are the target's when they are up to date; without them no file
/// is cut for the first time. `again` names a cut file to make again whatever
/// was done on its parts: the way out when a file changed under work already
/// done, and the person's word for it.
///
/// [`run_all`] prints through `progress`.
pub fn keep_cuts(
    ctx: &TargetContext,
    facts: Option<&Facts>,
    plan: Option<&Plan>,
    again: Option<&str>,
    progress: &mut dyn InputsProgress,
) -> Result<CutsKept, Error> {
    let above = ctx
        .config
        .cut_files_above_bytes()
        .map_err(Error::Invariant)?;
    let part_bytes = ctx.config.cut_part_bytes().map_err(Error::Invariant)?;
    let whole = cut::uncut(ctx);
    let mut out = CutsKept::default();
    let Some(resolver) = Resolver::of(&whole)? else {
        if again.is_some() {
            return Err(Error::Invariant(FOLDER_TARGET.to_string()));
        }
        if let Some(facts) = facts {
            out.notes = folder_notes(ctx, facts, plan, above);
        }
        return Ok(out);
    };
    let files: Vec<String> = whole
        .config
        .target
        .files()
        .unwrap_or_default()
        .iter()
        .filter(|f| f.path.ends_with(".c"))
        .map(|f| f.path.clone())
        .collect();
    let mut cuts = cut::read(&ctx.ledger)?;
    if let Some(again) = again {
        if !files.iter().any(|f| f == again) {
            return Err(Error::Invariant(format!(
                "{} is not one of the C files harness.toml lists",
                harness_core::text::safe_line(again)
            )));
        }
    }
    let mut work = Work {
        ctx,
        whole: &whole,
        resolver: &resolver,
        bench: None,
        progress,
    };
    for file in &files {
        let again = again == Some(file.as_str());
        let made_from = |file: &str| cut::made_from(&whole, &resolver, file);
        if let Some(at) = cuts.files.iter().position(|c| c.file == *file) {
            let old = cuts.files[at].clone();
            let now = made_from(file)?;
            let same = now == old.made_from;
            if same && cut::intact(resolver.root(), &old) && !again {
                continue;
            }
            let frozen = plan.is_some_and(|plan| {
                let ledger = Ledger::of(ctx);
                cut::pieces(plan, &old)
                    .iter()
                    .any(|u| cut::worked_on(&ledger, u))
            });
            let size = if again || (!same && !frozen) {
                part_bytes
            } else {
                old.part_bytes
            };
            work.remake(&mut cuts, at, &old, now, size, frozen && !again, &mut out)?;
            continue;
        }
        if again {
            // A file the harness refused to cut is tried again.
            cuts.refused.retain(|r| r.file != *file);
        }
        let Some(facts) = facts else { continue };
        let bytes = size_of(&ctx.root, file);
        if above == 0 || bytes <= above {
            continue;
        }
        if let Some(why) = stays_whole(ctx, facts, plan, file) {
            out.notes
                .extend(why.map(|why| stays(file, bytes, above, &why)));
            continue;
        }
        let now = made_from(file)?;
        if let Some(refused) = cuts
            .refused
            .iter()
            .find(|r| r.file == *file && r.made_from == now && r.part_bytes == part_bytes)
        {
            out.notes.push(stays(file, bytes, above, &refused.why));
            continue;
        }
        cuts.refused.retain(|r| r.file != *file);
        let made = match work.make(&cuts, file, bytes, now.clone(), part_bytes)? {
            Ok(mut made) => work.check(&mut made)?.map(|()| made),
            Err(stop) => Err(stop),
        };
        match made {
            Ok(mut made) => {
                if let Some((piece, digest)) =
                    plan.and_then(|plan| cut::whole_piece(&whole, facts, plan, file))
                {
                    made.cut.piece = piece;
                    made.cut.whole = digest;
                }
                work.write(&made, None)?;
                out.changes.push(taken_line(&made.cut, above));
                out.changed = true;
                cuts.files.push(made.cut);
            }
            Err(Stop::Refused(why)) => {
                out.notes.push(stays(file, bytes, above, &why));
                cuts.refused.push(Refused {
                    file: file.clone(),
                    made_from: now,
                    part_bytes,
                    why,
                });
                work.folder("")?;
            }
            Err(Stop::NotNow(why)) => out.notes.push(stays(file, bytes, above, &why)),
        }
        if out.changed || !cuts.refused.is_empty() {
            cut::write(&ctx.ledger, &cuts)?;
        }
    }
    Ok(out)
}

/// What `--cut-again` is told for a target that lists no files.
const FOLDER_TARGET: &str = "this target is a folder of C, and only a program listed file by file \
                             (`harness project map`) has its large files cut";

/// The size of the file `rel` in bytes; 0 when it cannot be read.
fn size_of(root: &Path, rel: &str) -> u64 {
    std::fs::metadata(root.join(rel)).map_or(0, |m| m.len())
}

/// A folder target's too large files, a line each.
fn folder_notes(
    ctx: &TargetContext,
    facts: &Facts,
    plan: Option<&Plan>,
    above: u64,
) -> Vec<String> {
    if above == 0 {
        return Vec::new();
    }
    facts
        .files
        .iter()
        .filter(|f| f.path.ends_with(".c"))
        .filter_map(|f| {
            let bytes = size_of(&ctx.root, &f.path);
            let worked = stays_whole(ctx, facts, plan, &f.path).is_some();
            (bytes > above && !worked).then(|| stays(&f.path, bytes, above, FOLDER_TARGET))
        })
        .collect()
}

/// Why `file` is never cut, before anything is tried: `Some(None)` when it
/// is not worth a line (its piece is in Rust).
fn stays_whole(
    ctx: &TargetContext,
    facts: &Facts,
    plan: Option<&Plan>,
    file: &str,
) -> Option<Option<String>> {
    let unit = plan.and_then(|p| p.units.iter().find(|u| u.files.iter().any(|f| f == file)));
    if let Some(unit) = unit {
        if matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged) {
            return Some(None);
        }
    }
    let main = facts
        .symbols
        .iter()
        .any(|s| s.file == file && s.name == "main" && s.is_function());
    if main || unit.is_some_and(|u| u.holds_main()) {
        return Some(Some("it holds the program's start".to_string()));
    }
    let unit = unit?;
    cut::worked_on(&Ledger::of(ctx), unit).then(|| {
        Some(format!(
            "{} was already worked on as one piece",
            harness_core::text::safe_line(&unit.id)
        ))
    })
}

/// The line of a file that is too large and stays one piece.
fn stays(file: &str, bytes: u64, above: u64, why: &str) -> String {
    format!(
        "{} is {} bytes, above the {} at which a file is cut, and stays one piece: {why}",
        harness_core::text::safe_line(file),
        thousands(bytes),
        thousands(above)
    )
}

/// The line of a cut that was taken.
fn taken_line(cut: &CutFile, above: u64) -> String {
    format!(
        "{} is {} bytes, above the {} at which a file is cut: cut into {} parts. {}. {}",
        harness_core::text::safe_line(&cut.file),
        thousands(cut.bytes),
        thousands(above),
        cut.parts.len(),
        checked_words(&cut.checked),
        shared_words(&cut.checked)
    )
}

/// What a cut's runs showed.
fn checked_words(checked: &Checked) -> String {
    let mut on = Vec::new();
    if checked.scenarios > 0 {
        on.push(format!("{} of its scenarios", thousands(checked.scenarios)));
    }
    if checked.inputs > 0 {
        let all = checked.inputs + checked.inputs_left;
        let (of, others) = match checked.inputs_left {
            0 => (String::new(), ""),
            _ => (
                format!("{} of ", thousands(checked.inputs as u64)),
                ", the others left out for time",
            ),
        };
        on.push(format!(
            "{of}{} input file{} in {} way{}{others}",
            thousands(all as u64),
            if all == 1 { "" } else { "s" },
            checked.ways,
            if checked.ways == 1 { "" } else { "s" }
        ));
    }
    if checked.skipped > 0 {
        on.push(format!(
            "{} more could not be compared: the original does not repeat them, or does not finish",
            thousands(checked.skipped)
        ));
    }
    format!(
        "The program built from the parts gave the same result as the original on {} run{} ({})",
        thousands(checked.runs),
        if checked.runs == 1 { "" } else { "s" },
        on.join(", ")
    )
}

/// What a cut costs.
fn shared_words(checked: &Checked) -> String {
    let functions = match checked.functions_shared {
        0 => "No function that was private to it".to_string(),
        1 => "1 function that was private to it".to_string(),
        n => format!("{} functions that were private to it", thousands(n as u64)),
    };
    let variables = match checked.variables_shared {
        0 => String::new(),
        1 => ", and 1 variable is shared".to_string(),
        n => format!(", and {} variables are shared", thousands(n as u64)),
    };
    format!("{functions} can now be called between the parts{variables}")
}

/// Why a cut is not taken.
enum Stop {
    /// The file cannot be cut as it is: kept on record, not tried again
    /// until something it is made from changes.
    Refused(String),
    /// Nothing could be checked now: tried again by the next plan.
    NotNow(String),
}

/// A cut made, and its parts' texts.
struct Made {
    cut: CutFile,
    texts: Vec<Vec<u8>>,
    /// The program built from the parts.
    program: PathBuf,
}

/// What the cuts of one plan share.
struct Work<'a> {
    ctx: &'a TargetContext,
    whole: &'a TargetContext,
    resolver: &'a Resolver,
    bench: Option<Bench>,
    progress: &'a mut dyn InputsProgress,
}

/// The program as the person wrote it, built once for every cut of a plan.
struct Bench {
    base: Base,
    runner: Runner,
    host: Option<HostDirs>,
    build: PathBuf,
    link_args: Vec<String>,
    wp_args: Vec<String>,
    /// The program's name.
    name: String,
    /// Each listed C file, its object and what the object says.
    files: Vec<(String, PathBuf, Held)>,
    /// The program.
    program: PathBuf,
}

/// What an object gives other files and takes from them.
#[derive(Default)]
struct Held {
    functions: BTreeSet<String>,
    variables: BTreeSet<String>,
    needs: BTreeSet<String>,
}

impl Held {
    fn of(object: &Path) -> Result<Held, Error> {
        let bytes = std::fs::read(object).map_err(|e| Error::io(object, e))?;
        let read = objsyms::external(&bytes).map_err(Error::Invariant)?;
        let mut held = Held::default();
        for define in read.defines {
            if define.kind == objsyms::Kind::Function {
                held.functions.insert(define.name);
            } else {
                held.variables.insert(define.name);
            }
        }
        held.variables.extend(read.other);
        held.needs = read.needs.into_iter().map(|n| n.name).collect();
        Ok(held)
    }

    fn defines(&self) -> impl Iterator<Item = &String> {
        self.functions.iter().chain(&self.variables)
    }
}

/// The private variables of an unoptimised object that the program can
/// change, each with how many there are of that name (`count` of two
/// functions are `count` and `count.1`).
fn private_data(object: &Path) -> Result<BTreeMap<String, usize>, Error> {
    let bytes = std::fs::read(object).map_err(|e| Error::io(object, e))?;
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    for symbol in objsyms::defined(&bytes).map_err(Error::Invariant)? {
        // `ltmp0`, `l_…`: the assembler's own.
        let own = symbol.name.starts_with("ltmp") || symbol.name.starts_with("l_");
        if symbol.external || !symbol.changeable || own {
            continue;
        }
        let name = match symbol.name.rsplit_once('.') {
            Some((name, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => &symbol.name,
        };
        *out.entry(name.to_string()).or_default() += 1;
    }
    Ok(out)
}

impl Work<'_> {
    /// The cut at `at` of the record, made again: what it was made from is
    /// `now`, or a part is not as the harness wrote it. A `frozen` one keeps
    /// its texts whatever the file says, and says so.
    #[allow(clippy::too_many_arguments)]
    fn remake(
        &mut self,
        cuts: &mut Cuts,
        at: usize,
        old: &CutFile,
        now: MadeFrom,
        part_bytes: u64,
        frozen: bool,
        out: &mut CutsKept,
    ) -> Result<(), Error> {
        let file = old.file.as_str();
        let shown = harness_core::text::safe_line(file);
        let bytes = size_of(&self.ctx.root, file);
        let same = now == old.made_from;
        let out_of_date = |why: &str| {
            format!(
                "{shown} is cut into {} parts, and they are out of date: {why}. Work on them \
                 exists, so they are not replaced on their own: put {shown} back as it was, or \
                 run `{} --cut-again {shown}` to cut it as it is now (the pieces whose C changes \
                 are then out of date)",
                old.parts.len(),
                cut::command(self.ctx, "plan"),
            )
        };
        let made = match self.make(cuts, file, bytes, now.clone(), part_bytes)? {
            Ok(mut made) => {
                let same_texts = made.cut.parts.len() == old.parts.len()
                    && made
                        .cut
                        .parts
                        .iter()
                        .zip(&old.parts)
                        .all(|(a, b)| a.digest == b.digest);
                if same_texts && same {
                    // Nothing it was made from changed: the parts on disk
                    // were touched, and what was checked still holds.
                    self.write(&made, None)?;
                    out.changes.push(format!(
                        "the {} parts of {shown} were written again",
                        old.parts.len()
                    ));
                    out.changed = true;
                    return Ok(());
                }
                if frozen && !same_texts {
                    out.notes
                        .push(out_of_date("something it is made from changed"));
                    return Ok(());
                }
                self.check(&mut made)?.map(|()| made)
            }
            Err(stop) => Err(stop),
        };
        match made {
            Ok(mut made) => {
                made.cut.piece = old.piece.clone();
                made.cut.whole = old.whole.clone();
                self.write(&made, Some(old))?;
                out.changes.push(format!(
                    "{shown} changed and is cut again, into {} parts. {}. {}",
                    made.cut.parts.len(),
                    checked_words(&made.cut.checked),
                    shared_words(&made.cut.checked)
                ));
                cuts.files[at] = made.cut;
            }
            Err(Stop::Refused(why) | Stop::NotNow(why)) if frozen => {
                out.notes.push(out_of_date(&why));
                return Ok(());
            }
            Err(Stop::NotNow(why)) => {
                out.notes.push(format!(
                    "{shown} changed since it was cut into {} parts, and could not be cut again: \
                     {why}",
                    old.parts.len()
                ));
                return Ok(());
            }
            Err(Stop::Refused(why)) => {
                cuts.files.remove(at);
                out.changes
                    .push(format!("{shown} changed and is one piece again: {why}"));
                cuts.refused.push(Refused {
                    file: file.to_string(),
                    made_from: now,
                    part_bytes,
                    why,
                });
            }
        }
        out.changed = true;
        cut::write(&self.ctx.ledger, cuts)
    }

    /// The program as it is, built once.
    fn bench(&mut self) -> Result<Result<&Bench, Stop>, Error> {
        if self.bench.is_none() {
            match Bench::build(self.whole, self.progress)? {
                Ok(bench) => self.bench = Some(bench),
                Err(stop) => return Ok(Err(stop)),
            }
        }
        match &self.bench {
            Some(bench) => Ok(Ok(bench)),
            None => Err(Error::Invariant(
                "internal: no program to compare with".into(),
            )),
        }
    }

    /// Cut `file` and check the parts' objects; the whole program is built
    /// from them and not run.
    fn make(
        &mut self,
        cuts: &Cuts,
        file: &str,
        bytes: u64,
        made_from: MadeFrom,
        part_bytes: u64,
    ) -> Result<Result<Made, Stop>, Error> {
        let root = self.resolver.root().to_path_buf();
        let ledger_rel = self.ctx.ledger_rel();
        let shown = harness_core::text::safe_line(file);
        self.progress.message(&format!(
            "cutting {shown} ({} bytes) into parts of at most {} bytes of its own functions…",
            thousands(bytes),
            thousands(part_bytes)
        ));
        let bench = match self.bench()? {
            Ok(bench) => bench,
            Err(stop) => return Ok(Err(stop)),
        };
        let path = root.join(file);
        if path.canonicalize().map_err(|e| Error::io(&path, e))? != path {
            return Ok(Err(Stop::Refused("it is reached through a link".into())));
        }
        let Some((_, whole_object, whole)) = bench.files.iter().find(|(f, ..)| f == file) else {
            return Err(Error::Invariant(format!(
                "{shown} is not one of the program's files"
            )));
        };
        let text = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
        let mut headers = Vec::new();
        for rel in made_from.headers.keys() {
            let path = root.join(rel);
            headers.push(std::fs::read(&path).map_err(|e| Error::io(&path, e))?);
        }
        // The names of every other file, and those other cuts made callable.
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (other, _, held) in &bench.files {
            if other != file {
                taken.extend(held.defines().cloned());
                taken.extend(held.needs.iter().cloned());
            }
        }
        for part in cuts
            .files
            .iter()
            .filter(|c| c.file != file)
            .flat_map(|c| &c.parts)
        {
            taken.extend(part.defines.iter().chain(&part.variables).cloned());
        }
        let done = match cut_file::cut(&cut_file::Request {
            file,
            text: &text,
            headers: &headers.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            taken: &taken,
            max_bytes: usize::try_from(part_bytes).unwrap_or(usize::MAX),
        }) {
            Ok(done) => done,
            Err(refusal) => {
                return Ok(Err(Stop::Refused(format!(
                    "it could not be cut: {refusal}"
                ))))
            }
        };
        if done.parts.len() < 2 {
            return Ok(Err(Stop::Refused(
                "it could not be cut: everything in it is in one part".into(),
            )));
        }

        // The parts, each with its line saying what it is.
        let of = done.parts.len();
        let dir = fresh_dir_for(&bench.build, "parts", CUT_BUILD_DIR)?;
        let mut texts = Vec::with_capacity(of);
        let mut sources = Vec::with_capacity(of);
        let mut owns = Vec::with_capacity(of);
        for (i, part) in done.parts.iter().enumerate() {
            let head = format!(
                "/* Part {} of {of} of {}. Made by the harness from that file: do not edit it. */\n",
                i + 1,
                shown.replace("*/", "* /")
            );
            let own: Vec<[usize; 2]> = part
                .own
                .iter()
                .map(|r| [r.start + head.len(), r.end + head.len()])
                .collect();
            let mut text = head.into_bytes();
            text.extend_from_slice(&part.text);
            let written = cut::part_path(file, i + 1);
            let name = written.rsplit('/').next().unwrap_or("part.c");
            let source = dir.join(name);
            crate::write_file(&source, &text)?;
            texts.push(text);
            owns.push(own);
            sources.push(source);
        }

        // 1. Every part compiles, and says nothing the file does not.
        let args = bench.args(&path)?;
        let folder = path.parent().unwrap_or(&root).to_path_buf();
        let part_args = args.with_quote_first(folder);
        let plain_whole = dir.join("whole-plain.o");
        let said = match bench.compile(&path, &args, &["-O2"], &dir.join("whole.o"))? {
            Ok(said) => said,
            Err(why) => return Ok(Err(Stop::NotNow(does_not_build(&why)))),
        };
        let said_plain = match bench.compile(&path, &args, &["-O0"], &plain_whole)? {
            Ok(said) => said,
            Err(why) => return Ok(Err(Stop::NotNow(does_not_build(&why)))),
        };
        let jobs = of * 2;
        let place_of = |job: usize| (job / 2, job % 2 == 1);
        let object = |job: usize| {
            let (i, plain) = place_of(job);
            let end = if plain { "-plain.o" } else { ".o" };
            dir.join(format!("{}{end}", i + 1))
        };
        let compiled = crate::pool::in_order(jobs, crate::pool::build_workers(), &|job| {
            let (i, plain) = place_of(job);
            let level = if plain { "-O0" } else { "-O2" };
            bench
                .compile(&sources[i], &part_args, &[level], &object(job))
                .map(|r| r.map_err(|why| format!("part {} does not compile: {why}", i + 1)))
        })?;
        let compiled = match compiled {
            Ok(compiled) => compiled,
            Err(why) => return Ok(Err(Stop::Refused(why))),
        };
        for (job, new) in compiled.iter().enumerate() {
            let (i, plain) = place_of(job);
            let known = if plain { &said_plain } else { &said };
            if let Some(new) = new.difference(known).next() {
                return Ok(Err(Stop::Refused(format!(
                    "the compiler warns about part {} and not about the file: {}",
                    i + 1,
                    harness_core::text::safe_line(new)
                ))));
            }
        }

        // 2. The names.
        let renamed: BTreeMap<String, String> = done
            .decisions
            .iter()
            .filter_map(|d| match &d.what {
                Decided::Renamed(to) => Some((d.name.clone(), to.clone())),
                _ => None,
            })
            .collect();
        let said_shared: BTreeSet<&String> = done
            .decisions
            .iter()
            .filter(|d| matches!(d.what, Decided::LostStatic(_) | Decided::Shared(..)))
            .map(|d| renamed.get(&d.name).unwrap_or(&d.name))
            .collect();
        let held: Vec<Held> = (0..of)
            .map(|i| Held::of(&object(i * 2)))
            .collect::<Result<_, _>>()?;
        let was: BTreeSet<&String> = whole.defines().collect();
        let mut seen: BTreeSet<&String> = BTreeSet::new();
        for (i, part) in held.iter().enumerate() {
            for name in part.defines() {
                let why = if !seen.insert(name) {
                    "two parts define it"
                } else if was.contains(name) {
                    continue;
                } else if taken.contains(name) {
                    "another file of the program knows that name"
                } else if !said_shared.contains(name) {
                    "it was private to the file and nothing says why it is not now"
                } else {
                    continue;
                };
                return Ok(Err(Stop::Refused(format!(
                    "part {} would give other files `{}`, and {why}",
                    i + 1,
                    harness_core::text::safe_line(name)
                ))));
            }
            if part.functions.is_empty() {
                return Ok(Err(Stop::Refused(format!(
                    "part {} would have no function another file can call in this build",
                    i + 1
                ))));
            }
        }
        if let Some(gone) = was.iter().find(|n| !seen.contains(**n)) {
            return Ok(Err(Stop::Refused(format!(
                "no part would define `{}`, which other files can call",
                harness_core::text::safe_line(gone)
            ))));
        }
        let shared: BTreeSet<&String> = seen.difference(&was).copied().collect();

        // 3. The private variables that can change.
        let had = private_data(&plain_whole)?;
        let mut have: BTreeMap<String, usize> = BTreeMap::new();
        for i in 0..of {
            for (name, n) in private_data(&object(i * 2 + 1))? {
                *have.entry(name).or_default() += n;
            }
        }
        if let Some((name, _)) = have
            .iter()
            .find(|(name, n)| **n > had.get(*name).copied().unwrap_or(0).max(1))
        {
            return Ok(Err(Stop::Refused(format!(
                "its private variable `{}` would be in more than one part, each with a value of \
                 its own",
                harness_core::text::safe_line(name)
            ))));
        }

        // The whole program with the parts in the file's place.
        let objects: Vec<PathBuf> = bench
            .files
            .iter()
            .flat_map(|(_, o, _)| {
                if o == whole_object {
                    (0..of).map(|i| object(i * 2)).collect()
                } else {
                    vec![o.clone()]
                }
            })
            .collect();
        let program = fresh_dir_for(&bench.build, "m", CUT_BUILD_DIR)?.join(&bench.name);
        if let Err(why) = bench.link(&objects, &program)? {
            return Ok(Err(Stop::Refused(format!(
                "the program does not link with the parts in its place: {why}"
            ))));
        }

        let parts = done
            .parts
            .iter()
            .enumerate()
            .map(|(i, part)| CutPart {
                path: format!("{ledger_rel}/{}", cut::part_path(file, i + 1)),
                digest: harness_core::hash::bytes_hash(&texts[i]),
                functions: part.functions.clone(),
                own: owns[i].clone(),
                repeated: part.repeated.clone(),
                shared: held[i]
                    .defines()
                    .filter(|n| shared.contains(n))
                    .cloned()
                    .collect(),
                uses: held[i]
                    .needs
                    .iter()
                    .filter(|n| shared.contains(n))
                    .cloned()
                    .collect(),
                defines: held[i].functions.iter().cloned().collect(),
                variables: held[i].variables.iter().cloned().collect(),
                needs: held[i].needs.iter().cloned().collect(),
            })
            .collect();
        let functions_shared = shared
            .iter()
            .filter(|n| held.iter().any(|h| h.functions.contains(**n)))
            .count();
        Ok(Ok(Made {
            cut: CutFile {
                file: file.to_string(),
                bytes,
                piece: String::new(),
                whole: String::new(),
                part_bytes,
                made_from,
                parts,
                checked: Checked {
                    names_before: was.len(),
                    names_after: seen.len(),
                    functions_shared,
                    variables_shared: shared.len() - functions_shared,
                    renamed: renamed
                        .into_iter()
                        .filter(|(_, to)| shared.contains(to))
                        .collect(),
                    ..Checked::default()
                },
            },
            texts,
            program,
        }))
    }

    /// Run both programs on every scenario of the tool and on the input files
    /// of the real-inputs check, and count.
    fn check(&mut self, made: &mut Made) -> Result<Result<(), Stop>, Error> {
        let Some(bench) = &self.bench else {
            return Err(Error::Invariant(
                "internal: no program to compare with".into(),
            ));
        };
        self.progress
            .message("comparing the program built from the parts with the original…");
        let root = &bench.base.root;
        let confined = Confinement {
            runner: &bench.runner,
            host: bench.host.as_ref(),
            target_root: root,
        };
        let checked = &mut made.cut.checked;
        let snapshot = FeatureSnapshot::load(self.whole);
        let features = match &snapshot {
            FeatureSnapshot::Valid { features, .. } => Some(features),
            _ => None,
        };
        let digests = [
            harness_core::hash::file_hash(&bench.program)?,
            harness_core::hash::file_hash(&made.program)?,
        ];
        let run_path = bench.build.join("f").join(&bench.name);
        for scenario in features.map_or(&[][..], |f| f.scenarios.as_slice()) {
            let argv = scenario.argv();
            let args: Vec<&str> = argv.iter().map(String::as_str).collect();
            let bytes = match features.and_then(|f| f.input_bytes(scenario)) {
                None => None,
                Some(Ok(bytes)) => Some(bytes),
                Some(Err(_)) => {
                    checked.skipped += 1;
                    continue;
                }
            };
            let input = scenario
                .input
                .as_ref()
                .zip(bytes.as_deref())
                .map(|(i, bytes)| (i.file_name(), bytes));
            let run = |bin: &Path| {
                place(bin, &run_path)?;
                confined.run_scenario(&run_path, &args, input, None, scenario.stdout)
            };
            let first = run(&bench.program)?;
            if c_side_problem(&first, &first).is_some() {
                checked.skipped += 1;
                continue;
            }
            let parts = run(&made.program)?;
            let second = run(&bench.program)?;
            if c_side_problem(&first, &second).is_some() {
                checked.skipped += 1;
                continue;
            }
            let check = scenario_check(
                scenario,
                &first,
                &second,
                &parts,
                bench.runner.timeout.as_secs(),
            );
            if !check.passed {
                return Ok(Err(Stop::Refused(format!(
                    "the program built from the parts does not do what the original does in the \
                     scenario {}/{}: {}",
                    scenario.feature, scenario.id, check.detail
                ))));
            }
            checked.scenarios += 1;
            checked.runs += 1;
        }

        // The input files, a few at a time and every way for each.
        let run_runner = Runner {
            timeout: Duration::from_secs(ic::RUN_TIMEOUT_SECS),
            ..bench.runner.clone()
        };
        let confined = Confinement {
            runner: &run_runner,
            ..confined
        };
        let gathered = ic::gather(root, &bench.base.ledger, ic::MAX_INPUTS);
        let scenarios = features.map_or(&[][..], |f| f.scenarios.as_slice());
        let (shapes, _) = ic::shapes(&bench.wp_args, scenarios);
        let began = Instant::now();
        for inputs in gathered.inputs.chunks(INPUTS_AT_ONCE) {
            if checked.inputs > 0 && began.elapsed() >= Duration::from_secs(INPUT_RUNS_SECS) {
                break;
            }
            let runs = Runs {
                confined: &confined,
                c_bin: &bench.program,
                m_bin: &made.program,
                shapes: &shapes,
                inputs,
            };
            let mut different = None;
            run_all(
                &runs,
                shapes.len() * inputs.len(),
                &mut Quiet,
                |_, outcome| match outcome {
                    Outcome::Identical { .. } => checked.runs += 1,
                    Outcome::Skipped(_) => checked.skipped += 1,
                    Outcome::Different(d, _) => different = Some(d),
                },
            )?;
            if let Some(d) = different {
                return Ok(Err(Stop::Refused(format!(
                    "the program built from the parts does not do what the original does on {} \
                     ({})",
                    harness_core::text::safe_line(&d.input),
                    harness_core::text::safe_line(&d.args.join(" "))
                ))));
            }
            checked.inputs += inputs.len();
        }
        checked.inputs_left = gathered.found.saturating_sub(checked.inputs);
        checked.ways = shapes.len();
        checked.at = harness_core::ledger::now_utc();
        if checked.runs == 0 {
            return Ok(Err(Stop::NotNow(
                "the original gave no run the parts could be compared with".into(),
            )));
        }
        // Without the sandbox a run could have rewritten either program.
        for (path, was) in [&bench.program, &made.program].iter().zip(digests) {
            if harness_core::hash::file_hash(path)? != was {
                return Err(Error::Invariant(crate::C_PROGRAM_CHANGED.to_string()));
            }
        }
        Ok(Ok(()))
    }

    /// Write the parts of `made` in the ledger, in the place of `old`'s.
    fn write(&self, made: &Made, old: Option<&CutFile>) -> Result<(), Error> {
        let root = self.resolver.root();
        self.folder(&made.cut.file)?;
        for (part, text) in made.cut.parts.iter().zip(&made.texts) {
            harness_core::ledger::write_atomic(&root.join(&part.path), text)?;
        }
        // A part the new cut has no place for: the harness's own file, taken
        // away only when it is still what the harness wrote.
        for gone in old.iter().flat_map(|o| &o.parts) {
            let kept = made.cut.parts.iter().any(|p| p.path == gone.path);
            let path = root.join(&gone.path);
            if !kept && harness_core::hash::file_hash(&path).is_ok_and(|now| now == gone.digest) {
                std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
            }
        }
        Ok(())
    }

    /// Make the folder of `file`'s parts, never through a link.
    fn folder(&self, file: &str) -> Result<(), Error> {
        let mut dir = self.ctx.ledger.clone();
        let below = std::iter::once(cut::CUT_DIR).chain(file.split('/').filter(|s| !s.is_empty()));
        for name in below {
            dir.push(name);
            match std::fs::symlink_metadata(&dir) {
                Ok(m) if m.file_type().is_dir() => {}
                Ok(_) => {
                    return Err(Error::Invariant(format!(
                        "{} is not a real directory; refusing to write through it",
                        dir.display()
                    )))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    std::fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?
                }
                Err(e) => return Err(Error::io(&dir, e)),
            }
        }
        Ok(())
    }
}

/// The runs of one batch are not counted aloud.
struct Quiet;

impl InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}
    fn runs(&mut self, _: u64, _: u64) {}
}

/// Why nothing can be compared when the original does not build.
fn does_not_build(why: &str) -> String {
    format!("the program does not build as it is, so no cut can be checked: {why}")
}

impl Bench {
    /// Every C file of `whole` compiled as the judge compiles it, and the
    /// program linked.
    fn build(
        whole: &TargetContext,
        progress: &mut dyn InputsProgress,
    ) -> Result<Result<Bench, Stop>, Error> {
        if sandbox::sandbox_mode() == "none" {
            return Ok(Err(Stop::NotNow(
                "a cut is checked by running the program, and this computer has no sandbox to \
                 run it in"
                    .into(),
            )));
        }
        let Some(wp_args) = crate::whole_program_args(whole)? else {
            return Ok(Err(Stop::NotNow(format!(
                "a cut is checked by running the program, and it is not known how to: {}",
                harness_core::program::whole_program_way_out_in(whole)
            ))));
        };
        let link_args = crate::extra_link_args(whole)?;
        let base = Base::resolve(whole, CUT_BUILD_DIR, &["cc"])?;
        let (_, build) = base.build_dirs(CUT_BUILD_DIR)?;
        let host = match sandbox::sandbox_mode() {
            "sandbox-exec" => Some(HostDirs::from_env()?),
            _ => None,
        };
        let profile = match &host {
            Some(host) => Some(sandbox::render_profile(&ProfileSpec {
                host,
                target_root: &base.root,
                toolchain: true,
                write_dirs: std::slice::from_ref(&build),
                write_files: &[],
            })?),
            None => None,
        };
        let runner = Runner::new(&base.root, base.allowlist.clone(), base.timeout, profile)?;
        progress.message("building the C program…");
        let c_files = crate::program_c_files_in(&base, CUT_BUILD_DIR)?;
        if let Some(odd) = crate::irregular_c_file(&c_files) {
            return Ok(Err(Stop::NotNow(does_not_build(&format!(
                "{} is not a regular file",
                odd.strip_prefix(&base.root).unwrap_or(odd).display()
            )))));
        }
        let dir = fresh_dir_for(&build, "c", CUT_BUILD_DIR)?;
        let name = harness_core::features::program_name(&whole.config);
        let mut bench = Bench {
            program: dir.join(&name),
            base,
            runner,
            host,
            build,
            link_args,
            wp_args,
            name,
            files: Vec::new(),
        };
        let object = |i: usize| dir.join(format!("{:03}.o", i + 1));
        let compiled =
            crate::pool::in_order(c_files.len(), crate::pool::build_workers(), &|i| -> Result<
                Result<Held, String>,
                Error,
            > {
                let args = bench.args(&c_files[i])?;
                match bench.compile(&c_files[i], &args, &["-O2"], &object(i))? {
                    Ok(_) => Held::of(&object(i)).map(Ok),
                    Err(why) => Ok(Err(why)),
                }
            })?;
        let held = match compiled {
            Ok(held) => held,
            Err(why) => return Ok(Err(Stop::NotNow(does_not_build(&why)))),
        };
        for (i, held) in held.into_iter().enumerate() {
            let rel = c_files[i]
                .strip_prefix(&bench.base.root)
                .unwrap_or(&c_files[i]);
            bench
                .files
                .push((path_str(rel)?.to_string(), object(i), held));
        }
        let objects: Vec<PathBuf> = bench.files.iter().map(|(_, o, _)| o.clone()).collect();
        if let Err(why) = bench.link(&objects, &bench.program)? {
            return Ok(Err(Stop::NotNow(does_not_build(&why))));
        }
        Ok(Ok(bench))
    }

    /// `file`'s own arguments, `__FILE__` reading as the project names the
    /// file: a part says the original's name that way too, wherever the
    /// project stands.
    fn args(&self, file: &Path) -> Result<FileArgs, Error> {
        let mut args = self.base.file_args(file)?;
        args.flags.push(format!(
            "-fmacro-prefix-map={}/=",
            path_str(&self.base.root)?
        ));
        Ok(args)
    }

    /// Compile `source` to `out`: the warnings the compiler gave, each with
    /// the project's folder and the column left out, or its first words when
    /// it refused.
    fn compile(
        &self,
        source: &Path,
        args: &FileArgs,
        flags: &[&str],
        out: &Path,
    ) -> Result<Result<BTreeSet<String>, String>, Error> {
        let mut cflags: Vec<String> = flags.iter().map(|f| (*f).to_string()).collect();
        cflags.push("-c".to_string());
        let inputs = [source.to_path_buf()];
        let ran = self.runner.tool_run(&crate::cc_argv(&CcInvocation {
            args,
            cflags: &cflags,
            quiet: false,
            out,
            inputs: &inputs,
            libs: &[],
        })?)?;
        let said = String::from_utf8_lossy(&ran.stderr);
        let root = format!("{}/", path_str(&self.base.root)?);
        let mut lines = said.lines().map(|l| without_column(&l.replace(&root, "")));
        match ran.end {
            ChildEnd::Exited(status) if status.success() => {
                Ok(Ok(lines.filter(|l| l.contains("warning:")).collect()))
            }
            _ => Ok(Err(lines
                .find(|l| l.contains("error:"))
                .unwrap_or_else(|| "the compiler did not finish".to_string()))),
        }
    }

    /// Link `objects` into `out`; the linker's words when it cannot.
    fn link(&self, objects: &[PathBuf], out: &Path) -> Result<Result<(), String>, Error> {
        let args = self.base.link_file_args();
        let linked = crate::cc_outcome(
            &self.runner,
            &CcInvocation {
                args: &args,
                cflags: &[],
                quiet: true,
                out,
                inputs: objects,
                libs: &self.link_args,
            },
        )?;
        Ok(linked.map_err(|why| {
            let why = why.replace(&format!("{}/", self.base.root.display()), "");
            harness_core::features::one_line(&why)
        }))
    }
}

/// `file:12:5: words` without the 5: a line the harness changed (a `static`
/// gone) has its words further to the left.
fn without_column(line: &str) -> String {
    let mut fields = line.splitn(4, ':');
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some(file), Some(row), Some(column), Some(rest))
            if [row, column]
                .iter()
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) =>
        {
            format!("{file}:{row}:{rest}")
        }
        _ => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was left out of the check is said beside what was run.
    #[test]
    fn the_line_says_what_was_not_run() {
        let mut checked = Checked {
            runs: 3530,
            scenarios: 10,
            inputs: 440,
            ways: 8,
            ..Checked::default()
        };
        assert_eq!(
            checked_words(&checked),
            "The program built from the parts gave the same result as the original on 3,530 runs \
             (10 of its scenarios, 440 input files in 8 ways)"
        );
        checked.inputs_left = 72;
        checked.skipped = 3;
        assert_eq!(
            checked_words(&checked),
            "The program built from the parts gave the same result as the original on 3,530 runs \
             (10 of its scenarios, 440 of 512 input files in 8 ways, the others left out for \
             time, 3 more could not be compared: the original does not repeat them, or does not \
             finish)"
        );
    }
}
