//! The plan run's end once the program is finished (the person, 2026-12-08:
//! a whole program must run in one go): after its last re-check, a run that
//! chose Accept and accepted a piece itself checks the program on real
//! inputs and, when the runs compared agree and nothing else holds the write
//! back, writes it to the folder its dialog named — each act started by the run
//! itself, as it starts its re-check (the act's own argv and gates, no dialog).
//! Anything else ends the run as before, the Next step offering what is left.
//! What holds the write back is `harness run`'s rule
//! ([`harness_core::status::holds_the_write_back`]): the run then ends saying
//! why, and how the person writes the program all the same.

use super::*;
use crate::inputs::Row as InputsRow;
use crate::rust_program::{self as rp, Row as ProgramRow};

/// How wide the opening dialog shows the folder: cut in the middle, it
/// stays on one of the dialog's rows.
const DIALOG_FOLDER_WIDTH: usize = 40;

/// The way out of a write that was refused: the person's own write, where
/// the folder can be changed.
pub(super) const ANOTHER_FOLDER: &str = "Space on the tool row lets you choose another folder";

/// How the person writes the program a check held back: the act's own name, on
/// its row. `harness export` goes by its own check alone.
pub(crate) const WRITE_ALL_THE_SAME: &str =
    "To write it all the same: Write the Rust program to a folder, on the Program row.";

/// `3 of 831 real-input runs differ` (`1 of 831 real-input runs differs`).
fn real_input_differ_words(runs: u64, different: u64) -> String {
    format!(
        "{} of {} real-input run{} {}",
        harness_core::inputs_check::thousands(different),
        harness_core::inputs_check::thousands(runs),
        if runs == 1 { "" } else { "s" },
        if different == 1 { "differs" } else { "differ" }
    )
}

impl App {
    /// What a run over `pieces` may write at its end: the folder and name a
    /// write would propose now (the last write's while its folder still
    /// holds the program, else the proposals) when the run holds the
    /// program's start; [`Consent::NoName`] when one of them cannot be
    /// proposed; else nothing.
    pub(crate) fn plan_run_consent(&self, pieces: &[String]) -> Consent {
        let holds_start = pieces.iter().any(|id| {
            self.snapshot
                .unit(id)
                .is_some_and(|u| u.program_start().is_some())
        });
        if !holds_start {
            return Consent::NotOffered;
        }
        match self.write_defaults() {
            crate::app::rust_program_acts::Draft {
                folder: Some(folder),
                name: Some(name),
            } => Consent::Named { folder, name },
            _ => Consent::NoName,
        }
    }

    /// The dialog's sentence for `consent`, after the one about `y`: where
    /// the program is written once the last piece is accepted; `None` when
    /// nothing is.
    pub(super) fn plan_run_finish_sentence(&self, consent: &Consent) -> Option<String> {
        let Consent::Named { folder, name } = consent else {
            return None;
        };
        let shown = self.shown_path(folder, DIALOG_FOLDER_WIDTH);
        let checked = match self.whole_program_set_up() {
            true => "checked on real inputs and ",
            false => "",
        };
        Some(format!(
            "With y, once the last piece is accepted the program is also {checked}written to \
             {shown} as {name} (a folder of its own, outside this project), unless a check speaks \
             against it: the run then stops before the write and says which."
        ))
    }

    /// The dialog's line after [`App::plan_run_finish_sentence`], where a finding
    /// of the project's own tests is on record before the run starts: the run
    /// runs none of them, so only the person can end it.
    pub(super) fn plan_run_finding_sentence(&self) -> Option<String> {
        let held = self.snapshot.held_back();
        let found = crate::own_tests::finding(&held)?;
        Some(format!(
            "The run stops before it writes the program while this is on record: {found}."
        ))
    }

