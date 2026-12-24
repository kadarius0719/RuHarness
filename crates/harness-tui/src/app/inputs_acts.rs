//! The whole program on real inputs in the cockpit (docs/topics/judge.md
//! "Many real inputs"): Check on real inputs, on the Inputs row's menu and
//! the tool row's, behind a dialog; the Inputs row's Next step and the tool
//! row's once every piece that can move is in Rust. The screen names the
//! act, never the command; the report's own words say what it found.

use super::{Act, App};
use crate::inputs::{self, NotYet, Row};
use crate::menu::Action;
use crate::next::Advice;
use crate::tree::Selection;
use harness_core::inputs_check as ic;

/// The Inputs row's Next step when every run agreed but the program was
/// run one way only, for want of features.
pub const ONE_WAY_NEXT: &str = "checked one way only — state your features to check more ways";

/// The step after the features describe more ways than the last check ran.
pub const MORE_WAYS_STEP: &str = "check the real inputs again";

impl App {
    /// Why Check on real inputs cannot run, with the way out; `None` when
    /// it can.
    pub fn inputs_not_yet(&self) -> Option<String> {
        match self.snapshot.inputs.not_yet()? {
            NotYet::NoPiece => Some("no piece is in Rust yet — accept a piece's Rust first".into()),
            NotYet::WholeProgramOff => Some(
                "the whole-program check is off — the Inputs row says how to turn it on".into(),
            ),
        }
    }

    /// The tool's configuration file, relative to the project.
    pub fn inputs_config_file(&self) -> String {
        let ledger = self.snapshot.ledger_rel();
        if ledger == harness_core::ledger::MIGRATION_DIR {
            "harness.toml".into()
        } else {
            format!("{ledger}/harness.toml")
        }
    }

    /// The person's own inputs folder, relative to the project.
    pub fn inputs_dir(&self) -> String {
        format!("{}/{}", self.snapshot.ledger_rel(), ic::INPUTS_DIR)
    }

    /// The card's context: `when` the report ran, worded as the cockpit
    /// words a time (`offset`: the local clock's, seconds east of UTC).
    pub fn inputs_card_context(&self, offset: Option<i32>) -> inputs::CardContext {
        let when = self
            .snapshot
            .inputs
            .report
            .as_ref()
            .map(|r| super::plan_report::clock_words(&r.ran_at, offset, self.runlog.wall_now()))
            .unwrap_or_default();
        inputs::CardContext {
            when,
            inputs_dir: self.inputs_dir(),
            config_file: self.inputs_config_file(),
        }
    }

    /// The act's card lines (its dialog keeps three of them): what is
    /// built, what is run, what is compared, what it writes.
    pub fn inputs_dialog_lines(&self) -> Vec<String> {
        let n = self.snapshot.inputs.in_rust;
        vec![
            format!(
                "Builds the program twice: all C, and with your {n} Rust piece{} in it.",
                if n == 1 { "" } else { "s" }
            ),
            format!(
                "Runs both on up to {} files: built-in samples, your own inputs, then the \
                 project's files.",
                ic::thousands(ic::MAX_INPUTS as u64)
            ),
            "Compares everything they print and write.".into(),
            format!(
                "Writes: {ledger}/{}, and {ledger}/{}/{}, a list of the C's functions seen to run in \
                 the runs it watched; changes no piece.",
                ic::REPORT_FILE,
                harness_core::features::FEATURES_DIR,
                harness_core::watched::FILE,
                ledger = self.snapshot.ledger_rel(),
            ),
        ]
    }

    /// The Inputs row's Next step, from its state.
    pub fn inputs_advice(&self) -> Advice {
        let read = &self.snapshot.inputs;
        let say = |text: String, action: Option<Action>| Advice {
            text,
            action,
            ..Advice::default()
        };
        let check = || Some(Action::Act(Act::CheckInputs));
        match read.row() {
            Row::NotRun => say(inputs::CHECK_NEXT.into(), check()),
            Row::RunAgain => say(format!("{} again", inputs::CHECK_NEXT), check()),
            Row::MoreWays => say(self.inputs_more_ways_next().unwrap_or_default(), check()),
            Row::NotYet(NotYet::NoPiece) => Advice {
                text: "nothing to compare yet — no piece is in Rust".into(),
                idle: true,
                ..Advice::default()
            },
            Row::NotYet(NotYet::WholeProgramOff) => say(
                "turn the whole-program check on first, as said below".into(),
                None,
            ),
            // Every run agreed, but one way only for want of features: the
            // Features row's own step (with the chat on, Propose features;
            // with it off, Write your features file), Space going there.
            Row::Agree
                if read.one_way() == Some(inputs::OneWay::NoFeatures)
                    && !self.features.no_single_main =>
            {
                Advice {
                    text: ONE_WAY_NEXT.into(),
                    ..Advice::default()
                }
                .at(Selection::Features)
            }
            // Nothing to do here: the row takes the tool's next step (the
            // cold walk of 2026-12-15: "Nothing to do — … — press Space");
            // checking again stays in its menu.
            Row::Agree => Advice {
                text: "nothing to do — check again after a change, from its menu".into(),
                idle: true,
                ..Advice::default()
            },
            Row::NoneCompared => say(
                "no run could be compared — see why below, then check again".into(),
                check(),
            ),
            // Its name may be the wrong one: the check again, no piece.
            Row::Differ if read.name_may_be_wrong => {
                say(format!("{} again", inputs::CHECK_NEXT), check())
            }
            Row::Differ => match read
                .fresh()
                .and_then(|r| r.named.as_ref())
                .and_then(|n| n.goes_away_with.first())
            {
                Some(u) => say(format!("open {u}"), Some(Action::OpenUnit(u.clone()))),
                None => say(
                    "read the differences below; the piece behind them needs a change".into(),
                    None,
                ),
            },
            Row::NoLink => say(
                "the program with your Rust pieces does not link — see why below".into(),
                None,
            ),
        }
    }

