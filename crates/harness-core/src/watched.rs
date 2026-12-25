//! Which of the C's functions run on real inputs (docs/SCHEMAS.md
//! "`<ledger>/features/real-inputs.json`"): once `harness inputs check` has
//! compared the two programs and written its report, some of the same runs
//! are made again on the copy of the C that the features map builds, which
//! notes each function that runs. This is the record of that. It says what
//! the C ran, compares nothing, and gates nothing: no verdict, no count of
//! the comparison and no other record's being current looks at it.
//!
//! It is a file of its own, in the folder of the features and their map: a
//! version of the tool that does not know it reads the report as before (a
//! file it does not know directly inside `migration/` would make it refuse
//! the whole ledger), and a damaged one takes nothing from the report.

use crate::error::Error;
use crate::features;
use crate::inputs_check::{FoundInput, Shape, Skip, RUN_TIMEOUT_SECS};
use crate::ledger::Ledger;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The record's file, in the features folder.
pub const FILE: &str = "real-inputs.json";
/// The record's `schema`.
pub const SCHEMA_NAME: &str = "ruharness-real-inputs-watched";
/// The record's `schema_version`.
pub const SCHEMA_VERSION: u64 = 1;
/// Largest record read.
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// Longest [`Record::could_not`], in characters.
const MAX_WHY: usize = 600;

/// Why what a run ran is not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCounted {
    /// The run could not have been compared either: the C program did not
    /// end by itself, or not twice with the same result, or its input could
    /// not be read.
    Skipped(Skip),
    /// The C program ended, and the copy that notes what runs did not in the
    /// time a run is given.
    CopyTimedOut,
    /// A signal ended the copy.
    CopyCrashed,
    /// The copy printed or left more than is kept.
    CopyOverflow,
    /// The copy could not be started.
    CopyNotStarted,
    /// The C, the same twice, did otherwise than the copy that notes what
    /// runs.
    CopyDiffers,
    /// It left no notes that can be read.
    NoNotes,
}

impl NotCounted {
    /// Every reason, in the order they are told.
    pub const ALL: [NotCounted; 13] = [
        NotCounted::Skipped(Skip::CTimedOut),
        NotCounted::Skipped(Skip::CCrashed),
        NotCounted::Skipped(Skip::COverflow),
        NotCounted::Skipped(Skip::CExecFailed),
        NotCounted::Skipped(Skip::CUnstable),
        NotCounted::Skipped(Skip::InputUnreadable),
        NotCounted::Skipped(Skip::FileUnusable),
        NotCounted::CopyTimedOut,
        NotCounted::CopyCrashed,
        NotCounted::CopyOverflow,
        NotCounted::CopyNotStarted,
        NotCounted::CopyDiffers,
        NotCounted::NoNotes,
    ];

    /// Its name in the record.
    pub fn token(self) -> &'static str {
        match self {
            NotCounted::Skipped(skip) => skip.token(),
            NotCounted::CopyTimedOut => "copy-timed-out",
            NotCounted::CopyCrashed => "copy-crashed",
            NotCounted::CopyOverflow => "copy-overflow",
            NotCounted::CopyNotStarted => "copy-exec-failed",
            NotCounted::CopyDiffers => "copy-differs",
            NotCounted::NoNotes => "no-notes",
        }
    }

    /// In words, of runs that were each given `secs` seconds.
    pub fn words(self, secs: u64) -> String {
        let words = match self {
            NotCounted::Skipped(skip) => return skip.words_of_runs_given(secs),
            NotCounted::CopyTimedOut => {
                return format!("the copy that notes what runs did not finish in {secs} s")
            }
            NotCounted::CopyCrashed => "the copy that notes what runs crashed",
            NotCounted::CopyOverflow => {
                "the copy that notes what runs printed or left more than is kept"
            }
            NotCounted::CopyNotStarted => "the copy that notes what runs could not be started",
            NotCounted::CopyDiffers => {
                "the copy that notes what runs did otherwise than the C program"
            }
            NotCounted::NoNotes => "no notes of what ran could be read",
        };
        words.to_string()
    }
}

