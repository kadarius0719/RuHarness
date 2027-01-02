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

    /// The card's context.
    pub fn inputs_card_context(&self) -> inputs::CardContext {
        inputs::CardContext {
            inputs_dir: self.inputs_dir(),
            config_file: self.inputs_config_file(),
            run_step: self
                .run_dialog_tool()
                .map(|id| super::typed_ask::run_step(&id)),
            takes_features: self.takes_features(),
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
            Row::NotRun | Row::Unreadable => say(inputs::CHECK_NEXT.into(), check()),
            Row::Elsewhere => say(format!("{}, on this computer", inputs::CHECK_NEXT), check()),
            Row::RunAgain | Row::Differed | Row::Perhaps | Row::NoRun => {
                say(format!("{} again", inputs::CHECK_NEXT), check())
            }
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
            // Every run agreed, but one way only for want of features, where
            // the Features row takes them ([`App::takes_features`]): the
            // Features row's own step (with the chat on, Propose features;
            // with it off, Write your features file), Space going there.
            Row::Agree
                if read.one_way() == Some(inputs::OneWay::NoFeatures) && self.takes_features() =>
            {
                Advice {
                    text: ONE_WAY_NEXT.into(),
                    ..Advice::default()
                }
                .at(Selection::Features)
            }
            // The piece whose C it was: its own re-check is there.
            Row::PieceInC => {
                let piece = read.first_in_c().unwrap_or_default().to_string();
                say(
                    format!("open {piece} — its C was in the program that was compared"),
                    Some(Action::OpenUnit(piece)),
                )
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
    /// check, when it can run and there is no report that tells how the
    /// program does here and now; the differences, when it is up to date and
    /// found some (Space then selects the Inputs row). `None` when it agrees,
    /// when it compared nothing (checking again stays on the Inputs row: it came
    /// to that on the program as it is) or cannot run.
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
            Row::NotRun
            | Row::RunAgain
            | Row::Differed
            | Row::Elsewhere
            | Row::Unreadable
            | Row::Perhaps => Some(Advice {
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
            Row::Agree | Row::PieceInC | Row::NoneCompared | Row::NoRun | Row::NotYet(_) => None,
        }
    }

    /// After the project is read again on a check's end: when the runs
    /// agreed, the status line says what stands after that in full, as the
    /// row does ([`inputs::InputsRead::agree_tail`]): `831 runs agree, run one
    /// way only, without the Rust of u-b`.
    pub(crate) fn inputs_last_in_full(&mut self) {
        let Some(run) = self.run.as_ref().filter(|r| r.act == Act::CheckInputs) else {
            return;
        };
        let tail = self.snapshot.inputs.agree_tail();
        if tail.is_empty() {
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
            if !last.contains(&tail) {
                *last = last.replacen(&ending, &format!("{ending}{tail}"), 1);
            }
        }
    }

    /// The words of a check that is up to date, was made on this computer and
    /// whose runs agreed: `831 real-input runs agree with the C`, then what
    /// the row and the status line say after it ([`inputs::InputsRead::agree_tail`]):
    /// that the program was run one way only, and the accepted pieces whose C
    /// was, or may have been, in it.
    pub fn inputs_agree_words(&self) -> Option<String> {
        let read = &self.snapshot.inputs;
        if !matches!(read.row(), Row::Agree | Row::PieceInC | Row::Perhaps) {
            return None;
        }
        let c = &read.fresh()?.counts;
        Some(format!(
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
            read.agree_tail()
        ))
    }

    /// What a finished tool's line says of the checks of the whole program: that
    /// the runs on real inputs agree ([`App::inputs_agree_words`]), and what holds
    /// a write back ([`crate::own_tests::reasons`]); `None` when neither.
    pub fn checks_end_words(&self) -> Option<String> {
        let held = self.snapshot.held_back();
        let held = (!held.is_empty()).then(|| crate::own_tests::reasons(&held));
        let words: Vec<String> = self.inputs_agree_words().into_iter().chain(held).collect();
        (!words.is_empty()).then(|| words.join("; "))
    }

    /// [`App::inputs_agree_words`] when the check counts as done: no accepted
    /// piece's C was, or may have been, in the program.
    pub fn inputs_done_words(&self) -> Option<String> {
        (self.snapshot.inputs.row() == Row::Agree)
            .then(|| self.inputs_agree_words())
            .flatten()
    }
}
