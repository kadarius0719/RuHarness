//! Both programs built into a folder of the person's, for their project's
//! own tests (docs/SCHEMAS.md "`harness build --to`", docs/topics/
//! own-tests.md), as the cockpit says it: the item's words, its dialog's,
//! its card's, its status line's. No word here names a command, a file of
//! the harness's own or a record: the person reads "the program all in C",
//! "the program as it stands", "a folder of yours".

use harness_core::build_to as bt;
use std::path::{Path, PathBuf};

/// The item, on the Inputs row's menu and the tool row's.
pub const ITEM: &str = "Build both programs for your own tests";

/// Its one line under the menu (at most 76 characters).
pub const ABOUT: &str =
    "Builds the program all in C and as it stands, to run your own tests on both.";

/// The act's name on the status line while it runs and as it ends.
pub const RUN_LABEL: &str = "Build both programs";

/// The dialog's title.
pub const DIALOG_TITLE: &str = "Build both programs for your own tests?";

/// The ending of the folder a build proposes, beside the project.
pub const FOLDER_ENDING: &str = "-programs";

/// The dialog's last line.
pub const THEN_TESTS: &str =
    "Then run your project's tests with each program and compare (i says how).";

/// Said after the folder when it holds an earlier build.
pub const REPLACED: &str = "The files built there last time are replaced.";

/// The prefix of every line the command prints: never on screen.
const COMMAND_PREFIX: &str = "build: ";

/// The folder proposed for a build of the project at `root`: `<its
/// parent>/<its name>-programs`, as a write proposes `-rust`; `None` when
/// `root` has no name or no parent.
pub fn proposed_folder(root: &Path) -> Option<PathBuf> {
    let name = root.file_name()?;
    let parent = root.parent()?;
    let mut folder = name.to_os_string();
    folder.push(FOLDER_ENDING);
    Some(parent.join(folder))
}

/// The dialog's first line: what is built, `pieces` those of the program as
/// it stands.
pub fn what_line(pieces: bt::Pieces) -> String {
    let stands = bt::as_it_stands_words(pieces);
    format!(
        "The program all in C and {stands}, each built into a folder of yours, with every Rust \
         piece as a library. Nothing is run; nothing in your project changes."
    )
}

/// The card's first line, plain: what the act is, as every card opens.
pub const CARD_LEAD: &str = "The program all in C and the program as it stands, built side by \
                             side into a folder of yours for your project's own tests.";

/// The card (`i` in the dialog or on the item), for the program named
/// `name` (the name the tool runs it under): its first line, then its
/// labelled rows.
pub fn card_lines(name: &str) -> Vec<String> {
    vec![
        CARD_LEAD.into(),
        "What it is for: your project's own tests can see what the judge cannot: how long a \
         run takes beside the C, and memory freed the way real callers free it."
            .into(),
        "How to use it: run your test command once with the first program and once with the \
         second. What passes with the first should pass with the second, and about as fast."
            .into(),
        "For a library: link your tests against the Rust pieces' libraries in place of those \
         pieces' C files, in the order the details list after it ends."
            .into(),
        format!(
            "What it writes: c/{name} (all C), as-it-stands/{name} (your accepted Rust, the rest \
             C) and as-it-stands/lib/ in that folder; nothing in your project."
        ),
        "What it does not do: run your tests. That part is yours.".into(),
    ]
}

/// The command's words for itself and its folder, said as the screen says
/// them. Text inside backticks — a command to type — keeps its words.
const SCREEN_WORDS: [(&str, &str); 1] = [("earlier harness build", "earlier build")];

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

/// A line the command printed, in the status line's words: without the
/// command's prefix.
pub fn message_words(text: &str) -> String {
    screen_words(text.strip_prefix(COMMAND_PREFIX).unwrap_or(text))
}

/// The command's refusal without its prefix, in the screen's words.
pub fn refusal_words(text: &str) -> String {
    message_words(text)
}

/// How a build ended well: `Both programs are in ~/zopfli-programs ✓`.
pub fn ending_words(dir: Option<&str>) -> String {
    match dir {
        Some(dir) => format!("Both programs are in {dir} ✓"),
        None => "Both programs are built ✓".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_proposed_is_beside_the_project() {
        assert_eq!(
            proposed_folder(Path::new("/w/cmark")),
            Some(PathBuf::from("/w/cmark-programs"))
        );
        assert_eq!(proposed_folder(Path::new("/")), None);
    }

    #[test]
    fn the_first_line_counts_the_pieces_in_rust() {
        let line = |in_rust, of, stay_c| {
            what_line(bt::Pieces {
                in_rust,
                of,
                stay_c,
            })
        };
        assert!(line(1, 11, 0).starts_with(
            "The program all in C and the program as it stands (1 of 11 pieces in Rust), each"
        ));
        assert!(line(11, 11, 0).contains("(all 11 pieces in Rust)"));
        assert!(line(10, 10, 1).contains("(10 of 10 pieces in Rust; 1 more stays C)"));
    }

    /// The command's own name never reaches the screen; a command to type
    /// in backticks keeps its words.
    #[test]
    fn the_screen_never_says_the_command() {
        assert_eq!(
            refusal_words(
                "build: ~/x is not empty and holds no earlier harness build: write them to an \
                 empty folder, or to a new one"
            ),
            "~/x is not empty and holds no earlier build: write them to an empty folder, or to \
             a new one"
        );
        assert_eq!(
            message_words("build: building the C program…"),
            "building the C program…"
        );
        assert_eq!(
            message_words("build: 1 piece: `harness verify --behind` checks it"),
            "1 piece: `harness verify --behind` checks it"
        );
        assert_eq!(
            ending_words(Some("~/zopfli-programs")),
            "Both programs are in ~/zopfli-programs ✓"
        );
        assert!(ABOUT.chars().count() <= 76);
    }
}
