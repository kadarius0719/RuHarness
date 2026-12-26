//! `harness build --to <folder>` (docs/SCHEMAS.md "`harness build --to`"):
//! the two programs the real-inputs check builds — the all-C program and
//! the program as it stands — and every Rust piece's static library,
//! written into a folder of the person's so they can run their project's
//! own tests on both (docs/topics/own-tests.md).
//!
//! This module holds the folder's layout, its marker ([`MARKER_FILE`], so
//! a second run replaces what the first wrote and nothing else) and the
//! command's words, as pure functions: no filesystem, no process.

use serde::{Deserialize, Serialize};

/// The marker file at the top of the folder.
pub const MARKER_FILE: &str = ".ruharness-build";

/// The marker's `schema`.
pub const SCHEMA_NAME: &str = "ruharness-build";

/// The marker's `schema_version`.
pub const SCHEMA_VERSION: u64 = 1;

/// The largest marker read back, in bytes.
pub const MAX_MARKER_BYTES: u64 = 1 << 20;

/// The all-C program's folder.
pub const C_DIR: &str = "c";

/// The folder of the program as it stands.
pub const AS_IT_STANDS_DIR: &str = "as-it-stands";

/// The Rust pieces' static libraries, inside [`AS_IT_STANDS_DIR`].
pub const LIB_DIR: &str = "lib";

/// The last line: what to do with the two programs.
pub const WHAT_NEXT: &str = "to see whether your project's own tests pass on the Rust, run them \
                             with each of the two programs and compare: what passes with the \
                             first should pass with the second, and about as fast";

/// Said when no piece is in Rust yet.
pub const NO_PIECE_IN_RUST: &str = "no piece is in Rust yet: the two programs are the same C";

/// Said when pieces are accepted but none of their Rust builds now.
pub const NO_RUST_BUILDS: &str =
    "no piece's Rust builds now: the two programs are the same C (verify the pieces to see why)";

/// The marker [`MARKER_FILE`] (`ruharness-build` v1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    /// [`SCHEMA_NAME`].
    pub schema: String,
    /// [`SCHEMA_VERSION`].
    pub schema_version: u64,
    /// When it was written (`YYYY-MM-DDTHH:MM:SSZ`, UTC).
    pub written_at: String,
    /// The mapped tool the programs came from (`--tool`), `None` for a
    /// project with one program.
    pub tool: Option<String>,
    /// The program's name: both programs' file name.
    pub program: String,
    /// The static libraries in `as-it-stands/lib/`, in the order to link
    /// them (file names).
    pub link_order: Vec<String>,
    /// Every file written, relative to the folder, sorted (the marker
    /// itself not listed).
    pub files: Vec<String>,
}

impl Marker {
    /// Its bytes on disk: pretty JSON, one newline at the end.
    pub fn to_bytes(&self) -> Result<Vec<u8>, crate::Error> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            crate::Error::Invariant(format!("cannot serialize the build's marker: {e}"))
        })?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// The marker in `bytes`, or why it cannot be read, in plain words: it
    /// must be this schema, a version this harness reads, and list only
    /// paths [`crate::export::is_listable`] takes (never the marker).
    pub fn parse(bytes: &[u8]) -> Result<Marker, String> {
        let not_ours = || "it is not a marker of harness build this harness reads".to_string();
        let marker: Marker = serde_json::from_slice(bytes).map_err(|_| not_ours())?;
        if marker.schema != SCHEMA_NAME || marker.schema_version != SCHEMA_VERSION {
            return Err(not_ours());
        }
        if let Some(odd) = marker
            .files
            .iter()
            .find(|f| !crate::export::is_listable(f) || f.as_str() == MARKER_FILE)
        {
            return Err(format!(
                "it lists {:?}, which is not a file inside the folder",
                crate::text::safe_line(odd)
            ));
        }
        Ok(marker)
    }
}

