//! The test program linked with the C and no Rust, built with the memory
//! checker, held to the same test program built without it.
//!
//! The judge's checks with the memory checker say something of a piece's
//! Rust only as long as the C they are built from is the program that Rust
//! replaces. C can know that it is built with the checker and do something
//! else then ([`harness_core::memory_checker`]): zstd puts spare bytes
//! around its working memory, and the run of 2026-12-21 paid for three Rust
//! answers no judge could accept. So:
//!
//! - a test program is accepted only when it ends and prints the same in
//!   both builds ([`held_to_plain`], the last word of the `sanitizers`
//!   check);
//! - when a check with the checker fails at judging, the C is asked before
//!   the Rust is blamed ([`not_the_rust`]). When it is another piece's Rust
//!   that makes it fail, that piece is looked for ([`who_alone`]): accepted
//!   Rust was held to the C in the plain build, and most of it never ran
//!   under the checker by itself, so this may be the first sight of a fault
//!   in it.

use crate::confine::{Confinement, Extras};
use crate::diff_lines;
use crate::exec::RunFailure;
use crate::repeat::Run;
use crate::sanitizers_rust::End;
use harness_core::error::Error;
use harness_core::memory_checker::{self, Switches};
use harness_core::verdict::{
    says_test_varies, Check, BUILD_DEPENDENT_LEAD_IN, CHECKED_DIFFERS_LEAD_IN,
};
use harness_core::{Facts, Plan, TargetContext, Unit};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Said after a pass whose runs matched only with the stand-in for signals
/// silent.
const SIGNALS_NOT_COMPARED: &str =
    "it prints the same as without the memory checker, its signals apart, which the C handles \
     differently there";

/// Where the test program linked with the C differs between its plain run
/// and its run with the memory checker: each differing stream with its
/// line, or how the two ended, both sides on a line of their own; `None`
/// when it does not.
pub(crate) fn difference(plain: &End, checked: &End) -> Option<String> {
    let sides = |plain: &str, checked: &str| {
        format!("\nplain: {plain}\nwith the memory checker: {checked}")
    };
    if let (End::Clean(p), End::Clean(c)) = (plain, checked) {
        let parts: Vec<String> = [
            ("stdout", &p.stdout, &c.stdout),
            ("stderr", &p.stderr, &c.stderr),
        ]
        .into_iter()
        .filter_map(|(stream, a, b)| {
            let d = diff_lines::difference(a, b)?;
            Some(format!("{stream} {}{}", d.at, sides(&d.a, &d.b)))
        })
        .collect();
        return (!parts.is_empty()).then(|| parts.join("\n"));
    }
    (!plain.same_as(checked)).then(|| {
        format!(
            "the run ends differently{}",
            sides(&plain.words(), &checked.words())
        )
    })
}

/// The two builds of the test program linked with the C alone.
pub(crate) struct Builds<'a> {
    /// How they are run.
    pub confined: &'a Confinement<'a>,
    /// Built without the checker.
    pub plain: &'a Path,
    /// Built with it.
    pub checked: &'a Path,
    /// The test program is built with the stand-in for signals.
    pub signals: bool,
}

/// What the C does otherwise under the checker.
enum Differs {
    /// Nothing.
    Not,
    /// Only what it does with signals.
    InSignals,
    /// This.
    So(String),
}

/// Compare the two builds' runs. C that leaves its signal handling out
/// under the checker (zstd does) prints otherwise for that alone, which the
/// judge copes with ([`crate::sanitizers_rust::ask_again_silent`]): both are
/// then run once more with the stand-in silent.
fn differs(builds: &Builds<'_>, plain: &End, checked: &End) -> Result<Differs, Error> {
    let Some(words) = difference(plain, checked) else {
        return Ok(Differs::Not);
    };
    if builds.signals && matches!((plain, checked), (End::Clean(_), End::Clean(_))) {
        let (name, value) = crate::signals::OFF;
        let mut env: Vec<(&str, &std::ffi::OsStr)> = vec![(name, std::ffi::OsStr::new(value))];
        let silent = |bin: &Path, env: &[(&str, &std::ffi::OsStr)]| -> Result<End, Error> {
            let extras = Extras { env, collect: None };
            let (run, _) = builds.confined.run_driver_with(bin, &[], &extras)?;
            Ok(End::of(&run))
        };
        let plain = silent(builds.plain, &env)?;
        env.extend(
            (crate::sanitizers_rust::ENV.iter()).map(|(k, v)| (*k, std::ffi::OsStr::new(*v))),
        );
        if difference(&plain, &silent(builds.checked, &env)?).is_none() {
            return Ok(Differs::InSignals);
        }
    }
    Ok(Differs::So(words))
}

