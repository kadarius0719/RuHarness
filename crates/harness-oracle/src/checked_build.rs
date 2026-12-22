//! The test program linked with the C and no Rust, built with the memory
//! checker, held to the same test program built without it.
//!
//! The judge's checks with the memory checker say something of a piece's
//! Rust only as long as the C they are built from is the program that Rust
//! replaces. C can know that it is built with the checker and do something
//! else then ([`harness_core::memory_checker`]): zstd puts spare bytes
//! around its working memory, and the run of 2026-12-21 paid for three Rust
//! answers no judge could accept. So:
//!
//! - a test program is accepted only when it ends and prints the same in
//!   both builds ([`held_to_plain`], the last word of the `sanitizers`
//!   check);
//! - when a check with the checker fails at judging, the C is asked before
//!   the Rust is blamed ([`not_the_rust`]).

use crate::confine::{Confinement, Extras};
use crate::diff_lines;
use crate::exec::RunFailure;
use crate::repeat::Run;
use crate::sanitizers_rust::End;
use harness_core::error::Error;
use harness_core::memory_checker::{self, Switches};
use harness_core::verdict::{Check, CHECKED_DIFFERS_LEAD_IN};
use harness_core::{Facts, TargetContext, Unit};
use std::path::{Path, PathBuf};

/// Said after a pass whose runs matched only with the stand-in for signals
/// silent.
const SIGNALS_NOT_COMPARED: &str =
    "it prints the same as without the memory checker, its signals apart, which the C handles \
     differently there";

/// Where the test program linked with the C differs between its plain run
/// and its run with the memory checker: each differing stream with its
/// line, or how the two ended, both sides on a line of their own; `None`
/// when it does not.
pub(crate) fn difference(plain: &End, checked: &End) -> Option<String> {
    let sides = |plain: &str, checked: &str| {
        format!("\nplain: {plain}\nwith the memory checker: {checked}")
    };
    if let (End::Clean(p), End::Clean(c)) = (plain, checked) {
        let parts: Vec<String> = [
            ("stdout", &p.stdout, &c.stdout),
            ("stderr", &p.stderr, &c.stderr),
        ]
        .into_iter()
        .filter_map(|(stream, a, b)| {
            let d = diff_lines::difference(a, b)?;
            Some(format!("{stream} {}{}", d.at, sides(&d.a, &d.b)))
        })
        .collect();
        return (!parts.is_empty()).then(|| parts.join("\n"));
    }
    (!plain.same_as(checked)).then(|| {
        format!(
            "the run ends differently{}",
            sides(&plain.words(), &checked.words())
        )
    })
}

/// The two builds of the test program linked with the C alone.
pub(crate) struct Builds<'a> {
    /// How they are run.
    pub confined: &'a Confinement<'a>,
    /// Built without the checker.
    pub plain: &'a Path,
    /// Built with it.
    pub checked: &'a Path,
    /// The test program is built with the stand-in for signals.
    pub signals: bool,
}

/// What the C does otherwise under the checker.
enum Differs {
    /// Nothing.
    Not,
    /// Only what it does with signals.
    InSignals,
    /// This.
    So(String),
}

/// Compare the two builds' runs. C that leaves its signal handling out
/// under the checker (zstd does) prints otherwise for that alone, which the
/// judge copes with ([`crate::sanitizers_rust::ask_again_silent`]): both are
/// then run once more with the stand-in silent.
fn differs(builds: &Builds<'_>, plain: &End, checked: &End) -> Result<Differs, Error> {
    let Some(words) = difference(plain, checked) else {
        return Ok(Differs::Not);
    };
    if builds.signals && matches!((plain, checked), (End::Clean(_), End::Clean(_))) {
        let (name, value) = crate::signals::OFF;
        let mut env: Vec<(&str, &std::ffi::OsStr)> = vec![(name, std::ffi::OsStr::new(value))];
        let silent = |bin: &Path, env: &[(&str, &std::ffi::OsStr)]| -> Result<End, Error> {
            let extras = Extras { env, collect: None };
            let (run, _) = builds.confined.run_driver_with(bin, &[], &extras)?;
            Ok(End::of(&run))
        };
        let plain = silent(builds.plain, &env)?;
        env.extend(
            (crate::sanitizers_rust::ENV.iter()).map(|(k, v)| (*k, std::ffi::OsStr::new(*v))),
        );
        if difference(&plain, &silent(builds.checked, &env)?).is_none() {
            return Ok(Differs::InSignals);
        }
    }
    Ok(Differs::So(words))
}

/// The `sanitizers` check `check` of a test program, whose run was `run`,
/// held to `plain`, the same test program's run without the checker: red
/// where the two differ. A sanitizer's report, a run stopped at the time
/// limit and a result that varies keep their own words.
pub(crate) fn held_to_plain(
    check: Check,
    run: &Run,
    plain: &End,
    builds: &Builds<'_>,
) -> Result<Check, Error> {
    let own_words = harness_core::verdict::says_test_varies(&check.detail)
        || match run {
            Ok(_) => false,
            Err(RunFailure::Exited { stderr, .. }) => crate::sanitizer_words::reported(stderr),
            Err(_) => true,
        };
    if own_words {
        return Ok(check);
    }
    Ok(match differs(builds, plain, &End::of(run))? {
        Differs::Not if check.passed => Check {
            detail: format!("{}, and prints the same as without them", check.detail),
            ..check
        },
        Differs::Not => check,
        Differs::InSignals => Check {
            detail: format!("{}; {SIGNALS_NOT_COMPARED}", check.detail),
            ..check
        },
        Differs::So(words) => Check {
            detail: match check.passed {
                true => format!("{CHECKED_DIFFERS_LEAD_IN}{words}"),
                false => format!("{CHECKED_DIFFERS_LEAD_IN}{words}\n{}", check.detail),
            },
            passed: false,
            ..check
        },
    })
}

