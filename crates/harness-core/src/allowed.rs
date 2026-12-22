//! What a piece's Rust may do only after the person said yes to it: the
//! permissions recorded in the plan's `allowed` list
//! ([`crate::plan::Unit::allowed`]), written by `harness allow`.
//!
//! Most of what a piece's Rust may use follows from what its C uses
//! ([`crate::grants`]): a piece whose C opens files gets files. Two things
//! are asked first, because the checks see only part of them: reading the
//! program's environment (every run the judge makes has the same small one,
//! so a variable counts only where a scenario sets it), and handling signals
//! (no run is ever sent one). A piece whose C does one of them stays in C
//! until the person allows it for that piece, and the refusal names the
//! command that asks.
//!
//! The yes counts only where it was said: the plan is a file of the project,
//! and one that came with a download or a pull may hold any word. So
//! `harness allow` writes it twice, into the plan and into this computer's
//! own record outside the project ([`crate::adopt::say_yes`]), and a yes the
//! plan alone holds gives nothing ([`Standing::SaidElsewhere`]). For a part
//! of a cut file it counts only while the part's text is the one it was said
//! for ([`Earlier`]): a cut made again can move other functions into it.
//!
//! The person's yes changes nothing else: the piece's C, its verdict and
//! every other piece stay what they were.

use crate::facts::Facts;
use crate::grants;
use crate::plan::Unit;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One thing a piece's Rust may do only with the person's yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    /// To read an environment variable (C's `getenv`), never to set one.
    Environment,
    /// To say what happens when a signal arrives, and to raise one in its
    /// own program (C's `signal` and `raise`).
    ///
    /// Those two and no more. They are what a program needs to clean up when
    /// a person presses Ctrl-C, and every C has them. `sigaction` and the
    /// masks do more than one safe item could say (flags, a handler that is
    /// told who sent the signal, signals held back), `kill` reaches other
    /// programs, and `alarm` and the timers send signals nobody asked for at
    /// a time no test repeats: a piece that uses one stays in C.
    Signals,
}

/// Every permission, in the order a line names them.
pub const PERMISSIONS: [Permission; 2] = [Permission::Environment, Permission::Signals];

impl Permission {
    /// The word the plan records and the person types.
    pub fn word(self) -> &'static str {
        match self {
            Permission::Environment => "environment",
            Permission::Signals => "signals",
        }
    }

    /// The permission `word` names.
    pub fn from_word(word: &str) -> Option<Permission> {
        PERMISSIONS.into_iter().find(|p| p.word() == word)
    }

    /// The names of C's library it covers, as C's text has them. Every other
    /// name of their classes stays impossible to allow.
    pub fn covers(self) -> &'static [&'static str] {
        match self {
            Permission::Environment => &["getenv"],
            Permission::Signals => &["signal", "raise"],
        }
    }

    /// What the piece's C does, in words a person reads.
    pub fn does(self) -> &'static str {
        match self {
            Permission::Environment => "reads the program's environment",
            Permission::Signals => "says what happens when a signal arrives, or raises one",
        }
    }
}

/// The names of C's library that need a yes, whichever permission covers
/// them.
pub fn covered(name: &str) -> Option<Permission> {
    PERMISSIONS.into_iter().find(|p| p.covers().contains(&name))
}

/// The permissions the unit's C needs, with the names it calls that need
/// them: what its C does, whether or not the person said yes. Nothing for a
/// piece whose files are no longer the target's (its file was cut into parts
/// since, and they are pieces of their own).
pub fn needed(facts: &Facts, unit: &Unit) -> Vec<(Permission, Vec<&'static str>)> {
    let there = |f: &String| facts.files.iter().any(|file| file.path == *f);
    if !facts.files.is_empty() && !unit.files.is_empty() && !unit.files.iter().any(there) {
        return Vec::new();
    }
    let called = grants::library_names(facts, unit);
    PERMISSIONS
        .into_iter()
        .filter_map(|p| {
            let names: Vec<&'static str> = p
                .covers()
                .iter()
                .copied()
                .filter(|n| called.contains(n))
                .collect();
            (!names.is_empty()).then_some((p, names))
        })
        .collect()
}

/// Where the person's yes to one permission stands for a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The plan says it and the person said it on this computer
    /// ([`crate::adopt::say_yes`]): the only one that counts.
    Said,
    /// The plan says it, and no yes said on this computer covers it: it came
    /// with the project (an adopted folder, a pulled change), or was said
    /// here for another text of a part of a cut file ([`Earlier`]). It gives
    /// nothing.
    SaidElsewhere,
    /// The plan does not say it.
    NotSaid,
}

