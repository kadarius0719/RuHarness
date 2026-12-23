//! `harness gen-driver <UNIT>` — LLM driver generation with C-vs-C
//! self-validation (docs/SCHEMAS.md "M4 additions"; briefing §3.5 step 1).
//!
//! The model writes `driver.c` against the ORIGINAL C; the oracle's
//! `validate_driver` judges every candidate (build, shape, symbols called,
//! determinism, -O0/-O2 equality, sanitizers, mutation adequacy). A green
//! candidate is promoted to `migration/units/<id>/driver.c`, re-validated IN
//! PLACE, and only then recorded as `driver-validation.json`. When the
//! promoted bytes are the ones this run's last green validation judged, the
//! check in place is one build and one run held to that validation (same
//! inputs, same first checks, same output, same object), whose record is
//! then kept; anything different is the full validation in place.

use anyhow::{bail, Context, Result};
use harness_core::did_not_end::Note;
use harness_core::driver::DriverValidation;
use harness_core::found_to_vary::Finding;
use harness_core::ledger::Ledger;
use harness_core::plan::{self as plan_mod, OracleValue};
use harness_core::test_program::{known_to_vary, Now};
use harness_core::{hash, Plan, TargetContext};
use std::path::Path;

use crate::{
    lock_ledger, out, report, require_sandbox, safe_ledger_dir, varies, TargetArg, EXIT_ORACLE_RED,
};

/// Arguments of `harness gen-driver`.
pub struct GenDriverArgs {
    pub unit: String,
    pub target: TargetArg,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub promote: bool,
    pub allow_unsandboxed: bool,
    pub retry: bool,
    pub attempt: Option<String>,
    /// Who asked, when not the pipeline: `chat` (the cockpit's chat,
    /// docs/COCKPIT-WRAPPER-DESIGN.md §9.4).
    pub requester: Option<String>,
    /// The answer to the pending hand-off `answer_key` (`-`: stdin).
    pub answer: Option<std::path::PathBuf>,
    /// The trace key `answer` answers.
    pub answer_key: Option<String>,
    /// The answer's length (required with `--answer=-`).
    pub answer_bytes: Option<u64>,
}

impl GenDriverArgs {
    /// The command line that resumes this run, as a human would type it:
    /// every value shell-quoted and attached (clap reads a separate `-…`
    /// word as a flag), every run flag kept; global flags (`--json`) are not
    /// repeated (a client re-runs the event's `args`).
    pub fn resume_command(&self) -> String {
        let q = report::shell_quote;
        let mut cmd = format!("harness gen-driver {}", q(&self.unit));
        cmd.push_str(&self.target.resume_args());
        if let Some(p) = &self.provider {
            cmd.push_str(&format!(" --provider={}", q(p)));
        }
        if let Some(m) = &self.model {
            cmd.push_str(&format!(" --model={}", q(m)));
        }
        if self.promote {
            cmd.push_str(" --promote");
        }
        if self.allow_unsandboxed {
            cmd.push_str(" --allow-unsandboxed");
        }
        if self.retry {
            cmd.push_str(" --retry");
        }
        if let Some(a) = &self.attempt {
            cmd.push_str(&format!(" --attempt={}", q(a)));
        }
        if let Some(requester) = &self.requester {
            cmd.push_str(&format!(" --requester={}", q(requester)));
        }
        cmd
    }
}

/// A unit's generated driver, root-relative: `<ledger_rel>/units/<id>/driver.c`
/// (the plan's `driver` paths stay root-relative).
fn driver_rel(ledger_rel: &str, unit_id: &str) -> String {
    format!("{ledger_rel}/units/{unit_id}/driver.c")
}

/// The default `[unit.oracle]` table for a unit (shared with `bench init`):
/// the generated driver lives at `<ledger>/units/<id>/driver.c`, written
/// root-relative (`ledger_rel` is `migration`, or a mapped tool's
/// `migration/tools/<id>`).
pub fn default_oracle_entries(
    ledger_rel: &str,
    unit_id: &str,
    files: &[String],
) -> Vec<(&'static str, OracleValue)> {
    vec![
        ("kind", OracleValue::Str("c-abi-differential".into())),
        ("driver", OracleValue::Str(driver_rel(ledger_rel, unit_id))),
        (
            "rust_crate",
            OracleValue::Str(format!("{}_rs", unit_id.replace('-', "_"))),
        ),
        ("replaces", OracleValue::List(files.to_vec())),
    ]
}

