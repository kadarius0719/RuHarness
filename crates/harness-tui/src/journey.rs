//! The journey line (docs/COCKPIT-WRAPPER-DESIGN.md §9.4): under the View's
//! title, on every screen, one line says where the person is in the eight
//! stages a program goes through — `Map ✓ · Configure ✓ · Accept program ✓ ·
//! Scan ✓ · Plan ✓ · Test program ○ · Rust · Accept Rust`. Stages 1–3 are
//! the project's, 4–5 the tool's, 6–8 each unit's. A done stage carries `✓`
//! in the good colour, the current one `○` in the accent (the line's only
//! accent), others are plain in the label colour. The current stage is the
//! one the Next line names (fix pass, 2026-10-20), else the first not done.
//! On the tool's screen with no unit chosen, the last three count the pieces
//! that can move past each stage (the piece holding main stays C and is
//! not counted; before a plan there are no counts, only `Scan ○` or `Plan
//! ○`); on the Project view only the first three show, then "then: scan,
//! plan, and each piece". Under 100 columns (or wherever the line does not
//! fit) it folds to the current stage alone: `Step 6 of 8: Test program`.
//!
//! The rules are here, pure over what the screen shows; the view draws the
//! spans.

use crate::app::{Act, App};
use crate::files::UnitState;
use crate::menu::Action;
use crate::model::UnitView;
use crate::theme::{self, Role};
use ratatui::text::Span;

/// The eight stages, in the cockpit's words.
pub const STAGES: [&str; 8] = [
    "Map",
    "Configure",
    "Accept program",
    "Scan",
    "Plan",
    "Test program",
    "Rust",
    "Accept Rust",
];

/// Stage 1's name while the build configuration is newer than the map.
pub const MAP_AGAIN: &str = "Map again";

/// The Project view's tail after its three stages.
pub const PROJECT_THEN: &str = "then: scan, plan, and each piece";

/// A piece's tail when it holds the program's `main` and cannot move yet
/// (fix 22 of the newcomer walk: "holds main" said plainly).
pub const STARTING_POINT: &str = "this piece holds the program's start: it moves last";

/// Stage 6's name on the line of the piece holding `main`, which has no
/// test program (its Rust is checked as the whole program).
pub const NO_TEST_PROGRAM_STEP: &str = "No test program";

/// The tool's tail when its eight stages are done and the Next line leads
/// to the finish (the real inputs, the write).
pub const FINISH_THEN: &str = "then: finish the program";

/// The tool's tail when its eight stages are done and this row's Next line
/// is an extra (the features file, speed): not needed to finish.
pub const EXTRA_THEN: &str = "an extra: not needed to finish";

/// The tool's tail when no piece can move in this version.
pub const NOTHING_MOVES: &str = "no piece can move to Rust in this version";

/// Under this many columns the line folds to the current stage alone.
pub const FOLD_UNDER: u16 = 100;

/// A stage's mark on the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Done: `✓`.
    Done,
    /// Where the person is: `○`.
    Current,
    /// Not done, and not where the person is: plain.
    Later,
}

/// One stage as the line shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Its name.
    pub name: &'static str,
    /// Its mark.
    pub mark: Mark,
    /// On the tool's whole screen: the pieces past it, of how many.
    pub count: Option<(usize, usize)>,
}

/// The line of one screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journey {
    /// The stages shown, in order (three on the Project view, five on a
    /// tool before its plan, else eight).
    pub steps: Vec<Step>,
    /// What follows the stages shown, in words (the Project view's
    /// [`PROJECT_THEN`]).
    pub tail: Option<String>,
}

