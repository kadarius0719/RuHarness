//! A C file too large for one question, cut into several C files that are
//! the same program: the record of each cut, and what the rest of the
//! harness reads of it.
//!
//! A piece is one question to a model, and zstd's `zstd_compress.c`, 8,404
//! lines, is more than one question can carry. The harness cuts such a file
//! at the boundaries of whole functions (`harness_scan::cut_file`), checks
//! that the parts are the same program (`harness_oracle::cut`), and writes
//! them under the tool's own ledger (`<ledger>/cut/<file>/`), never into the
//! person's source. From then on the parts stand in the file's place: they
//! are the target's listed files ([`apply`]), so the scan, the plan, the
//! questions and every build read them as they read any C file of the
//! project.
//!
//! What still has to know that a file is a part, and so asks
//! [`TargetFile::part`](crate::config::TargetFile::part) or
//! [`part_at`]:
//!
//! - where it may lie (a listed file is otherwise never under `migration/`),
//!   and the folder its quoted includes are searched in first, which is the
//!   original's ([`crate::sources`]);
//! - that the original is one of the files it is made from, so an edit of
//!   the original puts it out of date ([`crate::sources::Resolver`]);
//! - the program digest, which a cut leaves as it was: the parts are the
//!   original ([`crate::features::program_digest`]);
//! - which pieces a verdict was judged with, when it was judged with the
//!   file whole ([`crate::deps::as_recorded`]);
//! - where bugs may be planted: its own functions, never what is repeated
//!   from another part ([`CutPart::own`]);
//! - the questions, which say that it is a part ([`words`]).

use crate::config::{Form, TargetContext, TargetFile};
use crate::deps::Lookup;
use crate::error::Error;
use crate::facts::Facts;
use crate::hash;
use crate::ledger::Ledger;
use crate::plan::{Plan, Unit, UnitStatus};
use crate::sources::Resolver;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The folder of the cuts under a ledger: a folder per cut file, and the
/// record.
pub const CUT_DIR: &str = "cut";
/// The record of every cut, in [`CUT_DIR`].
pub const RECORD_FILE: &str = "cuts.json";
/// The record's `schema`.
pub const SCHEMA_NAME: &str = "ruharness-cuts";
/// The record's `schema_version`.
pub const SCHEMA_VERSION: u64 = 1;
/// Largest record read.
const MAX_RECORD_BYTES: u64 = 16 << 20;
/// The number a change of the cutter or of the checks raises. Kept beside
/// what a cut was made from, never in it: a file once refused is tried again
/// and a cut nobody worked on is made again under the new rules, while the
/// parts someone worked on are as good as they were when they were checked.
///
/// 2 (2026-12-22): a part's declaration of what stands in another part keeps
/// the comment above it.
pub const RULES: u64 = 2;

/// Every cut of one target, and every file that could not be cut.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cuts {
    /// [`SCHEMA_NAME`].
    #[serde(default)]
    pub schema: String,
    /// [`SCHEMA_VERSION`].
    #[serde(default)]
    pub schema_version: u64,
    /// The files that are cut, sorted by path.
    #[serde(default)]
    pub files: Vec<CutFile>,
    /// The files that are too large and could not be cut, sorted by path.
    #[serde(default)]
    pub refused: Vec<Refused>,
}

/// One file that is cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutFile {
    /// The file, as the target lists it.
    pub file: String,
    /// Its size in bytes when it was cut.
    pub bytes: u64,
    /// The piece that held it, and nothing else, whole, when the plan had
    /// one: verdicts made before the cut name it among the pieces they were
    /// judged with. Empty once the parts are made from another C than those
    /// verdicts knew.
    #[serde(default)]
    pub piece: String,
    /// That piece's C digest ([`crate::deps::c_digest`]) at the cut: such a
    /// verdict still stands as long as it recorded this one, and as long as
    /// the file on disk still has it ([`crate::deps::Lookup::stands_whole`]).
    #[serde(default)]
    pub whole: String,
    /// The [`RULES`] it was made under.
    #[serde(default)]
    pub rules: u64,
    /// How many bytes of functions a part was allowed
    /// (`[plan] cut_part_bytes`).
    pub part_bytes: u64,
    /// What it was made from.
    pub made_from: MadeFrom,
    /// The parts, in the order of the file.
    pub parts: Vec<CutPart>,
    /// What was checked before the cut was taken.
    pub checked: Checked,
}

/// What a cut is made from: with none of these changed, the parts are still
/// the same program as the file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeFrom {
    /// The file's digest.
    pub file: String,
    /// Each project header it reads, with its digest.
    pub headers: BTreeMap<String, String>,
    /// The digest of the arguments it is compiled with.
    pub arguments: String,
}