/// A yes the person did say on this computer, that does not cover the piece
/// as it is: its one file is a part of a cut file ([`crate::cut`]), and a cut
/// made again can move other functions into it, which nobody was asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Earlier {
    /// Said for another text of its C.
    OtherText,
    /// Said before the harness kept which text a yes was for.
    NoText,
}

impl Earlier {
    /// Why such a yes does not count, where a yes the plan alone holds is
    /// told of with [`SAID_ELSEWHERE_WORDS`].
    pub fn words(self) -> &'static str {
        match self {
            Earlier::OtherText => {
                "you allowed this for its C as it was then, before its file was cut again, and \
                 that yes does not cover its C as it is now"
            }
            Earlier::NoText => {
                "you allowed this before the harness kept which C a yes to a part of a file was \
                 for, so it asks you once more"
            }
        }
    }
}

/// Why the yes the plan holds to `permission` does not count
/// ([`Standing::SaidElsewhere`]), in words a person reads.
pub fn elsewhere_words(unit: &Unit, permission: Permission) -> &'static str {
    (unit.said_before.iter())
        .find(|(p, _)| *p == permission)
        .map_or(SAID_ELSEWHERE_WORDS, |(_, earlier)| earlier.words())
}

/// Why a permission that waits does: nobody said yes, or the yes the plan
/// holds does not count here.
fn why_it_waits(unit: &Unit, permission: Permission) -> &'static str {
    match standing(unit, permission) {
        Standing::SaidElsewhere => elsewhere_words(unit, permission),
        _ => "you have not allowed it",
    }
}

/// What the Rust of the crate at `dir` does that needs a yes the unit does
/// not have, in a sentence that starts with "its Rust" and ends with the way
/// out; `None` when it does nothing of the kind. What is asked is what this
/// Rust really does ([`crate::worth_knowing::needs_a_yes`]), never which of
/// the harness's functions stand in the crate. `command` spells a command
/// for this target.
pub fn does_without_a_yes(
    facts: &Facts,
    unit: &Unit,
    dir: &Path,
    command: impl Fn(&str) -> String,
) -> Option<String> {
    let waiting = waiting(facts, unit);
    if waiting.is_empty() {
        return None;
    }
    let uses = crate::worth_knowing::needs_a_yes(dir, true);
    let (p, names, places) = waiting.iter().find_map(|(p, names)| {
        let (_, places) = uses.iter().find(|(used, _)| used == p)?;
        Some((p, names, places))
    })?;
    Some(format!(
        "its Rust {} ({}), as its C does ({}), and {}. `{}` shows what that means and what the \
         checks see of it",
        p.does(),
        crate::worth_knowing::places_words(places),
        names.join(", "),
        why_it_waits(unit, *p),
        command(&format!("allow {} {}", unit.id, p.word()))
    ))
}

/// What the Rust of the crate at `dir` does that needs a yes and that the
/// unit's C does not do at all, in a sentence: no yes would help, so it is a
/// red of the judge's, for whoever wrote the Rust to put right. So is Rust
/// that holds a way round the names this reads
/// ([`crate::worth_knowing::ways_round_the_names`]). `None` when it does
/// nothing of the kind. Read from the text as [`does_without_a_yes`] is.
pub fn beyond_its_c(facts: &Facts, unit: &Unit, dir: &Path) -> Option<String> {
    let needed = needed(facts, unit);
    let holds_sys = crate::program::has_sys_module(dir);
    let more: Vec<String> = crate::worth_knowing::needs_a_yes(dir, holds_sys)
        .iter()
        .filter(|(p, _)| needed.iter().all(|(n, _)| n != p))
        .map(|(p, places)| {
            let places = crate::worth_knowing::places_words(places);
            format!("{} ({places})", p.does())
        })
        .collect();
    let mut said = Vec::new();
    if !more.is_empty() {
        said.push(format!(
            "its Rust {}, and its C does not: a piece's Rust may do only what its C does",
            more.join(" and ")
        ));
    }
    let round = crate::worth_knowing::ways_round_the_names(dir);
    if !round.is_empty() {
        said.push(format!(
            "its Rust uses {}, which can hide what it does from this check: a piece's Rust may \
             not use `link_name`, a `path` attribute or `include!`",
            crate::worth_knowing::places_words(&round)
        ));
    }
    (!said.is_empty()).then(|| said.join("; "))
}

/// Where the person's yes to `permission` stands for the unit.
pub fn standing(unit: &Unit, permission: Permission) -> Standing {
    if !unit.allowed.iter().any(|w| w == permission.word()) {
        Standing::NotSaid
    } else if unit.said_here.contains(&permission) {
        Standing::Said
    } else {
        Standing::SaidElsewhere
    }
}

