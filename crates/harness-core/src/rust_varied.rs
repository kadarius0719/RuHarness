//! What was once seen not to give the same result on every run
//! (docs/SCHEMAS.md "rust-found-to-vary.jsonl"): a piece's Rust, under what
//! it was judged with. One check that passes proves nothing against such a
//! finding, so it stands for those files on those inputs for good, whatever
//! became of the try that saw it: finished, dropped, its repair never
//! answered, its question asked in other words since.
//!
//! One kind says nothing certain the first time: runs that did not end in
//! time, or could not be started, which a busy machine does too. The first
//! time is a note beside the list, `units/<piece>/rust-not-ended/<key>.json`,
//! one for each Rust and what it was judged with, and holds nothing. A check
//! of the same that passes moves it away ([`passed`]); a second time in a row
//! goes on the list, marked, and holds while runs are given no more time than
//! they had then ([`Finding::limit_secs`]).
//!
//! `units/<piece>/rust-found-to-vary.jsonl` is only ever added to, at the
//! moment a check sees it, so what is in it holds. [`known`] is the one place
//! that asks it, and everything that may accept Rust asks that. A project an
//! earlier harness made has no such file: there the tries' own records are all
//! that is known.

use crate::error::Error;
use crate::ledger::Ledger;
use crate::verdict::{
    rust_cut_off_how, says_only_cut_off, says_rust_only_cut_off, says_rust_varies,
    says_rust_varies_for_certain, Check, CutOff, Verdict, VerdictInputs,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The largest file read or written.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The two files of a piece's Rust that a model (or a hand edit) writes, by
/// their path in its crate; the harness writes every other.
const FILES: [&str; 2] = ["src/logic.rs", "src/ffi.rs"];

/// One line of the file, and what a note holds: what was seen, of which Rust,
/// judged with what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// The digest of the Rust's own two files ([`files_digest`]).
    pub files: String,
    /// The digest of what they were judged with: the piece's C, its test
    /// program, the tools and the linked pieces
    /// ([`crate::verdict::judged_by`]).
    pub inputs: String,
    /// The digest of the harness's own modules beside them
    /// ([`modules_digest`]): once the harness mends one, the program that
    /// varied is not the one that would run. Left out when there are none;
    /// it then holds beside any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modules: String,
    /// The check that saw it.
    pub check: String,
    /// What it said.
    pub detail: String,
    /// It was seen in two checks of these files in a row. Asked of one that
    /// came from runs cut off alone ([`says_only_cut_off`]), which once proves
    /// nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seen_twice: bool,
    /// How long a run was given then, in seconds; only of one that came from
    /// runs cut off alone. With more time the same Rust may end well, so it
    /// says nothing under a longer limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_secs: Option<u64>,
    /// The day, `YYYY-MM-DD` (UTC).
    pub on: String,
    /// The try whose files they were, where the check knew it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<String>,
}

/// What a finding holds for: one Rust, judged with the same.
#[derive(Debug, Clone, Copy)]
pub struct Of<'a> {
    /// [`Finding::files`].
    pub files: &'a str,
    /// [`Finding::inputs`].
    pub inputs: &'a str,
    /// [`Finding::modules`].
    pub modules: &'a str,
    /// How long a run of it is given now
    /// ([`crate::config::TargetConfig::run_limit_secs`]). No part of which
    /// Rust it is: it decides what runs that were cut off say of it.
    pub limit_secs: u64,
}

