//! The folder the person is handed (`harness export`; docs/SCHEMAS.md
//! "`harness export`"): once every piece and the program's start are in
//! Rust, the program as a cargo workspace of its own, outside the project —
//! the program crate under the program's name, every piece's crate under
//! `pieces/`, a README in plain words, the project's licence files, and a
//! marker ([`MARKER_FILE`]) that lists what the export wrote, so a second
//! export into the same folder replaces exactly those files.
//!
//! The texts the harness writes into that folder, and the rules for the
//! program's name and the marker, as pure functions: no filesystem, no
//! subprocess. harness-oracle assembles, builds and checks the folder.

use crate::reach::{OwnTests, RealInputs};
use crate::status::{Said, Worth};
use serde::{Deserialize, Serialize};

/// The marker file at the top of an exported folder.
pub const MARKER_FILE: &str = ".ruharness-export";

/// The marker's `schema`.
pub const SCHEMA_NAME: &str = "ruharness-export";

/// The marker's `schema_version`.
pub const SCHEMA_VERSION: u64 = 1;

/// The folder of the pieces' crates in an exported folder.
pub const PIECES_DIR: &str = "pieces";

/// The README's file name.
pub const README_FILE: &str = "README.md";

/// The workspace manifest's file name.
pub const MANIFEST_FILE: &str = "Cargo.toml";

/// The largest licence file copied, in bytes (1 MiB).
pub const MAX_LICENCE_BYTES: u64 = 1 << 20;

/// The largest marker read back, in bytes.
pub const MAX_MARKER_BYTES: u64 = 4 << 20;

/// The longest program name, in bytes.
pub const MAX_NAME_BYTES: usize = 64;

/// The starts of a licence file's name (ASCII, case ignored).
const LICENCE_PREFIXES: [&str; 4] = ["LICENSE", "LICENCE", "COPYING", "NOTICE"];

/// Names refused for the program (lowercase, `-` as `_`): Rust's keywords,
/// the names cargo keeps for itself or for its target folder, the
/// standard crates, the folders an export holds, `main`, and the names
/// Windows keeps for devices — what cargo may not take, or may take only
/// with a warning.
const RESERVED_NAMES: &[&str] = &[
    // Rust's keywords, strict and reserved.
    "as",
    "async",
    "await",
    "break",
    "const",
    "continue",
    "crate",
    "dyn",
    "else",
    "enum",
    "extern",
    "false",
    "fn",
    "for",
    "if",
    "impl",
    "in",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "pub",
    "ref",
    "return",
    "self",
    "static",
    "struct",
    "super",
    "trait",
    "true",
    "type",
    "unsafe",
    "use",
    "where",
    "while",
    "abstract",
    "become",
    "box",
    "do",
    "final",
    "gen",
    "macro",
    "override",
    "priv",
    "try",
    "typeof",
    "unsized",
    "virtual",
    "yield",
    // Cargo's own, the standard crates, the export's folders.
    "test",
    "std",
    "core",
    "alloc",
    "proc_macro",
    "build",
    "deps",
    "examples",
    "incremental",
    "target",
    "pieces",
    "main",
    // Windows' device names.
    "con",
    "prn",
    "aux",
    "nul",
    "com1",
    "com2",
    "com3",
    "com4",
    "com5",
    "com6",
    "com7",
    "com8",
    "com9",
    "lpt1",
    "lpt2",
    "lpt3",
    "lpt4",
    "lpt5",
    "lpt6",
    "lpt7",
    "lpt8",
    "lpt9",
];

/// `name` as cargo compares package names: lowercase, `-` as `_`.
pub fn normalized(name: &str) -> String {
    name.to_ascii_lowercase().replace('-', "_")
}

/// Why `name` cannot be the program's name, in plain words, or `None`: a
/// cargo package and binary name is an ASCII letter first, then ASCII
/// letters, digits, `-` and `_`, at most [`MAX_NAME_BYTES`] bytes, and none
/// of the names cargo or Rust keep ([`RESERVED_NAMES`]).
pub fn name_problem(name: &str) -> Option<String> {
    let shown = crate::text::safe_line(name);
    if name.is_empty() {
        return Some("the program's name is empty".into());
    }
    if name.len() > MAX_NAME_BYTES {
        return Some(format!(
            "the program's name {shown:?} is longer than {MAX_NAME_BYTES} bytes"
        ));
    }
    let first_ok = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    let rest_ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if !first_ok || !rest_ok {
        return Some(format!(
            "the program's name {shown:?} is not a name cargo takes: a letter first, then \
             letters, digits, `-` and `_`"
        ));
    }
    if RESERVED_NAMES.contains(&normalized(name).as_str()) {
        return Some(format!(
            "the program's name {shown:?} is a name Rust or cargo keeps for itself"
        ));
    }
    None
}

/// The file `name` (a file in the project's root) is a licence file: its
/// name starts, ASCII case ignored, with `LICENSE`, `LICENCE`, `COPYING`
/// or `NOTICE`.
pub fn is_licence_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    LICENCE_PREFIXES.iter().any(|p| upper.starts_with(p))
}

/// A path the marker may list: relative, `/`-separated, each part a
/// plain file or folder name (not empty, not `.` or `..`, no `\` and no
/// control character), never the marker itself. A marker listing anything
/// else is not read: its list decides what is removed.
pub fn is_listable(path: &str) -> bool {
    !path.is_empty()
        && path != MARKER_FILE
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.chars().any(|c| c == '\\' || c.is_control())
        })
}

/// A crate name that can go into a manifest and a folder name as it is:
/// an ASCII letter or `_` first, then letters, digits, `_` and `-`.
fn plain_crate_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// The workspace's `Cargo.toml` at the top of the export: the program's
/// crate and every piece's, and the release profile every piece was built
/// with (`panic = "abort"`).
pub fn workspace_manifest(name: &str) -> String {
    format!(
        "[workspace]\nmembers = [\"{name}\", \"{PIECES_DIR}/*\"]\nresolver = \"2\"\n\n\
         [profile.release]\npanic = \"abort\"\n"
    )
}

/// The program crate's `Cargo.toml` in the export: the package and its one
/// binary under the program's name, from `src/main.rs`, and one path
/// dependency per piece's crate (`crates`, in the plan's order) under
/// `../pieces/`. Refused when a crate name could not stand there as it is.
pub fn program_manifest(name: &str, crates: &[String]) -> Result<String, String> {
    let mut text = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [[bin]]\nname = \"{name}\"\npath = \"src/main.rs\"\n\n[dependencies]\n"
    );
    for crate_name in crates {
        if !plain_crate_name(crate_name) {
            return Err(format!(
                "the crate name {:?} cannot be named in the program's manifest",
                crate::text::safe_line(crate_name)
            ));
        }
        text.push_str(&format!(
            "{crate_name} = {{ path = \"../{PIECES_DIR}/{crate_name}\" }}\n"
        ));
    }
    Ok(text)
}

/// A piece crate's `[package]` as its own manifest has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PiecePackage {
    /// `name`.
    pub name: String,
    /// `version`, when the manifest gives one.
    pub version: Option<String>,
    /// `edition`, when the manifest gives one.
    pub edition: Option<String>,
}

/// A manifest value that can be written back between quotes as it is.
fn plain_value(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// The `[package]` of a piece crate's manifest `text`: its name, and its
/// version and edition when given. Refused, in plain words, when the
/// manifest does not parse, has no package name, or a value that is not a
/// plain string.
pub fn piece_package(text: &str) -> Result<PiecePackage, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|_| "its Cargo.toml does not parse".to_string())?;
    let package = table
        .get("package")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| "its Cargo.toml has no [package]".to_string())?;
    let field = |key: &str| -> Result<Option<String>, String> {
        match package.get(key) {
            None => Ok(None),
            Some(toml::Value::String(s)) if plain_value(s) => Ok(Some(s.clone())),
            Some(_) => Err(format!(
                "its Cargo.toml's package.{key} is not a plain string"
            )),
        }
    };
    let name = field("name")?.ok_or_else(|| "its Cargo.toml names no package".to_string())?;
    if !plain_crate_name(&name) {
        return Err(format!(
            "its Cargo.toml's package name {:?} cannot be a folder name in the export",
            crate::text::safe_line(&name)
        ));
    }
    Ok(PiecePackage {
        name,
        version: field("version")?,
        edition: field("edition")?,
    })
}

/// A piece crate's `Cargo.toml` in the export: its own `[package]`
/// (name, version and edition as it gives them), built as a Rust library
/// only (`crate-type = ["rlib"]`), nothing else: the workspace holds the
/// profile. A crate named after a C file with capitals (`u_cJSON_rs`)
/// keeps its name, and the lint that would warn of it on every build is
/// allowed for that crate ([`quiet_name_lints`]); the judge's own build of
/// the piece is not touched.
pub fn piece_manifest(package: &PiecePackage) -> String {
    let mut text = format!("[package]\nname = \"{}\"\n", package.name);
    if let Some(version) = &package.version {
        text.push_str(&format!("version = \"{version}\"\n"));
    }
    if let Some(edition) = &package.edition {
        text.push_str(&format!("edition = \"{edition}\"\n"));
    }
    text.push_str("\n[lib]\ncrate-type = [\"rlib\"]\n");
    if quiet_name_lints(&package.name) {
        text.push_str("\n[lints.rust]\nnon_snake_case = \"allow\"\n");
    }
    text
}

/// Whether a crate named `name` would be warned of as not snake case on
/// every build (rustc's `non_snake_case` on the crate's name: a capital
/// letter in it), so its manifest in the export allows that lint.
pub fn quiet_name_lints(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
}

/// One crate as the README lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmePiece {
    /// Its folder in the export (`pieces/callee_rs`, or the program's
    /// name for its start).
    pub folder: String,
    /// The C files it came from (the unit's `files`).
    pub files: Vec<String>,
}

