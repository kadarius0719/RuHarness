//! What was once seen not to give the same result on every run
//! (docs/SCHEMAS.md "rust-found-to-vary.jsonl"): a piece's Rust, under what
//! it was judged with. One check that passes proves nothing against such a
//! finding, so it stands for those files on those inputs for good, whatever
//! became of the try that saw it: finished, dropped, its repair never
//! answered, its question asked in other words since.
//!
//! `units/<piece>/rust-found-to-vary.jsonl` is only ever added to, at the
//! moment a check sees it. [`known`] is the one place that asks it, and
//! everything that may accept Rust asks that. A project an earlier harness
//! made has no such file: there the tries' own records are all that is known.

use crate::error::Error;
use crate::ledger::Ledger;
use crate::verdict::{says_rust_varies, Check, Verdict};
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
    /// The check that saw it.
    pub check: String,
    /// What it said.
    pub detail: String,
    /// The day, `YYYY-MM-DD` (UTC).
    pub on: String,
    /// The try whose files they were, where the check knew it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<String>,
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

/// What was seen to vary of the Rust `files` ([`files_digest`]) of `unit`
/// when it was judged with `inputs` ([`crate::verdict::judged_by`]). A list
/// that cannot be read is an error: a finding is never dropped in silence.
pub fn known(
    ledger: &Ledger,
    unit: &str,
    files: &str,
    inputs: &str,
) -> Result<Option<Finding>, Error> {
    let (_, found) = read(&ledger.rust_found_to_vary_path(unit))?;
    Ok((found.into_iter()).find(|f| f.files == files && f.inputs == inputs))
}

/// Add that `check` (its name and its words) saw the Rust `files` of `unit`
/// vary when it was judged with `inputs`; nothing when the list says so of
/// the two already. The caller holds the writer lock.
pub fn add(
    ledger: &Ledger,
    unit: &str,
    (files, inputs): (&str, &str),
    (check, detail): (&str, &str),
    attempt: Option<&str>,
) -> Result<(), Error> {
    let path = ledger.rust_found_to_vary_path(unit);
    let (mut text, found) = read(&path)?;
    if found.iter().any(|f| f.files == files && f.inputs == inputs) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let line = serde_json::to_string(&Finding {
        files: files.to_string(),
        inputs: inputs.to_string(),
        check: check.to_string(),
        detail: detail.to_string(),
        on: crate::ledger::now_utc().chars().take(10).collect(),
        attempt: attempt.map(str::to_string),
    })
    .map_err(|e| Error::Invariant(format!("serialize what a check saw vary: {e}")))?;
    text.push_str(&line);
    text.push('\n');
    if text.len() as u64 > MAX_BYTES {
        return Err(Error::Invariant(format!(
            "{} would grow past {MAX_BYTES} bytes",
            path.display()
        )));
    }
    crate::ledger::write_atomic(&path, text.as_bytes())
}

/// `verdict`, a check of the crate in `dir` as the Rust of `unit`, as it is
/// to be taken: what it saw vary is added to the list, and one that passes is
/// red when the list knows better. `attempt` is the try the crate came from.
pub fn held_to_what_varied(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    attempt: Option<&str>,
    verdict: Verdict,
) -> Result<Verdict, Error> {
    let Some(files) = digest_of_crate(dir) else {
        return Ok(verdict);
    };
    let inputs = verdict.inputs.judged_by();
    let saw = (verdict.checks.iter()).find(|c| !c.passed && says_rust_varies(&c.detail));
    if let Some(saw) = saw {
        let check = (saw.name.as_str(), saw.detail.as_str());
        add(ledger, unit, (&files, &inputs), check, attempt)?;
    }
    if !verdict.green {
        return Ok(verdict);
    }
    Ok(match known(ledger, unit, &files, &inputs)? {
        Some(found) => found.stands_against(verdict),
        None => verdict,
    })
}

/// The file's text and its lines; no file is none.
fn read(path: &Path) -> Result<(String, Vec<Finding>), Error> {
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
    use crate::verdict::{VerdictInputs, RUST_VARIES_LEAD_IN};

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
        let held = |v: Verdict| held_to_what_varied(&ledger, "u", &dir, Some("a-1"), v).expect("v");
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
        // A list that cannot be read stops the command.
        std::fs::write(ledger.rust_found_to_vary_path("u"), "{}\n").expect("write");
        let v = verdict("same", true, "c");
        let err = held_to_what_varied(&ledger, "u", &dir, None, v).expect_err("unreadable");
        assert!(err.to_string().contains("line 1: "), "{err}");
        let _ = std::fs::remove_dir_all(root);
    }
}
