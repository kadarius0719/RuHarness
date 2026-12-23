//! What the writer of a piece's Rust or test program said of its answer:
//! what the question did not say and it had to guess, and where the answer
//! does something other than the C because the question gave no way.
//!
//! These are a model's own words and never a finding: nothing here checks
//! one, and none ever changes a verdict, a count, or whether anything is
//! current. The question asks for them in a section after the files
//! ([`SECTION`]); [`kept`] makes them safe to show and cuts them, the try's
//! record keeps them ([`crate::attempts::AttemptRecord::writer_notes`]), and
//! [`lines`] is how they read wherever what is worth knowing of the piece is
//! shown.

use crate::attempts::{self, AttemptRecord};
use serde::{Deserialize, Serialize};

/// The line that opens the section of notes, after the last file's closing
/// fence and before the reply's last line. It is no fence and no path, so no
/// reading takes it for a file.
pub const SECTION: &str = "RUHARNESS_NOTES";
/// Most notes kept of one answer; the question says so.
pub const MAX_NOTES: usize = 8;
/// Longest note kept, in characters; the question says so.
pub const MAX_NOTE_CHARS: usize = 300;
/// The note the question's example shows: never kept as one.
pub const EXAMPLE: &str = "(one note a line, if there is anything to note)";
/// Most notes shown of a piece's Rust, and most of its test program.
const SHOWN: usize = 12;

/// The sentence after the notes, wherever they are shown.
pub const CLOSING: &str = "What a writer said is its own word: no check looked at it.";

/// One note, as a try's record keeps it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WriterNote {
    /// The turn whose answer said it, from 1.
    pub turn: u32,
    /// Its words: one line, safe to show, cut at [`MAX_NOTE_CHARS`].
    pub words: String,
}

/// What a note is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// The piece's Rust.
    Rust,
    /// The piece's test program.
    TestProgram,
}

/// One note as it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// What the writer wrote.
    pub of: Written,
    /// It was said of an answer that another one has replaced since: a
    /// repair of it, or a revision begun from its try.
    pub earlier: bool,
    /// The words, safe to show on one line.
    pub words: String,
}

impl Said {
    /// Who said it, up to the words.
    fn lead(&self) -> &'static str {
        match (self.of, self.earlier) {
            (Written::Rust, false) => "The writer of this Rust said",
            (Written::Rust, true) => "The writer of this Rust said of an earlier answer",
            (Written::TestProgram, false) => "The writer of its test program said",
            (Written::TestProgram, true) => {
                "The writer of its test program said of an earlier answer"
            }
        }
    }

    /// The note in one line, the words as they are.
    pub fn line(&self) -> String {
        format!("{}: {}", self.lead(), self.words)
    }

    /// The note in one line of Markdown: the words in a code span, so that
    /// none of them is a link, a picture, a heading or a tag.
    pub fn markdown(&self) -> String {
        format!("{}: `{}`", self.lead(), self.words.replace('`', "'"))
    }
}

