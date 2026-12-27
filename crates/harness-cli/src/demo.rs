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
use crate::{report, TargetArg};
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
    if report::mode() == report::Mode::Human {
        report::shown(String::new());
    }
}

/// One of the demo's own lines: always shown, even while the steps' own
/// lines are held back.
fn tell(text: String) {
    report::shown(format!("demo: {text}"));
}

/// A line under the step it belongs to.
fn tell_under(text: String) {
    tell(format!("  {text}"));
}

/// A folder as the person typed it, quoted for the shell only when needed.
fn typed(path: &Path) -> String {
    report::shell_quote(&path.to_string_lossy())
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
pub(crate) fn cmd_demo(to: Option<PathBuf>, all: bool) -> Result<u8> {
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
    // The story fits one screen: the steps' own lines are held back (a
    // person's terminal only), and printed only for a step that fails.
    if !all {
        report::hold();
    }
    tell("no model is asked here. The test programs and the Rust were written beforehand;".into());
    tell("the judge does not know that, and checks them as it checks a model's.".into());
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
            report::take_held();
            gap();
            for line in done_lines(&crate::run::spoken(started.elapsed()), &typed(&dir), all) {
                tell(line);
            }
            Ok(0)
        }
        Err(Failed { step, error }) => {
            gap();
            for line in failure_lines(step, report::take_held(), &typed(&dir)) {
                report::shown(line);
            }
            Err(error)
        }
    }
}

/// The demo's closing lines, after `done in <took>`; the way to every
/// line only when they were not all shown.
fn done_lines(took: &str, dir: &str, all: bool) -> Vec<String> {
    let mut lines = vec![format!(
        "done in {took}. What you saw: a wrong answer caught, a right one accepted, the \
         program whole at every step."
    )];
    if !all {
        lines.push(
            "every line the steps printed: `harness demo --all --to <another folder>`".into(),
        );
    }
    lines.push(format!(
        "this one in the cockpit: `harness-tui --target {dir}`"
    ));
    lines.push(
        "next, your own C program: `cd` to its folder and run `harness-tui`, or read \
         docs/FIRST-HOUR.md"
            .into(),
    );
    lines
}

/// What is said when step `step` failed: the lines it printed (held back
/// until now), then which step, the check-up, and the folder kept.
fn failure_lines(step: usize, held: Vec<String>, dir: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if !held.is_empty() {
        lines.push("demo: what the step printed:".to_string());
        lines.extend(held);
    }
    lines.push(format!(
        "demo: step {step} of {STEPS} did not end as the demo expects (its error is below)"
    ));
    lines.push("demo: run `harness doctor`: it checks this computer".into());
    lines.push(format!(
        "demo: the folder is left as it is, for you to look at: {dir}"
    ));
    lines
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
    // A step begins: what the last one printed (it ended as expected) is
    // not needed any more.
    let say = |step: usize, words: String| {
        report::take_held();
        gap();
        tell(format!("step {step} of {STEPS}: {words}"));
    };
    let demo = || Some(DEMO_PROFILE.to_string());
    let model = || Some(DEMO_MODEL.to_string());
    let first = program::WRONG_FIRST;

    say(
        1,
        format!(
            "a small C program (4 C files and their headers) is written to {}, read, and cut \
             into pieces",
            typed(dir)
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
        ok("harness plan", crate::cmd_plan(target.clone(), None))?;
        tell_under(pieces_line(target)?);
        Ok(())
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
        tell_under(planted_line(target, first)?);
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
        tell_under(format!("turn 1, the judge said no: {said}"));
        tell_under(
            "turn 2: the judge's words went back to the writer, and its second answer passed \
             every check"
                .into(),
        );
        accepted(target, &[first])?;
        tell_under(format!("{first} is in Rust and accepted"));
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
        let report = harness_core::inputs_check::load(&Ledger::of(&target.load()?));
        tell_under(inputs_line(report.as_ref())?);
        ok(
            "harness export",
            crate::export::cmd_export(target.clone(), Some(rust_dir), Some(program::NAME), false),
        )?;
        let manifest = rust_dir.join("Cargo.toml");
        if !manifest.is_file() {
            anyhow::bail!("the export wrote no {}", manifest.display());
        }
        tell_under(format!(
            "written to {}: `cargo build --release` there builds it",
            typed(rust_dir)
        ));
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
    let ruled_out = match m.all_ruled_out().len() {
        0 => String::new(),
        n => format!(", without {n} you ruled out"),
    };
    Ok(format!(
        "it caught {} of the {} bugs the judge planted in the C (one small change each{ruled_out}): \
         it can tell a right Rust from a wrong one",
        m.killed, m.compiled
    ))
}

/// "4 pieces, in the order they move: …", from the plan.
fn pieces_line(target: &TargetArg) -> Result<String> {
    let ctx = target.load()?;
    let plan = harness_core::Plan::load(&Ledger::of(&ctx).plan_path())?;
    let named: Vec<String> = plan
        .execution_order()?
        .iter()
        .map(|u| {
            if u.holds_main() {
                format!("{} (it holds main)", u.id)
            } else {
                u.id.clone()
            }
        })
        .collect();
    Ok(format!(
        "{} pieces, in the order they move: {}",
        named.len(),
        in_words(&named)
    ))
}

/// "a, b, then c".
fn in_words(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}, then {last}", rest.join(", ")),
    }
}

