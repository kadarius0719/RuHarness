//! The two lines of `harness state status` on the checks of the whole
//! program: many real inputs ([`crate::inputs_check`]) and the project's own
//! tests ([`crate::own_tests`]). Each is made from the check's own report and
//! what is on disk today, and says no more than those hold
//! (docs/SCHEMAS.md "What the status says of the two checks of the whole
//! program").

use crate::adopt::Made;
use crate::deps::Lookup;
use crate::inputs_check::{self as ic, thousands, Piece, Since, State};
use crate::ledger::Ledger;
use crate::own_tests::{self as ot, Outcome, SuiteText, SuiteToday};
use crate::runtime_view::command_line;
use crate::text::safe_line;
use crate::TargetContext;
use std::collections::BTreeMap;

/// The widest a line is while it can be said shorter: 100 columns with
/// `status: ` before it.
const COLUMNS: usize = 92;
/// Longest name shown, in characters: a report may be somebody else's.
const NAME_CHARS: usize = 32;
/// The same where a line has no room for that.
const SHORT_NAME_CHARS: usize = 12;
/// The same where there is no room for that either.
const SHORTEST_NAME_CHARS: usize = 6;

/// The lines on both checks, each only when its report is there. `lookup` is
/// the reading of the pieces the caller made: a crate it hashed already is not
/// hashed again, and nothing is hashed when neither report is there.
pub fn whole_check_lines(ctx: &TargetContext, lookup: &Lookup<'_>) -> Vec<String> {
    let ledger = Ledger::of(ctx);
    let there = |path| std::fs::symlink_metadata(path).is_ok();
    if !there(ic::report_path(&ledger)) && !there(ot::report_path(&ledger)) {
        return Vec::new();
    }
    let now = ic::pieces_now_in(ctx, lookup);
    let start = (lookup.plan().units.iter()).find(|u| crate::program::is_program_unit(u));
    let (rel, tool) = (ctx.ledger_rel(), ctx.tool.as_deref());
    let lines = [
        real_inputs_line(&ic::today(ctx, &now), start.map(|u| &*u.id), &rel, tool),
        own_tests_line(&ot::today(ctx, &now), &rel, tool),
    ];
    lines.into_iter().flatten().collect()
}

/// The line on the check on many real inputs; `None` without a report.
/// `start` is the plan's piece holding the program's start, `ledger_rel` the
/// ledger from the project's folder, `tool` the mapped tool open.
pub fn real_inputs_line(
    today: &ic::Today,
    start: Option<&str>,
    ledger_rel: &str,
    tool: Option<&str>,
) -> Option<String> {
    let of = "real inputs";
    let read = match today {
        ic::Today::None => return None,
        ic::Today::Unreadable => {
            let path = format!("{ledger_rel}/{}", ic::REPORT_FILE);
            return Some(format!("{of}: its record could not be read: {path}"));
        }
        ic::Today::Read(read) => read,
    };
    let again = command_line(INPUTS, tool);
    Some(fit(real_inputs_lines(read, start, &again), &again, INPUTS))
}