/// One part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutPart {
    /// Its path, relative to the project root.
    pub path: String,
    /// Its digest as the harness wrote it: a part is never edited.
    pub digest: String,
    /// The functions whose bodies are its own, as the text names them,
    /// whichever branch of an `#if` they stand in.
    pub functions: Vec<String>,
    /// The byte ranges of its text that are its own: `[from, to]`, sorted.
    /// The rest stands in other parts too.
    pub own: Vec<[usize; 2]>,
    /// The inline functions and constant tables repeated in it from
    /// elsewhere in the file.
    pub repeated: Vec<String>,
    /// The functions and variables it defines that were private to the file
    /// and that another part names, in this build.
    pub shared: Vec<String>,
    /// Those it names that another part defines, in this build.
    pub uses: Vec<String>,
    /// The functions its object defines for other files.
    pub defines: Vec<String>,
    /// The variables its object defines for other files.
    pub variables: Vec<String>,
    /// The names its object takes from elsewhere.
    pub needs: Vec<String>,
}

/// What was checked before a cut was taken.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checked {
    /// When, UTC.
    pub at: String,
    /// The names the file's object gives other files.
    pub names_before: usize,
    /// The names the parts' objects give other files.
    pub names_after: usize,
    /// How many of the new ones are functions.
    pub functions_shared: usize,
    /// How many of the new ones are variables.
    pub variables_shared: usize,
    /// The private names that were taken elsewhere in the program: each with
    /// the name it got.
    pub renamed: BTreeMap<String, String>,
    /// The runs whose result was compared, each the same.
    pub runs: u64,
    /// How many of those were the tool's own scenarios.
    pub scenarios: u64,
    /// How many scenarios the tool has.
    #[serde(default)]
    pub scenarios_all: u64,
    /// The scenarios not run, for time.
    #[serde(default)]
    pub scenarios_left: u64,
    /// The scenarios whose input file could not be read.
    #[serde(default)]
    pub scenarios_unreadable: u64,
    /// The scenarios one of whose `files` ([`crate::beside`]) could not be
    /// read; left out when there is none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub scenarios_without_a_file: u64,
    /// The input files the others ran on, each in every way below.
    pub inputs: usize,
    /// The input files there were beside them: not run, for time.
    #[serde(default)]
    pub inputs_left: usize,
    /// The input files that could not be read, none of them in `inputs`.
    #[serde(default)]
    pub inputs_unreadable: u64,
    /// The input files left out because they are too large.
    #[serde(default)]
    pub inputs_too_large: usize,
    /// The ways the program was run on each input file.
    pub ways: usize,
    /// The ways left out: past the number of ways the check takes.
    #[serde(default)]
    pub ways_left: usize,
    /// How many of `runs` ended with an error, the same on both sides: they
    /// show that much and no more of the C between the program's start and
    /// its complaint.
    #[serde(default)]
    pub both_error: u64,
    /// The runs that could not be compared (the original itself does not
    /// give the same result twice, crashes or does not finish).
    pub skipped: u64,
}

/// Whether a count that is left out when it is 0 is 0.
fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A file too large for one question that could not be cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// The file, as the target lists it.
    pub file: String,
    /// What the attempt was made from: none of it changed, it is not made
    /// again.
    pub made_from: MadeFrom,
    /// The part size it was tried with.
    pub part_bytes: u64,
    /// The [`RULES`] it was tried under.
    #[serde(default)]
    pub rules: u64,
    /// Why, in words.
    pub why: String,
}

/// What a listed file is when it is one part of a larger file: the part, and
/// what it was cut from ([`TargetFile::part`](crate::config::TargetFile)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartOf {
    /// The file it was cut from.
    pub original: String,
    /// Its place among the parts, from 1.
    pub number: usize,
    /// How many parts there are.
    pub of: usize,
    /// The private names of the file that were taken elsewhere in the
    /// program, each with the name it has in the build
    /// ([`Checked::renamed`]): the part's first lines define the one as the
    /// other, so its text says the first and the program knows the second.
    pub renamed: BTreeMap<String, String>,
    /// Its own record.
    pub part: CutPart,
}

/// A ledger's cut folder.
pub fn cut_dir(ledger: &Path) -> PathBuf {
    ledger.join(CUT_DIR)
}

/// The path of part `number` of `file`, relative to the ledger folder:
/// `cut/lib/a.c/a-1.c`.
pub fn part_path(file: &str, number: usize) -> String {
    let stem = Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "part".to_string());
    format!("{CUT_DIR}/{file}/{stem}-{number}.c")
}

/// The way out of a record that cannot be used, every command's refusal
/// until then: what a plan does without one ([`parts_without_a_record`]).
fn way_out(ledger: &Path) -> String {
    let dir = cut_dir(ledger);
    let dir = dir.display();
    format!(
        "put {dir} back as the harness wrote it (from version control, if it is kept there); or \
         move that folder away, then run `{}` and `{}`: the file is cut again, and into the same \
         parts when nothing it was made from changed",
        command_in(ledger, "scan"),
        command_in(ledger, "plan")
    )
}