/// The digest of the modules the harness itself wrote into the crate in
/// `dir` ([`crate::worth_knowing::HARNESS_MODULES`]), by their names; empty
/// when it holds none.
pub fn modules_digest(dir: &Path) -> Result<String, Error> {
    let mut modules = Vec::new();
    for name in crate::worth_knowing::HARNESS_MODULES {
        let path = dir.join("src").join(name);
        match std::fs::read(&path) {
            Ok(bytes) => modules.push((name, crate::hash::bytes_hash(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(path, e)),
        }
    }
    if modules.is_empty() {
        return Ok(String::new());
    }
    // Strings: nothing here can fail to serialize.
    Ok(crate::hash::bytes_hash(
        &serde_json::to_vec(&modules).unwrap_or_default(),
    ))
}

/// The digest of a piece's Rust: `logic` and `ffi`, the texts of its
/// `src/logic.rs` and `src/ffi.rs`, whatever the harness puts beside them.
pub fn files_digest(logic: &str, ffi: &str) -> String {
    // Strings: nothing here can fail to serialize.
    let texts = serde_json::to_vec(&[(FILES[0], logic), (FILES[1], ffi)]);
    crate::hash::bytes_hash(&texts.unwrap_or_default())
}

/// [`files_digest`] of the crate in `dir`; `None` when it does not hold the
/// two files.
fn digest_of_crate(dir: &Path) -> Option<String> {
    let [logic, ffi] = FILES.map(|file| std::fs::read_to_string(dir.join(file)).ok());
    Some(files_digest(&logic?, &ffi?))
}

impl Finding {
    /// It holds where runs are given `limit_secs`. One made of runs that did
    /// not end or could not be started holds once it was seen twice (until
    /// then a busy machine may be all there was to it), and not once they are
    /// given longer.
    fn holds(&self, limit_secs: u64) -> bool {
        self.certain() || self.seen_twice && self.counts_under(limit_secs)
    }

    /// What it says where runs are given `limit_secs`: [`Finding::holds`],
    /// with why it does not.
    fn weight(&self, limit_secs: u64) -> Weight {
        match self.limit_secs {
            _ if self.holds(limit_secs) => Weight::Counts,
            Some(then) if self.seen_twice => Weight::CutOffWithLessTime {
                how: rust_cut_off_how(&self.detail),
                then,
                today: limit_secs,
            },
            _ => Weight::CutOffOnce,
        }
    }

    /// Runs are given no more time than when it was seen.
    fn counts_under(&self, limit_secs: u64) -> bool {
        crate::found_to_vary::counts_under(self.limit_secs, limit_secs)
    }

    /// Whether `of` is not accepted for it: one that names no module of the
    /// harness's holds beside any.
    fn holds_for(&self, of: Of<'_>) -> bool {
        let modules = match self.modules.is_empty() {
            true => "",
            false => of.modules,
        };
        self.is_of(Of { modules, ..of }) && self.holds(of.limit_secs)
    }

    /// A run of it ended and was wrong: that no time limit had a part in.
    fn certain(&self) -> bool {
        !says_only_cut_off(&self.detail)
    }

    fn is_of(&self, of: Of<'_>) -> bool {
        (
            self.files.as_str(),
            self.inputs.as_str(),
            self.modules.as_str(),
        ) == (of.files, of.inputs, of.modules)
    }

    /// `<check>: <detail>`.
    pub fn words(&self) -> String {
        format!("{}: {}", self.check, self.detail)
    }

    /// `verdict`, of these files on these inputs, as it is to be taken: red,
    /// with what was seen, though this check did not see it.
    pub fn stands_against(&self, verdict: Verdict) -> Verdict {
        verdict.with_what_an_earlier_check_saw(Check {
            name: self.check.clone(),
            passed: false,
            detail: self.detail.clone(),
        })
    }
}

/// What was seen to vary of the Rust `of` of `unit`, and holds: what is
/// certain before what runs that were cut off say, since a longer limit helps
/// against those only. A list that cannot be read is an error: a finding is
/// never dropped in silence.
pub fn known(ledger: &Ledger, unit: &str, of: Of<'_>) -> Result<Option<Finding>, Error> {
    let (_, found) = read(&ledger.rust_found_to_vary_path(unit))?;
    // Of equals, the first.
    Ok((found.into_iter().filter(|f| f.holds_for(of))).min_by_key(|f| !f.certain()))
}

/// What a finding says of the Rust it is of, where a run is given so long as
/// today ([`Finding::limit_secs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// It counts against it.
    Counts,
    /// Runs were only cut off, and that was seen once.
    CutOffOnce,
    /// Runs did not end in time or could not be started, no more, and a run
    /// was given less time then: with today's the same Rust may end well.
    CutOffWithLessTime {
        /// Which of the two the check quotes, where its words tell.
        how: Option<CutOff>,
        /// The seconds a run was given then.
        then: u64,
        /// Those it is given today.
        today: u64,
    },
}

/// What [`seen_of_crate`] could read, and what it could not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeenOfCrate {
    /// Each finding, and what it says of the Rust today.
    pub found: Vec<(Finding, Weight)>,
    /// The files, or the folder of the notes, that could not be read whole:
    /// there may be more in them.
    pub unreadable: Vec<PathBuf>,
}