/// The `sanitizers` check `check` of a test program, whose run was `run`,
/// held to `plain`, the same test program's run without the checker: red
/// where the two differ. A sanitizer's report, a run stopped at the time
/// limit and a result that varies keep their own words.
pub(crate) fn held_to_plain(
    check: Check,
    run: &Run,
    plain: &End,
    builds: &Builds<'_>,
) -> Result<Check, Error> {
    let own_words = harness_core::verdict::says_test_varies(&check.detail)
        || match run {
            Ok(_) => false,
            Err(RunFailure::Exited { stderr, .. }) => crate::sanitizer_words::reported(stderr),
            Err(_) => true,
        };
    if own_words {
        return Ok(check);
    }
    Ok(match differs(builds, plain, &End::of(run))? {
        Differs::Not if check.passed => Check {
            detail: format!("{}, and prints the same as without them", check.detail),
            ..check
        },
        Differs::Not => check,
        Differs::InSignals => Check {
            detail: format!("{}; {SIGNALS_NOT_COMPARED}", check.detail),
            ..check
        },
        Differs::So(words) => Check {
            detail: match check.passed {
                true => format!("{CHECKED_DIFFERS_LEAD_IN}{words}"),
                false => format!("{CHECKED_DIFFERS_LEAD_IN}{words}\n{}", check.detail),
            },
            passed: false,
            ..check
        },
    })
}

/// What a verdict's checks with the memory checker saw of the C alone.
pub(crate) struct Seen<'a> {
    /// The `sanitizers` check: this piece still C, the others as they stand.
    pub check: &'a Check,
    /// How that run ended.
    pub checked: &'a End,
    /// How the same test program ended without the checker.
    pub plain: &'a End,
    /// The `sanitizers-rust` check, when the piece's Rust ran there too.
    pub with_the_rust: Option<&'a Check>,
}

/// One run of a program built with the checker.
pub(crate) struct Ran {
    /// Its `sanitizers` check.
    pub check: Check,
    /// How it ended.
    pub end: End,
    /// The program.
    pub program: PathBuf,
}

/// The same test program with the checker, this piece still C, linked with
/// other choices among the other pieces' Rust and their C.
pub(crate) trait OtherPieces {
    /// The pieces the failed run linked as Rust, in the plan's order.
    fn as_rust(&self) -> Vec<String>;
    /// Run it with `rust` alone as Rust and every other piece as its C, or
    /// with every piece as its C (`None`). `None` when that program does not
    /// link.
    fn run(&self, rust: Option<&str>) -> Result<Option<Ran>, Error>;
}

/// Whose doing a failure with the memory checker on is, when it is not the
/// judged Rust's.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Whose {
    /// The Rust of other pieces.
    OtherRust(Search),
    /// The test program: it prints what such a build changes.
    TestProgram,
    /// The test program fails there, which it did not when it was accepted.
    Changed,
}

/// What was found out about the other pieces' Rust, one at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Search {
    /// Every piece the failed run linked as Rust.
    linked: Vec<String>,
    /// Those whose Rust alone makes it fail.
    alone: Vec<String>,
    /// How many could be tried.
    tried: usize,
    /// What was seen is no failure: the test program prints something else.
    only_prints: bool,
}

/// No new run is started after this long.
const SEARCH_FOR: Duration = Duration::from_secs(120);

/// The pieces among `others` whose Rust makes the test program fail
/// (`fails`) with every other piece as its C: each is tried, in the plan's
/// order, as long as `time` allows a new run to start.
fn who_alone(
    others: &dyn OtherPieces,
    time: Duration,
    fails: &dyn Fn(&Ran) -> Result<bool, Error>,
) -> Result<Search, Error> {
    let linked = others.as_rust();
    let mut found = Search {
        linked: linked.clone(),
        ..Search::default()
    };
    // The only one is the one: that run was made already.
    if linked.len() == 1 {
        return Ok(Search {
            tried: 1,
            alone: linked,
            ..found
        });
    }
    let start = Instant::now();
    for piece in linked {
        if start.elapsed() >= time {
            break;
        }
        if let Some(run) = others.run(Some(&piece))? {
            found.tried += 1;
            if fails(&run)? {
                found.alone.push(piece);
            }
        }
    }
    Ok(found)
}

