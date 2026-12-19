//! `harness demo`: a newcomer's first minute. A small made-up C program
//! ([`crate::demo_program`]) is written into a new folder and moved to Rust
//! by the tool's own steps — scan, plan, the first piece's test program and
//! Rust, `harness run` for the rest, the check on many real inputs, the
//! export — with no model: every answer was written beforehand, and the
//! first Rust of the first piece is wrong on purpose, so the judge's "no"
//! and the repair turn after it are seen for real.
//!
//! Who answers is the demo's own provider
//! ([`harness_llm::providers::written_beforehand`]), reached only through
//! [`resolve`] while this command runs: every record names it (`demo`,
//! model `written-beforehand`), and any other command asking for `demo`
//! by name is refused by [`harness_llm::providers::resolve`].
//!
//! Every line the demo says starts `demo:`; the steps' own lines come
//! between them as they are. What the demo says about the judge is read
//! from the records the steps wrote, never made up.

use crate::demo_program as program;
use crate::{out, TargetArg};
use anyhow::{anyhow, Context, Result};
use harness_core::attempts::{self, AttemptRecord};
use harness_core::ledger::Ledger;
use harness_llm::providers::{self, ResolvedProvider, DEMO_MODEL, DEMO_PROFILE};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

/// Where the demo writes when no `--to` is given.
const DEFAULT_DIR: &str = "./harness-demo";

/// How many steps the demo goes through.
const STEPS: usize = 5;

/// Set once `harness demo` has started: only then does [`resolve`] hand
/// out the demo's provider.
static RUNNING: OnceLock<()> = OnceLock::new();

/// `harness demo` is what this process runs. Its steps leave out the lines
/// that tell a person what to type next: the demo does it itself.
pub(crate) fn running() -> bool {
    RUNNING.get().is_some()
}

/// An empty line between the demo's steps, for a person's eyes only.
fn gap() {
    crate::report::human_line(String::new());
}

/// Which step asks the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asks {
    /// A piece's test program (`gen-driver`).
    TestProgram,
    /// A piece's Rust (`migrate`).
    Rust,
}

/// The provider `name` for `unit`'s step: the demo's own while `harness
/// demo` runs and `name` is `demo`; otherwise what
/// [`providers::resolve`] says (which refuses `demo`).
pub(crate) fn resolve(
    name: &str,
    traces: &Path,
    unit: &str,
    asks: Asks,
) -> Result<ResolvedProvider, harness_core::Error> {
    if name != DEMO_PROFILE || RUNNING.get().is_none() {
        return providers::resolve(name, traces);
    }
    let replies: Vec<String> = match asks {
        Asks::TestProgram => program::driver(unit)
            .map(program::driver_reply)
            .into_iter()
            .collect(),
        Asks::Rust => {
            let wrong = (unit == program::WRONG_FIRST)
                .then(|| program::rust(unit, true))
                .flatten();
            wrong
                .into_iter()
                .chain(program::rust(unit, false))
                .map(program::rust_reply)
                .collect()
        }
    };
    Ok(providers::written_beforehand(replies))
}

/// A step that did not end as the demo expects: which, and its error.
struct Failed {
    step: usize,
    error: anyhow::Error,
}