/// Every line that could be said of this report, the longest first: each says
/// what the one before it does, or less. `again`: the command.
fn real_inputs_lines(read: &ic::ReportToday, start: Option<&str>, again: &str) -> Vec<String> {
    let report = &read.report;
    let plain = days([report.ran_at.as_str()]);
    let day = format!("{plain} UTC");
    let found = match (&report.mixed_link, report.counts.different) {
        (Some(_), _) => Some("the program did not link".to_string()),
        (None, 0) => None,
        (None, n) => Some(format!("{} of {} differed", thousands(n), runs(report))),
    };
    let said = match (read.made, read.state) {
        (Made::CameWith, _) => vec![format!("a report {CAME}: {again}")],
        (Made::NotKnown, _) => vec![
            format!("a report {NOT_KNOWN}: {again}"),
            format!("it is not known where the report was made: {again}"),
        ],
        (Made::Here, State::Fresh | State::None) => current_words(report, start, &plain),
        (Made::Here, state) => {
            // The README's words for both ways of being out of date.
            let what = match state != State::OtherFiles && read.since.only_order {
                true => "the plan's order changed",
                false => LAST_CHANGE,
            };
            match &found {
                Some(found) => vec![
                    format!("{found} ({day}); not run since {what}: {again}"),
                    format!("{found} before {what} ({plain}): {again}"),
                    format!("{found} before {what}: {again}"),
                    format!("{found} before {LAST_CHANGE}: {again}"),
                    format!("{found} {LAST_RUN}: {again}"),
                ],
                None => vec![
                    format!("not run since {what} (run {day}): {again}"),
                    format!("not run since {what} (run {plain}): {again}"),
                    format!("not run since {what}: {again}"),
                ],
            }
        }
    };
    said.into_iter()
        .map(|s| format!("real inputs: {s}"))
        .collect()
}

const INPUTS: &str = "inputs check";
const OWN: &str = "own-tests run";
const CAME: &str = "came with this project";
const NOT_KNOWN: &str = "not known to have been made on this computer";
const SAME: &str = "; the pieces' Rust is the same since";
const SAME_SHORT: &str = "; the Rust is the same since";
/// The README's words, true of whatever changed.
const LAST_CHANGE: &str = "the last change";
/// True of any result that is not of today's Rust and today's suite.
const LAST_RUN: &str = "when last run";

/// "1 run", "5,784 runs".
fn runs(report: &ic::Report) -> String {
    match report.counts.runs {
        1 => "1 run".into(),
        n => format!("{} runs", thousands(n)),
    }
}

/// What a report that is up to date says, the longest first: the exported
/// README's words, then the same in fewer. `day`: when it was made.
fn current_words(report: &ic::Report, start: Option<&str>, day: &str) -> Vec<String> {
    let c = &report.counts;
    // The program cargo built, in an older report: what stands there of a
    // piece does not tell whether its Rust was in it ([`Piece::in_use`]).
    let doubt = report.mixed_link.is_none() && report.pieces.iter().any(|p| start == Some(&p.unit));
    let without = match (missing(&report.pieces), doubt) {
        (None, _) => String::new(),
        (Some(pieces), false) => format!(", without the Rust of {pieces}"),
        (Some(pieces), true) => format!(", perhaps without the Rust of {pieces}"),
    };
    let result = match ic::nothing_compared(report) {
        Some(words) => words.to_string(),
        None => crate::export::readme_real_inputs(report).result,
    };
    let one_result = report.shapes.iter().filter(|s| s.one_result == Some(true));
    let remark = match (ic::one_result_remark(report), one_result.count()) {
        (None, _) => String::new(),
        (Some(_), n) if n == report.shapes.len() => {
            ", and every input gave the same output".to_string()
        }
        (Some(_), n) => format!(
            ", and in {n} of {} forms every input gave the same output",
            report.shapes.len()
        ),
    };
    let differ = || {
        let s = if c.different == 1 { "s" } else { "" };
        format!("{} of {} differ{s}", thousands(c.different), runs(report))
    };
    let not_compared = |n: u64| format!("{} could not be compared", thousands(n));
    let short = match (c.different, c.skipped_total()) {
        _ if report.mixed_link.is_some() || ic::nothing_compared(report).is_some() => {
            result.clone()
        }
        (0, 0) if c.runs == 1 => format!("1 run, it agrees{remark}"),
        (0, 0) => format!("{}, all agree{remark}", runs(report)),
        (0, skipped) => format!(
            "{}, {} agree, {}{remark}",
            runs(report),
            thousands(c.identical),
            not_compared(skipped)
        ),
        (_, 0) => differ(),
        (_, skipped) => format!("{}, {}", differ(), not_compared(skipped)),
    };
    let mut results = vec![result, short];
    if report.mixed_link.is_none() && c.different > 0 && c.skipped_total() > 0 {
        results.push(differ());
    }
    let mut said = Vec::new();
    for result in results {
        let line = format!("{} ({day} UTC){without}", safe_line(&result));
        let same = [SAME, SAME_SHORT].map(|same| format!("{line}{same}"));
        said.extend(same.into_iter().chain([line]));
    }
    // And, before anything is wider than it has to be, a day without whose.
    let shortest = said.last().map(|l| l.replacen(" UTC)", ")", 1));
    said.extend(shortest);
    said
}

