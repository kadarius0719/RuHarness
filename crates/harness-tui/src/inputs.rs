//! The real-inputs check as the cockpit shows it (docs/topics/judge.md
//! "Many real inputs"): what the read model takes from the ledger once per
//! read ([`read`]), the row's state ([`InputsRead::row`]) and the plain
//! words of its row, its card and its status line. What a report came to, its
//! day, what is different since and the pieces whose C was in the program are
//! said in the words of `harness state status` ([`status::real_inputs_said`]),
//! and nothing the status would not tell of a report is shown, coloured as good
//! or gone by. No word here names a command or a file kind of the harness's
//! own.

use crate::own_tests::PiecesNow;
use harness_core::adopt::Made;
use harness_core::config::TargetContext;
use harness_core::features::FeatureSnapshot;
use harness_core::inputs_check::{self as ic, Report, State, Today};
use harness_core::ledger::Ledger;
use harness_core::status::{self, Said, Worth};

/// The row's name in the tree, before its state.
pub const ROW_NAME: &str = "Inputs";

/// The card's first line, always.
pub const INTRO: &str =
    "The whole program, as C and with your Rust pieces in it, run on many real files and \
     compared.";

/// The Next step that runs the check.
pub const CHECK_NEXT: &str = "check the whole program on real inputs";

/// The prefix of every line the check's command prints: never on screen.
const COMMAND_PREFIX: &str = "inputs check: ";

/// Most differences the card lists.
pub const SHOWN_DIFFERENCES: usize = 5;

/// Most ways the card lists.
pub const SHOWN_WAYS: usize = 5;

/// Most lines of the linker's words the card shows.
pub const SHOWN_LINK_LINES: usize = 6;

/// What one read of the project knows about the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputsRead {
    /// The last report as it stands today: where it was made, and what is
    /// different since. What it found is read through [`InputsRead::fresh`]
    /// alone.
    pub today: Today,
    /// What `harness state status` says of it ([`status::real_inputs_said`]);
    /// `None` without a report.
    pub said: Option<Said>,
    /// Why the check is made again though its report is up to date and holds
    /// no difference ([`status::real_inputs_stand`]): it is from elsewhere, or
    /// leaves open that an accepted piece's C was in the program.
    pub again: Option<String>,
    /// The tool's whole-program check is set up (its arguments are in its
    /// configuration): the check runs the program those ways.
    pub whole_program_on: bool,
    /// The pieces with accepted Rust now.
    pub in_rust: usize,
    /// The person has a features file (valid or not): without one, the
    /// check runs the program one way only, its whole-program arguments.
    pub features_stated: bool,
    /// How many ways a check would run the program now, when the person's
    /// features describe a way the report's check did not run
    /// ([`more_ways`]); `None` otherwise, and whenever it cannot be told.
    pub more_ways: Option<usize>,
    /// The piece the report names for its first difference may be the wrong
    /// one ([`ic::name_may_be_wrong`]): it is not repeated, nor offered.
    pub name_may_be_wrong: bool,
}

impl Default for InputsRead {
    fn default() -> Self {
        InputsRead {
            today: Today::None,
            said: None,
            again: None,
            whole_program_on: false,
            in_rust: 0,
            features_stated: false,
            more_ways: None,
            name_may_be_wrong: false,
        }
    }
}

/// Why an up-to-date check where every run agreed ran the program one way
/// only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OneWay {
    /// The person has stated no features: the one way is the whole-program
    /// check's own arguments, and features would add more.
    NoFeatures,
    /// The person's features give that one way (or the report does not say
    /// why): said, with no reason.
    AsSetUp,
}

/// The row's word when every run agreed but the program was run one way
/// only (`Inputs — one way`).
pub const ONE_WAY_WORD: &str = "one way";

/// What the status line adds after `831 runs agree` when the check ran the
/// program one way only: never more than the row says.
pub const ONE_WAY_TAIL: &str = ", run one way only";

/// Why the check cannot run yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotYet {
    /// No piece has accepted Rust: the two programs would be the same.
    NoPiece,
    /// The whole-program check is not set up.
    WholeProgramOff,
}