/// All that checks saw vary of the Rust of `unit` that stands in the crate
/// `dir`, whatever it was judged with then. A check that passed since, with
/// another compiler or another linked piece, does not undo what was seen: for
/// a reader who is told of it, never for a verdict. One file, or one line of
/// the list, that cannot be read takes away nothing of what the others hold.
/// `limit_secs` is what a run is given today.
pub fn seen_of_crate(ledger: &Ledger, unit: &str, dir: &Path, limit_secs: u64) -> SeenOfCrate {
    let mut seen = SeenOfCrate::default();
    let list = ledger.rust_found_to_vary_path(unit);
    let missing = |path: &Path| {
        std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    match crate::ledger::read_regular(&list, MAX_BYTES) {
        Ok(bytes) => {
            let lines = bytes.split(|b| *b == b'\n');
            // What ends the last line is no line of its own.
            let lines = lines.filter(|line| !line.is_empty());
            let read: Vec<Option<Finding>> = lines
                .map(|line| serde_json::from_slice(line).ok())
                .collect();
            if read.iter().any(Option::is_none) {
                seen.unreadable.push(list);
            }
            for finding in read.into_iter().flatten() {
                let weight = finding.weight(limit_secs);
                seen.found.push((finding, weight));
            }
        }
        Err(_) if missing(&list) => {}
        Err(_) => seen.unreadable.push(list),
    }
    let notes = ledger.rust_not_ended_dir(unit);
    let mut paths = Vec::new();
    match std::fs::read_dir(&notes) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => paths.push(entry.path()),
                    Err(_) => {
                        seen.unreadable.push(notes);
                        break;
                    }
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => seen.unreadable.push(notes),
    }
    paths.sort();
    // The notes taken back stand in a folder beside these.
    for path in (paths.into_iter()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
        let note = crate::ledger::read_regular(&path, MAX_BYTES).ok();
        match note.and_then(|bytes| serde_json::from_slice(&bytes).ok()) {
            Some(note) => seen.found.push((note, Weight::CutOffOnce)),
            None => seen.unreadable.push(path),
        }
    }
    // A crate without the two files is never on the list.
    let files = digest_of_crate(dir).unwrap_or_default();
    seen.found.retain(|(f, _)| f.files == files);
    seen
}

/// Whether all that was ever held against the Rust `of` of `unit` is that runs
/// of it were cut off, and none of it holds any more: runs are given longer
/// now. It was never judged fairly.
pub fn lapsed(ledger: &Ledger, unit: &str, of: Of<'_>) -> Result<bool, Error> {
    let (_, found) = read(&ledger.rust_found_to_vary_path(unit))?;
    let mut of_it = found.iter().filter(|f| f.is_of(of) || f.holds_for(of));
    let any = of_it.clone().next().is_some();
    Ok(any && of_it.all(|f| !f.holds(of.limit_secs)))
}

/// [`lapsed`] of the Rust of the finished try recorded in `dir`, when its
/// verdict says that no more was wrong with it; `false` where that cannot be
/// read.
pub fn lapsed_try(ledger: &Ledger, unit: &str, dir: &Path, limit_secs: u64) -> bool {
    let candidate = dir.join("candidate");
    let of_it = || {
        let verdict = Verdict::load(&dir.join("attempt-verdict.json")).ok()?;
        let of = Of {
            files: &digest_of_crate(&candidate)?,
            inputs: &verdict.inputs.judged_by(),
            modules: &modules_digest(&candidate).ok()?,
            limit_secs,
        };
        (only_the_rust_cut_off(&verdict) && lapsed(ledger, unit, of).ok()?).then_some(())
    };
    of_it().is_some()
}

/// All that is wrong in `verdict` is that runs of the Rust were cut off. That
/// is what the judge found, not [`Verdict::only_cut_off`]: there a run of the
/// C was, and nothing was judged.
pub fn only_the_rust_cut_off(verdict: &Verdict) -> bool {
    let mut failed = (verdict.checks.iter()).filter(|c| !c.passed).peekable();
    failed.peek().is_some() && failed.all(|c| says_rust_only_cut_off(&c.detail))
}

/// Whether `verdict`, the last of the Rust of `unit` in the crate `dir`, says
/// nothing against it yet: runs of it were cut off, for the first time or
/// under a shorter limit than `limit_secs`. Checking it again is all there is
/// to do.
pub fn only_to_check_again(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    verdict: &Verdict,
    limit_secs: u64,
) -> Result<bool, Error> {
    Ok(only_the_rust_cut_off(verdict)
        && known_of_crate(ledger, unit, dir, &verdict.inputs, limit_secs)?.is_none())
}

/// [`known`] of the Rust in the crate `dir`, judged with `inputs`, its runs
/// given `limit_secs`; nothing when the crate does not hold the two files it
/// is known by.
pub fn known_of_crate(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    inputs: &VerdictInputs,
    limit_secs: u64,
) -> Result<Option<Finding>, Error> {
    let Some(files) = digest_of_crate(dir) else {
        return Ok(None);
    };
    let of = Of {
        files: &files,
        inputs: &inputs.judged_by(),
        modules: &modules_digest(dir)?,
        limit_secs,
    };
    known(ledger, unit, of)
}