/// The first of `lines` (the longest first) that is no wider than
/// [`COLUMNS`]. The command to run, which stands in them as it has to be typed
/// (`again`: a tool's name, a folder's whole path), is never cut: where it
/// leaves no line that fits, they are measured with `harness <what>` in its
/// place, so that a long path takes the room of no words. The last line when
/// none fits then either.
fn fit(lines: Vec<String>, again: &str, what: &str) -> String {
    let plain = format!("harness {what}");
    let columns = |line: &str| line.chars().count() <= COLUMNS;
    let fits = (lines.iter().position(|l| columns(l)))
        .or_else(|| {
            lines
                .iter()
                .position(|l| columns(&l.replacen(again, &plain, 1)))
        })
        .unwrap_or(lines.len().saturating_sub(1));
    lines.into_iter().nth(fits).unwrap_or_default()
}

/// The day of each of these times: "2026-12-26", or the first and the last,
/// "2026-12-20 to 2026-12-26". They are UTC's, which is not always this
/// computer's: a line says so while it has the room.
fn days<'a>(times: impl IntoIterator<Item = &'a str>) -> String {
    let mut days: Vec<String> = times
        .into_iter()
        .map(|t| safe_line(t.get(..10).unwrap_or("no date")))
        .collect();
    days.sort();
    match (days.first(), days.last()) {
        (Some(a), Some(b)) if a != b => format!("{a} to {b}"),
        (Some(day), _) => day.clone(),
        _ => String::new(),
    }
}

/// The first `chars` characters of `name`, as a line shows it.
fn shown(name: &str, chars: usize) -> String {
    let mut out: String = safe_line(name).chars().take(chars).collect();
    if name.chars().count() > chars {
        out.push('…');
    }
    out
}

/// The pieces of `pieces` whose C was in the program: the one, or how many.
fn missing(pieces: &[Piece]) -> Option<String> {
    let c = pieces.iter().filter(|p| p.in_use != "rust");
    let c: Vec<&str> = c.map(|p| p.unit.as_str()).collect();
    match c.as_slice() {
        [] => None,
        [one] => Some(shown(one, NAME_CHARS)),
        several => Some(format!("{} pieces", several.len())),
    }
}

/// "before the Rust of 3 pieces changed", all of it, in fewer words, and in
/// the fewest: each true of every one of `since`, none of which is the same
/// as it was. That the Rust changed is said only where a piece that was in
/// Rust has other Rust now: a piece that came into Rust or left it changed
/// nothing of what ran.
fn before(since: &[Since]) -> [String; 3] {
    let least = match since.iter().all(|s| s.changed > 0) {
        true => "before the Rust changed".to_string(),
        false => format!("before {LAST_CHANGE}"),
    };
    let first = since.first().copied().unwrap_or_default();
    if first.is_same() || since.iter().any(|s| *s != first) {
        return [least.clone(), least.clone(), least];
    }
    if first.only_order {
        let order = "before the plan's order changed".to_string();
        return [order.clone(), order, least];
    }
    let pieces = |n: usize| format!("{n} piece{}", if n == 1 { "" } else { "s" });
    let (mut said, mut how) = (Vec::new(), Vec::new());
    for (n, words, short) in [
        (first.changed, "changed", "changed"),
        (first.came, "came into Rust", "came"),
        (first.left, "left Rust", "left"),
    ] {
        if n > 0 {
            let of = if short == "changed" {
                "the Rust of "
            } else {
                ""
            };
            said.push(format!("{of}{} {words}", pieces(n)));
            how.push(short);
        }
    }
    // "a", "a and b", "a, b and c".
    let list = |words: &[String], and: &str| match words {
        [rest @ .., last] if !rest.is_empty() => format!("{} {and} {last}", rest.join(", ")),
        _ => words.concat(),
    };
    let long = format!("before {}", list(&said, "and"));
    let short = match how.len() {
        1 => long.clone(),
        _ => {
            let how: Vec<String> = how.iter().map(|h| h.to_string()).collect();
            let all = pieces(first.changed + first.came + first.left);
            format!("before {all} {}", list(&how, "or"))
        }
    };
    [long, short, least]
}

