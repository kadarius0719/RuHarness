//! What a piece's C is in this build, as the C compiler says it.
//!
//! The scan reads the C without its preprocessor: a call under an `#if`
//! that is false here looks like any other, and a call made through a macro
//! looks like none. A model told those as facts wrote, or could have
//! written, Rust for C that does not exist in the build (the zstd run of
//! 2026-12-21: a piece whose functions are switched off was told that it
//! opens files). So before a piece's Rust is asked for, the harness asks the
//! compiler (harness-oracle's `in_build`), and the request says what it
//! answered. This module is only the data the crates share.
//!
//! Nothing here grants anything: what a piece's Rust may use stays with the
//! facts and the plan ([`crate::grants`]), as it was accepted.

use std::collections::{BTreeMap, BTreeSet};

/// What the C compiler says of a piece's C files, under the build's flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InBuild {
    /// Every name the piece's compiled C takes from elsewhere (C's library,
    /// other pieces), functions and variables, as C writes it: a `$…`
    /// suffix stripped, `stdin`, `stdout` and `stderr` for the names Apple's
    /// library gives them. `errno` stands under the function its C library
    /// makes of it (`__error`).
    pub names: BTreeSet<String>,
    /// The functions written `static` or `inline` in the project's headers
    /// that the piece's compiled C reaches, sorted by header, then name.
    pub helpers: Vec<Helper>,
    /// The functions this build defines in the piece's files, or in what
    /// they include, by name, each with its head as compiled (macros
    /// expanded).
    pub functions: BTreeMap<String, String>,
    /// The functions this build declares there without defining them, the
    /// same way: what the piece's C knows of other pieces' functions.
    pub declared: BTreeMap<String, String>,
    /// The macros this build defines in the project's own files.
    pub macros: BTreeSet<String>,
    /// The project's files this build reads for the piece, root-relative.
    pub files: BTreeSet<String>,
    /// The functions of the piece, and the helpers it reaches, that hold a
    /// check of `<assert.h>` once the preprocessor has been over them. Read
    /// it with [`InBuild::asserts`], which asks the compiled C too.
    pub asserting: BTreeSet<String>,
}

/// What a failed `assert` of `<assert.h>` calls, by C library: Apple's,
/// then glibc's and musl's, the BSDs', and Android's. An `assert` that
/// checks nothing calls none of them.
pub const ASSERT_FAILS: [&str; 4] = ["__assert_rtn", "__assert_fail", "__assert", "__assert2"];

/// A function written in a header, of which every file that includes the
/// header compiles its own copy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Helper {
    /// The header it is written in, root-relative.
    pub header: String,
    /// Its name.
    pub name: String,
}

impl InBuild {
    /// Whether the piece's compiled C holds a check of `<assert.h>` that can
    /// fail. `None` where that is not known: the C library of a system whose
    /// name for it is not among [`ASSERT_FAILS`].
    pub fn asserts(&self) -> Option<bool> {
        let known = cfg!(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "freebsd"
        ));
        match ASSERT_FAILS.iter().any(|f| self.names.contains(*f)) {
            true => Some(true),
            false => known.then_some(false),
        }
    }

    /// One answer for a piece of several C files, from each file's.
    pub fn merged(files: Vec<InBuild>) -> InBuild {
        let mut out = InBuild::default();
        for file in files {
            out.names.extend(file.names);
            out.helpers.extend(file.helpers);
            for (name, head) in file.functions {
                out.functions.entry(name).or_insert(head);
            }
            for (name, head) in file.declared {
                out.declared.entry(name).or_insert(head);
            }
            out.macros.extend(file.macros);
            out.files.extend(file.files);
            out.asserting.extend(file.asserting);
        }
        out.helpers.sort();
        out.helpers.dedup();
        out
    }
}