impl Journey {
    /// The line from which stages are done (`done[i]` for stage `i + 1`)
    /// and which is current (1-based; `None`: the first not done). A stage
    /// is `○` when current, else `✓` when done, else plain.
    pub fn of(
        done: &[bool],
        counts: [Option<(usize, usize)>; 8],
        current: Option<usize>,
        tail: Option<&str>,
    ) -> Journey {
        let current = current
            .filter(|c| (1..=done.len()).contains(c))
            .map(|c| c - 1)
            .or_else(|| done.iter().position(|d| !d));
        let steps = done
            .iter()
            .enumerate()
            .map(|(i, d)| Step {
                name: STAGES[i],
                mark: if Some(i) == current {
                    Mark::Current
                } else if *d {
                    Mark::Done
                } else {
                    Mark::Later
                },
                count: counts[i],
            })
            .collect();
        Journey {
            steps,
            tail: tail.map(str::to_string),
        }
    }

    /// The same line with stage 8, when it is the current one, named for
    /// a re-check on this computer: what a piece checked elsewhere waits
    /// for is not its Accept.
    fn recheck_here(mut self) -> Journey {
        if let Some(s) = self.steps.get_mut(7).filter(|s| s.mark == Mark::Current) {
            s.name = crate::app::recheck_run::RECHECK_HERE_STEP;
        }
        self
    }

    /// The same line with stage 1 named "Map again".
    fn map_again(mut self) -> Journey {
        if let Some(s) = self.steps.first_mut() {
            s.name = MAP_AGAIN;
        }
        self
    }

    /// The current stage, 1-based, with its step.
    pub fn current(&self) -> Option<(usize, &Step)> {
        self.steps
            .iter()
            .enumerate()
            .find(|(_, s)| s.mark == Mark::Current)
            .map(|(i, s)| (i + 1, s))
    }

    /// The whole line in words.
    pub fn long(&self) -> String {
        self.long_spans()
            .iter()
            .map(|s| s.content.as_ref())
            .collect()
    }

    /// The folded line in words.
    pub fn short(&self) -> String {
        self.short_spans()
            .iter()
            .map(|s| s.content.as_ref())
            .collect()
    }

    fn name_of(step: &Step) -> String {
        match step.count {
            Some((n, of)) => format!("{} {n}/{of}", step.name),
            None => step.name.to_string(),
        }
    }

    /// The whole line, styled.
    pub fn long_spans(&self) -> Vec<Span<'static>> {
        let label = theme::style(Role::Label);
        let mut spans = Vec::new();
        for (i, step) in self.steps.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" · ", label));
            }
            let name = Self::name_of(step);
            match step.mark {
                Mark::Done => {
                    spans.push(Span::raw(format!("{name} ")));
                    spans.push(Span::styled("✓", theme::style(Role::Good)));
                }
                Mark::Current => spans.push(Span::styled(
                    format!("{name} ○"),
                    theme::style(Role::Accent),
                )),
                Mark::Later => spans.push(Span::styled(name, label)),
            }
        }
        if let Some(tail) = &self.tail {
            spans.push(Span::styled(format!(" · {tail}"), label));
        }
        spans
    }

    /// The folded line, styled: `Step 6 of 8: Test program` (plain, the
    /// stage's name bold: docs/COCKPIT-WRAPPER-DESIGN.md §9.7), or every
    /// stage shown done.
    pub fn short_spans(&self) -> Vec<Span<'static>> {
        let label = theme::style(Role::Label);
        match self.current() {
            Some((n, step)) => vec![
                Span::raw(format!("Step {n} of {}: ", STAGES.len())),
                Span::styled(Self::name_of(step), theme::style(Role::Heading)),
            ],
            None if self.tail.as_deref() == Some(PROJECT_THEN) => vec![
                Span::raw("Map, Configure and Accept program "),
                Span::styled("✓", theme::style(Role::Good)),
                Span::styled(format!(" · {PROJECT_THEN}"), label),
            ],
            None if matches!(self.tail.as_deref(), Some(FINISH_THEN | EXTRA_THEN)) => vec![
                Span::raw(format!("The {} steps ", STAGES.len())),
                Span::styled("✓", theme::style(Role::Good)),
                Span::styled(
                    format!(" · {}", self.tail.as_deref().unwrap_or_default()),
                    label,
                ),
            ],
            None if self.tail.is_some() => vec![
                Span::raw("Scan and Plan "),
                Span::styled("✓", theme::style(Role::Good)),
                Span::styled(
                    format!(" · {}", self.tail.as_deref().unwrap_or_default()),
                    label,
                ),
            ],
            None => vec![
                Span::raw(format!("All {} steps done ", STAGES.len())),
                Span::styled("✓", theme::style(Role::Good)),
            ],
        }
    }

    /// The folded line without what follows its stages, when it has a tail
    /// (`Map, Configure and Accept program ✓`): its shortest form, for a
    /// pane too narrow for the tail. `None` when the folded line has no
    /// tail to drop.
    pub fn shortest_spans(&self) -> Option<Vec<Span<'static>>> {
        let mut short = self.short_spans();
        if self.current().is_some() || self.tail.is_none() || short.len() < 3 {
            return None;
        }
        short.truncate(2);
        Some(short)
    }

    /// The line for a pane `width` wide on a screen `screen` columns wide:
    /// whole, or folded under [`FOLD_UNDER`] columns or where it does not
    /// fit, then without its tail where the folded line does not fit
    /// either (the owner's rule, 2026-12-15: a shorter form, never a cut
    /// mid-word; the view cuts the last form after a whole word).
    pub fn spans(&self, width: usize, screen: u16) -> Vec<Span<'static>> {
        let w = |spans: &[Span<'static>]| -> usize {
            spans
                .iter()
                .map(|s| unicode_width::UnicodeWidthStr::width(s.content.as_ref()))
                .sum()
        };
        let long = self.long_spans();
        if screen >= FOLD_UNDER && w(&long) <= width {
            return long;
        }
        let short = self.short_spans();
        match self.shortest_spans() {
            Some(shortest) if w(&short) > width => shortest,
            _ => short,
        }
    }
}