/// The person allowed `permission` for this unit on this computer, and its C
/// still needs it. A yes to something the C no longer does gives its Rust
/// nothing.
pub fn holds(facts: &Facts, unit: &Unit, permission: Permission) -> bool {
    standing(unit, permission) == Standing::Said
        && needed(facts, unit).iter().any(|(p, _)| *p == permission)
}

/// The permissions the unit's C needs that the person has not allowed on
/// this computer.
pub fn waiting(facts: &Facts, unit: &Unit) -> Vec<(Permission, Vec<&'static str>)> {
    needed(facts, unit)
        .into_iter()
        .filter(|(p, _)| standing(unit, *p) != Standing::Said)
        .collect()
}

/// The unit's Rust is in use: its plan status says it was accepted.
pub fn in_rust(unit: &Unit) -> bool {
    matches!(
        unit.status,
        crate::UnitStatus::Verified | crate::UnitStatus::Merged
    )
}

/// What is said of a yes the plan holds and this computer has no record of.
pub const SAID_ELSEWHERE_WORDS: &str =
    "the plan says this was allowed, but no yes of yours is recorded on this computer";

/// Whose the yes is, said to an agent where it could give one.
pub const PERSONS_YES_WORDS: &str = "this yes is the person's: ask them, an agent never gives it";

/// The environment variables a unit's C reads, as far as its text says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariablesRead {
    /// The names, in alphabetical order.
    pub names: Vec<String>,
    /// Some call's name is not written as plain text (it is worked out while
    /// the program runs, or the call itself is made by a macro).
    pub some_unnamed: bool,
}

impl VariablesRead {
    /// The names in one line, for a person.
    pub fn words(&self) -> String {
        match (self.names.is_empty(), self.some_unnamed) {
            (true, _) => "which variables, its text does not say plainly".to_string(),
            (false, false) => self.names.join(", "),
            (false, true) => format!(
                "{}, and at least one more whose name its text does not say plainly",
                self.names.join(", ")
            ),
        }
    }
}

/// The environment variables the C files `files` (relative to `root`) read:
/// the name of each `getenv` call, written as a text, or as a macro that is
/// plain text in one of those files or in one they include (`closure`). A
/// file that cannot be read, and a call whose name cannot be told, count as
/// unnamed. Read from the source as it is written, so a call an `#if` leaves
/// out of this build is named too.
pub fn variables_read(root: &Path, files: &[String], closure: &[String]) -> VariablesRead {
    let read = |rel: &String| std::fs::read(root.join(rel)).ok();
    let own: Vec<Option<Vec<u8>>> = files.iter().map(read).collect();
    let included: Vec<Vec<u8>> = (closure.iter())
        .filter(|f| !files.contains(f))
        .filter_map(read)
        .collect();
    let mut out = variables_in(
        &own.iter().flatten().map(Vec::as_slice).collect::<Vec<_>>(),
        &included.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    );
    out.some_unnamed |= own.iter().any(Option::is_none);
    out
}

/// [`variables_read`] of the texts themselves: the calls are looked for in
/// `own`, the macros in `included` too.
fn variables_in(own: &[&[u8]], included: &[&[u8]]) -> VariablesRead {
    let mut texts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut asked: Vec<Option<String>> = Vec::new();
    for (i, bytes) in own.iter().chain(included).enumerate() {
        let text = crate::sources::strip_comments(bytes);
        let text = String::from_utf8_lossy(&text).into_owned();
        plain_text_macros(&text, &mut texts);
        if i < own.len() {
            asked.extend(getenv_arguments(&text));
        }
    }
    // The C calls it (the caller knows): no text that shows the call means a
    // call the text does not name.
    let mut some_unnamed = asked.is_empty();
    let mut names = BTreeSet::new();
    for name in asked {
        match name.as_deref().map(|n| (plain_text(n), texts.get(n))) {
            Some((Some(text), _)) => {
                names.insert(crate::text::safe_line(text));
            }
            Some((None, Some(found))) => {
                names.extend(found.iter().map(|n| crate::text::safe_line(n)));
            }
            _ => some_unnamed = true,
        }
    }
    VariablesRead {
        names: names.into_iter().collect(),
        some_unnamed,
    }
}

/// Add the macros of `text` that are one plain text (`#define NAME "TEXT"`).
fn plain_text_macros(text: &str, into: &mut BTreeMap<String, BTreeSet<String>>) {
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix("define") else {
            continue;
        };
        let rest = rest.trim();
        let end = rest.find(|c: char| !is_word(c)).unwrap_or(rest.len());
        let (name, value) = rest.split_at(end);
        if let Some(value) = plain_text(value.trim()) {
            into.entry(name.to_string())
                .or_default()
                .insert(value.to_string());
        }
    }
}

