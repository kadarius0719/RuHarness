//! The finished program written to a folder of its own, as the cockpit
//! shows it (docs/SCHEMAS.md "`harness export`"): what the read model takes
//! from the ledger once per read ([`read`]), the row's state ([`Row`]) and
//! the plain words of its row, its card, its dialog and its status line.
//! No word here names a command, a file kind or a record of the harness's
//! own: the person reads "the Rust program", "written", "a folder".

use crate::inputs::{CardLine, Tone};
use harness_core::config::TargetContext;
use harness_core::export::{self as ex, ExportRecord, ExportState};
use std::path::{Path, PathBuf};

/// The row's name in the tree, before its state.
pub const ROW_NAME: &str = "Program";

/// The View's title and the card's name.
pub const TITLE: &str = "The Rust program";

/// The act's name on the status line while it runs and as it ends.
pub const RUN_LABEL: &str = "Write the Rust program";

/// The act's dialog title.
pub const DIALOG_TITLE: &str = "Write the Rust program to a folder?";

/// What the person types next, in the folder written.
pub const BUILD_THERE: &str = "cargo build --release";

/// The prefix of every line the command prints: never on screen.
const COMMAND_PREFIX: &str = "export: ";

/// Most changed pieces the card names before "and N more".
pub const SHOWN_CHANGED: usize = ex::MAX_CHANGED_NAMED;

/// The longest folder typed into the dialog's field, in bytes.
pub const MAX_FOLDER_BYTES: usize = 4096;

/// What one read of the project knows about the written program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramRead {
    /// The last write's record and where it stands today
    /// ([`ex::record_state`]); `None` without a record this harness reads.
    pub written: Option<(ExportRecord, ExportState)>,
    /// The folder proposed for a first write ([`ex::proposed_folder`] of the
    /// project folder, canonical).
    pub proposed_folder: Option<PathBuf>,
}

/// The read of `ctx`: the record and its state, computed as `harness state
/// status` computes them (the accepted crates hashed, nothing built), and
/// the folder a first write would propose. Never fails.
pub fn read(ctx: &TargetContext) -> ProgramRead {
    let root = ctx.root.canonicalize().unwrap_or_else(|_| ctx.root.clone());
    ProgramRead {
        written: ex::record_state(ctx).filter(|_| !written_elsewhere(ctx)),
        proposed_folder: ex::proposed_folder(&root),
    }
}

/// The record of the last write came with an adopted folder (written
/// before the person adopted it here, as a verdict made elsewhere is told,
/// [`harness_core::adopt::made_before_adoption`]): the folder it names is
/// the original's, not this project's, so the card never says the program
/// "is written" there (the cold walk of 2026-12-15, on a copied project).
pub fn written_elsewhere(ctx: &TargetContext) -> bool {
    ex::written_elsewhere(ctx)
}

impl ProgramRead {
    /// The record, when its folder still holds the program (written or
    /// changed since): the next write's defaults.
    pub fn still_there(&self) -> Option<&ExportRecord> {
        match &self.written {
            Some((r, ExportState::Written | ExportState::Changed { .. })) => Some(r),
            _ => None,
        }
    }

    /// The record whose folder is gone.
    pub fn gone(&self) -> Option<&ExportRecord> {
        match &self.written {
            Some((r, ExportState::Gone)) => Some(r),
            _ => None,
        }
    }

    /// The pieces changed since the write, when there are some.
    pub fn changed(&self) -> Option<&[String]> {
        match &self.written {
            Some((_, ExportState::Changed { units })) => Some(units),
            _ => None,
        }
    }
}

/// The row's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// The program is not finished: a piece or its start is not in Rust,
    /// or one needs a re-check or attention.
    NotYet,
    /// Finished, and never written (or the folder it went to is gone).
    ToWrite,
    /// Written, and every piece is as it was then.
    Written,
    /// Written, and a piece's Rust changed since.
    Changed,
}

