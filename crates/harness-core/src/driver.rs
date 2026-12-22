//! Generated differential drivers (docs/SCHEMAS.md "M4 additions"): the
//! content-bound self-validation record, the mutant model, stratified mutant
//! sampling and the mutation-adequacy gate.
//!
//! Everything here is pure (no process, no clock): the oracle runs the builds
//! and hands the per-mutant outcomes to [`evaluate_mutation`], so the gate's
//! arithmetic is unit-testable and identical on every machine.

use crate::config::DriverPolicy;
use crate::error::Error;
use crate::ruled_out::Standing;
use crate::verdict::Check;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Version of the driver-validation schema this build reads and writes.
pub const DRIVER_VALIDATION_SCHEMA_VERSION: u64 = 1;
/// `schema` field of `driver-validation.json`.
pub const DRIVER_VALIDATION_SCHEMA_NAME: &str = "ruharness-driver-validation";
/// Below this many compiled mutants the ratio rule is replaced by
/// "all but at most one killed" (a single equivalent mutant must not make a
/// tiny unit unvalidatable).
pub const RATIO_RULE_MIN_COMPILED: u32 = 10;
/// The last `inputs.toolchain` entry of a validation that also compared the
/// files the test program's runs left in their own folder (a unit whose C
/// opens files, from 2026-11-29 on); every other validation ends with
/// `observable: stdout+stderr`.
pub const OBSERVABLE_FILES_TOOLCHAIN_ENTRY: &str = "observable: stdout+stderr+files";
/// The version of the rules a test program is checked by — what a
/// test-program try records as its `driver_rules`. It is raised whenever a
/// change to those rules could turn a refusal into an acceptance: an answer
/// that no test program can check a piece, given after the check had
/// refused the model's test programs under older rules, then no longer
/// binds ([`crate::status::no_test_possible`]). 1: before the field
/// existed; 2: a table entry is changed by flipping every bit (2026-12-09);
/// 3: a unit handed a stream may make one in memory (2026-12-10); 4: planted
/// bugs are drawn until enough of them change the compiled code
/// ([`draw_order`]) and planted in `#if` code too, and a quoted include may
/// climb with `..` to one of the piece's own headers, as its C spells it
/// (both 2026-12-19); 5: a function the first draw left with two or more
/// counted planted bugs and none caught is drawn on, in its own places,
/// before it is said to be untested ([`FUNCTION_DRAW_BUDGET`], 2026-12-19);
/// 6: a planted bug the person ruled out as changing nothing a test can see
/// is not counted when it is missed ([`crate::ruled_out`], 2026-12-21);
/// 7: bugs are planted in all the code of a file the parser gave up on, not
/// only outside its parse errors (2026-12-21).
pub const DRIVER_RULES: u32 = 7;
/// How many planted bugs one validation may build, as a multiple of the
/// policy's `max_mutants` (24 by default, so 96): the draw goes on past the
/// first `max_mutants` while too few of them changed the compiled code
/// ([`draw_order`]). Why four: one build of a piece's C takes 0.2 to 0.9 s
/// on most of zstd's files and 3 s on its largest (zstd_lazy.c, -O3), a
/// few at a time; 96 builds is then about 10 s more on a common piece and
/// about a minute on the largest, which the minutes a validation already
/// takes can carry. The zstd run of 2026-12-19 threw out up to 16 of 24
/// (two in three) as making no difference: at that rate 72 builds give 24
/// that count, inside the budget.
pub const DRAW_BUDGET_FACTOR: usize = 4;

/// How many more planted bugs one function may be given, beyond the main
/// draw, when that draw left it with two or more counted and none caught
/// ([`uncaught_functions`]): its remaining places are tried in the draw's
/// fixed order until one is caught, they run out, or this many have been
/// tried. Why: the zstd run of 2026-12-19 refused every test program of
/// u-fse_compress because the only two bugs the draw put in the wrapper
/// FSE_writeNCount could not be caught by any test (a `<` made `<=` at a
/// bound where both paths write the same bytes, and a flag 1 made 2). A
/// function a test program does check is caught within a few more tries,
/// so the budget is spent in full only on one it does not: at the zstd
/// rate of up to two in three thrown out, 16 tries still give about five
/// more that count, seven or more in all with none caught. The cost is
/// [`DRAW_BUDGET_FACTOR`]'s figures: one build takes 0.2 to 0.9 s on most
/// of zstd's files and 3 s on its largest, so 16 are about 3 to 15 s on a
/// common piece and under a minute on the largest, a few at a time, per
/// function left uncaught; the minutes a validation takes carry that.
pub const FUNCTION_DRAW_BUDGET: usize = 16;

/// [`MAX_DRIVER_RUN_SECS`] as a literal, so a request's fixed text states
/// the same number (`concat!`) without a second copy of it.
#[macro_export]
macro_rules! max_driver_run_secs {
    () => {
        3
    };
}

/// The slowest one run of a test program may be, in seconds: the check
/// refuses a slower one. Every planted bug repeats the run under a limit
/// several times longer, and running into that limit counts as the bug
/// being caught — true only of a program that finishes far inside it.
pub const MAX_DRIVER_RUN_SECS: u64 = max_driver_run_secs!();
/// The most a test program may print to stdout, in bytes.
pub const MAX_DRIVER_OUTPUT: usize = 256 * 1024;
/// The warnings a test program is compiled with, beside the settings the
/// unit's own C gets: each `-Werror=` one refuses it. The question lists
/// them and the `driver-build` check compiles with them.
pub const DRIVER_STRICT_FLAGS: [&str; 7] = [
    "-Wall",
    "-Werror=implicit-function-declaration",
    "-Werror=int-conversion",
    "-Werror=incompatible-pointer-types",
    "-Werror=format",
    "-Werror=return-type",
    "-Werror=uninitialized",
];
/// The `inputs.toolchain` entry, after the `observable:` one, of a
/// validation made under the stream allowance
/// ([`crate::grants::DriverGrant::Streams`]: the unit reads a stream it is
/// handed and has no file grant), from 2026-12-10 on: its test program was
/// required to make the unit's streams in memory and allowed to read them.
/// Such a unit's validation without it was made before a test program
/// could make a stream, so it never handed the unit one: it is not fresh
/// ([`DriverValidation::is_fresh`]). No other validation carries it.
pub const STREAMS_IN_MEMORY_TOOLCHAIN_ENTRY: &str = "driver streams: made in memory";

/// The `inputs.toolchain` entry of a validation and of a verdict made for a
/// unit the person allowed to handle signals
/// ([`crate::allowed::Permission::Signals`]), from 2026-12-21 on: what the
/// unit did with them was written down and compared, and none was sent. No
/// other record carries it.
pub const SIGNALS_TOOLCHAIN_ENTRY: &str = "signals: calls written down, none sent";

/// The `inputs.toolchain` entry, before the `observable:` one, of a
/// validation whose planted bugs were drawn until enough changed the
/// compiled code ([`draw_order`]) and planted in `#if` code too, from
/// 2026-12-19 on. A validation without it was measured the old way (24
/// drawn, nothing planted in `#if` code): it stays as good as it was —
/// freshness never reads it ([`DriverValidation::is_fresh`]) — and
/// is shown as what it is ([`DriverValidation::measured_the_old_way`]);
/// `harness gen-driver <unit> --measure-again` measures it again when the
/// user asks.
pub const PLANTED_IN_IF_CODE_TOOLCHAIN_ENTRY: &str = "planted bugs: drawn on, #if code included";

/// One mutation of the unit's C source: replace bytes `start..end` of `file`
/// with `replacement`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mutant {
    /// Repo-relative path of the mutated file.
    pub file: String,
    /// Byte offset where the replaced span starts.
    pub start: usize,
    /// Byte offset one past the replaced span.
    pub end: usize,
    /// Replacement bytes (UTF-8 text).
    pub replacement: String,
    /// Operator class, kebab-case (e.g. `relational`, `arith`, `literal`,
    /// `cast-delete`, `signedness`, `table-element`, `string-literal`).
    pub operator: String,
    /// 1-based line of `start` (display).
    pub line: u32,
    /// Enclosing function name; `""` for a file-scope site (static tables).
    pub function: String,
    /// The text the span held in the original (`<`, `8`, `(int)`): read
    /// by the place-finder, shown only through [`Mutant::change_words`],
    /// which lets through only what the operator class can hold. `""`
    /// when not known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub was: String,
}

/// How many missed planted bugs a refusal's line describes before "and N
/// more" (each about 40 bytes; the line is quoted to the model whole, up to
/// 1 KiB).
pub const MISSED_DESCRIBED: usize = 8;

impl Mutant {
    /// What this planted bug changed, in words, for the next test program
    /// to aim at (two writers of the zstd run of 2026-12-19 asked for it):
    /// `` `<` made `<=` ``, `the number 8 made 9`, `the cast `(int)`
    /// removed`. Only text an operator class can hold is shown (an
    /// operator's characters, a number's digits, a type name's words);
    /// anything else falls back to the class alone, never the source's
    /// other bytes.
    pub fn change_words(&self) -> String {
        change_words(&self.operator, &self.was, &self.replacement)
    }

    /// Where this planted bug was, in words: `line 214 in f` (`at file
    /// scope` for a table outside any function), the file named first when
    /// `with_file`.
    pub fn place_words(&self, with_file: bool) -> String {
        place_words(&self.file, self.line, &self.function, with_file)
    }

    /// Stable ordering key: blake3(file ‖ NUL ‖ start ‖ NUL ‖ operator ‖ NUL ‖
    /// replacement). No RNG anywhere in sampling.
    pub fn order_key(&self) -> String {
        let mut h = blake3::Hasher::new();
        h.update(self.file.as_bytes());
        h.update(b"\0");
        h.update(self.start.to_string().as_bytes());
        h.update(b"\0");
        h.update(self.operator.as_bytes());
        h.update(b"\0");
        h.update(self.replacement.as_bytes());
        h.finalize().to_hex().to_string()
    }

    /// Apply to the original file bytes. `None` if the span does not fit.
    pub fn apply(&self, original: &[u8]) -> Option<Vec<u8>> {
        if self.start > self.end || self.end > original.len() {
            return None;
        }
        let mut out = Vec::with_capacity(original.len() + self.replacement.len());
        out.extend_from_slice(&original[..self.start]);
        out.extend_from_slice(self.replacement.as_bytes());
        out.extend_from_slice(&original[self.end..]);
        Some(out)
    }
}

/// The text a change of the class `operator` held and what it became, as
/// far as that class can hold it (an operator's characters, a number's
/// digits, a type name's words): all that is ever shown or stored of the C
/// itself. Empty for text the class cannot hold, and for a side the words
/// never show (what a removed cast or `!` became).
fn shown_change(operator: &str, was: &str, replacement: &str) -> (String, String) {
    let only = |text: &str, ok: &dyn Fn(char) -> bool, max: usize| {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty() && text.len() <= max && text.chars().all(ok)).then_some(text)
    };
    let op = |c: char| "+-*/%<>=!&|^".contains(c);
    let number = |c: char| c.is_ascii_hexdigit() || "xXuUlL- ".contains(c);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == ' ';
    let cast = |c: char| c.is_ascii_alphanumeric() || "_ *()".contains(c);
    let from_to = |ok: &dyn Fn(char) -> bool, max: usize| {
        Some((only(was, ok, max)?, only(replacement, ok, max)?))
    };
    let removed = |was: Option<String>| Some((was?, String::new()));
    match operator {
        "arith" | "relational" | "logical" | "bitwise" | "shift" => from_to(&op, 3),
        "literal" | "literal-zero" | "table-element" => from_to(&number, 24),
        "signedness" => from_to(&word, 16),
        "string-literal" => from_to(&|c: char| c.is_ascii_alphanumeric(), 1),
        "cast-delete" => removed(only(was, &cast, 48)),
        "not-delete" => removed(only(was, &|c: char| c == '!', 1)),
        _ => None,
    }
    .unwrap_or_default()
}