pub fn cmd_gen_driver(args: GenDriverArgs) -> Result<u8> {
    let resume = args.resume_command();
    let GenDriverArgs {
        unit: unit_id,
        target,
        provider: provider_flag,
        model: model_flag,
        promote,
        allow_unsandboxed,
        retry,
        attempt,
        requester,
        answer,
        answer_key,
        answer_bytes,
    } = args;
    require_sandbox(allow_unsandboxed, "harness gen-driver")?;
    // `--answer`'s own checks, before the lock and anything written — as
    // migrate's (docs/CHAT-PANE-DESIGN.md §4.3).
    let answer = match (&answer, &answer_key) {
        (Some(file), Some(key)) => Some(crate::read_answer(file, key, answer_bytes)?),
        _ => None,
    };
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, &format!("gen-driver {unit_id}"))?;
    let plan_doc = Plan::load(&ledger.plan_path())?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid; fix it first")?;
    let unit = plan_doc.unit(&unit_id)?;
    crate::unfollowed_names_first(&plan_doc, unit)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    // A piece that stays C needs no test program: refused before any
    // request, as migrate refuses it.
    crate::cannot_move_first(&ctx, &facts, &plan_doc, unit)?;
    crate::parts_are_current(&ctx)?;
    let closure = facts.include_closure(&unit.files);
    if hash::file_set_hash_on_disk(&ctx.root, &closure)? != unit.source_hash {
        return Err(harness_core::Error::Stale {
            subject: format!("unit `{unit_id}`"),
            hint: format!(
                "source changed since planning; run `{}`, then `{}`",
                crate::hint(&ctx, "scan"),
                crate::hint(&ctx, "plan")
            ),
        }
        .into());
    }
    // No test program can call `main`: that piece is judged as the whole
    // program, and its migrate asks for none.
    if unit.holds_main() {
        bail!(harness_core::program::no_test_program_refusal(&unit_id));
    }
    // Where a promoted driver will live; refuse up front (before any model
    // call) when promotion could only ever clobber a human-written driver.
    let dest = ledger.driver_path(&unit_id);
    let dest_rel = driver_rel(&ctx.ledger_rel(), &unit_id);
    if let Some(configured) = unit.oracle_param_str("driver") {
        if configured != dest_rel {
            bail!(
                "unit `{unit_id}` has a driver at `{configured}` (not `{dest_rel}`): generated \
                 drivers never replace a configured driver"
            );
        }
    }
    let validation_path = ledger.driver_validation_path(&unit_id);
    if dest.exists() && !validation_path.exists() {
        if let Some(gone) =
            harness_core::test_program::record_gone(&ledger, &unit_id, ctx.tool.as_deref())
        {
            bail!("`{unit_id}`'s test program: {}", gone.words());
        }
        bail!(
            "unit `{unit_id}` has a driver with no driver-validation.json — a human-written \
             driver, which gen-driver never replaces"
        );
    }

    crate::missed::decisions_must_read(&ledger, &unit_id)?;

    // Stage routing (§13.2): flag > [llm.driver] > [llm].
    let llm = &ctx.config.llm;
    let stage = llm.driver.as_ref();
    let provider_name = provider_flag
        .or_else(|| stage.and_then(|m| m.provider.clone()))
        .unwrap_or_else(|| llm.provider.clone());
    let model = model_flag
        .or_else(|| stage.and_then(|m| m.model.clone()))
        .unwrap_or_else(|| llm.model.clone());
    let max_tokens = stage.and_then(|m| m.max_tokens).unwrap_or(llm.max_tokens);
    let max_repairs = stage.and_then(|m| m.max_repairs).unwrap_or(3);

    // Driver-stage hand-offs/traces never mix with the migrate stage's; a
    // chat-requested attempt's live in `driver-traces/chat/` (as migrate's
    // in `traces/chat/`). An answer or a replay creates no directory.
    let mut components = vec!["units", unit_id.as_str(), "driver-traces"];
    if requester.is_some() {
        components.push(harness_core::attempts::CHAT_TRACES);
    }
    // The folders this run makes for the traces, deepest last: a run that
    // ends at the check before asking removes them again (left empty).
    let made_here: Vec<std::path::PathBuf> = crate::ledger_components(&ctx, &components)
        .iter()
        .scan(ctx.root.clone(), |dir, part| {
            dir.push(part);
            Some(dir.clone())
        })
        .filter(|dir| std::fs::symlink_metadata(dir).is_err())
        .collect();
    let traces = if answer.is_some() || provider_name == "replay" {
        crate::existing_ledger_dir(&ctx, &components).map_err(|e| {
            if answer.is_some() {
                anyhow::Error::new(harness_core::Error::AnswerRefused {
                    why: format!("no hand-off was posed there: {e}"),
                })
            } else {
                e.context(format!(
                    "unit `{unit_id}` has no recorded driver attempt to replay: replay verifies \
                     RECORDED attempts from their traces; it never starts a new attempt"
                ))
            }
        })?
    } else {
        safe_ledger_dir(&ctx, &components)?
    };
    let mut resolved = crate::demo::resolve(
        &provider_name,
        &traces,
        &unit_id,
        crate::demo::Asks::TestProgram,
    )?;
    let slot = match answer {
        Some((key, text)) => {
            if resolved.kind != harness_core::attempts::EXTERNAL_KIND {
                return Err(harness_core::Error::AnswerRefused {
                    why: format!(
                        "provider `{provider_name}` is of kind `{}`; only an `external` run \
                         files an answer",
                        resolved.kind
                    ),
                }
                .into());
            }
            let slot = std::sync::Arc::new(harness_llm::adapters::AnswerSlot::new(key, text));
            resolved.adapter = Box::new(harness_llm::adapters::TraceAdapter::with_answer(
                &traces,
                slot.clone(),
            ));
            Some(slot)
        }
        None => None,
    };
    // Asked only when the question would be too large to show whole: the
    // piece's C files as this build reads them, from the compiler.
    let as_built = || harness_oracle::directive_pass(&ctx, unit);
    // What its C is in this build, from the same compiler, as migrate asks
    // it: the question says what this build's C does, not what every branch
    // of its source would.
    let from_source = std::cell::Cell::new(false);
    // Settings that let the harness run no C compiler are the judge's to
    // refuse, in its own words, when there is a test program to check: the
    // question is asked from the source, and says so.
    let may_ask = ctx.config.oracle_allowlist().iter().any(|a| a == "cc");
    let in_build = || {
        if !may_ask {
            return Ok(None);
        }
        let found = harness_oracle::in_build(&ctx, unit)?;
        from_source.set(found.is_none());
        Ok(found)
    };
    // The test program in place gives a result that varies: its repair is
    // asked for by itself, told what varied.
    let asker = crate::speed::Asker {
        provider: &provider_name,
        model: &model,
        requester: requester.as_deref(),
    };
    let of = varies::Of::TestProgram;
    let due = if attempt.is_none() && resolved.kind != "replay" {
        varies::due(&ctx, &ledger, &facts, unit, of, &asker, retry)?
    } else {
        None
    };
    if let Some(posed) = &due {
        out(posed.said.clone());
    }
    // `--promote` on a piece that has a test program asks for a stronger one
    // in its place: the question shows the one it has and what it missed.
    let in_use = if promote && due.is_none() && attempt.is_none() && resolved.kind != "replay" {
        crate::missed::in_use(&ctx, &ledger, unit)?
    } else {
        None
    };
    let repairs: [std::cell::OnceCell<crate::speed::Posed>; varies::MOST_REPAIRS] =
        Default::default();
    let mut params = harness_llm::migrate::MigrateParams {
        as_built: Some(harness_llm::DirectivePass(&as_built)),
        layouts: Some(harness_llm::CompilerProbe {
            // A test program is C and reads the headers themselves: never
            // asked for one.
            layouts: &|| Ok(None),
            in_build: Some(&in_build),
        }),
        requester: requester.as_deref(),
        answer_key: slot.as_ref().map(|s| s.key.as_str()),
        provider: &resolved,
        model: &model,
        max_tokens,
        max_repairs,
        traces_dir: &traces,
        retry,
        attempt: attempt.as_deref(),
        steer: due.as_ref().map(|posed| posed.steer()),
    };
    // The last green validation the judge made in this run, with what it
    // pinned: the check where a promoted test program lives is held to it
    // (`promote_driver`). Any later judgment replaces it; a red one clears it.
    let last_green: std::cell::RefCell<Option<(DriverValidation, harness_oracle::Pinned)>> =
        std::cell::RefCell::new(None);
    let judge = |candidate: &Path| {
        // Validation builds and runs the driver several times: a line
        // first, so a long wait is never silent.
        out(checking_line().to_string());
        let (validation, times, pinned) =
            harness_oracle::validate_driver_pinned(&ctx, unit, candidate)?;
        tell_times(&ledger, &unit.id, &times);
        let validation = with_what_is_known(&ctx, &ledger, &facts, &plan_doc, unit, validation)?;
        *last_green.borrow_mut() = pinned
            .filter(|_| validation.green)
            .map(|p| (validation.clone(), p));
        Ok(validation)
    };
    // Before the first question (never on a resume or a replay): the piece
    // linked as its test program will be, with an empty one. A piece whose
    // C needs what nothing in that link defines cannot pass whatever the
    // model writes, so no model is asked (docs/topics/drivers.md).
    let refused = std::cell::Cell::new(false);
    // A check that cannot run (a configuration the judge refuses too) says
    // nothing: the flow goes on as before and the judge reports it in its
    // own words; only an interrupt stops here.
    let before_asking = || -> Result<(), harness_core::Error> {
        let link = match harness_oracle::test_link(&ctx, unit) {
            Ok(link) => Some(link),
            Err(harness_core::Error::Interrupted) => return Err(harness_core::Error::Interrupted),
            Err(_) => None,
        };
        if let Some((link, sentence)) = link.and_then(|l| l.refusal(&unit_id).map(|s| (l, s))) {
            refused.set(true);
            return Err(match link {
                harness_oracle::TestLink::CannotBeMeasured(_) => {
                    harness_core::Error::CannotMeasure(sentence)
                }
                _ => harness_core::Error::Invariant(sentence),
            });
        }
        // Said here and not when the compiler answered: C it refuses is most
        // often refused in the line above too, and then no question is put.
        if from_source.get() {
            eprintln!(
                "gen-driver: the C compiler refused this piece's C when asked what of it this \
                 build has, so what the question says the C does comes from the source, every \
                 #if branch of it, and the question says so"
            );
        }
        Ok(())
    };
    let ask = |params: &harness_llm::migrate::MigrateParams| {
        harness_llm::run_driver_generation_checked(
            params,
            &judge,
            &before_asking,
            in_use.as_ref(),
            &ctx,
            &facts,
            &plan_doc,
            unit,
        )
    };
    let mut run = ask(&params);
    // Or the finished try this command re-verified is found to vary, and
    // then its repair, already asked for and finished, may be too.
    for place in &repairs {
        let found = varies::of_a_finished_try(&run).filter(|_| resolved.kind != "replay");
        let Some((attempt, words)) = found else {
            break;
        };
        let repair = varies::after(&ledger, unit, of, &attempt, &words, &asker)?;
        let repair = place.get_or_init(|| repair);
        out(repair.said.clone());
        params.attempt = None;
        params.steer = Some(repair.steer());
        run = ask(&params);
    }
    let too_large = matches!(&run, Err(e) if harness_llm::is_too_large(e));
    if refused.get() || too_large {
        // Nothing of this run stays in the unit's records.
        for dir in made_here.iter().rev() {
            let _ = std::fs::remove_dir(dir);
        }
    }
    // An answer the run never asked for is refused after the fact, as
    // migrate's (§R4 CE-1): the request it waits on now reported first.
    let unused = slot.as_ref().filter(|s| !s.used()).and_then(|slot| {
        let why = match &run {
            Ok(o) => format!(
                "the attempt finished ({}) without asking for it",
                o.record.outcome
            ),
            Err(harness_core::Error::Awaiting { path, .. }) => format!(
                "the attempt asked for another request first ({})",
                report::request_key_of(path).unwrap_or_else(|| path.display().to_string())
            ),
            Err(_) => return None,
        };
        Some(harness_core::Error::AnswerUnused {
            key: slot.key.clone(),
            why,
        })
    });
    if let Some(unused) = unused {
        if let Err(harness_core::Error::Awaiting { path, attempt, .. }) = &run {
            report::event(&report::Awaiting {
                k: "awaiting",
                attempt: attempt.as_deref(),
                path: path.display().to_string(),
                resume: resume.clone(),
                args: report::args_without_answer(),
                request_key: report::request_key_of(path),
            });
        }
        return Err(unused.into());
    }
    let outcome = match run {
        Ok(o) => o,
        Err(e @ harness_core::Error::Awaiting { .. }) => {
            eprintln!("{e:#}");
            eprintln!(
                "{}",
                crate::handoff_line("gen-driver", &traces, &resume, Some(&model))
            );
            if let harness_core::Error::Awaiting { path, attempt, .. } = &e {
                report::event(&report::Awaiting {
                    k: "awaiting",
                    attempt: attempt.as_deref(),
                    path: path.display().to_string(),
                    resume: resume.clone(),
                    args: report::args_without_answer(),
                    request_key: report::request_key_of(path),
                });
            }
            return Err(e.into());
        }
        Err(e) => return Err(e.into()),
    };
    let record = &outcome.record;
    for (i, t) in record.turns.iter().enumerate() {
        out(format!(
            "gen-driver: turn {} {} -> {}",
            i + 1,
            t.kind,
            t.result
        ));
    }
    out(format!(
        "gen-driver: {} attempt {} via `{}` ({}) model `{}` -> {}",
        unit_id,
        record.id,
        record.provider,
        record.provider_kind,
        record.model,
        record.outcome.to_uppercase()
    ));
    for line in crate::blocked_lines(&ctx, &ledger, record, &unit_id, true) {
        out(line);
    }
    // A reply cut short: what to do about it (never on a replay,
    // which only re-judges what was recorded).
    if record.outcome == "truncated" && resolved.kind != "replay" {
        out(crate::reply_size::cut_short_line(
            "gen-driver",
            max_tokens,
            &crate::reply_size::setting(&ctx, "driver", stage),
            &ledger,
            record,
            &crate::reply_size::with_retry(&resume, retry),
        ));
    }
    if let Some(drifted) = &outcome.drifted {
        out(format!(
            "gen-driver: verified from its recorded evidence; prompt: {}",
            harness_llm::conformance(drifted)
        ));
    }
    if outcome.held && resolved.kind != "replay" {
        let way = format!(
            "Another model's answer is judged: `{}`",
            crate::model_hint(&ctx, &format!("gen-driver {unit_id}"))
        );
        out(varies::held_line(varies::Of::TestProgram, &way));
    }
    let attempt_event = |promoted: bool, promotion: &str| {
        report::event(&report::AttemptEvent {
            k: "attempt",
            unit: &unit_id,
            id: &record.id,
            outcome: &record.outcome,
            provider: &record.provider,
            model: &record.model,
            promoted,
            promotion,
        });
    };
    if record.outcome != "green" {
        // What failed, in the checks' own names: the cockpit says it.
        if let Ok(v) = DriverValidation::load(&outcome.attempt_dir.join("validation.json")) {
            let failed: Vec<&str> = v
                .checks
                .iter()
                .filter(|c| !c.passed)
                .map(|c| c.name.as_str())
                .collect();
            if !failed.is_empty() {
                out(format!(
                    "gen-driver: the test program did not pass: {}",
                    failed.join(", ")
                ));
            }
            for line in crate::missed::refusal_lines(
                &ctx.root,
                unit,
                &v,
                &harness_core::ruled_out::load(&ledger, &unit_id)?,
            ) {
                out(line);
            }
        }
        attempt_event(false, "not promoted: not green");
        return Ok(EXIT_ORACLE_RED);
    }
    let Some(candidate) = outcome.candidate_driver.as_ref() else {
        out("gen-driver: green attempt verified (replay run); nothing promoted".into());
        return Ok(0);
    };
    if resolved.kind == "replay" {
        out("gen-driver: replay run; nothing promoted".into());
        return Ok(0);
    }
    let bytes = std::fs::read(candidate).context("reading the green candidate driver")?;
    if hash::bytes_hash(&bytes) != record.candidate_digest {
        bail!("candidate driver digest does not match the attempt record; not promoting");
    }
    let mut same_text = false;
    if dest.exists() {
        let same = std::fs::read(&dest).context("reading the current driver")? == bytes;
        let lookup = harness_core::deps::Lookup::new(&plan_doc);
        let counts = || {
            harness_core::test_program::check_now(&ctx, &ledger, &facts, &lookup, unit)
                .map(|c| c.out_of_date.is_none())
        };
        // The same text, whose check on record is of other C (or does not
        // count for another reason), is recorded anew below: left as it is,
        // it would be asked for again and again.
        if same && counts()? {
            out("gen-driver: this driver is already the unit's driver".into());
            return Ok(0);
        }
        same_text = same;
        if !same && !promote {
            out(
                "gen-driver: green attempt recorded; not promoted (unit already has a \
                 generated driver — pass --promote to replace it; a piece already in Rust is \
                 then checked again with `harness verify`)"
                    .to_string(),
            );
            say_what_its_writer_said(&ledger, record);
            return Ok(0);
        }
    }
    // Held to the check just made only when that check was of these very
    // bytes; otherwise (none in this run) the full check, as before.
    let earlier = last_green
        .take()
        .filter(|(v, _)| v.inputs.driver == record.candidate_digest);
    let known = |v| with_what_is_known(&ctx, &ledger, &facts, &plan_doc, unit, v);
    promote_driver(&ctx, &ledger, unit, &dest, &bytes, earlier.as_ref(), &known)?;
    if unit.oracle.is_none() {
        plan_mod::set_oracle_table_if_absent(
            &ledger.plan_path(),
            &unit_id,
            &default_oracle_entries(&ctx.ledger_rel(), &unit_id, &unit.files),
        )?;
    }
    out(format!(
        "gen-driver: promoted {} and recorded {}",
        dest_rel,
        validation_path.display()
    ));
    if let Some(line) = DriverValidation::load(&validation_path)
        .ok()
        .and_then(|v| strength_line(&unit_id, &v))
    {
        out(line);
    }
    // The same text recorded anew replaced nothing: that Rust was checked
    // with it.
    if let Some(line) = rust_checked_with_the_old_one(&ctx, &ledger, unit).filter(|_| !same_text) {
        out(line);
    }
    say_what_its_writer_said(&ledger, record);
    attempt_event(true, "promoted: the unit's test program");
    Ok(0)
}

