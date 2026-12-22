//! The planted bugs a person ruled out (docs/SCHEMAS.md "ruled-out.jsonl"):
//! a bug planted in a piece's C can change the code and nothing any test
//! could observe (a fill nothing reads, the exit code of a failed
//! `fclose`). The tool cannot tell such a bug from one its test program
//! really misses, and must not guess; the person can look, decide and say
//! why. What they decided is kept here, one line per decision, and the
//! measure of a test program does not count a bug ruled out and missed
//! ([`crate::driver::MutantOutcome::RuledOut`]).
//!
//! `units/<piece>/ruled-out.jsonl` is only ever added to. For one planted
//! bug the last line wins, and a line made for other C counts for nothing:
//! a bug's key is built on a byte offset, which means nothing on other text.
//!
//! A record of a test program made while bugs were ruled out rests on those
//! decisions: it counts only while each of them stands ([`leaning`]). The
//! same question finds a record that rests on the tool's own mistake: one
//! that says its C has no place for a bug where it has.

use crate::attempts::{note_problem, MAX_HUMAN_NOTE_BYTES};
use crate::driver::{DriverValidation, Survivor};
use crate::error::Error;
use crate::ledger::Ledger;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The largest rulings file read or written.
pub const MAX_RULED_OUT_BYTES: u64 = 1024 * 1024;
/// How many characters a key has: a blake3 digest as lowercase hex
/// ([`crate::driver::Mutant::order_key`]).
pub const KEY_CHARS: usize = 64;

/// What one line decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// The bug changes nothing a test can see: not counted while missed.
    RuleOut,
    /// The person changed their mind: counted again.
    TakeBack,
}

/// One line of the file. Every key is required but `reason`, which only a
/// `take-back` may leave out; an unknown key is refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ruling {
    /// The planted bug's key ([`crate::driver::Mutant::order_key`]).
    pub key: String,
    /// Its file, repo-relative.
    pub file: String,
    /// Its 1-based line.
    pub line: u32,
    /// Its function (`""` at file scope).
    pub function: String,
    /// Its kind of change ([`crate::driver::Mutant::operator`]).
    pub operator: String,
    /// What the C said there ([`crate::driver::Survivor::was`]).
    pub was: String,
    /// What the bug made of it.
    pub replacement: String,
    /// The hash of the piece's C the decision was made on
    /// ([`crate::driver::DriverValidationInputs::unit_source`]).
    pub source: String,
    /// What was decided.
    pub action: Action,
    /// Why, in the person's words (1 to [`MAX_HUMAN_NOTE_BYTES`] bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The day, `YYYY-MM-DD` (UTC).
    pub on: String,
}

impl Ruling {
    /// The bug it is about, as a measure stores a missed one.
    pub fn bug(&self) -> crate::driver::Survivor {
        crate::driver::Survivor {
            file: self.file.clone(),
            line: self.line,
            function: self.function.clone(),
            operator: self.operator.clone(),
            key: self.key.clone(),
            start: None,
            was: self.was.clone(),
            replacement: self.replacement.clone(),
        }
    }

    /// Why this line may not stand in the file, or `None`.
    fn problem(&self) -> Option<String> {
        if self.key.len() != KEY_CHARS || !self.key.bytes().all(is_lower_hex) {
            return Some(format!(
                "`key` must be {KEY_CHARS} lowercase hexadecimal characters"
            ));
        }
        if !self
            .source
            .strip_prefix(crate::hash::HASH_PREFIX)
            .is_some_and(|hex| hex.len() == KEY_CHARS && hex.bytes().all(is_lower_hex))
        {
            return Some(format!(
                "`source` must be the digest of the piece's C ({} and {KEY_CHARS} hexadecimal \
                 characters)",
                crate::hash::HASH_PREFIX
            ));
        }
        if self.file.is_empty() || self.operator.is_empty() {
            return Some("`file` and `operator` may not be empty".into());
        }
        let on = self.on.as_bytes();
        let dated = on.len() == 10
            && on.iter().enumerate().all(|(i, c)| match i {
                4 | 7 => *c == b'-',
                _ => c.is_ascii_digit(),
            });
        if !dated {
            return Some("`on` must be a date, YYYY-MM-DD".into());
        }
        match (&self.reason, self.action) {
            (None, Action::RuleOut) => Some("a `rule-out` needs a `reason`".into()),
            (None, Action::TakeBack) => None,
            (Some(reason), _) => reason_problem(reason).map(|why| format!("`reason` {why}")),
        }
    }
}