/// The result of a report on real inputs in the README's words: as it is
/// (`now`), or, of runs that differed and a report that is out of date, as it
/// was. Of any other result there is no such wording: nobody is told that an
/// older program agreed.
pub(crate) fn real_inputs_result(report: &crate::inputs_check::Report, now: bool) -> String {
    use crate::inputs_check::thousands;
    let c = &report.counts;
    let runs = plural(c.runs, "run", "runs");
    let of = format!(
        "{}, in {}{}",
        crate::inputs_check::files_words(c),
        plural(report.shapes.len() as u64, "form", "forms"),
        crate::inputs_check::not_run_words(report)
    );
    let not_compared = match c.skipped_total() {
        0 => String::new(),
        n => format!("{} could not be compared", thousands(n)),
    };
    let remark = crate::inputs_check::one_result_remark(report)
        .map(|remark| format!("; {remark}"))
        .unwrap_or_default();
    if report.mixed_link.is_some() {
        "the program did not link".to_string()
    } else if c.different > 0 {
        let differ = match (now, c.different) {
            (false, _) => "differed",
            (true, 1) => "differs",
            (true, _) => "differ",
        };
        let and = if not_compared.is_empty() {
            String::new()
        } else {
            format!(", {not_compared}")
        };
        format!("{} of {runs} {differ} ({of}){and}", thousands(c.different))
    } else if c.identical == 0 && c.runs > 0 {
        "no run could be compared".to_string()
    } else if !not_compared.is_empty() {
        format!(
            "{runs}: {of}, {} agree, {not_compared}{remark}",
            thousands(c.identical)
        )
    } else if c.runs == 1 {
        format!("{runs}: {of}, it agrees")
    } else {
        format!("{runs}: {of}, all agree{remark}")
    }
}

/// "1 run", "5,784 runs".
fn plural(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        crate::inputs_check::thousands(n),
        if n == 1 { one } else { many }
    )
}

/// One crate's notes as the README lists them under "Worth knowing".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmeNotes {
    /// Its folder in the export.
    pub folder: String,
    /// What its Rust holds that the checks do not say
    /// ([`crate::worth_knowing::notes`]).
    pub notes: Vec<crate::worth_knowing::Note>,
    /// Its piece has the memory grant
    /// ([`crate::worth_knowing::memory_granted`]): a revision of the memory
    /// its Rust keeps can be asked for, so the long form does not say that
    /// none is offered.
    pub memory_grant: bool,
}

/// What the README says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmeFacts {
    /// The program's name.
    pub name: String,
    /// The project folder's name.
    pub project: String,
    /// The export's date (UTC, `YYYY-MM-DD`; the README says `UTC`).
    pub date: String,
    /// The program's start: its folder and C files.
    pub start: ReadmePiece,
    /// Every other piece, in the plan's order.
    pub pieces: Vec<ReadmePiece>,
    /// How many of them, and of the start, were last checked elsewhere than in
    /// the project's folder on the computer of the export
    /// ([`crate::adopt::made_before_adoption`]), and `verify --made-elsewhere`
    /// checks them there.
    pub checked_elsewhere: usize,
    /// How many of them stand behind a linked folder, so that no check of
    /// them there can be told from one made elsewhere
    /// ([`crate::adopt::linked_words`]).
    pub linked: usize,
    /// The mapped tool the project was opened as, for the command that
    /// checks those: it names no folder of this machine.
    pub tool: Option<String>,
    /// How far the checks reach: the scenarios and the check on real inputs
    /// the table counts, and the section after it ([`crate::reach`]).
    pub reach: crate::reach::Reach,
    /// The crates whose Rust has something worth knowing, in the README's
    /// order (the start first, then the pieces); none for the others.
    pub worth_knowing: Vec<ReadmeNotes>,
    /// What the writers of a piece's Rust and test program said of them, by
    /// the piece's folder ([`crate::writer_notes`]).
    pub writers_said: Vec<(String, Vec<crate::writer_notes::Said>)>,
    /// The pieces whose test program's own check does not count today, by
    /// their folder, each with why ([`crate::ruled_out::Leaning::why`]), and
    /// those whose strength could not be measured, or not for all their code
    /// ([`crate::test_program::Unmeasured::why`]).
    pub test_programs: Vec<ReadmeTestProgram>,
    /// The folders of the pieces whose newest check ended with no verdict
    /// ([`crate::not_judged::Recheck`]), each with when that was.
    pub not_judged: Vec<(String, String)>,
    /// The program's C files no piece holds ([`crate::program::held_by_no_piece`]).
    pub no_piece: Vec<String>,
    /// The licence files copied beside the README.
    pub licence_files: Vec<String>,
}

/// What the README says of a piece's test program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmeTestProgram {
    /// The piece's folder.
    pub folder: String,
    /// Why how well it catches mistakes is not known.
    pub why: String,
    /// It is not known of some of the piece's code only.
    pub in_part: bool,
}

/// `text` safe inside a code span: no backtick, no control character.
fn code_span(text: &str) -> String {
    crate::text::safe_line(text).replace('`', "'")
}

/// "1 scenario", "3 scenarios".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// [`crate::worth_knowing::CLOSING`] after a list that also holds notes it is
/// not true of: those say themselves what was checked.
const CLOSING_AMONG_OTHERS: &str = "The judge compares the C and the Rust from outside. What a \
     note describes was not checked unless the note says how.";

/// The tick of a check that passed in the README's table.
pub const TICK: &str = "✓";

/// One row of the README's table.
fn row(tick: bool, check: &str, result: &str) -> String {
    format!(
        "| {} | {check} | {result} |\n",
        if tick { TICK } else { " " }
    )
}

/// A row on a check of the whole program: what the status says of it decides
/// the tick.
fn row_of(check: &str, said: &Said, result: &str) -> String {
    let result = crate::text::safe_line(result).replace('|', "/");
    row(said.worth == Worth::Clean, check, &result)
}

/// The row on the check on many real inputs, in the status's words. The day of
/// a result that is of what is there now, and how much of that program was Rust,
/// are said in the section on how far the checks reach; an accepted piece whose
/// C was in it, or may have been, is said here too.
pub(crate) fn real_inputs_row(real: &RealInputs) -> String {
    const CHECK: &str = "The whole program on many real inputs";
    match real {
        RealInputs::NotRun => row(false, CHECK, "no report of it is here"),
        RealInputs::Unreadable(_) => row(false, CHECK, crate::status::UNREADABLE),
        RealInputs::Elsewhere(_, said) => row_of(CHECK, said, &said.words()),
        RealInputs::OutOfDate(old) => row_of(CHECK, &old.said, &old.said.words()),
        RealInputs::Current(_, said) => {
            row_of(CHECK, said, &format!("{}{}", said.what, said.without))
        }
    }
}

/// The rows on the project's own tests, in the status's words: one for each of
/// its lines, or one when there is no report.
pub(crate) fn own_tests_rows(own: &OwnTests) -> String {
    const CHECK: &str = "The project's own tests";
    let said = match own {
        OwnTests::NoReport(_) => return row(false, CHECK, "no report of them is here"),
        OwnTests::Report { said, .. } => said,
    };
    let rows = said.iter().map(|said| {
        let check = match &said.suite {
            Some(name) => format!("{CHECK}, suite `{}`", code_span(name).replace('|', "/")),
            None => CHECK.to_string(),
        };
        row_of(&check, said, &said.words())
    });
    rows.collect()
}