/// After a failed check with the memory checker on: whether the C, with no
/// Rust of this piece, already fails or prints otherwise there. `None` when
/// it does not, and the Rust is what the failure is about. Else the refusal
/// that says whose doing it is and what to do; it asks no model, and is no
/// verdict.
pub(crate) fn not_the_rust(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    seen: &Seen<'_>,
    builds: &Builds<'_>,
    others: &dyn OtherPieces,
) -> Result<Option<Error>, Error> {
    // A test program that does not give one result has words of its own.
    if says_test_varies(&seen.check.detail) {
        return Ok(None);
    }
    let what = if seen.check.passed {
        match differs(builds, seen.plain, seen.checked)? {
            Differs::Not | Differs::InSignals => return Ok(None),
            Differs::So(words) => words,
        }
    } else {
        seen.check.detail.clone()
    };
    // Whether a run does what was seen: it fails, or, when what was seen is
    // a difference, prints otherwise than the plain build.
    let fails = |ran: &Ran| -> Result<bool, Error> {
        if !ran.check.passed || !seen.check.passed {
            return Ok(!ran.check.passed);
        }
        let builds = Builds {
            checked: &ran.program,
            ..*builds
        };
        Ok(matches!(
            differs(&builds, seen.plain, &ran.end)?,
            Differs::So(_)
        ))
    };
    // Does it go away with every other piece's Rust?
    let goes_away = !others.as_rust().is_empty()
        && match others.run(None)? {
            Some(run) => !fails(&run)?,
            None => false,
        };
    let whose = match (goes_away, seen.check.passed) {
        (true, only_prints) => Whose::OtherRust(Search {
            only_prints,
            ..who_alone(others, SEARCH_FOR, &fails)?
        }),
        (false, true) => Whose::TestProgram,
        (false, false) => Whose::Changed,
    };
    Ok(Some(Error::NotJudged {
        unit: unit.id.clone(),
        words: words(target, facts, unit, &whose, &what, seen.with_the_rust)?,
    }))
}

/// What the judge has to say of the piece's own Rust in the run with the
/// checker, when that check failed and its words are not about the test
/// program or the C.
fn against_the_rust(check: Option<&Check>) -> Option<&str> {
    check
        .filter(|c| !c.passed)
        .map(|c| c.detail.as_str())
        .filter(|d| !d.starts_with(BUILD_DEPENDENT_LEAD_IN) && !says_test_varies(d))
}

/// What the C says of the checker, as far as the words need it.
struct TheC {
    /// Where the C of these pieces names the checker.
    places: Option<String>,
    /// The switches given already, when any is and none is offered beside
    /// them.
    given: Option<String>,
    /// The line of `harness.toml` that gives the switch it seems to offer.
    setting: Option<String>,
    /// What stands around the checker's lines, when no switch is offered.
    around: Option<String>,
}

