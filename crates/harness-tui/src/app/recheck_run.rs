//! Re-check every piece on this computer, in one go: a project brought from
//! another computer (or copied) opens with each finished piece's last check
//! made elsewhere ([`Cause::MadeElsewhere`]), and the judge must check each
//! again here. One confirmation queues the pieces' Re-checks (`verify
//! <piece>`, the command a piece's own Re-check runs), one after another in
//! the plan's order, through the same gates as the person's Re-check minus
//! its dialog — the way the plan run starts its own commands
//! ([`App::plan_run_step`]: a step the main loop calls once nothing runs,
//! which hands the loop one command to spawn and decides from the ledger
//! once it has ended and been read again).
//!
//! The pieces are independent: one that fails its re-check does not stop
//! the others; it shows its failure as any failed check does, and the end
//! line names it. Esc (or stopping the running command) stops after the
//! piece in hand, saying how far it got.
//!
//! The command line has no form that verifies these pieces in one command
//! (`harness verify --behind` takes the pieces behind the program as it
//! stands, not the ones made elsewhere, and stops at the first red), so the
//! cockpit queues one command per piece.

use super::*;
use crate::files::Cause;

/// What the person's own acts say while the pieces are re-checked (greyed
/// and refused).
pub const RECHECK_RUNNING: &str =
    "the pieces are being re-checked — Esc stops after the piece in hand";

/// The same once the person stopped it, with a piece in hand.
pub const RECHECK_ENDS: &str = "the re-check is stopping after the piece in hand";

/// The same while the run waits for a project that cannot be read
/// ([`App::run_stands`]): no piece is being checked, so Esc stops it at once.
pub const RECHECK_WAITS: &str = "the re-check waits until the project can be read — Esc stops it";

/// The same once the person stopped it and a read is still on its way
/// ([`App::run_stops`]).
pub const RECHECK_STOPS: &str = "the re-check is stopping — a read of the project has to end first";

/// The end line's way out when the run was stopped.
pub(super) const THE_REST: &str = "Space re-checks the rest";

/// The tool row's Next line and menu item for `n` pieces waiting for their
/// re-check here.
pub fn recheck_here_words(n: usize) -> String {
    format!("Re-check all {n} pieces on this computer")
}

/// The dialog's title.
pub fn recheck_here_title(n: usize) -> String {
    format!("{}?", recheck_here_words(n))
}

/// The step's name on the journey line for a piece (or a tool) whose next
/// step is its re-check here: "Step 8 of 8: Re-check on this computer".
pub const RECHECK_HERE_STEP: &str = "Re-check on this computer";

/// What is said of a piece whose re-check ended with no verdict.
pub const NO_VERDICT: &str = "the judge could say nothing of it: its card says what stands in the \
                              way";

/// One piece's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Checked green on this computer.
    Passed,
    /// Not green here: why, in a few words.
    Failed(String),
    /// Its check ended with no verdict: neither green nor red
    /// ([`NO_VERDICT`]).
    NotJudged,
}

/// A run of re-checks in hand.
#[derive(Debug, Clone)]
pub struct RecheckRun {
    /// The pieces, in the plan's order, each with its Rust's digest when the
    /// person confirmed: the code re-checked is the code that was there.
    pub pieces: Vec<(String, String)>,
    /// The current piece's index.
    pub at: usize,
    /// The current piece's command was handed to the loop to spawn.
    started: bool,
    /// What the current piece's newest check with no verdict had left when
    /// its command was started ([`harness_core::not_judged::Recheck`]): only
    /// another one says that this re-check ended so too.
    note_before: Option<harness_core::not_judged::Recheck>,
    /// Each piece done, with its outcome, in order.
    pub done: Vec<(String, Outcome)>,
    /// The person's Esc: stop after the piece in hand.
    pub esc: bool,
    /// The person stopped the running command: the piece in hand is not
    /// re-checked, and the run stops.
    cancelled: bool,
    /// When it started.
    began: Instant,
    /// The piece in hand's command ended, and the read after it failed.
    ended_unread: bool,
    /// The run was stopped while the project could not be read: why it could
    /// not, on one line.
    unread: Option<String>,
    /// The piece in hand then, when its command had not said what came of it.
    pub not_known: Option<String>,
    /// The person quit.
    quit: bool,
    /// A read failed since the person stopped the run while it waited
    /// ([`App::run_read_landed`]).
    pub(super) stop_read: bool,
}

