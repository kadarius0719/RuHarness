//! The speed budget's acts in the cockpit (docs/SPEED-BUDGET-DESIGN.md §2,
//! §3): Set the speed budget (a picker; Enter runs `perf budget <N|none>`),
//! Accept its speed as it is (`perf accept <piece>`, behind a dialog) and
//! Stop accepting its speed (`perf accept <piece> --undo`). Each runs the
//! `harness` program like every other act, under its writer lock; the
//! screen names the acts, never the commands.

use super::{notice, os, Act, App, Command, Menu, Mode, Pending};
use crate::menu::{item, Action, Item};
use harness_core::perf::budget::{self, AcceptRefusal, Standing};
use std::ffi::OsString;

/// The budgets the picker offers, in percent.
pub const BUDGET_CHOICES: [u32; 6] = [2, 5, 10, 20, 50, 100];

/// What a budget means, in a few words (the picker's line).
pub fn budget_meaning(percent: Option<u32>) -> String {
    match percent {
        None => "every slower piece asks for a decision until you accept it".into(),
        Some(100) => "the Rust may take up to twice the C's time".into(),
        Some(p) if p > 100 => format!(
            "the Rust may be up to {} the C",
            budget::amount(p).replace(" as slow", " as slow as")
        ),
        Some(p) => format!("the Rust may be up to {p} % slower than the C"),
    }
}

/// The picker's title.
pub const PICKER_TITLE: &str = "Set the speed budget";

/// The mark beside the budget set now.
pub const NOW_MARK: &str = "← now";

/// Why Accept its speed is greyed when the piece has no current measured
/// row: the way out.
pub const MEASURE_FIRST: &str = "Measure this piece's speed first";

/// The Accept dialog's consequence line.
pub const NOT_RAISED_AGAIN: &str =
    "It is not shown as needing a decision again unless its Rust changes or it measures \
     surely worse.";

impl App {
    /// The budget's own percent now, when its file reads.
    fn budget_now(&self) -> Option<u32> {
        self.speed.budget.as_ref().ok().and_then(|b| b.percent)
    }

    /// The argv and label of a budget act: `perf budget <value>` (`note`
    /// holds `10` or `none`), `perf accept <unit>`, `perf accept <unit>
    /// --undo`.
    pub(super) fn budget_argv(
        &self,
        act: Act,
        unit: Option<&str>,
        note: Option<&str>,
    ) -> Result<(Vec<OsString>, String), String> {
        if let Err(e) = &self.speed.budget {
            return Err(format!(
                "the budget file cannot be read ({}) — fix or remove it first",
                e.lines().next().unwrap_or_default()
            ));
        }
        let (rest, label) = match act {
            Act::SetBudget => {
                let value = note.ok_or("no budget chosen")?;
                let label = match value {
                    "none" => "Remove the speed budget".to_string(),
                    v => {
                        let n: i64 = v.parse().map_err(|_| format!("{v:?} is not a budget"))?;
                        let p = budget::check_percent(n)?;
                        format!("Set the speed budget to {}", budget::amount(p))
                    }
                };
                (
                    vec![os("perf"), os("budget"), os(value), self.target_arg()],
                    label,
                )
            }
            Act::AcceptSpeed => {
                let id = unit.ok_or("no piece")?;
                if let Err(why) = self.speed.accept_preview(id) {
                    return Err(match why {
                        AcceptRefusal::NotMeasured => MEASURE_FIRST.into(),
                        AcceptRefusal::NotSlower => {
                            "it is not slower than the C now — nothing to accept".into()
                        }
                    });
                }
                (
                    vec![os("perf"), os("accept"), os(id), self.target_arg()],
                    format!("Accept {id}'s speed as it is"),
                )
            }
            Act::UnacceptSpeed => {
                let id = unit.ok_or("no piece")?;
                let accepted = self
                    .speed
                    .budget
                    .as_ref()
                    .is_ok_and(|b| b.accepted(id).is_some());
                if !accepted {
                    return Err(format!("{id}'s speed is not accepted"));
                }
                (
                    vec![
                        os("perf"),
                        os("accept"),
                        os(id),
                        os("--undo"),
                        self.target_arg(),
                    ],
                    format!("Stop accepting {id}'s speed"),
                )
            }
            _ => return Err("not a budget act".into()),
        };
        Ok((self.harness_argv(&rest)?, label))
    }