/// The inside of `text` when it is one C string with nothing to escape.
fn plain_text(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.is_empty() && !inner.contains(['"', '\\'])).then_some(inner)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The argument of each call of `getenv` in `text`: a quoted text, or a
/// macro's name; `None` where it is anything else.
fn getenv_arguments(text: &str) -> Vec<Option<String>> {
    let mut out = Vec::new();
    for (at, word) in text.match_indices("getenv") {
        if text[..at].ends_with(is_word) || text[at + word.len()..].starts_with(is_word) {
            continue;
        }
        let Some(rest) = text[at + word.len()..].trim_start().strip_prefix('(') else {
            // A mention that is no call: `#define READ getenv`, a pointer.
            out.push(None);
            continue;
        };
        let argument = rest.split([')', '\n']).next().unwrap_or("").trim();
        out.push(
            (plain_text(argument).is_some()
                || (!argument.is_empty() && argument.chars().all(is_word)))
            .then(|| argument.to_string()),
        );
    }
    out
}

/// What the person reads before they allow `permission` for the unit: what
/// its C does, what its Rust may then do and may not, and what the checks
/// compare and do not.
pub fn card(root: &Path, facts: &Facts, unit: &Unit, permission: Permission) -> Vec<String> {
    let id = &unit.id;
    match permission {
        Permission::Environment => {
            let read = variables_read(root, &unit.files, &facts.include_closure(&unit.files));
            vec![
                format!(
                    "{id}'s C reads the program's environment: {}.",
                    read.words()
                ),
                "Its Rust may then read environment variables too, through one function the \
                 harness writes. It may not set, change or remove one."
                    .to_string(),
                ENVIRONMENT_COMPARED.to_string(),
            ]
        }
        Permission::Signals => {
            let names: Vec<&str> = needed(facts, unit)
                .into_iter()
                .filter(|(p, _)| *p == permission)
                .flat_map(|(_, names)| names)
                .collect();
            let mut out = vec![
                format!(
                    "{id}'s C says what happens when a signal arrives (as when a person presses \
                     Ctrl-C), or raises one itself: it calls {}.",
                    names.join(" and ")
                ),
                "Its Rust may then do the same, through functions the harness writes. It may not \
                 send a signal to another program, hold signals back or set a timer."
                    .to_string(),
                SIGNALS_UNSEEN.to_string(),
            ];
            out.push(
                if unit.holds_main() {
                    SIGNALS_COMPARED_MAIN
                } else {
                    SIGNALS_COMPARED
                }
                .to_string(),
            );
            out
        }
    }
}

/// What the checks compare of a variable, said where the person allows it.
pub const ENVIRONMENT_COMPARED: &str =
    "What is compared: every run of the C and of the Rust starts with the same small environment: \
     `PATH` (yours, without any folder inside the project), `TMPDIR` (a folder made for the run) \
     and nothing else of yours. So what a variable changes is compared only where a \
     scenario of your features sets it (`env = { NAME = \"value\" }` in the scenario).";

/// What no check sees of a signal: said first of what the checks do, where
/// the person allows it.
pub const SIGNALS_UNSEEN: &str =
    "What no check sees: a signal that really arrives. The judge never sends one, so what your \
     Rust program does when Ctrl-C is pressed in the middle of its work is not tested. Read the \
     handler yourself, or try it, before you rely on it.";

/// What the checks compare of signals for a piece with a test program.
pub const SIGNALS_COMPARED: &str =
    "What is compared: in the piece's test program alone, those calls reach a stand-in that only \
     writes them in a list. So the checks can compare which signals the C and the Rust set, clear and \
     raise, in what order, and what a handler does when the test program calls it. A test \
     program that never looks at that list is refused.";

/// The same for the piece holding the program's `main`, which has no test
/// program.
pub const SIGNALS_COMPARED_MAIN: &str =
    "What is compared: nothing of it. This piece holds the program's main and is judged by \
     running the whole program, where no signal arrives. Which signals its Rust sets, and what \
     its handlers do, is not checked either.";

/// Who wrote the unit's test program, and whether it can say what the piece
/// does with signals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum TestProgram {
    /// The harness has a record of its check, or there is none: `harness
    /// gen-driver` makes it.
    #[default]
    Harness,
    /// A person wrote it, and `harness gen-driver` never replaces it.
    ByHand {
        /// Where it is, relative to the project root.
        path: String,
        /// It names [`SIGNAL_RECORD`](crate::driver_calls::SIGNAL_RECORD),
        /// as the judge asks of the test program of a piece that handles
        /// signals.
        looks: bool,
    },
}