/// The row's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// No report, and the check can run.
    NotRun,
    /// The check cannot run yet.
    NotYet(NotYet),
    /// Up to date, and every run that could be compared agreed.
    Agree,
    /// So too, but the C of an accepted piece was in the program.
    PieceInC,
    /// So too, but the report leaves open whether it was: check again.
    Perhaps,
    /// Up to date, and every run was skipped: nothing was compared.
    NoneCompared,
    /// Up to date, and no run was made.
    NoRun,
    /// Up to date, and a run differed.
    Differ,
    /// Up to date, and the program with the Rust pieces did not link.
    NoLink,
    /// Something the check was made of is different now; or the status does
    /// not count it as clean, for a reason that has no row of its own.
    RunAgain,
    /// So too, and it had found a difference, or did not link.
    Differed,
    /// The report was not made on this computer, or is not known to have
    /// been: what it found is not told.
    Elsewhere,
    /// There is a report, and it cannot be read.
    Unreadable,
    /// Up to date, every run agreed, but the person's features now
    /// describe a way the check did not run (stated since): check again.
    MoreWays,
}

impl Row {
    /// Its word on the tree's row, nine letters at most: an 80-column window
    /// has 18 columns for the row's label, and a longer one loses its dash.
    pub fn word(self) -> &'static str {
        match self {
            Row::NotRun => "not run",
            Row::NotYet(_) => "not yet",
            Row::Agree => "all agree",
            Row::PieceInC => "less Rust",
            Row::NoneCompared => "skipped",
            Row::Differ | Row::NoLink => "differ",
            // Each the check again; the card says which of them it is.
            Row::RunAgain | Row::Elsewhere | Row::Perhaps | Row::NoRun | Row::Unreadable => {
                "run again"
            }
            Row::Differed => "differed",
            Row::MoreWays => "more ways",
        }
    }
}

/// The read of `ctx`'s check: its report as it stands today ([`ic::today`]),
/// held to the command's own list of the pieces in Rust and their crates'
/// digests ([`ic::pieces_now`]: every accepted piece, the one holding `main`
/// included — once it is accepted the program as it stands is the one
/// cargo builds, and the report lists it), and what the status says of it, so
/// the cockpit and the command never disagree. The digests are hashed, once,
/// only when a report exists; without one, the pieces are counted the same way,
/// unhashed. `features` are the person's features as this read found them
/// ([`more_ways`]); `now` holds those digests for the read's other records.
pub fn read(
    ctx: &TargetContext,
    ledger: &Ledger,
    features: &FeatureSnapshot,
    now: &PiecesNow,
) -> InputsRead {
    // A features file there, valid or not (as the features read tells "no
    // file" from one that cannot be used): one look, no parse.
    let features_stated =
        std::fs::symlink_metadata(harness_core::features::features_path(ledger)).is_ok();
    let mut read = InputsRead {
        whole_program_on: ctx.config.oracle.contains_key("whole_program"),
        features_stated,
        ..InputsRead::default()
    };
    let there = std::fs::symlink_metadata(ic::report_path(ledger));
    if matches!(&there, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        read.in_rust = count_in_rust(ledger);
        return read;
    }
    let now = now.get_or_init(|| ic::pieces_now(ctx));
    read.in_rust = now.len();
    let today = ic::today(ctx, now);
    read.with_today(today, start(ledger).as_deref(), &ctx.ledger_rel(), features)
}

/// The plan's piece holding the program's start, judged as the program.
fn start(ledger: &Ledger) -> Option<String> {
    let plan = harness_core::plan::Plan::load(&ledger.plan_path()).ok()?;
    let start = plan
        .units
        .iter()
        .find(|u| harness_core::program::is_program_unit(u))?;
    Some(start.id.clone())
}