impl RecheckRun {
    /// A run over `pieces` (id, digest), started at `now`.
    pub fn new(pieces: Vec<(String, String)>, now: Instant) -> RecheckRun {
        RecheckRun {
            pieces,
            at: 0,
            started: false,
            note_before: None,
            done: Vec::new(),
            esc: false,
            cancelled: false,
            began: now,
            ended_unread: false,
            unread: None,
            not_known: None,
            quit: false,
            stop_read: false,
        }
    }

    /// The piece in hand.
    pub fn piece(&self) -> Option<&str> {
        self.pieces.get(self.at).map(|(id, _)| id.as_str())
    }

    /// The piece in hand's command ended and the read after it failed: kept,
    /// and whether there was one. Asked only while no command runs.
    pub(super) fn own_ended_unread(&mut self) -> bool {
        self.ended_unread |= self.started;
        self.started
    }

    /// The person stopped it.
    pub(super) fn stopping(&self) -> bool {
        self.esc || self.cancelled
    }

    /// How many passed.
    pub fn passed(&self) -> usize {
        self.done
            .iter()
            .filter(|(_, o)| *o == Outcome::Passed)
            .count()
    }

    /// The pieces that failed, in order.
    pub fn failed(&self) -> Vec<&str> {
        self.of(|o| matches!(o, Outcome::Failed(_)))
    }

    /// The pieces whose check ended with no verdict, in order.
    pub fn not_judged(&self) -> Vec<&str> {
        self.of(|o| *o == Outcome::NotJudged)
    }

    fn of(&self, which: impl Fn(&Outcome) -> bool) -> Vec<&str> {
        (self.done.iter())
            .filter(|(_, o)| which(o))
            .map(|(id, _)| id.as_str())
            .collect()
    }

    /// The status line's forms, longest first.
    pub fn lines(&self) -> Vec<String> {
        let n = self.pieces.len();
        let at = (self.at + 1).min(n);
        let id = self.piece().unwrap_or_default();
        let counts = format!("{} ✓ · {} failed", self.passed(), self.failed().len());
        let (end, short_end) = if self.esc || self.cancelled {
            ("stopping after this piece", "stopping")
        } else {
            ("Esc stops after this piece", "Esc stops")
        };
        vec![
            format!("Re-checking on this computer: piece {at} of {n} — {id} · {counts} · {end}"),
            format!("Re-checking: piece {at} of {n} — {id} · {counts} · {short_end}"),
            format!("Piece {at} of {n}: {id} · {counts} · {short_end}"),
        ]
    }

    /// The end line: every piece, or how far it got when stopped.
    pub fn end_line(&self, now: Instant) -> String {
        let n = self.pieces.len();
        let passed = self.passed();
        let failed = self.failed();
        let not_judged = self.not_judged();
        let took = crate::narrate::elapsed_words(now.saturating_duration_since(self.began));
        let say = |pieces: &[&str], what: &str| match pieces {
            [] => String::new(),
            [one] => format!(" — {one} {what}: open it to see why"),
            many => format!(
                " — {} {what}: open them to see why",
                super::plan_run::named(&many.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            ),
        };
        let failed_words = say(&failed, "failed") + &say(&not_judged, "could not be judged");
        let left = n - self.done.len();
        // Stopped while the project could not be read: that, and what is not
        // known, in place of the way on, which is then another.
        let unread = (self.unread.as_deref())
            .map(|why| super::plan_run::unread_then(why, self.not_known.as_deref()));
        if let (Some(unread), true) = (&unread, left > 0) {
            let how = match (self.quit, self.cancelled) {
                (true, _) => "you quit",
                (_, true) => "you stopped the running command",
                _ => "you pressed Esc",
            };
            let rest = match left - usize::from(self.not_known.is_some()) {
                0 => String::new(),
                n => format!(", {n} not re-checked yet"),
            };
            return format!(
                "Re-check stopped ({how}) after {} of {n} pieces: {passed} checked \
                 ✓{rest}{failed_words}. {unread}",
                self.done.len()
            );
        }
        if left > 0 {
            let how = if self.cancelled {
                "you stopped the running command"
            } else {
                "you pressed Esc"
            };
            return format!(
                "Re-check stopped ({how}) after {} of {n} pieces: {passed} checked ✓, {left} not \
                 re-checked yet{failed_words}; {THE_REST}",
                self.done.len()
            );
        }
        let line = if failed_words.is_empty() {
            format!(
                "{n} piece{} checked ✓ on this computer ({took})",
                if n == 1 { "" } else { "s" }
            )
        } else {
            format!("{passed} of {n} checked ✓{failed_words}")
        };
        match unread {
            Some(unread) => format!("{line}. {unread}"),
            None => line,
        }
    }
}

impl App {
    /// The pieces whose last check was made elsewhere, in the
    /// plan's order: what the one action re-checks.
    pub fn made_elsewhere_pieces(&self) -> Vec<String> {
        self.snapshot
            .execution_order()
            .into_iter()
            .filter(|&i| {
                matches!(
                    self.files.units.get(i).map(|f| &f.state),
                    Some(UnitState::Attention(Cause::MadeElsewhere { .. }))
                )
            })
            .filter_map(|i| self.snapshot.units.get(i).map(|u| u.unit.id.clone()))
            .collect()
    }