/// [`Mutant::change_words`], of a planted bug or of a stored one.
fn change_words(operator: &str, was: &str, replacement: &str) -> String {
    let (was, to) = shown_change(operator, was, replacement);
    match operator {
        "cast-delete" if was.is_empty() => "a cast removed".to_string(),
        "cast-delete" => format!("the cast `{was}` removed"),
        "not-delete" => "a `!` removed".to_string(),
        "arith" | "relational" | "logical" | "bitwise" | "shift" | "signedness"
            if !was.is_empty() =>
        {
            format!("`{was}` made `{to}`")
        }
        "literal" | "literal-zero" if !was.is_empty() => format!("the number {was} made {to}"),
        "table-element" if !was.is_empty() => format!("the table entry {was} made {to}"),
        "string-literal" if !was.is_empty() => {
            format!("a string's first character `{was}` made `{to}`")
        }
        _ => {
            let class: String = operator
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .take(32)
                .collect();
            format!("a planted bug of the kind {class}")
        }
    }
}

/// [`Mutant::place_words`], of a planted bug or of a stored one.
fn place_words(file: &str, line: u32, function: &str, with_file: bool) -> String {
    let name = safe_name(function);
    let place = if name.is_empty() {
        format!("line {line} at file scope")
    } else {
        format!("line {line} in {name}")
    };
    if with_file {
        format!("{} {place}", crate::text::safe_line(file))
    } else {
        place
    }
}

/// Deterministic stratified sample of at most `max` mutants: every unit
/// symbol first gets up to `ceil((max / 2) / |symbols|)` of the mutants inside
/// its own body (in [`Mutant::order_key`] order), then the remaining slots are
/// filled from ALL mutants in key order. Half the budget is reserved for the
/// fill so static helpers — where a unit's logic usually lives — are always
/// sampled, even for a one-symbol unit. The result is sorted by key.
pub fn sample_mutants(all: &[Mutant], symbols: &[String], max: usize) -> Vec<Mutant> {
    let mut keyed: Vec<(String, &Mutant)> = all.iter().map(|m| (m.order_key(), m)).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.dedup_by(|a, b| a.0 == b.0);
    if max == 0 {
        return Vec::new();
    }
    let per_symbol = if symbols.is_empty() {
        0
    } else {
        (max / 2).max(1).div_ceil(symbols.len())
    };
    let mut chosen: BTreeMap<String, &Mutant> = BTreeMap::new();
    for symbol in symbols {
        for (key, m) in keyed
            .iter()
            .filter(|(_, m)| &m.function == symbol)
            .take(per_symbol)
        {
            if chosen.len() < max {
                chosen.insert(key.clone(), m);
            }
        }
    }
    for (key, m) in &keyed {
        if chosen.len() >= max {
            break;
        }
        chosen.entry(key.clone()).or_insert(m);
    }
    chosen.into_values().cloned().collect()
}

/// The order planted bugs are drawn in, at most `limit` of them: rounds of
/// [`sample_mutants`] of `max`, each drawn from what the rounds before left,
/// so the first round is exactly the sample of `max` there always was and
/// every later round is stratified the same way. The validation builds them
/// in this order and stops once `max` changed the compiled code (or the
/// list or the budget runs out): a bug that compiles to the very same code
/// as the original is thrown out, and the draw goes on rather than judge
/// the test program on a few (the zstd run of 2026-12-19: 6 of 181 places,
/// 9 of 596). No RNG: the same list on every machine.
pub fn draw_order(all: &[Mutant], symbols: &[String], max: usize, limit: usize) -> Vec<Mutant> {
    let mut left: Vec<Mutant> = all.to_vec();
    let mut out: Vec<Mutant> = Vec::new();
    while out.len() < limit && !left.is_empty() {
        let round = sample_mutants(&left, symbols, max);
        if round.is_empty() {
            break;
        }
        let taken: std::collections::BTreeSet<String> =
            round.iter().map(Mutant::order_key).collect();
        left.retain(|m| !taken.contains(&m.order_key()));
        out.extend(round);
    }
    out.truncate(limit);
    out
}

/// What running one sampled mutant produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutantOutcome {
    /// The mutated unit did not compile (discarded, never counted).
    NotCompiled,
    /// Provably equivalent by Trivial Compiler Equivalence (Papadakis et al.,
    /// ICSE 2015): its optimized object code is byte-identical to the
    /// original's, so no driver can ever kill it. Discarded, never counted.
    Equivalent,
    /// The driver's output changed, or it crashed / exited non-zero / timed out.
    Killed,
    /// Byte-identical output: the driver cannot tell this mutant apart.
    Survived,
    /// [`MutantOutcome::Survived`], and the person ruled the bug out as
    /// changing nothing a test can see ([`crate::ruled_out`]): not counted,
    /// like one that changes nothing, and always said.
    RuledOut,
}

/// A surviving mutant, as reported: where it was and what it changed. Of
/// the C itself it holds only what the operator class can hold
/// (an operator, a number, a type's words), never other source bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Survivor {
    /// Repo-relative file.
    pub file: String,
    /// 1-based line.
    pub line: u32,
    /// Enclosing function (`""` at file scope).
    pub function: String,
    /// Operator class.
    pub operator: String,
    /// The planted bug's key ([`Mutant::order_key`], 64 lowercase hex): what
    /// a person names it by to rule it out. `""` in a record made before
    /// 2026-12-21, when the changes were not kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Byte offset of the changed text in the file; `None` in a record made
    /// before the changes were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
    /// What the C said there, as [`Mutant::change_words`] may show it; `""`
    /// when it may not, or was not kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub was: String,
    /// What the bug made of it, as shown; `""` for something removed too.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub replacement: String,
}

impl Survivor {
    /// `mutant` as a record keeps it.
    pub fn of(mutant: &Mutant) -> Survivor {
        let (was, replacement) = shown_change(&mutant.operator, &mutant.was, &mutant.replacement);
        Survivor {
            file: mutant.file.clone(),
            line: mutant.line,
            function: mutant.function.clone(),
            operator: mutant.operator.clone(),
            key: mutant.order_key(),
            start: Some(mutant.start),
            was,
            replacement,
        }
    }

    /// [`Mutant::change_words`] of the stored bug; its class alone when the
    /// change was not kept.
    pub fn change_words(&self) -> String {
        change_words(&self.operator, &self.was, &self.replacement)
    }

    /// [`Mutant::place_words`] of the stored bug.
    pub fn place_words(&self, with_file: bool) -> String {
        place_words(&self.file, self.line, &self.function, with_file)
    }

    /// The bug in words, its place and its change (`line 220 in f: the
    /// number 1 made 2`), as a person and a model are both told it. The file
    /// is named unless it is the one C file of the piece, whose files are
    /// `files`.
    pub fn words(&self, files: &[String]) -> String {
        let mut c = files.iter().filter(|f| f.ends_with(".c"));
        let only = c.next().filter(|_| c.next().is_none());
        let with_file = only != Some(&self.file);
        format!("{}: {}", self.place_words(with_file), self.change_words())
    }

    /// The line of C the bug sits on, out of the text of its file
    /// (`source`, the one the measure was made on), as a terminal may show
    /// it ([`crate::text::source_line_shown`]), and the changed text's
    /// column in it (from 1). `None` past the file's end, and for a line
    /// with nothing on it.
    pub fn c_line(&self, source: &[u8]) -> Option<(String, usize)> {
        let index = usize::try_from(self.line).ok()?.checked_sub(1)?;
        let mut start = 0;
        for (i, line) in source.split(|&b| b == b'\n').enumerate() {
            if i == index {
                let column = self.start.map_or(0, |at| at.saturating_sub(start));
                let shown = crate::text::source_line_shown(line, column);
                return (!shown.is_empty()).then_some((shown, column + 1));
            }
            start += line.len() + 1;
        }
        None
    }
}

/// A planted bug a person ruled out, as the measure that met it keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuledOutBug {
    /// The bug, as a missed one is kept.
    #[serde(flatten)]
    pub bug: Survivor,
    /// The person's reason, in their words.
    pub reason: String,
}

/// Mutation-adequacy statistics recorded in the validation record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutationStats {
    /// Mutation sites found in the unit's `.c` files and, since 2026-12-21,
    /// in its own functions that a header of the project's holds.
    pub sites: u32,
    /// Mutants tried: built, in [`draw_order`], until `max_mutants` of them
    /// changed the compiled code (at most `max_mutants` ×
    /// [`DRAW_BUDGET_FACTOR`]); in a record made before 2026-12-19, the
    /// `max_mutants` sampled (≤ policy `max_mutants`).
    pub sampled: u32,
    /// Sampled mutants that compiled, are NOT TCE-equivalent and were not
    /// ruled out (the counted set).
    pub compiled: u32,
    /// Sampled mutants discarded as TCE-equivalent (absent in records written
    /// before this field existed = 0).
    #[serde(default)]
    pub equivalent: u32,
    /// Compiled mutants the driver killed.
    pub killed: u32,
    /// Compiled mutants that survived, sorted (file, line, operator).
    pub survivors: Vec<Survivor>,
    /// The functions drawn on after the main draw ([`DrawnOn`]), in the
    /// order of the unit's symbols, each with what its extra tries came
    /// to; only one where something more was tried. Apart from every
    /// count above, which is the main draw's alone (absent in records
    /// written before 2026-12-19, and whenever nothing was drawn on).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawn_on: Vec<FunctionDrawn>,
    /// The main draw's planted bugs the test program missed and the person
    /// ruled out: tried, not counted (absent when there are none, and in
    /// records written before 2026-12-21). A function's own draw keeps its
    /// own ([`FunctionDrawn::ruled_out`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruled_out: Vec<RuledOutBug>,
    /// No place was found (`sites` is 0) and a second reading of the C,
    /// without a grammar, agrees that no code this build compiles holds one
    /// ([`crate::c_code::plantable_lines`]). Absent in every record with a
    /// place, and in one made before 2026-12-21, whose word that there was
    /// none is not taken where that reading finds one
    /// ([`crate::test_program::check`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nothing_to_plant: bool,
    /// The headers whose code is the unit's own were looked in for places
    /// too. In every record since 2026-12-22, whatever was found; absent in
    /// one made before the harness looked there, whose word that there was
    /// no place is not taken where the facts find the unit's functions in a
    /// header ([`crate::ruled_out::leaning`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub headers_read: bool,
    /// The planted bugs, of every draw, the person ruled out and this test
    /// program catches: counted as caught, the decision not needed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruled_out_but_caught: Vec<RuledOutBug>,
    /// The headers that hold code of the unit's own in which no bug was
    /// planted, because the harness could not change them in a copy: what
    /// the counts above say nothing of. Absent when there are none, and in
    /// records written before 2026-12-21.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers_left_out: Vec<HeaderLeftOut>,
    /// Why no bug could be planted though the C has places for them: a fault
    /// of the harness, which another measure would only meet again. Only in
    /// a measure made again of a test program already in use
    /// ([`not_measurable`]); a new one is refused before a model is asked.
    /// Its other checks were made, and its strength is not known. Absent in
    /// every other record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub could_not_be_measured: Option<String>,
}

/// A header with code of the unit's own that got no planted bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderLeftOut {
    /// Its repo-relative path.
    pub file: String,
    /// Why no copy of it could be used, in plain words.
    pub why: String,
}

/// `src/a.h (a copy of src/a.c with the files it includes does not
/// compile)`, each of `left_out`.
fn left_out_names(left_out: &[HeaderLeftOut]) -> String {
    let named: Vec<String> = left_out
        .iter()
        .map(|h| format!("{} ({})", crate::text::safe_line(&h.file), h.why))
        .collect();
    named.join(", ")
}

/// Record in `stats` the headers `left_out` of a measure, and say in its
/// `check`'s line that the counts say nothing of the code there.
pub fn say_left_out(stats: &mut MutationStats, check: &mut Check, left_out: Vec<HeaderLeftOut>) {
    if left_out.is_empty() {
        return;
    }
    let said = format!("; {}", left_out_words(&left_out));
    // Before the list of missed bugs, which some places cut away.
    let at = check.detail.find(MISSED_LEAD).unwrap_or(check.detail.len());
    check.detail.insert_str(at, &said);
    stats.headers_left_out = left_out;
}

/// What a measure that left out the headers `left_out` says nothing of.
pub fn left_out_words(left_out: &[HeaderLeftOut]) -> String {
    format!(
        "no bug was planted in its code in {}, so nothing is known of how well that code is \
         tested",
        left_out_names(left_out)
    )
}

/// The words for a unit whose code is all in headers that had to be left
/// out: its test program could never be measured.
pub fn nothing_can_be_measured(left_out: &[HeaderLeftOut]) -> String {
    format!(
        "the strength of its test program could not be measured: the only code of the piece a \
         bug can be planted in is in {}, where the harness could not plant one; this is a fault \
         of the harness, not of the test program{CAN_STAY_C}",
        left_out_names(left_out)
    )
}