    /// The run just started from its dialog, whose lines were `body`: a
    /// folder the dialog did not name is never written to.
    pub(crate) fn plan_run_consent_shown(&mut self, body: &[String]) {
        let Some(consent) = self.plan_run.as_ref().map(|r| r.finish.clone()) else {
            return;
        };
        let said = self
            .plan_run_finish_sentence(&consent)
            .is_some_and(|s| body.contains(&s));
        if matches!(consent, Consent::Named { .. }) && !said {
            if let Some(run) = self.plan_run.as_mut() {
                run.finish = Consent::NotOffered;
            }
        }
    }

    /// Past the last re-check (green, or none needed): a run that chose
    /// Accept, was not stopped by Esc, accepted a piece itself and left the
    /// program finished goes on to its two steps; any other ends.
    pub(super) fn plan_run_finish_or_done(&mut self, recheck: Option<(String, bool)>) {
        let Some(run) = self.plan_run.as_ref() else {
            return;
        };
        let goes_on = run.choice == RunChoice::Accept
            && !run.esc
            && !run.accepted.is_empty()
            && recheck.as_ref().is_none_or(|(_, g)| *g);
        if !goes_on {
            self.plan_run_done(recheck);
            return;
        }
        let mut f = Finishing {
            step: FinishStep::Inputs,
            started: false,
            recheck,
            said: Vec::new(),
            state: None,
            looked: false,
        };
        if self.program_missing().is_some() {
            self.plan_run_done(f.recheck);
            return;
        }
        // Step one: the real inputs, unless the check is not offered for
        // this program or its report stands: made here, up to date, and its
        // runs agree. One that leaves open whether a piece's C was in the
        // program does not (`harness run`'s rule,
        // [`harness_core::status::real_inputs_stand`]).
        if self.inputs_not_yet().is_none() {
            let read = &self.snapshot.inputs;
            if matches!(read.row(), InputsRow::Agree | InputsRow::PieceInC) {
                if let Some(words) = self.inputs_agree_words() {
                    self.plan_run_said(
                        format!("the plan run: the real inputs already agree — {words}"),
                        runlog::Tone::Plain,
                    );
                    f.said.push(format!("{}.", capitalized(&words)));
                }
            } else {
                let why = (read.again.as_ref()).map_or_else(String::new, |why| format!(" ({why})"));
                self.plan_run_said(
                    format!(
                        "the plan run: the program is finished — it checks the whole program on \
                         real inputs{why}"
                    ),
                    runlog::Tone::Plain,
                );
                if let Some(run) = self.plan_run.as_mut() {
                    run.recheck = None;
                    run.finishing = Some(f);
                }
                return;
            }
        }
        self.plan_run_to_write(f);
    }

    /// Step two: the program written to the folder its dialog named, when
    /// the Program row says it is to write (or changed since) and nothing
    /// holds the write back; else the run ends with what was said.
    fn plan_run_to_write(&mut self, mut f: Finishing) {
        let Some(run) = self.plan_run.as_ref() else {
            return;
        };
        let to_write = matches!(
            self.rust_program_row(),
            ProgramRow::ToWrite | ProgramRow::Changed
        );
        if let Some(words) = self.plan_run_held_words() {
            self.plan_run_said(format!("the plan run: {words}"), runlog::Tone::Plain);
            f.said.push(words);
            self.plan_run_finish_done(f);
            return;
        }
        if run.esc || !to_write {
            self.plan_run_finish_done(f);
            return;
        }
        match run.finish.clone() {
            Consent::NotOffered => self.plan_run_finish_done(f),
            Consent::NoName => {
                f.said
                    .push("Give the program its name on the Program row to write it.".into());
                self.plan_run_finish_done(f);
            }
            Consent::Named { .. } => {
                f.step = FinishStep::Write;
                f.started = false;
                f.looked = false;
                if let Some(run) = self.plan_run.as_mut() {
                    run.recheck = None;
                    run.finishing = Some(f);
                }
            }
        }
    }