/// The record of `ledger`; an empty one when there is none.
pub fn read(ledger: &Path) -> Result<Cuts, Error> {
    let path = cut_dir(ledger).join(RECORD_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Cuts::default()),
        _ => {}
    }
    let unusable = |why: String| {
        Error::parse(
            &path,
            format!(
                "the record of the C files cut into parts cannot be used ({why}): {}",
                way_out(ledger)
            ),
        )
    };
    let bytes = crate::ledger::read_regular(&path, MAX_RECORD_BYTES)
        .map_err(|e| unusable(e.to_string()))?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| unusable(e.to_string()))?;
    // The version first: a newer record may have another shape.
    let version = value["schema_version"].as_u64().unwrap_or_default();
    if version > SCHEMA_VERSION {
        return Err(Error::SchemaTooNew {
            path,
            found: version,
            supported: SCHEMA_VERSION,
        });
    }
    let cuts: Cuts = serde_json::from_value(value).map_err(|e| unusable(e.to_string()))?;
    if cuts.schema != SCHEMA_NAME {
        return Err(unusable(format!("its schema is {:?}", cuts.schema)));
    }
    Ok(cuts)
}

/// Write the record of `ledger`, sorted; its folder must be there.
pub fn write(ledger: &Path, cuts: &Cuts) -> Result<(), Error> {
    let mut cuts = cuts.clone();
    cuts.schema = SCHEMA_NAME.to_string();
    cuts.schema_version = SCHEMA_VERSION;
    cuts.files.sort_by(|a, b| a.file.cmp(&b.file));
    cuts.refused.sort_by(|a, b| a.file.cmp(&b.file));
    let path = cut_dir(ledger).join(RECORD_FILE);
    let mut text = serde_json::to_string_pretty(&cuts)
        .map_err(|e| Error::Invariant(format!("the record of the cut files: {e}")))?;
    text.push('\n');
    crate::ledger::write_atomic(&path, text.as_bytes())
}

/// Put the parts of every cut file in the file's place among the target's
/// listed files. A folder target lists none, so none of its files is cut. A
/// cut file the target no longer lists is passed over. Whether a part is
/// there, and as it was written, is asked where it is read and built
/// ([`out_of_date`]), so that `harness plan` can write one again.
pub fn apply(ctx: &mut TargetContext) -> Result<(), Error> {
    let ledger_rel = ctx.ledger_rel();
    let Form::FileList(list) = &mut ctx.config.target.form else {
        return Ok(());
    };
    let cuts = read(&ctx.ledger)?;
    for cut in &cuts.files {
        let Some(at) = list.files.iter().position(|f| f.path == cut.file) else {
            continue;
        };
        for (i, part) in cut.parts.iter().enumerate() {
            // The record is read back from a folder others may have
            // written: a part is only ever the file the harness writes.
            if part.path != format!("{ledger_rel}/{}", part_path(&cut.file, i + 1)) {
                return Err(Error::parse(
                    cut_dir(&ctx.ledger).join(RECORD_FILE),
                    format!(
                        "part {} of {} is not where the harness writes it: {}",
                        i + 1,
                        crate::text::safe_line(&cut.file),
                        way_out(&ctx.ledger)
                    ),
                ));
            }
        }
        let of = cut.parts.len();
        let whole = list.files.remove(at);
        for (i, part) in cut.parts.iter().enumerate() {
            list.files.insert(
                at + i,
                TargetFile {
                    path: part.path.clone(),
                    include_dirs: whole.include_dirs.clone(),
                    part: Some(Box::new(PartOf {
                        original: cut.file.clone(),
                        number: i + 1,
                        of,
                        renamed: cut
                            .checked
                            .renamed
                            .iter()
                            .filter(|(from, to)| {
                                let is_name = crate::config::flags::is_identifier;
                                is_name(from) && is_name(to)
                            })
                            .map(|(from, to)| (from.clone(), to.clone()))
                            .collect(),
                        part: part.clone(),
                    })),
                },
            );
        }
    }
    Ok(())
}

/// `ctx` as the person's `harness.toml` states it: every cut file whole.
pub fn uncut(ctx: &TargetContext) -> TargetContext {
    let mut ctx = ctx.clone();
    if let Form::FileList(list) = &mut ctx.config.target.form {
        list.files = std::mem::take(&mut list.files)
            .into_iter()
            .filter_map(|f| match f.part {
                None => Some(f),
                Some(part) if part.number == 1 => Some(TargetFile {
                    path: part.original,
                    include_dirs: f.include_dirs,
                    part: None,
                }),
                Some(_) => None,
            })
            .collect();
    }
    ctx
}

/// A declaration with every whole word `from` of it written `to`.
pub fn with_name(declaration: &str, from: &str, to: &str) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::with_capacity(declaration.len());
    let mut rest = declaration;
    while let Some(start) = rest.find(word) {
        let end = rest[start..]
            .find(|c| !word(c))
            .map_or(rest.len(), |n| start + n);
        let found = &rest[start..end];
        out.push_str(&rest[..start]);
        out.push_str(if found == from { to } else { found });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The parts among `ctx`'s listed files, in order.
pub fn parts(ctx: &TargetContext) -> impl Iterator<Item = &PartOf> {
    ctx.config
        .target
        .files()
        .unwrap_or_default()
        .iter()
        .filter_map(|f| f.part.as_deref())
}

/// The part at `path` (relative to the project root), when it is one.
pub fn part_at<'a>(ctx: &'a TargetContext, path: &str) -> Option<&'a PartOf> {
    parts(ctx).find(|p| p.part.path == path)
}