/// What the writer of a finished try at a test program said it had to guess
/// ([`harness_core::writer_notes`]), one line each.
fn say_what_its_writer_said(ledger: &Ledger, record: &harness_core::attempts::AttemptRecord) {
    let tries =
        harness_core::attempts::load_unit_driver_attempts(ledger, &record.unit).unwrap_or_default();
    let said = harness_core::writer_notes::of_try(&tries, record);
    for line in harness_core::writer_notes::lines(&said) {
        out(format!("gen-driver: worth knowing: {line}"));
    }
}

/// A piece as the commands on its test program in place read it
/// (`--measure-again`, `--missed`, `--rule-out`, `--take-back`).
pub(crate) struct Piece {
    pub ctx: TargetContext,
    pub ledger: Ledger,
    pub plan: Plan,
    pub facts: harness_core::Facts,
    /// The hash of the piece's C as it is now.
    pub unit_source: String,
}

impl Piece {
    /// The piece `unit_id` of the project `ctx` opened (a command that
    /// writes takes the ledger's lock before it asks).
    pub fn load(ctx: TargetContext, unit_id: &str) -> Result<Piece> {
        let ledger = Ledger::of(&ctx);
        let plan = Plan::load(&ledger.plan_path())?;
        let facts = crate::load_facts(&ctx, &ledger)?;
        let closure = facts.include_closure(&plan.unit(unit_id)?.files);
        let unit_source = hash::file_set_hash_on_disk(&ctx.root, &closure)?;
        Ok(Piece {
            ctx,
            ledger,
            plan,
            facts,
            unit_source,
        })
    }