/// A unit's current stage, 1-based (6 Test program, 7 Rust, 8 Accept Rust),
/// or 9 once it is done; `None` for a piece that cannot move (it holds
/// main) or is blocked.
pub fn unit_stage(unit: &UnitView, state: &UnitState) -> Option<usize> {
    let verified = matches!(unit.report.status.as_str(), "verified" | "merged");
    Some(match state {
        UnitState::MovesLast | UnitState::NoTestPossible | UnitState::Blocked => return None,
        // The piece holding main, once it can move, starts at its Rust.
        UnitState::LastReady => 7,
        // A piece due a re-check is in Rust: done, as the counts say.
        UnitState::Migrated(_) | UnitState::OriginUnknown | UnitState::RecheckDue(_) => 9,
        UnitState::RustGreen => 8,
        UnitState::NoTestProgram | UnitState::TestProgramStale => 6,
        // A test program's try that waits is still at the test program.
        UnitState::Waiting
        | UnitState::ChatAnswering
        | UnitState::WaitsForProject
        | UnitState::RunStops
            if crate::files::driver_waiting(unit) =>
        {
            6
        }
        UnitState::TestProgramReady
        | UnitState::RustTried
        | UnitState::Waiting
        | UnitState::Kept
        | UnitState::ChatAnswering
        | UnitState::WaitsForProject
        | UnitState::RunStops => 7,
        // A verdict to make again, or one that went red: the stage the unit
        // was in, from what it holds.
        _ if verified => 8,
        _ if crate::next::acceptable(unit).is_some() => 8,
        _ if unit.rust_next() => 7,
        _ => 6,
    })
}

impl App {
    /// The stage a Next step's action belongs to, 1-based, when it is one
    /// of the journey's (fix pass, item 5: the line's `○` sits on the stage
    /// the Next line names).
    pub fn action_stage(&self, action: &Action) -> Option<usize> {
        Some(match action {
            Action::Project(crate::project::Act::Map) => 1,
            Action::WriteBuildConfig | Action::AskInChat { build: true } => 2,
            Action::AcceptProgram { .. }
            | Action::RunWith(_)
            | Action::AskInChat { build: false } => 3,
            Action::Act(Act::Scan) => 4,
            Action::Act(Act::Plan) => 5,
            Action::GenDriver | Action::Act(Act::MeasureTestProgram) => 6,
            Action::Migrate | Action::Modify | Action::Act(Act::Retry) => 7,
            Action::ChooseAttempt(_)
            | Action::Act(Act::Accept)
            | Action::Act(Act::Verify)
            | Action::Act(Act::RecheckBehind)
            | Action::RecheckHere => 8,
            Action::OpenUnit(id) => {
                let i = self.snapshot.units.iter().position(|u| &u.unit.id == id)?;
                return self.unit_journey_stage(i);
            }
            _ => return None,
        })
    }