/// Add that `check` (its name and its words) saw the Rust `of` of `unit`
/// vary; nothing when the list holds that against it already, for certain or
/// (of runs that were only cut off) as well as this one could. One made of runs
/// that were only cut off is a note the first time, and is added, marked
/// ([`Finding::seen_twice`]), when the note of the check before is there. The
/// answer is whether what was seen holds now. The caller holds the writer lock.
pub fn add(
    ledger: &Ledger,
    unit: &str,
    of: Of<'_>,
    (check, detail): (&str, &str),
    attempt: Option<&str>,
) -> Result<bool, Error> {
    let path = ledger.rust_found_to_vary_path(unit);
    let (mut text, found) = read(&path)?;
    let cut_off = says_only_cut_off(detail);
    // What is certain is written down beside cut-off runs that hold: they
    // hold no longer once a run is given more time.
    if (found.iter()).any(|f| f.is_of(of) && f.holds(of.limit_secs) && (cut_off || f.certain())) {
        return Ok(true);
    }
    let note = note_path(ledger, unit, of);
    let new = Finding {
        files: of.files.to_string(),
        inputs: of.inputs.to_string(),
        modules: of.modules.to_string(),
        check: check.to_string(),
        detail: detail.to_string(),
        seen_twice: cut_off && seen_before(&note, of),
        limit_secs: cut_off.then_some(of.limit_secs),
        on: crate::ledger::now_utc().chars().take(10).collect(),
        attempt: attempt.map(str::to_string),
    };
    let line = serde_json::to_string(&new)
        .map_err(|e| Error::Invariant(format!("serialize what a check saw vary: {e}")))?;
    if cut_off && !new.seen_twice {
        if let Some(dir) = note.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        crate::ledger::write_atomic(&note, format!("{line}\n").as_bytes())?;
        return Ok(false);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&line);
    text.push('\n');
    if text.len() as u64 > MAX_BYTES {
        return Err(Error::Invariant(format!(
            "{} would grow past {MAX_BYTES} bytes",
            path.display()
        )));
    }
    crate::ledger::write_atomic(&path, text.as_bytes())?;
    crate::not_judged::move_away(&note)?;
    Ok(true)
}

/// The judge passed the Rust `of` of `unit` in every check: runs of it that
/// were cut off in the check before no longer count as a first time. Their
/// note moves to the `withdrawn/` beside it. The caller holds the writer lock.
pub fn passed(ledger: &Ledger, unit: &str, of: Of<'_>) -> Result<(), Error> {
    crate::not_judged::move_away(&note_path(ledger, unit, of))
}

/// The note that runs of the Rust `of` were cut off in its last check.
fn note_path(ledger: &Ledger, unit: &str, of: Of<'_>) -> PathBuf {
    // Strings: nothing here can fail to serialize.
    let of = serde_json::to_vec(&[of.files, of.inputs, of.modules]).unwrap_or_default();
    let digest = crate::hash::bytes_hash(&of);
    let key: String = (digest.chars().skip_while(|c| *c != ':').skip(1))
        .take(16)
        .collect();
    (ledger.rust_not_ended_dir(unit)).join(format!("{key}.json"))
}

/// Whether the note at `path` says it of `of`, under no shorter a limit. One
/// that cannot be read is none.
fn seen_before(path: &Path, of: Of<'_>) -> bool {
    let note = crate::ledger::read_regular(path, MAX_BYTES).ok();
    note.and_then(|bytes| serde_json::from_slice::<Finding>(&bytes).ok())
        .is_some_and(|note| note.is_of(of) && note.counts_under(of.limit_secs))
}

/// What runs of the Rust that were only cut off say, for the first time.
const CUT_OFF_ONCE: &str = "a run with this Rust did not end in time or could not be started, and \
     nothing else was wrong with it. A busy machine does that too, so it says nothing certain";
const WHEN_CALM: &str = "best when the machine has little else to do";
const IF_IT_NEEDS_LONGER: &str =
    "if it only needs longer, raise `timeout_secs` under [oracle] in harness.toml first";

/// Whether `words`, a refusal's or a note's, are those of runs of the Rust that
/// were only cut off, for the first time.
pub fn says_cut_off_once(words: &str) -> bool {
    words.contains(CUT_OFF_ONCE)
}

/// Said when an answer whose runs were only cut off this time is still asked
/// about what was wrong with it before.
pub const STILL_ASKED: &str =
    "this time runs with this Rust were only cut off, which a busy machine \
     does too. That takes back nothing: what was wrong with it before still stands, and the \
     question about that is the one that waits for an answer";

/// The refusal to judge a finished green try at the Rust of `unit` again, when
/// runs of it were only cut off this time, as `said`: nothing is said against
/// it yet, and nothing was changed.
pub fn while_judging_again(unit: &str, said: &str) -> String {
    format!(
        "the Rust of `{unit}` could not be judged again: {CUT_OFF_ONCE}, and the attempt was left \
         as it was. The same command judges it again, {WHEN_CALM}; a second time in a row, it \
         counts, so {IF_IT_NEEDS_LONGER}. The judge said: {said}"
    )
}