    /// Refuse a piece whose C changed since the plan was made.
    pub fn must_be_planned_on_todays_c(&self, unit: &harness_core::Unit) -> Result<()> {
        if self.unit_source == unit.source_hash {
            return Ok(());
        }
        Err(harness_core::Error::Stale {
            subject: format!("unit `{}`", unit.id),
            hint: format!(
                "source changed since planning; run `{}`, then `{}`",
                crate::hint(&self.ctx, "scan"),
                crate::hint(&self.ctx, "plan")
            ),
        }
        .into())
    }

    /// Refuse a piece with no promoted, recorded test program of the
    /// harness's.
    pub fn must_have_a_test_program(&self, unit_id: &str) -> Result<()> {
        if self.ledger.driver_path(unit_id).exists()
            && self.ledger.driver_validation_path(unit_id).exists()
        {
            return Ok(());
        }
        let gone = harness_core::test_program::record_gone(
            &self.ledger,
            unit_id,
            self.ctx.tool.as_deref(),
        );
        if let Some(gone) = gone.filter(|_| self.ledger.driver_path(unit_id).exists()) {
            bail!("`{unit_id}`'s test program: {}", gone.words());
        }
        // One a person wrote: `gen-driver` never replaces it, so it is no
        // way out.
        let unit = self.plan.unit(unit_id)?;
        if let Some(path) = harness_core::driver::written_by_hand(&self.ledger, unit) {
            let judges = match harness_core::deps::accepted_crate(&self.ledger, unit) {
                Some(_) => crate::hint(&self.ctx, &format!("verify {unit_id}")),
                None => crate::model_hint(&self.ctx, &format!("migrate {unit_id}")),
            };
            bail!(
                "`{unit_id}`'s test program was written by hand ({}), and the harness keeps no \
                 record of its own for one: there is nothing to measure again. The judge takes it \
                 as it is: edit it there, and `{judges}` judges the piece's Rust by it",
                harness_core::text::safe_line(&path)
            );
        }
        bail!(no_test_program_to_measure(
            unit_id,
            &crate::model_hint(&self.ctx, &format!("gen-driver {unit_id}"))
        ))
    }

