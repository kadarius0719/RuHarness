//! The planted bugs a piece's test program missed, and the person's say on
//! them: `harness gen-driver <UNIT> --missed | --rule-out | --take-back`.
//!
//! A bug planted in the C can change the code and nothing any test could
//! observe. The tool cannot tell and does not guess: `--missed` shows every
//! missed bug with its line of C, `--rule-out` keeps the person's decision
//! that one changes nothing a test can see, with their reason
//! ([`harness_core::ruled_out`]), and `--take-back` undoes it. No model is
//! asked by any of them.

use anyhow::{bail, Context, Result};
use harness_core::driver::{DriverValidation, Survivor};
use harness_core::ledger::Ledger;
use harness_core::ruled_out::{self, Action, Ruling, Standing, KEY_CHARS};
use harness_core::test_program::Otherwise;
use harness_core::text::safe_line;
use harness_core::{TargetContext, Unit};
use std::collections::BTreeSet;
use std::path::Path;

use crate::gen_driver::{measure_in_place, planted_head, stopped_words, Piece};
use crate::{lock_ledger, out, require_sandbox, TargetArg};

/// How much of a key is shown and asked for at least.
const SHORT_KEY: usize = 8;

/// The newest measure of the test program in place: `driver-measure.json`
/// when it describes today's C and test program, else the record that
/// counts, whatever it describes.
struct Newest {
    measure: DriverValidation,
    /// Why it does not describe today's inputs; `None` when it does.
    otherwise: Option<Otherwise>,
}

impl Newest {
    fn of(piece: &Piece, unit: &Unit) -> Result<Newest> {
        piece.must_have_a_test_program(&unit.id)?;
        let lookup = piece.lookup();
        let now = piece.now(unit, &lookup)?;
        let newest = piece.ledger.driver_measure_path(&unit.id);
        if newest.exists() {
            let measure = DriverValidation::load(&newest)?;
            if now.describes(&measure) {
                return Ok(Newest {
                    measure,
                    otherwise: None,
                });
            }
        }
        let measure = DriverValidation::load(&piece.ledger.driver_validation_path(&unit.id))?;
        let otherwise = now.otherwise(&measure);
        Ok(Newest { measure, otherwise })
    }

    fn missed(&self) -> Vec<&Survivor> {
        self.measure
            .mutation
            .as_ref()
            .map(|m| m.all_missed())
            .unwrap_or_default()
    }

    /// Whether every missed bug says what it changed ([`Survivor::key`]).
    fn changes_kept(&self) -> bool {
        self.measure
            .mutation
            .as_ref()
            .is_none_or(|m| m.changes_kept())
    }
}