impl TestProgram {
    /// The unit's, read from the project at `root`.
    pub fn of(root: &Path, ledger: &crate::ledger::Ledger, unit: &Unit) -> TestProgram {
        let Some(path) = unit.oracle_param_str("driver") else {
            return TestProgram::Harness;
        };
        let own = root.join(path);
        let makes =
            own == ledger.driver_path(&unit.id) && ledger.driver_validation_path(&unit.id).exists();
        match std::fs::read(&own) {
            Ok(bytes) if !makes => {
                let text = crate::sources::strip_comments(&bytes);
                let name = crate::driver_calls::SIGNAL_RECORD;
                TestProgram::ByHand {
                    path: path.to_string(),
                    looks: String::from_utf8_lossy(&text)
                        .split(|c| !is_word(c))
                        .any(|word| word == name),
                }
            }
            _ => TestProgram::Harness,
        }
    }
}

/// What a test program written by hand must do for its piece's signals to be
/// compared.
pub const HAND_WRITTEN_MUST: &str =
    "have it declare `const char *ruharness_signal_record(void);` and \
                                 print what that returns after the piece's calls";

/// Why `harness verify` does not check the unit now, in a sentence with the
/// way out, or `None` when it does: its Rust does something that needs the
/// person's yes and has none on this computer, or its test program looks at
/// nothing of the signals it was allowed to handle. The judge refuses such a
/// piece too, and that red would take Rust that works out of the program;
/// said before anything is run, the verdict and the piece's status stay what
/// they are. `command` spells a command for this target, `asks_a_model` one
/// that asks a model.
pub fn stops_a_check(
    root: &Path,
    ledger: &crate::ledger::Ledger,
    facts: &Facts,
    unit: &Unit,
    command: impl Fn(&str) -> String,
    asks_a_model: impl Fn(&str) -> String,
) -> Option<Stops> {
    let stops = |why, for_its_test_program| {
        Some(Stops {
            why,
            for_its_test_program,
        })
    };
    let id = &unit.id;
    let waiting = waiting(facts, unit);
    let signals = holds(facts, unit, Permission::Signals) && !unit.holds_main();
    if waiting.is_empty() && !signals {
        return None;
    }
    let stays = if in_rust(unit) {
        ", and its Rust stays in use"
    } else {
        ""
    };
    let does = (unit.oracle_param_str("rust_crate"))
        .map(|name| ledger.unit_dir(id).join(name))
        .filter(|dir| dir.is_dir())
        .and_then(|dir| does_without_a_yes(facts, unit, &dir, &command));
    if let Some(why) = does {
        return stops(format!("{id} was not checked{stays}: {why}"), false);
    }
    if !signals {
        return None;
    }
    if let TestProgram::ByHand { path, looks } = TestProgram::of(root, ledger, unit) {
        if looks {
            return None;
        }
        let why = format!(
            "{id} was not checked{stays}: you allowed it to handle signals, and its test \
             program, {path}, was written by hand and never asks what the piece did with them. \
             No test ever sends a signal; to have compared what can be, {HAND_WRITTEN_MUST}, \
             then run `{}`",
            command(&format!("verify {id}"))
        );
        return stops(why, true);
    }
    let before = crate::driver::DriverValidation::load(&ledger.driver_validation_path(id))
        .is_ok_and(|v| !v.looked_at_signals());
    if !before {
        return None;
    }
    let why = format!(
        "{id} was not checked{stays}: its test program was made before you allowed it to \
         handle signals, and looks at none of them. Make it again first: `{}`",
        asks_a_model(&format!("gen-driver {id} --promote"))
    );
    stops(why, true)
}

/// Why `harness verify` does not check a unit now ([`stops_a_check`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stops {
    /// In a sentence, with the way out.
    pub why: String,
    /// It is for what its test program does not look at; else for a yes of
    /// the person's that is missing, which is named first: the test program
    /// may need something too.
    pub for_its_test_program: bool,
}

/// What stands recorded of a unit, for what [`status_lines`] says of it.
#[derive(Debug, Clone, Default)]
pub struct Recorded<'a> {
    /// Its verdict.
    pub verdict: Option<&'a crate::Verdict>,
    /// Its test program.
    pub test_program: TestProgram,
}

impl<'a> Recorded<'a> {
    /// The unit's, with its recorded `verdict`.
    pub fn of(
        root: &Path,
        ledger: &crate::ledger::Ledger,
        unit: &Unit,
        verdict: Option<&'a crate::Verdict>,
    ) -> Recorded<'a> {
        Recorded {
            verdict,
            test_program: TestProgram::of(root, ledger, unit),
        }
    }
}