/// "N runs on real inputs: …", from the record the check wrote. One that
/// compared nothing says nothing of the Rust: the demo ends there, as at a
/// difference.
fn inputs_line(report: Option<&harness_core::inputs_check::Report>) -> Result<String> {
    let report = report.ok_or_else(|| anyhow!("the check on real inputs left no record"))?;
    if !report.agrees() {
        anyhow::bail!("the check on real inputs found a difference");
    }
    if let Some(nothing) = harness_core::inputs_check::nothing_compared(report) {
        anyhow::bail!("the check on real inputs compared nothing: {nothing}");
    }
    Ok(format!(
        "{} runs on real inputs: the Rust program and the C program agree on every one{}",
        report.counts.runs,
        if report.counts.skipped_total() > 0 {
            " that could be compared"
        } else {
            ""
        }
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

    /// A step that fails shows what it printed, held back until then,
    /// before the demo says which step it was.
    #[test]
    fn a_failed_step_shows_the_lines_it_printed() {
        let held = vec!["scan: 7 files".to_string(), "plan: refused".to_string()];
        assert_eq!(
            failure_lines(1, held, "./harness-demo"),
            [
                "demo: what the step printed:",
                "scan: 7 files",
                "plan: refused",
                "demo: step 1 of 5 did not end as the demo expects (its error is below)",
                "demo: run `harness doctor`: it checks this computer",
                "demo: the folder is left as it is, for you to look at: ./harness-demo",
            ]
        );
        // With --all the lines were shown as they came: nothing to repeat.
        assert_eq!(
            failure_lines(2, Vec::new(), "x")[0],
            "demo: step 2 of 5 did not end as the demo expects (its error is below)"
        );
    }

    #[test]
    fn the_closing_lines_point_to_every_line_unless_all_were_shown() {
        let short = done_lines("23 s", "./harness-demo", false);
        assert_eq!(short.len(), 4);
        assert!(short[1].contains("harness demo --all"));
        assert_eq!(
            short[2],
            "this one in the cockpit: `harness-tui --target ./harness-demo`"
        );
        let all = done_lines("23 s", "./harness-demo", true);
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|l| !l.contains("--all")));
        assert_eq!(typed(Path::new("my demo")), "'my demo'");
        assert_eq!(typed(Path::new("./harness-demo")), "./harness-demo");
    }

    /// The Rust is said to agree only where a run was compared.
    #[test]
    fn a_check_that_compared_nothing_ends_the_demo() {
        use harness_core::inputs_check::{Counts, Report};
        let of = |identical: u64, skipped: u64, different: u64| {
            let counts = Counts {
                runs: identical + skipped + different,
                identical,
                different,
                skipped: [("c-timed-out".to_string(), skipped)].into(),
                ..Counts::default()
            };
            let report = serde_json::json!({
                "schema": "s", "schema_version": 1, "ran_at": "",
                "programs": {"c": "c", "mixed": "m"}, "pieces": [], "run_timeout_secs": 10,
                "shapes": [], "shapes_left_out": 0, "counts": counts, "differences": []
            });
            let report: Report = serde_json::from_value(report).unwrap();
            inputs_line(Some(&report)).map_err(|e| e.to_string())
        };
        let agree = "runs on real inputs: the Rust program and the C program agree on every one";
        assert_eq!(of(4, 0, 0), Ok(format!("4 {agree}")));
        assert_eq!(of(3, 1, 0), Ok(format!("4 {agree} that could be compared")));
        let nothing = "the check on real inputs compared nothing";
        assert_eq!(
            of(0, 4, 0),
            Err(format!("{nothing}: no run could be compared"))
        );
        assert_eq!(of(0, 0, 0), Err(format!("{nothing}: no run was made")));
        assert_eq!(
            of(3, 0, 1),
            Err("the check on real inputs found a difference".into())
        );
    }

    #[test]
    fn pieces_are_named_in_order() {
        let ids: Vec<String> = ["a", "b", "c (it holds main)"].map(String::from).to_vec();
        assert_eq!(in_words(&ids), "a, b, then c (it holds main)");
        assert_eq!(in_words(&ids[..1]), "a");
    }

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