/// The refusal, in plain words.
fn words(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    whose: &Whose,
    what: &str,
    with_the_rust: Option<&Check>,
) -> Result<String, Error> {
    let id = &unit.id;
    let command = |c: &str| harness_core::runtime_view::command_line(c, target.tool.as_deref());
    let ledger = harness_core::ledger::Ledger::of(target);
    let plan = harness_core::deps::plan_for(&ledger, unit)?;
    let notice = match (&plan, whose) {
        // Only the C that was in that run counts.
        (Some(plan), Whose::OtherRust(_)) => {
            let mut units = vec![unit];
            units.extend(harness_core::deps::transitive(plan, unit)?);
            memory_checker::notice_of_units(target, facts, &units)
        }
        (Some(plan), _) => memory_checker::notice(target, facts, plan),
        (None, _) => memory_checker::notice_of_unit(target, facts, unit),
    }
    .filter(|n| !n.another_only);
    let switches = Switches::of(&target.config).map_err(Error::InvalidPlan)?;
    let setting = notice.as_ref().and_then(|n| n.setting_line(&switches));
    let the_c = TheC {
        places: notice.as_ref().map(memory_checker::Notice::places_words),
        given: (setting.is_none() && !switches.is_empty()).then(|| switches.words()),
        around: (notice.as_ref())
            .filter(|_| setting.is_none())
            .and_then(memory_checker::Notice::around_words),
        setting,
    };
    let mut said = match against_the_rust(with_the_rust) {
        None => format!("{id}'s Rust was not judged, and nothing is said against it. "),
        Some(_) => format!("{id}'s Rust was not judged. "),
    };
    match whose {
        Whose::OtherRust(found) => said.push_str(&other_rust_words(
            target,
            facts,
            plan.as_ref(),
            found,
            what,
            &the_c,
            &command,
        )?),
        Whose::TestProgram | Whose::Changed => {
            said.push_str(&test_program_words(target, unit, whose, what, &command));
            if let Some(line) = &the_c.setting {
                said.push_str(&format!(
                    " Or, when the C is what does something else there: it seems to offer a switch \
                     against that. Have {line} under [oracle] in {} (`{}` says where it was read, \
                     and what it may cost).",
                    memory_checker::config_rel(target),
                    command("plan")
                ));
            } else if let Some(around) = &the_c.around {
                said.push_str(&format!(
                    " The C names the checker, and offers no switch on the lines that ask for it; \
                     {around}."
                ));
            }
        }
    }
    if let Some(own) = against_the_rust(with_the_rust) {
        said.push_str(&format!(
            "\nWith this piece's own Rust linked, the judge saw this there: {own}\nThat may come \
             from the same cause, or be a fault of this Rust: it is judged for it once the cause \
             above is gone."
        ));
    }
    Ok(said)
}

/// Whose test program must change, and how: one the harness wrote is
/// measured again, one written by hand is the person's to edit.
fn test_program_words(
    target: &TargetContext,
    unit: &Unit,
    whose: &Whose,
    what: &str,
    command: &dyn Fn(&str) -> String,
) -> String {
    let ledger = harness_core::ledger::Ledger::of(target);
    let by_hand = harness_core::driver::written_by_hand(&ledger, unit);
    let measure = command(&format!("gen-driver {} --measure-again", unit.id));
    let edit = |path: &str| {
        format!(
            "It was written by hand ({}), so it is yours to edit: take out what it prints that \
             such a build changes (a size, an address, a count of bytes the C keeps)",
            harness_core::text::safe_line(path)
        )
    };
    match (whose, by_hand) {
        (Whose::Changed, None) => format!(
            "With the memory checker on, its test program fails with every piece as C, so with no \
             Rust at all: {what}\nIt did not when it was accepted: something changed since, or it \
             does not happen on every run. Run `{measure}`."
        ),
        (Whose::Changed, Some(path)) => format!(
            "With the memory checker on, its test program fails with every piece as C, so with no \
             Rust at all: {what}\nSo it is the test program that is wrong there, or the C. The \
             test program was written by hand ({}), so it is yours to mend where the lines above \
             point to it.",
            harness_core::text::safe_line(&path)
        ),
        (_, by_hand) => format!(
            "Its test program prints something else when the C is built with the memory checker, \
             with no Rust linked at all: {what}\nNo Rust can match both, so the test program is \
             what must change{}",
            match by_hand {
                None => format!(
                    ": run `{measure}`, which measures it by this rule and says what to do next."
                ),
                Some(path) => format!(". {}.", edit(&path)),
            }
        ),
    }
}

/// `A`, `A and B`, `A, B and C`: all of `names`.
fn all_of(names: &[String]) -> String {
    memory_checker::some_of(names, names.len())
}