/// How many ways a check would run the program now, when that is more
/// than `report`'s check ran: the ways built as the check builds them
/// ([`ic::shapes`]) from the report's own whole-program way (its first,
/// which every report records) and today's `features`. `Some` only when a
/// way today is one the report does not list ([`ic::Shape::same_way`]);
/// `None` when it lists every one (one that a missing file kept from being
/// run, too: the check again could not run it either), when the features
/// cannot be used (a file with an error says its own words on the Features
/// row), or when the report does not say its whole-program way — never
/// "behind" on a guess.
pub fn more_ways(report: &Report, features: &FeatureSnapshot) -> Option<usize> {
    let FeatureSnapshot::Valid { features, .. } = features else {
        return None;
    };
    let first = report
        .shapes
        .first()
        .filter(|s| s.from.iter().any(|f| f == ic::WHOLE_PROGRAM_FROM))?;
    let (last, whole_program) = first.args.split_last()?;
    if last != harness_core::features::INPUT_ARG {
        return None;
    }
    let (now, left_out) = ic::shapes(whole_program, &features.scenarios);
    let listed = |s: &ic::Shape| report.shapes.iter().any(|r| r.same_way(s));
    now.iter()
        .any(|s| !listed(s))
        .then_some(now.len() + left_out)
}

/// `one way`, `3 ways`.
fn ways_words(n: usize) -> String {
    if n == 1 {
        ONE_WAY_WORD.to_string()
    } else {
        format!("{n} ways")
    }
}

/// The pieces with accepted Rust, as [`ic::pieces_now`] lists them (the
/// plan's execution order, none when it cannot be computed), without
/// hashing their crates.
fn count_in_rust(ledger: &Ledger) -> usize {
    let Ok(plan) = harness_core::plan::Plan::load(&ledger.plan_path()) else {
        return 0;
    };
    let Ok(order) = plan.execution_order() else {
        return 0;
    };
    order
        .into_iter()
        .filter(|u| harness_core::deps::accepted_crate(ledger, u).is_some())
        .count()
}

impl InputsRead {
    /// This read with `today`'s report and all that is worked out of it;
    /// `start`, `ledger_rel` as for [`status::real_inputs_said`].
    pub(crate) fn with_today(
        mut self,
        today: Today,
        start: Option<&str>,
        ledger_rel: &str,
        features: &FeatureSnapshot,
    ) -> InputsRead {
        // The command it ends with is not shown: the row's Next step is that
        // act.
        self.said = status::real_inputs_said(&today, start, ledger_rel, None);
        self.again = status::real_inputs_stand(&today, start).err().flatten();
        self.today = today;
        let of_report = self.fresh().map(|report| {
            let wrong = start.is_some_and(|start| ic::name_may_be_wrong(report, start));
            (more_ways(report, features), wrong)
        });
        (self.more_ways, self.name_may_be_wrong) = of_report.unwrap_or_default();
        self
    }

    /// Why the check cannot run now, the first reason first.
    pub fn not_yet(&self) -> Option<NotYet> {
        if self.in_rust == 0 {
            Some(NotYet::NoPiece)
        } else if !self.whole_program_on {
            Some(NotYet::WholeProgramOff)
        } else {
            None
        }
    }

    /// The report, when what it found may be told as it is: it was made on
    /// this computer, and what it was made of is the same now.
    pub fn fresh(&self) -> Option<&Report> {
        match &self.today {
            Today::Read(read) if read.made == Made::Here && read.state == State::Fresh => {
                Some(&read.report)
            }
            _ => None,
        }
    }

    /// The row's state.
    pub fn row(&self) -> Row {
        // A row whose step is the check, while it cannot run, says that.
        let check = |row| self.not_yet().map_or(row, Row::NotYet);
        let Some(said) = &self.said else {
            return check(Row::NotRun);
        };
        let Some(r) = self.fresh() else {
            return check(match said.worth {
                Worth::Elsewhere => Row::Elsewhere,
                Worth::Finding { .. } => Row::Differed,
                _ if self.today == Today::Unreadable => Row::Unreadable,
                Worth::Clean | Worth::Other => Row::RunAgain,
            });
        };
        if r.mixed_link.is_some() {
            Row::NoLink
        } else if r.counts.different > 0 {
            Row::Differ
        } else if ic::nothing_compared(r).is_some() {
            match r.counts.runs {
                0 => check(Row::NoRun),
                _ => Row::NoneCompared,
            }
        } else if self.again.is_some() {
            check(Row::Perhaps)
        } else if self.more_ways.is_some() {
            Row::MoreWays
        } else if said.worth == Worth::Clean {
            Row::Agree
        } else if !said.without.is_empty() {
            // The status names the piece.
            Row::PieceInC
        } else {
            check(Row::RunAgain)
        }
    }