/// `words` as one line that is safe to show, every run of blanks one blank,
/// cut at [`MAX_NOTE_CHARS`].
fn one_line(words: &str) -> String {
    let blanks_as_one = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe = crate::text::safe_line(&blanks_as_one);
    if safe.chars().count() <= MAX_NOTE_CHARS {
        return safe;
    }
    let mut cut: String = safe.chars().take(MAX_NOTE_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// The rest of `line` after the mark a list's entry starts with (`- `,
/// `* `, `1. `), when it starts with one.
fn after_the_mark(line: &str) -> Option<&str> {
    if let Some(rest) = (line.strip_prefix(['-', '*', '•'])).filter(|r| r.starts_with(' ')) {
        return Some(rest.trim());
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(['.', ')'])?;
    ((1..=2).contains(&digits) && rest.starts_with(' ')).then(|| rest.trim())
}

/// Whether `note` says that there is nothing to say.
fn says_nothing(note: &str) -> bool {
    let word = note.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
    note == EXAMPLE
        || ["", "none", "nothing", "n/a", "no notes"].contains(&word.to_ascii_lowercase().as_str())
}

/// The notes of a section's `lines`, as they are kept: one a line (in a list
/// with marks, a line without one goes on with the note above it), those
/// that say nothing left out, each safe and cut, [`MAX_NOTES`] at most.
pub fn kept(lines: &[&str]) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let mut marked = false;
    for line in lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        match (after_the_mark(line), notes.last_mut()) {
            (Some(note), _) => {
                marked = true;
                notes.push(note.to_string());
            }
            (None, Some(above)) if marked => {
                above.push(' ');
                above.push_str(line);
            }
            (None, _) => notes.push(line.to_string()),
        }
    }
    (notes.iter().map(|n| one_line(n)))
        .filter(|n| !says_nothing(n))
        .take(MAX_NOTES)
        .collect()
}

/// What the writers of `record`'s answers said, newest first: of the answer
/// it ended with, then of the ones a repair has replaced, then of the tries
/// it was begun from, up to the first (`records` are the piece's tries of
/// the same kind). A repair's notes join the earlier ones: it is asked to
/// say what is new, and what an earlier answer guessed may still stand in
/// the files. Said twice, it is shown once.
pub fn of_try(records: &[AttemptRecord], record: &AttemptRecord) -> Vec<Said> {
    let of = match record.stage {
        None => Written::Rust,
        Some(_) => Written::TestProgram,
    };
    let mut said: Vec<Said> = Vec::new();
    let mut at = Some(record);
    for _ in 0..=records.len() {
        let Some(r) = at else { break };
        let mut notes: Vec<&WriterNote> = r.writer_notes.iter().collect();
        notes.sort_by_key(|n| std::cmp::Reverse(n.turn));
        for note in notes {
            let words = one_line(&note.words);
            if words.is_empty() || said.iter().any(|s| s.words == words) {
                continue;
            }
            let last = r.id == record.id && note.turn as usize >= r.turns.len();
            said.push(Said {
                of,
                earlier: !last,
                words,
            });
        }
        at = r.seeded_from.as_deref().and_then(|seed| {
            (records.iter()).find(|s| s.id == seed && s.stage == record.stage && s.id != r.id)
        });
    }
    said.truncate(SHOWN);
    said
}

/// The try among `records` that made what is in use, of the digest
/// `in_use`: an accepted one before others, and the one written last.
fn that_made<'a>(records: &'a [AttemptRecord], in_use: &str) -> Option<&'a AttemptRecord> {
    (records.iter())
        .filter(|r| !in_use.is_empty() && r.outcome == "green" && r.candidate_digest == in_use)
        .max_by_key(|r| (r.promoted, r.step))
}

/// What the writers said of a piece's Rust in use (its crate's digest) and
/// of its test program in use (its file's), from the piece's tries at both.
/// Rust or a test program changed by hand is no try's: nothing is said of it.
pub fn of_what_is_in_use(
    (tries, crate_digest): (&[AttemptRecord], Option<&str>),
    (test_tries, test_program): (&[AttemptRecord], Option<&str>),
) -> Vec<Said> {
    let said = |records, in_use: Option<&str>| {
        in_use
            .and_then(|digest| that_made(records, digest))
            .map(|r| of_try(records, r))
            .unwrap_or_default()
    };
    let mut all = said(tries, crate_digest);
    all.extend(said(test_tries, test_program));
    all
}

/// The digest of the test program `unit` has in place, when it has one.
pub fn test_program_digest(ledger: &crate::ledger::Ledger, unit: &crate::Unit) -> Option<String> {
    if unit.holds_main() {
        return None;
    }
    let path = match unit.oracle_param_str("driver") {
        Some(rel) => ledger.target_root().join(rel),
        None => ledger.driver_path(&unit.id),
    };
    crate::hash::file_hash(&path).ok()
}