/// The refusal to go on with a new answer, the Rust of `unit`, when runs of it
/// were only cut off, as `said`: the answer is kept, and no repair is asked
/// for.
pub fn while_judging(unit: &str, said: &str) -> String {
    format!(
        "the Rust of `{unit}` could not be judged yet: {CUT_OFF_ONCE}. The answer is kept, and no \
         repair is asked for: the same command judges it again, {WHEN_CALM}. A second time in a \
         row it counts, and a repair is asked for: {IF_IT_NEEDS_LONGER}. The judge said: {said}"
    )
}

/// The refusal to record a hand edit of the Rust of `unit` when runs of it were
/// only cut off, as `said`.
pub fn while_judging_an_edit(unit: &str, said: &str) -> String {
    format!(
        "the edit of `{unit}` could not be judged yet: {CUT_OFF_ONCE}, and nothing was recorded. \
         The same command judges it again, {WHEN_CALM}. A second time in a row, it counts: \
         {IF_IT_NEEDS_LONGER}. The judge said: {said}"
    )
}

/// What to do about a try at the Rust of a piece that was put in its place and
/// back again because runs of it were only cut off: `again` does it once more.
pub fn while_putting_in_place(again: &str) -> String {
    format!(
        "{CUT_OFF_ONCE}: `{again}` puts it in place and checks it again, {WHEN_CALM}. A second \
         time in a row, it counts: {IF_IT_NEEDS_LONGER}"
    )
}

/// A verdict as [`held_to_what_varied`] takes it.
#[derive(Debug)]
#[must_use]
pub struct Held {
    /// The verdict to store and to go by.
    pub verdict: Verdict,
    /// Said when the list was not asked, for the crate does not hold the two
    /// files it is known by there: the verdict is then no proof that nothing
    /// was seen to vary.
    pub not_asked: Option<String>,
    /// All that is wrong with it is that runs of the Rust were cut off, for
    /// the first time.
    pub cut_off_once: bool,
}

/// `verdict`, a check of the crate in `dir` as the Rust of `unit`, as it is
/// to be taken: what it saw vary is added to the list, and one that passes is
/// red when the list knows better. `attempt` is the try the crate came from,
/// `limit_secs` what a run was given ([`Of::limit_secs`]). The caller says
/// [`Held::not_asked`].
pub fn held_to_what_varied(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    attempt: Option<&str>,
    limit_secs: u64,
    verdict: Verdict,
) -> Result<Held, Error> {
    let Some(files) = digest_of_crate(dir) else {
        let not_asked = Some(format!(
            "{unit}'s Rust is not in the two files the harness writes, so nobody looked whether \
             an earlier check saw it change from run to run"
        ));
        return Ok(Held {
            verdict,
            not_asked,
            cut_off_once: false,
        });
    };
    let modules = modules_digest(dir)?;
    let inputs = verdict.inputs.judged_by();
    let of = Of {
        files: &files,
        inputs: &inputs,
        modules: &modules,
        limit_secs,
    };
    let failed = |says: fn(&str) -> bool| {
        (verdict.checks.iter()).find(move |c| !c.passed && says(&c.detail))
    };
    let saw = failed(says_rust_varies_for_certain).or_else(|| failed(says_rust_varies));
    let holds = match saw {
        Some(saw) => add(ledger, unit, of, (&saw.name, &saw.detail), attempt)?,
        None => true,
    };
    if verdict.green {
        passed(ledger, unit, of)?;
    }
    let cut_off_once = !holds && only_the_rust_cut_off(&verdict);
    let found = match verdict.green {
        true => known(ledger, unit, of)?,
        false => None,
    };
    Ok(Held {
        verdict: match found {
            Some(found) => found.stands_against(verdict),
            None => verdict,
        },
        not_asked: None,
        cut_off_once,
    })
}

/// The file's text and its lines; no file is none. An error says the way
/// out: without the file every finding in it is gone.
fn read(path: &Path) -> Result<(String, Vec<Finding>), Error> {
    read_lines(path).map_err(|e| {
        let said = match e {
            Error::Parse { message, .. } => message,
            Error::Io { source, .. } => source.to_string(),
            other => other.to_string(),
        };
        Error::parse(
            path,
            format!(
                "{said}. This is the list of what a check saw change from run to run, and the \
                 piece's Rust is not accepted without asking it. Put that file back as it was (git)"
            ),
        )
    })
}