/// What a verdict's checks with the memory checker saw of the C alone.
pub(crate) struct Seen<'a> {
    /// The `sanitizers` check: this piece still C, the others as they stand.
    pub check: &'a Check,
    /// How that run ended.
    pub checked: &'a End,
    /// How the same test program ended without the checker.
    pub plain: &'a End,
}

/// Whose doing a failure with the memory checker on is, when it is not the
/// judged Rust's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// Another piece's Rust, linked beside C built with the checker.
    OtherRust,
    /// The test program: it prints what such a build changes.
    TestProgram,
    /// The test program or the C, changed since the test program was
    /// accepted.
    Changed,
}

/// After a failed check with the memory checker on: whether the C, with no
/// Rust of this piece, already fails or prints otherwise there. `None` when
/// it does not, and the Rust is what the failure is about. Else the refusal
/// that says whose doing it is and what to do; it asks no model, and is no
/// verdict.
///
/// `every_piece_as_c` builds and runs the test program with the checker and
/// every other piece as its C, as it was when the test program was
/// accepted (with the program it built); `None` when no other piece is
/// linked as Rust, so that run is the one `seen` holds.
pub(crate) fn not_the_rust(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    seen: &Seen<'_>,
    builds: &Builds<'_>,
    every_piece_as_c: &dyn Fn() -> Result<Option<(Check, End, PathBuf)>, Error>,
) -> Result<Option<Error>, Error> {
    // A test program that does not give one result has words of its own.
    if harness_core::verdict::says_test_varies(&seen.check.detail) {
        return Ok(None);
    }
    let what = if seen.check.passed {
        match differs(builds, seen.plain, seen.checked)? {
            Differs::Not | Differs::InSignals => return Ok(None),
            Differs::So(words) => words,
        }
    } else {
        seen.check.detail.clone()
    };
    // Does what was seen go away with every other piece's Rust?
    let goes_away = match every_piece_as_c()? {
        Some((check, end, checked)) if check.passed && seen.check.passed => {
            let builds = Builds {
                checked: &checked,
                ..*builds
            };
            !matches!(differs(&builds, seen.plain, &end)?, Differs::So(_))
        }
        Some((check, ..)) => check.passed,
        None => false,
    };
    let whose = match (goes_away, seen.check.passed) {
        (true, _) => Whose::OtherRust,
        (false, true) => Whose::TestProgram,
        (false, false) => Whose::Changed,
    };
    Ok(Some(Error::NotJudged {
        unit: unit.id.clone(),
        words: words(target, facts, unit, whose, &what)?,
    }))
}

/// The refusal, in plain words.
fn words(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    whose: Whose,
    what: &str,
) -> Result<String, Error> {
    let id = &unit.id;
    let command = |c: &str| harness_core::runtime_view::command_line(c, target.tool.as_deref());
    let measure = command(&format!("gen-driver {id} --measure-again"));
    let ledger = harness_core::ledger::Ledger::of(target);
    let notice = match harness_core::deps::plan_for(&ledger, unit)? {
        Some(plan) => memory_checker::notice(target, facts, &plan),
        None => memory_checker::notice_of_unit(target, facts, unit),
    }
    .filter(|n| !n.another_only);
    let switches = Switches::of(&target.config).map_err(Error::InvalidPlan)?;
    let setting = (notice.as_ref())
        .filter(|_| switches.is_empty())
        .and_then(memory_checker::Notice::setting_line)
        .map(|line| {
            format!(
                "The C seems to offer a switch against that: add {line} under [oracle] in {} \
                 (`{}` says where it was read, and what it costs)",
                memory_checker::config_rel(target),
                command("plan")
            )
        });
    let mut said = match whose {
        Whose::OtherRust => {
            let mut said = format!(
                "{id}'s Rust was not judged, and nothing is said against it. With the memory \
                 checker on, and this piece still C, its test program fails already: {what}\nWith \
                 every other piece as its C too it does not. So the cause is the Rust of another \
                 piece meeting C that does something else when it is built with the memory \
                 checker; no model can repair that."
            );
            if let Some(notice) = &notice {
                said.push_str(&format!(
                    " The C names the checker in {}.",
                    notice.places_words()
                ));
            }
            match (&setting, switches.is_empty()) {
                (Some(line), _) => said.push_str(&format!(" {line}.")),
                (None, false) => said.push_str(&format!(
                    " The builds with the memory checker are given {} already; `{}` says what \
                     else the C names.",
                    switches.words(),
                    command("plan")
                )),
                (None, true) => said.push_str(&format!(
                    " Nothing in the C seems to offer a switch against it. A switch you know of \
                     goes under [oracle] in {} as {} = [\"NAME\"].",
                    memory_checker::config_rel(target),
                    memory_checker::SETTING
                )),
            }
            return Ok(said);
        }
        Whose::TestProgram => format!(
            "{id}'s Rust was not judged, and nothing is said against it. Its test program prints \
             something else when the C is built with the memory checker, with no Rust linked at \
             all: {what}\nNo Rust can match both, so the test program is what must change: run \
             `{measure}`, which measures it by this rule and says what to do next."
        ),
        Whose::Changed => format!(
            "{id}'s Rust was not judged, and nothing is said against it. With the memory checker \
             on, its test program fails with every piece as C, so with no Rust at all: {what}\nIt \
             did not when it was accepted: the test program or the C changed since. Run \
             `{measure}`."
        ),
    };
    if let Some(line) = setting {
        said.push_str(&format!(
            " Or, when the C is what does something else there: {}{}.",
            line[..1].to_lowercase(),
            &line[1..]
        ));
    }
    Ok(said)
}