    /// The runs of an up-to-date report agreed, whatever else the row says of
    /// it: the rows that say so, each with [`InputsRead::agree_tail`].
    fn agrees(&self) -> Option<&Report> {
        self.fresh()
            .filter(|_| matches!(self.row(), Row::Agree | Row::PieceInC | Row::Perhaps))
    }

    /// Every run agreed on an up-to-date report, but the program was run
    /// one way only (one way in the report, none left out): why, from the
    /// report and the features on disk. `None` in every other state.
    pub fn one_way(&self) -> Option<OneWay> {
        let r = self.agrees()?;
        let [way] = ic::ways_run(r)[..] else {
            return None;
        };
        if r.shapes_left_out > 0 {
            return None;
        }
        // No features now, and none of the person's ran it when it ran.
        let from_whole_program_only = way.from.iter().all(|f| f == ic::WHOLE_PROGRAM_FROM);
        Some(if !self.features_stated && from_whole_program_only {
            OneWay::NoFeatures
        } else {
            OneWay::AsSetUp
        })
    }

    /// What stands after every sentence that says the check agrees: that the
    /// program was run one way only, and the accepted pieces whose C was, or
    /// may have been, in it, as the status names them (`, run one way only,
    /// without the Rust of u-b`); empty when there is neither.
    pub fn agree_tail(&self) -> String {
        let Some(said) = self.said.as_ref().filter(|_| self.agrees().is_some()) else {
            return String::new();
        };
        let one_way = self.one_way().map_or("", |_| ONE_WAY_TAIL);
        format!("{one_way}{}", said.without)
    }

    /// The first accepted piece whose C was in the program that was compared,
    /// in the plan's order.
    pub fn first_in_c(&self) -> Option<&str> {
        let piece = self.fresh()?.pieces.iter().find(|p| p.in_use != "rust")?;
        Some(&piece.unit)
    }

    /// The row's word: [`Row::word`], or [`ONE_WAY_WORD`] when every run
    /// agreed but the program was run one way only; never `all` when some
    /// runs could not be compared.
    pub fn word(&self) -> &'static str {
        match self.row() {
            Row::Agree if self.one_way().is_some() => ONE_WAY_WORD,
            Row::Agree if self.fresh().is_some_and(|r| r.counts.skipped_total() > 0) => "agree",
            row => row.word(),
        }
    }

    /// The tree's label: `Inputs — all agree` (`Inputs — one way`).
    pub fn label(&self) -> String {
        format!("{ROW_NAME} — {}", self.word())
    }

    /// The row's state in a few words, for its hint line and card.
    pub fn state_words(&self) -> String {
        let said = || self.said.as_ref().map(Said::words).unwrap_or_default();
        match self.row() {
            Row::NotRun => "not checked yet".into(),
            Row::NotYet(NotYet::NoPiece) => "nothing to compare yet: no piece is in Rust".into(),
            Row::NotYet(NotYet::WholeProgramOff) => {
                "not set up yet: the whole-program check is off".into()
            }
            Row::Agree | Row::PieceInC | Row::Perhaps => self
                .fresh()
                .map(|r| {
                    format!(
                        "{}{}",
                        agree_words(r.counts.runs, r.counts.identical),
                        self.agree_tail()
                    )
                })
                .unwrap_or_default(),
            Row::NoneCompared | Row::NoRun => self
                .fresh()
                .and_then(ic::nothing_compared)
                .unwrap_or_default()
                .into(),
            Row::Differ => self.fresh().map(differ_words).unwrap_or_default(),
            Row::NoLink => "the program with your Rust pieces does not link".into(),
            Row::RunAgain | Row::Differed | Row::Unreadable => said(),
            Row::Elsewhere => format!("{}: check the real inputs here", said()),
            Row::MoreWays => self.more_ways_words().unwrap_or_default(),
        }
    }

    /// `checked one way; your features now describe 25 ways`: what was run
    /// and what the features describe now, when they describe more.
    pub fn more_ways_words(&self) -> Option<String> {
        let now = self.more_ways?;
        let ran = ic::ways_run(self.fresh()?).len();
        Some(format!(
            "checked {}; your features now describe {}",
            ways_words(ran),
            ways_words(now)
        ))
    }
}