fn read_lines(path: &Path) -> Result<(String, Vec<Finding>), Error> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(Error::io(path, e)),
        Ok(_) => {}
    }
    let bytes = crate::ledger::read_regular(path, MAX_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| Error::parse(path, "not UTF-8 text"))?;
    let found = (text.lines().enumerate())
        .map(|(n, line)| {
            serde_json::from_str(line)
                .map_err(|e| Error::parse(path, format!("line {}: {e}", n + 1)))
        })
        .collect::<Result<_, _>>()?;
    Ok((text, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{ONE_RUN_THAT_DID_NOT_MATCH, RUST_VARIES_LEAD_IN};

    /// What was seen of the Rust that stands there is found again whatever it
    /// was judged with; of other Rust, nothing; and a file that cannot be read
    /// is named, and takes away nothing of what the others hold.
    #[test]
    fn what_was_seen_of_the_rust_in_use_is_found_whatever_it_was_judged_with() {
        let root = std::env::temp_dir().join(format!("rust-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ledger = Ledger::new(root.clone());
        let dir = ledger.unit_dir("u").join("u_rs");
        std::fs::create_dir_all(dir.join("src")).expect("dir");
        let write = |logic: &str| {
            std::fs::write(dir.join("src/logic.rs"), logic).expect("logic");
            std::fs::write(dir.join("src/ffi.rs"), "// ffi\n").expect("ffi");
        };
        let saw = |inputs: &str, detail: &str| {
            let files = digest_of_crate(&dir).expect("the two files");
            let of = Of {
                files: &files,
                inputs,
                modules: "",
                limit_secs: 5,
            };
            add(&ledger, "u", of, ("differential-driver", detail), None).expect("added");
        };
        let seen = || -> Vec<(String, Weight)> {
            let seen = seen_of_crate(&ledger, "u", &dir, 5);
            assert_eq!(seen.unreadable, [] as [PathBuf; 0]);
            seen.found.into_iter().map(|(f, c)| (f.inputs, c)).collect()
        };
        write("// one\n");
        assert_eq!(seen(), []);
        saw(
            "old c",
            &format!("{RUST_VARIES_LEAD_IN}1 of 20 runs did not match the C"),
        );
        let cut = format!(
            "{RUST_VARIES_LEAD_IN}1 of 2 runs did not match the C.{ONE_RUN_THAT_DID_NOT_MATCH}\
             candidate run failed: timed out after 5s; none of its output had arrived by then"
        );
        saw("new c", &cut);
        assert_eq!(
            seen(),
            [
                ("old c".to_string(), Weight::Counts),
                ("new c".to_string(), Weight::CutOffOnce)
            ]
        );
        write("// two\n");
        assert_eq!(seen(), []);
        // Passed since: the note is taken back.
        write("// one\n");
        let files = digest_of_crate(&dir).expect("the two files");
        let of = Of {
            files: &files,
            inputs: "new c",
            modules: "",
            limit_secs: 5,
        };
        passed(&ledger, "u", of).expect("passed");
        assert_eq!(seen(), [("old c".to_string(), Weight::Counts)]);
        // Whatever cannot be read, what can is told, and the path is named.
        let in_part = || -> (Vec<(String, Weight)>, Vec<PathBuf>) {
            let seen = seen_of_crate(&ledger, "u", &dir, 5);
            let found = seen.found.into_iter().map(|(f, c)| (f.inputs, c));
            (found.collect(), seen.unreadable)
        };
        let old = ("old c".to_string(), Weight::Counts);
        let cut_off = ("new c".to_string(), Weight::CutOffOnce);
        let notes = ledger.rust_not_ended_dir("u");
        let damaged = notes.join("0000.json");
        std::fs::write(&damaged, "{").expect("written");
        assert_eq!(in_part(), (vec![old.clone()], vec![damaged.clone()]));
        // A note that can be read, after the damaged one.
        saw("new c", &cut);
        assert_eq!(
            in_part(),
            (vec![old.clone(), cut_off.clone()], vec![damaged.clone()])
        );
        // A line of the list, between two that can be read, and all of it.
        let list = ledger.rust_found_to_vary_path("u");
        let line = std::fs::read_to_string(&list).expect("the list");
        std::fs::write(&list, format!("{line}{{\"newer\": 1}}\n{line}")).expect("written");
        assert_eq!(
            in_part(),
            (
                vec![old.clone(), old, cut_off.clone()],
                vec![list.clone(), damaged.clone()]
            )
        );
        std::fs::remove_file(&list).expect("the test's own file");
        std::fs::create_dir(&list).expect("a folder in its place");
        assert_eq!(in_part(), (vec![cut_off], vec![list, damaged]));
        std::fs::remove_dir_all(&root).expect("the test's own folder");
    }

    /// Runs that were cut off twice in a row count while a run is given no more
    /// time than then: the record holds how long that was. One that ended and
    /// was wrong counts whatever the limit, and so does one that does not say.
    #[test]
    fn runs_cut_off_under_a_shorter_limit_than_todays_count_no_longer() {
        let finding = |detail: &str, seen_twice, limit_secs| Finding {
            files: "f".into(),
            inputs: "i".into(),
            modules: String::new(),
            check: "differential-driver".into(),
            detail: detail.into(),
            seen_twice,
            limit_secs,
            on: "2026-12-20".into(),
            attempt: None,
        };
        let cut = format!(
            "{RUST_VARIES_LEAD_IN}1 of 2 runs did not match the C.{ONE_RUN_THAT_DID_NOT_MATCH}\
             candidate run failed: timed out after 5s; none of its output had arrived by then"
        );
        let wrong = format!("{RUST_VARIES_LEAD_IN}1 of 20 runs did not match the C");
        // One that could not be started is on the list by the same rule, and
        // is let go by it too: what it was is told apart.
        let busy = |end: &str| {
            format!(
                "{RUST_VARIES_LEAD_IN}1 of 2 runs did not match the C.{ONE_RUN_THAT_DID_NOT_MATCH}\
                 candidate run failed: {end}"
            )
        };
        let not_started = busy("spawning `drv`: Resource temporarily unavailable");
        let not_waited_for = busy("waiting for `drv`: no child");
        let both = |seen: &str| format!("{}{seen}", crate::verdict::RUST_CUT_OFF_LEAD_IN);
        let less = |how| Weight::CutOffWithLessTime {
            how: Some(how),
            then: 5,
            today: 6,
        };
        let less_time = less(CutOff::ByTheClock);
        for (finding, today, weight) in [
            (finding(&cut, true, Some(5)), 5, Weight::Counts),
            (finding(&cut, true, Some(5)), 4, Weight::Counts),
            (finding(&cut, true, Some(5)), 6, less_time),
            (
                finding(&both("timed out after 5s"), true, Some(5)),
                6,
                less_time,
            ),
            (
                finding(&not_started, true, Some(5)),
                6,
                less(CutOff::NotStarted),
            ),
            (
                finding(&both("spawning `two`: busy"), true, Some(5)),
                6,
                less(CutOff::NotStarted),
            ),
            (
                finding(&not_waited_for, true, Some(5)),
                6,
                less(CutOff::NotWaitedFor),
            ),
            (finding(&not_started, true, Some(5)), 5, Weight::Counts),
            (finding(&cut, true, None), 6, Weight::Counts),
            (finding(&cut, false, Some(5)), 6, Weight::CutOffOnce),
            (finding(&wrong, false, None), 600, Weight::Counts),
        ] {
            assert_eq!(finding.weight(today), weight, "{finding:?} {today}");
        }
    }

    /// Seen once, it stands for those files on those inputs, and for no
    /// others; the list is only ever added to.
    #[test]
    fn what_was_seen_once_stands_for_those_files_on_those_inputs() {
        let root = std::env::temp_dir().join(format!("rust-varied-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ledger = Ledger::new(root.clone());
        let dir = ledger.unit_dir("u").join("u_rs");
        std::fs::create_dir_all(dir.join("src")).expect("dir");
        let write = |logic: &str| {
            std::fs::write(dir.join("src/logic.rs"), logic).expect("logic");
            std::fs::write(dir.join("src/ffi.rs"), "// ffi\n").expect("ffi");
        };
        let verdict = |detail: &str, passed: bool, c: &str| {
            let check = |name: &str, passed, detail: &str| Check {
                name: name.into(),
                passed,
                detail: detail.into(),
            };
            Verdict::new(
                "u",
                VerdictInputs {
                    unit_source: c.into(),
                    ..Default::default()
                },
                vec![
                    check("whole-program", passed, "timed out after 5s"),
                    check("differential-driver", passed, detail),
                ],
            )
        };
        let limit = std::cell::Cell::new(5);
        let held = |v: Verdict| {
            let limit = limit.get();
            let held = held_to_what_varied(&ledger, "u", &dir, Some("a-1"), limit, v).expect("v");
            assert_eq!(held.not_asked, None);
            held.verdict
        };
        write("// one\n");
        assert!(held(verdict("same", true, "c")).green);
        assert!(!ledger.rust_found_to_vary_path("u").exists());
        let words = format!("{RUST_VARIES_LEAD_IN}1 of 20 runs did not match the C");
        held(verdict(&words, false, "c"));
        held(verdict(&words, false, "c"));
        let list = std::fs::read_to_string(ledger.rust_found_to_vary_path("u")).expect("list");
        assert_eq!(list.lines().count(), 1, "{list}");
        assert!(list.contains("\"attempt\":\"a-1\""), "{list}");
        // The check that varied is the one named, not the first that failed.
        let lucky = held(verdict("same", true, "c"));
        let said = lucky.what_varies().expect("said").detail.clone();
        assert!(!lucky.green && said.starts_with(&words), "{said}");
        // On other inputs, or with other files, it is judged.
        assert!(held(verdict("same", true, "other c")).green);
        write("// two\n");
        assert!(held(verdict("same", true, "c")).green);
        write("// one\n");
        assert!(!held(verdict("same", true, "c")).green);
        // Runs only cut off: noted and red that time, and no more, until they
        // are seen again on the same inputs with no pass in between.
        let lines = || -> (usize, usize) {
            let list = std::fs::read_to_string(ledger.rust_found_to_vary_path("u")).expect("list");
            let marked = list.lines().filter(|l| l.contains("\"seen_twice\":true"));
            (list.lines().count(), marked.count())
        };
        let notes = || -> usize {
            let all = std::fs::read_dir(ledger.rust_not_ended_dir("u")).expect("notes");
            all.filter(|e| e.as_ref().expect("note").path().is_file())
                .count()
        };
        let cut = format!(
            "{RUST_VARIES_LEAD_IN}1 of 2 runs did not match the C.{ONE_RUN_THAT_DID_NOT_MATCH}\
             candidate run failed: timed out after 5s; none of its output had arrived by then"
        );
        write("// slow\n");
        assert!(!held(verdict(&cut, false, "c")).green);
        assert_eq!((lines(), notes()), ((1, 0), 1));
        held(verdict(&cut, false, "other c"));
        assert_eq!((lines(), notes()), ((1, 0), 2), "each its own");
        assert!(held(verdict("same", true, "c")).green);
        assert_eq!((lines(), notes()), ((1, 0), 1), "a pass takes it away");
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((1, 0), 2), "a first time again");
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((2, 1), 1), "twice in a row");
        assert!(!held(verdict("same", true, "c")).green);
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((2, 1), 1));
        // It holds for runs given as long, or shorter; with more time it is a
        // first time again.
        limit.set(4);
        assert!(!held(verdict("same", true, "c")).green);
        limit.set(6);
        assert!(held(verdict("same", true, "c")).green);
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((2, 1), 2));
        limit.set(7);
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((2, 1), 2), "that was with less time");
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((3, 2), 1));
        assert!(!held(verdict("same", true, "c")).green);
        // A run that ended and differs needs no second time, and lapses under
        // no limit.
        write("// slow, and wrong\n");
        held(verdict(&cut, false, "c"));
        held(verdict(&words, false, "c"));
        assert_eq!((lines(), notes()), ((4, 2), 1));
        limit.set(700);
        assert!(!held(verdict("same", true, "c")).green);
        // So it is where a finding of cut-off runs holds already: it is listed
        // beside that one, and is the one that is said from then on.
        limit.set(5);
        write("// hangs, then wrong\n");
        held(verdict(&cut, false, "c"));
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((5, 3), 1));
        held(verdict(&words, false, "c"));
        held(verdict(&words, false, "c"));
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((6, 3), 1), "once more, and once");
        for secs in [5, 700] {
            limit.set(secs);
            let now = held(verdict("same", true, "c"));
            let said = &now.what_varies().expect("said").detail;
            assert!(
                said.starts_with(&words) && !said.contains("timed out"),
                "{said}"
            );
        }
        // The second time under a shorter limit than the first counts, and
        // holds under that one: with the time of the first it is judged anew.
        write("// less time\n");
        limit.set(9);
        held(verdict(&cut, false, "c"));
        limit.set(8);
        held(verdict(&cut, false, "c"));
        assert_eq!((lines(), notes()), ((7, 4), 1));
        assert!(!held(verdict("same", true, "c")).green);
        limit.set(9);
        assert!(held(verdict("same", true, "c")).green);
        limit.set(5);
        write("// one\n");
        // With a module of the harness's beside them it is another program,
        // and once that module is mended another one again.
        let cmem = dir.join("src/cmem.rs");
        std::fs::write(&cmem, "// first\n").expect("cmem");
        assert!(!held(verdict("same", true, "c")).green, "seen without any");
        write("// three\n");
        assert!(held(verdict("same", true, "c")).green);
        held(verdict(&words, false, "c"));
        assert!(!held(verdict("same", true, "c")).green);
        std::fs::write(&cmem, "// mended\n").expect("cmem");
        assert!(held(verdict("same", true, "c")).green);
        std::fs::remove_file(&cmem).expect("cmem");
        // A crate written by hand another way is not known by the list, and
        // that is said.
        std::fs::rename(dir.join("src/ffi.rs"), dir.join("src/lib.rs")).expect("rename");
        let v = verdict("same", true, "c");
        let other = held_to_what_varied(&ledger, "u", &dir, None, 5, v).expect("v");
        let said = other.not_asked.expect("said");
        assert!(other.verdict.green && said.contains("nobody looked"));
        std::fs::rename(dir.join("src/lib.rs"), dir.join("src/ffi.rs")).expect("rename");
        // A list that cannot be read stops the command, and says the way out.
        std::fs::write(ledger.rust_found_to_vary_path("u"), "{}\n").expect("write");
        let v = verdict("same", true, "c");
        let err = held_to_what_varied(&ledger, "u", &dir, None, 5, v).expect_err("unreadable");
        let err = err.to_string();
        assert!(err.contains("line 1: "), "{err}");
        assert!(err.ends_with("Put that file back as it was (git)"), "{err}");
        let _ = std::fs::remove_dir_all(root);
    }
}