/// What the question for a stronger test program is asked with: the one
/// `unit` has, whole, with its newest measure and the person's decisions.
/// `None`, and the ordinary question, when the piece has none of the
/// harness's, or its newest measure cannot be read, does not describe
/// today's inputs, stopped before any bug was planted, or missed none: the
/// lines said here tell which, and what would show more.
pub(crate) fn in_use(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &Unit,
) -> Result<Option<harness_llm::InUse>> {
    let id = unit.id.as_str();
    if !ledger.driver_path(id).exists() || !ledger.driver_validation_path(id).exists() {
        return Ok(None);
    }
    let piece = Piece::load(ctx.clone(), id)?;
    let again = crate::hint(ctx, &format!("gen-driver {id} --measure-again"));
    let newest = match Newest::of(&piece, unit) {
        Ok(newest) => newest,
        // A damaged record is no reason not to ask: the question is then
        // the ordinary one.
        Err(e) if is_damaged(&e) => {
            out(format!(
                "gen-driver: the measure of {id}'s test program cannot be read ({}), so the \
                 question is the ordinary one, without that test program and what it missed; \
                 `{again}` measures it anew",
                safe_line(&e.to_string())
            ));
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    let lookup = piece.lookup();
    let now = piece.now(unit, &lookup)?;
    if harness_core::test_program::known_to_vary(ledger, id, &now)?.is_some() {
        // No measure of it would say more.
        out(format!(
            "gen-driver: {id}'s test program was found not to print the same on every run, so the \
             question is the ordinary one, without it"
        ));
        return Ok(None);
    }
    if let Some(otherwise) = &newest.otherwise {
        out(format!(
            "gen-driver: the newest measure of {id}'s test program does not count today ({}), so \
             the question cannot say what it missed{}",
            otherwise.why,
            // Measuring the old one again would not bring its measure up to
            // date: the new one asked for here does.
            match otherwise.asks_for_a_new_one {
                true => String::new(),
                false => format!("; `{again}` first makes it say that"),
            }
        ));
        return Ok(None);
    }
    let Some(stats) = newest.measure.mutation.clone() else {
        return Ok(None);
    };
    let program = std::fs::read_to_string(ledger.driver_path(id))
        .with_context(|| format!("reading {id}'s test program"))?;
    let changes_kept = newest.changes_kept();
    let in_use = harness_llm::InUse {
        program,
        measure: newest.measure,
        rulings: ruled_out::standing(&ruled_out::load(ledger, id)?, &piece.unit_source),
    };
    let (missed, ruled_out) = in_use.told();
    if missed == 0 {
        return Ok(None);
    }
    let bugs = |n: usize| format!("{n} planted bug{}", if n == 1 { "" } else { "s" });
    out(format!(
        "gen-driver: {id} has a test program, which caught {} of {}; the question for a stronger \
         one shows it, and the {} it missed{}{}",
        stats.killed,
        bugs(usize::try_from(stats.compiled).unwrap_or(usize::MAX)),
        bugs(missed),
        beyond_words(in_use.beyond_the_count(), stats.compiled),
        match ruled_out {
            0 => String::new(),
            n => format!(", and the {} you ruled out", bugs(n)),
        }
    ));
    if !changes_kept {
        out(format!(
            "gen-driver: that measure was made before what each bug changed was kept, so the \
             question names only its kind; `{again}` first makes it say more"
        ));
    }
    Ok(Some(in_use))
}

/// Why what was caught and what was missed do not add up: `n` of the missed
/// ones were tried after the `counted` that make the count.
fn beyond_words(n: usize, counted: u32) -> String {
    match n {
        0 => String::new(),
        n => format!(
            " ({n} of them tried beyond those {counted}, in functions where it had caught none)"
        ),
    }
}

/// Whether `e` says that a record is there and cannot be read.
fn is_damaged(e: &anyhow::Error) -> bool {
    use harness_core::Error;
    matches!(
        e.downcast_ref::<Error>(),
        Some(Error::Parse { .. } | Error::SchemaTooNew { .. } | Error::Io { .. })
    )
}

/// Refuse to ask for a test program of `id` while the person's decisions on
/// its planted bugs cannot be read: the new one is measured by them, and a
/// question would send the model after bugs they ruled out.
pub(crate) fn decisions_must_read(ledger: &Ledger, id: &str) -> Result<()> {
    if let Err(e) = ruled_out::load(ledger, id) {
        bail!(
            "your decisions on {id}'s planted bugs cannot be read, and its test program is \
             measured by them, so no model is asked: {}. Put that file back (git) or mend the \
             line; without the file, every decision in it is gone and those bugs count again",
            safe_line(&e.to_string())
        );
    }
    Ok(())
}

/// The three commands as a person types them for this piece.
struct Commands {
    missed: String,
    measure_again: String,
    promote: String,
    rule_out: String,
    take_back: String,
}

impl Commands {
    fn of(piece: &Piece, unit_id: &str) -> Commands {
        let hint = |flags: &str| crate::hint(&piece.ctx, &format!("gen-driver {unit_id} {flags}"));
        Commands {
            missed: hint("--missed"),
            measure_again: hint("--measure-again"),
            promote: hint("--promote"),
            rule_out: hint("--rule-out <key> --because \"<why no test can see it>\""),
            take_back: hint("--take-back <key>"),
        }
    }
}

/// `--missed`: every planted bug the newest measure missed, then the
/// person's decisions, then what to do next. Reads only.
pub fn cmd_missed(unit_id: &str, target: &TargetArg) -> Result<u8> {
    let piece = Piece::load(target.load()?, unit_id)?;
    let unit = piece.plan.unit(unit_id)?;
    let newest = Newest::of(&piece, unit)?;
    let rulings = ruled_out::load(&piece.ledger, unit_id)?;
    let commands = Commands::of(&piece, unit_id);
    for line in missed_lines(&piece, unit, &newest, &rulings, &commands) {
        out(line);
    }
    Ok(0)
}

fn missed_lines(
    piece: &Piece,
    unit: &Unit,
    newest: &Newest,
    rulings: &[Ruling],
    commands: &Commands,
) -> Vec<String> {
    let mut lines = Vec::new();
    match planted_head(&newest.measure) {
        Some(line) => lines.push(line),
        None => lines.push(format!(
            "gen-driver: the newest measure stopped before any bug was planted: {}",
            stopped_words(&newest.measure)
        )),
    }
    let anew = (newest.otherwise.as_ref()).is_some_and(|o| o.asks_for_a_new_one);
    if let Some(otherwise) = &newest.otherwise {
        lines.push(format!(
            "gen-driver: this measure does not count today: {}; {}",
            otherwise.why,
            match anew {
                true => format!("`{}` asks for a new test program", commands.promote),
                false => format!("`{}` measures today's", commands.measure_again),
            }
        ));
    }
    if !newest.changes_kept() && !anew {
        lines.push(format!(
            "gen-driver: this measure was made before what each planted bug changed was kept, so \
             none can be ruled out yet; `{}` measures it again, with no model",
            commands.measure_again
        ));
    }
    let standing = ruled_out::standing(rulings, &piece.unit_source);
    let lapsed = ruled_out::lapsed(rulings, &piece.unit_source);
    let missed = newest.missed();
    let short = keys_shown(&newest.measure, rulings);
    let words = |s: &Survivor| s.words(&unit.files);
    if !missed.is_empty() {
        lines.push(format!("Missed ({}):", missed.len()));
    }
    // The line of C is shown only of the C the measure was made on.
    let same_c = newest.measure.inputs.unit_source == piece.unit_source;
    let root = same_c.then_some(piece.ctx.root.as_path());
    for (bug, c) in listed(root, unit, &newest.measure, rulings) {
        lines.push(bug);
        if let Some(c) = c {
            lines.push(format!("       {c}"));
        }
    }

    // Each decision under what became of it in the newest measure.
    let (mut left_out, mut caught) = (Vec::new(), Vec::new());
    let stats = newest.measure.mutation.as_ref();
    let was_left_out: BTreeSet<&str> = stats
        .map(|m| m.all_ruled_out())
        .unwrap_or_default()
        .iter()
        .map(|r| r.bug.key.as_str())
        .collect();
    let was_caught: BTreeSet<&str> = stats
        .into_iter()
        .flat_map(|m| &m.ruled_out_but_caught)
        .map(|r| r.bug.key.as_str())
        .collect();
    let was_missed: BTreeSet<&str> = missed.iter().map(|s| s.key.as_str()).collect();
    for ruling in by_place(standing.values().collect()) {
        if was_caught.contains(ruling.key.as_str()) {
            caught.push(ruling_line(&short(&ruling.key), ruling, &words, ""));
        } else {
            let note = if was_left_out.contains(ruling.key.as_str())
                || was_missed.contains(ruling.key.as_str())
            {
                ""
            } else {
                " (this measure did not come to it)"
            };
            left_out.push(ruling_line(&short(&ruling.key), ruling, &words, note));
        }
    }
    let lapsed: Vec<String> = by_place(lapsed)
        .into_iter()
        .map(|r| ruling_line(&short(&r.key), r, &words, ""))
        .collect();
    for (title, group) in [
        ("Ruled out by you, not counted", left_out),
        (
            "Ruled out by you, but this test program catches them, so they count as caught",
            caught,
        ),
        (
            "Ruled out by you on C that has changed since, so they count for nothing now",
            lapsed,
        ),
    ] {
        if !group.is_empty() {
            lines.push(format!("{title} ({}):", group.len()));
            lines.extend(group);
        }
    }
    // A decision made or taken back whose measure never finished.
    let undone = was_left_out.iter().any(|key| !standing.contains_key(*key));
    if undone || was_missed.iter().any(|key| standing.contains_key(*key)) {
        lines.push(format!(
            "Your decisions changed since this measure; `{}` counts them.",
            commands.measure_again
        ));
    }
    lines.push(if anew {
        format!(
            "Next: `{}`: only a new test program brings this up to date.",
            commands.promote
        )
    } else if newest.otherwise.is_some() || !newest.changes_kept() {
        format!(
            "Next: `{}`, then `{}`.",
            commands.measure_again, commands.missed
        )
    } else if newest.measure.mutation.is_none() {
        "Next: nothing to rule out until the test program passes that check.".to_string()
    } else if missed.is_empty() && !was_left_out.is_empty() {
        format!(
            "Next: no other planted bug was missed; `{}` undoes a decision.",
            commands.take_back
        )
    } else if missed.is_empty() {
        "Next: nothing to rule out here: no planted bug was missed.".to_string()
    } else {
        format!(
            "Next: if a missed bug changes nothing any test could see, `{}` rules it out; `{}` \
             undoes that.",
            commands.rule_out, commands.take_back
        )
    });
    lines
}

/// How each key is shown among the missed bugs of `measure` and the
/// person's decisions ([`short_keys`]).
fn keys_shown(measure: &DriverValidation, rulings: &[Ruling]) -> impl Fn(&str) -> String {
    let missed = measure.mutation.as_ref().map(|m| m.all_missed());
    short_keys(
        missed
            .iter()
            .flatten()
            .map(|s| s.key.clone())
            .chain(rulings.iter().map(|r| r.key.clone()))
            .collect(),
    )
}

/// Every bug `measure` missed, numbered: its line (`  1. 03a0e117  line 220
/// in f: the number 1 made 2`) and the C it sits on. The one place the list
/// is written, for `--missed` and for a refusal ([`refusal_lines`]). `root`
/// is the project's folder while its C is the C of the measure: only then
/// is the C read, and are two bugs of one line that say the same told apart
/// by their column.
fn listed(
    root: Option<&Path>,
    unit: &Unit,
    measure: &DriverValidation,
    rulings: &[Ruling],
) -> Vec<(String, Option<String>)> {
    let missed = measure
        .mutation
        .as_ref()
        .map(|m| m.all_missed())
        .unwrap_or_default();
    let short = keys_shown(measure, rulings);
    let said: Vec<String> = missed.iter().map(|bug| bug.words(&unit.files)).collect();
    missed
        .iter()
        .enumerate()
        .map(|(i, bug)| {
            let key = if bug.key.is_empty() {
                String::new()
            } else {
                format!("{}  ", short(&bug.key))
            };
            let c = root.and_then(|root| c_line(root, unit, bug));
            let twin = said.iter().filter(|other| **other == said[i]).count() > 1;
            let column = match &c {
                Some((_, column)) if twin => format!(" (at column {column})"),
                _ => String::new(),
            };
            (
                format!("{:>3}. {key}{}{column}", i + 1, said[i]),
                c.map(|(text, _)| text),
            )
        })
        .collect()
}

/// What a check that did not pass says of its planted bugs: the check's own
/// line, then every missed bug as `--missed` lists it, without its C; or that
/// its output holds the project's folder. For a measure just made in the
/// project at `root`.
pub(crate) fn refusal_lines(
    root: &Path,
    unit: &Unit,
    measure: &DriverValidation,
    rulings: &[Ruling],
) -> Vec<String> {
    let mut lines: Vec<String> = planted_head(measure).into_iter().collect();
    let folder = (measure.checks.iter())
        .find(|c| !c.passed && harness_core::file_names::says_the_folder(&c.detail));
    lines.extend(folder.map(|c| format!("gen-driver: {}", safe_line(&c.detail))));
    if measure.mutation.as_ref().is_some_and(|m| m.changes_kept()) {
        let list = listed(Some(root), unit, measure, rulings);
        if !list.is_empty() {
            lines.push(format!("gen-driver: missed ({}):", list.len()));
            lines.extend(list.into_iter().map(|(bug, _)| bug));
        }
    }
    lines
}

fn by_place(mut rulings: Vec<&Ruling>) -> Vec<&Ruling> {
    rulings.sort_by(|a, b| (&a.file, a.line, &a.key).cmp(&(&b.file, b.line, &b.key)));
    rulings
}

/// One decision: its key, its place and change, the day and the reason.
fn ruling_line(
    key: &str,
    ruling: &Ruling,
    words: &dyn Fn(&Survivor) -> String,
    note: &str,
) -> String {
    format!(
        "     {key}  {}{note} — {}: \"{}\"",
        words(&ruling.bug()),
        safe_line(&ruling.on),
        safe_line(ruling.reason.as_deref().unwrap_or_default())
    )
}

/// How each of `keys` is shown: its first [`SHORT_KEY`] characters, more
/// when another of them starts the same.
fn short_keys(all: BTreeSet<String>) -> impl Fn(&str) -> String {
    move |key: &str| {
        let long = (SHORT_KEY..key.len())
            .find(|n| {
                all.iter()
                    .filter(|k| k.as_str() != key)
                    .all(|k| k.get(..*n) != key.get(..*n))
            })
            .unwrap_or(key.len());
        key.get(..long).unwrap_or(key).to_string()
    }
}

/// The line of the piece's own C a missed bug sits on, as a terminal may
/// show it, and the changed text's column in it (from 1); `None` when it
/// cannot be read there (the record names the file: only one of the piece's
/// own, or a header in the project, is opened).
fn c_line(root: &Path, unit: &Unit, bug: &Survivor) -> Option<(String, usize)> {
    // One of its files, or a header its code is in: a path in the project,
    // never one that leaves it.
    let plain = Path::new(&bug.file)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    let header = matches!(
        Path::new(&bug.file).extension().and_then(|e| e.to_str()),
        Some("h" | "inc" | "def")
    );
    let own = unit.files.contains(&bug.file) || (plain && header);
    if !own {
        return None;
    }
    let bytes = harness_core::ledger::read_regular(
        &root.join(&bug.file),
        harness_core::sources::MAX_SOURCE_BYTES,
    )
    .ok()?;
    bug.c_line(&bytes)
}

/// `key` as the person typed it, checked: at least [`SHORT_KEY`] of the
/// characters `--missed` prints.
fn key_typed(key: &str, commands: &Commands) -> Result<String> {
    let typed = key.trim().to_ascii_lowercase();
    if typed.len() < SHORT_KEY
        || typed.len() > KEY_CHARS
        || !typed.bytes().all(|b| b.is_ascii_hexdigit())
    {
        bail!(
            "`{}` is not a planted bug's key: give at least {SHORT_KEY} of the characters `{}` \
             prints before it",
            safe_line(key),
            commands.missed
        );
    }
    Ok(typed)
}

/// The reason a decision needs, or the refusal with the way out.
fn reason_given(because: Option<&str>) -> Result<String> {
    const HOW: &str = "say in one line why no test could see this bug: --because \"<why>\" (at \
                       most 400 bytes; it is kept with your decision)";
    let Some(reason) = because else {
        bail!("ruling a planted bug out needs your reason; {HOW}");
    };
    if let Some(why) = ruled_out::reason_problem(reason) {
        bail!("the reason {why}; {HOW}");
    }
    Ok(reason.trim().to_string())
}

/// The one bug of `missed` whose key starts with `typed`, or the refusal
/// with the way out.
fn missed_bug<'m>(
    typed: &str,
    missed: &[&'m Survivor],
    standing: &Standing,
    unit_id: &str,
    commands: &Commands,
) -> Result<&'m Survivor> {
    let found: Vec<&'m Survivor> = missed
        .iter()
        .copied()
        .filter(|s| s.key.starts_with(typed))
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => {
            if let Some(r) = standing.values().find(|r| r.key.starts_with(typed)) {
                bail!(
                    "{} is ruled out already; `{}` lists your decisions, and `{}` undoes one",
                    r.bug().place_words(false),
                    commands.missed,
                    commands.take_back
                );
            }
            bail!(
                "no planted bug that {unit_id}'s test program missed has a key starting with \
                 `{typed}`; `{}` lists them with their keys",
                commands.missed
            )
        }
        many => {
            let short = short_keys(many.iter().map(|s| s.key.clone()).collect());
            let named: Vec<String> = many
                .iter()
                .map(|s| format!("`{}` ({})", short(&s.key), s.place_words(false)))
                .collect();
            bail!(
                "{} missed bugs have a key starting with `{typed}`; give more of the one you \
                 mean: {}",
                many.len(),
                named.join(", ")
            )
        }
    }
}