/// `1 run`, `831 runs`.
pub fn runs_count(n: u64) -> String {
    format!("{} run{}", ic::thousands(n), if n == 1 { "" } else { "s" })
}

/// `3 of 831 runs differ` (`1 of 831 runs differs`).
pub fn differ_words(report: &Report) -> String {
    let c = &report.counts;
    format!(
        "{} of {} {}",
        ic::thousands(c.different),
        runs_count(c.runs),
        if c.different == 1 {
            "differs"
        } else {
            "differ"
        }
    )
}

/// A line the check printed, without the command's prefix and its first
/// letter capitalised (`Building the C program…`); any other line as it is.
pub fn message_words(text: &str) -> String {
    match text.strip_prefix(COMMAND_PREFIX) {
        Some(rest) => capitalised(rest),
        None => text.to_string(),
    }
}

/// `text` with its first letter capitalised.
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Said in the place of a name that may be wrong
/// ([`InputsRead::name_may_be_wrong`]).
const OLDER_NAME: &str =
    "An older version of the tool made this check, and the piece it named as behind the first \
     difference may be the wrong one. Run the check again.";

/// How a run of the check ended, from its `inputs-check` event's counts:
/// `831 runs agree`, `3 of 831 runs differ`, or the link that failed; never
/// that runs agree where there was none.
pub fn ending_words(runs: u64, identical: u64, different: u64, linked: bool) -> String {
    if !linked {
        "the program with your Rust pieces does not link".into()
    } else if different > 0 {
        format!(
            "{} of {} {}",
            ic::thousands(different),
            runs_count(runs),
            if different == 1 { "differs" } else { "differ" }
        )
    } else if runs == 0 {
        "no run was made".into()
    } else if identical == 0 {
        "no run could be compared".into()
    } else {
        agree_words(runs, identical)
    }
}

/// `831 runs agree`; `828 of 831 runs agree` when the rest could not be
/// compared: those are never counted as agreeing.
fn agree_words(runs: u64, identical: u64) -> String {
    match (runs, identical) {
        (1, 1) => "1 run agrees".into(),
        _ if identical < runs => {
            let verb = if identical == 1 { "agrees" } else { "agree" };
            format!(
                "{} of {} {verb}",
                ic::thousands(identical),
                runs_count(runs)
            )
        }
        _ => format!("{} agree", runs_count(runs)),
    }
}

/// The colour a card line is drawn in: a state colour sits only beside the
/// words that say the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Ordinary words.
    Plain,
    /// The good state.
    Good,
    /// The bad state.
    Bad,
    /// A state that wants a look.
    Attention,
    /// A secondary label (a list's items, the linker's words).
    Label,
}

/// One line of the card, before it is wrapped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLine {
    /// Its words.
    pub text: String,
    /// Its colour.
    pub tone: Tone,
}

/// A card line.
fn line(text: impl Into<String>, tone: Tone) -> CardLine {
    CardLine {
        text: text.into(),
        tone,
    }
}

/// What the card needs besides the read: words the screen computes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardContext {
    /// The person's own inputs folder, relative to the project.
    pub inputs_dir: String,
    /// The tool's configuration file, relative to the project.
    pub config_file: String,
    /// The step that says how the program is run
    /// ([`crate::app::typed_ask::run_step`]), for a program the project map
    /// made; `None` for one set up by hand, whose way is its file.
    pub run_step: Option<String>,
    /// The Features row takes features of this program
    /// ([`crate::app::App::takes_features`]).
    pub takes_features: bool,
}