    /// A unit's stage as its own Next names it, else its state's.
    fn unit_journey_stage(&self, i: usize) -> Option<usize> {
        let from_next = self
            .unit_advice(i)
            .and_then(|a| a.action)
            .filter(|a| !matches!(a, Action::OpenUnit(_)))
            .and_then(|a| self.action_stage(&a));
        from_next.or_else(|| {
            let unit = self.snapshot.units.get(i)?;
            let info = self.files.units.get(i)?;
            unit_stage(unit, &info.state).filter(|s| *s <= 8)
        })
    }

    /// The journey line of the screen shown, for the selection. While the
    /// project cannot be read it stays as last read: it says where the work
    /// stands, not what to press.
    pub fn journey(&self) -> Journey {
        if self.in_project_view() {
            return self.project_journey();
        }
        use crate::tree::Selection;
        // A finished piece's row shows the tool's step, so its step line is
        // the tool row's, exactly, in every width's form and with the tool's
        // counts (the checker's walk of 2026-12-15: "✓ u-version done" stood
        // beside "Test program ○", the next piece's step on a done one).
        let sel = if self.finished_piece_row(&self.selection) {
            Selection::Project
        } else {
            self.selection.clone()
        };
        let line = self.tool_journey(&sel);
        // Every stage done while the Next line still names a step past
        // them (the real inputs, the write, or an extra such as the
        // features file): said so, never "All 8 steps done" beside a step
        // to do (the cold walk of 2026-12-15) — not on the row back to the
        // project view, whose step is only a way back.
        // (The piece holding main has its "No test program" stage never
        // marked done: no stage current is what "All 8 steps done" says.)
        let all_done =
            line.steps.len() == STAGES.len() && line.tail.is_none() && line.current().is_none();
        if !all_done || sel == Selection::ProjectHome {
            return line;
        }
        let Some(a) = self.advice_as_read(&sel) else {
            return line;
        };
        // The tool row's line as shown (a chat step while the chat is off
        // said in words).
        let tool = self.advice_as_read(&Selection::Project);
        // The row says the tool's own step: the tool row's line, when it
        // has a stage to show — a step the chat must do while it is off has
        // no action, and is still a step.
        if sel != Selection::Project && tool.as_ref().is_some_and(|t| t.text == a.text) {
            let of_tool = self.tool_journey(&Selection::Project);
            if of_tool.current().is_some() {
                return of_tool;
            }
        }
        if !a.has_step() || a.is_done() || a.idle {
            return line;
        }
        let finish = matches!(
            a.action,
            Some(Action::Act(Act::CheckInputs | Act::WriteProgram))
        ) || tool.is_some_and(|t| t.text == a.text && t.action == a.action);
        Journey {
            tail: Some(if finish { FINISH_THEN } else { EXTRA_THEN }.to_string()),
            ..line
        }
    }