/// `--rule-out <key> --because "<reason>"`: keep the person's decision that
/// a missed bug changes nothing a test can see, then measure again.
pub fn cmd_rule_out(
    unit_id: &str,
    key: &str,
    because: Option<&str>,
    target: &TargetArg,
    allow_unsandboxed: bool,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness gen-driver --rule-out")?;
    let reason = reason_given(because)?;
    let ctx = target.load()?;
    let _lock = lock_ledger(
        &harness_core::ledger::Ledger::of(&ctx),
        &format!("gen-driver {unit_id} --rule-out"),
    )?;
    let piece = Piece::load(ctx, unit_id)?;
    let unit = piece.plan.unit(unit_id)?;
    let commands = Commands::of(&piece, unit_id);
    let typed = key_typed(key, &commands)?;
    piece.must_be_planned_on_todays_c(unit)?;
    let newest = Newest::of(&piece, unit)?;
    if let Some(otherwise) = &newest.otherwise {
        bail!(
            "the newest measure of {unit_id}'s test program does not count today ({}), so no bug \
             in it can be ruled out; {}",
            otherwise.why,
            match otherwise.asks_for_a_new_one {
                true => format!("`{}` asks for a new test program", commands.promote),
                false => format!("`{}` measures today's", commands.measure_again),
            }
        );
    }
    if !newest.changes_kept() {
        bail!(
            "{unit_id}'s test program was measured before what each planted bug changed was \
             kept, so none can be ruled out yet; `{}` measures it again, with no model",
            commands.measure_again
        );
    }
    let standing = ruled_out::standing(
        &ruled_out::load(&piece.ledger, unit_id)?,
        &piece.unit_source,
    );
    // A bug taken back whose measure was cut short is still one the newest
    // measure left out: it can be ruled out again.
    let mut missed = newest.missed();
    missed.extend(
        newest
            .measure
            .mutation
            .iter()
            .flat_map(|m| m.all_ruled_out())
            .map(|r| &r.bug)
            .filter(|bug| !standing.contains_key(&bug.key)),
    );
    let bug = missed_bug(&typed, &missed, &standing, unit_id, &commands)?;
    let ruling = Ruling {
        key: bug.key.clone(),
        file: bug.file.clone(),
        line: bug.line,
        function: bug.function.clone(),
        operator: bug.operator.clone(),
        was: bug.was.clone(),
        replacement: bug.replacement.clone(),
        source: piece.unit_source.clone(),
        action: Action::RuleOut,
        reason: Some(reason),
        on: today(),
    };
    ruled_out::append(&piece.ledger, unit_id, &ruling)?;
    out(format!(
        "gen-driver: ruled out {}: {}; your decision and its reason are kept in {}",
        bug.place_words(false),
        bug.change_words(),
        piece.ledger.ruled_out_path(unit_id).display()
    ));
    measure_in_place(&piece, unit)
}