fn is_lower_hex(b: u8) -> bool {
    matches!(b, b'0'..=b'9' | b'a'..=b'f')
}

/// Why a reason cannot be kept (`is empty`, `is longer than 400 bytes`, …),
/// or `None`: the rule of every note a person writes.
pub fn reason_problem(reason: &str) -> Option<String> {
    note_problem(reason, MAX_HUMAN_NOTE_BYTES, false)
}

/// The decisions that stand on one state of a piece's C: the planted bugs
/// ruled out and not taken back, by key.
pub type Standing = BTreeMap<String, Ruling>;

/// The last line of each planted bug in `units/<unit>/ruled-out.jsonl`, in
/// the order those lines stand; no file is no decision. A link, a file over
/// [`MAX_RULED_OUT_BYTES`], or a line that breaks a rule (an unknown key,
/// a blank line, no reason) is an error that names the file and the line:
/// a decision is never dropped in silence.
pub fn load(ledger: &Ledger, unit: &str) -> Result<Vec<Ruling>, Error> {
    let path = ledger.ruled_out_path(unit);
    Ok(read(&path)?.map(|(_, r)| r).unwrap_or_default())
}

/// The file's text and its decisions; `None` when there is no file.
fn read(path: &Path) -> Result<Option<(String, Vec<Ruling>)>, Error> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(path, e)),
        Ok(_) => {}
    }
    let bytes = crate::ledger::read_regular(path, MAX_RULED_OUT_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| Error::parse(path, "not UTF-8 text"))?;
    let mut out: Vec<Ruling> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let bad = |why: String| Error::parse(path, format!("line {}: {why}", n + 1));
        let ruling: Ruling = serde_json::from_str(line).map_err(|e| bad(e.to_string()))?;
        if let Some(why) = ruling.problem() {
            return Err(bad(why));
        }
        out.retain(|r| r.key != ruling.key);
        out.push(ruling);
    }
    Ok(Some((text, out)))
}

/// The decisions of `rulings` ([`load`]) that stand on `unit_source`, the
/// hash of the piece's C as it is now.
pub fn standing(rulings: &[Ruling], unit_source: &str) -> Standing {
    rulings
        .iter()
        .filter(|r| r.action == Action::RuleOut && r.source == unit_source)
        .map(|r| (r.key.clone(), r.clone()))
        .collect()
}

/// The bugs ruled out on other C than `unit_source` and never taken back:
/// they count for nothing now, and are shown as lapsed.
pub fn lapsed<'r>(rulings: &'r [Ruling], unit_source: &str) -> Vec<&'r Ruling> {
    rulings
        .iter()
        .filter(|r| r.action == Action::RuleOut && r.source != unit_source)
        .collect()
}

/// Add `ruling` as the file's last line, every earlier line kept as it is.
/// A file whose lines cannot be read is refused, never added to; so is a
/// ruling the reader would refuse.
pub fn append(ledger: &Ledger, unit: &str, ruling: &Ruling) -> Result<(), Error> {
    let path = ledger.ruled_out_path(unit);
    if let Some(why) = ruling.problem() {
        return Err(Error::Invariant(format!(
            "this decision cannot be kept: {why}"
        )));
    }
    let mut text = read(&path)?.map(|(text, _)| text).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let line = serde_json::to_string(ruling)
        .map_err(|e| Error::Invariant(format!("serialize a decision on a planted bug: {e}")))?;
    text.push_str(&line);
    text.push('\n');
    if text.len() as u64 > MAX_RULED_OUT_BYTES {
        return Err(Error::Invariant(format!(
            "{} would grow past {MAX_RULED_OUT_BYTES} bytes",
            path.display()
        )));
    }
    crate::ledger::write_atomic(&path, text.as_bytes())
}

/// Why the recorded check of a test program does not count
/// ([`crate::test_program::check`]): it is of other inputs than today's, or
/// it rests on something that no longer stands, as a planted bug it left out
/// of the count that is no longer ruled out ([`leaning`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leaning {
    /// `its measure rests on a planted bug you ruled out and then took back
    /// (line 243 in f: the number 21 made 22)`.
    pub why: String,
    /// What to do about it, with the commands.
    pub way_out: String,
    /// The test program was measured again since (`driver-measure.json` is
    /// of the same C, test program and callees) and did not pass: only a
    /// stronger test program, or the decision made again, helps.
    pub not_passed_since: bool,
    /// The record is not of the piece as it is (its C, its test program, the
    /// pieces it is linked with, today's rule for streams), did not pass, or
    /// is gone: a piece still C goes on to a new test program by itself,
    /// unless [`Leaning::way_out`] names a measure, which is made first.
    #[serde(skip)]
    pub of_other_inputs: bool,
}