    /// Why the run ends before the write though the program is finished, and how
    /// the person writes it all the same; `None` when nothing holds it back. An
    /// earlier write is still in its folder: the program was not written again.
    fn plan_run_held_words(&self) -> Option<String> {
        let held = self.snapshot.held_back();
        if held.is_empty() {
            return None;
        }
        let why = capitalized(&crate::own_tests::reasons(&held));
        Some(match self.rust_program_row() {
            ProgramRow::ToWrite => {
                format!("{why}: the program was not written. {WRITE_ALL_THE_SAME}")
            }
            ProgramRow::Changed => {
                format!("{why}: the program was not written again. {WRITE_ALL_THE_SAME}")
            }
            // Nothing was to be written.
            ProgramRow::NotYet | ProgramRow::Written => format!("{why}."),
        })
    }

    /// The end's step in hand: started once quiet with the chat idle,
    /// through its act's own gates (no dialog); decided once it ended and
    /// the read after it landed. Esc before it starts: it is not started.
    pub(super) fn plan_run_finish_step(&mut self, now: Instant) -> Command {
        let Some(f) = self.plan_run.as_ref().and_then(|r| r.finishing.clone()) else {
            return Command::None;
        };
        let esc = self.plan_run.as_ref().is_some_and(|r| r.esc);
        if !f.started {
            if esc {
                self.plan_run_finish_done(f);
                return Command::None;
            }
            if self.chat.turn || self.quiet_why(now).is_some() {
                self.plan_run_look_again();
                return Command::None;
            }
            if f.step == FinishStep::Write && !self.plan_run_write_may_start(&f) {
                return Command::None;
            }
            let gated = match f.step {
                FinishStep::Inputs => self.act_argv(Act::CheckInputs, None, None, None),
                FinishStep::Write => self.plan_run_write_pending(),
            }
            .and_then(|p| self.act_gate(&p).map(|()| p));
            return match gated {
                Ok(p) => {
                    if let Some(run) = self.plan_run.as_mut() {
                        run.ended_unread = false;
                        if let Some(f) = run.finishing.as_mut() {
                            f.started = true;
                        }
                    }
                    self.plan_run_said(
                        format!("the plan run confirmed: {}", p.label),
                        runlog::Tone::Plain,
                    );
                    Command::Spawn(p)
                }
                Err(why) => {
                    self.plan_run_finish_refused(f, &why);
                    Command::None
                }
            };
        }
        if self.load_request.is_some() || self.loading {
            return Command::None;
        }
        match f.step {
            FinishStep::Inputs => self.plan_run_inputs_ended(f),
            FinishStep::Write => self.plan_run_write_ended(f),
        }
        Command::None
    }

    /// The run waited: what it read of the project before that says nothing of
    /// what was recorded meanwhile, so its write waits for a read of its own.
    pub(super) fn plan_run_look_again(&mut self) {
        if let Some(f) = self.plan_run.as_mut().and_then(|r| r.finishing.as_mut()) {
            f.looked = false;
        }
    }

    /// Whether the write may start now, with nothing in its way: only on a read
    /// of the project that was asked for after the run last waited, and that
    /// holds nothing against it. The run may have waited for hours behind an
    /// open menu, while a command in a terminal recorded a finding. Where
    /// something holds the write back by then, the run ends as it would have at
    /// the end of the check on real inputs. The first call asks for the read.
    fn plan_run_write_may_start(&mut self, f: &Finishing) -> bool {
        if !f.looked {
            self.request_load(LoadWhy::Tick);
            if let Some(f) = self.plan_run.as_mut().and_then(|r| r.finishing.as_mut()) {
                f.looked = true;
            }
            return false;
        }
        if self.load_request.is_some() || self.loading {
            return false;
        }
        let mut f = f.clone();
        match self.snapshot.inputs.row() {
            // Another check was made meanwhile: what the run said of its own no
            // longer stands.
            InputsRow::Differ | InputsRow::NoLink => {
                f.said.clear();
                self.plan_run_inputs_ended(f);
                return false;
            }
            InputsRow::NoneCompared | InputsRow::NoRun => f.said.clear(),
            _ => {}
        }
        if !self.snapshot.held_back().is_empty() {
            self.plan_run_to_write(f);
            return false;
        }
        if let Some(Consent::Named { folder, name }) =
            self.plan_run.as_ref().map(|r| r.finish.clone())
        {
            let shown = self.shown_path(&folder, usize::MAX);
            self.plan_run_said(
                format!("the plan run: it writes the Rust program to {shown} as {name}"),
                runlog::Tone::Plain,
            );
        }
        true
    }