impl Row {
    /// Its word on the tree's row (the row's label is at most 19 columns).
    pub fn word(self) -> &'static str {
        match self {
            Row::NotYet => "not yet",
            Row::ToWrite => "to write",
            Row::Written => "written",
            Row::Changed => "changed",
        }
    }

    /// The row's state: `finished` the program (every piece and its start
    /// accepted in Rust, none needing a look), `read` what the ledger says.
    pub fn of(finished: bool, read: &ProgramRead) -> Row {
        if !finished {
            return Row::NotYet;
        }
        match &read.written {
            Some((_, ExportState::Written)) => Row::Written,
            Some((_, ExportState::Changed { .. })) => Row::Changed,
            Some((_, ExportState::Gone)) | None => Row::ToWrite,
        }
    }

    /// The tree's label: `Program — written`.
    pub fn label(self) -> String {
        format!("{ROW_NAME} — {}", self.word())
    }
}

/// `1 piece`, `3 pieces`.
pub fn pieces(n: usize) -> String {
    format!("{n} piece{}", if n == 1 { "" } else { "s" })
}

/// The changed pieces' ids: at most [`SHOWN_CHANGED`], then `and N more`
/// (`u-a and u-b`, `u-a, u-b, u-c, u-d, u-e and 2 more`).
pub fn changed_ids(units: &[String]) -> String {
    let shown: Vec<&str> = units
        .iter()
        .take(SHOWN_CHANGED)
        .map(String::as_str)
        .collect();
    let more = units.len().saturating_sub(SHOWN_CHANGED);
    if more > 0 {
        return format!("{} and {more} more", shown.join(", "));
    }
    match shown.split_last() {
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// `path` with the person's home folder said as `~` (`~/cmark-rust`); a
/// path outside it as it is.
pub fn tilde(path: &str, home: Option<&Path>) -> String {
    let Some(home) = home.and_then(Path::to_str).filter(|h| h.len() > 1) else {
        return path.to_string();
    };
    let home = home.trim_end_matches('/');
    if path == home {
        return "~".into();
    }
    match path.strip_prefix(home) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// `text` cut in the middle to `width` characters (`/var/fo…/cmark-rust`):
/// a path's two ends tell it apart. Whole when it fits.
pub fn cut_middle(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let keep = width - 1;
    let tail = keep / 2;
    let head = keep - tail;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// A folder as the person typed it: `~` and `~/…` under `home`, an
/// absolute path as it is, a relative one taken from `beside` (the project
/// folder's parent). The command judges it; `None` for an empty one.
pub fn typed_folder(input: &str, beside: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    if let Some(home) = home {
        if input == "~" {
            return Some(home.to_path_buf());
        }
        if let Some(rest) = input.strip_prefix("~/") {
            return Some(home.join(rest));
        }
    }
    let path = Path::new(input);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        beside.join(path)
    })
}

/// A line the command printed, in the status line's words: its building
/// and comparing steps said short, any other line without the command's
/// prefix.
pub fn message_words(text: &str) -> String {
    let rest = text.strip_prefix(COMMAND_PREFIX).unwrap_or(text);
    if rest.starts_with("building the exported folder") {
        "building it…".into()
    } else if rest.starts_with("comparing it with the C program") {
        // Short enough for the status line at 80 columns, beside its
        // Cancel and Details buttons.
        "comparing with the C…".into()
    } else {
        screen_words(rest)
    }
}

/// The command's refusal without its prefix, in the screen's words.
pub fn refusal_words(text: &str) -> String {
    screen_words(text.strip_prefix(COMMAND_PREFIX).unwrap_or(text))
}

/// The command's word for writing the Rust program, "export", said as the
/// screen says it: "the write", "write it" (the checker's walk of
/// 2026-12-15 read "export to an empty folder" on a screen that never
/// names an export). Text inside backticks — a command to type — keeps
/// its words; the command line keeps its own.
const SCREEN_WORDS: [(&str, &str); 11] = [
    ("then export again", "then write it again"),
    ("then export", "then write it"),
    ("export to ", "write it to "),
    ("the exported folder", "the written folder"),
    ("the exported program", "the written program"),
    ("earlier export", "earlier write"),
    ("this export", "this write"),
    ("cannot be exported", "cannot be written"),
    ("in the export", "in the written program"),
    ("(export hands over", "(writing hands over"),
    ("the export copies", "the write copies"),
];

/// `text` with [`SCREEN_WORDS`] said outside backticks.
fn screen_words(text: &str) -> String {
    text.split('`')
        .enumerate()
        .map(|(i, part)| {
            if i % 2 == 1 {
                return part.to_string();
            }
            SCREEN_WORDS
                .iter()
                .fold(part.to_string(), |t, (from, to)| t.replace(from, to))
        })
        .collect::<Vec<_>>()
        .join("`")
}

/// How a write ended: exit 0, the folder written (shown as `shown`); exit
/// 10, a sample that differs (`sample_differs`) or a build that failed.
/// The outcome comes first and no clause follows a `; `: at 80 columns the
/// status line cuts these words at their end, so "written to" or "not
/// written" is what stays in sight (how to build it is on the row's card).
pub fn ending_words(written_to: Option<&str>, red: bool, sample_differs: bool) -> String {
    match (red, written_to) {
        (false, Some(dir)) => format!("written to {dir}"),
        (false, None) => "written".into(),
        (true, _) if sample_differs => "not written: it differs from the C on a sample".into(),
        (true, _) => "not written: it does not build with cargo".into(),
    }
}

/// What the card needs besides the row: words the screen computes (paths
/// with `~`, cut to fit).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardContext {
    /// Why the program is not finished, one sentence (not yet).
    pub missing: String,
    /// The folder the program would go to, or went to.
    pub folder: String,
    /// The program's name, when one is known.
    pub name: Option<String>,
    /// The date it was written (`2026-12-14`).
    pub date: String,
    /// The folder an earlier write went to that is no longer there, and
    /// its date.
    pub gone: Option<(String, String)>,
    /// The pieces changed since the write.
    pub changed: Vec<String>,
    /// The pieces whose Rust in use has something worth knowing
    /// ([`harness_core::worth_knowing`]), in the plan's order.
    pub worth_knowing: Vec<String>,
    /// The pieces whose writers left notes
    /// ([`harness_core::writer_notes`]), in the plan's order.
    pub writers_said: Vec<String>,
}

/// A card line.
fn line(text: impl Into<String>, tone: Tone) -> CardLine {
    CardLine {
        text: text.into(),
        tone,
    }
}

/// Most pieces the card names as having something worth knowing.
pub const SHOWN_WORTH_KNOWING: usize = 3;

/// The finished program's line of the pieces whose Rust has something
/// worth knowing: `2 pieces have something worth knowing: u-a and u-b —
/// select one to see what.` (three named at most, then `and N more`);
/// `None` when none has.
pub fn worth_knowing_words(units: &[String]) -> Option<String> {
    let named = named(units)?;
    Some(match units.len() {
        1 => format!("1 piece has something worth knowing: {named} — select it to see what."),
        n => format!("{n} pieces have something worth knowing: {named} — select one to see what."),
    })
}

/// The same for the pieces whose writers left notes on what they had to
/// guess: never counted among those that have something worth knowing.
pub fn writers_said_words(units: &[String]) -> Option<String> {
    let named = named(units)?;
    Some(match units.len() {
        1 => format!("1 piece has notes of its writer: {named} — select it to read them."),
        n => format!("{n} pieces have notes of their writers: {named} — select one to read them."),
    })
}

/// `units` in words, three named at most; `None` without any.
fn named(units: &[String]) -> Option<String> {
    let n = units.len();
    let shown: Vec<&str> = units
        .iter()
        .take(SHOWN_WORTH_KNOWING)
        .map(String::as_str)
        .collect();
    let more = n.saturating_sub(SHOWN_WORTH_KNOWING);
    Some(match shown.split_last() {
        None => return None,
        Some((last, rest)) if more > 0 => {
            format!("{}, {last} and {more} more", rest.join(", "))
        }
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    })
}

/// The card's lines, by state; once the program is finished, the pieces
/// with something worth knowing last.
pub fn card(row: Row, cx: &CardContext) -> Vec<CardLine> {
    let mut out = card_by_state(row, cx);
    if row != Row::NotYet {
        let known = worth_knowing_words(&cx.worth_knowing);
        for words in known
            .into_iter()
            .chain(writers_said_words(&cx.writers_said))
        {
            out.push(line(words, Tone::Plain));
        }
    }
    out
}

/// The card's lines of its state.
fn card_by_state(row: Row, cx: &CardContext) -> Vec<CardLine> {
    match row {
        Row::NotYet => vec![
            line(
                "The finished program can be written to a folder of its own once every piece is \
                 in Rust.",
                Tone::Plain,
            ),
            line(cx.missing.clone(), Tone::Plain),
        ],
        Row::ToWrite => {
            let mut out = vec![line(
                "Every piece is in Rust. The program can be written to a folder of its own, \
                 outside this project; it builds there with cargo alone, no C compiler.",
                Tone::Plain,
            )];
            out.push(line(
                match &cx.name {
                    Some(name) => format!("It would go to {} as {name}.", cx.folder),
                    None => format!(
                        "It would go to {}; its name is yours to give when you write it.",
                        cx.folder
                    ),
                },
                Tone::Plain,
            ));
            if let Some((folder, date)) = &cx.gone {
                out.push(line(
                    format!(
                        "It was written to {folder} on {date}; that folder is no longer there."
                    ),
                    Tone::Attention,
                ));
            }
            out
        }
        Row::Written => vec![
            line(
                format!(
                    "Written to {} on {}, as {}.",
                    cx.folder,
                    cx.date,
                    cx.name.as_deref().unwrap_or_default()
                ),
                Tone::Good,
            ),
            line(format!("Build it there: {BUILD_THERE}"), Tone::Plain),
            line("Its README says what was checked.", Tone::Plain),
        ],
        Row::Changed => vec![line(
            format!(
                "Written to {} on {}; since then {} changed ({}). Write it again to bring the \
                 folder up to date.",
                cx.folder,
                cx.date,
                pieces(cx.changed.len()),
                changed_ids(&cx.changed)
            ),
            Tone::Attention,
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_label_fits_its_nineteen_columns() {
        for row in [Row::NotYet, Row::ToWrite, Row::Written, Row::Changed] {
            let label = row.label();
            assert!(label.chars().count() <= 19, "{label}");
        }
        assert_eq!(Row::Written.label(), "Program — written");
    }

    #[test]
    fn a_home_path_reads_with_a_tilde() {
        let home = Path::new("/Users/p");
        assert_eq!(tilde("/Users/p/cmark-rust", Some(home)), "~/cmark-rust");
        assert_eq!(tilde("/Users/p", Some(home)), "~");
        assert_eq!(tilde("/Users/pq/x", Some(home)), "/Users/pq/x");
        assert_eq!(tilde("/tmp/x", Some(home)), "/tmp/x");
        assert_eq!(tilde("/tmp/x", None), "/tmp/x");
        // A home of `/` says nothing.
        assert_eq!(tilde("/tmp/x", Some(Path::new("/"))), "/tmp/x");
        assert_eq!(tilde("/Users/p/a", Some(Path::new("/Users/p/"))), "~/a");
    }

    #[test]
    fn a_long_path_is_cut_in_the_middle() {
        assert_eq!(cut_middle("/a/b", 10), "/a/b");
        let cut = cut_middle("/var/folders/xy/T/harness-cmark-rust", 20);
        assert_eq!(cut.chars().count(), 20);
        assert!(
            cut.starts_with("/var/fold") && cut.ends_with("mark-rust"),
            "{cut}"
        );
        assert!(cut.contains('…'));
        assert_eq!(cut_middle("abcdef", 1), "…");
        assert_eq!(cut_middle("abcdef", 0), "");
    }

    #[test]
    fn a_typed_folder_is_taken_from_home_or_beside_the_project() {
        let beside = Path::new("/w");
        let home = Some(Path::new("/Users/p"));
        assert_eq!(
            typed_folder("~/out", beside, home),
            Some(PathBuf::from("/Users/p/out"))
        );
        assert_eq!(
            typed_folder("~", beside, home),
            Some(PathBuf::from("/Users/p"))
        );
        assert_eq!(
            typed_folder("cmark-rust", beside, home),
            Some(PathBuf::from("/w/cmark-rust"))
        );
        assert_eq!(
            typed_folder("/abs/x ", beside, home),
            Some(PathBuf::from("/abs/x"))
        );
        assert_eq!(typed_folder("   ", beside, home), None);
        // Without a home, `~/x` is a folder named `~` beside the project.
        assert_eq!(
            typed_folder("~/x", beside, None),
            Some(PathBuf::from("/w/~/x"))
        );
    }

    #[test]
    fn the_changed_pieces_are_named_five_at_most() {
        let ids = |n: usize| (0..n).map(|i| format!("u-{i}")).collect::<Vec<_>>();
        assert_eq!(changed_ids(&ids(1)), "u-0");
        assert_eq!(changed_ids(&ids(2)), "u-0 and u-1");
        assert_eq!(changed_ids(&ids(5)), "u-0, u-1, u-2, u-3 and u-4");
        assert_eq!(changed_ids(&ids(7)), "u-0, u-1, u-2, u-3, u-4 and 2 more");
        assert_eq!(pieces(1), "1 piece");
        assert_eq!(pieces(3), "3 pieces");
    }

    /// A refused or failed write never says "export" on screen; a command
    /// to type in backticks keeps its words.
    #[test]
    fn the_screen_never_says_export() {
        for (said, shown) in [
            (
                "export: ~/x is not empty and holds no earlier export: export to an empty folder, or to a folder written before",
                "~/x is not empty and holds no earlier write: write it to an empty folder, or to a folder written before",
            ),
            (
                "export: ~/x holds a.rs, which this export would write and the earlier export did not: move it away, or export to another folder",
                "~/x holds a.rs, which this write would write and the earlier write did not: move it away, or write it to another folder",
            ),
            (
                "export: u-main's crate cannot be exported: why",
                "u-main's crate cannot be written: why",
            ),
            (
                "export: the exported folder does not build with cargo, so nothing was written: e",
                "the written folder does not build with cargo, so nothing was written: e",
            ),
            (
                "export: no piece of the plan holds main, so there is no program to hand over (export hands over a program, not a library)",
                "no piece of the plan holds main, so there is no program to hand over (writing hands over a program, not a library)",
            ),
            (
                "export: run `harness export --to x` then export again",
                "run `harness export --to x` then write it again",
            ),
        ] {
            assert_eq!(refusal_words(said), shown);
            assert_eq!(message_words(said), shown);
            assert!(!shown.replace("`harness export --to x`", "").contains("export"));
        }
    }

    #[test]
    fn the_commands_words_never_reach_the_screen() {
        assert_eq!(
            message_words("export: building the exported folder with cargo…"),
            "building it…"
        );
        assert_eq!(
            message_words("export: comparing it with the C program on the judge's three samples…"),
            "comparing with the C…"
        );
        assert_eq!(
            message_words("export: building the C program…"),
            "building the C program…"
        );
        assert_eq!(
            refusal_words("export: re-check first: u-a is behind"),
            "re-check first: u-a is behind"
        );
        assert_eq!(
            ending_words(Some("~/cmark-rust"), false, false),
            "written to ~/cmark-rust"
        );
        assert_eq!(
            ending_words(None, true, true),
            "not written: it differs from the C on a sample"
        );
        assert_eq!(
            ending_words(None, true, false),
            "not written: it does not build with cargo"
        );
    }
}