/// What a record was made from: while all of it is as it was, the record
/// holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeFrom {
    /// The digest of the scan's facts ([`features::facts_digest`]).
    pub facts: String,
    /// The C program's ([`features::program_digest_now`]).
    pub program: String,
    /// The name the program runs under ([`features::program_name`]), which it
    /// can see.
    pub name: String,
    /// OS and architecture ([`features::platform`]).
    pub platform: String,
    /// What put the notes in ([`features::MAP_PROBE`]).
    pub probe: String,
    /// The forms of the command that were run, their own counts left out.
    pub forms: Vec<Shape>,
    /// The files were the first so many that
    /// [`crate::inputs_check::gather`] lists.
    pub at_most: usize,
    /// The digest of those files, names and bytes ([`files_digest`]).
    pub files: String,
}

impl MadeFrom {
    /// Which of it differs from `now`, in words for after "since then";
    /// empty when the record holds. `forms_known` is false when today's
    /// scenarios cannot be read: `now` then has the forms a check would run
    /// without them.
    pub fn changed(&self, now: &MadeFrom, forms_known: bool) -> Vec<&'static str> {
        let mut why = Vec::new();
        // Of a scan that was behind the C, only another scan is known to be
        // new. (A record of runs that were watched is never of one:
        // [`Record::adds_up`].)
        let was_behind = self.program == features::STALE_PROGRAM;
        if self.program != now.program && !(was_behind && self.facts != now.facts) {
            why.push("the program's C, or how it is built, changed");
        } else if self.facts != now.facts {
            why.push("the scan of the C changed");
        }
        if self.name != now.name {
            why.push("the name the program runs under changed");
        }
        if self.platform != now.platform {
            why.push("the computer is of another kind");
        }
        if self.probe != now.probe {
            why.push("the tool notes what runs in another way");
        }
        if !same_forms(&self.forms, &now.forms, Shape::same_way) {
            why.push(if !forms_known {
                "the file that describes the scenarios cannot be read"
            } else if same_forms(&self.forms, &now.forms, Shape::same_but_bytes) {
                "a file that stands beside the input changed"
            } else {
                "the forms of the command changed"
            });
        }
        if self.files != now.files || self.at_most != now.at_most {
            why.push("the files it runs on changed");
        }
        why
    }
}

/// The same runs: which scenario a form comes from does not matter, nor in
/// what order they stand (each stands once, [`crate::inputs_check::shapes`]).
/// `same` tells whether two of them are one; it is asked both ways round, for
/// two forms of one side may be the same as one of the other.
fn same_forms(a: &[Shape], b: &[Shape], same: fn(&Shape, &Shape) -> bool) -> bool {
    let each = |of: &[Shape], among: &[Shape]| of.iter().all(|x| among.iter().any(|y| same(x, y)));
    a.len() == b.len() && each(a, b) && each(b, a)
}

/// `forms` without what their runs came to.
pub fn plain_forms(forms: &[Shape]) -> Vec<Shape> {
    forms
        .iter()
        .map(|f| Shape {
            one_result: None,
            counts: None,
            ..f.clone()
        })
        .collect()
}

/// The digest of `inputs`: the name each is run under, how it is shown and
/// its bytes, in order; one that cannot be read has none.
pub fn files_digest(inputs: &[FoundInput]) -> String {
    let mut text = String::new();
    for input in inputs {
        let bytes = match input.bytes() {
            Ok(bytes) => crate::hash::bytes_hash(&bytes),
            Err(_) => "unreadable".to_string(),
        };
        text.push_str(&format!("{:?} {:?} {bytes}\n", input.shown, input.run_name));
    }
    crate::hash::bytes_hash(text.as_bytes())
}

/// The comparison that the watched runs were chosen from. The record counts
/// beside its report alone: what the C runs says nothing of a Rust that no
/// report on record compared in those runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Of {
    /// Its report's own `ran_at`, which says which run of the check it is.
    pub ran_at: String,
    /// Its runs.
    pub runs: u64,
    /// Its files, the judge's samples among them.
    pub files: u64,
}