    /// The write the run starts: the person's own act's command, with
    /// exactly the folder and name its dialog named — never another.
    fn plan_run_write_pending(&mut self) -> Result<Pending, String> {
        let Some(Consent::Named { folder, name }) =
            self.plan_run.as_ref().map(|r| r.finish.clone())
        else {
            return Err("no folder was named when the run started".into());
        };
        let typed = self
            .write_draft
            .replace(crate::app::rust_program_acts::Draft {
                folder: Some(folder.clone()),
                name: Some(name.clone()),
            });
        let built = self.act_argv(Act::WriteProgram, None, None, None);
        self.write_draft = typed;
        let p = built?;
        let after = |flag: &str| {
            p.argv
                .iter()
                .position(|a| a == flag)
                .and_then(|i| p.argv.get(i + 1))
                .cloned()
        };
        if after("--to") != Some(folder.into_os_string()) || after("--name") != Some(name.into()) {
            return Err("its command does not name the folder the run was given".into());
        }
        Ok(p)
    }

    /// The step in hand could not start (`why`): the run ends saying so;
    /// nothing is written.
    pub(super) fn plan_run_finish_refused(&mut self, mut f: Finishing, why: &str) {
        let words = match f.step {
            FinishStep::Inputs => format!(
                "The check on real inputs could not run: {why} — the program was not written."
            ),
            FinishStep::Write => format!("The program was not written: {why}."),
        };
        self.plan_run_said(format!("the plan run: {words}"), runlog::Tone::Warn);
        f.said.push(words);
        self.plan_run_finish_done(f);
    }

    /// The end's step in hand (`f`) as `run` is stopped while the project
    /// cannot be read: what its end said so far, then what the step's own
    /// command said of it; and the step, when it said nothing. That the
    /// program was not written is said by a run whose dialog named a folder
    /// for it, and by no other.
    pub(super) fn plan_run_finish_unread(
        &self,
        run: &PlanRun,
        f: &Finishing,
    ) -> (Vec<String>, Option<&'static str>) {
        let mut words: Vec<String> = f.recheck.iter().map(|(w, _)| w.clone()).collect();
        words.extend(f.said.iter().cloned());
        let ended = self.run.as_ref().filter(|_| f.started && !self.running);
        let mut unknown = None;
        let not_written = match run.finish {
            Consent::Named { .. } => "The program was not written.",
            Consent::NoName | Consent::NotOffered => "",
        };
        let said = match (f.step, ended) {
            (FinishStep::Write, Some(_)) => {
                let (said, _) = self.plan_run_write_words(run);
                words.push(without_space_endings(&said));
                ""
            }
            (FinishStep::Write, None) if f.started => {
                unknown = Some("the write of the Rust program");
                ""
            }
            (FinishStep::Write, None) => not_written,
            // The counts are the ones on the command's own line about its
            // report: the report as the cockpit last read it may be an older
            // one.
            (FinishStep::Inputs, Some(r)) => {
                match (r.narrator.inputs_counts(), self.ended_with()) {
                    (Some(c), _) => words.push(format!(
                        "On real inputs, {}.",
                        crate::inputs::ending_words(c.runs, c.identical, c.different, c.linked)
                    )),
                    (None, Some(0)) => words.push("The check on real inputs agreed.".into()),
                    (None, _) => unknown = Some("the check on real inputs"),
                }
                not_written
            }
            (FinishStep::Inputs, None) => {
                unknown = f.started.then_some("the check on real inputs");
                not_written
            }
        };
        if !said.is_empty() {
            words.push(said.to_string());
        }
        (words, unknown)
    }