/// Which of several programs held a piece's C.
enum InC {
    /// None did.
    NoneOf,
    /// Each did: the piece, or how many, when that is the same for all.
    Each(Option<String>),
    /// Some did, and others held the Rust of every piece.
    SomeOf,
}

fn in_c(suites: &[&SuiteToday]) -> InC {
    let mut c = suites.iter().map(|s| missing(&s.report.accepted));
    let first = c.next().flatten();
    let rest: Vec<Option<String>> = c.collect();
    if rest.iter().any(|m| m.is_some() != first.is_some()) {
        return InC::SomeOf;
    }
    match first.is_some() {
        false => InC::NoneOf,
        true if rest.iter().all(|m| *m == first) => InC::Each(first),
        true => InC::Each(None),
    }
}

/// How `suites`, which did not pass and are not as they were, did not pass,
/// each word true of every one of them; `None` where they have no more in
/// common than that. `on` is the day in brackets. What the Rust is called:
/// "older" only where Rust that ran is another now, and "the Rust", with
/// nothing after it, only where no piece's C was in the program.
fn did_not_pass(
    suites: &[&SuiteToday],
    since: &[Since],
    room: Room,
    day: Option<&str>,
    on: &str,
) -> Option<String> {
    let all = |is: fn(&SuiteToday) -> bool| suites.iter().all(|s| is(s));
    let c = in_c(suites);
    if all(|s| s.since.changed > 0) {
        return match (c, day) {
            (InC::NoneOf, Some(day)) => Some(format!("did not pass with the Rust of {day}")),
            (InC::NoneOf, None) => Some("did not pass with older Rust".into()),
            (InC::Each(_), Some(day)) if !room.is_cut() => {
                Some(format!("did not pass with some of the Rust of {day}"))
            }
            _ => None,
        };
    }
    if room.is_cut() {
        return None;
    }
    if all(|s| s.since.is_same()) {
        return match (c, day) {
            (InC::Each(_), _) => Some(format!("did not pass with some of the Rust{on}")),
            (InC::NoneOf, _) if all(|s| s.text == SuiteText::Gone) => {
                Some(format!("did not pass with the Rust{on}"))
            }
            (InC::NoneOf, Some(day)) if all(|s| s.text == SuiteText::Changed) => {
                Some(format!("did not pass with the Rust, as written {day}"))
            }
            _ => None,
        };
    }
    // Pieces came into Rust or left it, or the plan's order is another.
    if since.iter().any(|s| *s != since[0]) {
        return None;
    }
    let [long, short, _] = before(since);
    Some(match room {
        Room::All if !on.is_empty() => format!("did not pass{on}, {long}"),
        Room::Less if !on.is_empty() => format!("did not pass{on}, {short}"),
        _ => format!("did not pass {short}"),
    })
}