impl Leaning {
    /// Why and what to do, in one sentence.
    pub fn words(&self) -> String {
        format!("{}; {}", self.why, self.way_out)
    }

    /// Measuring the test program again is what to do ([`Leaning::way_out`]
    /// names no other way): no model is asked, so the cockpit offers it.
    pub fn measuring_clears(&self) -> bool {
        self.way_out.contains("--measure-again")
    }

    /// What comes first for a piece whose test program does not count, in
    /// Rust or still C: the one answer of `run` and the cockpit, and the one
    /// the words name ([`Leaning::way_out`]). A measure asks no model, so it
    /// is tried before a new test program; once it was made and did not pass,
    /// the words name it no more.
    pub fn comes_first(&self, in_rust: bool) -> First {
        if self.measuring_clears() {
            First::Measure
        } else if !in_rust && (self.not_passed_since || self.of_other_inputs) {
            First::NewTestProgram
        } else {
            First::Person
        }
    }
}

/// What comes first for a piece whose test program does not count today
/// ([`Leaning::comes_first`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum First {
    /// A new test program, which a model writes: only for a piece still C.
    NewTestProgram,
    /// The one in place measured again; no model is asked.
    Measure,
    /// Something only the person does, which the words say
    /// ([`Leaning::way_out`]).
    Person,
}

/// Whether the test program was measured since on what it is today
/// (`of_today`, [`crate::test_program::Now::describes`]), and did not pass.
pub(crate) fn not_passed_since(
    ledger: &Ledger,
    unit: &str,
    of_today: &dyn Fn(&DriverValidation) -> bool,
) -> bool {
    DriverValidation::load(&ledger.driver_measure_path(unit))
        .is_ok_and(|newest| !newest.green && of_today(&newest))
}

/// The way out of a record that no longer counts: another measure, or a
/// stronger test program once that was tried ([`Leaning::not_passed_since`]).
pub(crate) fn way_out(cmd: &dyn Fn(&str) -> String, not_passed_since: bool) -> String {
    if not_passed_since {
        format!(
            "measured again since, it did not pass: {}",
            a_stronger_one(cmd)
        )
    } else {
        format!("measure it again: `{}`", cmd("--measure-again"))
    }
}

/// What to do about a test program whose newest measure did not pass.
pub(crate) fn a_stronger_one(cmd: &dyn Fn(&str) -> String) -> String {
    format!(
        "`{}` shows what it misses, and `{}` asks for a stronger test program",
        cmd("--missed"),
        cmd("--promote")
    )
}

/// The first of `unit`'s C files that has code a bug can be planted in,
/// though `record` says there was no place for one: a harness before
/// 2026-12-21 found none in a file its parser gave up on, and passed the
/// test program as "not measured". `None` for a record that planted one,
/// for one made since (it asked this itself,
/// [`crate::driver::MutationStats::nothing_to_plant`], or says why it could
/// not, [`crate::driver::MutationStats::could_not_be_measured`]), and for C
/// that truly has none. A file that cannot be read says nothing here: the piece is out
/// of date first.
fn never_measured<'a>(
    ledger: &Ledger,
    unit: &'a crate::Unit,
    record: &DriverValidation,
) -> Option<&'a str> {
    let stats = record.mutation.as_ref()?;
    if stats.sites > 0 || stats.nothing_to_plant || stats.could_not_be_measured.is_some() {
        return None;
    }
    unit.files
        .iter()
        .filter(|f| f.ends_with(".c"))
        .find(|f| {
            let path = ledger.root().join(f);
            crate::ledger::read_regular(&path, crate::sources::MAX_SOURCE_BYTES)
                .is_ok_and(|c| !crate::c_code::plantable_lines(&c).is_empty())
        })
        .map(String::as_str)
}

