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
/// them: what its C does, whether or not the person said yes.
pub fn needed(facts: &Facts, unit: &Unit) -> Vec<(Permission, Vec<&'static str>)> {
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

/// The person allowed `permission` for this unit, and its C still needs it.
/// A yes to something the C no longer does gives its Rust nothing.
pub fn holds(facts: &Facts, unit: &Unit, permission: Permission) -> bool {
    unit.allowed.iter().any(|w| w == permission.word())
        && needed(facts, unit).iter().any(|(p, _)| *p == permission)
}

/// The permissions the unit's C needs that the person has not allowed.
pub fn waiting(facts: &Facts, unit: &Unit) -> Vec<(Permission, Vec<&'static str>)> {
    needed(facts, unit)
        .into_iter()
        .filter(|(p, _)| !unit.allowed.iter().any(|w| w == p.word()))
        .collect()
}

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
    "What is compared: every run of the C and of the Rust gets the same small environment, with \
     none of your own variables in it. So what a variable changes is compared only where a \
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

/// The line of `harness state status` under a unit that needs a permission:
/// what waits for the person's yes and the command that asks (`allow` spells
/// a command for this target), or what was allowed and what the checks do
/// not see of it.
pub fn status_lines(facts: &Facts, unit: &Unit, allow: impl Fn(&str) -> String) -> Vec<String> {
    needed(facts, unit)
        .into_iter()
        .map(|(p, names)| {
            let names = names.join(", ");
            if !unit.allowed.iter().any(|w| w == p.word()) {
                return format!(
                    "its C {} ({names}): it stays in C until you allow it, with `{}`",
                    p.does(),
                    allow(&format!("allow {} {}", unit.id, p.word()))
                );
            }
            match p {
                Permission::Environment => format!(
                    "reads the program's environment ({names}), which you allowed: what a \
                     variable changes is compared only where a scenario sets it"
                ),
                Permission::Signals if unit.holds_main() => format!(
                    "handles signals ({names}), which you allowed: no check compares any of it, \
                     neither what it sets nor what happens when a signal arrives"
                ),
                Permission::Signals => format!(
                    "handles signals ({names}), which you allowed: no test sends a signal, so \
                     what happens when one arrives in the middle of its work is not compared"
                ),
            }
        })
        .collect()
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
}