/// What a suite's last result is worth, in the order a line says them: what a
/// person has to look at first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Worth {
    /// It does not pass with the Rust as it is.
    Finding,
    /// It did not pass with the Rust as it was, or as the suite was written;
    /// or whether the suite still says that cannot be read.
    OldFinding,
    /// It did not pass with the Rust, and the file no longer has it.
    GoneFinding,
    /// Another result, of other Rust.
    Old,
    /// Another result, of a suite written otherwise.
    Rewritten,
    /// It said nothing of the Rust.
    NoWord,
    /// The file has it, the report does not.
    NoResult,
    /// It came with the project.
    CameWith,
    /// It is not known to have been made here.
    NotKnown,
    /// The file it would be held to cannot be read.
    NotHeld,
    /// It is ready, and no piece was in Rust.
    Ready,
    /// It passes, and the Rust of a piece was not in the program.
    PassWithout,
    /// It passes.
    Pass,
    /// The file no longer has it.
    Gone,
}

impl Worth {
    /// Whether what is said of it says when it ran.
    fn has_a_day(self) -> bool {
        !matches!(
            self,
            Worth::NoResult | Worth::CameWith | Worth::NotKnown | Worth::NotHeld
        )
    }

    /// Whether running the tests again would tell something, or take a
    /// finding of a suite that is gone out of the report: the line then gives
    /// the command. `in_file`: how many suites the person's file holds; with
    /// none the command runs nothing, and takes nothing out.
    fn asks(self, in_file: Option<usize>) -> bool {
        in_file != Some(0)
            && !matches!(
                self,
                Worth::Finding | Worth::Ready | Worth::PassWithout | Worth::Pass | Worth::Gone
            )
    }
}

fn worth(s: &SuiteToday) -> Worth {
    match s.made {
        Made::CameWith => return Worth::CameWith,
        Made::NotKnown => return Worth::NotKnown,
        Made::Here => {}
    }
    let finding = s.report.outcome == Outcome::RustDoesNotPass;
    match (s.text, s.since.is_same()) {
        (SuiteText::Gone, _) if finding => return Worth::GoneFinding,
        (SuiteText::Gone, _) => return Worth::Gone,
        (SuiteText::Changed | SuiteText::NotKnown, _) | (_, false) if finding => {
            return Worth::OldFinding
        }
        (_, false) => return Worth::Old,
        (SuiteText::Changed, true) => return Worth::Rewritten,
        (SuiteText::NotKnown, true) => return Worth::NotHeld,
        (SuiteText::Same, true) => {}
    }
    match s.report.outcome {
        Outcome::RustDoesNotPass => Worth::Finding,
        Outcome::Passes if s.not_in_it().is_empty() => Worth::Pass,
        Outcome::Passes => Worth::PassWithout,
        Outcome::NothingInRust if s.report.accepted.is_empty() => Worth::Ready,
        _ => Worth::NoWord,
    }
}

/// The line on the project's own tests; `None` without a report. `ledger_rel`
/// and `tool` as for [`real_inputs_line`].
pub fn own_tests_line(today: &ot::Today, ledger_rel: &str, tool: Option<&str>) -> Option<String> {
    let of = "own tests";
    let path = || format!("{ledger_rel}/{}/{}", ot::DIR, ot::REPORT_FILE);
    let read = match today {
        ot::Today::None => return None,
        ot::Today::Unreadable => {
            return Some(format!("{of}: the report cannot be read: {}", path()))
        }
        ot::Today::Newer => {
            let words = "the report is of a newer version than this harness reads";
            return Some(format!("{of}: {words}: {}", path()));
        }
        ot::Today::Read(read) => read,
    };
    let command = command_line(OWN, tool);
    Some(fit(own_tests_lines(read, &command), &command, OWN))
}

/// The groups a line speaks of, in its order: the results that are worth the
/// same.
fn groups_of(read: &ot::ReportToday) -> BTreeMap<Worth, Vec<&SuiteToday>> {
    let mut by: BTreeMap<Worth, Vec<&SuiteToday>> = BTreeMap::new();
    for suite in &read.suites {
        by.entry(worth(suite)).or_default().push(suite);
    }
    if !read.no_result.is_empty() {
        by.insert(Worth::NoResult, Vec::new());
    }
    by
}