/// The file names the static libraries get in `lib/`, in the order given
/// (`(unit id, the file's own name)`): each keeps its own name, unless an
/// earlier one has it already — then it is `<unit>-<name>`, so no library
/// overwrites another.
pub fn library_names(libs: &[(String, String)]) -> Vec<String> {
    let mut taken: Vec<String> = Vec::with_capacity(libs.len());
    for (unit, name) in libs {
        let mut chosen = name.clone();
        if taken.contains(&chosen) {
            chosen = format!("{unit}-{name}");
        }
        let mut n = 2;
        while taken.contains(&chosen) {
            chosen = format!("{unit}-{n}-{name}");
            n += 1;
        }
        taken.push(chosen);
    }
    taken
}

/// Every file the folder holds after a run, sorted: the two programs, then
/// the libraries (`names`, from [`library_names`]).
pub fn files(program: &str, names: &[String]) -> Vec<String> {
    let mut files = vec![
        format!("{C_DIR}/{program}"),
        format!("{AS_IT_STANDS_DIR}/{program}"),
    ];
    files.extend(
        names
            .iter()
            .map(|n| format!("{AS_IT_STANDS_DIR}/{LIB_DIR}/{n}")),
    );
    files.sort();
    files
}

/// The pieces of the program as it stands, counted as `harness state status`
/// counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pieces {
    /// Those in Rust in it, the program's start counted once it is.
    pub in_rust: usize,
    /// How many there are ([`crate::status::counted_pieces`]).
    pub of: usize,
    /// How many more stay C, outside that count
    /// ([`crate::status::more_stay_c`]).
    pub stay_c: usize,
}

/// "the program as it stands (18 of 19 pieces in Rust)", "(all 19 pieces in
/// Rust)", and while pieces outside the count stay C, never "all": "(19 of 19
/// pieces in Rust; 1 more stays C)".
pub fn as_it_stands_words(pieces: Pieces) -> String {
    let words = match pieces {
        Pieces {
            in_rust,
            of,
            stay_c: 0,
        } if of > 1 && in_rust == of => format!("all {of} pieces in Rust"),
        _ => pieces.words(["stays", "stay"]),
    };
    format!("the program as it stands ({words})")
}

impl Pieces {
    /// "18 of 19 pieces in Rust", "19 of 19 pieces in Rust; 1 more stays C",
    /// with `stays` for one that stays C and for several.
    pub(crate) fn words(self, stays: [&str; 2]) -> String {
        let more = match self.stay_c {
            0 => String::new(),
            1 => format!("; 1 more {} C", stays[0]),
            n => format!("; {n} more {} C", stays[1]),
        };
        let s = if self.of == 1 { "" } else { "s" };
        format!("{} of {} piece{s} in Rust{more}", self.in_rust, self.of)
    }
}

/// The lines that say which pieces in Rust are not yet checked here: how
/// many were last checked elsewhere (`made_elsewhere`: on another computer, or
/// here in the folder this one was copied from, which nothing tells apart), how
/// many are not yet checked on the program as it stands (`behind`), each with
/// the one command that checks them (`tool`: `--tool`). Empty when both
/// are none.
pub fn recheck_lines(made_elsewhere: usize, behind: usize, tool: Option<&str>) -> Vec<String> {
    let cmd = |c: &str| crate::runtime_view::command_line(c, tool);
    let mut lines = Vec::new();
    if made_elsewhere > 0 {
        let (n, was) = counted(made_elsewhere);
        lines.push(format!(
            "{n} in Rust {was} last checked elsewhere, not in this folder on this computer: \
             `{}` checks {} here",
            cmd("verify --made-elsewhere"),
            them(made_elsewhere)
        ));
    }
    if behind > 0 {
        let (n, _) = counted(behind);
        lines.push(format!(
            "{n} in Rust {} not yet checked on the program as it stands: `{}` checks {}",
            if behind == 1 { "is" } else { "are" },
            cmd("verify --behind"),
            them(behind)
        ));
    }
    lines
}