/// The README of the export, in plain words and short: what the folder is,
/// how to build and run it, what was checked and when (a table: a row for each
/// check of the pieces and the whole program and for each suite of the project's
/// own tests, a tick for each that passed), how far those checks reach
/// ([`crate::reach`]), what is worth knowing (each
/// crate's notes, then what the translation is and is not), the pieces and
/// their C files, and the licence.
pub fn readme_text(facts: &ReadmeFacts) -> String {
    let name = &facts.name;
    let project = code_span(&facts.project);
    let mut text = format!(
        "# {name}, as a Rust program\n\n\
         This folder is {name}, translated from the C in `{project}` by RuHarness, piece by \
         piece. Each piece was accepted only after it passed the checks against its C that are \
         told of below.\n\n\
         ## Build and run\n\n\
         ```\ncargo build --release\ntarget/release/{name}\n```\n\n\
         No C compiler is needed.\n\n\
         ## What was checked\n\n\
         As the tool's records stood on {} UTC, when this file was written.\n\n\
         |   | Check | Result |\n\
         |---|---|---|\n",
        facts.date
    );
    let n = facts.pieces.len();
    text.push_str(&row(
        true,
        "Each piece against its C, with its own test program",
        &format!(
            "{n} of {}, the program's start not counted",
            count(n, "piece", "pieces")
        ),
    ));
    let compared = facts.reach.scenarios.compared.len();
    let described = compared + facts.reach.scenarios.not_compared.len();
    let samples = if described == 0 {
        "same output on 3 samples".to_string()
    } else if compared == described {
        format!(
            "same output on 3 samples and {}",
            count(compared, "scenario", "scenarios")
        )
    } else {
        format!(
            "same output on 3 samples and {compared} of {}",
            count(described, "scenario", "scenarios")
        )
    };
    text.push_str(&row(
        true,
        "The whole program against the C program",
        &samples,
    ));
    text.push_str(&real_inputs_row(&facts.reach.real_inputs));
    text.push_str(&own_tests_rows(&facts.reach.own_tests));
    // Of all the pieces, the start too, as the command counts them.
    let of = |some: usize| {
        let all = facts.pieces.len() + 1;
        format!(
            "Of the {all} pieces, the program's start counted, {some} {}",
            if some == 1 { "was" } else { "were" }
        )
    };
    if facts.checked_elsewhere > 0 {
        let tool = facts.tool.as_ref();
        text.push_str(&format!(
            "\n{} last checked elsewhere, not in the project's folder on the computer this was \
             written on: `harness verify --made-elsewhere{}`, in that folder, checks {} there.\n",
            of(facts.checked_elsewhere),
            tool.map_or_else(String::new, |t| format!(" --tool {}", code_span(t))),
            if facts.checked_elsewhere == 1 {
                "it"
            } else {
                "them"
            }
        ));
    }
    if facts.linked > 0 {
        text.push_str(&format!(
            "\n{} checked behind a linked folder of the project, so the tool cannot tell where. \
             `harness state status`, in the project's folder, names the link and what to do.\n",
            of(facts.linked)
        ));
    }
    text.push('\n');
    text.push_str(&crate::reach::section(name, &facts.reach));
    text.push_str("## Worth knowing\n\n");
    // One entry a piece, in the README's order, all that is said of it under
    // its folder; then, once, the sentence the notes on its Rust end with.
    let mut said: Vec<(&str, Vec<String>)> = Vec::new();
    let mut say = |folder, note: String| match said.iter_mut().find(|(f, _)| *f == folder) {
        Some((_, notes)) => notes.push(note),
        None => said.push((folder, vec![note])),
    };
    let (mut closes, mut others) = (false, false);
    for of in &facts.worth_knowing {
        // Those the sentence closes first.
        let (first, then): (Vec<_>, Vec<_>) = of.notes.iter().partition(|n| n.kind.closes());
        closes |= !first.is_empty();
        others |= !then.is_empty();
        for note in first.into_iter().chain(then) {
            say(
                &of.folder,
                crate::text::safe_line(&note.long(of.memory_grant)),
            );
        }
    }
    for (folder, when) in &facts.not_judged {
        others = true;
        say(
            folder,
            format!(
                "It was checked against its C and found the same, but its newest check, of {}, \
                 ended with no verdict: before this Rust was part of it, its test program did \
                 something else with the memory checker on, or did not end in time, so nothing \
                 could be said of it.",
                crate::text::safe_line(when)
            ),
        );
    }
    for t in &facts.test_programs {
        others = true;
        say(
            &t.folder,
            format!(
                "How well its test program catches mistakes is {}: {}.",
                if t.in_part {
                    "known only in part"
                } else {
                    "not known today"
                },
                crate::text::safe_line(&t.why)
            ),
        );
    }
    for (folder, notes) in &facts.writers_said {
        for note in notes {
            say(folder, note.markdown());
        }
    }
    let place = |folder: &str| {
        std::iter::once(&facts.start)
            .chain(&facts.pieces)
            .position(|p| p.folder == folder)
    };
    said.sort_by_key(|(folder, _)| place(folder).unwrap_or(usize::MAX));
    for (folder, notes) in &said {
        text.push_str(&format!("- `{}/`\n", code_span(folder)));
        for note in notes {
            text.push_str(&format!("  - {note}\n"));
        }
    }
    if !said.is_empty() {
        text.push('\n');
    }
    if closes {
        text.push_str(match others {
            false => crate::worth_knowing::CLOSING,
            true => CLOSING_AMONG_OTHERS,
        });
        text.push_str("\n\n");
    }
    if facts
        .writers_said
        .iter()
        .any(|(_, notes)| !notes.is_empty())
    {
        text.push_str(&format!("{}\n\n", crate::writer_notes::CLOSING));
    }
    if !facts.no_piece.is_empty() {
        const NAMED: usize = 5;
        let n = facts.no_piece.len();
        let named: Vec<String> = (facts.no_piece.iter().take(NAMED))
            .map(|f| format!("`{}`", code_span(f)))
            .collect();
        let more = match n.saturating_sub(NAMED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        let (are, define, their) = match n {
            1 => ("C file has", "it defines", "Its"),
            _ => ("C files have", "they define", "Their"),
        };
        text.push_str(&format!(
            "{n} {are} no piece here, because {define} no function that other files can call: \
             {}{more}. {their} C was checked only through the pieces that use it.\n\n",
            named.join(", ")
        ));
    }
    // The first sentence claims nothing of what was compared, so it holds
    // whatever the tool's records say.
    text.push_str(
        "It is meant as a faithful translation of the C. \"How far the checks reach\", above, \
         says what was compared with the C and what was found.",
    );
    if let Some(found) = crate::reach::found_words(&facts.reach) {
        text.push_str(&format!(" {found}"));
    }
    text.push_str(
        " Inside, the pieces still call each other through C-shaped functions, and the code \
         reads like the C it came from. It is not yet idiomatic Rust, and no person has reviewed it.\n\n\
         ## Pieces\n\n",
    );
    let files = |p: &ReadmePiece| {
        p.files
            .iter()
            .map(|f| format!("`{}`", code_span(f)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    text.push_str(&format!(
        "- `{}/`: the program's start, from {}\n",
        facts.start.folder,
        files(&facts.start)
    ));
    for piece in &facts.pieces {
        text.push_str(&format!("- `{}/`: from {}\n", piece.folder, files(piece)));
    }
    text.push_str("\n## Licence\n\n");
    if facts.licence_files.is_empty() {
        text.push_str(&format!(
            "This is a translation of the original program, and its licence terms apply. No \
             licence file was found in the root of `{project}`; the original program's terms \
             still apply.\n"
        ));
    } else {
        let listed: Vec<String> = facts
            .licence_files
            .iter()
            .map(|f| format!("`{}`", code_span(f)))
            .collect();
        text.push_str(&format!(
            "This is a translation of the original program, and its licence terms apply. The \
             licence {} copied from `{project}` beside this README: {}.\n",
            if listed.len() == 1 {
                "file is"
            } else {
                "files are"
            },
            listed.join(", ")
        ));
    }
    text
}

/// One crate the marker records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerCrate {
    /// The unit id.
    pub unit: String,
    /// The crate's name.
    #[serde(rename = "crate")]
    pub crate_name: String,
    /// The crate's digest in the ledger ([`crate::deps::rust_digest`]).
    pub digest: String,
}

/// The marker [`MARKER_FILE`] (`ruharness-export` v1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    /// [`SCHEMA_NAME`].
    pub schema: String,
    /// [`SCHEMA_VERSION`].
    pub schema_version: u64,
    /// When it was written (RFC 3339, UTC).
    pub written_at: String,
    /// The mapped tool the program came from (`--tool`), `None` for a
    /// project with one program.
    pub tool: Option<String>,
    /// The program's name.
    pub program: String,
    /// The program's start: the unit holding `main` and its crate.
    pub program_crate: MarkerCrate,
    /// Every other piece, in the plan's order.
    pub pieces: Vec<MarkerCrate>,
    /// Every file the export wrote, relative to the folder, sorted (the
    /// marker itself not listed).
    pub files: Vec<String>,
}

impl Marker {
    /// Its bytes on disk: pretty JSON, one newline at the end.
    pub fn to_bytes(&self) -> Result<Vec<u8>, crate::Error> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            crate::Error::Invariant(format!("cannot serialize the export's marker: {e}"))
        })?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// The marker in `bytes`, or why it cannot be read, in plain words: it
    /// must be this schema, a version this harness reads, and list only
    /// paths [`is_listable`] takes.
    pub fn parse(bytes: &[u8]) -> Result<Marker, String> {
        let marker: Marker = serde_json::from_slice(bytes)
            .map_err(|_| "it is not an export marker this harness reads".to_string())?;
        if marker.schema != SCHEMA_NAME || marker.schema_version != SCHEMA_VERSION {
            return Err("it is not an export marker this harness reads".into());
        }
        if let Some(odd) = marker.files.iter().find(|f| !is_listable(f)) {
            return Err(format!(
                "it lists {:?}, which is not a file inside the folder",
                crate::text::safe_line(odd)
            ));
        }
        Ok(marker)
    }
}

// ---------- the record in the ledger: where the program was written ----------

/// The record's file name in the ledger: `<ledger>/export.json`.
pub const RECORD_FILE: &str = "export.json";

/// The record's `schema`.
pub const RECORD_SCHEMA_NAME: &str = "ruharness-export-record";

/// The record's `schema_version`.
pub const RECORD_SCHEMA_VERSION: u64 = 1;

/// The largest record read back, in bytes.
pub const MAX_RECORD_BYTES: u64 = 1 << 20;

/// Most pieces the status line names as changed before "and N more".
pub const MAX_CHANGED_NAMED: usize = 5;

/// One crate as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordCrate {
    /// The unit id.
    pub unit: String,
    /// [`crate::program::crate_digest_of`] of its accepted crate when it was
    /// exported.
    pub digest: String,
}

/// `<ledger>/export.json` (`ruharness-export-record` v1), written by a
/// successful export once the folder is in place: where the program was
/// written, under which name, and the digests of the crates it was written
/// from — what the next export defaults to, and what `state status` and
/// the cockpit compare with the crates today.
///
/// The digests are [`crate::program::crate_digest_of`], not the marker's
/// ([`MarkerCrate::digest`], [`crate::deps::rust_digest`]): the marker's
/// hashes the crate's files by their paths under the project root, so it
/// changes when the project folder is moved; this one hashes them by their
/// paths inside the crate, and for the program's start leaves out the two
/// files the harness writes fresh before every build. It is the digest
/// every attempt records and the cockpit already holds for every piece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportRecord {
    /// [`RECORD_SCHEMA_NAME`].
    pub schema: String,
    /// [`RECORD_SCHEMA_VERSION`].
    pub schema_version: u64,
    /// The folder written: absolute and canonical.
    pub to: String,
    /// The program's name used.
    pub name: String,
    /// When it was written (`YYYY-MM-DDTHH:MM:SSZ`, UTC, as the marker).
    pub written_at: String,
    /// The program's start: the unit holding `main`.
    pub program: RecordCrate,
    /// Every other piece, in the plan's order.
    pub pieces: Vec<RecordCrate>,
    /// How many files the export wrote (the marker aside).
    pub files: usize,
}