/// Every line that could be said of this report, the longest first, and after
/// those that say everything those that say how much they do not show.
fn own_tests_lines(read: &ot::ReportToday, command: &str) -> Vec<String> {
    let of = "own tests";
    let by = groups_of(read);
    // Every result in the line is of the Rust as it is, made here.
    let all_same = (read.suites.iter()).all(|s| s.made == Made::Here && s.since.is_same());
    let told = [Worth::Finding, Worth::PassWithout, Worth::Pass];
    let same = match all_same && told.iter().any(|w| by.contains_key(w)) {
        true => [SAME, SAME_SHORT],
        false => [""; 2],
    };
    let again = format!(": {command}");
    let asks = by.keys().any(|w| w.asks(read.in_file));
    let again = if asks { again.as_str() } else { "" };
    let groups: Vec<(Worth, &Vec<&SuiteToday>)> = by.iter().map(|(w, s)| (*w, s)).collect();
    if groups.is_empty() {
        return vec![format!("{of}: the report holds no result")];
    }
    let count = |(w, suites): &(Worth, &Vec<&SuiteToday>)| match w {
        Worth::NoResult => read.no_result.len(),
        _ => suites.len(),
    };
    let told = |shown: usize, room: Room| {
        let mut days_told: Vec<String> = Vec::new();
        let words = groups[..shown].iter().enumerate().map(|(i, (w, suites))| {
            // A day told already is not told again; another is, while there
            // is room for it.
            let day = days_of(suites);
            let again = match room {
                Room::All | Room::Less => days_told.contains(&day),
                Room::Least | Room::ShortNames => !days_told.is_empty(),
                Room::NoDay | Room::Fewest => true,
            };
            let day = (w.has_a_day() && !again).then(|| {
                days_told.push(day.clone());
                match room {
                    Room::All => format!("{day} UTC"),
                    _ => day,
                }
            });
            let place = match (i, groups.len()) {
                (_, 1) => Place::Alone,
                (0, _) => Place::First,
                _ => Place::After,
            };
            match w {
                Worth::NoResult => no_result_words(&read.no_result, room.name_chars()),
                _ => worth_words(*w, suites, place, read.in_file, room, day.as_deref()),
            }
        });
        words.collect::<Vec<_>>().join("; ")
    };
    let all = groups.len();
    let mut lines = vec![
        format!("{of}: {}{}{again}", told(all, Room::All), same[0]),
        format!("{of}: {}{}{again}", told(all, Room::Less), same[0]),
        format!("{of}: {}{}{again}", told(all, Room::Less), same[1]),
        format!("{of}: {}{again}", told(all, Room::All)),
        format!("{of}: {}{again}", told(all, Room::Less)),
        format!("{of}: {}{again}", told(all, Room::Least)),
        format!("{of}: {}{again}", told(all, Room::ShortNames)),
    ];
    // Then fewer of them: the first always, and how many are not told. What a
    // line does not tell it asks nothing for.
    for shown in (1..all).rev() {
        let rest: usize = groups[shown..].iter().map(count).sum();
        let rest = format!("{rest} not shown");
        let again = match groups[..shown].iter().any(|(w, _)| w.asks(read.in_file)) {
            true => again,
            false => "",
        };
        for room in [Room::Least, Room::ShortNames, Room::NoDay, Room::Fewest] {
            lines.push(format!("{of}: {}; {rest}{again}", told(shown, room)));
        }
    }
    // Where there is but one thing to say.
    for room in [Room::NoDay, Room::Fewest] {
        lines.push(format!("{of}: {}{again}", told(all, room)));
    }
    lines
}