/// How [`nothing_can_be_measured`] ends where a test program would be asked
/// for: untrue of a piece that is in Rust.
const CAN_STAY_C: &str = ", and the piece can stay C until it is mended";

/// What a measure made again records of a test program in use whose piece no
/// bug can be planted in, for `words`' reason ([`nothing_can_be_measured`],
/// [`unread_code`]): the person cannot mend the harness, so the record says
/// it instead of asking for one measure after another.
pub fn not_measurable(words: &str) -> (MutationStats, Check) {
    let words = words.strip_suffix(CAN_STAY_C).unwrap_or(words).to_string();
    let stats = MutationStats {
        headers_read: true,
        could_not_be_measured: Some(words.clone()),
        ..MutationStats::default()
    };
    let check = Check {
        name: "mutation".into(),
        passed: true,
        detail: words,
    };
    (stats, check)
}

impl MutationStats {
    /// Every planted bug the test program missed, the main draw's and each
    /// function's own, by file and line.
    pub fn all_missed(&self) -> Vec<&Survivor> {
        let mut all: Vec<&Survivor> = self
            .survivors
            .iter()
            .chain(self.drawn_on.iter().flat_map(|d| &d.missed))
            .collect();
        all.sort_by_key(|s| by_place(s));
        all
    }

    /// Every planted bug left out because the person ruled it out, of every
    /// draw, by file and line.
    pub fn all_ruled_out(&self) -> Vec<&RuledOutBug> {
        let mut all: Vec<&RuledOutBug> = self
            .ruled_out
            .iter()
            .chain(self.drawn_on.iter().flat_map(|d| &d.ruled_out))
            .collect();
        all.sort_by_key(|r| by_place(&r.bug));
        all
    }

    /// How many of `missed` ([`MutationStats::told`]) are not of the main
    /// draw but of a function's own, tried after it: the counts `compiled`
    /// and `killed` do not hold those, so what was caught and what was
    /// missed need not add up to what counted.
    pub fn beyond_the_count(&self, missed: &[&Survivor]) -> usize {
        let counted = |bug: &Survivor| {
            self.survivors.contains(bug) || self.ruled_out.iter().any(|r| r.bug == *bug)
        };
        missed.iter().filter(|bug| !counted(bug)).count()
    }

    /// What this measure has to say to whoever writes the next test
    /// program: the bugs it missed that a test program should catch, and
    /// the ones the person ruled out, each with their reason, both by file
    /// and line. `now` holds the person's decisions as they stand today: one
    /// made since the measure moves its bug to the second list, one taken
    /// back moves it to the first. `None` takes the measure at its word.
    pub fn told<'s>(
        &'s self,
        now: Option<&'s Standing>,
    ) -> (Vec<&'s Survivor>, Vec<(&'s Survivor, &'s str)>) {
        let reason = |bug: &Survivor| {
            let ruling = now?.get(&bug.key)?;
            Some(ruling.reason.as_deref().unwrap_or_default())
        };
        let mut missed = Vec::new();
        let mut ruled_out = Vec::new();
        for bug in self.all_missed() {
            match reason(bug) {
                Some(why) => ruled_out.push((bug, why)),
                None => missed.push(bug),
            }
        }
        for left_out in self.all_ruled_out() {
            match (now, reason(&left_out.bug)) {
                (None, _) => ruled_out.push((&left_out.bug, left_out.reason.as_str())),
                (Some(_), Some(why)) => ruled_out.push((&left_out.bug, why)),
                (Some(_), None) => missed.push(&left_out.bug),
            }
        }
        missed.sort_by_key(|s| by_place(s));
        ruled_out.sort_by_key(|(s, _)| by_place(s));
        (missed, ruled_out)
    }

    /// Whether the record says of every missed bug what it changed: false
    /// for one made before 2026-12-21, whose missed bugs cannot be told
    /// apart, so none can be ruled out until it is measured again.
    pub fn changes_kept(&self) -> bool {
        self.survivors.iter().all(|s| !s.key.is_empty())
            && self
                .drawn_on
                .iter()
                .all(|d| u32::try_from(d.missed.len()) == Ok(d.compiled.saturating_sub(d.killed)))
    }
}

/// The order missed bugs are listed in: by file and line, then as they sit
/// in the line.
fn by_place(s: &Survivor) -> (String, u32, Option<usize>, String, String) {
    (
        s.file.clone(),
        s.line,
        s.start,
        s.operator.clone(),
        s.key.clone(),
    )
}

/// What drawing on inside one function came to, as recorded
/// ([`MutationStats::drawn_on`]): its extra tries only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionDrawn {
    /// The function (a unit symbol).
    pub function: String,
    /// The places a bug could go in its body, in all.
    pub places: u32,
    /// The extra planted bugs tried in it, built in the draw's order.
    pub tried: u32,
    /// Of those, the ones that compiled to the original's code (thrown out).
    pub equivalent: u32,
    /// Of those, the ones that counted (compiled, not thrown out).
    pub compiled: u32,
    /// Of those, the ones caught: 0, or 1 (the draw stops at the first).
    pub killed: u32,
    /// Of those, the ones missed, by file and line (absent when there are
    /// none, and in records written before 2026-12-21).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missed: Vec<Survivor>,
    /// The tries missed and ruled out by the person: not counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruled_out: Vec<RuledOutBug>,
}

/// A function drawn on after the main draw, as the oracle hands it to
/// [`evaluate_mutation`]: its places in all, and each extra planted bug
/// tried in it with what it came to, in the order tried (the draw stops
/// at the first caught).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnOn {
    /// The function (a unit symbol [`uncaught_functions`] named).
    pub function: String,
    /// The places a bug could go in its body, in all.
    pub places: u32,
    /// The extra planted bugs tried, with their outcomes.
    pub results: Vec<(Mutant, MutantOutcome)>,
}

/// Whether a planted bug counted: it compiled, changed the code, and was
/// not missed and ruled out by the person.
fn counts(outcome: MutantOutcome) -> bool {
    matches!(outcome, MutantOutcome::Killed | MutantOutcome::Survived)
}

/// The unit symbols (in their order) that `results`, the main draw, gave
/// two or more counted planted bugs in their own body and none caught:
/// the rule refuses such a function, so the oracle draws on in it first
/// ([`FUNCTION_DRAW_BUDGET`]).
pub fn uncaught_functions(results: &[(Mutant, MutantOutcome)], symbols: &[String]) -> Vec<String> {
    symbols
        .iter()
        .filter(|symbol| {
            let own: Vec<MutantOutcome> = results
                .iter()
                .filter(|(m, o)| &m.function == *symbol && counts(*o))
                .map(|(_, o)| *o)
                .collect();
            own.len() >= 2 && !own.contains(&MutantOutcome::Killed)
        })
        .cloned()
        .collect()
}

/// Why the planted-bug check cannot be trusted on the C file `file`, or
/// `None` when it can: `places` are the lines where the place-finder found a
/// place for a bug, `source` the file, read once more without a grammar
/// ([`crate::c_code::plantable_lines`]), and `compiled(line)` whether this
/// build compiles that line. The finder must have seen a place on at least
/// half of the compiled lines that hold one by that reading. It misses
/// next to none of them when it reads a file (at most 1 in 40, over the 305
/// files of cJSON, cmark, liblzg, lz4 and zstd), and most where it does not
/// (before 2026-12-21, all of zstd's cover.c and 4 in 5 of its fileio.c), so
/// what is under half is a fault of the tool.
///
/// Nothing to plant in (declarations, `return x;`, code this build leaves
/// out) is no fault.
pub fn unread_code(
    file: &str,
    source: &[u8],
    places: &std::collections::BTreeSet<u32>,
    compiled: impl Fn(u32) -> bool,
) -> Option<String> {
    let few = too_few_places(source, places, compiled)?;
    Some(format!(
        "the harness could not read {}: {few}; this is a fault of the harness, not of the test \
         program, whose strength cannot be measured until it is mended",
        crate::text::safe_line(file)
    ))
}

/// [`unread_code`] for a header, in the words that say why it is left out
/// ([`HeaderLeftOut::why`]): the rest of the piece is measured without it.
pub fn unread_header(
    source: &[u8],
    places: &std::collections::BTreeSet<u32>,
    compiled: impl Fn(u32) -> bool,
) -> Option<String> {
    let few = too_few_places(source, places, compiled)?;
    Some(format!("the harness could not read it: {few}"))
}

/// What [`unread_code`] and [`unread_header`] say of a file with a place
/// found on fewer than half of the lines that hold one.
fn too_few_places(
    source: &[u8],
    places: &std::collections::BTreeSet<u32>,
    compiled: impl Fn(u32) -> bool,
) -> Option<String> {
    let lines: Vec<u32> = crate::c_code::plantable_lines(source)
        .into_iter()
        .filter(|l| compiled(*l))
        .collect();
    let seen = lines.iter().filter(|l| places.contains(l)).count();
    if seen * 2 >= lines.len() {
        return None;
    }
    let missed = lines.iter().find(|l| !places.contains(l))?;
    let what = plural(
        u32::try_from(lines.len()).unwrap_or(u32::MAX),
        "line",
        "lines",
    );
    Some(format!(
        "it found a place to plant a bug on {seen} of the {} {what} of its code that hold one \
         (line {missed} has one it missed)",
        lines.len()
    ))
}