    /// A budget act's dialog: its question, and at most three lines.
    pub(super) fn budget_words(&self, p: &Pending) -> (String, Vec<String>) {
        let unit = p.unit.as_deref().unwrap_or("the piece");
        let ledger = self.snapshot.ledger_rel();
        match p.act {
            Act::AcceptSpeed => {
                let recorded = match self.speed.accept_preview(unit) {
                    Ok(a) => format!(
                        "Records it as accepted: up to {}.",
                        budget::accepted_highs(&a)
                    ),
                    Err(_) => "Records it as accepted with today's figures.".into(),
                };
                (
                    format!("Accept {unit}'s speed as it is?"),
                    vec![
                        recorded,
                        NOT_RAISED_AGAIN.into(),
                        "To undo it: Stop accepting its speed, on its menu.".into(),
                    ],
                )
            }
            Act::UnacceptSpeed => (
                format!("Stop accepting {unit}'s speed?"),
                vec![
                    "Removes its acceptance: it needs a decision again while it is slower than the C."
                        .into(),
                    format!("Writes: {ledger}/perf/budget.toml."),
                ],
            ),
            _ => (
                format!("{}?", p.label),
                vec![format!("Writes: {ledger}/perf/budget.toml.")],
            ),
        }
    }

    /// A budget act's card (`i` in its dialog): what it is at length.
    pub(super) fn budget_card(&self, act: Act) -> Vec<String> {
        let ledger = self.snapshot.ledger_rel();
        match act {
            Act::AcceptSpeed | Act::UnacceptSpeed => vec![
                "Accepting a piece's speed says its Rust is fast enough for you as it is, even \
                 though it is slower than the C."
                    .into(),
                "The figures of today's measurement are kept with it: the high end on each \
                 workload. Speed raises the piece again only when its Rust changes, or when it \
                 measures surely slower than that."
                    .into(),
                "It changes nothing in the program and no measurement: it is a note of your \
                 choice, which Stop accepting its speed removes."
                    .into(),
                format!("Written in {ledger}/perf/budget.toml."),
            ],
            _ => budget_picker_card(&ledger),
        }
    }

    /// The Speed row's "Set the speed budget…" item: opens the picker;
    /// greyed while a command runs or another holds the writer lock.
    pub(crate) fn budget_item(&self) -> Item {
        let mut it = item("Set the speed budget…", Action::BudgetPicker, None);
        it.greyed = if self.running {
            Some("a command is running (one at a time)".into())
        } else {
            self.busy().or_else(|| match &self.speed.budget {
                Err(e) => Some(format!(
                    "the budget file cannot be read ({}) — fix or remove it first",
                    e.lines().next().unwrap_or_default()
                )),
                Ok(_) => None,
            })
        };
        it
    }

    /// The picker: each budget with what it means, `No budget`, the one set
    /// now marked and highlighted. Enter runs it; Esc changes nothing.
    pub(crate) fn open_budget_picker(&mut self) {
        self.refresh_holder();
        self.mode = Mode::Menu(self.budget_picker());
    }

    /// The picker's menu.
    pub(crate) fn budget_picker(&self) -> Menu {
        let now = self.budget_now();
        let mut choices: Vec<Option<u32>> = BUDGET_CHOICES.iter().map(|p| Some(*p)).collect();
        // A budget set on the command line that the picker does not list:
        // shown in its place, marked.
        if let Some(p) = now.filter(|p| !BUDGET_CHOICES.contains(p)) {
            let at = choices
                .iter()
                .position(|c| c.is_some_and(|c| c > p))
                .unwrap_or(choices.len());
            choices.insert(at, Some(p));
        }
        choices.push(None);
        let width = choices
            .iter()
            .map(|c| choice_name(*c).chars().count())
            .max()
            .unwrap_or(0);
        let mut items: Vec<Item> = choices
            .iter()
            .map(|c| {
                let name = choice_name(*c);
                let pad = " ".repeat(width - name.chars().count());
                let mark = if *c == now {
                    format!("  {NOW_MARK}")
                } else {
                    String::new()
                };
                let mut it = item(
                    format!("{name}{pad}  {}{mark}", budget_meaning(*c)),
                    Action::Budget(*c),
                    None,
                );
                if *c != now {
                    let value = c.map_or("none".to_string(), |p| p.to_string());
                    match self.act_argv(Act::SetBudget, None, None, Some(&value)) {
                        Ok(p) => it.pending = Some(p),
                        Err(why) => it.greyed = Some(why),
                    }
                    if let Some(why) = self.busy() {
                        it.greyed = Some(why);
                    }
                }
                it
            })
            .collect();
        let focus = choices.iter().position(|c| *c == now).unwrap_or(0);
        items.push(item("What is this?", Action::ExplainBudget, Some("i")));
        Menu {
            items,
            focus,
            footer: None,
            reason: None,
            title: Some(PICKER_TITLE.into()),
            note: vec!["How much slower than the C may the Rust be?".into()],
        }
    }