/// `--take-back <key>`: undo a decision, then measure again.
pub fn cmd_take_back(
    unit_id: &str,
    key: &str,
    because: Option<&str>,
    target: &TargetArg,
    allow_unsandboxed: bool,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness gen-driver --take-back")?;
    let reason = because.map(|b| reason_given(Some(b))).transpose()?;
    let ctx = target.load()?;
    let _lock = lock_ledger(
        &harness_core::ledger::Ledger::of(&ctx),
        &format!("gen-driver {unit_id} --take-back"),
    )?;
    let piece = Piece::load(ctx, unit_id)?;
    let unit = piece.plan.unit(unit_id)?;
    let commands = Commands::of(&piece, unit_id);
    let typed = key_typed(key, &commands)?;
    piece.must_be_planned_on_todays_c(unit)?;
    piece.must_have_a_test_program(unit_id)?;
    let rulings = ruled_out::load(&piece.ledger, unit_id)?;
    let standing = ruled_out::standing(&rulings, &piece.unit_source);
    let found: Vec<&Ruling> = standing
        .values()
        .filter(|r| r.key.starts_with(&typed))
        .collect();
    let ruling = match found.as_slice() {
        [one] => *one,
        [] => {
            let lapsed = ruled_out::lapsed(&rulings, &piece.unit_source);
            if lapsed.iter().any(|r| r.key.starts_with(&typed)) {
                bail!(
                    "that decision was made on C that has changed since, so it counts for \
                     nothing now and there is nothing to take back; `{}` lists your decisions",
                    commands.missed
                );
            }
            bail!(
                "you have ruled out no planted bug of {unit_id} with a key starting with \
                 `{typed}`; `{}` lists your decisions",
                commands.missed
            )
        }
        many => bail!(
            "{} of your decisions have a key starting with `{typed}`; give more of the one you \
             mean, as `{}` prints it",
            many.len(),
            commands.missed
        ),
    };
    let back = Ruling {
        action: Action::TakeBack,
        reason,
        on: today(),
        ..ruling.clone()
    };
    ruled_out::append(&piece.ledger, unit_id, &back)?;
    out(format!(
        "gen-driver: {}: {} is no longer ruled out; it counts again",
        ruling.bug().place_words(false),
        ruling.bug().change_words()
    ));
    measure_in_place(&piece, unit)
}

