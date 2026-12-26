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
        (Made::Here, State::Fresh | State::None) => current_words(report, start, &day),
        (Made::Here, state) => {
            // The README's words for both ways of being out of date.
            let what = match state != State::OtherFiles && read.since.only_order {
                true => "the plan's order changed",
                false => "the last change",
            };
            match &found {
                Some(found) => vec![
                    format!("{found} ({day}); not run since {what}: {again}"),
                    format!("{found} before {what} ({plain}): {again}"),
                    format!("{found} before {what}: {again}"),
                ],
                None => vec![
                    format!("not run since {what} (run {day}): {again}"),
                    format!("not run since {what} (run {plain}): {again}"),
                    format!("not run since {what}: {again}"),
                ],
            }
        }
    };
    let lines = said.into_iter().map(|s| format!("{of}: {s}")).collect();
    Some(fit(lines, &again, INPUTS))
}

const INPUTS: &str = "inputs check";
const OWN: &str = "own-tests run";
const CAME: &str = "came with this project";
const NOT_KNOWN: &str = "not known to have been made on this computer";
const SAME: &str = "; the pieces' Rust is the same since";
const SAME_SHORT: &str = "; the Rust is the same since";

/// "1 run", "5,784 runs".
fn runs(report: &ic::Report) -> String {
    match report.counts.runs {
        1 => "1 run".into(),
        n => format!("{} runs", thousands(n)),
    }
}

/// What a report that is up to date says, the longest first: the exported
/// README's words, then the same in fewer.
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
    let short = match (c.different, c.skipped_total()) {
        _ if report.mixed_link.is_some() || ic::nothing_compared(report).is_some() => {
            result.clone()
        }
        (0, 0) if c.runs == 1 => format!("1 run, it agrees{remark}"),
        (0, 0) => format!("{}, all agree{remark}", runs(report)),
        (0, skipped) => format!(
            "{}, {} agree, {} could not be compared{remark}",
            runs(report),
            thousands(c.identical),
            thousands(skipped)
        ),
        (n, _) => format!(
            "{} of {} differ{}",
            thousands(n),
            runs(report),
            if n == 1 { "s" } else { "" }
        ),
    };
    let mut said = Vec::new();
    for result in [&result, &short] {
        let line = format!("{} ({day}){without}", safe_line(result));
        let same = [SAME, SAME_SHORT].map(|same| format!("{line}{same}"));
        said.extend(same.into_iter().chain([line]));
    }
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

const RUST_CHANGED: &str = "before the Rust changed";
/// The README's words, true of a changed order too.
const LAST_CHANGE: &str = "before the last change";

/// "before the Rust of 3 pieces changed", all of it, in fewer words, and in
/// the fewest. None of `since` is the same as it was.
fn before(since: &[Since]) -> [String; 3] {
    let all = |words: [&str; 3]| words.map(str::to_string);
    let first = since.first().copied().unwrap_or_default();
    if since.iter().any(|s| *s != first) {
        // Of one suite the Rust, of another no more than the order.
        const EITHER: &str = "before the Rust or the plan's order changed";
        return match since.iter().any(|s| s.only_order) {
            true => all([EITHER, EITHER, LAST_CHANGE]),
            false => all([RUST_CHANGED; 3]),
        };
    }
    if first.only_order {
        return all(["before the plan's order changed"; 3]);
    }
    let pieces = |n: usize| format!("{n} piece{}", if n == 1 { "" } else { "s" });
    let mut said = Vec::new();
    if first.changed > 0 {
        said.push(format!("the Rust of {} changed", pieces(first.changed)));
    }
    for (n, how) in [(first.came, "came into Rust"), (first.left, "left Rust")] {
        if n > 0 {
            said.push(format!("{} {how}", pieces(n)));
        }
    }
    let long = match said.as_slice() {
        [rest @ .., last] if !rest.is_empty() => format!("before {} and {last}", rest.join(", ")),
        _ => format!("before {}", said.concat()),
    };
    let short = match said.len() {
        1 => long.clone(),
        _ => format!(
            "before {} changed, came or left",
            pieces(first.changed + first.came + first.left)
        ),
    };
    [long, short, RUST_CHANGED.to_string()]
}

/// What makes a finding an old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cause {
    /// The pieces' Rust is another, or other pieces are in Rust.
    Rust,
    /// No more than the plan's order changed.
    Order,
    /// Neither: the suite is written otherwise, or gone.
    Suite,
}

/// The cause that holds for every one of `since`; `None` when they differ.
fn cause(since: &[Since]) -> Option<Cause> {
    let of = |s: &Since| match (s.is_same(), s.only_order) {
        (true, _) => Cause::Suite,
        (_, true) => Cause::Order,
        _ => Cause::Rust,
    };
    let first = since.first().map(of)?;
    since.iter().all(|s| of(s) == first).then_some(first)
}