/// The part `unit` holds, when its C is one.
pub fn part_of<'a>(ctx: &'a TargetContext, unit: &Unit) -> Option<&'a PartOf> {
    unit.files.iter().find_map(|f| part_at(ctx, f))
}

/// `files` (an include closure, relative to the project root) without the
/// files a part was cut from: what a reader is shown and what a build reads.
/// The closure holds them so that a change of one is seen.
pub fn without_originals(ctx: &TargetContext, files: Vec<String>) -> Vec<String> {
    let originals: BTreeSet<&str> = parts(ctx).map(|p| p.original.as_str()).collect();
    files
        .into_iter()
        .filter(|f| !originals.contains(f.as_str()))
        .collect()
}

/// What a cut of the listed file `file` would be made from today. `whole` is
/// the target with every file whole ([`uncut`]), `resolver` its include
/// rule.
pub fn made_from(
    whole: &TargetContext,
    resolver: &Resolver,
    file: &str,
) -> Result<MadeFrom, Error> {
    let root = resolver.root();
    let start = [file.to_string()];
    let closure = resolver.closure_from(Vec::new(), &start, &mut |rel| {
        crate::sources::names_on_disk(root, rel)
    });
    let mut headers = BTreeMap::new();
    for rel in closure.into_iter().filter(|rel| rel != file) {
        let digest = hash::file_hash(&root.join(&rel))?;
        headers.insert(rel, digest);
    }
    let mut arguments: Vec<u8> = Vec::new();
    let mut field = |s: &str| {
        arguments.extend_from_slice(s.as_bytes());
        arguments.push(0);
    };
    for listed in resolver.listed().iter().filter(|l| l.path == file) {
        listed.include_dirs.iter().for_each(|d| field(d));
    }
    field("flags");
    if let Some(configuration) = whole.config.target.configuration() {
        for flag in resolver.resolved_flags(&configuration.flags) {
            field(&flag);
        }
    }
    Ok(MadeFrom {
        file: hash::file_hash(&root.join(file))?,
        headers,
        arguments: hash::bytes_hash(&arguments),
    })
}

/// Which text of C a yes to `unit` is for ([`crate::adopt::say_yes`]):
/// `None` for a unit that is no part of a cut file, whose yes stays through
/// any edit of its C; for a part, a hash of what is C in its files on disk.
/// The two things the harness writes into a part that say where the text came
/// from and not what it does are left out, its first line ("Part 2 of 3 of
/// …") and the `#line` markers: a cut into more parts, or a line added above
/// the part's functions, leaves the part's text what it was.
pub fn text_of_parts(root: &Path, unit: &crate::Unit) -> Result<Option<String>, Error> {
    if unit.cut_from.is_empty() {
        return Ok(None);
    }
    let mut text = Vec::new();
    for file in &unit.files {
        let bytes =
            crate::ledger::read_regular(&root.join(file), crate::sources::MAX_SOURCE_BYTES)?;
        for (n, line) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
            let says_where_from = is_line_marker(line) || n == 0 && is_part_heading(line);
            if !says_where_from {
                text.extend_from_slice(line);
            }
        }
        // Where one file ends counts: no C file holds this byte.
        text.push(0);
    }
    Ok(Some(hash::bytes_hash(&text)))
}

/// Whether `line` is the harness's own first line of a part: one comment and
/// nothing after it.
fn is_part_heading(line: &[u8]) -> bool {
    let text = String::from_utf8_lossy(line);
    let comment = text.strip_prefix("/* Part ").and_then(|rest| {
        rest.strip_suffix(" Made by the harness from that file: do not edit it. */\n")
    });
    comment.is_some_and(|between| !between.contains("*/"))
}

/// Whether `line` is a marker as the harness writes them: `#line 12`, or
/// `#line 1 "src/big.c"`, and nothing else on the line.
fn is_line_marker(line: &[u8]) -> bool {
    let Some(rest) = line.strip_prefix(b"#line ") else {
        return false;
    };
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    let rest = rest[digits..].trim_ascii();
    let named = rest.len() >= 2 && rest.starts_with(b"\"") && rest.ends_with(b"\"");
    digits > 0 && (rest.is_empty() || named && !rest[1..rest.len() - 1].contains(&b'"'))
}

/// Whether the parts of `cut` are on disk as the harness wrote them.
pub fn intact(root: &Path, cut: &CutFile) -> bool {
    cut.parts
        .iter()
        .all(|p| hash::file_hash(&root.join(&p.path)).is_ok_and(|now| now == p.digest))
}

/// The first cut file of `ctx` whose parts may no longer be the same program
/// as the file: the file, a header it reads or its arguments changed since,
/// or a part itself did. The sentence says which, and what to do. Nothing is
/// built from such parts.
pub fn out_of_date(ctx: &TargetContext) -> Result<Option<String>, Error> {
    if parts(ctx).next().is_none() {
        return Ok(None);
    }
    let whole = uncut(ctx);
    let Some(resolver) = Resolver::of(&whole)? else {
        return Ok(None);
    };
    let plan = command(ctx, "plan");
    for cut in read(&ctx.ledger)?.files {
        if !parts(ctx).any(|p| p.original == cut.file) {
            continue;
        }
        let file = crate::text::safe_line(&cut.file);
        let now = parts_now(&whole, &resolver, &cut)?;
        if now == Some(PartsNow::Damaged) {
            return Ok(Some(format!(
                "a part of {file} is missing or was changed; the harness writes the parts, from \
                 {file} itself: run `{plan}` to have them written again"
            )));
        }
        if now.is_some() {
            return Ok(Some(format!(
                "{file}, or something it is compiled with, changed since it was cut into {} parts, \
                 so the parts may no longer be the same program: run `{plan}`",
                cut.parts.len()
            )));
        }
    }
    Ok(None)
}