/// The card's lines (after [`INTRO`], which the screen draws first), by
/// state. Whatever a report came to is one line, the status's words
/// ([`last_check`]); what follows it is read from the report only where
/// [`InputsRead::fresh`] gives it.
pub fn card(read: &InputsRead, cx: &CardContext) -> Vec<CardLine> {
    let mut out = Vec::new();
    let row = read.row();
    let own_inputs = || {
        line(
            format!(
                "Your own inputs go in {}: they are run first.",
                cx.inputs_dir
            ),
            Tone::Plain,
        )
    };
    if let Some(said) = &read.said {
        out.push(last_check(
            said,
            match row {
                Row::Agree => Tone::Good,
                Row::Differ | Row::NoLink => Tone::Bad,
                Row::MoreWays | Row::NotYet(_) => Tone::Plain,
                _ => Tone::Attention,
            },
        ));
    }
    match row {
        Row::NotRun => {
            out.push(line("Not checked yet.", Tone::Plain));
            out.push(own_inputs());
        }
        Row::NotYet(why) => {
            if why == NotYet::NoPiece {
                out.push(line(
                    "Nothing to compare yet: no piece is in Rust.",
                    Tone::Plain,
                ));
            }
            if !read.whole_program_on {
                out.extend(set_up_lines(cx));
            }
        }
        Row::Elsewhere => {
            out.push(line(
                "What it found is not shown, and does not count. Check the real inputs here, on \
                 this computer.",
                Tone::Plain,
            ));
            out.push(own_inputs());
        }
        Row::Unreadable => {
            out.push(line(
                "Check the real inputs again: that writes a new record in its place.",
                Tone::Plain,
            ));
            out.push(own_inputs());
        }
        Row::RunAgain | Row::Differed => {
            out.push(line("Check the real inputs again.", Tone::Plain));
            out.push(own_inputs());
        }
        Row::NoRun => out.push(own_inputs()),
        Row::MoreWays => {
            if let (Some(r), Some(now)) = (read.fresh(), read.more_ways) {
                out.push(line(
                    format!(
                        "But your features now describe {}, and that check ran the program {}: \
                         check the real inputs again to run those too.",
                        ways_words(now),
                        ways_words(ic::ways_run(r).len())
                    ),
                    Tone::Attention,
                ));
                out.push(own_inputs());
            }
        }
        Row::Agree | Row::PieceInC | Row::Perhaps | Row::NoneCompared => {
            if let Some(r) = read.fresh() {
                match row {
                    Row::PieceInC => out.push(line(
                        "Every piece whose Rust was left out is accepted, and its C was in that \
                         program instead. Re-check each one, then check the real inputs again.",
                        Tone::Plain,
                    )),
                    Row::Perhaps => out.push(line(
                        "An older version of the tool made this check, and its record leaves that \
                         open. Check the real inputs again.",
                        Tone::Plain,
                    )),
                    // The C's own reasons, by their tokens; a file that could
                    // not be used or read is none of them. The notes say why.
                    Row::NoneCompared
                        if (r.counts.skipped.iter())
                            .all(|(why, n)| *n == 0 || why.starts_with("c-"))
                            && r.counts.skipped_total() > 0 =>
                    {
                        out.push(line(
                            "The C program gave no steady answer on any of them.",
                            Tone::Plain,
                        ));
                    }
                    _ => {}
                }
                let one_way = read.one_way();
                if let Some(why) = one_way {
                    out.extend(one_way_lines(r, why, cx));
                }
                out.extend(notes(r));
                if one_way.is_none() {
                    out.extend(ways(r));
                }
                out.push(own_inputs());
            }
        }
        Row::Differ => {
            if let Some(r) = read.fresh() {
                for (n, d) in r.differences.iter().take(SHOWN_DIFFERENCES).enumerate() {
                    out.push(line(
                        format!("{}. {}", n + 1, ic::difference_words(r, d)),
                        Tone::Plain,
                    ));
                    if let Some(p) = d.parts.iter().find(|p| p.offset.is_some()) {
                        out.push(line(
                            format!("   C: {} · Rust: {}", p.c, p.rust),
                            Tone::Label,
                        ));
                    }
                }
                let shown = r.differences.len().min(SHOWN_DIFFERENCES) as u64;
                if r.counts.different > shown {
                    out.push(line(
                        format!("and {} more.", ic::thousands(r.counts.different - shown)),
                        Tone::Label,
                    ));
                }
                if read.name_may_be_wrong {
                    out.push(line(OLDER_NAME, Tone::Attention));
                } else if let Some(named) = &r.named {
                    let words = ic::named_words(named);
                    out.push(line(
                        match words.strip_prefix("It ") {
                            Some(rest) => format!("The first one {rest}"),
                            None => words,
                        },
                        Tone::Plain,
                    ));
                } else if let Some(why) = ic::unnamed_words(r) {
                    out.push(line(why, Tone::Plain));
                }
            }
        }
        Row::NoLink => {
            if let Some(r) = read.fresh() {
                out.push(line("What the linker said:", Tone::Plain));
                let words = r.mixed_link.as_deref().unwrap_or("");
                let lines: Vec<&str> = words.lines().filter(|l| !l.trim().is_empty()).collect();
                for l in lines.iter().take(SHOWN_LINK_LINES) {
                    out.push(line(format!("  {}", l.trim()), Tone::Label));
                }
                if lines.len() > SHOWN_LINK_LINES {
                    out.push(line(
                        format!("  … and {} more lines", lines.len() - SHOWN_LINK_LINES),
                        Tone::Label,
                    ));
                }
            }
        }
    }
    out
}

