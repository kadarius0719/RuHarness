//! `harness build --to <folder>` (docs/SCHEMAS.md "`harness build --to`",
//! docs/topics/own-tests.md): the all-C program and the program as it
//! stands, built as the real-inputs check builds them, and every Rust
//! piece's static library, written into a folder of the person's so they
//! can run their project's own tests on both. It compiles and links only;
//! it changes nothing in the project or its ledger but its own scratch
//! folder.

use crate::{lock_ledger, out, report, require_sandbox, TargetArg};
use anyhow::{bail, Result};
use harness_core::build_to as bt;
use harness_core::ledger::Ledger;
use harness_oracle::{BuildToOutcome, BuildToRequest};
use serde::Serialize;
use std::path::Path;

/// `harness build --to <folder>`.
pub(crate) fn cmd_build(target: TargetArg, to: &Path, allow_unsandboxed: bool) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness build")?;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let built = {
        let _lock = lock_ledger(&ledger, "build")?;
        match harness_oracle::build_to(&ctx, &BuildToRequest { to }, &mut Progress)? {
            BuildToOutcome::Refused(why) => bail!("build: {why}"),
            BuildToOutcome::Written(built) => built,
        }
    };
    // Read as `verify --made-elsewhere` and `verify --behind` read them,
    // among the pieces in Rust in this build.
    let in_rust = |id: &str| built.in_rust.iter().any(|u| u == id);
    let linked = std::cell::RefCell::new(Vec::new());
    let (_, elsewhere) = crate::pieces_where(&target, |_, unit, r| {
        linked.borrow_mut().extend(
            r.linked_words()
                .filter(|_| in_rust(&unit.id))
                .map(|words| (unit.id.clone(), words)),
        );
        r.made_elsewhere
    })?;
    // No check of these here can count: they say so, not to check them.
    let linked = linked.into_inner();
    let (_, behind) = crate::pieces_where(&target, harness_core::status::needs_recheck)?;
    // Whose newest check ended with no verdict, or whose test program's own
    // check does not count or could not say how strong it is: said, never a
    // refusal.
    let attention = std::cell::RefCell::new(Vec::new());
    crate::pieces_where(&target, |_, unit, r| {
        if let Some(words) = r
            .attention(ctx.tool.as_deref())
            .filter(|_| in_rust(&unit.id))
        {
            attention.borrow_mut().push((unit.id.clone(), words));
        }
        false
    })?;
    let attention = attention.into_inner();
    let elsewhere: Vec<String> = elsewhere.into_iter().filter(|u| in_rust(u)).collect();
    let behind: Vec<String> = behind.into_iter().filter(|u| in_rust(u)).collect();
    // Those no re-check is made of now, with what each waits for instead.
    let mut waiting = crate::behind::read(&target)?;
    waiting.passed_over.retain(|(unit, _)| in_rust(unit));
    let waits = |id: &str| waiting.passed_over.iter().any(|(unit, _)| unit == id);
    let to_check = behind.iter().filter(|u| !waits(u)).count();

    if built.replaced > 0 {
        out(format!(
            "build: removed the {} file{} of the earlier build first",
            built.replaced,
            if built.replaced == 1 { "" } else { "s" }
        ));
    }
    let c = built.c.display().to_string();
    let as_it_stands = built.as_it_stands.display().to_string();
    out(format!("build: the C program: {c}"));
    out(format!(
        "build: {}: {as_it_stands}",
        bt::as_it_stands_words(built.pieces)
    ));
    if built.in_rust.is_empty() {
        out(format!(
            "build: {}",
            if built.fell_back.is_empty() {
                bt::NO_PIECE_IN_RUST
            } else {
                bt::NO_RUST_BUILDS
            }
        ));
    }
    let lib_dir = built
        .dir
        .join(bt::AS_IT_STANDS_DIR)
        .join(bt::LIB_DIR)
        .display()
        .to_string();
    if !built.libraries.is_empty() {
        let n = built.libraries.len();
        out(format!(
            "build: the Rust pieces as libraries, in the order to link them: {lib_dir}/ ({n} \
             file{})",
            if n == 1 { "" } else { "s" }
        ));
        for (i, (unit, file)) in built.libraries.iter().enumerate() {
            out(format!("    {:>2}. {file}  ({unit})", i + 1));
        }
    }
    let here = elsewhere.len().saturating_sub(linked.len());
    for line in bt::recheck_lines(here, to_check, ctx.tool.as_deref()) {
        out(format!("build: {line}"));
    }
    for (_, words) in &linked {
        out(format!("build: {words}"));
    }
    if let Some(line) = waiting.waits_line() {
        out(format!("build: {line}"));
    }
    for (_, why) in &waiting.passed_over {
        out(format!("build:   {why}"));
    }
    for (unit, words) in attention.iter().filter(|(unit, _)| !waits(unit)) {
        out(format!("build: {unit}: {words}"));
    }
    let dir = built.dir.display().to_string();
    report::event(&BuildEvent {
        k: "build",
        dir: &dir,
        name: &built.name,
        c: &c,
        as_it_stands: &as_it_stands,
        pieces: built.pieces.of,
        stay_c: built.pieces.stay_c,
        in_rust: &built.in_rust,
        fell_back: &built.fell_back,
        start_in_rust: built.start_in_rust,
        libraries: built
            .libraries
            .iter()
            .map(|(unit, file)| Library { unit, file })
            .collect(),
        made_elsewhere: &elsewhere,
        behind: &behind,
        attention: crate::behind::Attention::of(&attention),
        files: &built.files,
        replaced: built.replaced,
    });
    out(format!("build: {}", bt::WHAT_NEXT));
    Ok(0)
}

/// Progress: one line per step.
struct Progress;

impl harness_oracle::InputsProgress for Progress {
    fn message(&mut self, text: &str) {
        out(format!("build: {text}"));
    }

    fn runs(&mut self, _: u64, _: u64) {}
}

/// One static library of the `build` event.
#[derive(Serialize)]
struct Library<'a> {
    /// The piece's unit id.
    unit: &'a str,
    /// Its file name in `as-it-stands/lib/`.
    file: &'a str,
}

/// `build`: the folder was written.
#[derive(Serialize)]
struct BuildEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// The folder, absolute.
    dir: &'a str,
    /// The programs' file name.
    name: &'a str,
    /// The all-C program, absolute.
    c: &'a str,
    /// The program as it stands, absolute.
    as_it_stands: &'a str,
    /// How many pieces the program has, as `state status` counts them.
    pieces: usize,
    /// How many more stay C, outside that count; left out when none.
    #[serde(skip_serializing_if = "crate::project::is_zero")]
    stay_c: usize,
    /// The pieces in Rust in the program as it stands, in the plan's order.
    in_rust: &'a [String],
    /// Accepted pieces whose Rust does not build now (their C was used);
    /// none when the program was built by cargo.
    fell_back: &'a [String],
    /// The program as it stands was built by cargo from the start's crate.
    start_in_rust: bool,
    /// The static libraries, in the order to link them.
    libraries: Vec<Library<'a>>,
    /// Pieces in Rust last checked elsewhere.
    made_elsewhere: &'a [String],
    /// Pieces in Rust not yet checked on the program as it stands.
    behind: &'a [String],
    /// Pieces in Rust whose test program's own check does not count today.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attention: Vec<crate::behind::Attention<'a>>,
    /// Every file written, relative to the folder (the marker aside).
    files: &'a [String],
    /// How many files of an earlier run were removed first.
    replaced: usize,
}