/// What a suite's last result is worth, in the order a line says them: what a
/// person has to look at first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Worth {
    /// It does not pass with the Rust as it is.
    Finding,
    /// It did not pass with the Rust as it was, or as the suite was written.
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
        match self {
            Worth::GoneFinding => in_file != Some(0),
            Worth::Finding | Worth::Ready | Worth::PassWithout | Worth::Pass | Worth::Gone => false,
            _ => true,
        }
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
        (SuiteText::Changed, _) | (_, false) if finding => return Worth::OldFinding,
        (_, false) => return Worth::Old,
        (SuiteText::Changed, true) => return Worth::Rewritten,
        (SuiteText::NotKnown, true) if !finding => return Worth::NotHeld,
        (SuiteText::Same | SuiteText::NotKnown, true) => {}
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
    let mut by: BTreeMap<Worth, Vec<&SuiteToday>> = BTreeMap::new();
    for suite in &read.suites {
        by.entry(worth(suite)).or_default().push(suite);
    }
    if !read.no_result.is_empty() {
        by.insert(Worth::NoResult, Vec::new());
    }
    // Every result in the line is of the Rust as it is, made here.
    let all_same = (read.suites.iter()).all(|s| s.made == Made::Here && s.since.is_same());
    let told = [Worth::Finding, Worth::PassWithout, Worth::Pass];
    let same = match all_same && told.iter().any(|w| by.contains_key(w)) {
        true => [SAME, SAME_SHORT],
        false => [""; 2],
    };
    let command = command_line(OWN, tool);
    let again = format!(": {command}");
    let asks = by.keys().any(|w| w.asks(read.in_file));
    let again = if asks { again.as_str() } else { "" };
    let groups: Vec<(Worth, &Vec<&SuiteToday>)> = by.iter().map(|(w, s)| (*w, s)).collect();
    if groups.is_empty() {
        return Some(format!("{of}: the report holds no result"));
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
    Some(fit(lines, &command, OWN))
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
    let cause = cause(&since);
    let before = match room {
        Room::NoDay | Room::Fewest if cause != Some(Cause::Rust) => LAST_CHANGE.to_string(),
        _ => {
            let [all, less, least] = before(&since);
            match room {
                Room::All => all,
                Room::Less => less,
                _ => least,
            }
        }
    };
    let missing: Vec<Option<String>> = suites.iter().map(|s| missing(&s.report.accepted)).collect();
    // The same for every suite, or no more than that.
    let same_missing = missing.iter().all(|m| *m == missing[0]);
    let without = match same_missing && !(cut && missing[0].is_some()) {
        true => missing[0].clone(),
        false => Some("some pieces".to_string()),
    };
    let file = ot::SUITES_FILE;
    let pick = |a: &'static str, b: &'static str| if one { a } else { b };
    match w {
        Worth::Finding => {
            let does = pick("does", "do");
            let with = match without {
                None => "the Rust".to_string(),
                Some(_) if cut && same_missing => "some of the Rust".to_string(),
                Some(_) if cut => "all or some of the Rust".to_string(),
                Some(pieces) => format!("the Rust, without that of {pieces}"),
            };
            format!("{who} {does} not pass with {with}{on}")
        }
        Worth::OldFinding => match (cause, day) {
            (Some(Cause::Rust), Some(day)) => {
                format!("{who} did not pass with the Rust of {day}")
            }
            (Some(Cause::Rust), None) => format!("{who} did not pass with older Rust"),
            (Some(Cause::Suite), Some(day)) => {
                format!("{who} did not pass with the Rust, as written {day}")
            }
            (Some(Cause::Order), _) if !bare => {
                format!("{who} did not pass before the plan's order changed")
            }
            // True of any of them, and of all of them where they differ.
            _ => format!("{who} did not pass when last run{on}"),
        },
        Worth::GoneFinding => {
            let who = format!("{who}, gone from {file},");
            match (cause, room) {
                (Some(Cause::Suite), Room::All | Room::Less) => {
                    format!("{who} did not pass with the Rust{on}")
                }
                (Some(Cause::Rust), Room::All | Room::Less) => {
                    format!("{who} did not pass with older Rust{on}")
                }
                (Some(Cause::Rust), Room::Least) => format!("{who} did not pass with older Rust"),
                (Some(Cause::Order), _) if !cut => {
                    format!("{who} did not pass before the plan's order changed")
                }
                _ => format!("{who} did not pass{on}"),
            }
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
            let without = without.as_deref().unwrap_or("some pieces");
            format!("{who} {passes} without the Rust of {without}{on}")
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
                false if room == Room::Least && cause != Some(Cause::Rust) => {
                    Some(LAST_CHANGE.to_string())
                }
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