/// How much room a line has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Room {
    /// For everything.
    All,
    /// For fewer words, and the days without saying whose they are.
    Less,
    /// For the fewest words, and one day.
    Least,
    /// The same, with long names cut short.
    ShortNames,
    /// The same, and for no day.
    NoDay,
    /// The same, with names cut shorter still, and several suites counted.
    Fewest,
}

impl Room {
    fn name_chars(self) -> usize {
        match self {
            Room::All | Room::Less | Room::Least => NAME_CHARS,
            Room::ShortNames | Room::NoDay => SHORT_NAME_CHARS,
            Room::Fewest => SHORTEST_NAME_CHARS,
        }
    }

    /// Whether there is no room for the names, and what stands beside them,
    /// in full.
    fn is_cut(self) -> bool {
        matches!(self, Room::ShortNames | Room::NoDay | Room::Fewest)
    }
}

/// Where in the line something is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// It is all there is to say.
    Alone,
    First,
    After,
}

/// The days these results were made.
fn days_of(suites: &[&SuiteToday]) -> String {
    days(suites.iter().map(|s| s.report.ran_at.as_str()))
}

/// Said of suites the file has and the report does not.
fn no_result_words(names: &[String], chars: usize) -> String {
    match names {
        [one] => format!("{} has no result yet", shown(one, chars)),
        several => format!("{} suites have no result yet", several.len()),
    }
}