/// Why the C of a piece that is a part of a cut file is out of date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartOutOfDate {
    /// `its C is a part of src/big.c, and that file changed since it was
    /// cut`.
    pub why: String,
    /// What to do, with the commands.
    pub way_out: String,
    /// Work on the parts exists and the file itself changed, so `harness
    /// plan` alone never mends them: that takes the person's word, or the
    /// file as it was.
    pub kept: bool,
    /// The way out begins with `harness scan`: something the parts are
    /// compiled with changed since it, and a plan that finds other parts and
    /// leaves the ones there are would stop at the older scan.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scan_first: bool,
}

impl PartOutOfDate {
    /// Why and what to do, in one sentence.
    pub fn words(&self) -> String {
        format!("{}: {}", self.why, self.way_out)
    }
}

/// [`out_of_date`] for one piece: `None` when `unit` is no part, and when
/// its parts are still the file's.
pub fn part_out_of_date(
    ctx: &TargetContext,
    facts: &crate::Facts,
    lookup: &Lookup<'_>,
    unit: &Unit,
) -> Option<PartOutOfDate> {
    let original = &part_of(ctx, unit)?.original;
    let state = lookup.parts_now(ctx, original)?;
    let file = crate::text::safe_line(original);
    let plan = command(ctx, "plan");
    if state == PartsNow::Damaged {
        return Some(PartOutOfDate {
            why: format!(
                "its C is a part of {file}, and a part of that file is missing or was changed"
            ),
            way_out: format!("`{plan}` writes the parts again, from {file} itself"),
            kept: false,
            scan_first: false,
        });
    }
    let cuts = read(&ctx.ledger).ok()?.files;
    let ledger = Ledger::of(ctx);
    let worked = (cuts.iter().filter(|c| c.file == *original))
        .any(|cut| (pieces(lookup.plan(), cut).iter()).any(|u| worked_on(&ledger, u)));
    // The same text cut again comes out the same nearly always: the plan
    // tries it, checks the parts as they compile now, and keeps the work.
    let around = state == PartsNow::Around;
    let scan_first = worked && around && !lookup.scan_is_current(ctx, facts);
    Some(PartOutOfDate {
        why: if around {
            format!(
                "its C is a part of {file}, and a header that file reads, or a setting it is \
                 compiled with, changed since it was cut"
            )
        } else {
            format!("its C is a part of {file}, and that file changed since it was cut")
        },
        way_out: if worked && around {
            let first = match scan_first {
                true => format!("run `{}` first; then ", command(ctx, "scan")),
                false => String::new(),
            };
            format!(
                "{first}`{plan}` takes the parts again if they come out the same, and says what \
                 to do if they do not"
            )
        } else if worked {
            format!("put it back as it was, or `{plan} --cut-again {file}` cuts it as it is now")
        } else {
            format!("`{plan}` cuts it as it is now")
        },
        kept: worked && !around,
        scan_first,
    })
}

/// Whether the parts of a cut file are still the file's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartsNow {
    /// A part is missing, or is not what the harness wrote.
    Damaged,
    /// The file changed since.
    Changed,
    /// The file is as it was; a header it reads or its arguments changed.
    Around,
}

/// What is wrong with the parts of `cut`, `None` when nothing is. `whole`
/// and `resolver` as [`made_from`] takes them.
fn parts_now(
    whole: &TargetContext,
    resolver: &Resolver,
    cut: &CutFile,
) -> Result<Option<PartsNow>, Error> {
    if !intact(resolver.root(), cut) {
        return Ok(Some(PartsNow::Damaged));
    }
    let now = made_from(whole, resolver, &cut.file)?;
    Ok(if now == cut.made_from {
        None
    } else if now.file == cut.made_from.file {
        Some(PartsNow::Around)
    } else {
        Some(PartsNow::Changed)
    })
}

/// [`parts_now`] of the cut file `file`; `None` too when it cannot be told,
/// which [`out_of_date`] says.
pub(crate) fn parts_of_file_now(ctx: &TargetContext, file: &str) -> Option<PartsNow> {
    let whole = uncut(ctx);
    let resolver = Resolver::of(&whole).ok()??;
    let cuts = read(&ctx.ledger).ok()?.files;
    let cut = cuts.iter().find(|c| c.file == file)?;
    // A file that is gone is no longer what was cut.
    parts_now(&whole, &resolver, cut).unwrap_or(Some(PartsNow::Changed))
}