/// [`of_what_is_in_use`] of `unit`, read from its folder; nothing when its
/// tries cannot be read: a courtesy, never a reason to fail.
pub fn of_unit(ledger: &crate::ledger::Ledger, unit: &crate::Unit) -> Vec<Said> {
    let tries = attempts::load_unit_attempts(ledger, &unit.id).unwrap_or_default();
    let test_tries = attempts::load_unit_driver_attempts(ledger, &unit.id).unwrap_or_default();
    let in_use = attempts::unit_crate_digest(ledger, unit).ok().flatten();
    let test_program = test_program_digest(ledger, unit);
    of_what_is_in_use(
        (&tries, in_use.as_deref()),
        (&test_tries, test_program.as_deref()),
    )
}

/// What the writers said of a finished try at `unit`'s Rust, and of the test
/// program in use beside it.
pub fn of_try_beside_its_test(
    ledger: &crate::ledger::Ledger,
    unit: &crate::Unit,
    record: &AttemptRecord,
) -> Vec<Said> {
    let tries = attempts::load_unit_attempts(ledger, &unit.id).unwrap_or_default();
    let test_tries = attempts::load_unit_driver_attempts(ledger, &unit.id).unwrap_or_default();
    let mut said = of_try(&tries, record);
    said.extend(of_what_is_in_use(
        (&[], None),
        (&test_tries, test_program_digest(ledger, unit).as_deref()),
    ));
    said
}

/// How many notes there are, for one line of a screen that shows them
/// elsewhere: `its writers left 2 notes of their own`; `None` without any.
pub fn short_words(said: &[Said]) -> Option<String> {
    let who = match (
        said.iter().any(|s| s.of == Written::Rust),
        said.iter().any(|s| s.of == Written::TestProgram),
    ) {
        (true, true) => "the writers of its Rust and its test program",
        (true, false) => "the writer of its Rust",
        (false, true) => "the writer of its test program",
        (false, false) => return None,
    };
    Some(match said.len() {
        1 => format!("{who} left a note"),
        n => format!("{who} left {n} notes"),
    })
}