/// `<ledger>/features/real-inputs.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// [`SCHEMA_NAME`].
    pub schema: String,
    /// [`SCHEMA_VERSION`].
    pub schema_version: u64,
    /// When the runs were watched (`YYYY-MM-DDTHH:MM:SSZ`).
    pub ran_at: String,
    /// What it was made from.
    pub made_from: MadeFrom,
    /// What the watched runs were chosen from.
    pub of: Of,
    /// The seconds a run was given.
    pub run_timeout_secs: u64,
    /// The files of the runs that were chosen to be watched, each file in
    /// every form: `files` times the forms are `watched` and `not_counted`
    /// together.
    pub files: u64,
    /// Why nothing could be watched (the copy did not build, say); every
    /// count below is then 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub could_not: Option<String>,
    /// The runs that count as watched: the copy ended by itself, did as the
    /// C program did, and left notes that could be read.
    pub watched: u64,
    /// The rest of them, by [`NotCounted::token`]: what they ran is in no
    /// count here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub not_counted: BTreeMap<String, u64>,
    /// The functions, `[file, canonical id]` as the features map names them,
    /// that ran in one of the `watched` runs; sorted.
    pub functions: Vec<(String, String)>,
    /// Those that could not be watched.
    pub unwatched: Vec<(String, String)>,
}

impl Record {
    /// A record of nothing yet: what it is made from, and of what.
    pub fn new(made_from: MadeFrom, of: Of, files: u64) -> Record {
        Record {
            schema: SCHEMA_NAME.to_string(),
            schema_version: SCHEMA_VERSION,
            ran_at: crate::ledger::now_utc(),
            made_from,
            of,
            run_timeout_secs: RUN_TIMEOUT_SECS,
            files,
            could_not: None,
            watched: 0,
            not_counted: BTreeMap::new(),
            functions: Vec::new(),
            unwatched: Vec::new(),
        }
    }

    /// Nothing could be watched, and `why`: no other count stands.
    pub fn could_not(mut self, why: &str) -> Record {
        let words: Vec<&str> = why.split_whitespace().collect();
        let why = crate::text::safe_line(&words.join(" "));
        self.could_not = Some(why.chars().take(MAX_WHY).collect());
        self.watched = 0;
        self.not_counted.clear();
        self.functions.clear();
        self.unwatched.clear();
        self
    }

    /// Its bytes on disk: pretty JSON, one newline at the end. None that
    /// [`load`] would not read back.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            Error::Invariant(format!("cannot serialize what the real inputs ran: {e}"))
        })?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_BYTES {
            return Err(Error::Invariant(format!(
                "its record would be larger than {} MiB",
                MAX_BYTES >> 20
            )));
        }
        Ok(bytes)
    }

    /// The runs of which what ran is not counted.
    pub fn not_counted_total(&self) -> u64 {
        self.not_counted
            .values()
            .fold(0, |a, b| a.saturating_add(*b))
    }

    /// The day the watching began (`YYYY-MM-DD`, UTC).
    pub fn day(&self) -> &str {
        self.ran_at.get(..10).unwrap_or(&self.ran_at)
    }

    /// Whether its counts are such as the tool writes.
    fn adds_up(&self) -> bool {
        let known = |token: &String| NotCounted::ALL.iter().any(|n| n.token() == token);
        let nothing = self.watched == 0
            && self.not_counted.is_empty()
            && self.functions.is_empty()
            && self.unwatched.is_empty();
        let runs = self.files.checked_mul(self.made_from.forms.len() as u64);
        self.not_counted.keys().all(known)
            && self.files <= self.of.files
            && runs.is_some_and(|runs| runs <= self.of.runs)
            && match self.could_not {
                Some(_) => nothing,
                None => {
                    self.made_from.program != features::STALE_PROGRAM
                        && self.watched.checked_add(self.not_counted_total()) == runs
                        && (self.watched > 0 || self.functions.is_empty())
                }
            }
    }
}

/// The record's path for `ledger`.
pub fn path(ledger: &Ledger) -> PathBuf {
    features::features_dir(ledger).join(FILE)
}

/// What reading the record gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    /// There is none.
    None,
    /// It is there, and cannot be used.
    Unreadable,
    /// It.
    Record(Box<Record>),
}

