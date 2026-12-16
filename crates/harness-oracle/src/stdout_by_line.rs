//! The harness-owned C linked into every build of a unit's test program
//! (the driver): before `main` runs it sets stdout to line-buffered.
//!
//! Captured through a pipe, a C program's stdout is held back in blocks of
//! 4,096 bytes: a test program that hangs or crashes had printed more than
//! ever arrived, and a time-out's evidence ("ending: …") was up to a block
//! before the place where it stopped. Line by line, every complete line it
//! printed has arrived (`RunFailure::TimedOut`'s words say so).
//!
//! What a run prints is the same bytes either way: only when they are
//! written changes. The file defines no external symbol (its one function
//! is `static`), so it cannot trip the driver's shape rules, which look at
//! the driver's own object and source, never at this one. A build of the
//! project's own program (`whole-program`, `features`, real inputs, perf,
//! `harness build`, `harness export`) never gets it.
//!
//! Written into each build's own scratch folder, never into the project or
//! the ledger, and compiled with that build's compiler and the test
//! program's arguments and flags.

use harness_core::error::Error;
use std::path::{Path, PathBuf};

/// The file's text.
pub(crate) const SOURCE: &str = include_str!("stdout_by_line/ruharness_stdout_by_line.c");

/// Its name in a build's scratch folder.
pub(crate) const FILE_NAME: &str = "ruharness_stdout_by_line.c";

/// Write [`SOURCE`] into `dir` (a build's own scratch folder) as
/// [`FILE_NAME`]; its path.
pub(crate) fn write_into(dir: &Path) -> Result<PathBuf, Error> {
    let path = dir.join(FILE_NAME);
    std::fs::write(&path, SOURCE).map_err(|e| Error::io(&path, e))?;
    Ok(path)
}