/// What of the unit's signals the check of its Rust compared, as far as its
/// recorded verdict says ([`crate::driver::SIGNALS_TOOLCHAIN_ENTRY`]).
pub fn signals_were_compared(verdict: Option<&crate::Verdict>) -> bool {
    verdict.is_some_and(|v| {
        (v.inputs.toolchain.iter()).any(|t| t == crate::driver::SIGNALS_TOOLCHAIN_ENTRY)
    })
}

/// The lines of `harness state status` under a unit whose C does something
/// that needs a permission: what waits for the person's yes and the command
/// that asks (`command` spells a command for this target), or what was
/// allowed and what the checks do not see of it. Never a promise the yes
/// cannot keep: where something else holds the piece in C
/// ([`grants::held_whatever_is_allowed`]) that is said instead, and a piece
/// already in Rust is never said to stay in C.
pub fn status_lines(
    facts: &Facts,
    unit: &Unit,
    recorded: &Recorded<'_>,
    command: impl Fn(&str) -> String,
) -> Vec<String> {
    let id = &unit.id;
    let mut lines = Vec::new();
    let held = grants::held_whatever_is_allowed(facts, unit);
    let compared = signals_were_compared(recorded.verdict);
    for (p, names) in needed(facts, unit) {
        let names = names.join(", ");
        let ask = format!("`{}`", command(&format!("allow {id} {}", p.word())));
        let unseen = match p {
            Permission::Environment => "",
            Permission::Signals => "no test ever sends a signal; ",
        };
        let standing = standing(unit, p);
        if let Some(why) = held.as_ref().filter(|_| !in_rust(unit)) {
            lines.push(match standing {
                Standing::Said => format!(
                    "{unseen}its C {} ({names}), which you allowed, and that alone does not move \
                     it: {why}",
                    p.does()
                ),
                _ => format!(
                    "{unseen}its C {} ({names}), and your yes to that would not move it: {why}",
                    p.does()
                ),
            });
            continue;
        }
        lines.push(match (p, standing, in_rust(unit)) {
            (_, Standing::SaidElsewhere, false) => format!(
                "{unseen}its C {} ({names}): {}, so it stays in C until you allow it, with {ask}",
                p.does(),
                elsewhere_words(unit, p)
            ),
            (_, Standing::SaidElsewhere, true) => format!(
                "{unseen}its C {} ({names}): {}. Its Rust stays in use, and cannot be checked \
                 or changed here until you allow it, with {ask}",
                p.does(),
                elsewhere_words(unit, p)
            ),
            (_, Standing::NotSaid, false) => format!(
                "{unseen}its C {} ({names}): it stays in C until you allow it, with {ask}",
                p.does()
            ),
            (Permission::Signals, Standing::NotSaid, true) if !compared => {
                before_asked(unit, &names, held.is_none().then_some(&ask))
            }
            (_, Standing::NotSaid, true) => format!(
                "{unseen}its C {} ({names}), and no yes of yours to that is recorded now: its \
                 Rust stays in use, and cannot be checked or changed while it does that too, \
                 until you allow it, with {ask}",
                p.does()
            ),
            (Permission::Environment, Standing::Said, _) => format!(
                "reads the program's environment ({names}), which you allowed: what a \
                 variable changes is compared only where a scenario sets it"
            ),
            (Permission::Signals, Standing::Said, _) if unit.holds_main() => format!(
                "handles signals ({names}), which you allowed: no check compares any of it, \
                 neither what it sets nor what happens when a signal arrives"
            ),
            (Permission::Signals, Standing::Said, true) if !compared => {
                format!(
                "no test ever sends a signal; it handles them ({names}), which you allowed, and \
                 its Rust was accepted before signals were compared, so nothing of them was. To \
                 compare what can be: {}`{}`",
                match &recorded.test_program {
                    TestProgram::Harness =>
                        format!("`{}`, then ", command(&format!("gen-driver {id} --promote"))),
                    TestProgram::ByHand { looks: true, .. } => String::new(),
                    TestProgram::ByHand { path, .. } => format!(
                        "its test program, {path}, was written by hand: {HAND_WRITTEN_MUST}, then "
                    ),
                },
                command(&format!("verify {id}"))
            )
            }
            (Permission::Signals, Standing::Said, _) => format!(
                "handles signals ({names}), which you allowed: no test sends a signal, so what \
                 happens when one arrives in the middle of its work is not compared"
            ),
        });
    }
    // Accepted before the harness looked at signals, with calls no yes
    // covers: its Rust stays, and what was never compared is said.
    let beyond = grants::never_allowed(facts, unit, "signal");
    if in_rust(unit) && !beyond.is_empty() {
        lines.push(format!(
            "no test ever sends a signal, and its C changes how they reach it ({}): its Rust was \
             accepted before the harness looked at signals, and nothing of them was \
             compared. Read its Rust, or try it, before you rely on it there",
            beyond.join(", ")
        ));
    }
    lines
}