/// The words when the Rust of other pieces makes the test program fail: which
/// pieces, what may be behind it as far as it is known, and what helps.
fn other_rust_words(
    target: &TargetContext,
    facts: &Facts,
    plan: Option<&Plan>,
    found: &Search,
    what: &str,
    the_c: &TheC,
    command: &dyn Fn(&str) -> String,
) -> Result<String, Error> {
    let does = match found.only_prints {
        true => "prints something else than without it",
        false => "fails",
    };
    let mut said = format!(
        "With the memory checker on, and this piece still C, its test program {does} already: \
         {what}\nWith every other piece as its C too it does not, so the Rust of another piece \
         has a part in it. "
    );
    let not_tried = found.linked.len() - found.tried;
    let left = match not_tried {
        0 => String::new(),
        n => format!(
            " {} of the {} pieces linked as Rust {} tried, and {n} not (no new try is started \
             after {} seconds, nor one of a program that does not link).",
            found.tried,
            found.linked.len(),
            if found.tried == 1 { "was" } else { "were" },
            SEARCH_FOR.as_secs()
        ),
    };
    let (whose_rust, more_than_one) = match found.alone.as_slice() {
        [one] if found.linked.len() == 1 => {
            said.push_str(&format!("The only one linked as Rust is {one}."));
            (format!("{one}'s Rust"), false)
        }
        [one] => {
            said.push_str(&format!(
                "It is {one}: with its Rust alone, and every other piece as its C, the test \
                 program {does}.{left}"
            ));
            (format!("{one}'s Rust"), false)
        }
        [] if not_tried == 0 => {
            said.push_str(&format!(
                "None of them does it alone, so it takes several together. Linked as Rust \
                 were {}.",
                all_of(&found.linked)
            ));
            ("the Rust of one of them".to_string(), true)
        }
        [] => {
            said.push_str(&format!(
                "None of those tried does it alone.{left} It is one that was not tried, or \
                 several together. Linked as Rust were {}.",
                all_of(&found.linked)
            ));
            ("the Rust of one of them".to_string(), true)
        }
        many => {
            said.push_str(&format!(
                "Each of {} does it alone: with its Rust, and every other piece as its C, the test \
                 program {does}.{left}",
                all_of(many)
            ));
            ("the Rust of each of them".to_string(), true)
        }
    };
    let config = memory_checker::config_rel(target);
    let wrong = "does something wrong with memory, which only the checker shows";
    let both = |places: &str| {
        format!(
            "\nTwo things can be behind it. The C names the checker ({places}), so it may do \
             something else when it is built with it, which no Rust can know of; or {whose_rust} \
             {wrong}."
        )
    };
    match (&the_c.places, &the_c.given, &the_c.setting) {
        (None, ..) => said.push_str(&format!(
            "\nNo C in that run names the checker, so {whose_rust} probably {wrong}."
        )),
        (_, Some(given), _) => said.push_str(&format!(
            "\nThe builds with the memory checker are given {given} already, so {whose_rust} \
             probably {wrong}."
        )),
        (Some(places), None, Some(line)) => said.push_str(&format!(
            "{} The C seems to offer a switch against the first: have {line} under [oracle] in \
             {config} (`{}` says where it was read, and what it may cost). If the same is said \
             with it, it is the Rust.",
            both(places),
            command("plan")
        )),
        (Some(places), None, None) => said.push_str(&format!(
            "{} {} A switch you know of goes under [oracle] in {config} as {} = [\"NAME\"].",
            both(places),
            match &the_c.around {
                Some(around) => format!(
                    "The C offers no switch against the first on the lines that ask for the \
                     checker; {around}."
                ),
                None => "Nothing in the C seems to offer a switch against the first.".to_string(),
            },
            memory_checker::SETTING
        )),
    }
    if more_than_one {
        said.push_str(&format!(
            "\n`{}` checks one of them by itself, and may pass: its own test program may not \
             reach the fault.",
            command("verify <piece>")
        ));
    } else if let [one] = found.alone.as_slice() {
        said.push_str(&format!(
            "\n`{}` checks it by itself, and may pass: its own test program may not reach the \
             fault.",
            command(&format!("verify {one}"))
        ));
        if let Some(ask) = plan.and_then(|p| p.unit(one).ok()).and_then(|u| {
            let attempt = made_by(target, facts, u)?;
            Some(command(&format!(
                "migrate {one} --from {attempt} --steer \"<what was seen>\" --promote"
            )))
        }) {
            said.push_str(&format!(
                " `{ask}` asks a model for another Rust of it, told in your words what was seen \
                 here."
            ));
        }
    }
    Ok(said)
}