/// What is said of `suites`, all worth `w`, at this `place` in the `room`
/// there is. `in_file`: how many suites the person's file holds; `day`: when
/// they ran, when that is to be told.
fn worth_words(
    w: Worth,
    suites: &[&SuiteToday],
    place: Place,
    in_file: Option<usize>,
    room: Room,
    day: Option<&str>,
) -> String {
    let n = suites.len();
    let one = n == 1;
    let long = room == Room::All;
    let cut = room.is_cut();
    let bare = matches!(room, Room::NoDay | Room::Fewest);
    let names: Vec<String> = (suites.iter())
        .map(|s| shown(&s.report.suite.name, room.name_chars()))
        .collect();
    let who = match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        _ if room == Room::Fewest => format!("{n} suites"),
        [first, ..] if !long => format!("{first} and {} more", n - 1),
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    };
    let on = day.map_or_else(String::new, |day| format!(" ({day})"));
    let since: Vec<Since> = suites.iter().map(|s| s.since).collect();
    let [all, less, least] = before(&since);
    let before = match room {
        Room::All => all,
        Room::Less => less,
        _ => least,
    };
    let file = ot::SUITES_FILE;
    let pick = |a: &'static str, b: &'static str| if one { a } else { b };
    match w {
        Worth::Finding => {
            let does = pick("does", "do");
            let with = match in_c(suites) {
                InC::NoneOf => "the Rust".to_string(),
                InC::Each(Some(pieces)) if !cut => format!("the Rust, without that of {pieces}"),
                InC::Each(_) => "some of the Rust".to_string(),
                InC::SomeOf => "all or some of the Rust".to_string(),
            };
            format!("{who} {does} not pass with {with}{on}")
        }
        Worth::OldFinding => {
            let how = did_not_pass(suites, &since, room, day, &on)
                .unwrap_or_else(|| format!("did not pass {LAST_RUN}{on}"));
            format!("{who} {how}")
        }
        Worth::GoneFinding => {
            // Least room: the day, or else what changed.
            let changed = since.iter().any(|s| !s.is_same());
            let how = match room {
                Room::All | Room::Less => did_not_pass(suites, &since, room, day, &on),
                Room::Least if changed => did_not_pass(suites, &since, room, None, ""),
                _ => None,
            };
            let how = how.unwrap_or_else(|| format!("did not pass{on}"));
            format!("{who}, gone from {file}, {how}")
        }
        Worth::Old => {
            let when = day.map_or_else(String::new, |day| format!(" {day},"));
            match (place, one) {
                (Place::Alone, _) => format!("run{when} {before}"),
                (_, true) => format!("{who} ran{when} {before}"),
                (_, false) => format!("{n} suites ran{when} {before}"),
            }
        }
        Worth::Rewritten if cut => format!("{who} changed in {file} since{on}"),
        Worth::Rewritten => {
            let they = pick("it", "they");
            format!("{who} changed in {file} since {they} ran{on}")
        }
        Worth::NoWord if one && bare => format!("{who} says nothing of the Rust"),
        Worth::NoWord if one => {
            let how = no_word(suites[0].report.outcome, long);
            let so = if long {
                ", so nothing is said of the Rust"
            } else {
                ""
            };
            format!("{who} {how}{on}{so}")
        }
        Worth::NoWord => format!("{n} suites say nothing of the Rust{on}"),
        Worth::NoResult => String::new(),
        Worth::CameWith => match one {
            true => format!("a result {CAME}"),
            false => format!("{n} results {CAME}"),
        },
        Worth::NotKnown if cut => match one {
            true => "it is not known where a result was made".to_string(),
            false => format!("it is not known where {n} results were made"),
        },
        Worth::NotKnown => match one {
            true => format!("a result is {NOT_KNOWN}"),
            false => format!("{n} results are {NOT_KNOWN}"),
        },
        Worth::NotHeld if long && one => {
            format!("{file} cannot be read, so the result of {who} cannot be held to it")
        }
        Worth::NotHeld if long => {
            format!("{file} cannot be read, so {n} results cannot be held to it")
        }
        Worth::NotHeld => format!("{file} cannot be read"),
        Worth::Ready => {
            let are = pick("is", "are");
            format!("{who} {are} ready, with no piece in Rust yet{on}")
        }
        Worth::PassWithout => {
            let passes = pick("passes", "pass");
            let without = match in_c(suites) {
                InC::Each(Some(pieces)) if !cut => format!("the Rust of {pieces}"),
                _ => "some of the Rust".to_string(),
            };
            format!("{who} {passes} without {without}{on}")
        }
        Worth::Pass => {
            let passes = pick("passes", "pass");
            match (place, in_file) {
                (Place::After, _) if one => format!("1 other passes{on}"),
                (Place::After, _) => format!("{n} others pass{on}"),
                (_, Some(of)) if of > 1 => format!("{n} of {of} suites {passes}{on}"),
                _ => format!("{who} {passes}{on}"),
            }
        }
        Worth::Gone => {
            let are = pick("is", "are");
            // Said where it holds for every one of them, and has the room.
            let before = match cut || since.iter().any(Since::is_same) {
                true => None,
                false => Some(before),
            };
            let last = match (day, before) {
                (Some(day), Some(before)) => format!(" (last run {day}, {before})"),
                (Some(day), None) => format!(" (last run {day})"),
                (None, Some(before)) => format!(" (last run {before})"),
                (None, None) => String::new(),
            };
            format!("{who} {are} gone from {file}{last}")
        }
    }
}

/// How a suite that says nothing of the Rust ended, after the words of
/// [`ot::verdict_lines`]; `long`: the stand-in said as what it is.
fn no_word(outcome: Outcome, long: bool) -> &'static str {
    match outcome {
        Outcome::CDoesNotPass => "does not pass with the C",
        Outcome::StandInPasses if long => "passes with a program that only fails",
        Outcome::StandInPasses => "passes with the stand-in",
        Outcome::StandInOutOfTime if long => "had not ended with a program that only fails",
        Outcome::StandInOutOfTime => "had not ended with the stand-in",
        Outcome::NotPrepared => "could not be prepared",
        Outcome::OutOfTime => "ran out of time with the C",
        Outcome::NotStarted => "could not be started",
        Outcome::NothingInRust => "ran with no piece's Rust in the program",
        Outcome::Passes | Outcome::RustDoesNotPass => "ran",
    }
}

#[cfg(test)]
mod tests;