/// The first header holding a function of the unit's (`in_headers`,
/// [`crate::Facts::written_in_headers`]) that a bug can be planted in,
/// though `record` says there was no place for one: a harness before
/// 2026-12-21 looked in `.c` files only. `None` for a record that planted
/// one, for one whose measure looked in headers too
/// ([`crate::driver::MutationStats::headers_read`]), and for functions that
/// truly hold no place.
fn never_looked_in<'a>(
    ledger: &Ledger,
    in_headers: &'a [(String, (u32, u32))],
    record: &DriverValidation,
) -> Option<&'a str> {
    let stats = record.mutation.as_ref()?;
    if stats.sites > 0 || stats.headers_read {
        return None;
    }
    let mut read: Option<(&str, std::collections::BTreeSet<u32>)> = None;
    in_headers
        .iter()
        .find(|(file, (first, last))| {
            if read.as_ref().is_none_or(|(f, _)| f != file) {
                let path = ledger.root().join(file);
                let lines = crate::ledger::read_regular(&path, crate::sources::MAX_SOURCE_BYTES)
                    .map(|text| crate::c_code::plantable_lines(&text))
                    .unwrap_or_default();
                read = Some((file, lines));
            }
            (read.iter()).any(|(_, l)| l.range(*first..=(*last).max(*first)).next().is_some())
        })
        .map(|(file, _)| file.as_str())
}