/// `harness demo`.
pub(crate) fn cmd_demo(to: Option<PathBuf>) -> Result<u8> {
    let started = Instant::now();
    let dir = to.unwrap_or_else(|| PathBuf::from(DEFAULT_DIR));
    let rust_dir = rust_folder(&dir)?;
    for there in [&dir, &rust_dir] {
        if std::fs::symlink_metadata(there).is_ok() {
            anyhow::bail!(
                "{} is there already: the demo writes only into new folders, never into or over \
                 one that exists. Look at it, delete it yourself, or give the demo another \
                 folder: `harness demo --to <folder>`",
                there.display()
            );
        }
    }
    if harness_oracle::sandbox_mode() == "none" {
        anyhow::bail!(
            "no sandbox is available on this computer, and the demo builds and runs code only \
             inside one; run `harness doctor`: it checks this computer"
        );
    }
    std::fs::create_dir(&dir).with_context(|| format!("making the folder {}", dir.display()))?;
    let _ = RUNNING.set(());
    out(
        "demo: no model is asked here. The test programs and the Rust below were written \
         beforehand;"
            .into(),
    );
    out("demo: the judge does not know that, and checks them as it checks a model's.".into());
    // What the demo writes there is its own: trusted for this process, and
    // recorded as made on this computer when it ends (as any first command
    // in a new folder).
    harness_core::adopt::note_created_here(&dir);
    harness_core::runtime_view::set_hint_target(&dir);
    let target = TargetArg {
        target: dir.clone(),
        tool: None,
    };
    let went = steps(&dir, &rust_dir, &target);
    crate::record_made_here(&dir);
    match went {
        Ok(()) => {
            gap();
            out(format!(
                "demo: done in {}. The Rust program is in {}: `cargo build --release` there \
                 builds it.",
                crate::run::spoken(started.elapsed()),
                rust_dir.display()
            ));
            out(
                "demo: what you saw: a wrong answer caught, a right one accepted, the program \
                 whole at every step."
                    .into(),
            );
            out(
                "demo: next, your own C program: `cd` to its folder and run `harness-tui`, or \
                 read docs/FIRST-HOUR.md"
                    .into(),
            );
            Ok(0)
        }
        Err(Failed { step, error }) => {
            gap();
            out(format!(
                "demo: step {step} of {STEPS} did not end as the demo expects (its error is \
                 below)"
            ));
            out("demo: run `harness doctor`: it checks this computer".into());
            out(format!(
                "demo: the folder is left as it is, for you to look at: {}",
                dir.display()
            ));
            Err(error)
        }
    }
}

/// `<dir>-rust`, beside `dir`: where the program is written.
fn rust_folder(dir: &Path) -> Result<PathBuf> {
    let name = dir.file_name().filter(|n| !n.is_empty()).ok_or_else(|| {
        anyhow!(
            "{} names no folder of its own: give the demo a new one: `harness demo --to \
                 <folder>`",
            dir.display()
        )
    })?;
    let mut rust = name.to_os_string();
    rust.push("-rust");
    Ok(dir.with_file_name(rust))
}

/// A step's command, held to the demo's expectation: it ended with 0.
fn ok(what: &str, ended: Result<u8>) -> Result<()> {
    match ended? {
        0 => Ok(()),
        code => Err(anyhow!(
            "{what} ended with status {code} (its own lines above say why)"
        )),
    }
}