/// The record on disk (bounded, never through a link). One whose counts do
/// not add up is not one the tool wrote, and cannot be used.
pub fn load(ledger: &Ledger) -> Loaded {
    let path = path(ledger);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::None,
        _ => {}
    }
    let record = crate::ledger::read_regular(&path, MAX_BYTES)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
        .filter(|r| r.schema == SCHEMA_NAME && r.schema_version <= SCHEMA_VERSION)
        .filter(Record::adds_up);
    match record {
        Some(record) => Loaded::Record(Box::new(record)),
        None => Loaded::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs_check::{shapes, Source};

    /// A folder of the test's own, gone with it.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("mkdir");
            TempDir(dir)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn made_from() -> MadeFrom {
        MadeFrom {
            facts: "f".into(),
            program: "p".into(),
            name: "gzip".into(),
            platform: "macos-aarch64".into(),
            probe: features::MAP_PROBE.into(),
            forms: shapes(&["-c".to_string()], &[]).0,
            at_most: 200,
            files: "i".into(),
        }
    }

    fn record() -> Record {
        Record {
            watched: 3,
            not_counted: [("c-timed-out".to_string(), 1)].into(),
            functions: vec![("a.c".into(), "f".into())],
            unwatched: vec![("a.c".into(), "g".into())],
            ..Record::new(made_from(), of(), 4)
        }
    }

    fn of() -> Of {
        Of {
            ran_at: "2026-12-23T10:00:00Z".into(),
            runs: 9,
            files: 9,
        }
    }

    /// A record is held to each thing it was made from, each said by name;
    /// a scenario renamed changes no run.
    #[test]
    fn a_record_holds_while_what_it_was_made_from_is_as_it_was() {
        let then = made_from();
        assert_eq!(then.changed(&made_from(), true), [""; 0]);
        let mut renamed = made_from();
        renamed.forms[0].from.push("zip/one".into());
        renamed.forms[0].one_result = Some(false);
        assert_eq!(then.changed(&renamed, true), [""; 0]);
        let with = |change: fn(&mut MadeFrom)| {
            let mut now = made_from();
            change(&mut now);
            then.changed(&now, true).join(", ")
        };
        assert_eq!(with(|m| m.facts = "x".into()), "the scan of the C changed");
        assert_eq!(
            with(|m| m.program = "x".into()),
            "the program's C, or how it is built, changed"
        );
        // A program may do another thing under another name.
        assert_eq!(
            with(|m| m.name = "gunzip".into()),
            "the name the program runs under changed"
        );
        assert_eq!(
            with(|m| m.platform = "x".into()),
            "the computer is of another kind"
        );
        assert_eq!(
            with(|m| m.probe = "x".into()),
            "the tool notes what runs in another way"
        );
        assert_eq!(
            with(|m| m.forms[0].args.insert(0, "-v".into())),
            "the forms of the command changed"
        );
        assert_eq!(
            with(|m| m.forms.clear()),
            "the forms of the command changed"
        );
        assert_eq!(
            with(|m| m.files = "x".into()),
            "the files it runs on changed"
        );
        assert_eq!(
            with(|m| {
                m.program = "x".into();
                m.files = "x".into();
            }),
            "the program's C, or how it is built, changed, the files it runs on changed"
        );
        // Scenarios that cannot be read take away the forms they gave; where
        // they gave none, the runs are the same.
        assert_eq!(then.changed(&made_from(), false), [""; 0]);
        let mut more = made_from();
        let mut form = more.forms[0].clone();
        form.args.insert(0, "-v".into());
        more.forms.push(form);
        assert_eq!(
            more.changed(&made_from(), false),
            ["the file that describes the scenarios cannot be read"]
        );
        // The same forms in another order are the same runs.
        let mut turned = more.clone();
        turned.forms.reverse();
        assert_eq!(more.changed(&turned, true), [""; 0]);
        // A scan that is behind the C says so once: nothing is known to have
        // changed since it was behind before.
        let mut stale = made_from();
        stale.program = features::STALE_PROGRAM.into();
        assert_eq!(
            then.changed(&stale, true),
            ["the program's C, or how it is built, changed"]
        );
        assert_eq!(stale.changed(&stale, true), [""; 0]);
        let mut scanned = made_from();
        scanned.facts = "x".into();
        assert_eq!(stale.changed(&scanned, true), ["the scan of the C changed"]);
    }

    /// The digest is of names and bytes, in their order.
    #[test]
    fn the_files_digest_is_of_their_names_and_their_bytes() {
        let dir = TempDir::new("watched-files");
        let file = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, text).expect("write");
            FoundInput {
                shown: name.to_string(),
                source: Source::File { path, cap: 100 },
                run_name: name.to_string(),
            }
        };
        let (a, b) = (file("a", "1"), file("b", "2"));
        let digest = files_digest(&[a.clone(), b.clone()]);
        assert_eq!(files_digest(&[a.clone(), b.clone()]), digest);
        assert_ne!(files_digest(&[b.clone(), a.clone()]), digest);
        assert_ne!(files_digest(std::slice::from_ref(&a)), digest);
        file("b", "3");
        assert_ne!(files_digest(&[a.clone(), b.clone()]), digest);
        std::fs::remove_file(dir.path().join("b")).expect("the test's own file");
        assert_ne!(files_digest(&[a, b]), digest);
    }

    /// None, one that cannot be used, and one that reads back as written.
    #[test]
    fn a_record_that_is_not_there_is_not_one_that_cannot_be_read() {
        let dir = TempDir::new("watched-load");
        let ledger = Ledger::new(dir.path());
        assert_eq!(load(&ledger), Loaded::None);
        let path = path(&ledger);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("mkdir");
        let put = |record: &Record| {
            std::fs::write(&path, record.to_bytes().expect("bytes")).expect("write");
            load(&ledger)
        };
        assert_eq!(put(&record()), Loaded::Record(Box::new(record())));
        let could_not = record().could_not("the copy does not build:\nno");
        assert_eq!(
            could_not.could_not.as_deref(),
            Some("the copy does not build: no")
        );
        assert!(could_not.functions.is_empty() && could_not.watched == 0);
        assert_eq!(put(&could_not), Loaded::Record(Box::new(could_not.clone())));
        // Not what the tool writes: more runs than there were, a reason it
        // does not know, functions of no run, another record.
        for wrong in [
            Record {
                watched: 4,
                ..record()
            },
            Record {
                files: 10,
                ..record()
            },
            Record {
                not_counted: [("tired".to_string(), 1)].into(),
                ..record()
            },
            Record {
                watched: 0,
                not_counted: [("c-timed-out".to_string(), 4)].into(),
                ..record()
            },
            Record {
                functions: vec![("a.c".into(), "f".into())],
                ..could_not
            },
            Record {
                made_from: MadeFrom {
                    program: features::STALE_PROGRAM.into(),
                    ..made_from()
                },
                ..record()
            },
            Record {
                schema: "ruharness-features-map".into(),
                ..record()
            },
            Record {
                schema_version: 2,
                ..record()
            },
        ] {
            assert_eq!(put(&wrong), Loaded::Unreadable, "{wrong:?}");
        }
        std::fs::write(&path, "{").expect("write");
        assert_eq!(load(&ledger), Loaded::Unreadable);
        std::fs::remove_file(&path).expect("the test's own file");
        std::fs::create_dir(&path).expect("mkdir");
        assert_eq!(load(&ledger), Loaded::Unreadable);
    }

    /// Every reason has a name of its own, and words.
    #[test]
    fn every_reason_not_to_count_a_run_has_a_name_and_words() {
        let names: std::collections::BTreeSet<&str> =
            NotCounted::ALL.iter().map(|n| n.token()).collect();
        assert_eq!(names.len(), NotCounted::ALL.len());
        assert!(NotCounted::ALL.iter().all(|n| !n.words(10).is_empty()));
        // The time is the one the runs were given.
        assert_eq!(
            NotCounted::Skipped(Skip::CTimedOut).words(3),
            "the C program did not finish in 3 s"
        );
        assert_eq!(
            NotCounted::CopyTimedOut.words(3),
            "the copy that notes what runs did not finish in 3 s"
        );
    }

    /// A record of runs without `stdin` holds, byte for byte, what it held
    /// before the key existed: written out here by hand.
    #[test]
    fn a_record_without_the_stdin_key_is_written_as_it_was() {
        let mut record = record();
        record.ran_at = "2026-12-23T11:00:00Z".into();
        record.made_from.probe = "p1".into();
        let text = r#"{
  "schema": "ruharness-real-inputs-watched",
  "schema_version": 1,
  "ran_at": "2026-12-23T11:00:00Z",
  "made_from": {
    "facts": "f",
    "program": "p",
    "name": "gzip",
    "platform": "macos-aarch64",
    "probe": "p1",
    "forms": [
      {
        "args": [
          "-c",
          "{input}"
        ],
        "stdout": "pipe",
        "from": [
          "whole-program"
        ]
      }
    ],
    "at_most": 200,
    "files": "i"
  },
  "of": {
    "ran_at": "2026-12-23T10:00:00Z",
    "runs": 9,
    "files": 9
  },
  "run_timeout_secs": 10,
  "files": 4,
  "watched": 3,
  "not_counted": {
    "c-timed-out": 1
  },
  "functions": [
    [
      "a.c",
      "f"
    ]
  ],
  "unwatched": [
    [
      "a.c",
      "g"
    ]
  ]
}
"#;
        assert_eq!(
            String::from_utf8(record.to_bytes().expect("bytes")).expect("text"),
            text
        );
    }

    /// Runs that gave the input as a file say nothing of ones that pipe it.
    #[test]
    fn a_record_of_other_standard_input_is_of_other_forms() {
        let with = |stdin| {
            let mut from = made_from();
            from.forms[0].stdin = stdin;
            from
        };
        let ways = [
            None,
            Some(features::Stdin::File),
            Some(features::Stdin::Pipe),
        ];
        for (i, then) in ways.iter().enumerate() {
            for (j, now) in ways.iter().enumerate() {
                let changed = with(*then).changed(&with(*now), true);
                match i == j {
                    true => assert_eq!(changed, [""; 0]),
                    false => assert_eq!(changed, ["the forms of the command changed"]),
                }
            }
        }
    }

    /// Nor do runs with other files beside the input: a record says whether
    /// the command changed or what a file holds.
    #[test]
    fn a_record_of_other_files_beside_the_input_no_longer_holds() {
        use crate::beside::Beside;
        let with = |file: &str, bytes: &str| {
            let mut from = made_from();
            let file = features::Input::File(file.into());
            from.forms[0].files = vec![Beside::of(file, &Ok(bytes.into()))];
            from
        };
        let then = with("a/x.dict", "one");
        assert_eq!(then.changed(&with("a/x.dict", "one"), true), [""; 0]);
        // One that lies elsewhere is another, whatever it holds.
        for now in [with("a/x.dict", "two"), with("b/x.dict", "one")] {
            assert_eq!(
                then.changed(&now, true),
                ["a file that stands beside the input changed"]
            );
        }
        for other in [with("a/y.dict", "one"), made_from()] {
            assert_eq!(
                then.changed(&other, true),
                ["the forms of the command changed"]
            );
            assert_eq!(
                other.changed(&then, true),
                ["the forms of the command changed"]
            );
        }
        // Two that differ in nothing but where their file lies, one of them
        // replaced by a form of another kind: the forms changed, whichever
        // side holds the two.
        let two = MadeFrom {
            forms: [with("a/x.dict", "one"), with("b/x.dict", "one")]
                .map(|from| from.forms[0].clone())
                .into(),
            ..made_from()
        };
        let mut one = two.clone();
        one.forms[1] = Shape {
            args: vec!["--best".into(), features::INPUT_ARG.into()],
            files: Vec::new(),
            ..one.forms[1].clone()
        };
        for (then, now) in [(&two, &one), (&one, &two)] {
            assert_eq!(
                then.changed(now, true),
                ["the forms of the command changed"]
            );
        }
        // Its bytes as written: read back, it is of the same runs.
        let record = Record {
            made_from: then.clone(),
            ..record()
        };
        let back: Record = serde_json::from_slice(&record.to_bytes().expect("bytes")).unwrap();
        assert_eq!(back.made_from, then);
    }
}