/// Whether `record`, a check of `unit`'s test program, rests on something
/// that no longer stands: that the C has no place for a bug, when it has
/// ([`never_measured`], [`never_looked_in`]), or a decision of the person's.
/// `in_headers` are the unit's functions a header holds.
///
/// `None` while every bug it left out of the count
/// (ruled out and missed, [`crate::driver::MutationStats::all_ruled_out`])
/// is still ruled out, by the last line for its key and on the C the record
/// was made on. One it caught mattered to nothing, so it is not asked
/// about. A record that left none out is never asked, and no file is read
/// for it. A bug ruled out again, for whatever reason, makes the record
/// count again: the same bugs of the same C are left out, so a new measure
/// would find what this one did.
///
/// Decisions that cannot be read do not stand: the words say so.
pub fn leaning(
    ledger: &Ledger,
    unit: &crate::Unit,
    in_headers: &[(String, (u32, u32))],
    record: &DriverValidation,
    of_today: &dyn Fn(&DriverValidation) -> bool,
    tool: Option<&str>,
) -> Option<Leaning> {
    let id = unit.id.as_str();
    let cmd =
        |flag: &str| crate::runtime_view::command_line(&format!("gen-driver {id} {flag}"), tool);
    let unread = |file: &str| {
        format!(
            "its strength was never measured: an earlier harness could not read {} and planted \
             no bug in it",
            crate::text::safe_line(file)
        )
    };
    let elsewhere = |file: &str| {
        format!(
            "its strength was never measured: its code is in {}, and an earlier harness planted \
             bugs in .c files only",
            crate::text::safe_line(file)
        )
    };
    if let Some(why) = never_measured(ledger, unit, record)
        .map(unread)
        .or_else(|| never_looked_in(ledger, in_headers, record).map(elsewhere))
    {
        let not_passed_since = not_passed_since(ledger, id, of_today);
        return Some(Leaning {
            why,
            way_out: way_out(&cmd, not_passed_since),
            not_passed_since,
            of_other_inputs: false,
        });
    }
    let left_out = record.mutation.as_ref()?.all_ruled_out();
    if left_out.is_empty() {
        return None;
    }
    let rulings = match load(ledger, id) {
        Ok(rulings) => rulings,
        Err(e) => {
            return Some(Leaning {
                why: format!(
                    "its measure rests on planted bugs you ruled out, and those decisions cannot \
                     be read: {}",
                    crate::text::safe_line(&e.to_string())
                ),
                way_out: format!("mend that file, then `{}`", cmd("--missed")),
                not_passed_since: false,
                of_other_inputs: false,
            })
        }
    };
    let stand = standing(&rulings, &record.inputs.unit_source);
    let mut gone: Vec<&Survivor> = left_out
        .iter()
        .map(|r| &r.bug)
        .filter(|bug| !stand.contains_key(&bug.key))
        .collect();
    gone.dedup_by(|a, b| a.key == b.key);
    let first = *gone.first()?;
    let taken_back = gone.iter().all(|bug| {
        rulings
            .iter()
            .any(|r| r.key == bug.key && r.action == Action::TakeBack)
    });
    let what = match (gone.len(), taken_back) {
        (1, true) => "a planted bug you ruled out and then took back".to_string(),
        (1, false) => "a planted bug that is no longer ruled out".to_string(),
        (n, true) => format!("{n} planted bugs you ruled out and then took back"),
        (n, false) => format!("{n} planted bugs that are no longer ruled out"),
    };
    let place = format!("{}: {}", first.place_words(false), first.change_words());
    let more = match gone.len() - 1 {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    let not_passed_since = not_passed_since(ledger, id, of_today);
    Some(Leaning {
        why: format!("its measure rests on {what} ({place}{more})"),
        way_out: way_out(&cmd, not_passed_since),
        not_passed_since,
        of_other_inputs: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const C_NOW: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const C_OLD: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";

    fn ruling(key: char, source: &str, action: Action, reason: Option<&str>) -> Ruling {
        Ruling {
            key: key.to_string().repeat(KEY_CHARS),
            file: "src/a.c".into(),
            line: 241,
            function: "fill".into(),
            operator: "literal".into(),
            was: "1".into(),
            replacement: "2".into(),
            source: source.into(),
            action,
            reason: reason.map(str::to_string),
            on: "2026-12-21".into(),
        }
    }

    /// Two measures made on the same C, test program and linked pieces.
    fn same(a: &DriverValidation, b: &DriverValidation) -> bool {
        let of = |v: &DriverValidation| {
            let i = v.inputs.clone();
            (i.unit_source, i.driver, i.dependencies)
        };
        of(a) == of(b)
    }

    /// A ledger in a folder of its own, removed on drop.
    struct Tmp(std::path::PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn ledger(tag: &str) -> (Tmp, Ledger) {
        let root = std::env::temp_dir().join(format!(
            "ruharness-ruled-out-{tag}-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        std::fs::create_dir_all(ledger.unit_dir("u-a")).unwrap();
        (Tmp(root), ledger)
    }

    /// The last line of a key wins, every line stays, and a decision made on
    /// other C counts for nothing but is told apart.
    #[test]
    fn the_last_line_wins_and_a_decision_on_other_c_lapses() {
        let (_tmp, ledger) = ledger("last");
        assert!(load(&ledger, "u-a").unwrap().is_empty(), "no file: none");
        let a = ruling('a', C_NOW, Action::RuleOut, Some("nothing reads it"));
        let b = ruling('b', C_OLD, Action::RuleOut, Some("a filler"));
        append(&ledger, "u-a", &a).unwrap();
        append(&ledger, "u-a", &b).unwrap();
        let all = load(&ledger, "u-a").unwrap();
        assert_eq!(all, [a.clone(), b.clone()]);
        let now = standing(&all, C_NOW);
        assert_eq!(now.values().collect::<Vec<_>>(), [&a]);
        assert_eq!(lapsed(&all, C_NOW), [&b]);

        append(&ledger, "u-a", &ruling('a', C_NOW, Action::TakeBack, None)).unwrap();
        let all = load(&ledger, "u-a").unwrap();
        assert_eq!(all.len(), 2, "one line per key");
        assert!(standing(&all, C_NOW).is_empty());
        assert_eq!(lapsed(&all, C_NOW), [&b], "a taken back one is not lapsed");

        let again = ruling('a', C_NOW, Action::RuleOut, Some("I looked twice"));
        append(&ledger, "u-a", &again).unwrap();
        let all = load(&ledger, "u-a").unwrap();
        assert_eq!(standing(&all, C_NOW).values().collect::<Vec<_>>(), [&again]);
        let text = std::fs::read_to_string(ledger.ruled_out_path("u-a")).unwrap();
        assert_eq!(text.lines().count(), 4, "append only: {text}");
    }

    /// Each line as documented; what breaks a rule is an error that names
    /// the file and the line, and nothing is added to such a file.
    #[test]
    fn the_reader_is_strict_and_names_the_line() {
        let (_tmp, ledger) = ledger("strict");
        let path = ledger.ruled_out_path("u-a");
        let good =
            serde_json::to_string(&ruling('a', C_NOW, Action::RuleOut, Some("why"))).unwrap();
        assert!(good.contains(r#""action":"rule-out","reason":"why","on":"2026-12-21"}"#));
        for (bad, says) in [
            (
                good.replace("\"line\"", "\"lines\""),
                "unknown field `lines`",
            ),
            (good.replace("{", "{\"more\":1,"), "unknown field `more`"),
            (
                good.replace("rule-out", "forget"),
                "unknown variant `forget`",
            ),
            (good.replace(",\"reason\":\"why\"", ""), "needs a `reason`"),
            (good.replace("why", " "), "`reason` is empty"),
            (
                good.replace("why", &"x".repeat(401)),
                "longer than 400 bytes",
            ),
            (good.replace("why", "a\\u001bb"), "a control character"),
            (good.replace("2026-12-21", "today"), "`on` must be a date"),
            (good.replace("aaaaaaaa", "AAAAAAAA"), "`key` must be 64"),
            (good.replace("blake3:", ""), "`source` must be the digest"),
            (String::new(), "line 2: "),
            ("not json".into(), "line 2: "),
        ] {
            assert_ne!(bad, good);
            let text = format!("{good}\n{bad}\n");
            std::fs::write(&path, &text).unwrap();
            let err = load(&ledger, "u-a").expect_err(&bad).to_string();
            assert!(err.contains(says), "{bad}: {err}");
            assert!(err.contains("ruled-out.jsonl"), "{err}");
            assert!(err.contains("line 2"), "{err}");
            append(&ledger, "u-a", &ruling('b', C_NOW, Action::TakeBack, None)).unwrap_err();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }

    /// A green record that left `out` out of the count and caught `caught`,
    /// though it was ruled out.
    fn record(out: &[&Ruling], caught: &[&Ruling]) -> DriverValidation {
        let bugs = |rulings: &[&Ruling]| {
            rulings
                .iter()
                .map(|r| crate::driver::RuledOutBug {
                    bug: r.bug(),
                    reason: "why".into(),
                })
                .collect::<Vec<_>>()
        };
        DriverValidation::new(
            "u-a",
            crate::driver::DriverValidationInputs {
                unit_source: C_NOW.into(),
                driver: "blake3:d".into(),
                toolchain: Vec::new(),
                dependencies: Vec::new(),
            },
            crate::config::DriverPolicy {
                max_mutants: 24,
                min_kill_permille: 600,
            },
            vec![crate::verdict::Check {
                name: "mutation".into(),
                passed: true,
                detail: "caught 15 of 24".into(),
            }],
            Some(crate::driver::MutationStats {
                sites: 40,
                ruled_out: bugs(out),
                ruled_out_but_caught: bugs(caught),
                ..crate::driver::MutationStats::default()
            }),
        )
    }

    fn unit() -> crate::Unit {
        toml::from_str(
            "id = \"u-a\"\nstatus = \"pending\"\nfiles = [\"src/a.h\", \"src/a.c\"]\n\
             symbols = [\"f\"]\n",
        )
        .unwrap()
    }

    /// A pass that says "no place for a bug" holds only for C that has
    /// none; one made since the tool asks itself is taken at its word.
    #[test]
    fn a_record_that_planted_nothing_counts_only_for_c_with_nothing_to_plant() {
        let (tmp, ledger) = ledger("nowhere");
        let unit = unit();
        let mut v = record(&[], &[]);
        v.mutation.as_mut().unwrap().sites = 0;
        let src = tmp.0.join("src/a.c");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        let lean =
            |v: &DriverValidation| leaning(&ledger, &unit, &[], v, &|n| same(n, v), Some("t-x"));
        assert_eq!(lean(&v), None, "a file that cannot be read says nothing");
        std::fs::write(
            &src,
            "#include \"all.h\"\nint t = 4;\nint f(int x) { return x; }\n",
        )
        .unwrap();
        assert_eq!(lean(&v), None);

        std::fs::write(&src, "int f(int x) { return x + 1; }\n").unwrap();
        let l = lean(&v).unwrap();
        assert_eq!(
            l.words(),
            "its strength was never measured: an earlier harness could not read src/a.c and \
             planted no bug in it; measure it again: `harness gen-driver u-a --measure-again \
             --tool t-x`"
        );
        assert!(!l.not_passed_since);
        let mut red = v.clone();
        red.green = false;
        red.store(&ledger.driver_measure_path("u-a")).unwrap();
        assert!(lean(&v).unwrap().not_passed_since);

        let mut asked = v.clone();
        asked.mutation.as_mut().unwrap().nothing_to_plant = true;
        assert_eq!(lean(&asked), None);
        assert_eq!(lean(&record(&[], &[])), None, "one with places");

        // The C file holds no code: all of it is in a header, where a
        // harness that planted bugs in `.c` files only never looked, though
        // it asked twice of the C file.
        std::fs::write(&src, "#define OWN\n#include \"a.h\"\n").unwrap();
        std::fs::write(
            tmp.0.join("src/a.h"),
            "int g(int x) { return x; }\nint f(int x)\n{\n    return x + 1;\n}\n",
        )
        .unwrap();
        let at = |lines| [("src/a.h".to_string(), lines)];
        let with = |lines, v: &DriverValidation| {
            leaning(&ledger, &unit, &at(lines), v, &|n| same(n, v), None)
        };
        let said = with((2, 5), &asked).unwrap();
        assert_eq!(
            said.why,
            "its strength was never measured: its code is in src/a.h, and an earlier harness \
             planted bugs in .c files only"
        );
        assert!(said.not_passed_since, "the red measure above");
        assert_eq!(with((1, 1), &asked), None, "nothing to plant in g");
        assert_eq!(lean(&asked), None, "its functions are in its C file");
        asked.mutation.as_mut().unwrap().headers_read = true;
        assert_eq!(with((2, 5), &asked), None, "the measure looked there");
        assert_eq!(with((2, 5), &record(&[], &[])), None, "one with places");
    }

    /// A record counts while every bug it left out is still ruled out on
    /// the same C, and again when it is ruled out again; one it caught, and
    /// a record that left none out, are never asked about.
    #[test]
    fn a_record_counts_only_while_the_decisions_it_rests_on_stand() {
        let (_tmp, ledger) = ledger("leaning");
        let rule = |key, source, action| {
            let r = ruling(key, source, action, Some("why"));
            append(&ledger, "u-a", &r).unwrap();
            r
        };
        let a = rule('a', C_NOW, Action::RuleOut);
        let b = rule('b', C_NOW, Action::RuleOut);
        let c = rule('c', C_NOW, Action::RuleOut);
        let v = record(&[&a, &b], &[&c]);
        let unit = unit();
        let lean = |v: &DriverValidation| leaning(&ledger, &unit, &[], v, &|n| same(n, v), None);
        assert_eq!(lean(&v), None);
        rule('c', C_NOW, Action::TakeBack);
        assert_eq!(lean(&v), None, "one it caught mattered to nothing");

        rule('a', C_NOW, Action::TakeBack);
        assert_eq!(
            lean(&v).unwrap().words(),
            "its measure rests on a planted bug you ruled out and then took back (line 241 in \
             fill: the number 1 made 2); measure it again: `harness gen-driver u-a \
             --measure-again`"
        );
        assert_eq!(lean(&record(&[&b], &[])), None, "not one it rests on");

        // Measured again and red: the way out is not another measure.
        let mut red = v.clone();
        red.green = false;
        red.store(&ledger.driver_measure_path("u-a")).unwrap();
        let l = lean(&v).unwrap();
        assert!(l.not_passed_since);
        assert!(l.way_out.contains("it did not pass") && l.way_out.contains("--promote`"));

        rule('a', C_NOW, Action::RuleOut);
        assert_eq!(lean(&v), None, "ruled out again: it counts again");

        // Ruled out on other C only: it does not stand on this one.
        rule('a', C_OLD, Action::RuleOut);
        rule('b', C_NOW, Action::TakeBack);
        let why = lean(&v).unwrap().why;
        assert!(
            why.starts_with("its measure rests on 2 planted bugs that are no longer ruled out (")
                && why.ends_with(", and 1 more)"),
            "{why}"
        );

        // A file that cannot be read holds no decision up, and says so; a
        // record that rests on none does not read it.
        std::fs::write(ledger.ruled_out_path("u-a"), "{}\n").unwrap();
        let why = lean(&v).unwrap().why;
        assert!(
            why.contains("cannot be read") && why.contains("line 1"),
            "{why}"
        );
        assert_eq!(lean(&record(&[], &[&c])), None);
    }

    /// The writer holds a decision to the reader's rules.
    #[test]
    fn a_decision_the_reader_would_refuse_is_never_written() {
        let (_tmp, ledger) = ledger("write");
        for reason in [None, Some(""), Some("[TASK]")] {
            append(&ledger, "u-a", &ruling('a', C_NOW, Action::RuleOut, reason)).unwrap_err();
        }
        assert!(!ledger.ruled_out_path("u-a").exists());
        assert_eq!(reason_problem("nothing reads the buffer"), None);
    }
}