impl ExportRecord {
    /// Its bytes on disk: pretty JSON, one newline at the end.
    pub fn to_bytes(&self) -> Result<Vec<u8>, crate::Error> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            crate::Error::Invariant(format!("cannot serialize the export's record: {e}"))
        })?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// The record in `bytes` when it is this schema and version; `None`
    /// otherwise.
    pub fn parse(bytes: &[u8]) -> Option<ExportRecord> {
        let record: ExportRecord = serde_json::from_slice(bytes).ok()?;
        (record.schema == RECORD_SCHEMA_NAME && record.schema_version == RECORD_SCHEMA_VERSION)
            .then_some(record)
    }

    /// The date it was written (`YYYY-MM-DD`).
    pub fn date(&self) -> &str {
        self.written_at.get(..10).unwrap_or(&self.written_at)
    }

    /// Every crate it records, the pieces in the plan's order, then the
    /// program's start.
    fn crates(&self) -> impl Iterator<Item = &RecordCrate> {
        self.pieces.iter().chain(std::iter::once(&self.program))
    }
}

/// The record's path for `ledger`.
pub fn record_path(ledger: &crate::ledger::Ledger) -> std::path::PathBuf {
    ledger.dir().join(RECORD_FILE)
}

/// The record on disk: `None` when it is missing, unreadable, a link,
/// longer than [`MAX_RECORD_BYTES`], or not this schema and version. A
/// broken record never stops a command.
pub fn load_record(ledger: &crate::ledger::Ledger) -> Option<ExportRecord> {
    let bytes = crate::ledger::read_regular(&record_path(ledger), MAX_RECORD_BYTES).ok()?;
    ExportRecord::parse(&bytes)
}

/// Where the exported program stands against the crates today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportState {
    /// Every crate is as it was written, and the folder still holds its
    /// marker.
    Written,
    /// These pieces (or the start) changed since: their digest differs from
    /// the record's, the record does not know them, or they are no longer
    /// in Rust — today's in the plan's order, then the ones gone from Rust.
    Changed {
        /// The unit ids.
        units: Vec<String>,
    },
    /// The folder, or its marker, is no longer there (moved or deleted).
    Gone,
}

/// The state of `record` (`None` without one): `now` is every accepted
/// crate today as `(unit, digest)` ([`crate::program::crate_digest_of`]) in
/// the plan's order, the program's start included; `marker_there` whether
/// the folder still holds a readable marker of this program. A folder no
/// longer there is said first, before any change.
pub fn export_state(
    record: Option<&ExportRecord>,
    now: &[(String, String)],
    marker_there: bool,
) -> Option<ExportState> {
    let record = record?;
    if !marker_there {
        return Some(ExportState::Gone);
    }
    let mut units: Vec<String> = Vec::new();
    for (unit, digest) in now {
        let same = record
            .crates()
            .any(|c| c.unit == *unit && c.digest == *digest);
        if !same && !units.contains(unit) {
            units.push(unit.clone());
        }
    }
    for c in record.crates() {
        if !now.iter().any(|(unit, _)| *unit == c.unit) && !units.contains(&c.unit) {
            units.push(c.unit.clone());
        }
    }
    Some(if units.is_empty() {
        ExportState::Written
    } else {
        ExportState::Changed { units }
    })
}

/// The folder `to` holds a readable marker ([`MARKER_FILE`], never read
/// through a link) of the program `name`.
pub fn marker_there(to: &std::path::Path, name: &str) -> bool {
    let is_dir = std::fs::symlink_metadata(to).is_ok_and(|m| m.file_type().is_dir());
    is_dir
        && crate::ledger::read_regular(&to.join(MARKER_FILE), MAX_MARKER_BYTES)
            .ok()
            .and_then(|bytes| Marker::parse(&bytes).ok())
            .is_some_and(|m| m.program == name)
}

/// Every accepted crate of the plan today (verified or merged, its crate
/// present — [`crate::deps::accepted_crate`]), the program's start
/// included, with its [`crate::program::crate_digest_of`], in the plan's
/// order; `None` when the plan cannot be read or a crate cannot be hashed.
pub fn digests_now(ledger: &crate::ledger::Ledger) -> Option<Vec<(String, String)>> {
    let plan = crate::Plan::load(&ledger.plan_path()).ok()?;
    let order = plan.execution_order().ok()?;
    let mut out = Vec::new();
    for unit in order {
        if let Some(dir) = crate::deps::accepted_crate(ledger, unit) {
            out.push((
                unit.id.clone(),
                crate::program::crate_digest_of(unit, &dir).ok()?,
            ));
        }
    }
    Some(out)
}

/// The record of `ctx` and its state today, read for a caller that has a
/// target (`state status`, the cockpit): the record, the digests of the
/// accepted crates (no build, nothing else hashed) and the folder's marker.
/// `None` when there is no record, and whenever anything cannot be read:
/// it never fails a caller.
pub fn record_state(ctx: &crate::config::TargetContext) -> Option<(ExportRecord, ExportState)> {
    let ledger = crate::ledger::Ledger::of(ctx);
    let record = load_record(&ledger)?;
    let now = digests_now(&ledger)?;
    let there = marker_there(std::path::Path::new(&record.to), &record.name);
    let state = export_state(Some(&record), &now, there)?;
    Some((record, state))
}

/// The record of the last write came with an adopted folder: written
/// before the person adopted it here, as a verdict made elsewhere is told
/// ([`crate::adopt::made_before_adoption`]). The folder it names is the
/// original's, not this project's (it may not exist on this computer), so
/// nothing says the program "is written" there: `state status` says it was
/// written on another computer, and the cockpit treats it as not written.
pub fn written_elsewhere(ctx: &crate::config::TargetContext) -> bool {
    let record = record_path(&crate::ledger::Ledger::of(ctx));
    crate::adopt::made_before_adoption(&ctx.root, &record)
}

/// The folder proposed for a first export: `<the project folder's
/// parent>/<the project folder's name>-rust`; `None` when `root` has no
/// name or no parent.
pub fn proposed_folder(root: &std::path::Path) -> Option<std::path::PathBuf> {
    let name = root.file_name()?;
    let parent = root.parent()?;
    let mut folder = name.to_os_string();
    folder.push("-rust");
    Some(parent.join(folder))
}

/// The file holding `main` in the unit `main` holds: the facts' `main`
/// among the unit's files, else the unit's first file; `None` when it has
/// none.
pub fn main_file(facts: &crate::Facts, main: &crate::Unit) -> Option<String> {
    facts
        .symbols
        .iter()
        .find(|s| s.name == "main" && main.files.contains(&s.file))
        .map(|s| s.file.clone())
        .or_else(|| main.files.first().cloned())
}