/// What was done on a piece before now ([`work_on`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// Nothing: its file may be cut, and its cut made again.
    None,
    /// It has a test program, a model was asked about it, or its status says
    /// that someone is at it.
    Done,
    /// The person (or a plan) set it aside: `blocked`.
    SetAside,
    /// Its folder holds records that cannot be read: there may be work in it.
    Unreadable,
}

/// What was done on `unit`. A cut is not made of a file whose piece has
/// anything but [`Work::None`], and not made again once a part has.
pub fn work_on(ledger: &Ledger, unit: &Unit) -> Work {
    let there = |path: &Path| match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(()),
    };
    let tried = [
        there(&ledger.driver_path(&unit.id)),
        crate::attempts::load_unit_attempts(ledger, &unit.id)
            .map(|a| !a.is_empty())
            .map_err(|_| ()),
        crate::attempts::load_unit_driver_attempts(ledger, &unit.id)
            .map(|a| !a.is_empty())
            .map_err(|_| ()),
    ];
    if !matches!(unit.status, UnitStatus::Pending | UnitStatus::Blocked)
        || tried.contains(&Ok(true))
    {
        Work::Done
    } else if tried.contains(&Err(())) {
        Work::Unreadable
    } else if unit.status == UnitStatus::Blocked {
        Work::SetAside
    } else {
        Work::None
    }
}

/// Whether [`work_on`] found any.
pub fn worked_on(ledger: &Ledger, unit: &Unit) -> bool {
    work_on(ledger, unit) != Work::None
}

/// Whether a ledger that has no plan may hold work all the same: its pieces'
/// folder has something in it, or cannot be read. Without the plan nobody
/// can say whose it is.
pub fn work_without_a_plan(ledger: &Ledger) -> bool {
    match std::fs::read_dir(ledger.dir().join("units")) {
        Ok(mut entries) => entries.next().is_some(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The pieces of `plan` that are parts of `file` and hold work, or records
/// that cannot be read, for a file the record does not have as cut: the
/// record was lost, and what was done on them hangs on the same parts being
/// made again. One nobody worked on, or that was only set aside, loses
/// nothing with its part.
pub fn parts_without_a_record<'p>(
    ledger: &Ledger,
    plan: &'p Plan,
    cuts: &Cuts,
    file: &str,
) -> Vec<&'p Unit> {
    if cuts.files.iter().any(|c| c.file == file) {
        return Vec::new();
    }
    plan.units
        .iter()
        .filter(|u| u.cut_from == file)
        .filter(|u| matches!(work_on(ledger, u), Work::Done | Work::Unreadable))
        .collect()
}

/// The pieces of `plan` that hold a part of `cut`, in the order of the file.
pub fn pieces<'p>(plan: &'p Plan, cut: &CutFile) -> Vec<&'p Unit> {
    cut.parts
        .iter()
        .filter_map(|p| plan.units.iter().find(|u| u.files.contains(&p.path)))
        .collect()
}

/// The verdicts made before a cut name the whole file's piece among those
/// they were judged with. `recorded` stands for today's `now` when the only
/// difference is that file: it was linked whole and as C, its digest is the
/// one it had when it was cut, and every piece of it linked today is C still.
/// What it alone needed is no longer linked for every part, so an entry of
/// `recorded` that `now` lacks is held to its own digest today
/// (`digest_now`). `cuts` are those whose file is today the one the verdicts
/// knew ([`crate::deps::Lookup::stands_whole`]): the record alone compares
/// two things of the past.
pub(crate) fn stands(
    cuts: &[CutFile],
    plan: &Plan,
    recorded: &[crate::deps::Dependency],
    now: &[crate::deps::Dependency],
    digest_now: &dyn Fn(&str) -> Option<crate::deps::Dependency>,
) -> bool {
    use crate::deps::DependencyKind;
    let mut parts: BTreeSet<&str> = BTreeSet::new();
    let mut whole: BTreeSet<&str> = BTreeSet::new();
    for cut in cuts {
        let named = recorded.iter().any(|d| {
            d.kind == DependencyKind::C
                && !cut.whole.is_empty()
                && d.unit == cut.piece
                && d.digest == cut.whole
        });
        if named {
            whole.insert(cut.piece.as_str());
            parts.extend(pieces(plan, cut).iter().map(|u| u.id.as_str()));
        }
    }
    if whole.is_empty() {
        return false;
    }
    let rest: Vec<_> = now
        .iter()
        .filter(|d| !parts.contains(d.unit.as_str()))
        .collect();
    let parts_are_c = now
        .iter()
        .filter(|d| parts.contains(d.unit.as_str()))
        .all(|d| d.kind == DependencyKind::C);
    parts_are_c
        && rest.iter().all(|d| recorded.contains(d))
        && recorded
            .iter()
            .filter(|d| !whole.contains(d.unit.as_str()) && !rest.contains(d))
            .all(|d| digest_now(&d.unit).as_ref() == Some(d))
}

/// [`command`] for the target whose ledger is `ledger`, for a reader that
/// holds no more of it: a mapped tool's is `migration/tools/<id>`.
pub(crate) fn command_in(ledger: &Path, what: &str) -> String {
    let tools = Path::new(crate::ledger::MIGRATION_DIR).join(crate::config::TOOLS_DIR);
    let tool = ledger
        .parent()
        .filter(|above| above.ends_with(tools))
        .and_then(|_| ledger.file_name())
        .map(|tool| tool.to_string_lossy().into_owned());
    command_for(tool.as_ref(), what)
}