    /// The look-ups of its plan, for [`Piece::now`].
    pub fn lookup(&self) -> harness_core::deps::Lookup<'_> {
        harness_core::deps::Lookup::new(&self.plan)
    }

    /// What a check of its test program would be made on now: whether a
    /// measure is of the piece as it is ([`Now::describes`]) and whether its
    /// record counts ([`harness_core::test_program::check`]).
    pub fn now<'a, 'p>(
        &'a self,
        unit: &harness_core::Unit,
        lookup: &'a harness_core::deps::Lookup<'p>,
    ) -> Result<Now<'a, 'p>> {
        Ok(Now::read(&self.ctx, &self.facts, lookup, unit)?)
    }
}

/// What comes next when a new test program is accepted for a piece already
/// in Rust: that Rust was checked with the one just replaced, and nobody
/// checks it with this one until asked. `None` for a piece still C.
fn rust_checked_with_the_old_one(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &harness_core::Unit,
) -> Option<String> {
    let id = &unit.id;
    harness_core::deps::accepted_crate(ledger, unit)?;
    Some(format!(
        "gen-driver: {id} is in Rust, and its Rust was checked with the test program this one \
         replaces; next, `{}` checks it with this one",
        crate::hint(ctx, &format!("verify {id}"))
    ))
}

/// `harness gen-driver <UNIT> --measure-again`: the piece's promoted test
/// program checked once more where it lives, under today's rules (its
/// planted bugs drawn on, `#if` code included), and no model asked. A
/// record made before those rules stays good; this is how a user measures
/// one again, piece by piece, when they ask ([`measure_in_place`]).
pub fn cmd_measure_again(unit_id: &str, target: &TargetArg, allow_unsandboxed: bool) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness gen-driver --measure-again")?;
    let ctx = target.load()?;
    let _lock = lock_ledger(
        &Ledger::of(&ctx),
        &format!("gen-driver {unit_id} --measure-again"),
    )?;
    // Before the piece's files are read, which may not be there.
    let ledger = Ledger::of(&ctx);
    let plan = Plan::load(&ledger.plan_path())?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    crate::no_piece_first(&ctx, &facts, &plan, plan.unit(unit_id)?)?;
    let piece = Piece::load(ctx, unit_id)?;
    let unit = piece.plan.unit(unit_id)?;
    piece.must_be_planned_on_todays_c(unit)?;
    piece.must_have_a_test_program(unit_id)?;
    measure_in_place(&piece, unit)
}