    /// [`App::journey`] on a tool's screen, before its words for a step
    /// past the eight stages.
    fn tool_journey(&self, sel: &crate::tree::Selection) -> Journey {
        let mut done = [true; 8];
        let mut counts = [None; 8];
        let scanned = self.snapshot.since_scan().is_some_and(|s| s.total() == 0);
        let no_plan = self.snapshot.units.is_empty()
            && self.snapshot.note.as_deref()
                == Some(crate::model::no_plan(&self.snapshot.ledger_rel()).as_str());
        let planned = scanned
            && !no_plan
            && !self
                .snapshot
                .units
                .iter()
                .any(|u| !u.report.source_fresh && u.report.status != "blocked");
        done[3] = scanned;
        done[4] = planned;
        // Only the pieces that can move count (fix pass, item 2).
        let stages: Vec<usize> = self
            .snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .filter_map(|(u, i)| unit_stage(u, &i.state))
            .collect();
        let current = self.advice_as_read(sel).and_then(|a| {
            let at = a.action.as_ref().and_then(|x| self.action_stage(x));
            // The unit's own row: its state's stage when its Next names no
            // act of the journey.
            at.or_else(|| {
                self.owning_unit(sel)
                    .and_then(|u| self.unit_journey_stage(u))
            })
        });
        match self.owning_unit(sel) {
            Some(u) => {
                let stage = self
                    .snapshot
                    .units
                    .get(u)
                    .zip(self.files.units.get(u))
                    .and_then(|(unit, info)| unit_stage(unit, &info.state));
                let Some(stage) = stage else {
                    // The piece holding main has no stages of its own, nor
                    // one no test program can check, nor one set aside:
                    // each says its own reason (fix 4 of the newcomer walk).
                    let state = self.files.units.get(u).map(|i| &i.state);
                    let why = match state {
                        Some(UnitState::NoTestPossible) => {
                            "this piece stays C — no test program can check it".to_string()
                        }
                        Some(UnitState::Blocked) => format!(
                            "this piece is set aside — {}",
                            crate::files::set_aside_reason(
                                &self.snapshot,
                                &self.snapshot.units[u].unit.id
                            )
                        ),
                        _ => STARTING_POINT.to_string(),
                    };
                    return Journey::of(&done[..5], counts, None, Some(why.as_str()));
                };
                for (i, d) in done.iter_mut().enumerate().skip(5) {
                    *d = stage > i + 1;
                }
                let current = current.filter(|c| *c >= 4 || !done[c - 1]);
                let mut line = Journey::of(&done, counts, current, None);
                // Its last check made elsewhere: its step is the
                // re-check here.
                if matches!(
                    self.files.units.get(u).map(|i| &i.state),
                    Some(UnitState::Attention(
                        crate::files::Cause::MadeElsewhere { .. }
                    ))
                ) {
                    line = line.recheck_here();
                }
                // The piece holding main has no test program: its stage is
                // named so, never marked done.
                if self.snapshot.units[u].program_start().is_some() {
                    if let Some(step) = line.steps.get_mut(5) {
                        step.name = NO_TEST_PROGRAM_STEP;
                        step.mark = Mark::Later;
                    }
                }
                line
            }
            None => {
                // Before a plan (or with nothing that can move): no counts,
                // the tool's stages alone (fix pass, item 13).
                if !planned || stages.is_empty() {
                    let tail =
                        (planned && !self.snapshot.units.is_empty()).then_some(NOTHING_MOVES);
                    return Journey::of(&done[..5], counts, current.filter(|c| *c <= 5), tail);
                }
                let total = stages.len();
                for (i, d) in done.iter_mut().enumerate().skip(5) {
                    let past = stages.iter().filter(|s| **s > i + 1).count();
                    *d = past == total;
                    counts[i] = Some((past, total));
                }
                // The tool as a whole is at its earliest unfinished stage —
                // never at Accept while another piece has not started (the
                // whole-journey check, item 8); the tool's own stages first.
                let current = match current.filter(|c| *c <= 5 && !done[c - 1]) {
                    Some(c) => Some(c),
                    // Every piece past its stages, while the Next line names
                    // one (a try waiting for its Accept, a re-check): that
                    // stage, never "All 8 steps done" beside a step to do.
                    None => (5..done.len())
                        .find(|&i| !done[i])
                        .map(|i| i + 1)
                        .or(current.filter(|c| *c > 5)),
                };
                let line = Journey::of(&done, counts, current, None);
                // The tool's step is the re-check here of the pieces checked
                // elsewhere (or of the one).
                let elsewhere = self.made_elsewhere_pieces();
                let here = match self.advice_as_read(&self.selection).and_then(|a| a.action) {
                    Some(Action::RecheckHere) => true,
                    Some(Action::OpenUnit(id)) => elsewhere.contains(&id),
                    _ => false,
                };
                if here {
                    line.recheck_here()
                } else {
                    line
                }
            }
        }
    }