    /// The one action is offered (the tool row's Next line and menu): two
    /// or more pieces wait for their re-check here. One alone keeps its own
    /// line naming it.
    pub fn recheck_here_offered(&self) -> usize {
        match self.made_elsewhere_pieces().len() {
            n @ 2.. => n,
            _ => 0,
        }
    }

    /// The dialog's sentences: what it does, what it costs, what it writes.
    pub(super) fn recheck_here_body(&self, pieces: &[String]) -> Vec<String> {
        let n = pieces.len();
        vec![
            format!(
                "These {n} pieces were last checked elsewhere, not in this folder on this \
                 computer. The judge checks each again here, one after another in the plan's order: it builds the piece's Rust and \
                 compares it with the C{}.",
                if self.config.allow_unsandboxed {
                    ""
                } else {
                    " in the sandbox"
                }
            ),
            "No model is used. Each piece takes from a few seconds to a minute or two; the \
             status line shows which one it is on."
                .into(),
            "A piece that fails its check does not stop the others: it shows why on its row, \
             and the end line names it. Esc stops after the piece in hand."
                .into(),
            "Writes: each piece's check and its status in the plan; changes no code.".into(),
        ]
    }

    /// The command behind the dialog's command key: one piece's Re-check,
    /// run once for each.
    pub(super) fn recheck_here_command(&self, pieces: &[String]) -> Option<String> {
        let first = pieces.first()?;
        let p = self.act_argv(Act::Verify, Some(first), None, None).ok()?;
        let line = shown_command(&p.argv, self.home(), None);
        Some(format!(
            "{} — once for each piece, in place of {first}",
            line
        ))
    }

    /// The tool row's action: its dialog, on the pieces as they are now.
    pub(super) fn ask_recheck_here(&mut self) {
        // A menu opened before the read that failed still holds it.
        if self.refused_unread() {
            return;
        }
        let pieces = self.made_elsewhere_pieces();
        if pieces.is_empty() {
            self.say("no piece waits for its re-check on this computer");
            return;
        }
        self.open_dialog(Purpose::RecheckHere(pieces));
    }

    /// The person's Run in the dialog: the run starts — after the same
    /// checks again, on the state as it is now.
    pub(super) fn recheck_here_start(&mut self, shown: Vec<String>) {
        self.refresh_holder();
        let refusal = if self.recheck_run.is_some() {
            Some(self.recheck_running().to_string())
        } else if self.plan_run.is_some() {
            Some(self.plan_running().to_string())
        } else {
            self.busy().or_else(|| self.question_open_refusal())
        };
        let title = recheck_here_words(shown.len());
        if let Some(why) = refusal {
            self.say(format!("{title}: {why}"));
            return;
        }
        // A read can fail while the dialog is open: nothing is started.
        if self.refused_unread() {
            return;
        }
        if self.made_elsewhere_pieces() != shown {
            self.say(format!(
                "{title}: the pieces changed since the dialog — press Space to see them again"
            ));
            return;
        }
        // Each piece's Rust as it is now: what its Re-check will judge.
        let mut pieces = Vec::new();
        for id in shown {
            let digest = self.snapshot.unit(&id).and_then(|u| {
                let dir = u.crate_dir.clone()?;
                harness_core::program::crate_digest_of(&u.unit, &dir).ok()
            });
            match digest {
                Some(d) => pieces.push((id, d)),
                None => {
                    self.say(format!("{title}: {id}'s Rust could not be read — press g"));
                    return;
                }
            }
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            None,
            format!(
                "re-checking {} pieces on this computer, one after another",
                pieces.len()
            ),
            None,
            runlog::Tone::Plain,
        );
        self.recheck_run = Some(RecheckRun::new(pieces, self.now));
    }