/// What the status says of the last check's report, whole, as a sentence: the
/// one line that says what a check came to, its day, what is different since
/// and the pieces whose C was in the program.
fn last_check(said: &Said, tone: Tone) -> CardLine {
    line(format!("{}.", capitalised(&said.words())), tone)
}

/// The card's lines when every run agreed but the program was run one way
/// only: the one way (as `Ways it was run:` words it), and, without features,
/// why and what to do, where the Features row takes them
/// ([`CardContext::takes_features`]): only then is there a thing to do, and the
/// line in the colour that wants a look. What Space does is the Next line's to
/// say, and no other line's.
fn one_way_lines(r: &Report, why: OneWay, cx: &CardContext) -> Vec<CardLine> {
    let way = (ic::ways_run(r).first().map(|s| s.words())).unwrap_or_default();
    let to_state = why == OneWay::NoFeatures && cx.takes_features;
    let mut out = vec![line(
        format!("But the program was run one way only, with {way}."),
        match to_state {
            true => Tone::Attention,
            false => Tone::Plain,
        },
    )];
    if to_state {
        out.push(line(
            "That is because you have stated no features yet: a feature that runs the program on \
             a file can add a way.",
            Tone::Plain,
        ));
        out.push(line(
            "To add ways, state your features on the Features row.",
            Tone::Plain,
        ));
    }
    out
}

/// The way out when the whole-program check is off: the run dialog, where
/// there is one; else the section to add, in the words the product uses for it
/// (verify's `[SKIP] whole-program` line, docs/topics/map.md).
fn set_up_lines(cx: &CardContext) -> Vec<CardLine> {
    let off = line(
        "Not set up yet: the whole-program check is off, so the harness does not know how your \
         program is run.",
        Tone::Plain,
    );
    if let Some(step) = &cx.run_step {
        let way = format!("To turn it on: \"{step}\", in the Enter menu of the tool's row.");
        return vec![off, line(way, Tone::Plain)];
    }
    vec![
        off,
        line(
            format!(
                "To turn it on, add the program's arguments to the end of {}:",
                cx.config_file
            ),
            Tone::Plain,
        ),
        line("  [oracle.whole_program]", Tone::Label),
        line("  args = [...]", Tone::Label),
        line("Then press g to read the project again.", Tone::Plain),
    ]
}