/// The notes as they are shown, one line each ([`Said::line`]), then
/// [`CLOSING`]; nothing without notes.
pub fn lines(said: &[Said]) -> Vec<String> {
    let mut lines: Vec<String> = said.iter().map(Said::line).collect();
    if !lines.is_empty() {
        lines.push(CLOSING.to_string());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finished try of `turns` turns that said `notes`.
    fn a_try(id: &str, turns: usize, notes: &[(u32, &str)]) -> AttemptRecord {
        let turn = attempts::Turn {
            kind: "translate".into(),
            result: "green".into(),
            request_key: String::new(),
            response_hash: String::new(),
            input_tokens: None,
            output_tokens: None,
        };
        AttemptRecord {
            turns: vec![turn; turns],
            candidate_digest: format!("digest of {id}"),
            outcome: "green".into(),
            writer_notes: (notes.iter())
                .map(|(turn, words)| WriterNote {
                    turn: *turn,
                    words: words.to_string(),
                })
                .collect(),
            ..attempts::tests::prov_rec(id, "external", "green", "")
        }
    }

    #[test]
    fn a_section_is_kept_one_note_a_line_safe_and_cut() {
        assert_eq!(
            kept(&[
                "",
                "- one",
                "  goes on",
                "- two  words",
                "* three",
                "2) four",
                ""
            ]),
            ["one goes on", "two words", "three", "four"]
        );
        // No list: every line is a note.
        assert_eq!(kept(&["one", "two"]), ["one", "two"]);
        for nothing in ["- none", "None.", "- N/A", "nothing", EXAMPLE, "- ", "---"] {
            assert!(kept(&[nothing]).is_empty(), "{nothing}");
        }
        assert!(kept(&[&format!("- {EXAMPLE}")]).is_empty());
        // Hostile: an escape, a direction mark, a line far too long, blanks
        // that would push the rest to a new row of the screen, and too many.
        let long = format!("- {}", "x".repeat(4000));
        let notes = kept(&[
            "- \u{1b}[2J\u{202e}gone",
            &long,
            "- a          migrate: u-x GREEN",
        ]);
        assert_eq!(notes[0], "?[2J?gone");
        assert_eq!(notes[1].chars().count(), MAX_NOTE_CHARS);
        assert!(notes[1].ends_with('…'));
        assert_eq!(notes[2], "a migrate: u-x GREEN");
        let many: Vec<String> = (0..50).map(|n| format!("- note {n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(kept(&many).len(), MAX_NOTES);
    }

    #[test]
    fn a_repairs_notes_join_the_earlier_ones_and_a_revisions_those_it_began_from() {
        let mut first = a_try(
            "a-1",
            2,
            &[(1, "guessed the version"), (2, "guessed a name")],
        );
        let said = of_try(std::slice::from_ref(&first), &first);
        let shown: Vec<String> = said.iter().map(Said::line).collect();
        assert_eq!(
            shown,
            [
                "The writer of this Rust said: guessed a name",
                "The writer of this Rust said of an earlier answer: guessed the version",
            ]
        );
        // The same words said again are the newer answer's.
        first.writer_notes.push(WriterNote {
            turn: 2,
            words: "guessed the version".into(),
        });
        assert!(of_try(std::slice::from_ref(&first), &first)
            .iter()
            .all(|s| !s.earlier));
        // A revision begun from it, and a ring of tries, which ends.
        let mut second = a_try("a-2", 1, &[(1, "kept the memory")]);
        second.seeded_from = Some("a-1".into());
        first.seeded_from = Some("a-2".into());
        let both = [first, second.clone()];
        let said = of_try(&both, &second);
        assert_eq!(said.len(), 3, "{said:?}");
        assert_eq!((said[0].earlier, said[1].earlier), (false, true));
        // Nothing said: nothing shown, no closing sentence either.
        let quiet = a_try("a-3", 1, &[]);
        assert!(lines(&of_try(std::slice::from_ref(&quiet), &quiet)).is_empty());
    }

    #[test]
    fn what_is_in_use_is_the_try_that_made_it() {
        let rust = [
            a_try("a-1", 1, &[(1, "one")]),
            a_try("a-2", 1, &[(1, "two")]),
        ];
        let mut test = a_try("d-1", 1, &[(1, "of the test")]);
        test.stage = Some("driver".into());
        let said = of_what_is_in_use(
            (&rust, Some("digest of a-2")),
            (std::slice::from_ref(&test), Some("digest of d-1")),
        );
        assert_eq!(
            lines(&said),
            [
                "The writer of this Rust said: two",
                "The writer of its test program said: of the test",
                CLOSING,
            ]
        );
        // Changed by hand: no try's words.
        assert!(of_what_is_in_use((&rust, Some("other")), (&[], None)).is_empty());
        assert!(of_what_is_in_use((&rust, None), (&[], Some(""))).is_empty());
    }

    #[test]
    fn a_hostile_record_is_shown_safe_and_as_code_in_a_page() {
        // The record is a file of the project's: what it holds is made safe
        // again.
        let hostile = "`<img src=x>`\n\u{1b}]0;t\u{7} [x](http://y) # GREEN";
        let record = a_try("a-1", 1, &[(1, hostile), (1, &"y".repeat(9000))]);
        let said = of_try(std::slice::from_ref(&record), &record);
        assert_eq!(
            said[0].markdown(),
            "The writer of this Rust said: `'<img src=x>' ?]0;t? [x](http://y) # GREEN`"
        );
        assert!(said[1].words.chars().count() <= MAX_NOTE_CHARS);
    }
}
