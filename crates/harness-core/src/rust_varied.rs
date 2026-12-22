//! What was once seen not to give the same result on every run
//! (docs/SCHEMAS.md "rust-found-to-vary.jsonl"): a piece's Rust, under what
//! it was judged with. One check that passes proves nothing against such a
//! finding, so it stands for those files on those inputs for good, whatever
//! became of the try that saw it: finished, dropped, its repair never
//! answered, its question asked in other words since.
//!
//! One kind says nothing certain the first time: runs that did not end in
//! time, or could not be started, which a busy machine does too. Such a
//! finding is written down and holds nothing; seen a second time, it is
//! written down once more, marked, and holds like every other
//! ([`Finding::holds`]).
//!
//! `units/<piece>/rust-found-to-vary.jsonl` is only ever added to, at the
//! moment a check sees it. [`known`] is the one place that asks it, and
//! everything that may accept Rust asks that. A project an earlier harness
//! made has no such file: there the tries' own records are all that is known.

use crate::error::Error;
use crate::ledger::Ledger;
use crate::verdict::{
    says_only_cut_off, says_rust_varies, says_rust_varies_for_certain, Check, Verdict,
    VerdictInputs,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The largest file read or written.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The two files of a piece's Rust that a model (or a hand edit) writes, by
/// their path in its crate; the harness writes every other.
const FILES: [&str; 2] = ["src/logic.rs", "src/ffi.rs"];

/// One line of the file: what was seen, of which Rust, judged with what.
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
    /// It was seen in two checks of these files. Asked of one that came from
    /// runs cut off alone ([`says_only_cut_off`]), which once proves nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seen_twice: bool,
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
    /// It holds against the files it was made on. One made of runs that did
    /// not end or could not be started holds once it was seen twice: until
    /// then a busy machine may be all there was to it.
    pub fn holds(&self) -> bool {
        self.seen_twice || !says_only_cut_off(&self.detail)
    }

    /// Whether `of` is not accepted for it: one that names no module of the
    /// harness's holds beside any.
    fn holds_for(&self, of: Of<'_>) -> bool {
        let modules = match self.modules.is_empty() {
            true => "",
            false => of.modules,
        };
        self.is_of(Of { modules, ..of })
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

/// What was seen to vary of the Rust `of` of `unit`, and holds
/// ([`Finding::holds`]). A list that cannot be read is an error: a finding is
/// never dropped in silence.
pub fn known(ledger: &Ledger, unit: &str, of: Of<'_>) -> Result<Option<Finding>, Error> {
    let (_, found) = read(&ledger.rust_found_to_vary_path(unit))?;
    Ok((found.into_iter()).find(|f| f.holds() && f.holds_for(of)))
}

/// [`known`] of the Rust in the crate `dir`, judged with `inputs`; nothing
/// when the crate does not hold the two files it is known by.
pub fn known_of_crate(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    inputs: &VerdictInputs,
) -> Result<Option<Finding>, Error> {
    let Some(files) = digest_of_crate(dir) else {
        return Ok(None);
    };
    let of = Of {
        files: &files,
        inputs: &inputs.judged_by(),
        modules: &modules_digest(dir)?,
    };
    known(ledger, unit, of)
}

/// Add that `check` (its name and its words) saw the Rust `of` of `unit`
/// vary; nothing when the list holds that against it already. One made of runs
/// that were only cut off is added twice, the second time marked
/// ([`Finding::seen_twice`]). The answer is whether what was seen holds now.
/// The caller holds the writer lock.
pub fn add(
    ledger: &Ledger,
    unit: &str,
    of: Of<'_>,
    (check, detail): (&str, &str),
    attempt: Option<&str>,
) -> Result<bool, Error> {
    let path = ledger.rust_found_to_vary_path(unit);
    let (mut text, found) = read(&path)?;
    if found.iter().any(|f| f.is_of(of) && f.holds()) {
        return Ok(true);
    }
    let seen_twice = says_only_cut_off(detail) && found.iter().any(|f| f.is_of(of) && !f.holds());
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let new = Finding {
        files: of.files.to_string(),
        inputs: of.inputs.to_string(),
        modules: of.modules.to_string(),
        check: check.to_string(),
        detail: detail.to_string(),
        seen_twice,
        on: crate::ledger::now_utc().chars().take(10).collect(),
        attempt: attempt.map(str::to_string),
    };
    let line = serde_json::to_string(&new)
        .map_err(|e| Error::Invariant(format!("serialize what a check saw vary: {e}")))?;
    text.push_str(&line);
    text.push('\n');
    if text.len() as u64 > MAX_BYTES {
        return Err(Error::Invariant(format!(
            "{} would grow past {MAX_BYTES} bytes",
            path.display()
        )));
    }
    crate::ledger::write_atomic(&path, text.as_bytes())?;
    Ok(new.holds())
}

/// The refusal to judge a finished green try at the Rust of `unit` again, when
/// runs of it were only cut off this time, as `said`: nothing is said against
/// it yet, and nothing was changed.
pub fn while_judging_again(unit: &str, said: &str) -> String {
    format!(
        "the Rust of `{unit}` could not be judged again: a run of its test program with this Rust \
         did not end in time or could not be started, where the others matched the C. A busy \
         machine does that too, so it says nothing certain, and the attempt was left as it was. \
         The same command judges it again, best when the machine has little else to do; a second \
         time on the same files, it counts. The judge said: {said}"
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
}

/// `verdict`, a check of the crate in `dir` as the Rust of `unit`, as it is
/// to be taken: what it saw vary is added to the list, and one that passes is
/// red when the list knows better. `attempt` is the try the crate came from.
/// The caller says [`Held::not_asked`].
pub fn held_to_what_varied(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    attempt: Option<&str>,
    verdict: Verdict,
) -> Result<Held, Error> {
    let Some(files) = digest_of_crate(dir) else {
        let not_asked = Some(format!(
            "{unit}'s Rust has no {} and {} that can be read, the two files it is known by in the \
             list of what an earlier check saw change from run to run \
             (rust-found-to-vary.jsonl): the list was not asked, and nothing is added to it",
            FILES[0], FILES[1]
        ));
        return Ok(Held { verdict, not_asked });
    };
    let modules = modules_digest(dir)?;
    let inputs = verdict.inputs.judged_by();
    let of = Of {
        files: &files,
        inputs: &inputs,
        modules: &modules,
    };
    let failed = |says: fn(&str) -> bool| {
        (verdict.checks.iter()).find(move |c| !c.passed && says(&c.detail))
    };
    let saw = failed(says_rust_varies_for_certain).or_else(|| failed(says_rust_varies));
    if let Some(saw) = saw {
        add(ledger, unit, of, (&saw.name, &saw.detail), attempt)?;
    }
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
        let held = |v: Verdict| {
            let held = held_to_what_varied(&ledger, "u", &dir, Some("a-1"), v).expect("v");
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
        // Runs only cut off: written down and red that time, and no more,
        // until they are seen again on the same inputs.
        let cut = format!(
            "{RUST_VARIES_LEAD_IN}1 of 2 runs did not match the C.{ONE_RUN_THAT_DID_NOT_MATCH}\
             candidate run failed: timed out after 5s; none of its output had arrived by then"
        );
        write("// slow\n");
        assert!(!held(verdict(&cut, false, "c")).green);
        assert!(held(verdict("same", true, "c")).green);
        held(verdict(&cut, false, "other c"));
        assert!(held(verdict("same", true, "c")).green);
        held(verdict(&cut, false, "c"));
        assert!(!held(verdict("same", true, "c")).green);
        held(verdict(&cut, false, "c"));
        let list = std::fs::read_to_string(ledger.rust_found_to_vary_path("u")).expect("list");
        let marked = list.lines().filter(|l| l.contains("\"seen_twice\":true"));
        assert_eq!((list.lines().count(), marked.count()), (4, 1), "{list}");
        // A run that ended and differs needs no second time.
        write("// slow, and wrong\n");
        held(verdict(&cut, false, "c"));
        held(verdict(&words, false, "c"));
        assert!(!held(verdict("same", true, "c")).green);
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
        let other = held_to_what_varied(&ledger, "u", &dir, None, v).expect("v");
        let said = other.not_asked.expect("said");
        assert!(other.verdict.green && said.contains("the list was not asked"));
        std::fs::rename(dir.join("src/lib.rs"), dir.join("src/ffi.rs")).expect("rename");
        // A list that cannot be read stops the command, and says the way out.
        std::fs::write(ledger.rust_found_to_vary_path("u"), "{}\n").expect("write");
        let v = verdict("same", true, "c");
        let err = held_to_what_varied(&ledger, "u", &dir, None, v).expect_err("unreadable");
        let err = err.to_string();
        assert!(err.contains("line 1: "), "{err}");
        assert!(err.ends_with("Put that file back as it was (git)"), "{err}");
        let _ = std::fs::remove_dir_all(root);
    }
}