    /// The loop's step for the run (from the main loop, once nothing
    /// runs): decide the piece whose command ended once the ledger is read
    /// again, then start the next piece's — or end.
    pub fn recheck_run_step(&mut self, now: Instant) -> Command {
        loop {
            let Some(run) = self.recheck_run.as_ref() else {
                return Command::None;
            };
            if self.running {
                return Command::None;
            }
            let reading = self.load_request.is_some() || self.loading;
            // The one look: while the project cannot be read the run waits,
            // and nothing below decides or starts anything; only the person's
            // stop ends it: at once when no read is on its way, else with the
            // first that has failed since.
            if self.unread().is_some() {
                if run.stopping() && (run.stop_read || !reading) {
                    self.recheck_stopped_unread();
                    self.recheck_run_end(now);
                }
                return Command::None;
            }
            if reading {
                return Command::None;
            }
            if run.started {
                let id = run.piece().unwrap_or_default().to_string();
                let cancelled = run.cancelled;
                let outcome = self.recheck_outcome(&id, run.note_before.as_ref());
                if let Some(run) = self.recheck_run.as_mut() {
                    run.started = false;
                    if !cancelled {
                        run.done.push((id.clone(), outcome.clone()));
                        run.at += 1;
                    }
                }
                let (text, tone) = match &outcome {
                    _ if cancelled => (
                        format!("{id}: its re-check was stopped"),
                        runlog::Tone::Warn,
                    ),
                    Outcome::Passed => (
                        format!("{id} is checked on this computer ✓"),
                        runlog::Tone::Good,
                    ),
                    Outcome::Failed(why) => (format!("{id} failed: {why}"), runlog::Tone::Warn),
                    Outcome::NotJudged => (format!("{id}: {NO_VERDICT}"), runlog::Tone::Warn),
                };
                self.runlog
                    .push(runlog::Kind::Cockpit, Some(&id), text, None, tone);
            }
            let Some(run) = self.recheck_run.as_ref() else {
                return Command::None;
            };
            if run.esc || run.cancelled || run.at >= run.pieces.len() {
                self.recheck_run_end(now);
                return Command::None;
            }
            let (id, digest) = run.pieces[run.at].clone();
            let gated = self
                .act_argv(Act::Verify, Some(&id), None, None)
                .and_then(|mut p| {
                    p.shown_digest = Some(digest);
                    self.act_gate(&p).map(|()| p)
                });
            match gated {
                Ok(p) => {
                    let note = (self.snapshot.unit(&id)).and_then(|u| u.report.not_judged.clone());
                    if let Some(run) = self.recheck_run.as_mut() {
                        run.started = true;
                        run.ended_unread = false;
                        run.note_before = note;
                    }
                    return Command::Spawn(p);
                }
                Err(why) => self.recheck_not_begun(why),
            }
        }
    }

    /// What the piece's re-check left: green here, else why not. `before`:
    /// what an earlier check with no verdict had left ([`RecheckRun`]).
    fn recheck_outcome(
        &self,
        id: &str,
        before: Option<&harness_core::not_judged::Recheck>,
    ) -> Outcome {
        let i = self.snapshot.units.iter().position(|u| u.unit.id == id);
        let green = i
            .and_then(|i| self.snapshot.units.get(i))
            .is_some_and(|u| u.report.verdict.green == Some(true));
        let here = !matches!(
            i.and_then(|i| self.files.units.get(i)).map(|f| &f.state),
            Some(UnitState::Attention(_)) | Some(UnitState::Failing) | None
        );
        if green && here {
            return Outcome::Passed;
        }
        // Neither green nor red: the check before stays, and its card says
        // what stands in the way. A note an earlier check left says nothing
        // of this one, which may have crashed or been stopped.
        let not_judged = i
            .and_then(|i| self.snapshot.units.get(i))
            .and_then(|u| u.report.not_judged.as_ref())
            .is_some_and(|note| Some(note) != before);
        if not_judged {
            return Outcome::NotJudged;
        }
        let red = i
            .and_then(|i| self.snapshot.units.get(i))
            .is_some_and(|u| u.report.verdict.green == Some(false));
        if red {
            return Outcome::Failed("its check was red".into());
        }
        let exit = self
            .run
            .as_ref()
            .and_then(|r| r.exit.clone())
            .unwrap_or_else(|| "it did not finish".into());
        // It ended with neither its yes nor its no while the project could
        // not be read, usually because of that.
        let unread = self.recheck_run.as_ref().is_some_and(|r| r.ended_unread)
            && !matches!(self.ended_with(), Some(0 | plan_run::RED));
        let why = match unread {
            true => format!("; {}", plan_run::ENDED_UNREAD),
            false => String::new(),
        };
        Outcome::Failed(format!("its re-check did not finish ({exit}{why})"))
    }