/// Apply the mutation gate (docs/SCHEMAS.md "M4 additions") to `results`,
/// the mutants tried in [`draw_order`] with what each came to:
/// - `sites == 0` → passes, detail `not measured: …` (the caller made sure
///   that the C truly has none, [`unread_code`]);
/// - no tried mutant counted because the person ruled out every one that
///   changed the code → refused: nothing shows what the test program catches;
/// - no tried mutant counted, some compiled to the original's code → passes,
///   `not measured: …`;
/// - sites exist but no sampled mutant compiled → `Err` (a HARNESS failure —
///   never fed to a model as driver feedback);
/// - `compiled ≥ 10` → `killed * 1000 ≥ min_kill_permille * compiled`;
/// - `1 ≤ compiled < 10` → `killed ≥ compiled − 1`;
/// - and every unit symbol with ≥ 2 compiled mutants in its own body has ≥ 1
///   kill, in the main draw or in the function's own draw after it
///   (`drawn_on`, [`uncaught_functions`]).
///
/// Every count is the main draw's; what `drawn_on` tried is recorded apart
/// ([`MutationStats::drawn_on`]). The line says, for a function covered
/// only by drawing on, how many more were tried; for one still not
/// covered, how far the draw looked in it.
///
/// A [`MutantOutcome::RuledOut`] is not counted, and the line always says
/// how many there were; `rulings` holds the person's decisions those
/// outcomes were read from. A ruled-out bug the test program catches is
/// caught as any other, and the line says the decision was not needed.
pub fn evaluate_mutation(
    sites: u32,
    results: &[(Mutant, MutantOutcome)],
    drawn_on: &[DrawnOn],
    symbols: &[String],
    policy: &DriverPolicy,
    rulings: &Standing,
) -> Result<(MutationStats, Check), Error> {
    let sampled = u32::try_from(results.len()).unwrap_or(u32::MAX);
    let counted = |o: &MutantOutcome| counts(*o);
    let equivalent = u32::try_from(
        results
            .iter()
            .filter(|(_, o)| *o == MutantOutcome::Equivalent)
            .count(),
    )
    .unwrap_or(u32::MAX);
    let compiled_iter = results.iter().filter(|(_, o)| counted(o));
    let compiled = u32::try_from(compiled_iter.clone().count()).unwrap_or(u32::MAX);
    let killed = u32::try_from(
        compiled_iter
            .clone()
            .filter(|(_, o)| *o == MutantOutcome::Killed)
            .count(),
    )
    .unwrap_or(u32::MAX);
    // The surviving mutants sorted (file, line, operator, function): the
    // record's survivors, and the refusal's words for each.
    let mut missed: Vec<&Mutant> = results
        .iter()
        .filter(|(_, o)| *o == MutantOutcome::Survived)
        .map(|(m, _)| m)
        .collect();
    missed.sort_by(|a, b| {
        (&a.file, a.line, &a.operator, &a.function).cmp(&(
            &b.file,
            b.line,
            &b.operator,
            &b.function,
        ))
    });
    let survivors: Vec<Survivor> = missed.iter().map(|m| Survivor::of(m)).collect();
    let count = |results: &[(Mutant, MutantOutcome)], f: &dyn Fn(MutantOutcome) -> bool| {
        u32::try_from(results.iter().filter(|(_, o)| f(*o)).count()).unwrap_or(u32::MAX)
    };
    // The bugs of `results` with the outcome `want` that the person ruled
    // out, with their reasons.
    let ruled = |results: &[(Mutant, MutantOutcome)], want: MutantOutcome| {
        let mut out: Vec<RuledOutBug> = results
            .iter()
            .filter(|(_, o)| *o == want)
            .filter_map(|(m, _)| {
                let ruling = rulings.get(&m.order_key())?;
                Some(RuledOutBug {
                    bug: Survivor::of(m),
                    reason: ruling.reason.clone().unwrap_or_default(),
                })
            })
            .collect();
        out.sort_by_key(|r| by_place(&r.bug));
        out
    };
    let ruled_out = count(results, &|o| o == MutantOutcome::RuledOut);
    let mut ruled_out_but_caught = ruled(results, MutantOutcome::Killed);
    for d in drawn_on {
        ruled_out_but_caught.extend(ruled(&d.results, MutantOutcome::Killed));
    }
    ruled_out_but_caught.sort_by_key(|r| by_place(&r.bug));
    let stats = MutationStats {
        sites,
        sampled,
        compiled,
        equivalent,
        killed,
        survivors,
        drawn_on: drawn_on
            .iter()
            .filter(|d| !d.results.is_empty())
            .map(|d| {
                let mut missed: Vec<Survivor> = d
                    .results
                    .iter()
                    .filter(|(_, o)| *o == MutantOutcome::Survived)
                    .map(|(m, _)| Survivor::of(m))
                    .collect();
                missed.sort_by_key(by_place);
                FunctionDrawn {
                    function: d.function.clone(),
                    places: d.places,
                    tried: count(&d.results, &|_| true),
                    equivalent: count(&d.results, &|o| o == MutantOutcome::Equivalent),
                    compiled: count(&d.results, &counts),
                    killed: count(&d.results, &|o| o == MutantOutcome::Killed),
                    missed,
                    ruled_out: ruled(&d.results, MutantOutcome::RuledOut),
                }
            })
            .collect(),
        ruled_out: ruled(results, MutantOutcome::RuledOut),
        // The caller asked the second reader first, and stops with an
        // error where it disagrees.
        nothing_to_plant: sites == 0,
        headers_read: true,
        ruled_out_but_caught,
        headers_left_out: Vec::new(),
        could_not_be_measured: None,
    };
    if sites == 0 {
        return Ok((
            stats,
            Check {
                name: "mutation".into(),
                passed: true,
                detail: "not measured: its C has no place a bug could be planted".into(),
            },
        ));
    }
    if compiled == 0 && ruled_out > 0 {
        return Ok((
            stats,
            Check {
                name: "mutation".into(),
                passed: false,
                detail: format!(
                    "no planted bug is left to count: {ruled_out} {} ruled out by you as changing \
                     nothing a test can see, and no other changed the code, so nothing shows that \
                     this test program can catch a bug ({}); take {} back, or ask for a stronger \
                     test program",
                    plural(ruled_out, "was", "were"),
                    tried_words(&Tried {
                        sites,
                        tried: sampled,
                        same: equivalent,
                        not_built: sampled.saturating_sub(equivalent).saturating_sub(ruled_out),
                        ruled_out,
                        counted: 0,
                    }),
                    plural(ruled_out, "it", "one")
                ),
            },
        ));
    }
    if compiled == 0 && equivalent > 0 {
        return Ok((
            stats,
            Check {
                name: "mutation".into(),
                passed: true,
                detail: format!(
                    "not measured: every planted bug tried compiled to the same code as the \
                     original, so no test could catch one ({sites} {} a bug could go, {sampled} \
                     tried)",
                    plural(sites, "place", "places")
                ),
            },
        ));
    }
    if compiled == 0 {
        return Err(Error::Invariant(format!(
            "mutation: {sites} site(s) but none of the {sampled} mutant(s) tried compiled — \
             a harness limitation (include paths?), not a driver failure"
        )));
    }
    let ratio_ok = if compiled >= RATIO_RULE_MIN_COMPILED {
        u64::from(killed) * 1000 >= u64::from(policy.min_kill_permille) * u64::from(compiled)
    } else {
        killed + 1 >= compiled
    };
    // A function the main draw left uncaught is covered when its own draw
    // caught one; otherwise it is refused, with how far the draw looked.
    let mut covered_after: Vec<&DrawnOn> = Vec::new();
    let mut unkilled_symbols: Vec<(String, Option<&DrawnOn>)> = Vec::new();
    for symbol in uncaught_functions(results, symbols) {
        let own = drawn_on.iter().find(|d| d.function == symbol);
        match own {
            Some(d) if d.results.iter().any(|(_, o)| *o == MutantOutcome::Killed) => {
                covered_after.push(d);
            }
            _ => unkilled_symbols.push((symbol, own)),
        }
    }
    let not_built = sampled
        .saturating_sub(compiled)
        .saturating_sub(equivalent)
        .saturating_sub(ruled_out);
    let mut detail = format!(
        "caught {killed} of {compiled} planted {}{} — {}",
        plural(compiled, "bug", "bugs"),
        ruled_out_words(ruled_out),
        tried_words(&Tried {
            sites,
            tried: sampled,
            same: equivalent,
            not_built,
            ruled_out,
            counted: compiled,
        })
    );
    detail.push_str(&rule_words(compiled, policy.min_kill_permille, ruled_out));
    for d in &covered_after {
        let own = count(&d.results, &|o| o == MutantOutcome::RuledOut);
        detail.push_str(&format!(
            "; caught one in {} after trying {} more of its places{}",
            safe_name(&d.function),
            d.results.len(),
            if own > 0 {
                format!(" ({own} of them ruled out by you)")
            } else {
                String::new()
            }
        ));
    }
    if !stats.ruled_out_but_caught.is_empty() {
        detail.push_str(&not_needed_words(&stats.ruled_out_but_caught));
    }
    if !unkilled_symbols.is_empty() {
        let named: Vec<String> = unkilled_symbols
            .iter()
            .map(|(symbol, own)| match own {
                Some(d) => format!("{} ({})", safe_name(symbol), looked_words(results, d)),
                None => safe_name(symbol),
            })
            .collect();
        detail.push_str(&format!(
            "; no planted bug was caught in: {}",
            named.join(", ")
        ));
    }
    let passed = ratio_ok && unkilled_symbols.is_empty();
    if !passed {
        // The uncovered functions' missed bugs first, their own draw's
        // with the main draw's, then the main draw's others.
        let uncovered = |m: &Mutant| unkilled_symbols.iter().any(|(s, _)| *s == m.function);
        let mut first: Vec<&Mutant> = missed.iter().copied().filter(|m| uncovered(m)).collect();
        first.extend(
            unkilled_symbols
                .iter()
                .filter_map(|(_, own)| *own)
                .flat_map(|d| d.results.iter())
                .filter(|(_, o)| *o == MutantOutcome::Survived)
                .map(|(m, _)| m),
        );
        first.sort_by(|a, b| {
            (&a.file, a.line, &a.operator, &a.function).cmp(&(
                &b.file,
                b.line,
                &b.operator,
                &b.function,
            ))
        });
        first.extend(missed.iter().copied().filter(|m| !uncovered(m)));
        if !first.is_empty() {
            detail.push_str(&missed_words(&first));
        }
    }
    Ok((
        stats,
        Check {
            name: "mutation".into(),
            passed,
            detail,
        },
    ))
}

/// What starts the list of missed bugs in a refusal's line. No other part of
/// the line can hold it: the names in it are identifier characters only.
const MISSED_LEAD: &str = "; missed: ";

/// A planted-bug check's stored line without its short list of missed bugs,
/// for a place that lists them all under it, from the stored bugs
/// ([`MutationStats::all_missed`]).
pub fn without_missed(detail: &str) -> &str {
    detail
        .split_once(MISSED_LEAD)
        .map_or(detail, |(before, _)| before)
}

/// `; 3 more were ruled out by you as changing nothing a test can see`;
/// nothing for none.
fn ruled_out_words(ruled_out: u32) -> String {
    if ruled_out == 0 {
        return String::new();
    }
    format!(
        "; {ruled_out} more {} ruled out by you as changing nothing a test can see",
        plural(ruled_out, "was", "were")
    )
}

/// `; you ruled out line 220 in f, but this test program catches it`, at
/// most [`MISSED_DESCRIBED`] named.
fn not_needed_words(caught: &[RuledOutBug]) -> String {
    let with_file = caught.iter().any(|r| r.bug.file != caught[0].bug.file);
    let mut named: Vec<String> = caught
        .iter()
        .take(MISSED_DESCRIBED)
        .map(|r| r.bug.place_words(with_file))
        .collect();
    let more = caught.len().saturating_sub(MISSED_DESCRIBED);
    if more > 0 {
        named.push(format!("{more} more"));
    }
    format!(
        "; you ruled out {}, but this test program catches {}",
        named.join(", "),
        if caught.len() == 1 { "it" } else { "them" }
    )
}

/// What a refusal says of the planted bugs its test program missed (`missed`
/// sorted by file and line), each where it was and what it changed, at
/// most [`MISSED_DESCRIBED`], then how many more: `; missed: line 214 in f:
/// the number 8 made 9; line 100 in g: `<` made `<=``. The file is named
/// when the bugs sit in more than one, or in a header.
fn missed_words(missed: &[&Mutant]) -> String {
    let with_file = missed
        .iter()
        .any(|m| m.file != missed[0].file || !m.file.ends_with(".c"));
    let named: Vec<String> = missed
        .iter()
        .take(MISSED_DESCRIBED)
        .map(|m| format!("{}: {}", m.place_words(with_file), m.change_words()))
        .collect();
    let mut words = format!("{MISSED_LEAD}{}", named.join("; "));
    let more = missed.len().saturating_sub(MISSED_DESCRIBED);
    if more > 0 {
        words.push_str(&format!("; and {more} more"));
    }
    words
}

/// A function's name as a line shows it: its identifier characters only,
/// at most 64.
fn safe_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect()
}

/// How far the draw looked in a function still not covered, its main
/// draw's tries and its own (`own`) together: `all 5 of its places tried:
/// 2 compiled to the same code as the original, 3 missed`, or `12 of its
/// 40 places tried: …` when the budget stopped it.
fn looked_words(results: &[(Mutant, MutantOutcome)], own: &DrawnOn) -> String {
    let tried: Vec<MutantOutcome> = results
        .iter()
        .filter(|(m, _)| m.function == own.function)
        .chain(own.results.iter())
        .map(|(_, o)| *o)
        .collect();
    let n = |want: MutantOutcome| u32::try_from(tried.iter().filter(|o| **o == want).count());
    let (same, not_built, ruled_out, missed) = (
        n(MutantOutcome::Equivalent).unwrap_or(u32::MAX),
        n(MutantOutcome::NotCompiled).unwrap_or(u32::MAX),
        n(MutantOutcome::RuledOut).unwrap_or(u32::MAX),
        n(MutantOutcome::Survived).unwrap_or(u32::MAX),
    );
    let count = u32::try_from(tried.len()).unwrap_or(u32::MAX);
    let how_many = if count >= own.places {
        format!("all {} of its", own.places)
    } else {
        format!("{count} of its {}", own.places)
    };
    let mut parts = Vec::new();
    if same > 0 {
        parts.push(format!("{same} compiled to the same code as the original"));
    }
    if not_built > 0 {
        parts.push(format!("{not_built} did not build"));
    }
    if ruled_out > 0 {
        parts.push(format!("{ruled_out} ruled out by you"));
    }
    parts.push(format!("{missed} missed"));
    format!(
        "{how_many} {} tried: {}",
        plural(own.places, "place", "places"),
        parts.join(", ")
    )
}

/// `one` for 1, else `many`.
fn plural(n: u32, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 {
        one
    } else {
        many
    }
}