/// The line of a piece already in Rust whose C handles signals and that
/// nobody was ever asked about; `ask`: the command that asks, where a yes
/// would help.
fn before_asked(unit: &Unit, names: &str, ask: Option<&String>) -> String {
    let more = match ask {
        Some(ask) if !unit.holds_main() => {
            format!("To have compared what can be, allow it: {ask}")
        }
        _ => "Read its Rust, or try it, before you rely on it there: no check can compare them \
              for this piece"
            .to_string(),
    };
    format!(
        "no test ever sends a signal, and its C handles them ({names}): its Rust was accepted \
         before the harness asked about that, and nothing of its signals was compared. {more}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variables_read_are_named_where_the_text_says_them() {
        let own = b"#include \"a.h\"\n#define LEVEL \"MY_LEVEL\"\n\
             /* getenv(\"NOT_THIS\") */ // getenv(\"NOR_THIS\")\n\
             int f(void) { return getenv( LEVEL ) && getenv(\"HOME\")\n && getenv (THREADS); }\n\
             int mygetenv(int); int g(void) { return mygetenv(3); }\n";
        let included = b"#  define THREADS   \"MY_THREADS\"\n";
        let read = variables_in(&[own], &[included]);
        assert_eq!(read.names, ["HOME", "MY_LEVEL", "MY_THREADS"]);
        assert!(!read.some_unnamed);
        assert_eq!(read.words(), "HOME, MY_LEVEL, MY_THREADS");

        // A name worked out while it runs, and a call a macro makes.
        let read = variables_in(
            &[b"#define READ getenv\nint f(char *n) { return getenv(n) && getenv(\"HOME\"); }\n"],
            &[],
        );
        assert_eq!(read.names, ["HOME"]);
        assert_eq!(
            read.words(),
            "HOME, and at least one more whose name its text does not say plainly"
        );
        // No call its text shows.
        assert_eq!(
            variables_in(&[b"int f(void) { return READ(1); }\n"], &[]).words(),
            "which variables, its text does not say plainly"
        );
    }

    const REST: &str = "id = \"u-x\"\nfiles = [\"src/u.c\"]\nsymbols = [\"f\"]\n";

    fn unit(status: &str, extra: &str) -> Unit {
        toml::from_str(&format!("status = \"{status}\"\n{REST}{extra}")).expect("unit")
    }

    fn calls(names: &[&str]) -> Facts {
        Facts {
            frontend: "t".into(),
            refs: names
                .iter()
                .map(|name| crate::facts::RefRecord {
                    from: "f".into(),
                    file: "src/u.c".into(),
                    to: (*name).into(),
                    refkind: "call".into(),
                    resolved: false,
                })
                .collect(),
            ..Facts::default()
        }
    }

    fn lines(facts: &Facts, unit: &Unit, verdict: Option<&crate::Verdict>) -> String {
        let recorded = Recorded {
            verdict,
            ..Recorded::default()
        };
        status_lines(facts, unit, &recorded, |c| format!("harness {c}")).join("\n")
    }

    fn verdict(looked_at_signals: bool) -> crate::Verdict {
        let mark = crate::driver::SIGNALS_TOOLCHAIN_ENTRY.to_string();
        let inputs = crate::verdict::VerdictInputs {
            toolchain: looked_at_signals.then_some(mark).into_iter().collect(),
            ..Default::default()
        };
        crate::Verdict::new("u-x", inputs, Vec::new())
    }

    /// What `status` says of a piece not in Rust: the yes it waits for, that
    /// no test sends a signal said first; where the plan's yes came from
    /// elsewhere, that; and where something else holds it in C, that, never
    /// a promise that a yes moves it.
    #[test]
    fn a_waiting_piece_says_what_moves_it_and_what_does_not() {
        let handles = calls(&["signal", "raise"]);
        let mut u = unit("pending", "");
        assert_eq!(
            lines(&handles, &u, None),
            "no test ever sends a signal; its C says what happens when a signal arrives, or \
             raises one (signal, raise): it stays in C until you allow it, with `harness allow \
             u-x signals`"
        );
        let came = unit("pending", "allowed = [\"signals\"]\n");
        assert_eq!(
            standing(&came, Permission::Signals),
            Standing::SaidElsewhere
        );
        assert_eq!(
            lines(&handles, &came, None),
            "no test ever sends a signal; its C says what happens when a signal arrives, or \
             raises one (signal, raise): the plan says this was allowed, but no yes of yours is \
             recorded on this computer, so it stays in C until you allow it, with \
             `harness allow u-x signals`"
        );
        // Something no yes covers beside it, or the check that handles
        // signals itself.
        for (facts, unit, other) in [
            (calls(&["signal", "popen"]), u.clone(), "popen"),
            (calls(&["signal", "sigaction"]), u.clone(), "sigaction"),
            (
                handles.clone(),
                unit(
                    "pending",
                    "[oracle]\nkind = \"c-abi-differential\"\nboundary = true\n",
                ),
                "`boundary = true`",
            ),
        ] {
            let said = lines(&facts, &unit, None);
            assert!(
                said.contains("and your yes to that would not move it: u-x stays in C "),
                "{said}"
            );
            assert!(said.contains(other), "{said}");
            assert!(!said.contains("until you allow it"), "{said}");
            let mut yes = unit.clone();
            yes.say_yes(Permission::Signals);
            let said = lines(&facts, &yes, None);
            assert!(
                said.contains("which you allowed, and that alone does not move it: u-x stays"),
                "{said}"
            );
        }
        u.say_yes(Permission::Signals);
        assert!(holds(&handles, &u, Permission::Signals) && waiting(&handles, &u).is_empty());
        assert_eq!(
            lines(&handles, &u, None),
            "handles signals (signal, raise), which you allowed: no test sends a signal, so what \
             happens when one arrives in the middle of its work is not compared"
        );
    }

    /// A piece already in Rust is never said to stay in C: what is true is
    /// that nothing of its signals was compared, with what to run where a
    /// yes helps, and with no command where none would.
    #[test]
    fn an_accepted_piece_is_never_said_to_stay_in_c() {
        let handles = calls(&["signal"]);
        let mut u = unit("verified", "");
        let said = lines(&handles, &u, Some(&verdict(false)));
        assert_eq!(
            said,
            "no test ever sends a signal, and its C handles them (signal): its Rust was accepted \
             before the harness asked about that, and nothing of its signals was compared. To \
             have compared what can be, allow it: `harness allow u-x signals`"
        );
        u.say_yes(Permission::Signals);
        assert_eq!(
            lines(&handles, &u, Some(&verdict(false))),
            "no test ever sends a signal; it handles them (signal), which you allowed, and its \
             Rust was accepted before signals were compared, so nothing of them was. To compare \
             what can be: `harness gen-driver u-x --promote`, then `harness verify u-x`"
        );
        assert_eq!(
            lines(&handles, &u, Some(&verdict(true))),
            "handles signals (signal), which you allowed: no test sends a signal, so what \
             happens when one arrives in the middle of its work is not compared"
        );
        let timers = calls(&["sigaction", "alarm"]);
        let said = lines(&timers, &unit("merged", ""), None);
        assert_eq!(
            said,
            "no test ever sends a signal, and its C changes how they reach it (sigaction, alarm): \
             its Rust was accepted before the harness looked at signals, and nothing of them was \
             compared. Read its Rust, or try it, before you rely on it there"
        );
        for (facts, extra) in [
            (&handles, ""),
            (&handles, "allowed = [\"signals\"]\n"),
            (&calls(&["getenv"]), ""),
            (&calls(&["signal", "popen"]), ""),
            (&calls(&["signal", "sigaction"]), ""),
        ] {
            let said = lines(facts, &unit("verified", extra), None);
            assert!(!said.is_empty() && !said.contains("stays in C"), "{said}");
        }
    }

    /// A piece whose file is no longer the target's (cut into parts since, or
    /// a part of a cut made again into fewer) asks nothing and is allowed
    /// nothing; there again, its yes counts again.
    #[test]
    fn a_piece_whose_file_is_gone_asks_nothing() {
        let mut u = unit("pending", "");
        u.say_yes(Permission::Signals);
        let with = |file: &str| Facts {
            files: vec![crate::facts::FileRecord {
                path: file.into(),
                hash: String::new(),
                includes: Vec::new(),
            }],
            ..calls(&["signal"])
        };
        let (there, gone) = (with(&u.files[0]), with("migration/cut/src/u.c/u-1.c"));
        assert!(holds(&there, &u, Permission::Signals));
        assert!(!holds(&gone, &u, Permission::Signals));
        assert_eq!(lines(&gone, &u, None), "");
        assert!(lines(&there, &u, None).contains("which you allowed"));
        u.allowed.clear();
        assert!(lines(&there, &u, None).contains("until you allow it"));
        assert_eq!(lines(&gone, &u, None), "");
    }
}