    /// The run is stopped while the project cannot be read: the piece in hand
    /// by its command's own word (exit 0 it passed, exit 10 it was red), else
    /// not known. One the person stopped was not re-checked, as ever.
    fn recheck_stopped_unread(&mut self) {
        let Some(why) = self.unread_line() else {
            return;
        };
        let exit = self.ended_with();
        let Some(run) = self.recheck_run.as_mut() else {
            return;
        };
        run.unread = Some(why);
        if !std::mem::take(&mut run.started) || (run.cancelled && !run.quit) {
            return;
        }
        let id = run.piece().unwrap_or_default().to_string();
        let outcome = match exit {
            Some(0) => Outcome::Passed,
            Some(plan_run::RED) => Outcome::Failed("its check was red".into()),
            _ => {
                run.not_known = Some(id);
                return;
            }
        };
        run.done.push((id, outcome));
        run.at += 1;
    }

    /// The run's end: one line, said and kept as the last result.
    fn recheck_run_end(&mut self, now: Instant) {
        let Some(run) = self.recheck_run.take() else {
            return;
        };
        let line = run.end_line(now);
        // The start screen says how a re-check it started ended.
        self.start_recheck_ended(&run, &line);
        let all = run.passed() == run.pieces.len();
        self.runlog.push(
            runlog::Kind::Cockpit,
            None,
            line.clone(),
            None,
            if all {
                runlog::Tone::Good
            } else {
                runlog::Tone::Warn
            },
        );
        self.last = Some(line.clone());
        self.last_good = all;
        self.last_bad = !run.failed().is_empty();
        self.last_stopped = run.done.len() < run.pieces.len();
        self.last_waiting = false;
        // The status line says it ("Ready. Last: …"): no notice repeating it.
        self.notice = None;
        // The chat hears what it is owed, as it does with no run on.
        self.chat_told_unread();
    }

    /// The current piece's command could not be started, for `why`: said, and
    /// the run goes on with the next, as when a gate refuses it. It holds no
    /// exit status: the one kept is of a command before it. `false` when `p`
    /// is not of the run.
    pub(super) fn recheck_spawn_failed(&mut self, p: &Pending, why: &str) -> bool {
        let Some(run) = self.recheck_run.as_mut() else {
            return false;
        };
        let theirs = run.started && p.act == Act::Verify && p.unit.as_deref() == run.piece();
        if !theirs {
            return false;
        }
        run.started = false;
        self.recheck_not_begun(format!("it could not start: {why}"));
        true
    }

    /// The current piece cannot be re-checked now: said, and the run goes on
    /// with the next.
    fn recheck_not_begun(&mut self, why: String) {
        let Some(run) = self.recheck_run.as_mut() else {
            return;
        };
        let id = run.piece().unwrap_or_default().to_string();
        run.done.push((id.clone(), Outcome::Failed(why.clone())));
        run.at += 1;
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(&id),
            format!("{id} was not re-checked: {why}"),
            None,
            runlog::Tone::Warn,
        );
    }

    /// Esc while the run is on: it stops after the piece in hand.
    pub(super) fn recheck_run_esc(&mut self) {
        // The running line says it ("stopping after this piece"): no notice
        // over it. While the project cannot be read, that is not the line
        // shown.
        let reading = self.load_request.is_some() || self.loading;
        if let Some(run) = self.recheck_run.as_mut() {
            run.esc = true;
        }
        if reading && self.run_stops() {
            self.say_unread(RECHECK_STOPS.into());
        }
    }

    /// The person stopped the running command (or quit): the piece in hand
    /// is not re-checked, and the run ends at its next step — at once when
    /// `now_too` (quitting: there is no next step).
    pub(super) fn recheck_run_cancel(&mut self, now_too: bool) {
        let Some(run) = self.recheck_run.as_mut() else {
            return;
        };
        run.cancelled = true;
        if now_too {
            run.quit = true;
            self.recheck_stopped_unread();
            if let Some(run) = self.recheck_run.as_mut() {
                run.started = false;
            }
            self.recheck_run_end(self.now);
        }
    }

    /// The status line while the run is on, in at most `width` columns:
    /// the longest of its forms that fits, else the shortest.
    pub fn recheck_run_line_fit(&self, width: usize) -> Option<String> {
        let mut lines = self.recheck_run.as_ref()?.lines();
        if self.run_stops() {
            lines =
                vec!["The re-check is stopping · a read of the project has to end first".into()];
        } else if self.run_stands() {
            lines = vec!["The re-check waits until the project can be read · Esc stops it".into()];
        }
        let fits = lines.iter().find(|l| l.chars().count() <= width);
        fits.or(lines.last()).cloned()
    }

    /// What the loop compares to draw a frame after the run's step.
    pub fn recheck_run_face(&self) -> (Option<String>, Option<String>) {
        (self.recheck_run_line_fit(200), self.last.clone())
    }
}

#[cfg(test)]
mod tests;