/// The figures [`tried_words`] says.
struct Tried {
    /// The places a bug could go.
    sites: u32,
    /// The planted bugs tried.
    tried: u32,
    /// Of those, the ones that compiled to the original's code.
    same: u32,
    /// Of those, the ones that did not build.
    not_built: u32,
    /// Of those, the ones missed and ruled out by the person.
    ruled_out: u32,
    /// Of those, the ones that counted.
    counted: u32,
}

/// How the counted planted bugs were come to, in words a person follows:
/// `181 places a bug could go, 96 tried: 88 compiled to the same code as
/// the original (thrown out), 2 did not build, 6 counted`.
fn tried_words(t: &Tried) -> String {
    let places = format!(
        "{} {} a bug could go",
        t.sites,
        plural(t.sites, "place", "places")
    );
    if t.same == 0 && t.not_built == 0 && t.ruled_out == 0 {
        return format!("{places}, {} tried, all counted", t.tried);
    }
    let mut parts = Vec::new();
    if t.same > 0 {
        parts.push(format!(
            "{} compiled to the same code as the original (thrown out)",
            t.same
        ));
    }
    if t.not_built > 0 {
        parts.push(format!("{} did not build", t.not_built));
    }
    if t.ruled_out > 0 {
        parts.push(format!("{} ruled out by you", t.ruled_out));
    }
    parts.push(format!("{} counted", t.counted));
    format!("{places}, {} tried: {}", t.tried, parts.join(", "))
}

/// What the rule asks of `counted` planted bugs: `; the rule asks at least
/// 15 (600 in 1000)`, or below [`RATIO_RULE_MIN_COMPILED`] `; the rule asks
/// at least 5 (all but one, as fewer than 10 counted)`; with `ruled_out`
/// ones, that they are not in that count.
fn rule_words(counted: u32, permille: u32, ruled_out: u32) -> String {
    let left_out = if ruled_out > 0 {
        format!(", without the {ruled_out} you ruled out")
    } else {
        String::new()
    };
    if counted >= RATIO_RULE_MIN_COMPILED {
        let need = (u64::from(permille) * u64::from(counted)).div_ceil(1000);
        format!("; the rule asks at least {need} ({permille} in 1000{left_out})")
    } else {
        format!(
            "; the rule asks at least {} (all but one, as fewer than \
             {RATIO_RULE_MIN_COMPILED} counted{left_out})",
            counted.saturating_sub(1)
        )
    }
}

/// What a validation was bound to — digests, never timestamps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverValidationInputs {
    /// File-set hash of the unit files + include closure (as in verdicts).
    pub unit_source: String,
    /// Hash of the validated `driver.c`.
    pub driver: String,
    /// Toolchain + sandbox + cflags identity strings.
    pub toolchain: Vec<String>,
    /// The pieces the unit calls, transitively, as validation linked them:
    /// always their C (validation holds the driver to the original C
    /// program); absent for a unit that calls none
    /// (docs/BEYOND-LEAVES-DESIGN.md §4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<crate::deps::Dependency>,
}

/// `units/<id>/driver-validation.json` (and `validation.json` per driver
/// attempt): the C-vs-C self-validation of a generated driver. The same
/// shape is `driver-measure.json`, the newest measure of the driver in
/// place, green or red: its inputs say whether it still describes the
/// unit's C and driver ([`DriverValidation::is_fresh`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverValidation {
    /// Always [`DRIVER_VALIDATION_SCHEMA_NAME`].
    pub schema: String,
    /// Schema version.
    pub schema_version: u64,
    /// Unit id.
    pub unit: String,
    /// True iff every check passed.
    pub green: bool,
    /// What was validated.
    pub inputs: DriverValidationInputs,
    /// The effective policy the driver was held to.
    pub policy: DriverPolicy,
    /// Checks in run order: `driver-build`, `driver-shape`, `symbols-called`,
    /// `determinism`, `opt-levels`, `sanitizers`, `mutation` (a run stops at
    /// the first failure of the first three).
    pub checks: Vec<Check>,
    /// Mutation statistics, when the mutation check ran.
    pub mutation: Option<MutationStats>,
}

/// Where the test program of `unit` is, as the plan or the ledger names it,
/// when a person wrote it: beside one the harness wrote is its record, or at
/// least the tries at it ([`crate::test_program::record_gone`]). `None` for
/// the harness's own, and when there is none.
pub fn written_by_hand(ledger: &crate::ledger::Ledger, unit: &crate::Unit) -> Option<String> {
    let place = ledger.driver_path(&unit.id);
    let shown = |path: &Path| {
        let path = path.strip_prefix(ledger.root()).unwrap_or(path);
        path.display().to_string()
    };
    match unit.oracle_param_str("driver") {
        Some(configured) if ledger.root().join(configured) != place => Some(configured.to_string()),
        _ => (place.exists() && !crate::test_program::the_harness_wrote_it(ledger, &unit.id))
            .then(|| shown(&place)),
    }
}

impl DriverValidation {
    /// Build a record; `green` is derived (non-empty, all passed).
    pub fn new(
        unit: impl Into<String>,
        inputs: DriverValidationInputs,
        policy: DriverPolicy,
        checks: Vec<Check>,
        mutation: Option<MutationStats>,
    ) -> DriverValidation {
        let green = !checks.is_empty() && checks.iter().all(|c| c.passed);
        DriverValidation {
            schema: DRIVER_VALIDATION_SCHEMA_NAME.to_string(),
            schema_version: DRIVER_VALIDATION_SCHEMA_VERSION,
            unit: unit.into(),
            green,
            inputs,
            policy,
            checks,
            mutation,
        }
    }

    /// Whether this record, green or red, is bound to exactly these digests:
    /// the unit's source, its driver and the pieces it calls (`None` when
    /// they cannot be computed today — then never fresh). `under`
    /// ([`crate::grants::CheckedUnder::of`]) says which later rules the
    /// record must also have been made under: the unit's streams made in
    /// memory ([`Self::made_streams_in_memory`]), its signals looked at
    /// ([`Self::looked_at_signals`]); with neither, the answer is what it
    /// always was. Whether a test program counts is
    /// [`crate::test_program::check`]'s to say, which asks this first.
    pub fn is_fresh(
        &self,
        unit_source: &str,
        driver: &str,
        dependencies: Option<&[crate::deps::Dependency]>,
        under: crate::grants::CheckedUnder,
    ) -> bool {
        (!under.streams || self.made_streams_in_memory())
            && (!under.signals || self.looked_at_signals())
            && self.inputs.unit_source == unit_source
            && self.inputs.driver == driver
            && dependencies == Some(self.inputs.dependencies.as_slice())
    }

    /// Atomic pretty-JSON write (trailing newline).
    pub fn store(&self, path: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize driver validation: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(path, text.as_bytes())
    }