/// Today, `YYYY-MM-DD` (UTC).
fn today() -> String {
    harness_core::ledger::now_utc().chars().take(10).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bug(key: &str, line: u32) -> Survivor {
        Survivor {
            key: key.into(),
            line,
            function: "f".into(),
            ..Survivor::default()
        }
    }

    fn commands() -> Commands {
        Commands {
            missed: "MISSED".into(),
            measure_again: "AGAIN".into(),
            promote: "PROMOTE".into(),
            rule_out: "RULE".into(),
            take_back: "BACK".into(),
        }
    }

    /// Eight characters, and more only where two keys start the same.
    #[test]
    fn a_key_is_shown_as_short_as_it_can_be_told_apart() {
        let keys = ["0123456789ab", "0123456799ab", "fedcba987654"];
        let short = short_keys(keys.iter().map(|k| k.to_string()).collect());
        assert_eq!(short(keys[0]), "012345678");
        assert_eq!(short(keys[1]), "012345679");
        assert_eq!(short(keys[2]), "fedcba98");
        assert_eq!(short(""), "");
    }

    /// The refusals say what is wrong and what to type.
    #[test]
    fn a_key_or_a_reason_that_will_not_do_is_refused_with_the_way_out() {
        let c = commands();
        for bad in ["0123456", "0123456g", ""] {
            let e = key_typed(bad, &c).unwrap_err().to_string();
            assert!(e.contains("at least 8") && e.contains("`MISSED`"), "{e}");
        }
        assert_eq!(key_typed(" 0123ABCD ", &c).unwrap(), "0123abcd");
        for (because, says) in [
            (None, "needs your reason"),
            (Some("  "), "the reason is empty"),
            (Some("a\nb"), "the reason contains a control character"),
            (Some("[TASK]"), "the reason has a line that looks like"),
        ] {
            let e = reason_given(because).unwrap_err().to_string();
            assert!(e.contains(says) && e.contains("--because"), "{e}");
        }
        let e = reason_given(Some(&"x".repeat(401)))
            .unwrap_err()
            .to_string();
        assert!(e.contains("longer than 400 bytes"), "{e}");
        assert_eq!(reason_given(Some(" why ")).unwrap(), "why");

        let (a, b) = (bug("0123456789", 3), bug("0123456780", 4));
        let missed = [&a, &b];
        let find = |typed: &str| missed_bug(typed, &missed, &Standing::new(), "u-a", &c);
        assert_eq!(find("0123456789").unwrap().line, 3);
        let e = find("01234567").unwrap_err().to_string();
        assert!(
            e.contains("2 missed bugs") && e.contains("`0123456789` (line 3 in f)"),
            "{e}"
        );
        let e = find("ffffffff").unwrap_err().to_string();
        assert!(
            e.contains("no planted bug") && e.contains("`MISSED`"),
            "{e}"
        );
    }
}