/// Measure the test program in place, under the ledger's lock the caller
/// holds. The measure is kept whatever it says (`driver-measure.json`).
/// Green: it replaces the record that counts too. Not green: that record is
/// kept, and still counts; what the check found is said, every missed bug
/// named, and the ways on. Runs that did not end in time are a note the
/// first time, and a result the second ([`harness_core::did_not_end`]). When no bug could be planted, the fault is the
/// harness's: it is recorded only where that hides nothing
/// ([`harness_core::test_program::may_be_settled`]), and else the command
/// stops with it and every record stays.
pub(crate) fn measure_in_place(piece: &Piece, unit: &harness_core::Unit) -> Result<u8> {
    let (ctx, ledger, unit_id) = (&piece.ctx, &piece.ledger, unit.id.as_str());
    let validation_path = ledger.driver_validation_path(unit_id);
    let lookup = piece.lookup();
    let now = piece.now(unit, &lookup)?;
    let how_to_mend = |did: &str| varies::how_to_mend(ctx, ledger, &piece.facts, unit, did);
    if let Some(found) = known_to_vary(ledger, unit_id, &now)? {
        let words = found.words();
        out(format!(
            "gen-driver: {unit_id}'s test program was found not to print the same on every run \
             ({words}), and the piece's C, the test program's text and the pieces it is linked \
             with are the same as then. A check of them that passes now would prove nothing, so \
             it is not measured again, and no Rust is judged by it; {}{}",
            how_to_mend("varied")?,
            found.or_give_longer()
        ));
        return Ok(EXIT_ORACLE_RED);
    }
    if !harness_core::allowed::in_rust(unit) {
        // Refused as a new one is, in the same words, before anything runs.
        let link = harness_oracle::test_link(ctx, unit)?;
        if matches!(link, harness_oracle::TestLink::CannotBeMeasured(_)) {
            let mut why = link.refusal(unit_id).unwrap_or_default();
            // Its Rust was in use before (its last check was red, say): it
            // can be again, without a new measure.
            let has_rust = (unit.oracle_param_str("rust_crate"))
                .is_some_and(|name| ledger.unit_dir(unit_id).join(name).is_dir());
            if has_rust {
                why.push_str(&format!(
                    ". It has Rust in its folder: put the earlier Rust back or mend it there, \
                     then `{}`; a pass makes it verified again",
                    crate::hint(ctx, &format!("verify {unit_id}"))
                ));
            }
            return Err(harness_core::Error::CannotMeasure(why).into());
        }
    }
    out(checking_line().to_string());
    let (v, times, not_ended) =
        harness_oracle::measure_again(ctx, unit, &ledger.driver_path(unit_id))?;
    tell_times(ledger, unit_id, &times);
    let limit = ctx.config.run_limit_secs();
    let seen_again = not_ended.is_some().then_some(limit);
    if let Some(seen) = not_ended {
        let once = seen.words();
        let before = harness_core::test_program::runs_did_not_end(ledger, unit_id, &now);
        if !before.is_some_and(|note| note.counts_under(limit)) {
            Note::keep(ledger, unit_id, &v.inputs, &seen, limit)?;
            return Err(harness_core::Error::CannotMeasure(format!(
                "the test program of `{unit_id}` could not be measured: {once}. A busy machine \
                 does that too, so it says nothing certain, and what is recorded of the test \
                 program stays as it is. `{}` measures it again and asks no model, best when \
                 the machine has little else to do; a second time it counts as a result, unless a \
                 run is given longer until then (`timeout_secs` under [oracle] in harness.toml)",
                crate::hint(ctx, &format!("gen-driver {unit_id} --measure-again"))
            ))
            .into());
        }
        out(format!(
            "gen-driver: {once}, and it was so in an earlier measure of these same files: it \
             counts as a result now"
        ));
    }
    let faulty = (v.mutation.as_ref()).and_then(|m| m.could_not_be_measured.as_ref());
    if let Some(why) = faulty {
        let check = harness_core::test_program::check(
            ledger,
            unit,
            &now,
            DriverValidation::load(&validation_path).ok().as_ref(),
            ctx.tool.as_deref(),
        );
        if !harness_core::test_program::may_be_settled(ledger, unit, &check) {
            // What is there does not count: its Rust is not stuck for that.
            let goes_on = match check.out_of_date {
                None => String::new(),
                Some(_) => format!(
                    ". Its Rust is not stuck for that: `{}` checks it (that comes first if its \
                     C changed), and `{}` writes the program, whose README says that its test \
                     program's check does not count",
                    crate::hint(ctx, &format!("verify {unit_id}")),
                    crate::hint(ctx, "export --to <folder>")
                ),
            };
            return Err(harness_core::Error::CannotMeasure(format!(
                "{why}; what is recorded of the test program of `{unit_id}` stays as it \
                 is{goes_on}"
            ))
            .into());
        }
    }
    if v.green {
        keep(ledger, unit_id, &v, true, None)?;
        out(format!(
            "gen-driver: measured {unit_id}'s test program again and recorded {}",
            validation_path.display()
        ));
        if let Some(line) = strength_line(unit_id, &v) {
            out(line);
        }
        return Ok(0);
    }
    let varies = Finding::of(&v);
    let differs = varies::what_a_measure_differs(&v);
    let in_rust = harness_core::deps::accepted_crate(ledger, unit).is_some();
    // One that does not print the same on every run can judge nothing: the
    // record it had was one lucky run's, so this one takes its place. One
    // that prints something else with the memory checker on can judge no
    // Rust either; the record of a piece already in Rust stays, since that
    // Rust was held to the C in the plain build. The same of one whose
    // output holds the project's folder.
    let folder = (v.checks.iter())
        .any(|c| !c.passed && harness_core::file_names::says_the_folder(&c.detail));
    let counts = varies.is_some() || ((differs.is_some() || folder) && !in_rust);
    keep(ledger, unit_id, &v, counts, seen_again)?;
    out(format!("gen-driver: {}", stopped_words(&v)));
    for line in crate::missed::refusal_lines(
        &ctx.root,
        unit,
        &v,
        &harness_core::ruled_out::load(ledger, unit_id)?,
    ) {
        out(line);
    }
    if let Some(m) = &v.mutation {
        let missed = crate::hint(ctx, &format!("gen-driver {unit_id} --missed"));
        if !m.all_missed().is_empty() {
            out(format!(
                "gen-driver: `{missed}` shows each with its line of C, and how to rule out one \
                 that no test could see"
            ));
        } else if !m.all_ruled_out().is_empty() {
            out(format!(
                "gen-driver: `{missed}` lists your decisions, and `{}` undoes one",
                crate::hint(ctx, &format!("gen-driver {unit_id} --take-back <key>"))
            ));
        }
    }
    let ask = crate::model_hint(ctx, &format!("gen-driver {unit_id} --promote"));
    if let Some(found) = varies {
        out(format!("gen-driver: {}", found.words()));
        out(format!(
            "gen-driver: so no Rust can be judged by it, and its earlier record no longer \
             counts; {}{}",
            how_to_mend("varied")?,
            known_to_vary(ledger, unit_id, &now)?.map_or("", |kept| kept.or_give_longer())
        ));
        return Ok(EXIT_ORACLE_RED);
    }
    if let Some(words) = differs {
        out(format!("gen-driver: {words}"));
        if in_rust {
            out(format!(
                "gen-driver: {unit_id} is in Rust, and stays so: its Rust was held to the C byte \
                 for byte without the memory checker, and its earlier record is kept. To mend the \
                 test program, {}",
                how_to_mend("differed")?
            ));
            return Ok(EXIT_ORACLE_RED);
        }
        out(format!(
            "gen-driver: so no Rust can be judged by it, and its earlier record no longer \
             counts; {}",
            how_to_mend("differed")?
        ));
        if let Some(line) = switch_offered(&piece.ctx, &piece.facts, unit) {
            out(format!("gen-driver: {line}"));
        }
        return Ok(EXIT_ORACLE_RED);
    }
    // The record made before counts only while it is of the piece as it is
    // and what it rests on stands.
    let kept = harness_core::test_program::check(
        ledger,
        unit,
        &now,
        DriverValidation::load(&validation_path).ok().as_ref(),
        ctx.tool.as_deref(),
    );
    let which = match folder {
        true => "a new one that does not print the folder",
        false => "a stronger test program",
    };
    out(match &kept.out_of_date {
        Some(l) => lapsed_record_line(&l.why, &ask, which),
        None => kept_record_line(&ask, which),
    });
    if folder && !in_rust && now.full_paths {
        out(format!(
            "gen-driver: or, if it is __FILE__ that prints it and the C can do without its full \
             path, take full_file_paths out \
             of {} and measure this one again: `{}`. __FILE__ then holds no folder, and no model \
             is asked. Do that before the next run, which asks for a new one by itself",
            harness_core::memory_checker::config_rel(ctx),
            crate::hint(ctx, &format!("gen-driver {unit_id} --measure-again"))
        ));
    }
    Ok(EXIT_ORACLE_RED)
}