    /// Load, refusing a foreign or newer schema.
    pub fn load(path: &Path) -> Result<DriverValidation, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        let v: DriverValidation =
            serde_json::from_str(&text).map_err(|e| Error::parse(path, e.to_string()))?;
        if v.schema != DRIVER_VALIDATION_SCHEMA_NAME {
            return Err(Error::parse(path, "not a ruharness-driver-validation file"));
        }
        if v.schema_version > DRIVER_VALIDATION_SCHEMA_VERSION {
            return Err(Error::SchemaTooNew {
                path: path.into(),
                found: v.schema_version,
                supported: DRIVER_VALIDATION_SCHEMA_VERSION,
            });
        }
        Ok(v)
    }

    /// Whether this validation also compared the files the test program's
    /// runs left in their own folder ([`OBSERVABLE_FILES_TOOLCHAIN_ENTRY`]
    /// recorded): true for a file unit's validation made from 2026-11-29 on,
    /// false for every other one — an older file unit's record included,
    /// which stays valid but never looked at files.
    pub fn looked_at_files(&self) -> bool {
        self.inputs
            .toolchain
            .iter()
            .any(|t| t == OBSERVABLE_FILES_TOOLCHAIN_ENTRY)
    }

    /// Whether this validation's planted bugs were measured the old way,
    /// before 2026-12-19: the planted-bug check ran, and the record lacks
    /// [`PLANTED_IN_IF_CODE_TOOLCHAIN_ENTRY`] (24 drawn whatever was
    /// thrown out, nothing planted in `#if` code). False when the check
    /// never ran.
    pub fn measured_the_old_way(&self) -> bool {
        self.mutation.is_some()
            && !self
                .inputs
                .toolchain
                .iter()
                .any(|t| t == PLANTED_IN_IF_CODE_TOOLCHAIN_ENTRY)
    }

    /// Whether this validation was made under the stream allowance
    /// ([`STREAMS_IN_MEMORY_TOOLCHAIN_ENTRY`] recorded): its test program
    /// made the unit's streams in memory. False for every validation made
    /// before 2026-12-10 and for every unit without the allowance.
    pub fn made_streams_in_memory(&self) -> bool {
        self.inputs
            .toolchain
            .iter()
            .any(|t| t == STREAMS_IN_MEMORY_TOOLCHAIN_ENTRY)
    }

    /// Whether the test program of this validation looked at what the unit
    /// did with signals ([`SIGNALS_TOOLCHAIN_ENTRY`] recorded): false for
    /// every one made before the person allowed the unit to handle them.
    pub fn looked_at_signals(&self) -> bool {
        self.inputs
            .toolchain
            .iter()
            .any(|t| t == SIGNALS_TOOLCHAIN_ENTRY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn under(streams: bool) -> crate::grants::CheckedUnder {
        crate::grants::CheckedUnder {
            streams,
            signals: false,
        }
    }

    #[test]
    fn a_validation_says_whether_it_looked_at_files() {
        let record = |toolchain: &[&str]| {
            DriverValidation::new(
                "u",
                DriverValidationInputs {
                    unit_source: "s".into(),
                    driver: "d".into(),
                    toolchain: toolchain.iter().map(|t| (*t).to_string()).collect(),
                    dependencies: Vec::new(),
                },
                POLICY,
                Vec::new(),
                None,
            )
        };
        assert!(record(&["cc 1", OBSERVABLE_FILES_TOOLCHAIN_ENTRY]).looked_at_files());
        assert!(!record(&["cc 1", "observable: stdout+stderr"]).looked_at_files());
        assert!(!record(&[]).looked_at_files());
        assert!(
            !record(&["observable: stdout+stderr+files+more"]).looked_at_files(),
            "the entry itself, not a prefix"
        );
    }

    /// A validation made before the person allowed the unit to handle signals
    /// is out of date once they have, and changes in nothing for any other.
    #[test]
    fn a_validation_that_looked_at_no_signal_is_not_fresh_after_the_yes() {
        let record = |entries: &[&str]| {
            DriverValidation::new(
                "u",
                DriverValidationInputs {
                    unit_source: "s".into(),
                    driver: "d".into(),
                    toolchain: entries.iter().map(|t| (*t).to_string()).collect(),
                    dependencies: Vec::new(),
                },
                POLICY,
                vec![Check {
                    name: "mutation".into(),
                    passed: true,
                    detail: String::new(),
                }],
                None,
            )
        };
        let old = record(&["cc 1"]);
        let new = record(&["cc 1", SIGNALS_TOOLCHAIN_ENTRY]);
        assert!(!old.looked_at_signals() && new.looked_at_signals());
        let yes = crate::grants::CheckedUnder {
            streams: false,
            signals: true,
        };
        assert!(!old.is_fresh("s", "d", Some(&[]), yes));
        assert!(!old.is_fresh("s", "d", Some(&[]), yes));
        assert!(new.is_fresh("s", "d", Some(&[]), yes));
        assert!(old.is_fresh("s", "d", Some(&[]), under(false)));
        assert!(new.is_fresh("s", "d", Some(&[]), under(false)));
    }

    /// A validation made before the stream allowance is not fresh for a
    /// unit that has it today, and changes in nothing for any other unit.
    #[test]
    fn a_stream_units_validation_without_the_entry_is_not_fresh() {
        let record = |toolchain: &[&str]| {
            DriverValidation::new(
                "u",
                DriverValidationInputs {
                    unit_source: "s".into(),
                    driver: "d".into(),
                    toolchain: toolchain.iter().map(|t| (*t).to_string()).collect(),
                    dependencies: Vec::new(),
                },
                POLICY,
                vec![Check {
                    name: "mutation".into(),
                    passed: true,
                    detail: String::new(),
                }],
                None,
            )
        };
        let old = record(&["cc 1", "observable: stdout+stderr"]);
        let new = record(&[
            "cc 1",
            "observable: stdout+stderr",
            STREAMS_IN_MEMORY_TOOLCHAIN_ENTRY,
        ]);
        assert!(!old.made_streams_in_memory());
        assert!(new.made_streams_in_memory());
        assert!(
            !new.looked_at_files(),
            "a stream unit's runs leave no files"
        );
        // Without the allowance: as before, entry or not.
        assert!(old.is_fresh("s", "d", Some(&[]), under(false)));
        assert!(new.is_fresh("s", "d", Some(&[]), under(false)));
        // With it: only the record made under it.
        assert!(!old.is_fresh("s", "d", Some(&[]), under(true)));
        assert!(new.is_fresh("s", "d", Some(&[]), under(true)));
        // The digests still bind.
        assert!(!new.is_fresh("s2", "d", Some(&[]), under(true)));
        assert!(!new.is_fresh("s", "d", None, under(true)));
    }

    /// A record measured before 2026-12-19 says so, and stays exactly as
    /// fresh as it was: the entry never binds.
    #[test]
    fn a_record_measured_the_old_way_says_so_and_stays_fresh() {
        let stats = MutationStats {
            sites: 6,
            sampled: 24,
            compiled: 6,
            equivalent: 18,
            killed: 5,
            survivors: Vec::new(),
            ..MutationStats::default()
        };
        let record = |toolchain: &[&str], mutation: Option<MutationStats>| {
            DriverValidation::new(
                "u",
                DriverValidationInputs {
                    unit_source: "s".into(),
                    driver: "d".into(),
                    toolchain: toolchain.iter().map(|t| (*t).to_string()).collect(),
                    dependencies: Vec::new(),
                },
                POLICY,
                vec![Check {
                    name: "mutation".into(),
                    passed: true,
                    detail: String::new(),
                }],
                mutation,
            )
        };
        let old = record(&["cc 1", "observable: stdout+stderr"], Some(stats.clone()));
        let new = record(
            &[
                "cc 1",
                PLANTED_IN_IF_CODE_TOOLCHAIN_ENTRY,
                "observable: stdout+stderr",
            ],
            Some(stats),
        );
        assert!(old.measured_the_old_way());
        assert!(!new.measured_the_old_way());
        assert!(!record(&["cc 1"], None).measured_the_old_way());
        for streams in [false, true] {
            assert_eq!(
                old.is_fresh("s", "d", Some(&[]), under(streams)),
                new.is_fresh("s", "d", Some(&[]), under(streams))
            );
        }
        assert!(old.is_fresh("s", "d", Some(&[]), under(false)));
    }

    fn m(function: &str, start: usize, op: &str) -> Mutant {
        Mutant {
            file: "src/a.c".into(),
            start,
            end: start + 1,
            replacement: "-".into(),
            operator: op.into(),
            line: 1,
            function: function.into(),
            was: "+".into(),
        }
    }

    const POLICY: DriverPolicy = DriverPolicy {
        max_mutants: 24,
        min_kill_permille: 600,
    };

    #[test]
    fn sampling_is_stratified_deterministic_and_bounded() {
        let mut all: Vec<Mutant> = (0..40).map(|i| m("big", i, "arith")).collect();
        all.extend((100..103).map(|i| m("small", i, "arith")));
        let symbols = vec!["big".to_string(), "small".to_string()];
        let s1 = sample_mutants(&all, &symbols, 16);
        let mut rev = all.clone();
        rev.reverse();
        let s2 = sample_mutants(&rev, &symbols, 16);
        assert_eq!(s1, s2, "order of discovery must not matter");
        assert_eq!(s1.len(), 16);
        assert_eq!(s1.iter().filter(|m| m.function == "small").count(), 3);
        // One exported symbol must not starve its static helpers.
        let mut one: Vec<Mutant> = (0..40).map(|i| m("api", i, "arith")).collect();
        one.extend((100..140).map(|i| m("helper", i, "arith")));
        let s3 = sample_mutants(&one, &["api".to_string()], 24);
        assert_eq!(s3.len(), 24);
        assert!(
            s3.iter().filter(|m| m.function == "helper").count() >= 6,
            "{s3:?}"
        );
        assert!(sample_mutants(&all, &symbols, 0).is_empty());
    }

    #[test]
    fn apply_replaces_span() {
        let mutant = Mutant {
            file: "f.c".into(),
            start: 2,
            end: 3,
            replacement: "-".into(),
            operator: "arith".into(),
            line: 1,
            function: "f".into(),
            was: "+".into(),
        };
        assert_eq!(mutant.apply(b"a + b").unwrap(), b"a - b");
        assert!(Mutant { end: 99, ..mutant }.apply(b"x").is_none());
    }

    /// No decision of the person.
    fn none() -> Standing {
        Standing::new()
    }

    /// The person's decisions that rule out these bugs, each for `reason`.
    fn ruled_out(bugs: &[&Mutant], reason: &str) -> Standing {
        bugs.iter()
            .map(|bug| {
                let stored = Survivor::of(bug);
                let ruling = crate::ruled_out::Ruling {
                    key: stored.key.clone(),
                    file: stored.file,
                    line: stored.line,
                    function: stored.function,
                    operator: stored.operator,
                    was: stored.was,
                    replacement: stored.replacement,
                    source: "blake3:s".into(),
                    action: crate::ruled_out::Action::RuleOut,
                    reason: Some(reason.into()),
                    on: "2026-12-21".into(),
                };
                (stored.key, ruling)
            })
            .collect()
    }

    fn results(
        killed: usize,
        survived: usize,
        not_compiled: usize,
    ) -> Vec<(Mutant, MutantOutcome)> {
        let mut out = Vec::new();
        for i in 0..killed {
            out.push((m("f", i, "arith"), MutantOutcome::Killed));
        }
        for i in 0..survived {
            out.push((m("f", 100 + i, "relational"), MutantOutcome::Survived));
        }
        for i in 0..not_compiled {
            out.push((m("f", 200 + i, "cast-delete"), MutantOutcome::NotCompiled));
        }
        out
    }

    #[test]
    fn gate_ratio_rule_and_small_n_rule() {
        let sym = vec!["f".to_string()];
        let (_, c) = evaluate_mutation(30, &results(6, 4, 3), &[], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed, "6/10 meets 0.6: {}", c.detail);
        let (_, c) = evaluate_mutation(30, &results(5, 5, 0), &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed, "5/10 < 0.6");
        let (_, c) = evaluate_mutation(3, &results(2, 1, 0), &[], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed, "small n tolerates one equivalent mutant");
        let (_, c) = evaluate_mutation(3, &results(1, 2, 0), &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed);
    }

    #[test]
    fn gate_requires_a_kill_per_symbol_with_two_or_more_mutants() {
        let sym = vec!["f".to_string(), "g".to_string()];
        let mut r = results(12, 0, 0);
        r.push((m("g", 300, "arith"), MutantOutcome::Survived));
        r.push((m("g", 301, "arith"), MutantOutcome::Survived));
        let (stats, c) = evaluate_mutation(40, &r, &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed, "{}", c.detail);
        assert!(
            c.detail
                .contains("; no planted bug was caught in: g; missed: line 1 in g: "),
            "{}",
            c.detail
        );
        assert_eq!(stats.survivors.len(), 2);
    }

    #[test]
    fn tce_equivalent_mutants_are_discarded_not_counted() {
        let sym = vec!["f".to_string()];
        // 2 killed + 2 equivalent: small-n rule over the 2 counted mutants.
        let mut r = results(2, 0, 0);
        r.push((m("f", 400, "signedness"), MutantOutcome::Equivalent));
        r.push((m("f", 401, "cast-delete"), MutantOutcome::Equivalent));
        let (stats, c) = evaluate_mutation(4, &r, &[], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed, "{}", c.detail);
        assert_eq!((stats.compiled, stats.equivalent, stats.killed), (2, 2, 2));
        assert!(stats.survivors.is_empty());
        // All compiled mutants equivalent: not measured, not a harness error.
        let all_eq = vec![(m("f", 1, "arith"), MutantOutcome::Equivalent)];
        let (_, c) = evaluate_mutation(1, &all_eq, &[], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed, "{}", c.detail);
        assert_eq!(
            c.detail,
            "not measured: every planted bug tried compiled to the same code as the original, \
             so no test could catch one (1 place a bug could go, 1 tried)"
        );
    }

    /// A planted bug `op` at `line` of `file`, in `function`: `was` made
    /// `to`.
    fn planted(file: &str, line: u32, function: &str, op: &str, was: &str, to: &str) -> Mutant {
        Mutant {
            file: file.into(),
            start: line as usize * 10,
            end: line as usize * 10 + was.len(),
            replacement: to.into(),
            operator: op.into(),
            line,
            function: function.into(),
            was: was.into(),
        }
    }

    /// Each operator class says what it changed, in words a writer can aim
    /// at; anything the class cannot hold falls back to the class alone.
    #[test]
    fn a_planted_bug_says_what_it_changed() {
        let words =
            |op: &str, was: &str, to: &str| planted("src/a.c", 1, "f", op, was, to).change_words();
        assert_eq!(words("relational", "<", "<="), "`<` made `<=`");
        assert_eq!(words("arith", "+", "-"), "`+` made `-`");
        assert_eq!(words("literal", "8", "9"), "the number 8 made 9");
        assert_eq!(
            words("literal-zero", "0x1F", "0x0"),
            "the number 0x1F made 0x0"
        );
        assert_eq!(
            words("table-element", "128", "127"),
            "the table entry 128 made 127"
        );
        assert_eq!(
            words("cast-delete", "(const unsigned char *)", " "),
            "the cast `(const unsigned char *)` removed"
        );
        assert_eq!(words("not-delete", "!", ""), "a `!` removed");
        assert_eq!(
            words("signedness", "unsigned", "signed"),
            "`unsigned` made `signed`"
        );
        assert_eq!(
            words("string-literal", "z", "a"),
            "a string's first character `z` made `a`"
        );
        // What the class cannot hold never shows: the class alone.
        assert_eq!(words("cast-delete", "(T)/*`x`*/", " "), "a cast removed");
        assert_eq!(
            words("relational", "<\u{1b}", "<="),
            "a planted bug of the kind relational"
        );
        assert_eq!(
            words("literal", "", "1"),
            "a planted bug of the kind literal"
        );
        let m = planted("src/a.c", 214, "ZSTD_x\u{1b}", "literal", "8", "9");
        assert_eq!(m.place_words(false), "line 214 in ZSTD_x");
        assert_eq!(m.place_words(true), "src/a.c line 214 in ZSTD_x");
        assert_eq!(
            planted("src/a.c", 3, "", "table-element", "1", "254").place_words(false),
            "line 3 at file scope"
        );
    }

    /// The refusal's line names each missed bug, where it was and what it
    /// changed (the zstd run of 2026-12-19: "a `<` made `<=` that reads one
    /// more entry"), the file only when there are several, at most eight
    /// then how many more; a test program that passes is not given the list.
    #[test]
    fn a_refusal_says_what_each_missed_bug_was() {
        let sym = vec!["f".to_string(), "g".to_string()];
        let mut r = results(2, 0, 0);
        r.push((
            planted("src/a.c", 214, "f", "literal", "8", "9"),
            MutantOutcome::Survived,
        ));
        r.push((
            planted("src/a.c", 100, "g", "relational", "<", "<="),
            MutantOutcome::Survived,
        ));
        let (_, c) = evaluate_mutation(40, &r, &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed);
        assert!(
            c.detail.ends_with(
                "; missed: line 100 in g: `<` made `<=`; line 214 in f: the number 8 made 9"
            ),
            "{}",
            c.detail
        );
        // Two files: each named.
        let mut two = results(1, 0, 0);
        two.push((
            planted("src/b.c", 7, "g", "arith", "*", "/"),
            MutantOutcome::Survived,
        ));
        two.push((
            planted("src/a.c", 9, "f", "not-delete", "!", ""),
            MutantOutcome::Survived,
        ));
        let (_, c) = evaluate_mutation(40, &two, &[], &sym, &POLICY, &none()).unwrap();
        assert!(
            c.detail.ends_with(
                "; missed: src/a.c line 9 in f: a `!` removed; src/b.c line 7 in g: `*` made `/`"
            ),
            "{}",
            c.detail
        );
        // Ten missed: eight said, then how many more.
        let mut many = results(1, 0, 0);
        for line in 1..=10 {
            many.push((
                planted("src/a.c", line, "f", "literal", "1", "2"),
                MutantOutcome::Survived,
            ));
        }
        let (_, c) = evaluate_mutation(40, &many, &[], &sym, &POLICY, &none()).unwrap();
        assert_eq!(c.detail.matches(": the number 1 made 2").count(), 8);
        assert!(c.detail.ends_with("; and 2 more"), "{}", c.detail);
        // A pass: no list.
        let mut pass = results(9, 0, 0);
        pass.push((
            planted("src/a.c", 5, "f", "literal", "8", "9"),
            MutantOutcome::Survived,
        ));
        let (_, c) = evaluate_mutation(40, &pass, &[], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed, "{}", c.detail);
        assert!(!c.detail.contains("missed"), "{}", c.detail);
    }

    #[test]
    fn zero_sites_passes_flagged_and_zero_compiled_is_harness_error() {
        let (stats, c) = evaluate_mutation(0, &[], &[], &[], &POLICY, &none()).unwrap();
        assert!(c.passed && stats.nothing_to_plant);
        assert_eq!(
            c.detail,
            "not measured: its C has no place a bug could be planted"
        );
        assert!(evaluate_mutation(5, &results(0, 0, 5), &[], &[], &POLICY, &none()).is_err());
        // A record with places says nothing new, so it reads as it did.
        let (stats, _) =
            evaluate_mutation(181, &results(4, 2, 2), &[], &[], &POLICY, &none()).unwrap();
        let text = serde_json::to_string(&stats).unwrap();
        assert!(!text.contains("nothing_to_plant"), "{text}");
    }

    /// The run of 2026-12-21: no place in cover.c, and the test program
    /// passed. Code the place-finder missed is a fault of the tool, said
    /// with the file; what holds nothing, or is left out by this build, is
    /// not.
    #[test]
    fn code_with_places_the_finder_missed_is_a_fault_of_the_tool() {
        let c = b"int f(int x) {\n  x = x + 1;\n  if (x == 2)\n    x = 3;\n  return x;\n}\n";
        let places = |lines: &[u32]| lines.iter().copied().collect();
        let all = |_| true;
        let words = unread_code("src/a.c", c, &places(&[]), all).unwrap();
        assert!(
            words.starts_with(
                "the harness could not read src/a.c: it found a place to plant a bug on 0 of the \
                 3 lines of its code that hold one (line 2 has one it missed); this is a fault of \
                 the harness"
            ),
            "{words}"
        );
        assert!(unread_code("a.c", c, &places(&[3]), all).is_some());
        assert_eq!(unread_code("a.c", c, &places(&[2, 4]), all), None);
        // Found only where the build compiles nothing: still not read.
        assert!(unread_code("a.c", c, &places(&[2, 3]), |l| l == 4).is_some());
        assert_eq!(unread_code("a.c", c, &places(&[]), |l| l > 4), None);
        let nothing = b"int f(int x) { return x; }\nint t = 4;\n";
        assert_eq!(unread_code("a.c", nothing, &places(&[]), all), None);
    }

    /// The zstd run of 2026-12-19: u-zstd_preSplit was judged on 6 of 181
    /// places. The line says how many places, how many tried, how many made
    /// no difference, how many counted and were caught, and what the rule
    /// asks, in words.
    #[test]
    fn the_line_says_places_tried_thrown_out_counted_caught_and_the_rule() {
        let sym = vec!["f".to_string()];
        let mut r = results(4, 2, 2);
        for i in 0..16 {
            r.push((m("f", 500 + i, "cast-delete"), MutantOutcome::Equivalent));
        }
        let (stats, c) = evaluate_mutation(181, &r, &[], &sym, &POLICY, &none()).unwrap();
        assert_eq!(
            (stats.sampled, stats.compiled, stats.equivalent),
            (24, 6, 16)
        );
        assert!(!c.passed);
        assert_eq!(
            c.detail,
            "caught 4 of 6 planted bugs — 181 places a bug could go, 24 tried: 16 compiled to \
             the same code as the original (thrown out), 2 did not build, 6 counted; the rule \
             asks at least 5 (all but one, as fewer than 10 counted); missed: line 1 in f: `+` \
             made `-`; line 1 in f: `+` made `-`"
        );
        let (_, c) =
            evaluate_mutation(30, &results(15, 9, 0), &[], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed);
        assert_eq!(
            c.detail,
            "caught 15 of 24 planted bugs — 30 places a bug could go, 24 tried, all counted; \
             the rule asks at least 15 (600 in 1000)"
        );
        let (_, c) =
            evaluate_mutation(30, &results(13, 10, 0), &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed, "13 of 23 is under 600 in 1000: {}", c.detail);
        assert!(
            c.detail
                .contains("the rule asks at least 14 (600 in 1000); missed: "),
            "{}",
            c.detail
        );
    }

    /// The first round of the draw is the sample there always was; later
    /// rounds take what is left, never twice, in the same deterministic way;
    /// the budget bounds the whole.
    #[test]
    fn the_draw_starts_with_the_old_sample_and_goes_on_without_repeats() {
        let mut all: Vec<Mutant> = (0..60).map(|i| m("big", i, "arith")).collect();
        all.extend((100..110).map(|i| m("small", i, "arith")));
        let symbols = vec!["big".to_string(), "small".to_string()];
        let order = draw_order(&all, &symbols, 24, 1000);
        assert_eq!(order.len(), 70);
        assert_eq!(order[..24], sample_mutants(&all, &symbols, 24)[..]);
        let keys: std::collections::BTreeSet<String> =
            order.iter().map(Mutant::order_key).collect();
        assert_eq!(keys.len(), 70, "no mutant drawn twice");
        // The second round is stratified too: `small` gets its share again.
        assert!(order[24..48].iter().any(|m| m.function == "small"));
        let mut rev = all.clone();
        rev.reverse();
        assert_eq!(draw_order(&rev, &symbols, 24, 1000), order);
        assert_eq!(draw_order(&all, &symbols, 24, 30), order[..30]);
        assert!(draw_order(&all, &symbols, 24, 0).is_empty());
    }

    /// The zstd run of 2026-12-19, u-fse_compress: 20 of 24 caught, the
    /// two bugs drawn in the wrapper `w` (FSE_writeNCount) cannot be caught.
    fn wrapper_main_draw() -> Vec<(Mutant, MutantOutcome)> {
        let mut r = results(20, 0, 0);
        r.push((
            planted("src/a.c", 10, "f", "arith", "+", "-"),
            MutantOutcome::Survived,
        ));
        r.push((
            planted("src/a.c", 11, "f", "arith", "+", "-"),
            MutantOutcome::Survived,
        ));
        r.push((
            planted("src/a.c", 336, "w", "relational", "<", "<="),
            MutantOutcome::Survived,
        ));
        r.push((
            planted("src/a.c", 339, "w", "literal", "1", "2"),
            MutantOutcome::Survived,
        ));
        r
    }

    /// The functions the rule would refuse after the main draw: two or
    /// more counted in their own body, none caught; thrown-out and unbuilt
    /// bugs do not count, a symbol with one counted is not named.
    #[test]
    fn the_functions_to_draw_on_are_those_with_two_counted_and_none_caught() {
        let sym = vec!["f".to_string(), "w".to_string(), "g".to_string()];
        assert_eq!(uncaught_functions(&wrapper_main_draw(), &sym), ["w"]);
        let mut r = results(3, 0, 0);
        r.push((m("w", 50, "arith"), MutantOutcome::Survived));
        r.push((m("w", 51, "arith"), MutantOutcome::Equivalent));
        r.push((m("w", 52, "arith"), MutantOutcome::NotCompiled));
        r.push((m("g", 60, "arith"), MutantOutcome::Survived));
        r.push((m("g", 61, "arith"), MutantOutcome::Killed));
        assert!(uncaught_functions(&r, &sym).is_empty());
        r.push((m("w", 53, "arith"), MutantOutcome::Survived));
        assert_eq!(uncaught_functions(&r, &sym), ["w"]);
    }

    /// Drawing on in the wrapper catches one: it passes, the line says so
    /// in one clause, the counts stay the main draw's and the extra tries
    /// are recorded apart.
    #[test]
    fn a_function_caught_by_drawing_on_passes_and_its_tries_are_kept_apart() {
        let sym = vec!["f".to_string(), "w".to_string()];
        let main = wrapper_main_draw();
        let (before, c) = evaluate_mutation(695, &main, &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed, "{}", c.detail);
        let drawn = DrawnOn {
            function: "w".into(),
            places: 9,
            results: vec![
                (m("w", 70, "arith"), MutantOutcome::Equivalent),
                (m("w", 71, "arith"), MutantOutcome::Survived),
                (m("w", 72, "arith"), MutantOutcome::Killed),
            ],
        };
        let (stats, c) = evaluate_mutation(695, &main, &[drawn], &sym, &POLICY, &none()).unwrap();
        assert!(c.passed, "{}", c.detail);
        assert_eq!(
            c.detail,
            "caught 20 of 24 planted bugs — 695 places a bug could go, 24 tried, all counted; \
             the rule asks at least 15 (600 in 1000); caught one in w after trying 3 more of \
             its places"
        );
        assert_eq!(
            stats.drawn_on,
            [FunctionDrawn {
                function: "w".into(),
                places: 9,
                tried: 3,
                equivalent: 1,
                compiled: 2,
                killed: 1,
                missed: vec![Survivor::of(&m("w", 71, "arith"))],
                ruled_out: Vec::new(),
            }]
        );
        assert_eq!(
            MutationStats {
                drawn_on: Vec::new(),
                ..stats
            },
            before,
            "every other count is the main draw's"
        );
    }

    /// Every place of the wrapper tried and none caught: still refused,
    /// the line says how far the draw looked, and the wrapper's missed
    /// bugs, its own draw's among them, are named first.
    #[test]
    fn a_function_whose_every_place_was_tried_says_so() {
        let sym = vec!["f".to_string(), "w".to_string()];
        let drawn = DrawnOn {
            function: "w".into(),
            places: 5,
            results: vec![
                (
                    planted("src/a.c", 337, "w", "arith", "+", "-"),
                    MutantOutcome::Survived,
                ),
                (m("w", 80, "cast-delete"), MutantOutcome::Equivalent),
                (m("w", 81, "cast-delete"), MutantOutcome::Equivalent),
            ],
        };
        let (stats, c) =
            evaluate_mutation(695, &wrapper_main_draw(), &[drawn], &sym, &POLICY, &none()).unwrap();
        assert!(!c.passed);
        assert_eq!(
            c.detail,
            "caught 20 of 24 planted bugs — 695 places a bug could go, 24 tried, all counted; \
             the rule asks at least 15 (600 in 1000); no planted bug was caught in: w (all 5 of \
             its places tried: 2 compiled to the same code as the original, 3 missed); missed: \
             line 336 in w: `<` made `<=`; line 337 in w: `+` made `-`; line 339 in w: the \
             number 1 made 2; line 10 in f: `+` made `-`; line 11 in f: `+` made `-`"
        );
        assert_eq!(stats.drawn_on.len(), 1);
        assert_eq!(stats.survivors.len(), 4, "the record's are the main draw's");
    }

    /// The budget stopped the draw before the places ran out: the line
    /// says how many of how many; with nothing left to try, all.
    #[test]
    fn a_function_the_budget_stopped_says_how_many_of_its_places() {
        let sym = vec!["f".to_string(), "w".to_string()];
        let drawn = |places: u32, n: usize| DrawnOn {
            function: "w".into(),
            places,
            results: (0..n)
                .map(|i| (m("w", 90 + i, "arith"), MutantOutcome::Survived))
                .collect(),
        };
        let (_, c) = evaluate_mutation(
            695,
            &wrapper_main_draw(),
            &[drawn(40, 16)],
            &sym,
            &POLICY,
            &none(),
        )
        .unwrap();
        assert!(!c.passed);
        assert!(
            c.detail.contains(
                "; no planted bug was caught in: w (18 of its 40 places tried: 18 missed); \
                 missed: line 1 in w: "
            ),
            "{}",
            c.detail
        );
        let mut one_unbuilt = drawn(40, 16);
        one_unbuilt.results[15].1 = MutantOutcome::NotCompiled;
        let (_, c) = evaluate_mutation(
            695,
            &wrapper_main_draw(),
            &[one_unbuilt],
            &sym,
            &POLICY,
            &none(),
        )
        .unwrap();
        assert!(
            c.detail
                .contains("w (18 of its 40 places tried: 1 did not build, 17 missed)"),
            "{}",
            c.detail
        );
        // Nothing left to draw: no tries recorded, all its places said.
        let (stats, c) = evaluate_mutation(
            695,
            &wrapper_main_draw(),
            &[drawn(2, 0)],
            &sym,
            &POLICY,
            &none(),
        )
        .unwrap();
        assert!(stats.drawn_on.is_empty(), "{stats:?}");
        assert!(
            c.detail
                .contains("no planted bug was caught in: w (all 2 of its places tried: 2 missed)"),
            "{}",
            c.detail
        );
    }

    /// A record without the extra tries (one written before them, or one
    /// with nothing drawn on) loads, and is written without the field.
    #[test]
    fn a_record_without_extra_tries_loads_and_is_written_without_them() {
        let old =
            r#"{"sites":6,"sampled":24,"compiled":6,"equivalent":18,"killed":5,"survivors":[]}"#;
        let stats: MutationStats = serde_json::from_str(old).unwrap();
        assert!(stats.drawn_on.is_empty());
        assert_eq!(serde_json::to_string(&stats).unwrap(), old);
        let with = MutationStats {
            drawn_on: vec![FunctionDrawn {
                function: "w".into(),
                places: 5,
                tried: 3,
                equivalent: 2,
                compiled: 1,
                killed: 0,
                ..FunctionDrawn::default()
            }],
            ..stats
        };
        let text = serde_json::to_string(&with).unwrap();
        assert!(
            text.ends_with(
                r#""drawn_on":[{"function":"w","places":5,"tried":3,"equivalent":2,"compiled":1,"killed":0}]}"#
            ),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<MutationStats>(&text).unwrap(), with);
    }

    /// A missed bug is kept whole: its key, its place and what it changed,
    /// so the record alone says it in the refusal's words. What its class
    /// cannot hold is not kept; a record made before says the class alone,
    /// loads, and is written back as it was.
    #[test]
    fn a_missed_bug_is_kept_whole_and_older_records_load() {
        let bug = planted("src/a.c", 241, "fill", "literal", "0x9E37", "0x9E38");
        let kept = Survivor::of(&bug);
        assert_eq!(kept.key, bug.order_key());
        assert_eq!(kept.key.len(), 64);
        assert_eq!(kept.start, Some(2410));
        assert_eq!(
            (kept.was.as_str(), kept.replacement.as_str()),
            ("0x9E37", "0x9E38")
        );
        assert_eq!(kept.change_words(), bug.change_words());
        assert_eq!(kept.place_words(true), bug.place_words(true));
        let text = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Survivor>(&text).unwrap(), kept);
        // Every class: the stored bug's words are the planted one's.
        for (op, was, to) in [
            ("relational", "<", "<="),
            ("table-element", "128", "127"),
            ("cast-delete", "(int)", " "),
            ("cast-delete", "(T)/*x*/", " "),
            ("not-delete", "!", ""),
            ("signedness", "unsigned", "signed"),
            ("string-literal", "z", "a"),
            ("other", "secret", "text"),
        ] {
            let bug = planted("src/a.c", 1, "f", op, was, to);
            assert_eq!(Survivor::of(&bug).change_words(), bug.change_words());
        }
        // Text its class cannot hold is never stored.
        let odd = Survivor::of(&planted("a.c", 1, "f", "cast-delete", "(T)/*`x`*/", " "));
        assert_eq!((odd.was.as_str(), odd.replacement.as_str()), ("", ""));
        let odd = Survivor::of(&planted("a.c", 1, "f", "other", "secret", "text"));
        assert_eq!((odd.was.as_str(), odd.replacement.as_str()), ("", ""));

        let old = r#"{"file":"src/a.c","line":5,"function":"f","operator":"literal"}"#;
        let loaded: Survivor = serde_json::from_str(old).unwrap();
        assert_eq!((loaded.key.as_str(), loaded.start), ("", None));
        assert_eq!(loaded.change_words(), "a planted bug of the kind literal");
        assert_eq!(serde_json::to_string(&loaded).unwrap(), old);
        let stats = |survivors| MutationStats {
            compiled: 1,
            survivors,
            ..MutationStats::default()
        };
        assert!(!stats(vec![loaded]).changes_kept());
        assert!(stats(vec![kept]).changes_kept());
        // A function's own draw that says how many it missed, not which.
        let mut drawn = stats(Vec::new());
        drawn.drawn_on = vec![FunctionDrawn {
            compiled: 2,
            ..FunctionDrawn::default()
        }];
        assert!(!drawn.changes_kept());
    }

    /// The whole list, from the stored bugs: both draws', by file and line,
    /// past the eight a refusal's own line stops at.
    #[test]
    fn the_whole_list_names_every_missed_bug() {
        let sym = vec!["f".to_string(), "w".to_string()];
        let mut r = results(1, 0, 0);
        for line in 1..=10 {
            r.push((
                planted("src/a.c", line, "f", "literal", "1", "2"),
                MutantOutcome::Survived,
            ));
        }
        for line in [20, 21] {
            r.push((
                planted("src/a.c", line, "w", "relational", "<", "<="),
                MutantOutcome::Survived,
            ));
        }
        let own = DrawnOn {
            function: "w".into(),
            places: 3,
            results: vec![(
                planted("src/a.c", 5, "w", "arith", "+", "-"),
                MutantOutcome::Survived,
            )],
        };
        let (stats, c) = evaluate_mutation(40, &r, &[own], &sym, &POLICY, &none()).unwrap();
        assert!(c.detail.ends_with("; and 5 more"), "{}", c.detail);
        let all: Vec<String> = stats
            .all_missed()
            .iter()
            .map(|s| format!("{}: {}", s.place_words(false), s.change_words()))
            .collect();
        assert_eq!(all.len(), 13, "{all:?}");
        assert_eq!(all[0], "line 1 in f: the number 1 made 2");
        assert!(all.contains(&"line 5 in w: `+` made `-`".to_string()));
        assert_eq!(all[12], "line 21 in w: `<` made `<=`");
        // One of them is of the function's own draw, which no count holds.
        assert_eq!((stats.compiled, stats.killed), (13, 1));
        assert_eq!(stats.beyond_the_count(&stats.all_missed()), 1);
        assert_eq!(
            without_missed(&c.detail),
            c.detail.split("; missed: ").next().unwrap()
        );
        assert!(without_missed(&c.detail).ends_with("its places tried: 3 missed)"));
        assert_eq!(without_missed("caught 1 of 1"), "caught 1 of 1");
    }

    /// A bug ruled out and missed is not counted, kept with its reason, and
    /// said in the line, whose rule is the same over what is left; one
    /// ruled out and caught is caught, and the line says the decision was
    /// not needed.
    #[test]
    fn a_bug_ruled_out_is_not_counted_and_always_said() {
        let sym = vec!["f".to_string()];
        let mut r = results(14, 9, 0);
        let fill = planted("src/a.c", 241, "f", "literal", "1", "2");
        let caught = planted("src/a.c", 220, "f", "relational", "<", "<=");
        r.push((caught.clone(), MutantOutcome::Killed));
        r.push((fill.clone(), MutantOutcome::Survived));
        let (_, c) = evaluate_mutation(200, &r, &[], &sym, &POLICY, &none()).unwrap();
        assert!(!c.detail.contains("ruled out"), "{}", c.detail);
        r[24].1 = MutantOutcome::RuledOut;
        let rulings = ruled_out(&[&fill, &caught], "a filler nothing reads");
        let (stats, c) = evaluate_mutation(200, &r, &[], &sym, &POLICY, &rulings).unwrap();
        assert!(c.passed, "{}", c.detail);
        assert_eq!(
            c.detail,
            "caught 15 of 24 planted bugs; 1 more was ruled out by you as changing nothing a \
             test can see — 200 places a bug could go, 25 tried: 1 ruled out by you, 24 counted; \
             the rule asks at least 15 (600 in 1000, without the 1 you ruled out); you ruled out \
             line 220 in f, but this test program catches it"
        );
        assert_eq!((stats.sampled, stats.compiled, stats.killed), (25, 24, 15));
        assert_eq!(stats.survivors.len(), 9, "a ruled-out bug is not missed");
        assert_eq!(
            stats.ruled_out,
            [RuledOutBug {
                bug: Survivor::of(&fill),
                reason: "a filler nothing reads".into()
            }]
        );
        assert_eq!(stats.ruled_out_but_caught[0].bug, Survivor::of(&caught));
        let text = serde_json::to_string(&stats).unwrap();
        assert!(
            text.contains(r#""reason":"a filler nothing reads"}"#),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<MutationStats>(&text).unwrap(), stats);

        // Under ten counted, the other rule, said the same way; a failed
        // check's list never names a ruled-out bug.
        let mut few = results(3, 2, 0);
        few.push((fill.clone(), MutantOutcome::RuledOut));
        let (_, c) = evaluate_mutation(9, &few, &[], &sym, &POLICY, &rulings).unwrap();
        assert!(!c.passed);
        assert!(
            c.detail.contains(
                "; the rule asks at least 4 (all but one, as fewer than 10 counted, without the \
                 1 you ruled out); missed: line 1 in f"
            ) && !c.detail.contains("line 241"),
            "{}",
            c.detail
        );
        // Nothing left to count shows nothing: refused, with the way out.
        let all = vec![
            (fill, MutantOutcome::RuledOut),
            (m("f", 1, "arith"), MutantOutcome::Equivalent),
        ];
        let (_, c) = evaluate_mutation(2, &all, &[], &sym, &POLICY, &rulings).unwrap();
        assert!(!c.passed);
        assert_eq!(
            c.detail,
            "no planted bug is left to count: 1 was ruled out by you as changing nothing a test \
             can see, and no other changed the code, so nothing shows that this test program can \
             catch a bug (2 places a bug could go, 2 tried: 1 compiled to the same code as the \
             original (thrown out), 1 ruled out by you, 0 counted); take it back, or ask for a \
             stronger test program"
        );
    }

    /// The rule of one catch in every function counts a ruled-out bug as
    /// little: a function left with one counted is not refused, and a
    /// function's own draw says how many of its tries were ruled out.
    #[test]
    fn the_rule_for_every_function_leaves_ruled_out_bugs_out() {
        let sym = vec!["f".to_string(), "w".to_string()];
        let mut main = wrapper_main_draw();
        assert_eq!(uncaught_functions(&main, &sym), ["w"]);
        let one = main[23].0.clone();
        main[23].1 = MutantOutcome::RuledOut;
        assert!(uncaught_functions(&main, &sym).is_empty());
        let rulings = ruled_out(&[&one], "both flags write the same bytes");
        let (_, c) = evaluate_mutation(695, &main, &[], &sym, &POLICY, &rulings).unwrap();
        assert!(c.passed, "{}", c.detail);

        // Drawn on: its own ruled-out tries are said where its tries are.
        let own = planted("src/a.c", 337, "w", "arith", "+", "-");
        let rulings = ruled_out(&[&own], "nothing reads it");
        let mut drawn = DrawnOn {
            function: "w".into(),
            places: 9,
            results: vec![
                (own.clone(), MutantOutcome::RuledOut),
                (m("w", 72, "arith"), MutantOutcome::Killed),
            ],
        };
        let main = wrapper_main_draw();
        let (stats, c) =
            evaluate_mutation(695, &main, &[drawn.clone()], &sym, &POLICY, &rulings).unwrap();
        assert!(c.passed, "{}", c.detail);
        assert!(
            c.detail.ends_with(
                "; caught one in w after trying 2 more of its places (1 of them ruled out by you)"
            ),
            "{}",
            c.detail
        );
        assert!(stats.ruled_out.is_empty(), "the main draw's alone");
        assert_eq!(stats.all_ruled_out()[0].bug, Survivor::of(&own));
        assert_eq!(stats.drawn_on[0].compiled, 1);
        assert!(stats.changes_kept());
        drawn.results.pop();
        let (_, c) = evaluate_mutation(695, &main, &[drawn], &sym, &POLICY, &rulings).unwrap();
        assert!(!c.passed);
        assert!(
            c.detail
                .contains("w (3 of its 9 places tried: 1 ruled out by you, 2 missed)"),
            "{}",
            c.detail
        );
    }
}