/// The try the Rust of `unit` in use came from, when a note can be given
/// over it.
fn made_by(target: &TargetContext, facts: &Facts, unit: &Unit) -> Option<String> {
    use harness_core::attempts;
    let ledger = harness_core::ledger::Ledger::of(target);
    let digest = attempts::unit_crate_digest(&ledger, unit).ok()??;
    let records = attempts::load_unit_attempts(&ledger, &unit.id).ok()?;
    let (unit_source, driver) = attempts::current_binding(target, facts, unit).ok()?;
    let found = attempts::try_in_use(&records, &unit_source, &driver, &digest).ok()?;
    Some(found.found.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Pieces linked as Rust, those whose Rust alone fails, and those whose
    /// program does not link; what was run is written down.
    struct Pieces {
        linked: Vec<String>,
        failing: Vec<&'static str>,
        no_link: Vec<&'static str>,
        ran: RefCell<Vec<String>>,
    }

    impl OtherPieces for Pieces {
        fn as_rust(&self) -> Vec<String> {
            self.linked.clone()
        }
        fn run(&self, rust: Option<&str>) -> Result<Option<Ran>, Error> {
            let name = rust.expect("one piece").to_string();
            self.ran.borrow_mut().push(name.clone());
            let passed = !self.failing.contains(&name.as_str());
            Ok((!self.no_link.contains(&name.as_str())).then(|| Ran {
                check: Check {
                    name: "sanitizers".into(),
                    passed,
                    detail: String::new(),
                },
                end: End::Failed,
                program: PathBuf::new(),
            }))
        }
    }

    fn pieces(linked: &[&str], failing: &[&'static str]) -> Pieces {
        Pieces {
            linked: linked.iter().map(|s| s.to_string()).collect(),
            failing: failing.to_vec(),
            no_link: Vec::new(),
            ran: RefCell::default(),
        }
    }

    fn search(pieces: &Pieces, time: Duration) -> Search {
        who_alone(pieces, time, &|ran| Ok(!ran.check.passed)).expect("search")
    }

    #[test]
    fn each_piece_is_tried_alone_in_the_plans_order_until_the_time_is_up() {
        let all = pieces(&["u-a", "u-b", "u-c"], &["u-b", "u-c"]);
        let found = search(&all, SEARCH_FOR);
        assert_eq!(
            (found.alone, found.tried),
            (vec!["u-b".into(), "u-c".into()], 3)
        );
        assert_eq!(*all.ran.borrow(), ["u-a", "u-b", "u-c"]);

        // No time: nothing is started, and it is said how many were not.
        let late = pieces(&["u-a", "u-b", "u-c"], &["u-b"]);
        let found = search(&late, Duration::ZERO);
        assert_eq!((found.alone.len(), found.tried), (0, 0));
        assert!(late.ran.borrow().is_empty());

        // The only one is it, with no further run.
        let one = pieces(&["u-a"], &["u-a"]);
        assert_eq!(search(&one, Duration::ZERO).alone, ["u-a"]);
        assert!(one.ran.borrow().is_empty());

        // A program that does not link says nothing of its piece.
        let mut odd = pieces(&["u-a", "u-b"], &["u-a"]);
        odd.no_link = vec!["u-a"];
        let found = search(&odd, SEARCH_FOR);
        assert_eq!((found.alone.len(), found.tried), (0, 1));
    }

    /// How many were tried and how many not is said beside what was found.
    #[test]
    fn a_search_cut_short_says_so() {
        let root = std::env::temp_dir();
        let config =
            toml::from_str("schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n")
                .expect("config");
        let target = TargetContext::folder_form(root, config);
        let the_c = TheC {
            places: None,
            given: None,
            setting: None,
            around: None,
        };
        let words = |alone: &[&str], tried: usize| {
            let found = Search {
                linked: ["u-a", "u-b", "u-c"].map(String::from).into(),
                alone: alone.iter().map(|s| s.to_string()).collect(),
                tried,
                only_prints: false,
            };
            let command = |c: &str| format!("harness {c}");
            other_rust_words(
                &target,
                &Facts::default(),
                None,
                &found,
                "x",
                &the_c,
                &command,
            )
            .expect("words")
        };
        let none = words(&[], 2);
        assert!(
            none.contains(
                "None of those tried does it alone. 2 of the 3 pieces linked as Rust were \
                 tried, and 1 not (no new try is started after 120 seconds, nor one of a program \
                 that does not link). It is one that was not tried, or several together. Linked as Rust were u-a, u-b and u-c."
            ),
            "{none}"
        );
        let one = words(&["u-b"], 2);
        assert!(
            one.contains("It is u-b: ") && one.contains("2 of the 3 pieces"),
            "{one}"
        );
        let two = words(&["u-b", "u-c"], 3);
        assert!(
            two.contains("Each of u-b and u-c does it alone") && !two.contains("tried"),
            "{two}"
        );
    }
}
