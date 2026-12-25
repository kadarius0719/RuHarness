//! The files a scenario puts in the folder its program runs in, beside its
//! input (`files` in `features.toml`, docs/topics/features.md): a dictionary
//! to compress with, an older version to compare against, more files to train
//! on.
//!
//! The rule: a scenario may name more files to stand beside its input in the
//! folder the program runs in; every run of that scenario, by every program
//! that runs it (the C, the Rust, the copy that notes what runs), starts with
//! exactly those files and the input, the same names, bytes and times; a file
//! that was there before the run counts as left by the run only if the run
//! changed it; every run of a scenario without the key starts as today; and
//! no features file, digest, verdict, report or record that exists today
//! changes a byte or goes out of date because the key exists.

use crate::features::{read_input, unusable_words, Input, InputRead, InputUnusable, SkipReason};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// One such file. A scenario read with its project
/// ([`crate::features::Features::read_inputs`]) holds its bytes, and so does
/// a way of running made from one ([`crate::inputs_check::Shape`]), so that
/// every run is given the bytes the digest is of; a report keeps the digest
/// alone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Beside {
    /// The file, written as an `input` is. In the run's folder it has the
    /// name that input would have ([`Input::file_name`]).
    pub file: Input,
    /// The digest of its bytes; absent when it could not be used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Its bytes, or why it cannot be used.
    #[serde(skip, default = "not_read")]
    read: Result<Arc<[u8]>, InputUnusable>,
}

/// A project's file nobody read is as one that is not there.
fn not_read() -> Result<Arc<[u8]>, InputUnusable> {
    Err(InputUnusable::Missing)
}

/// The bytes follow from the digest.
impl PartialEq for Beside {
    fn eq(&self, other: &Beside) -> bool {
        self.file == other.file && self.hash == other.hash
    }
}

impl Eq for Beside {}

impl Beside {
    /// `file` as a features file names it: a sample has its bytes, a file of
    /// the project none until it is read.
    pub fn new(file: Input) -> Beside {
        let read = match &file {
            Input::Sample(sample) => Ok(sample.bytes()),
            Input::File(_) => Err(InputUnusable::Missing),
        };
        Beside::of(file, &read)
    }

    /// `file`, whose reading gave `read`.
    pub fn of(file: Input, read: &InputRead) -> Beside {
        Beside {
            file,
            hash: read.as_ref().ok().map(|b| crate::hash::bytes_hash(b)),
            read: match read {
                Ok(bytes) => Ok(Arc::from(bytes.as_slice())),
                Err(why) => Err(*why),
            },
        }
    }

    /// The same file as it is under `root` now.
    pub fn now(&self, root: &Path) -> Beside {
        match &self.file {
            Input::Sample(_) => Beside::new(self.file.clone()),
            Input::File(path) => Beside::of(self.file.clone(), &read_input(root, path)),
        }
    }

    /// Its name in the folder the program runs in.
    pub fn name(&self) -> &str {
        self.file.file_name()
    }

    /// Its bytes, or why a run cannot use it.
    pub fn bytes(&self) -> Result<&[u8], InputUnusable> {
        match &self.read {
            Ok(bytes) => Ok(bytes),
            Err(why) => Err(*why),
        }
    }

    /// Why a run cannot use it, when it cannot.
    pub fn unusable(&self) -> Option<Unusable> {
        self.bytes().err().map(|why| Unusable {
            beside: true,
            file: self.file.written().to_string(),
            why,
        })
    }

    /// Whether both give a run the same: the name in its folder, and the
    /// bytes. Where the file lies in the project is no part of it, as it is
    /// none of an input's.
    pub fn same(&self, other: &Beside) -> bool {
        self.name() == other.name() && self.hash == other.hash
    }
}

/// Whether two lists give a run the same files. Both are in the order of the
/// names ([`crate::features::parse`]).
pub fn same_files(a: &[Beside], b: &[Beside]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b))
}

/// Whether a folder may hold only one file of the two names: a Mac's file
/// system takes capital and small letters for the same.
pub fn one_name(a: &str, b: &str) -> bool {
    let fold = |s: &str| s.to_uppercase().to_lowercase();
    fold(a) == fold(b)
}

/// A file a scenario names that its runs cannot use: such a scenario is not
/// run, and the others are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unusable {
    /// It is one of the scenario's `files`; else its `input`.
    pub beside: bool,
    /// As the features file writes it.
    pub file: String,
    /// Why.
    pub why: InputUnusable,
}

impl Unusable {
    /// Which file, why, and what to do.
    pub fn words(&self) -> String {
        unusable_words(
            if self.beside { "file" } else { "input" },
            self.why,
            &self.file,
        )
    }

    /// The reason a verdict records.
    pub fn skip(&self) -> SkipReason {
        if self.beside {
            SkipReason::FileUnusable
        } else {
            SkipReason::InputUnusable
        }
    }
}

/// `files` in words, each name as `shown` writes it: `with a/b.dict and the
/// sample sample_rand.bin in its folder`; empty for none. A project's file is
/// told by its path, so that two of one name are told apart.
pub fn words(files: &[Beside], shown: impl Fn(&str) -> String) -> String {
    let names: Vec<String> = files
        .iter()
        .map(|f| match &f.file {
            Input::Sample(sample) => format!("the sample {}", shown(sample.file_name())),
            Input::File(path) => shown(path),
        })
        .collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => format!("with {one} in its folder"),
        [rest @ .., last] => format!("with {} and {last} in its folder", rest.join(", ")),
    }
}

/// `said`, what a run is given that its arguments do not tell, in brackets
/// after them and a space before; empty where nothing is said.
pub fn aside(said: impl IntoIterator<Item = String>) -> String {
    let said: Vec<String> = said.into_iter().filter(|s| !s.is_empty()).collect();
    match said.is_empty() {
        true => String::new(),
        false => format!(" ({})", said.join("; ")),
    }
}