/// The five steps, each said first.
fn steps(dir: &Path, rust_dir: &Path, target: &TargetArg) -> std::result::Result<(), Failed> {
    let at = |step: usize| move |error: anyhow::Error| Failed { step, error };
    let say = |step: usize, words: String| {
        gap();
        out(format!("demo: step {step} of {STEPS}: {words}"));
    };
    let demo = || Some(DEMO_PROFILE.to_string());
    let model = || Some(DEMO_MODEL.to_string());
    let first = program::WRONG_FIRST;

    say(
        1,
        format!(
            "a small C program (4 C files and their headers) is written to {}, read, and cut \
             into pieces",
            dir.display()
        ),
    );
    (|| {
        for (rel, text) in program::FILES {
            let path = dir.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        }
        ok("harness scan", crate::cmd_scan(target.clone()))?;
        ok("harness plan", crate::cmd_plan(target.clone()))
    })()
    .map_err(at(1))?;

    say(
        2,
        format!("the first piece, {first}: its test program, checked against the C"),
    );
    (|| {
        ok(
            "harness gen-driver",
            crate::gen_driver::cmd_gen_driver(crate::gen_driver::GenDriverArgs {
                unit: first.into(),
                target: target.clone(),
                provider: demo(),
                model: model(),
                promote: false,
                allow_unsandboxed: false,
                retry: false,
                attempt: None,
                requester: None,
                answer: None,
                answer_key: None,
                answer_bytes: None,
            }),
        )?;
        out(format!("demo: {}", planted_line(target, first)?));
        Ok(())
    })()
    .map_err(at(2))?;

    say(
        3,
        format!(
            "{first} in Rust. The first answer is WRONG on purpose ({}); the second is right",
            program::WRONG_WORDS
        ),
    );
    (|| {
        ok(
            "harness migrate",
            crate::cmd_migrate(crate::MigrateArgs {
                unit: first.into(),
                target: target.clone(),
                provider: demo(),
                model: model(),
                promote: false,
                no_promote: false,
                allow_unsandboxed: false,
                retry: false,
                attempt: None,
                steer: None,
                from: None,
                steer_speed: false,
                steer_worth_knowing: false,
                requester: None,
                answer: None,
                answer_key: None,
                answer_bytes: None,
            }),
        )?;
        let ledger = Ledger::of(&target.load()?);
        let record = only_try(&ledger, first)?;
        let said = judge_said_no(&ledger, &record)?;
        out(format!("demo: turn 1, the judge said no: {said}"));
        out(
            "demo: turn 2: the judge's words went back to the writer, and its second answer \
             passed every check"
                .into(),
        );
        accepted(target, &[first])?;
        out(format!("demo: {first} is in Rust and accepted"));
        Ok(())
    })()
    .map_err(at(3))?;

    say(
        4,
        "the other pieces, then the one that holds main, with `harness run`".into(),
    );
    (|| {
        ok(
            "harness run",
            crate::run::cmd_run(crate::run::RunArgs {
                target: target.clone(),
                provider: demo(),
                model: model(),
                allow_unsandboxed: false,
                list: false,
                to: None,
                name: None,
                then_finish: false,
            }),
        )?;
        accepted(target, &program::PIECES)
    })()
    .map_err(at(4))?;

    say(
        5,
        "the whole program, C against Rust, on real inputs; then written out".into(),
    );
    (|| {
        ok(
            "harness inputs check",
            crate::inputs::cmd_check(target.clone(), false, None),
        )?;
        ok(
            "harness export",
            crate::export::cmd_export(target.clone(), Some(rust_dir), Some(program::NAME), false),
        )?;
        let manifest = rust_dir.join("Cargo.toml");
        if !manifest.is_file() {
            anyhow::bail!("the export wrote no {}", manifest.display());
        }
        Ok(())
    })()
    .map_err(at(5))
}

/// "its test program caught N of M bugs …", from the test program's
/// record (`driver-validation.json`).
fn planted_line(target: &TargetArg, unit: &str) -> Result<String> {
    let ledger = Ledger::of(&target.load()?);
    let record =
        harness_core::driver::DriverValidation::load(&ledger.driver_validation_path(unit))?;
    let m = record
        .mutation
        .ok_or_else(|| anyhow!("{unit}'s test program has no record of planted bugs"))?;
    Ok(format!(
        "its test program caught {} of the {} bugs the judge planted in the C (one small change \
         each): it can tell a right Rust from a wrong one",
        m.killed, m.compiled
    ))
}

/// The one try of `unit`'s Rust, held to what the demo expects of it: two
/// turns, the first not green, the try green.
fn only_try(ledger: &Ledger, unit: &str) -> Result<AttemptRecord> {
    let records = attempts::load_unit_attempts(ledger, unit)?;
    let [record] = records.as_slice() else {
        anyhow::bail!("{unit} has {} tries of its Rust, not one", records.len());
    };
    let results: Vec<&str> = record.turns.iter().map(|t| t.result.as_str()).collect();
    if record.outcome != "green" || results.len() != 2 || results[0] == "green" {
        anyhow::bail!(
            "{unit}'s try ended {} after turns {:?}, not a no then a yes",
            record.outcome,
            results
        );
    }
    Ok(record.clone())
}

/// What the judge said of turn 1, in one line: read from the question
/// turn 2 put to the writer, as recorded beside the try — the failed
/// checks by their names on screen, and the first line where the C's and
/// the Rust's outputs part.
fn judge_said_no(ledger: &Ledger, record: &AttemptRecord) -> Result<String> {
    let key = &record.turns[1].request_key;
    let dir = harness_core::waiting::traces_dir(ledger, record);
    let (request, _) = harness_core::traces::load_recorded(&dir.join(&record.id), key)
        .or_else(|_| harness_core::traces::load_recorded(&dir, key))
        .context("the question of turn 2 is not recorded")?;
    said_no_words(&request.user)
        .ok_or_else(|| anyhow!("the judge's words for turn 1 are not in its record"))
}