/// The name proposed for a first export: the stem of `main_file` (the file
/// holding `main`, [`main_file`]) when [`name_problem`] takes it (never
/// `main`, which it refuses); else the project folder's name (`root`'s)
/// when it takes that; else none. The command line never applies it by
/// itself (a wrong binary name must not be chosen silently); the cockpit
/// shows it for the person to confirm.
pub fn proposed_name(main_file: &str, root: &std::path::Path) -> Option<String> {
    let stem = std::path::Path::new(main_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if name_problem(stem).is_none() {
        return Some(stem.to_string());
    }
    let folder = root.file_name()?.to_str()?;
    name_problem(folder).is_none().then(|| folder.to_string())
}

/// The refusal when `--to` is not given and there is no record: what to
/// type, with the proposed folder ([`proposed_folder`]) as the example.
pub fn no_folder_refusal(proposed: Option<&std::path::Path>) -> String {
    let example = proposed
        .map(|p| crate::text::safe_line(&p.display().to_string()))
        .unwrap_or_else(|| "../myprogram-rust".to_string());
    format!("say where to write the program: --to <folder>, for example --to {example}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adopt::Made;
    use crate::inputs_check::{FilesSince, Since};
    use crate::reach::fixture::{current, own, report, suite, worth};

    #[test]
    fn the_workspace_manifest_is_the_golden() {
        assert_eq!(
            workspace_manifest("cmark"),
            "[workspace]\n\
             members = [\"cmark\", \"pieces/*\"]\n\
             resolver = \"2\"\n\
             \n\
             [profile.release]\n\
             panic = \"abort\"\n"
        );
    }

    #[test]
    fn the_program_manifest_is_the_golden() {
        let crates = ["u_buffer_rs".to_string(), "u_blocks_rs".to_string()];
        assert_eq!(
            program_manifest("cmark", &crates).expect("text"),
            "[package]\n\
             name = \"cmark\"\n\
             version = \"0.1.0\"\n\
             edition = \"2021\"\n\
             \n\
             [[bin]]\n\
             name = \"cmark\"\n\
             path = \"src/main.rs\"\n\
             \n\
             [dependencies]\n\
             u_buffer_rs = { path = \"../pieces/u_buffer_rs\" }\n\
             u_blocks_rs = { path = \"../pieces/u_blocks_rs\" }\n"
        );
        assert!(program_manifest("cmark", &["a\"b".to_string()]).is_err());
    }

    #[test]
    fn a_piece_manifest_keeps_its_package_and_is_a_library_only() {
        let own = "# Generated by RuHarness\n[package]\nname = \"u_buffer_rs\"\n\
                   version = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\n\
                   crate-type = [\"staticlib\", \"rlib\"]\n\n[profile.release]\n\
                   panic = \"abort\"\n\n[workspace]\n";
        let package = piece_package(own).expect("package");
        assert_eq!(
            piece_manifest(&package),
            "[package]\n\
             name = \"u_buffer_rs\"\n\
             version = \"0.1.0\"\n\
             edition = \"2021\"\n\
             \n\
             [lib]\n\
             crate-type = [\"rlib\"]\n"
        );
        // No edition: none written (cargo's default stays the piece's).
        let bare = piece_package("[package]\nname = \"x_rs\"\n").expect("package");
        assert_eq!(
            piece_manifest(&bare),
            "[package]\nname = \"x_rs\"\n\n[lib]\ncrate-type = [\"rlib\"]\n"
        );
        assert!(piece_package("[package]\nversion = \"1\"\n").is_err());
        assert!(piece_package("[package]\nname = \"a\\\"b\"\n").is_err());
        assert!(
            piece_package("[package]\nname = \"x\"\nversion = { workspace = true }\n").is_err()
        );
        assert!(piece_package("not toml [").is_err());
        // A name with capitals keeps its name; its manifest allows the lint
        // that would warn of it on every build.
        let capitals = piece_package("[package]\nname = \"u_cJSON_rs\"\n").expect("package");
        assert_eq!(
            piece_manifest(&capitals),
            "[package]\nname = \"u_cJSON_rs\"\n\n[lib]\ncrate-type = [\"rlib\"]\n\n\
             [lints.rust]\nnon_snake_case = \"allow\"\n"
        );
        let table: toml::Table = piece_manifest(&capitals).parse().expect("parses");
        assert_eq!(
            table["lints"]["rust"]["non_snake_case"].as_str(),
            Some("allow")
        );
        assert!(!quiet_name_lints("u_buffer_rs"));
        assert!(quiet_name_lints("u_cJSON_rs"));
    }

    fn facts() -> ReadmeFacts {
        ReadmeFacts {
            name: "two".into(),
            project: "two-project".into(),
            date: "2026-12-13".into(),
            start: ReadmePiece {
                folder: "two".into(),
                files: vec!["src/two/main.c".into()],
            },
            pieces: vec![
                ReadmePiece {
                    folder: "pieces/caller_rs".into(),
                    files: vec!["src/two/caller.c".into()],
                },
                ReadmePiece {
                    folder: "pieces/callee_rs".into(),
                    files: vec!["src/two/callee.c".into()],
                },
            ],
            checked_elsewhere: 0,
            linked: 0,
            tool: None,
            reach: crate::reach::fixture::reach(),
            worth_knowing: vec![ReadmeNotes {
                folder: "pieces/callee_rs".into(),
                notes: crate::worth_knowing::notes(&[(
                    "logic.rs".to_string(),
                    "thread_local! {}\nfn f() { Box::leak(Box::new(1)); }\n".to_string(),
                )]),
                memory_grant: false,
            }],
            writers_said: Vec::new(),
            test_programs: Vec::new(),
            not_judged: Vec::new(),
            no_piece: Vec::new(),
            licence_files: vec!["LICENSE".into()],
        }
    }

    const README_GOLDEN: &str = "# two, as a Rust program\n\
\n\
This folder is two, translated from the C in `two-project` by RuHarness, piece by piece. Each piece was accepted only after it passed the checks against its C that are told of below.\n\
\n\
## Build and run\n\
\n\
```\n\
cargo build --release\n\
target/release/two\n\
```\n\
\n\
No C compiler is needed.\n\
\n\
## What was checked\n\
\n\
As the tool's records stood on 2026-12-13 UTC, when this file was written.\n\
\n\
|   | Check | Result |\n\
|---|---|---|\n\
| ✓ | Each piece against its C, with its own test program | 2 of 2 pieces, the program's start not counted |\n\
| ✓ | The whole program against the C program | same output on 3 samples and 2 scenarios |\n\
| ✓ | The whole program on many real inputs | 12 runs: 6 files, 3 of them the judge's own samples, in 2 forms, all agree |\n\
|   | The project's own tests | no report of them is here |\n\
\n\
## How far the checks reach\n\
\n\
All of this is counted from the tool's own records, as they were when this file was written.\n\
\n\
**The runs of the whole program.** 2 scenarios and the judge's three samples were run by the C program and by this one, with the same result:\n\
\n\
- `two -c sample_text.txt`, about 30 000 bytes of repeated English text\n\
- `two -c sample_rand.bin`, 16 KiB of pseudo-random bytes\n\
- `two -c sample_empty`, an empty file\n\
- `two -c sample_text.txt`\n\
- `LEVEL=9 two --best sample_rand.bin` (output to a file)\n\
\n\
A way of calling the program that is neither listed here nor among the forms below was not compared in any run counted here.\n\
\n\
**The real inputs.** 12 runs: 6 files, 3 of them the judge's own samples, in 2 forms of the command. 4 runs ended with the same error on both sides (an exit code other than 0): such a run compares an error message, not the program's work. The pieces' Rust is the same as when this check ran (2026-12-12 UTC; 3 of 3 pieces in Rust); the C or the scenarios may have changed since.\n\
\n\
| Form (`FILE` is each file in turn) | Runs | Same result | Of those, the same error |\n\
|---|---|---|---|\n\
| `two -c FILE` | 6 | 6 | 0 |\n\
| `LEVEL=9 two --best FILE` (output to a file) | 6 | 6 | 4 |\n\
\n\
**How much of the C the scenarios run.** Together they ran 2 of the 3 functions in the program's C that the tool could watch. Functions that this build leaves out may be among them: the record does not tell. 1 could not be watched, so whether a scenario runs it is not known.\n\
\n\
Which of the C's functions run on real inputs is not recorded: `harness inputs check`, in the project's folder, records it.\n\
\n\
1 piece has no function in its own files that any scenario runs. As far as the records tell, only its own test program checked it (whether one of the judge's three samples or a run on a real input reaches one is not recorded): `pieces/caller_rs`.\n\
\n\
**The program's start.** It has no test program of its own: only runs of the whole program checked it.\n\
\n\
**The pieces' test programs.** To see whether a test program notices a mistake, the tool plants mistakes in the piece's C and counts those it catches. A test program was taken when it caught at least 60 of 100 of the mistakes that counted, or all but one where fewer than 10 counted, and at least one in each function that other files call and in which two or more counted. Over the 1 piece measured, 20 of the 22 mistakes that counted were caught (24 were tried, of 1,040 places in the C where one could be planted). Only one missed any: `pieces/caller_rs` (20 of 22). Written by a person and never measured: `pieces/callee_rs`.\n\
\n\
**`unsafe` Rust.** How often the word stands in the code of this folder, comments and texts not counted:\n\
\n\
- what the pieces do (`logic.rs`, 3 files): none; the tool takes no answer that has it there\n\
- what joins a piece to the others (`ffi.rs`, 3 files): 14\n\
- what the tool writes itself (4 files): 9\n\
\n\
**Speed.** Not measured.\n\
\n\
**Who wrote the Rust.** As the accepted answers are recorded, of the 3 pieces (the program's start is one):\n\
\n\
- `claude-opus-5-5`: 2. Its answers were handed to the tool as files, so the name is the one given with them: the tool did not call the model.\n\
- written or changed by a person: 1 (`pieces/callee_rs`)\n\
\n\
## Worth knowing\n\
\n\
- `pieces/callee_rs/`\n\
\x20 - Some memory this Rust takes may never be given back while the program runs (`Box::leak` at logic.rs:2). C code usually gives memory back with `free`. A program that runs and ends will not notice; one that runs for hours can grow. The tool offers no revision for this yet: under its rules the Rust cannot give memory back the way C does.\n\
\x20 - Some state in this Rust is kept once per thread (`thread_local!` at logic.rs:1). C keeps one copy for the whole program. With one thread there is no difference; with several, each thread sees its own.\n\
\n\
The judge compares the C and the Rust from outside, so it cannot see this.\n\
\n\
It is meant as a faithful translation of the C. \"How far the checks reach\", above, says what was compared with the C and what was found. Inside, the pieces still call each other through C-shaped functions, and the code reads like the C it came from. It is not yet idiomatic Rust, and no person has reviewed it.\n\
\n\
## Pieces\n\
\n\
- `two/`: the program's start, from `src/two/main.c`\n\
- `pieces/caller_rs/`: from `src/two/caller.c`\n\
- `pieces/callee_rs/`: from `src/two/callee.c`\n\
\n\
## Licence\n\
\n\
This is a translation of the original program, and its licence terms apply. The licence file is copied from `two-project` beside this README: `LICENSE`.\n";

    #[test]
    fn the_readme_is_the_golden() {
        assert_eq!(readme_text(&facts()), README_GOLDEN);
        let mut f = facts();
        // Checked elsewhere: one count, the start in it, as the screen's; the
        // command names the tool; one behind a link is not sent to it.
        f.checked_elsewhere = 3;
        f.tool = Some("t-cli".into());
        let said = "12 runs: 6 files, 3 of them the judge's own samples, in 2 forms, all agree |\n|   | The project's own tests | no report of them is here |\n\nOf the 3 pieces, the program's start counted, 3 were \
                    last checked elsewhere, not in the project's folder on the computer this was \
                    written on: `harness verify --made-elsewhere --tool t-cli`, in that folder, \
                    checks them there.\n\n## How far";
        assert!(readme_text(&f).contains(said), "{}", readme_text(&f));
        (f.checked_elsewhere, f.linked) = (0, 1);
        let text = readme_text(&f);
        assert!(
            text.contains("counted, 1 was checked behind a linked folder of the project")
                && !text.contains("--made-elsewhere"),
            "{text}"
        );
    }

    /// A piece with the memory grant: its long form does not say that no
    /// revision of the memory is offered; the rest is the golden's.
    #[test]
    fn the_readme_of_a_piece_with_the_memory_grant() {
        let mut f = facts();
        f.worth_knowing[0].memory_grant = true;
        let none = " The tool offers no revision for this yet: under its rules the Rust cannot \
                    give memory back the way C does.";
        assert!(README_GOLDEN.contains(none));
        assert_eq!(readme_text(&f), README_GOLDEN.replacen(none, "", 1));
    }

    /// A piece whose Rust handles signals: the README says that no test ever
    /// sent one, where the person who gets the program reads it.
    #[test]
    fn the_readme_of_a_piece_that_handles_signals_says_no_test_sent_one() {
        let mut f = facts();
        f.worth_knowing[0].notes = crate::worth_knowing::notes(&[(
            "logic.rs".to_string(),
            "fn f() { let _ = sys::set_signal(2, SignalAction::Ignore); }\n".to_string(),
        )]);
        let text = readme_text(&f);
        assert!(
            text.contains(
                "- `pieces/callee_rs/`\n\
                 \x20 - This Rust says what happens when a signal arrives, or raises one \
                 (`set_signal` at logic.rs:1). No test sends a signal, so what this Rust does \
                 when one arrives in the middle of its work, as when a person presses Ctrl-C, was \
                 never compared with the C. Read its handler, or try it, before you rely on it."
            ),
            "{text}"
        );
        assert!(!text.contains("cannot see this"), "{text}");
    }

    /// A piece whose Rust gives memory back itself through the harness's
    /// module, and nothing else: its long form, and no closing sentence
    /// (its own last sentence says what the judge did); beside a note the
    /// closing sentence closes, it is said once as before.
    #[test]
    fn the_readme_of_a_piece_that_gives_memory_back_itself() {
        let releases = crate::worth_knowing::notes(&[
            ("cmem.rs".to_string(), "// the module\n".to_string()),
            (
                "ffi.rs".to_string(),
                "fn f() -> i32 { cmem::finish(logic::f()) }\n".to_string(),
            ),
        ]);
        let mut f = facts();
        f.worth_knowing[0].notes = releases.clone();
        f.worth_knowing[0].memory_grant = true;
        let text = readme_text(&f);
        assert!(
            text.contains(
                "- `pieces/callee_rs/`\n\
                 \x20 - This Rust takes memory from C's allocator and gives it back itself \
                 (`cmem::finish` at ffi.rs:1). The compiler cannot check that each release is \
                 right. The judge ran the test program under a memory checker with this Rust \
                 linked, which sees what that program does and no more.\n\
                 \nIt is meant as a faithful translation of the C. "
            ),
            "{text}"
        );
        assert!(!text.contains("cannot see this"), "{text}");
        // Beside notes the closing sentence applies to (in another crate,
        // and in the same one): one entry a piece, in the order of the
        // pieces, what is known of its test program and of its newest check
        // in it too, and the sentence once, after the list (zstd's README,
        // 2026-12-22: `u_util_rs` stood there twice, and the sentence
        // between the two broke the list).
        let mut both = facts();
        both.worth_knowing.push(ReadmeNotes {
            folder: "pieces/caller_rs".into(),
            notes: releases.clone(),
            memory_grant: true,
        });
        both.worth_knowing[0].notes.extend(releases);
        both.test_programs = vec![ReadmeTestProgram {
            folder: "pieces/callee_rs".into(),
            why: "it was checked on other C".into(),
            in_part: false,
        }];
        both.not_judged = vec![("two".into(), "2026-12-22T10:00:00Z".into())];
        let text = readme_text(&both);
        assert_eq!(text.matches("The judge compares").count(), 1, "{text}");
        assert!(!text.contains("cannot see this"), "{text}");
        let released = "This Rust takes memory from C's allocator and gives it back itself \
                        (`cmem::finish` at ffi.rs:1). The compiler cannot check that each \
                        release is right. The judge ran the test program under a memory checker \
                        with this Rust linked, which sees what that program does and no more.";
        assert!(
            text.contains(&format!(
                "with several, each thread sees its own.\n  - {released}\n  - How well its test \
                 program catches mistakes is not known today: it was checked on other C.\n\n\
                 The judge compares the C and the Rust from outside. What a note describes was \
                 not checked unless the note says how.\n\n\
                 It is meant as a faithful translation of the C. "
            )),
            "{text}"
        );
        let caller = format!(
            "## Worth knowing\n\n- `two/`\n  - It was checked against its C and found the same, \
             but its newest check, of 2026-12-22T10:00:00Z, ended with no verdict: before this \
             Rust was part of it, its test program did something else with the memory checker \
             on, or did not end in time, so nothing could be said of it.\n\
             - `pieces/caller_rs/`\n  - {released}\n- `pieces/callee_rs/`\n  - Some memory"
        );
        assert!(text.contains(&caller), "{text}");
        assert_eq!(text.matches("- `pieces/callee_rs/`\n").count(), 1, "{text}");
    }

    #[test]
    fn the_readme_without_notes_scenarios_real_inputs_or_licence() {
        let mut f = facts();
        f.reach.scenarios.compared.clear();
        f.reach.real_inputs = worth(
            report(),
            Since {
                changed: 1,
                ..Since::default()
            },
            FilesSince::default(),
            Made::Here,
        );
        f.worth_knowing.clear();
        // A test program whose own check does not count is said there too.
        f.test_programs = vec![ReadmeTestProgram {
            folder: "pieces/callee_rs".into(),
            why: "it was checked on other C".into(),
            in_part: false,
        }];
        assert!(
            readme_text(&f).contains(
                "\n## Worth knowing\n\n- `pieces/callee_rs/`\n  - How well its test program catches \
                 mistakes is not known today: it was checked on other C.\n\nIt is meant as a faithful"
            ),
            "{}",
            readme_text(&f)
        );
        f.test_programs[0].in_part = true;
        assert!(readme_text(&f).contains(
            "- `pieces/callee_rs/`\n  - How well its test program catches mistakes is known only \
             in part: it was checked on other C.\n"
        ));
        f.test_programs.clear();
        // So is a newest check that ended with no verdict.
        f.not_judged = vec![("pieces/callee_rs".into(), "2026-12-22T10:00:00Z".into())];
        assert!(
            readme_text(&f).contains(
                "\n## Worth knowing\n\n- `pieces/callee_rs/`\n  - It was checked against its C and \
                 found the same, but its newest check, of 2026-12-22T10:00:00Z, ended with no verdict: "
            ),
            "{}",
            readme_text(&f)
        );
        f.not_judged.clear();
        // What the writers said, as code: no link, no tag, no heading of it
        // is one of the page's.
        use crate::writer_notes::{Said, Written};
        f.writers_said = vec![(
            "pieces/callee_rs".into(),
            vec![
                Said {
                    of: Written::Rust,
                    earlier: false,
                    words: "guessed `V` is <b>2</b> [x](http://y)".into(),
                },
                Said {
                    of: Written::TestProgram,
                    earlier: true,
                    words: "never calls close".into(),
                },
            ],
        )];
        let said = readme_text(&f);
        assert!(
            said.contains(
                "\n## Worth knowing\n\n- `pieces/callee_rs/`\n  - The writer of this Rust said: \
                 `guessed 'V' is <b>2</b> [x](http://y)`\n  - The writer of its test program said \
                 of an earlier answer: `never calls close`\n\nWhat a writer said is its own word: \
                 no check looked at it.\n\nIt is meant as a faithful"
            ),
            "{said}"
        );
        f.writers_said.clear();
        // C with no piece of its own, by design.
        f.no_piece = vec!["src/tables.c".into()];
        let one = readme_text(&f);
        assert!(
            one.contains(
                "1 C file has no piece here, because it defines no function that other files can \
                 call: `src/tables.c`. Its C was checked only through the pieces that use it.\n\n"
            ),
            "{one}"
        );
        f.no_piece = (1..=7).map(|n| format!("t{n}.c")).collect();
        let seven = readme_text(&f);
        assert!(
            seven.contains(
                "7 C files have no piece here, because they define no function that other files \
                 can call: `t1.c`, `t2.c`, `t3.c`, `t4.c`, `t5.c` and 2 more. Their C was"
            ),
            "{seven}"
        );
        f.no_piece.clear();
        f.licence_files.clear();
        f.pieces.truncate(1);
        let text = readme_text(&f);
        assert!(
            text.contains(
                "| ✓ | Each piece against its C, with its own test program | 1 of 1 piece, the program's start not counted |\n\
                 | ✓ | The whole program against the C program | same output on 3 samples |\n\
                 |   | The whole program on many real inputs | its last result (2026-12-12 UTC) is from \
                 before the Rust of 1 piece changed |\n\
                 |   | The project's own tests | no report of them is here |\n"
            ),
            "{text}"
        );
        // A difference that a check found is not denied further down.
        let mut odd = f.clone();
        odd.reach.speed = crate::reach::fixture::differed();
        let odd = readme_text(&odd);
        assert!(
            odd.contains(
                "## Worth knowing\n\nIt is meant as a faithful translation of the C. \"How far the \
                 checks reach\", above, says what was compared with the C and what was found. At \
                 least one check found it behaving differently from the C, in the Rust that is \
                 here or in an earlier one: that section tells of it. Inside, the pieces still call"
            ),
            "{odd}"
        );
        // Worth knowing holds only what the translation is and is not.
        assert!(
            text.contains(
                "## Worth knowing\n\nIt is meant as a faithful translation of the C. \"How far the \
                 checks reach\", above, says what was compared with the C and what was found. \
                 Inside, the pieces still call"
            ),
            "{text}"
        );
        assert!(!text.contains("cannot see this"), "{text}");
        assert!(text.ends_with(
            "No licence file was found in the root of `two-project`; the original program's \
             terms still apply.\n"
        ));
        f.reach.real_inputs = RealInputs::NotRun;
        assert!(readme_text(&f)
            .contains("|   | The whole program on many real inputs | no report of it is here |\n"));
        f.reach.real_inputs = RealInputs::Unreadable("migration/inputs-check.json".into());
        assert!(readme_text(&f).contains(
            "|   | The whole program on many real inputs | its record could not be read |\n"
        ));
        f.licence_files = vec!["COPYING".into(), "NOTICE".into()];
        let scenario = || crate::reach::fixture::scenario("one", &["-c"], None);
        f.reach.scenarios.compared = vec![scenario()];
        let text = readme_text(&f);
        assert!(
            text.contains("| same output on 3 samples and 1 scenario |\n"),
            "{text}"
        );
        assert!(text.contains("The licence files are copied from `two-project` beside this README: `COPYING`, `NOTICE`.\n"));
        // One described and not compared is not counted as compared.
        f.reach.scenarios.not_compared = vec![(scenario(), "its input is gone".into())];
        let text = readme_text(&f);
        assert!(
            text.contains("| same output on 3 samples and 1 of 2 scenarios |\n"),
            "{text}"
        );
        // A real-inputs check that found differences gets no tick.
        let mut differ = report();
        (differ.counts.identical, differ.counts.different) = (9, 3);
        f.reach.real_inputs = current(differ);
        let text = readme_text(&f);
        assert!(
            text.contains(
                "|   | The whole program on many real inputs | 3 of 12 runs differ (6 files, 3 of \
                 them the judge's own samples, in 2 forms) |\n"
            ),
            "{text}"
        );
    }

    /// A row for each line the status has on own tests, in its words, without
    /// its command or path; a tick only for a pass of all there is now.
    #[test]
    fn the_rows_on_own_tests_are_the_statuss_lines() {
        use crate::own_tests::{Outcome, SuiteText, SuitesFile, Today};
        let pass = |name: &str| suite(name, Outcome::Passes, |_| {});
        let c = |s: &mut crate::own_tests::SuiteToday| s.report.accepted[1].in_use = "c".into();
        let suites = vec![
            pass("play"),
            suite("cli", Outcome::RustDoesNotPass, |_| {}),
            suite("part", Outcome::Passes, c),
            suite("old", Outcome::Passes, |s| s.since.came = 1),
            suite("came", Outcome::Passes, |s| s.made = Made::CameWith),
            suite("far", Outcome::RustDoesNotPass, |s| s.made = Made::NotKnown),
            suite("gone", Outcome::Passes, |s| s.text = SuiteText::Gone),
        ];
        let names = ["play", "cli", "part", "old", "came", "far", "new"];
        let program = "(2026-12-12 UTC; 3 of 3 pieces in Rust)";
        let same = "the pieces' Rust is the same since";
        assert_eq!(
            own_tests_rows(&own(suites, Some(&names))),
            format!(
                "\
| ✓ | The project's own tests, suite `play` | passes {program}; {same} |
|   | The project's own tests, suite `cli` | does not pass with the Rust {program}; {same} |
|   | The project's own tests, suite `part` | passes without the Rust of u-caller (2026-12-12 UTC; 2 of 3 pieces in Rust); {same} |
|   | The project's own tests, suite `old` | its last result (2026-12-12 UTC) is from before 1 piece came into Rust |
|   | The project's own tests, suite `came` | its result came with this project |
|   | The project's own tests, suite `far` | its result is not known to have been made on this computer |
|   | The project's own tests, suite `new` | no result yet |
|   | The project's own tests, suite `gone` | gone from suites.toml; its last result is of 2026-12-12 UTC |
"
            )
        );
        // Of the file and of the whole report. While the file cannot be read a
        // pass gets no tick: whether the suite is the same is not known.
        let not_known = suite("cli", Outcome::Passes, |s| s.text = SuiteText::NotKnown);
        assert_eq!(
            own_tests_rows(&own(vec![not_known], None)),
            format!(
                "\
|   | The project's own tests | suites.toml cannot be read |
|   | The project's own tests, suite `cli` | passed {program}; {same} |
"
            )
        );
        let of = |today| OwnTests::of(&today, SuitesFile::Missing, "migration");
        for (own, said) in [
            (of(Today::None), "no report of them is here"),
            (of(Today::Unreadable), "the report cannot be read"),
            (
                of(Today::Newer),
                "the report is of a newer version than this harness reads",
            ),
            (own(Vec::new(), Some(&[])), "the report holds no result"),
        ] {
            let row = format!("|   | The project's own tests | {said} |\n");
            assert_eq!(own_tests_rows(&own), row);
        }
    }

    /// Every run agreed, and an accepted piece's C was in that program, or the
    /// record leaves it open: no tick, and the row names the piece.
    #[test]
    fn a_real_inputs_row_with_a_pieces_c_in_the_program_gets_no_tick() {
        let agree = "12 runs: 6 files, 3 of them the judge's own samples, in 2 forms, all agree";
        let mut c = report();
        c.pieces[1].in_use = "c".into();
        let row = |r: &crate::inputs_check::Report| real_inputs_row(&current(r.clone()));
        let is =
            |said: &str| format!("|   | The whole program on many real inputs | {agree}{said} |\n");
        assert_eq!(row(&c), is(", perhaps without the Rust of u-caller"));
        // Without the plan's piece with the program's start the record tells.
        c.pieces.retain(|p| p.unit != "u-main");
        assert_eq!(row(&c), is(", without the Rust of u-caller"));
    }

    /// Made elsewhere: no tick, and nothing it found, whatever that was.
    #[test]
    fn a_report_on_real_inputs_from_elsewhere_gets_no_tick() {
        let mut found = report();
        (found.counts.identical, found.counts.different) = (9, 3);
        for (made, said) in [
            (Made::CameWith, "a report came with this project"),
            (
                Made::NotKnown,
                "a report not known to have been made on this computer",
            ),
        ] {
            for report in [report(), found.clone()] {
                let mut f = facts();
                f.reach.real_inputs = worth(report, Since::default(), FilesSince::default(), made);
                let text = readme_text(&f);
                let row = format!("|   | The whole program on many real inputs | {said} |\n");
                assert!(text.contains(&row), "{text}");
                let last = "says what was compared with the C and what was found. Inside, ";
                assert!(text.contains(last), "{text}");
                assert!(!text.contains("all agree"), "{text}");
            }
        }
    }

    #[test]
    fn the_real_inputs_row_from_a_report() {
        let mut report: crate::inputs_check::Report = serde_json::from_str(
            r#"{"schema": "ruharness-inputs-check", "schema_version": 1,
                "ran_at": "2026-12-14T00:00:00Z",
                "programs": {"c": "blake3:c", "mixed": "blake3:m"},
                "pieces": [], "mixed_link": null, "run_timeout_secs": 10,
                "shapes": [], "shapes_left_out": 0,
                "counts": {"inputs_found": 229, "inputs_run": 229, "inputs_left_out": 0,
                           "inputs_too_large": 0, "inputs_count_stopped": false,
                           "runs": 229, "identical": 229, "identical_both_error": 0,
                           "skipped": {}, "different": 0},
                "differences": [], "named": null}"#,
        )
        .expect("a report");
        let row = |r: &crate::inputs_check::Report| {
            let RealInputs::Current(_, said) = current(r.clone()) else {
                panic!("not of what is there now")
            };
            let row = real_inputs_row(&current(r.clone()));
            let ticked = row.starts_with("| ✓ | The whole program on many real inputs | ");
            assert_eq!(ticked, said.worth == Worth::Clean, "{row}");
            assert!(row.ends_with(&format!("| {} |\n", said.what)), "{row}");
            (ticked, said.what)
        };
        report.shapes = crate::inputs_check::shapes(&[], &[]).0;
        let agrees = |words: &str| (true, words.to_string());
        assert_eq!(
            row(&report),
            agrees("229 runs: 229 files, 3 of them the judge's own samples, in 1 form, all agree")
        );
        // Several forms, thousands of runs.
        let mut many = report.clone();
        many.shapes = vec![report.shapes[0].clone(); 8];
        many.counts.inputs_run = 723;
        (many.counts.runs, many.counts.identical) = (5784, 5784);
        assert_eq!(
            row(&many),
            agrees(
                "5,784 runs: 723 files, 3 of them the judge's own samples, in 8 forms, all agree"
            )
        );
        // One form, for want of its file, was not run at all.
        let mut gone = many.clone();
        let missing = crate::features::Input::File("d/x.dict".into());
        gone.shapes[7].files = vec![crate::beside::Beside::new(missing)];
        (gone.counts.identical, gone.counts.different) = (5061, 0);
        gone.counts.skipped.insert("file-unusable".into(), 723);
        assert_eq!(
            row(&gone),
            agrees(
                "5,784 runs: 723 files, 3 of them the judge's own samples, in 8 forms, 1 of them \
                 not run, 5,061 agree, 723 could not be compared"
            )
        );
        // Some were not compared: never "all".
        many.counts.identical = 5780;
        many.counts.skipped.insert("c-timed-out".into(), 4);
        assert_eq!(
            row(&many),
            agrees("5,784 runs: 723 files, 3 of them the judge's own samples, in 8 forms, 5,780 agree, 4 could not be compared")
        );
        many.counts.identical = 5778;
        many.counts.different = 2;
        assert_eq!(
            row(&many),
            (
                false,
                "2 of 5,784 runs differ (723 files, 3 of them the judge's own samples, in 8 forms), 4 could not be compared"
                    .to_string()
            )
        );
        // One run alone.
        let mut one = report.clone();
        (one.counts.runs, one.counts.identical) = (1, 1);
        one.counts.inputs_run = 1;
        assert_eq!(
            row(&one),
            agrees("1 run: 1 file, one of the judge's own samples, in 1 form, it agrees")
        );
        // Every input gave the same output: said in the row.
        report.shapes[0].one_result = Some(true);
        assert_eq!(
            row(&report),
            (
                true,
                "229 runs: 229 files, 3 of them the judge's own samples, in 1 form, all agree; every input gave the same output: \
                 this program does not seem to read its input, so these runs show one \
                 behaviour, not 229"
                    .to_string()
            )
        );
        report.shapes[0].one_result = None;
        report.counts.different = 3;
        assert_eq!(
            row(&report),
            (
                false,
                "3 of 229 runs differ (229 files, 3 of them the judge's own samples, in 1 form)"
                    .to_string()
            )
        );
        report.counts.different = 1;
        assert_eq!(
            row(&report),
            (
                false,
                "1 of 229 runs differs (229 files, 3 of them the judge's own samples, in 1 form)"
                    .to_string()
            )
        );
        report.counts.different = 0;
        report.counts.identical = 0;
        assert_eq!(
            row(&report),
            (false, "no run could be compared".to_string())
        );
        // No run at all agrees with nothing.
        report.counts.runs = 0;
        assert_eq!(row(&report), (false, "no run was made".to_string()));
        report.mixed_link = Some("ld: nope".into());
        assert_eq!(
            row(&report),
            (false, "the program did not link".to_string())
        );
    }

    fn marker() -> Marker {
        Marker {
            schema: SCHEMA_NAME.into(),
            schema_version: SCHEMA_VERSION,
            written_at: "2026-12-13T10:00:00Z".into(),
            tool: None,
            program: "two".into(),
            program_crate: MarkerCrate {
                unit: "u-main".into(),
                crate_name: "u_main_rs".into(),
                digest: "blake3:m".into(),
            },
            pieces: vec![MarkerCrate {
                unit: "u-callee".into(),
                crate_name: "callee_rs".into(),
                digest: "blake3:c".into(),
            }],
            files: vec!["Cargo.toml".into(), "pieces/callee_rs/src/lib.rs".into()],
        }
    }

    #[test]
    fn the_marker_is_the_golden_and_reads_back() {
        let bytes = marker().to_bytes().expect("bytes");
        let golden = r#"{
  "schema": "ruharness-export",
  "schema_version": 1,
  "written_at": "2026-12-13T10:00:00Z",
  "tool": null,
  "program": "two",
  "program_crate": {
    "unit": "u-main",
    "crate": "u_main_rs",
    "digest": "blake3:m"
  },
  "pieces": [
    {
      "unit": "u-callee",
      "crate": "callee_rs",
      "digest": "blake3:c"
    }
  ],
  "files": [
    "Cargo.toml",
    "pieces/callee_rs/src/lib.rs"
  ]
}
"#;
        assert_eq!(String::from_utf8(bytes.clone()).expect("utf-8"), golden);
        assert_eq!(Marker::parse(&bytes).expect("reads"), marker());
    }

    #[test]
    fn a_marker_listing_a_path_outside_the_folder_is_not_read() {
        for odd in [
            "../x",
            "/etc/passwd",
            "a//b",
            "a/./b",
            ".ruharness-export",
            "a\\b",
            "",
        ] {
            let mut m = marker();
            m.files.push(odd.into());
            let bytes = m.to_bytes().expect("bytes");
            assert!(Marker::parse(&bytes).is_err(), "{odd}");
        }
        let mut m = marker();
        m.schema = "other".into();
        assert!(Marker::parse(&m.to_bytes().expect("bytes")).is_err());
        assert!(Marker::parse(b"{}").is_err());
    }

    #[test]
    fn names_cargo_takes_and_names_it_does_not() {
        for ok in ["cmark", "lz4", "my-prog", "a_b", "X"] {
            assert_eq!(name_problem(ok), None, "{ok}");
        }
        for bad in [
            "",
            "9lives",
            "_x",
            "-x",
            "a.b",
            "a b",
            "été",
            "test",
            "main",
            "Test",
            "self",
            "proc-macro",
            "target",
            "pieces",
            "con",
            "build",
        ] {
            assert!(name_problem(bad).is_some(), "{bad}");
        }
        assert!(name_problem(&"a".repeat(64)).is_none());
        assert!(name_problem(&"a".repeat(65)).is_some());
    }

    #[test]
    fn licence_files_by_their_names() {
        for yes in [
            "LICENSE",
            "license.txt",
            "Licence-MIT",
            "COPYING",
            "NOTICE.md",
            "COPYING.LESSER",
        ] {
            assert!(is_licence_name(yes), "{yes}");
        }
        for no in ["README", "LICENS", "my-LICENSE", "notes"] {
            assert!(!is_licence_name(no), "{no}");
        }
    }

    /// A record of the two-piece program: two pieces, then its start.
    fn record() -> ExportRecord {
        ExportRecord {
            schema: RECORD_SCHEMA_NAME.into(),
            schema_version: RECORD_SCHEMA_VERSION,
            to: "/home/p/two-rust".into(),
            name: "two".into(),
            written_at: "2026-12-14T09:30:00Z".into(),
            program: RecordCrate {
                unit: "u-main".into(),
                digest: "blake3:m".into(),
            },
            pieces: vec![
                RecordCrate {
                    unit: "u-callee".into(),
                    digest: "blake3:c".into(),
                },
                RecordCrate {
                    unit: "u-caller".into(),
                    digest: "blake3:r".into(),
                },
            ],
            files: 10,
        }
    }

    /// `(unit, digest)` pairs as [`digests_now`] gives them.
    fn now(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(u, d)| (u.to_string(), d.to_string()))
            .collect()
    }

    #[test]
    fn the_state_of_an_export_against_the_crates_today() {
        let same = [
            ("u-callee", "blake3:c"),
            ("u-caller", "blake3:r"),
            ("u-main", "blake3:m"),
        ];
        let changed = |units: &[&str]| {
            Some(ExportState::Changed {
                units: units.iter().map(|u| u.to_string()).collect(),
            })
        };
        let r = record();
        /// One row: what it is, the record, the digests now, the marker
        /// there, the state wanted.
        type Row<'a> = (
            &'a str,
            Option<&'a ExportRecord>,
            Vec<(String, String)>,
            bool,
            Option<ExportState>,
        );
        let table: Vec<Row> = vec![
            (
                "written",
                Some(&r),
                now(&same),
                true,
                Some(ExportState::Written),
            ),
            (
                "one piece changed",
                Some(&r),
                now(&[
                    ("u-callee", "blake3:c2"),
                    ("u-caller", "blake3:r"),
                    ("u-main", "blake3:m"),
                ]),
                true,
                changed(&["u-callee"]),
            ),
            (
                "the start changed",
                Some(&r),
                now(&[
                    ("u-callee", "blake3:c"),
                    ("u-caller", "blake3:r"),
                    ("u-main", "blake3:m2"),
                ]),
                true,
                changed(&["u-main"]),
            ),
            (
                "a piece the record does not know",
                Some(&r),
                now(&[
                    ("u-callee", "blake3:c"),
                    ("u-new", "blake3:n"),
                    ("u-caller", "blake3:r"),
                    ("u-main", "blake3:m"),
                ]),
                true,
                changed(&["u-new"]),
            ),
            (
                "a piece no longer in Rust",
                Some(&r),
                now(&[("u-callee", "blake3:c"), ("u-main", "blake3:m")]),
                true,
                changed(&["u-caller"]),
            ),
            (
                "the folder gone, said before a change",
                Some(&r),
                now(&[("u-callee", "blake3:c2")]),
                false,
                Some(ExportState::Gone),
            ),
            ("no record", None, now(&same), true, None),
        ];
        for (what, record, now, marker, want) in table {
            assert_eq!(export_state(record, &now, marker), want, "{what}");
        }
    }

    #[test]
    fn the_record_reads_back_and_a_broken_one_reads_as_none() {
        let bytes = record().to_bytes().expect("bytes");
        let text = String::from_utf8(bytes.clone()).expect("utf-8");
        assert!(
            text.starts_with(
                "{\n  \"schema\": \"ruharness-export-record\",\n  \"schema_version\": 1,\n  \
                 \"to\": \"/home/p/two-rust\",\n  \"name\": \"two\",\n"
            ),
            "{text}"
        );
        assert!(text.ends_with("  \"files\": 10\n}\n"), "{text}");
        assert_eq!(ExportRecord::parse(&bytes), Some(record()));
        assert_eq!(record().date(), "2026-12-14");
        let mut other = record();
        other.schema = "other".into();
        assert_eq!(ExportRecord::parse(&other.to_bytes().expect("bytes")), None);
        let mut newer = record();
        newer.schema_version = 2;
        assert_eq!(ExportRecord::parse(&newer.to_bytes().expect("bytes")), None);
        assert_eq!(ExportRecord::parse(b"{ not json"), None);
        assert_eq!(ExportRecord::parse(b"{}"), None);
    }

    /// A scratch ledger under cargo's own temp folder (or the system's).
    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ruharness-export-record-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("migration")).expect("dir");
        dir
    }

    #[test]
    fn a_missing_corrupt_or_linked_record_reads_as_none_and_never_fails() {
        let root = scratch("load");
        let ledger = crate::ledger::Ledger::new(&root);
        assert_eq!(load_record(&ledger), None, "missing");
        std::fs::write(record_path(&ledger), b"{\"schema\":").expect("write");
        assert_eq!(load_record(&ledger), None, "corrupt");
        let real = root.join("real.json");
        std::fs::write(&real, record().to_bytes().expect("bytes")).expect("write");
        std::fs::remove_file(record_path(&ledger)).expect("rm");
        std::os::unix::fs::symlink(&real, record_path(&ledger)).expect("link");
        assert_eq!(load_record(&ledger), None, "through a link");
        std::fs::remove_file(record_path(&ledger)).expect("rm");
        std::fs::write(record_path(&ledger), record().to_bytes().expect("bytes")).expect("write");
        assert_eq!(load_record(&ledger), Some(record()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_marker_is_looked_for_in_the_recorded_folder() {
        let root = scratch("marker");
        let to = root.join("two-rust");
        assert!(!marker_there(&to, "two"), "no folder");
        std::fs::create_dir_all(&to).expect("dir");
        assert!(!marker_there(&to, "two"), "no marker");
        std::fs::write(to.join(MARKER_FILE), marker().to_bytes().expect("bytes")).expect("w");
        assert!(marker_there(&to, "two"));
        assert!(!marker_there(&to, "other"), "another program's marker");
        std::fs::write(to.join(MARKER_FILE), b"broken").expect("w");
        assert!(!marker_there(&to, "two"), "an unreadable marker");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_proposals_for_a_first_export() {
        use std::path::Path;
        assert_eq!(
            proposed_folder(Path::new("/home/p/lz4")),
            Some(Path::new("/home/p/lz4-rust").to_path_buf())
        );
        assert_eq!(proposed_folder(Path::new("/")), None);
        // A stem that is not main.
        assert_eq!(
            proposed_name("programs/lz4cli.c", Path::new("/home/p/lz4")),
            Some("lz4cli".to_string())
        );
        // main, a folder name the rules take.
        assert_eq!(
            proposed_name("src/main.c", Path::new("/home/p/cmark")),
            Some("cmark".to_string())
        );
        // main, a folder name the rules refuse.
        assert_eq!(
            proposed_name("src/main.c", Path::new("/home/p/9 lives")),
            None
        );
        assert_eq!(proposed_name("main.c", Path::new("/home/p/test")), None);
        assert_eq!(
            no_folder_refusal(Some(Path::new("/home/p/lz4-rust"))),
            "say where to write the program: --to <folder>, for example --to /home/p/lz4-rust"
        );
    }
}