    /// The Next step when the person's features describe more ways than the
    /// last check ran (the row's [`Row::MoreWays`]): the fact, then the
    /// step — `checked one way; your features now describe 25 ways — check
    /// the real inputs again`.
    pub fn inputs_more_ways_next(&self) -> Option<String> {
        self.snapshot
            .inputs
            .more_ways_words()
            .map(|words| format!("{words} — {MORE_WAYS_STEP}"))
    }

    /// The tool row's step once every piece that can move is in Rust: the
    /// check, when it can run and its report is missing or out of date;
    /// the differences, when it is up to date and found some (Space then
    /// selects the Inputs row). `None` when it agrees or cannot run.
    pub fn inputs_tool_advice(&self) -> Option<Advice> {
        let read = &self.snapshot.inputs;
        let at_inputs = |text: String| {
            Some(
                Advice {
                    text,
                    ..Advice::default()
                }
                .at(Selection::Inputs),
            )
        };
        match read.row() {
            Row::NotRun | Row::RunAgain => Some(Advice {
                text: inputs::CHECK_NEXT.into(),
                action: Some(Action::Act(Act::CheckInputs)),
                ..Advice::default()
            }),
            Row::MoreWays => Some(Advice {
                text: self.inputs_more_ways_next().unwrap_or_default(),
                action: Some(Action::Act(Act::CheckInputs)),
                ..Advice::default()
            }),
            Row::Differ => read.fresh().and_then(|r| {
                at_inputs(format!(
                    "{} {} on real inputs — open them",
                    inputs::runs_count(r.counts.different),
                    if r.counts.different == 1 {
                        "differs"
                    } else {
                        "differ"
                    }
                ))
            }),
            Row::NoLink => at_inputs(
                "the program with your Rust pieces does not link — open the Inputs row".into(),
            ),
            Row::NoneCompared => {
                at_inputs("no run on real inputs could be compared — open the Inputs row".into())
            }
            Row::Agree | Row::NotYet(_) => None,
        }
    }

    /// After the project is read again on a check's end: when every run
    /// agreed but the program was run one way only, the status line says so
    /// (`831 runs agree, run one way only`), never more than the row.
    pub(crate) fn inputs_last_one_way(&mut self) {
        let Some(run) = self.run.as_ref().filter(|r| r.act == Act::CheckInputs) else {
            return;
        };
        if self.snapshot.inputs.one_way().is_none() {
            return;
        }
        let Some(c) = run.narrator.inputs_counts() else {
            return;
        };
        if c.different > 0 || !c.linked {
            return;
        }
        let ending = inputs::ending_words(c.runs, c.identical, c.different, c.linked);
        if let Some(last) = self.last.as_mut() {
            if !last.contains(inputs::ONE_WAY_TAIL) {
                *last = last.replacen(&ending, &format!("{ending}{}", inputs::ONE_WAY_TAIL), 1);
            }
        }
    }

    /// The finished tool's extra words when the check is up to date and
    /// every run agreed: `831 real-input runs agree with the C` — and, as
    /// the row and the status line say, `, run one way only` when the check
    /// ran the program one way only (never more than the row).
    pub fn inputs_done_words(&self) -> Option<String> {
        let read = &self.snapshot.inputs;
        (read.row() == Row::Agree)
            .then(|| read.fresh())
            .flatten()
            .map(|r| {
                let c = &r.counts;
                format!(
                    "{}{} real-input {} with the C{}",
                    // A run that could not be compared agrees with nothing.
                    if c.identical < c.runs {
                        format!("{} of ", ic::thousands(c.identical))
                    } else {
                        String::new()
                    },
                    ic::thousands(c.runs),
                    if c.runs == 1 {
                        "run agrees"
                    } else {
                        "runs agree"
                    },
                    if read.one_way().is_some() {
                        inputs::ONE_WAY_TAIL
                    } else {
                        ""
                    }
                )
            })
    }
}