/// [`judge_said_no`] on the text of the repair question: its
/// `[EVIDENCE]` section, the judge's own.
fn said_no_words(question: &str) -> Option<String> {
    let end = question.rfind("\n[HISTORY]\n")?;
    let start = question[..end].rfind("[EVIDENCE]\n")? + "[EVIDENCE]\n".len();
    let evidence = &question[start..end];
    let mut failed: Vec<String> = Vec::new();
    for name in evidence
        .lines()
        .filter_map(|l| l.strip_prefix("check `")?.strip_suffix("` failed:"))
    {
        // Two checks may share their words on screen ("whole program").
        let words = format!(
            "\u{201c}{}\u{201d}",
            harness_core::verdict::check_words(name)
        );
        if !failed.contains(&words) {
            failed.push(words);
        }
    }
    if failed.is_empty() {
        return None;
    }
    let checks = format!(
        "{} failed",
        harness_core::text::safe_line(&failed.join(", "))
    );
    let lines: Vec<&str> = evidence.lines().collect();
    let Some(at) = lines.iter().position(|l| l.starts_with("| line ")) else {
        return Some(checks);
    };
    let field = |prefix: &str| {
        lines
            .get(at + 1..)?
            .iter()
            .find_map(|l| l.strip_prefix(prefix))
            .map(|v| cut(v.trim_end()))
    };
    let (Some(c), Some(rust)) = (field("|   expected: "), field("|   actual:   ")) else {
        return Some(checks);
    };
    let line_no = lines[at]
        .strip_prefix("| line ")
        .and_then(|rest| rest.split([',', ' ']).next())
        .unwrap_or("?");
    let differ = evidence
        .split_once(" line(s) differ")
        .and_then(|(before, _)| before.rsplit('(').next())
        .map(|n| format!(" ({n} lines differ)"))
        .unwrap_or_default();
    Some(format!(
        "{checks}: on line {line_no} of the test program's output the C printed \u{201c}{c}\u{201d}, \
         the Rust \u{201c}{rust}\u{201d}{differ}"
    ))
}

/// One line of output, made safe and cut to a readable length.
fn cut(text: &str) -> String {
    let safe = harness_core::text::safe_line(text);
    let short: String = safe.chars().take(80).collect();
    if short.len() < safe.len() {
        format!("{short}…")
    } else {
        short
    }
}

/// Every one of `units` is in Rust and accepted, by the plan.
fn accepted(target: &TargetArg, units: &[&str]) -> Result<()> {
    let ctx = target.load()?;
    let plan = harness_core::Plan::load(&Ledger::of(&ctx).plan_path())?;
    for id in units {
        let status = plan.unit(id)?.status;
        if !matches!(
            status,
            harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
        ) {
            anyhow::bail!("{id} is not in Rust and accepted");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_judges_words_are_read_from_the_evidence() {
        let question = "[CURRENT RUST]\n[EVIDENCE]\nnot this\n[HISTORY]\nx\n[FAILURE CLASS]\n\
                        oracle\n\n[EVIDENCE]\ncheck `differential-driver` failed:\n| outputs \
                        differ\ndifferential driver output, expected = the C unit, actual = your \
                        Rust (602 line(s) differ, first 3 shown):\n| line 1, under: case \
                        mix(-300) ret=-9293\n|   expected: case mix(-300) ret=-9293\n|   \
                        actual:   case mix(-300) ret=-9292\n\n[HISTORY]\n1. translate -> \
                        oracle\n";
        assert_eq!(
            said_no_words(question).unwrap(),
            "\u{201c}same outputs as C\u{201d} failed: on line 1 of the test program's output \
             the C printed \u{201c}case mix(-300) ret=-9293\u{201d}, the Rust \u{201c}case \
             mix(-300) ret=-9292\u{201d} (602 lines differ)"
        );
        assert_eq!(said_no_words("[EVIDENCE]\nnothing\n[HISTORY]\n"), None);
    }

    #[test]
    fn the_rust_folder_is_beside_the_demos() {
        assert_eq!(
            rust_folder(Path::new("./harness-demo")).unwrap(),
            Path::new("./harness-demo-rust")
        );
        assert_eq!(
            rust_folder(Path::new("/a/b")).unwrap(),
            Path::new("/a/b-rust")
        );
        assert!(rust_folder(Path::new("/")).is_err());
    }
}