/// A `harness` command for `ctx`, its tool named when it has one.
pub fn command(ctx: &TargetContext, what: &str) -> String {
    command_for(ctx.tool.as_ref(), what)
}

fn command_for(tool: Option<&String>, what: &str) -> String {
    match tool {
        Some(tool) => format!("harness {what} --tool {tool}"),
        None => format!("harness {what}"),
    }
}

/// `n` and its noun.
fn count(n: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        crate::inputs_check::thousands(n as u64),
        if n == 1 { one } else { many }
    )
}

/// The names of a list, with "and" before the last. The record they come
/// from lies in the person's project, and they are printed into a question:
/// what is no C name is left out.
fn names(names: &[String]) -> String {
    let quoted: Vec<String> = names
        .iter()
        .filter(|n| crate::config::flags::is_identifier(n))
        .map(|n| format!("`{n}`"))
        .collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// What a question says of a piece whose C is a part, one plain paragraph;
/// `None` for every other piece.
pub fn words(ctx: &TargetContext, unit: &Unit) -> Option<String> {
    let part = part_of(ctx, unit)?;
    let mut out = format!(
        "This file is part {} of {} of a larger file, `{}`, that the harness cut into parts, each \
         moved on its own. A function that stands here with a prototype and no body lives in \
         another part, or in another file of the program; the types, macros and declarations \
         before this part's functions are those of the whole file. The other parts may read those \
         types too, so any object of such a type that leaves this part's functions, or is handed \
         to them, is laid out as the C has it, in the Rust of this part as well, and a test \
         program may fill it and print its fields.",
        part.number,
        part.of,
        crate::text::safe_line(&part.original)
    );
    if !part.part.repeated.is_empty() {
        out.push_str(&format!(
            " {} stand{} in other parts too: each part keeps a private copy, as each file that \
             includes a header does.",
            names(&part.part.repeated),
            if part.part.repeated.len() == 1 {
                "s"
            } else {
                ""
            },
        ));
    }
    match (part.part.shared.is_empty(), part.part.uses.is_empty()) {
        (true, true) => {
            out.push_str(" No name that was private to the file is used between the parts here.");
        }
        (shared, uses) => {
            out.push_str(
                " Names that were private to the file and can now be called between its parts:",
            );
            if !shared {
                out.push_str(&format!(" this part defines {}", names(&part.part.shared)));
            }
            if !uses {
                out.push_str(&format!(
                    "{} uses {}",
                    if shared { " this part" } else { ", and" },
                    names(&part.part.uses)
                ));
            }
            out.push('.');
        }
    }
    // Only the names this part has to do with.
    let known = |to: &String| part.part.shared.contains(to) || part.part.uses.contains(to);
    let renamed: Vec<String> = part
        .renamed
        .iter()
        .filter(|(_, to)| known(to))
        .map(|(from, to)| format!("`{from}` is `{to}`"))
        .collect();
    if !renamed.is_empty() {
        out.push_str(&format!(
            " Another file of the program has a function or variable of the same name, so in the \
             built program: {} (the `#define` lines at the top of this part do it; its text keeps \
             the short name).",
            renamed.join(", ")
        ));
    }
    Some(out)
}

/// `u-big-1 to u-big-3`: the pieces of `plan` that are parts of `file`.
pub(crate) fn span(plan: &Plan, file: &str) -> String {
    let mut held: Vec<&Unit> = (plan.units.iter()).filter(|u| u.cut_from == file).collect();
    // By number, 10 after 9.
    held.sort_by_key(|u| (u.id.len(), u.id.as_str()));
    first_to_last(&held)
}

fn first_to_last(units: &[&Unit]) -> String {
    match units {
        [first, .., last] => format!("{} to {}", first.id, last.id),
        [one] => one.id.clone(),
        [] => String::new(),
    }
}

/// One line per cut file: its pieces, and what the cut costs. Printed by
/// `harness state status`; the cockpit lists the parts as pieces, each named
/// after its file, and says there only that the file itself was cut.
pub fn status_lines(ctx: &TargetContext, plan: &Plan) -> Vec<String> {
    if parts(ctx).next().is_none() {
        return Vec::new();
    }
    let Ok(cuts) = read(&ctx.ledger) else {
        return Vec::new();
    };
    cuts.files
        .iter()
        .filter(|cut| parts(ctx).any(|p| p.original == cut.file))
        .map(|cut| {
            let ids = first_to_last(&pieces(plan, cut));
            let mut shared = count(
                cut.checked.functions_shared,
                "function that was private to it can now be called between them",
                "functions that were private to it can now be called between them",
            );
            if cut.checked.variables_shared > 0 {
                shared.push_str(&format!(
                    ", and {} shared",
                    count(cut.checked.variables_shared, "variable is", "variables are")
                ));
            }
            format!(
                "{} is cut into {} pieces ({ids}); {shared}",
                crate::text::safe_line(&cut.file),
                cut.parts.len()
            )
        })
        .collect()
}

/// The whole-file piece's C digest today, for the record of a cut: `None`
/// when the plan has no such piece, or one that holds other files too (its
/// digest then says more than the file's, and could not be worked out again
/// from the file).
pub fn whole_piece(
    ctx: &TargetContext,
    facts: &Facts,
    plan: &Plan,
    file: &str,
) -> Option<(String, String)> {
    let unit = plan
        .units
        .iter()
        .find(|u| u.files.iter().any(|f| f == file))?;
    if unit.files.iter().any(|f| f != file) {
        return None;
    }
    let digest = Lookup::new(plan).c_digest(ctx, facts, unit);
    Some((unit.id.clone(), digest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::{Dependency, DependencyKind};

    fn dep(unit: &str, kind: DependencyKind, digest: &str) -> Dependency {
        Dependency {
            unit: unit.into(),
            kind,
            digest: digest.into(),
        }
    }

    fn part(path: &str) -> CutPart {
        CutPart {
            path: path.into(),
            digest: String::new(),
            functions: Vec::new(),
            own: Vec::new(),
            repeated: Vec::new(),
            shared: Vec::new(),
            uses: Vec::new(),
            defines: Vec::new(),
            variables: Vec::new(),
            needs: Vec::new(),
        }
    }

    /// A verdict made with a file whole stands for its parts, and for
    /// nothing else that changed.
    #[test]
    fn a_record_made_with_the_file_whole_stands_for_its_parts_only() {
        let plan = Plan::parse(
            Path::new("plan.toml"),
            "schema_version = 2\n\n\
             [[unit]]\nid = \"u-a-1\"\nstatus = \"pending\"\nfiles = [\"cut/a-1.c\"]\n\n\
             [[unit]]\nid = \"u-a-2\"\nstatus = \"pending\"\nfiles = [\"cut/a-2.c\"]\n\n\
             [[unit]]\nid = \"u-b\"\nstatus = \"pending\"\nfiles = [\"b.c\"]\n",
        )
        .expect("loads");
        let cut = CutFile {
            file: "a.c".into(),
            bytes: 0,
            piece: "u-a".into(),
            whole: "whole".into(),
            rules: RULES,
            part_bytes: 0,
            made_from: MadeFrom::default(),
            parts: vec![part("cut/a-1.c"), part("cut/a-2.c")],
            checked: Checked::default(),
        };
        use DependencyKind::{Rust, C};
        let now = [dep("u-a-1", C, "one"), dep("u-b", C, "b")];
        let recorded = [dep("u-a", C, "whole"), dep("u-b", C, "b")];
        let today = |id: &str| (id == "u-b").then(|| dep("u-b", C, "b"));
        let holds = |cuts: &[CutFile], recorded: &[Dependency], now: &[Dependency]| {
            stands(cuts, &plan, recorded, now, &today)
        };
        let cuts = std::slice::from_ref(&cut);
        assert!(holds(cuts, &recorded, &now));
        // What only the whole file needed is held to its own digest.
        assert!(holds(cuts, &recorded, &now[..1]));
        let gone = [dep("u-a", C, "whole"), dep("u-c", C, "c")];
        assert!(!holds(cuts, &gone, &now[..1]));

        // The file is no longer that one: the caller keeps such cuts out.
        assert!(!holds(&[], &recorded, &now));
        // Judged with the file as it was before, or with its Rust.
        assert!(!holds(
            cuts,
            &[dep("u-a", C, "older"), recorded[1].clone()],
            &now
        ));
        assert!(!holds(
            cuts,
            &[dep("u-a", Rust, "whole"), recorded[1].clone()],
            &now
        ));
        // A cut that holds for no older verdict.
        let mut later = cut.clone();
        later.whole = String::new();
        assert!(!holds(
            &[later],
            &[dep("u-a", C, ""), recorded[1].clone()],
            &now
        ));
        // A part in Rust, another piece changed, or one more of them.
        assert!(!holds(
            cuts,
            &recorded,
            &[dep("u-a-1", Rust, "one"), now[1].clone()]
        ));
        assert!(!holds(
            cuts,
            &recorded,
            &[now[0].clone(), dep("u-b", C, "new")]
        ));
        assert!(!holds(
            cuts,
            &recorded,
            &[now[0].clone(), now[1].clone(), dep("u-c", C, "c")]
        ));
    }

    #[test]
    fn a_name_is_replaced_as_a_whole_word_wherever_it_stands() {
        assert_eq!(
            with_name("static int step(int n, int steps)", "step", "a__step"),
            "static int a__step(int n, int steps)"
        );
        assert_eq!(
            with_name("int size[3]", "size", "a__size"),
            "int a__size[3]"
        );
        assert_eq!(with_name("int my_size", "size", "a__size"), "int my_size");
    }

    /// The tool a command is for is read off its ledger's place.
    #[test]
    fn a_command_names_the_tool_of_its_ledger() {
        assert_eq!(
            command_in(Path::new("/p/migration/tools/t-a"), "plan"),
            "harness plan --tool t-a"
        );
        assert_eq!(
            command_in(Path::new("/p/migration"), "plan"),
            "harness plan"
        );
    }
}