/// "1 piece" / "3 pieces", with "was" / "were".
fn counted(n: usize) -> (String, &'static str) {
    if n == 1 {
        ("1 piece".to_string(), "was")
    } else {
        (format!("{n} pieces"), "were")
    }
}

/// "it" / "them".
fn them(n: usize) -> &'static str {
    if n == 1 {
        "it"
    } else {
        "them"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(files: &[&str]) -> Marker {
        Marker {
            schema: SCHEMA_NAME.into(),
            schema_version: SCHEMA_VERSION,
            written_at: "2026-12-15T10:00:00Z".into(),
            tool: Some("t-src-main".into()),
            program: "main".into(),
            link_order: vec!["liba.a".into()],
            files: files.iter().map(|f| f.to_string()).collect(),
        }
    }

    #[test]
    fn the_marker_round_trips_and_refuses_what_it_must_not_list() {
        let m = marker(&["as-it-stands/lib/liba.a", "as-it-stands/main", "c/main"]);
        let bytes = m.to_bytes().unwrap();
        assert_eq!(Marker::parse(&bytes).unwrap(), m);
        for odd in ["../x", "/etc/passwd", MARKER_FILE, "a//b", ""] {
            let bytes = marker(&[odd]).to_bytes().unwrap();
            assert!(Marker::parse(&bytes).is_err(), "{odd:?}");
        }
        let mut other = marker(&[]);
        other.schema = "ruharness-export".into();
        assert_eq!(
            Marker::parse(&other.to_bytes().unwrap()).unwrap_err(),
            "it is not a marker of harness build this harness reads"
        );
        assert!(Marker::parse(b"not json").is_err());
    }

    #[test]
    fn libraries_keep_their_names_unless_two_share_one() {
        let libs = [
            ("u-b".to_string(), "libb.a".to_string()),
            ("u-a".to_string(), "liba.a".to_string()),
            ("u-c".to_string(), "liba.a".to_string()),
        ];
        assert_eq!(library_names(&libs), ["libb.a", "liba.a", "u-c-liba.a"]);
        assert_eq!(
            files("main", &library_names(&libs)),
            [
                "as-it-stands/lib/liba.a",
                "as-it-stands/lib/libb.a",
                "as-it-stands/lib/u-c-liba.a",
                "as-it-stands/main",
                "c/main"
            ]
        );
    }

    #[test]
    fn the_words_count_the_pieces_and_name_the_one_command() {
        for (in_rust, of, stay_c, words) in [
            (18, 19, 0, "18 of 19 pieces in Rust"),
            (3, 3, 0, "all 3 pieces in Rust"),
            (0, 1, 0, "0 of 1 piece in Rust"),
            (1, 1, 0, "1 of 1 piece in Rust"),
            // A piece outside the count stays C: never "all".
            (28, 30, 1, "28 of 30 pieces in Rust; 1 more stays C"),
            (28, 30, 2, "28 of 30 pieces in Rust; 2 more stay C"),
            (30, 30, 1, "30 of 30 pieces in Rust; 1 more stays C"),
            (30, 30, 2, "30 of 30 pieces in Rust; 2 more stay C"),
            (1, 1, 1, "1 of 1 piece in Rust; 1 more stays C"),
        ] {
            assert_eq!(
                as_it_stands_words(Pieces {
                    in_rust,
                    of,
                    stay_c
                }),
                format!("the program as it stands ({words})")
            );
        }
        assert!(recheck_lines(0, 0, None).is_empty());
        assert_eq!(
            recheck_lines(18, 1, Some("t-src-main")),
            [
                "18 pieces in Rust were last checked elsewhere, not in this folder on this \
                 computer: `harness verify --made-elsewhere --tool t-src-main` checks them here",
                "1 piece in Rust is not yet checked on the program as it stands: `harness \
                 verify --behind --tool t-src-main` checks it"
            ]
        );
    }
}