    /// The check on real inputs ended and the read after it landed: with no run
    /// that differs, on to the write, which says what holds it back; else the run
    /// ends, saying what the check found or how it ended.
    fn plan_run_inputs_ended(&mut self, mut f: Finishing) {
        let read = &self.snapshot.inputs;
        let found = read.fresh().map(|r| (r.counts.runs, r.counts.different));
        let (words, state) = match (read.row(), found) {
            (row @ (InputsRow::Agree | InputsRow::PieceInC), _) => {
                let words = self.inputs_agree_words().unwrap_or_default();
                self.plan_run_said(
                    format!("the plan run: on real inputs, {words}"),
                    match row {
                        InputsRow::Agree => runlog::Tone::Good,
                        _ => runlog::Tone::Plain,
                    },
                );
                f.said.push(format!("{}.", capitalized(&words)));
                self.plan_run_to_write(f);
                return;
            }
            (InputsRow::Differ, Some((runs, different))) => (
                format!(
                    "{}: the program was not written.",
                    real_input_differ_words(runs, different)
                ),
                Some(false),
            ),
            (InputsRow::NoLink, _) => (
                format!(
                    "{}: the program was not written.",
                    capitalized(&read.state_words())
                ),
                Some(false),
            ),
            // Said with whatever else holds the write back.
            (InputsRow::NoneCompared | InputsRow::NoRun, _) => {
                self.plan_run_to_write(f);
                return;
            }
            // It did not finish; or it did, and its report does not stand for
            // the program as it is now (a piece's Rust changed meanwhile):
            // what that report came to is not said, the row's card says why.
            _ => {
                let (code, signal) = self
                    .run
                    .as_ref()
                    .and_then(|r| r.status.clone())
                    .unwrap_or_default();
                let unread = self.plan_run_ended_unread("; ");
                let ended = (self.run.as_ref())
                    .map(|r| (&r.narrator, r.narrator.ending(code, signal.as_deref())));
                let words = match ended {
                    Some((n, Ending::Refused)) => format!(
                        "The check on real inputs was refused: {}{unread} — the program was not \
                         written.",
                        n.refusal()
                    ),
                    Some((_, Ending::Done | Ending::Red)) if read.said.is_some() => {
                        "The check on real inputs ended, but its report cannot be used as it is: \
                         the Inputs row says why. The program was not written."
                            .into()
                    }
                    Some((_, Ending::Done | Ending::Red)) => {
                        "The check on real inputs ended, but its report is not there. The program \
                         was not written."
                            .into()
                    }
                    Some((n, _)) => format!(
                        "The check on real inputs did not end well ({}{unread}) — read the log \
                         (L); the \
                         program was not written.",
                        n.outcome_words(code, signal.as_deref())
                    ),
                    None => "How the check on real inputs ended is not known — read the log (L); \
                             the program was not written."
                        .into(),
                };
                (words, None)
            }
        };
        self.plan_run_said(
            format!("the plan run: {words}"),
            if state == Some(false) {
                runlog::Tone::Warn
            } else {
                runlog::Tone::Plain
            },
        );
        f.said.push(words);
        f.state = state;
        self.plan_run_finish_done(f);
    }

    /// The write ended and the read after it landed: written, not written
    /// (it differs on a sample, or does not build), refused — said in the
    /// act's own words — and the run ends.
    fn plan_run_write_ended(&mut self, mut f: Finishing) {
        let Some(run) = self.plan_run.as_ref() else {
            return;
        };
        let (words, state) = self.plan_run_write_words(run);
        self.plan_run_said(
            format!("the plan run: {words}"),
            match state {
                Some(true) => runlog::Tone::Good,
                Some(false) => runlog::Tone::Warn,
                None => runlog::Tone::Plain,
            },
        );
        f.said.push(words);
        f.state = state;
        self.plan_run_finish_done(f);
    }