/// The other way on when a test program prints something else with the memory
/// checker on: the switch the C this piece reads seems to offer against
/// that, when it is not given yet.
pub(crate) fn switch_offered(
    ctx: &harness_core::TargetContext,
    facts: &harness_core::Facts,
    unit: &harness_core::Unit,
) -> Option<String> {
    let offered = harness_core::memory_checker::switch_against_it(ctx, facts, unit)?;
    Some(format!(
        "or, when it is the C that does something else there, it {offered}, then measure again \
         with `{}`; no model is asked",
        crate::hint(ctx, &format!("gen-driver {} --measure-again", unit.id))
    ))
}

/// [`kept_record_line`] for a record that does not count today (`why`): it
/// is kept all the same.
fn lapsed_record_line(why: &str, ask: &str, which: &str) -> String {
    format!("gen-driver: its earlier record no longer counts: {why}; `{ask}` asks for {which}")
}

/// `the test program did not pass: <the failed checks>`.
pub(crate) fn stopped_words(v: &DriverValidation) -> String {
    let failed: Vec<&str> = v
        .checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.name.as_str())
        .collect();
    format!("the test program did not pass: {}", failed.join(", "))
}

/// The refusal of `--measure-again` for a piece with no promoted test
/// program of the harness's, with the way out (`ask`, the command that
/// asks for one).
fn no_test_program_to_measure(unit: &str, ask: &str) -> String {
    format!(
        "`{unit}` has no test program the harness wrote and recorded, so there is nothing to \
         measure again; `{ask}` asks for one"
    )
}

/// What `--measure-again` says when today's check does not pass: the
/// record made before stays, and how to get another test program (`ask`, the
/// command that asks for `which` in its place).
fn kept_record_line(ask: &str, which: &str) -> String {
    format!("gen-driver: its earlier record is kept and still counts; `{ask}` asks for {which}")
}

/// What `gen-driver` says of a promoted test program's strength: when it
/// faced no planted bug (its record's `mutation.sites` is 0), that its
/// strength was never measured — zstd's error_private.c, the run of
/// 2026-12-19, promoted in silence before ([`unmeasured_words`]);
/// otherwise the planted-bug check's own words ([`planted_line`]).
fn strength_line(unit: &str, validation: &DriverValidation) -> Option<String> {
    match validation.mutation.as_ref() {
        Some(m) if m.could_not_be_measured.is_some() => {
            (m.could_not_be_measured.as_ref()).map(|why| format!("gen-driver: {unit}: {why}"))
        }
        Some(m) if m.sites == 0 => Some(unmeasured_words(unit)),
        _ => planted_line(validation),
    }
}

/// The line that says how the test program of `validation` did against the
/// bugs planted in copies of the C, in the check's own words (how many
/// places, how many tried, thrown out, counted and caught, and what the
/// rule asks): `gen-driver: planted bugs: caught 4 of 6 planted bugs — …`.
/// `None` when the planted-bug check did not run.
fn planted_line(validation: &DriverValidation) -> Option<String> {
    let check = validation.checks.iter().find(|c| c.name == "mutation")?;
    Some(format!(
        "gen-driver: planted bugs: {}",
        harness_core::text::safe_line(&check.detail)
    ))
}

/// [`planted_line`] for a check whose missed bugs are listed in full under
/// it: without the few the check's own line names (it is also quoted to a
/// model, within a size, so it stops at eight). A record that did not keep
/// what each bug changed gives the check's own line as it is.
pub(crate) fn planted_head(validation: &DriverValidation) -> Option<String> {
    let line = planted_line(validation)?;
    Some(match &validation.mutation {
        Some(m) if m.changes_kept() => harness_core::driver::without_missed(&line).to_string(),
        _ => line,
    })
}

/// [`strength_line`]'s words for a piece whose C has no place a bug could
/// be planted.
fn unmeasured_words(unit: &str) -> String {
    format!(
        "gen-driver: no bug could be planted in {unit}'s C, so this test program's strength was \
         not measured"
    )
}

/// Where a validation's time went, beside its record and never in it:
/// written to the piece's build folder and said in one line (at a terminal
/// only).
fn tell_times(ledger: &Ledger, unit_id: &str, times: &harness_core::timings::RunTimes) {
    harness_core::timings::write(&ledger.build_dir(), unit_id, "gen-driver", times);
    crate::report::human_line(harness_core::timings::line("gen-driver", times));
}

/// [`harness_core::found_to_vary::keep`], what it could not read said.
fn keep(
    ledger: &Ledger,
    unit_id: &str,
    check: &DriverValidation,
    counts: bool,
    seen_again: Option<u64>,
) -> Result<()> {
    if let Some(lost) =
        harness_core::found_to_vary::keep(ledger, unit_id, check, counts, seen_again)?
    {
        out(format!("gen-driver: {lost}"));
    }
    Ok(())
}

/// `validation`, a check just made of a text for `unit`'s test program, with
/// what is known of that text. That it does not print the same on every run
/// is added to the list of such findings ([`harness_core::found_to_vary`]).
/// One that was found so before, on this C and these linked pieces, whether
/// it is the one in place or not, does not pass for having passed now: what
/// was found stands, and is what the next turn is told.
fn with_what_is_known(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &harness_core::Facts,
    plan: &Plan,
    unit: &harness_core::Unit,
    validation: DriverValidation,
) -> Result<DriverValidation, harness_core::Error> {
    harness_core::found_to_vary::add(ledger, &unit.id, &validation)?;
    if !validation.green {
        return Ok(validation);
    }
    let lookup = harness_core::deps::Lookup::new(plan);
    let in_place = Now::read(ctx, facts, &lookup, unit)?;
    let of_this_text = Now {
        driver: validation.inputs.driver.clone(),
        ..in_place.clone()
    };
    let Some(found) = known_to_vary(ledger, &unit.id, &of_this_text)? else {
        return Ok(validation);
    };
    out(format!(
        "gen-driver: this is {}, word for word, which was found not to print the same on every \
         run: that it passed this time proves nothing, and it is not accepted",
        match in_place.driver == of_this_text.driver {
            true => "the test program in place",
            false => "an earlier test program of this piece",
        }
    ));
    Ok(found.stands_against(validation))
}