    /// A picker's choice: the budget it names set now (no dialog: the
    /// picker is the choice, and Esc there changes nothing); the one set
    /// already changes nothing.
    pub(crate) fn budget_chosen(&mut self, it: &Item, choice: Option<u32>) -> Command {
        if choice == self.budget_now() {
            self.notice = notice(match choice {
                Some(p) => format!("The speed budget stays {}", budget::amount(p)),
                None => "No speed budget is set — nothing changed".to_string(),
            });
            return Command::None;
        }
        let Some(p) = it.pending.clone() else {
            return Command::None;
        };
        match self.confirm_gate(&p) {
            Ok(()) => Command::Spawn(p),
            Err(why) => {
                self.notice = notice(format!("{}: {why}", p.label));
                Command::None
            }
        }
    }

    /// The picker's "What is this?": its card, Esc back to the picker.
    pub(crate) fn explain_budget(&mut self) {
        let back = Some(Box::new(Mode::Menu(self.budget_picker())));
        self.mode = Mode::Explain {
            title: PICKER_TITLE.into(),
            lines: budget_picker_card(&self.snapshot.ledger_rel()),
            scroll: 0,
            back,
        };
    }

    /// The items a piece's menu gains for its speed against the budget:
    /// Accept its speed as it is (raised, slower than accepted, or lapsed;
    /// greyed with the way out when it has no current measured row), Stop
    /// accepting its speed (an acceptance on record).
    pub(crate) fn budget_unit_items(&self, id: &str, items: &mut Vec<Item>) {
        let Some(s) = self.speed.standing(id) else {
            return;
        };
        let unit = self.snapshot.unit(id);
        if s.standing.raised() {
            let mut it = item(
                Act::AcceptSpeed.label(),
                Action::Act(Act::AcceptSpeed),
                None,
            );
            match self.act_argv(
                Act::AcceptSpeed,
                unit.map(|u| u.unit.id.as_str()),
                None,
                None,
            ) {
                Ok(p) => it.pending = Some(p),
                Err(why) => it.greyed = Some(why),
            }
            if let Some(why) = self.busy() {
                it.greyed = Some(why);
            }
            items.push(it);
        }
        if s.entry.is_some() && s.standing != Standing::Raised {
            let mut it = item(
                Act::UnacceptSpeed.label(),
                Action::Act(Act::UnacceptSpeed),
                None,
            );
            match self.act_argv(
                Act::UnacceptSpeed,
                unit.map(|u| u.unit.id.as_str()),
                None,
                None,
            ) {
                Ok(p) => it.pending = Some(p),
                Err(why) => it.greyed = Some(why),
            }
            if let Some(why) = self.busy() {
                it.greyed = Some(why);
            }
            items.push(it);
        }
    }
}

/// A picker line's name: `10 %`, or `No budget`.
fn choice_name(c: Option<u32>) -> String {
    match c {
        Some(p) => format!("{p} %"),
        None => "No budget".into(),
    }
}

/// The picker's card: what the budget is, at length.
pub fn budget_picker_card(ledger: &str) -> Vec<String> {
    vec![
        "The speed budget says how much slower than the C the Rust may be, for the whole \
         program."
            .into(),
        "Below it nothing needs a decision. Above it, each piece that costs the time is shown \
         as needing a decision until you make it faster or accept its speed as it is."
            .into(),
        "With no budget, every piece that is surely slower than the C needs a decision the same \
         way."
            .into(),
        "The smallest budget is 2 %: under it Speed already says \"about as fast\".".into(),
        "Changing it measures nothing and changes no row: the Speed view reads the rows it has \
         against the new budget."
            .into(),
        format!("Written in {ledger}/perf/budget.toml."),
    ]
}