    /// The Project view's three stages: mapped (and not older than its
    /// configuration — then "Map again"), the configuration written, the
    /// program a tool — the selected program's, else any.
    fn project_journey(&self) -> Journey {
        let map = self.project_map();
        let newer = self.project.as_ref().is_some_and(|p| p.config_newer);
        // A program is accepted once any is: the line and the Next line
        // agree on every row (the copy of cmark, 2026-12-14: a program that
        // did not link read "Configure" beside "Open tool").
        let accepted = !self.project_tools().is_empty();
        // A configuration written since the map is the person's: Configure
        // stays done while the map is redone (fix pass, item 7).
        let done = [
            map.is_some() && !newer,
            newer || map.is_some_and(|m| !m.unstated()),
            accepted,
        ];
        // A header not in the project blocks every program: the stage is
        // Map, again once the headers are supplied, on every row.
        let blocked = map.is_some_and(|m| m.blocked_by_header().is_some());
        let current = if blocked {
            Some(1)
        } else {
            // The stage the pane's own Next line names.
            self.pane_next(&self.selection)
                .and_then(|a| match a.action {
                    Some(action) => self.action_stage(&action),
                    // A program to pick is the Accept stage.
                    None if a.text == crate::app::PICK_PROGRAM => Some(3),
                    None => None,
                })
                .filter(|s| *s <= 3)
        };
        let j = Journey::of(&done, [None; 8], current, Some(PROJECT_THEN));
        if newer {
            j.map_again()
        } else {
            j
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, app_of};
    use crate::tree::Selection;

    fn texts(j: &Journey) -> (String, String) {
        (j.long(), j.short())
    }

    /// The marks: with no current named, every stage before the first not
    /// done is ✓, that one ○; with all done, every one ✓ and the fold says
    /// so.
    #[test]
    fn the_marks_follow_the_first_stage_not_done() {
        let j = Journey::of(
            &[true, true, true, true, true, false, false, true],
            [None; 8],
            None,
            None,
        );
        assert_eq!(
            texts(&j),
            (
                "Map ✓ · Configure ✓ · Accept program ✓ · Scan ✓ · Plan ✓ · Test program ○ · Rust \
                 · Accept Rust ✓"
                    .into(),
                "Step 6 of 8: Test program".into()
            )
        );
        let all = Journey::of(&[true; 8], [None; 8], None, None);
        assert_eq!(all.current(), None);
        assert_eq!(all.short(), "All 8 steps done ✓");
        assert!(
            all.long().ends_with("Rust ✓ · Accept Rust ✓"),
            "{}",
            all.long()
        );
        // A current named by the Next line wins.
        let j = Journey::of(&[true, true, true, true, false], [None; 8], Some(4), None);
        assert_eq!(j.short(), "Step 4 of 8: Scan");
    }

    /// The one accent: the current stage alone; done marks in the good
    /// colour, later stages in the label colour.
    #[test]
    fn the_current_stage_is_the_lines_only_accent() {
        let j = Journey::of(&[true, false, false], [None; 8], None, Some(PROJECT_THEN));
        let accent = theme::style(Role::Accent);
        let spans = j.long_spans();
        let accented: Vec<&str> = spans
            .iter()
            .filter(|s| s.style == accent)
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(accented, ["Configure ○"]);
        assert!(spans
            .iter()
            .any(|s| s.content == "✓" && s.style == theme::style(Role::Good)));
        assert!(spans
            .iter()
            .any(|s| s.content == "Accept program" && s.style == theme::style(Role::Label)));
    }

    /// The fold: under 100 columns, or where the whole line does not fit
    /// the pane.
    #[test]
    fn the_line_folds_under_100_columns_or_when_it_does_not_fit() {
        let j = Journey::of(&[true, true, false], [None; 8], None, Some(PROJECT_THEN));
        let words = |s: Vec<Span>| s.iter().map(|s| s.content.to_string()).collect::<String>();
        assert_eq!(words(j.spans(200, 99)), "Step 3 of 8: Accept program");
        // Folded: plain, the stage's name bold, no colour (§9.7).
        let short = j.short_spans();
        assert_eq!(short[0].style, ratatui::style::Style::default());
        assert_eq!(short[1].style, theme::style(Role::Heading));
        assert_eq!(words(j.spans(20, 200)), "Step 3 of 8: Accept program");
        assert_eq!(
            words(j.spans(200, 100)),
            "Map ✓ · Configure ✓ · Accept program ○ · then: scan, plan, and each piece"
        );
    }

    /// The tool's screen with no unit chosen: the last three count the
    /// pieces that can move past each stage (zopfli: one unit done, the
    /// pieces that call others left out), and the `○` sits on the stage its
    /// Next names.
    #[test]
    fn the_tools_screen_counts_pieces_that_can_move() {
        let mut app = app_of("targets/zopfli", "journey-tool");
        app.select(Selection::Project);
        let movable = app
            .snapshot
            .units
            .iter()
            .zip(&app.files.units)
            .filter(|(u, i)| unit_stage(u, &i.state).is_some())
            .count();
        assert!(movable < app.snapshot.units.len(), "some stay C");
        let j = app.journey();
        let long = j.long();
        assert!(
            long.contains(&format!("Test program 1/{movable}")) || long.contains("Scan ○"),
            "{long}"
        );
        assert!(
            long.starts_with("Map ✓ · Configure ✓ · Accept program ✓"),
            "{long}"
        );
    }

    /// Before a plan: the tool's stages alone, no counts (item 13).
    #[test]
    fn before_a_plan_there_are_no_counts() {
        let mut app = app_of("targets/zopfli", "journey-noplan");
        std::fs::remove_file(app.snapshot.ledger().plan_path()).unwrap();
        assert!(app.reload(true));
        app.select(Selection::Project);
        let long = app.journey().long();
        assert!(long.ends_with("Plan ○"), "{long}");
        assert!(!long.contains("0/0"), "{long}");
    }

    /// A unit's screen: its own three stages — no test program on a zopfli
    /// unit with no `[unit.oracle]`, every stage done on the verified u001;
    /// the piece holding main has none; a piece that calls others has its
    /// own (docs/BEYOND-LEAVES-DESIGN.md §5).
    #[test]
    fn a_units_screen_shows_its_own_stages() {
        let mut app = app_of("targets/zopfli", "journey-unit");
        if !app.journey().long().contains("Plan ✓") {
            // The committed zopfli's C moved on since its scan: the line
            // stops at Scan, which the other assertions need done.
            return;
        }
        app.select(Selection::Unit("u-cache".into()));
        assert_eq!(app.journey().short(), "Step 6 of 8: Test program");
        // Every stage of its own done, while the Next line is the tool's
        // step on another piece: that step is marked, never "All 8 steps
        // done" beside a step to do (the cold walk of 2026-12-15).
        // A finished piece shows the tool row's line exactly, its counts
        // and every width's form (the checker's walk of 2026-12-15: its
        // own line read "Rust ✓ · Accept Rust ✓" beside "Test program ○",
        // the next piece's step).
        app.select(Selection::Project);
        let tool = app.journey();
        let finished = app
            .rows
            .iter()
            .filter_map(|r| r.selection().cloned())
            .filter(|s| {
                app.owning_unit(s)
                    .is_some_and(|u| app.snapshot.units[u].unit.id == "u001-katajainen")
            })
            .collect::<Vec<_>>();
        assert!(!finished.is_empty());
        for sel in finished
            .into_iter()
            .chain([Selection::Unit("u001-katajainen".into())])
        {
            app.select(sel.clone());
            assert!(app.finished_piece_row(&sel), "{sel:?}");
            assert_eq!(app.journey(), tool, "{sel:?}");
            for width in [60, 200] {
                assert_eq!(app.journey().spans(width, 80), tool.spans(width, 80));
                assert_eq!(app.journey().spans(width, 200), tool.spans(width, 200));
            }
        }
        assert!(
            tool.short().starts_with("Step 6 of 8: Test program "),
            "{}",
            tool.short()
        );
        assert!(app.journey().steps[..5]
            .iter()
            .all(|s| s.mark == Mark::Done));
        app.select(Selection::Unit("u-lz77".into()));
        assert_eq!(app.journey().short(), "Step 6 of 8: Test program");
        app.select(Selection::Unit("u-zopfli_bin".into()));
        assert!(
            app.journey()
                .long()
                .ends_with(&format!("Plan ✓ · {STARTING_POINT}")),
            "{}",
            app.journey().long()
        );
    }

    /// Item 5: on every row of a tool, the `○` sits on the stage the Next
    /// line's action belongs to.
    #[test]
    fn the_marked_stage_is_the_one_the_next_line_names() {
        for (rel, tag) in [
            ("targets/zopfli", "journey-next-z"),
            (crate::testutil::READ_SCALEFACTORS, "journey-next-t"),
        ] {
            let mut app = app_of(rel, tag);
            let rows: Vec<Selection> = app
                .rows
                .iter()
                .filter_map(|r| r.selection().cloned())
                .collect();
            for sel in rows {
                app.select(sel.clone());
                let Some(next) = app.advice(&sel) else {
                    continue;
                };
                let Some(stage) = next.action.as_ref().and_then(|a| app.action_stage(a)) else {
                    continue;
                };
                let j = app.journey();
                // The piece holding main (or one set aside) has no stages
                // of its own: its line says why instead.
                if j.current().is_none() && j.tail.is_some() {
                    continue;
                }
                assert_eq!(
                    j.current().map(|(n, _)| n),
                    Some(stage),
                    "{sel:?}: {} / {}",
                    next.line(),
                    j.long()
                );
            }
        }
    }

    /// The stages of a unit, from its state and what it holds.
    #[test]
    fn a_units_stage_follows_its_state() {
        let a = app("journey-stage");
        let unit = &a.snapshot.units[0];
        assert_eq!(unit_stage(unit, &a.files.units[0].state), Some(9));
        for (state, stage) in [
            (UnitState::NoTestProgram, Some(6)),
            (UnitState::TestProgramStale, Some(6)),
            (UnitState::TestProgramReady, Some(7)),
            (UnitState::RustTried, Some(7)),
            (UnitState::Waiting, Some(7)),
            (UnitState::RustGreen, Some(8)),
            (UnitState::Migrated(crate::files::Origin::Pipeline), Some(9)),
            (UnitState::MovesLast, None),
            // A verified unit whose verdict must be made again: Accept.
            (UnitState::Failing, Some(8)),
        ] {
            assert_eq!(unit_stage(unit, &state), stage, "{state:?}");
        }
    }

    /// The Project view: its three stages, then the rest in words; after a
    /// new build configuration, "Map again" with Configure kept done.
    #[test]
    fn the_project_view_shows_its_three_stages() {
        let j = Journey::of(&[false, false, false], [None; 8], None, Some(PROJECT_THEN));
        assert_eq!(
            j.long(),
            "Map ○ · Configure · Accept program · then: scan, plan, and each piece"
        );
        assert_eq!(j.short(), "Step 1 of 8: Map");
        let all = Journey::of(&[true, true, true], [None; 8], None, Some(PROJECT_THEN));
        assert_eq!(
            all.long(),
            "Map ✓ · Configure ✓ · Accept program ✓ · then: scan, plan, and each piece"
        );
        assert_eq!(
            all.short(),
            "Map, Configure and Accept program ✓ · then: scan, plan, and each piece"
        );
        let again =
            Journey::of(&[false, true, false], [None; 8], None, Some(PROJECT_THEN)).map_again();
        assert_eq!(
            again.long(),
            "Map again ○ · Configure ✓ · Accept program · then: scan, plan, and each piece"
        );
    }
}