/// The progress line printed before each candidate's check: the check
/// builds and runs the driver several times (tens of seconds on a real
/// project).
fn checking_line() -> &'static str {
    "gen-driver: checking the driver against the original C (it is built and run several \
     times; this can take a minute) …"
}

/// The line said when the test program where it now lives is the one the
/// check just made judged, and its record is kept.
fn same_in_place_line() -> &'static str {
    "gen-driver: checked where it now lives: same file, same inputs, same output as the check \
     just made"
}

/// Write the driver, validate it IN PLACE, and persist the validation only
/// when green; otherwise restore the previous driver (or none).
///
/// With `earlier` — a green validation this run made of these same bytes,
/// and what it pinned — the file in place is first held to it
/// ([`harness_oracle::check_in_place_timed`]: every input, the first three
/// checks, one run and the object compared); when all of that is the same,
/// `earlier` is the record, stored as the full validation would have stored
/// it. Anything different, or no `earlier`, is the full validation in place,
/// taken as `known` says ([`with_what_is_known`]).
fn promote_driver(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &harness_core::Unit,
    dest: &Path,
    bytes: &[u8],
    earlier: Option<&(DriverValidation, harness_oracle::Pinned)>,
    known: &dyn Fn(DriverValidation) -> Result<DriverValidation, harness_core::Error>,
) -> Result<()> {
    let previous = if dest.exists() {
        Some(std::fs::read(dest).context("reading the current driver")?)
    } else {
        None
    };
    harness_core::ledger::write_atomic(dest, bytes)?;
    let rollback = || -> Result<()> {
        match &previous {
            Some(old) => harness_core::ledger::write_atomic(dest, old)?,
            None => std::fs::remove_file(dest).context("removing unvalidated driver")?,
        }
        Ok(())
    };
    if let Some((validation, pinned)) = earlier {
        match harness_oracle::check_in_place_timed(ctx, unit, dest, validation, pinned) {
            Ok((harness_oracle::InPlace::Same, times)) => {
                out(same_in_place_line().to_string());
                tell_times(ledger, &unit.id, &times);
                keep(ledger, &unit.id, validation, true, None)?;
                return Ok(());
            }
            // Something differs where it now lives: the full check says.
            Ok((harness_oracle::InPlace::Differs(_), _)) => {}
            Err(e) => {
                rollback()?;
                return Err(e).context("in-place driver validation errored — rolled back");
            }
        }
    }
    out("gen-driver: checking it once more where it now lives …".to_string());
    let validation: Result<DriverValidation, _> =
        harness_oracle::validate_driver_timed(ctx, unit, dest).and_then(|(validation, times)| {
            tell_times(ledger, &unit.id, &times);
            known(validation)
        });
    match validation {
        Ok(v) if v.green => {
            keep(ledger, &unit.id, &v, true, None)?;
            Ok(())
        }
        Ok(v) => {
            rollback()?;
            let failed: Vec<&str> = v
                .checks
                .iter()
                .filter(|c| !c.passed)
                .map(|c| c.name.as_str())
                .collect();
            bail!(
                "promoted driver did not re-validate in place (failed: {}) — rolled back",
                failed.join(", ")
            )
        }
        Err(e) => {
            rollback()?;
            Err(e).context("in-place driver validation errored — rolled back")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record with these checks, as the judge stores it.
    fn record(checks: &[(&str, bool, &str)]) -> DriverValidation {
        DriverValidation::new(
            "u-x",
            harness_core::driver::DriverValidationInputs {
                unit_source: "blake3:s".into(),
                driver: "blake3:d".into(),
                toolchain: Vec::new(),
                dependencies: Vec::new(),
            },
            harness_core::config::DriverPolicy {
                max_mutants: 24,
                min_kill_permille: 600,
            },
            checks
                .iter()
                .map(|(name, passed, detail)| harness_core::verdict::Check {
                    name: (*name).into(),
                    passed: *passed,
                    detail: (*detail).into(),
                })
                .collect(),
            None,
        )
    }

    /// The planted-bug check's own words are said, after a refusal and
    /// after a promotion; nothing when the check never ran; a control
    /// character never reaches the terminal.
    #[test]
    fn the_planted_bug_count_is_said_in_the_checks_words() {
        let words = "caught 4 of 6 planted bugs — 181 places a bug could go, 96 tried: 88 \
                     compiled to the same code as the original (thrown out), 2 did not build, \
                     6 counted; the rule asks at least 5 (all but one, as fewer than 10 counted)";
        assert_eq!(
            planted_line(&record(&[
                ("driver-build", true, "ok"),
                ("mutation", false, words)
            ]))
            .as_deref(),
            Some(format!("gen-driver: planted bugs: {words}").as_str())
        );
        assert_eq!(
            planted_line(&record(&[("driver-build", false, "no")])),
            None
        );
        assert_eq!(
            planted_line(&record(&[("mutation", true, "a\u{1b}b")])).as_deref(),
            Some("gen-driver: planted bugs: a?b")
        );
    }

    /// A promoted test program that faced no planted bug is said, in one
    /// line (zstd's error_private.c, the run of 2026-12-19); one that did,
    /// in the check's words. Bugs are planted in `#if` code now, so no
    /// line blames `#if` blocks any more.
    #[test]
    fn a_test_program_no_bug_was_planted_for_is_said() {
        let with = |sites: u32, detail: &str| {
            let mut v = record(&[("mutation", true, detail)]);
            v.mutation = Some(harness_core::driver::MutationStats {
                sites,
                sampled: 0,
                compiled: 0,
                equivalent: 0,
                killed: 0,
                ..harness_core::driver::MutationStats::default()
            });
            v
        };
        assert_eq!(
            strength_line(
                "u-err",
                &with(0, "not measured: its C has no place a bug could be planted")
            )
            .as_deref(),
            Some(
                "gen-driver: no bug could be planted in u-err's C, so this test program's \
                 strength was not measured"
            )
        );
        assert_eq!(
            strength_line("u-pool", &with(40, "caught 20 of 24 planted bugs — …")).as_deref(),
            Some("gen-driver: planted bugs: caught 20 of 24 planted bugs — …")
        );
        assert_eq!(strength_line("u-x", &record(&[])), None);
    }
}