/// The lines that apply after an agreement: errors on both sides, skips,
/// files left out, files too large, ways left out.
fn notes(r: &Report) -> Vec<CardLine> {
    let c = &r.counts;
    let mut out = Vec::new();
    if c.identical_both_error > 0 {
        out.push(line(
            format!(
                "{} of the runs that agree ended with an error on both sides.",
                ic::thousands(c.identical_both_error)
            ),
            Tone::Plain,
        ));
    }
    let skipped = ic::skipped_words(c);
    if !skipped.is_empty() {
        out.push(line(format!("{skipped}."), Tone::Plain));
    }
    if c.inputs_left_out > 0 {
        out.push(line(
            format!(
                "{}{} more files were found than the {} a check runs: they were left out.",
                if c.inputs_count_stopped {
                    "At least "
                } else {
                    ""
                },
                ic::thousands(c.inputs_left_out as u64),
                ic::thousands(ic::MAX_INPUTS as u64)
            ),
            Tone::Plain,
        ));
    }
    if c.inputs_too_large > 0 {
        out.push(line(
            format!(
                "{} {} too large to take.",
                ic::thousands(c.inputs_too_large as u64),
                if c.inputs_too_large == 1 {
                    "file was"
                } else {
                    "files were"
                }
            ),
            Tone::Plain,
        ));
    }
    if r.shapes_left_out > 0 {
        out.push(line(
            format!(
                "{} more ways from your features were left out.",
                r.shapes_left_out
            ),
            Tone::Plain,
        ));
    }
    out
}

/// `Ways it was run:` and each way's words, at most [`SHOWN_WAYS`]; then,
/// likewise, those a missing file kept from being run.
fn ways(r: &Report) -> Vec<CardLine> {
    let (run, not_run): (Vec<_>, Vec<_>) = r.shapes.iter().partition(|s| s.was_run());
    let mut out = Vec::new();
    for (title, ways) in [
        ("Ways it was run:", run),
        (
            "Not run, for a file beside the input that could not be used:",
            not_run,
        ),
    ] {
        if ways.is_empty() {
            continue;
        }
        out.push(line(title, Tone::Plain));
        for s in ways.iter().take(SHOWN_WAYS) {
            out.push(line(format!("  {}", s.words()), Tone::Label));
        }
        if ways.len() > SHOWN_WAYS {
            out.push(line(
                format!("  and {} more", ways.len() - SHOWN_WAYS),
                Tone::Label,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_prefix_never_reaches_the_screen() {
        assert_eq!(
            message_words("inputs check: building the C program…"),
            "Building the C program…"
        );
        assert_eq!(message_words("anything else"), "anything else");
        assert_eq!(ending_words(831, 831, 0, true), "831 runs agree");
        assert_eq!(ending_words(831, 828, 0, true), "828 of 831 runs agree");
        assert_eq!(ending_words(3, 1, 0, true), "1 of 3 runs agrees");
        assert_eq!(ending_words(831, 828, 3, true), "3 of 831 runs differ");
        assert_eq!(ending_words(831, 830, 1, true), "1 of 831 runs differs");
        assert_eq!(ending_words(5, 0, 0, true), "no run could be compared");
        assert_eq!(ending_words(0, 0, 0, true), "no run was made");
        assert_eq!(
            ending_words(0, 0, 0, false),
            "the program with your Rust pieces does not link"
        );
    }

    #[test]
    fn each_word_has_nine_letters_at_most_and_its_label_fits_80_columns() {
        let words = [
            Row::NotRun,
            Row::NotYet(NotYet::NoPiece),
            Row::Agree,
            Row::PieceInC,
            Row::Perhaps,
            Row::NoneCompared,
            Row::NoRun,
            Row::Differ,
            Row::NoLink,
            Row::RunAgain,
            Row::Differed,
            Row::Elsewhere,
            Row::Unreadable,
            Row::MoreWays,
        ]
        .map(Row::word);
        for word in words.into_iter().chain(["agree", ONE_WAY_WORD]) {
            assert!(word.chars().count() <= 9, "{word}");
            // What an 80-column window has for the label, its dash included.
            let label = format!("{ROW_NAME} — {word}");
            assert!(label.chars().count() <= 18, "{label}");
        }
    }
}