    /// How `run`'s write ended, and the state it leaves: all of it is what
    /// the command said and the folder the run was given, nothing is read
    /// from the project.
    fn plan_run_write_words(&self, run: &PlanRun) -> (String, Option<bool>) {
        let (code, signal) = self
            .run
            .as_ref()
            .and_then(|r| r.status.clone())
            .unwrap_or_default();
        let folder = match &run.finish {
            Consent::Named { folder, .. } => self.shown_path(folder, usize::MAX),
            _ => String::new(),
        };
        let signal = signal.as_deref();
        let unread = match run.ended_unread {
            true => format!("; {ENDED_UNREAD}"),
            false => String::new(),
        };
        match self.run.as_ref().map(|r| &r.narrator) {
            Some(n) if n.export_done(code, signal) => (
                format!(
                    "The program is {}: build it there with {}.",
                    rp::ending_words(Some(&folder), false, false),
                    rp::BUILD_THERE
                ),
                Some(true),
            ),
            Some(n) if n.export_red(code, signal) => (
                format!(
                    "The program was {}.",
                    n.export_words(code, signal).unwrap_or_default()
                ),
                Some(false),
            ),
            Some(n) if n.ending(code, signal) == Ending::Refused => (
                format!(
                    "The program was not written: {}{unread} — {ANOTHER_FOLDER}.",
                    n.refusal()
                ),
                None,
            ),
            Some(n) => (
                format!(
                    "The program was not written ({}{unread}) — read the log (L).",
                    n.outcome_words(code, signal)
                ),
                None,
            ),
            None => ("The program was not written.".into(), None),
        }
    }

    /// The run ends with its end's steps' words.
    fn plan_run_finish_done(&mut self, f: Finishing) {
        self.plan_run_done_with(f.recheck, f.said, f.state);
    }

    /// One diary line of the run's end, under no piece.
    fn plan_run_said(&mut self, words: String, tone: runlog::Tone) {
        self.runlog
            .push(runlog::Kind::Cockpit, None, words, None, tone);
    }

    /// What the start screen reads of the run in hand that only the run's
    /// own module can see ([`crate::app::start_view`]): paused, the end's
    /// step in hand, the last re-check, the Accept in hand, when the
    /// piece's message went, and its step in the cockpit's words.
    pub(crate) fn plan_run_peek(&self) -> Option<crate::app::start_view::RunPeek> {
        let run = self.plan_run.as_ref()?;
        Some(crate::app::start_view::RunPeek {
            paused: self.plan_run_paused_now(),
            finishing: run
                .finishing
                .as_ref()
                .map(|f| (f.step.act(), f.step.words())),
            rechecking: run.recheck.is_some(),
            accepting: run.accepting.is_some(),
            sent_at: run.sent_at.filter(|_| run.sent),
            step: run.piece().map(|id| self.plan_run_step_words(id)),
            pause_lines: if self.plan_run_paused_now() {
                self.plan_run_lines().unwrap_or_default()
            } else {
                Vec::new()
            },
        })
    }

    /// Pause the run in hand at the usage limit, going on at `at` (the
    /// start screen's tests: the pause's own path needs a chat).
    #[cfg(test)]
    pub(crate) fn plan_run_pause_for_test(&mut self, at: &str) {
        let now = self.now;
        if let Some(run) = self.plan_run.as_mut() {
            run.pause = Some(super::Pause {
                until: now + std::time::Duration::from_secs(3600),
                until_wall: std::time::SystemTime::now(),
                at: Some(at.into()),
                left: "1 h".into(),
            });
        }
    }

    /// A run's time in words (`45 s`, `16 min`, `3 h 20 min`), as its end
    /// line says it.
    pub(crate) fn plan_run_time_words(secs: f64) -> String {
        run_time_words(secs)
    }
}
