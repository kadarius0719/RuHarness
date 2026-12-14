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
/// profile.
pub fn piece_manifest(package: &PiecePackage) -> String {
    let mut text = format!("[package]\nname = \"{}\"\n", package.name);
    if let Some(version) = &package.version {
        text.push_str(&format!("version = \"{version}\"\n"));
    }
    if let Some(edition) = &package.edition {
        text.push_str(&format!("edition = \"{edition}\"\n"));
    }
    text.push_str("\n[lib]\ncrate-type = [\"rlib\"]\n");
    text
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

/// What the README says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmeFacts {
    /// The program's name.
    pub name: String,
    /// The project folder's name.
    pub project: String,
    /// The export's date (UTC, `YYYY-MM-DD`).
    pub date: String,
    /// The program's start: its folder and C files.
    pub start: ReadmePiece,
    /// Every other piece, in the plan's order.
    pub pieces: Vec<ReadmePiece>,
    /// How many of the person's scenarios the program was compared on.
    pub scenarios: usize,
    /// The real-inputs report's summary (without `inputs check: `) when it
    /// is up to date; `None` when there is none or it is out of date.
    pub real_inputs: Option<String>,
    /// The licence files copied beside the README.
    pub licence_files: Vec<String>,
}

/// `text` safe inside a code span: no backtick, no control character.
fn code_span(text: &str) -> String {
    crate::text::safe_line(text).replace('`', "'")
}

/// "1 scenario", "3 scenarios".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The README of the export, in plain words: what the folder is, how to
/// build and run it, what was checked and when, what it is and is not, the
/// pieces and their C files, and the licence.
pub fn readme_text(facts: &ReadmeFacts) -> String {
    let name = &facts.name;
    let project = code_span(&facts.project);
    let mut text = format!(
        "# {name}, as a Rust program\n\n\
         This folder is {name}, translated from the C in `{project}` by RuHarness, piece by \
         piece. Each piece was accepted only after a judge found that its Rust behaves like its \
         C.\n\n\
         ## Build and run\n\n\
         ```\ncargo build --release\ntarget/release/{name}\n```\n\n\
         No C compiler is needed.\n\n\
         ## What was checked ({})\n\n",
        facts.date
    );
    let n = facts.pieces.len();
    text.push_str(&if n == 1 {
        "- Its one piece against its C, with its own test program.\n".to_string()
    } else {
        format!("- Each of its {n} pieces against its C, with its own test program.\n")
    });
    let scenarios = if facts.scenarios == 0 {
        "on the judge's three samples (no scenarios of its use were written)".to_string()
    } else {
        format!(
            "on the judge's three samples and on {} of its use",
            count(facts.scenarios, "scenario", "scenarios")
        )
    };
    text.push_str(&format!(
        "- The whole program against the C program, {scenarios}.\n"
    ));
    match &facts.real_inputs {
        Some(summary) => text.push_str(&format!(
            "- The whole program against the C program on many real inputs: {}.\n",
            summary.trim_end_matches('.')
        )),
        None => text.push_str(
            "- The whole program has not been checked on many real inputs since its last \
             change.\n",
        ),
    }
    text.push_str(
        "\n## What this is, and is not\n\n\
         It is a faithful translation: it behaves like the C wherever it was compared. Inside, \
         the pieces still call each other through C-shaped functions, and the code reads like \
         the C it came from. It is not yet idiomatic Rust, and no person has reviewed it.\n\n\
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

#[cfg(test)]
mod tests {
    use super::*;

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
            scenarios: 2,
            real_inputs: Some(
                "12 runs (4 inputs, 3 ways): the Rust program and the C program agree on every \
                 one"
                .into(),
            ),
            licence_files: vec!["LICENSE".into()],
        }
    }

    const README_GOLDEN: &str = "# two, as a Rust program\n\
\n\
This folder is two, translated from the C in `two-project` by RuHarness, piece by piece. Each piece was accepted only after a judge found that its Rust behaves like its C.\n\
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
## What was checked (2026-12-13)\n\
\n\
- Each of its 2 pieces against its C, with its own test program.\n\
- The whole program against the C program, on the judge's three samples and on 2 scenarios of its use.\n\
- The whole program against the C program on many real inputs: 12 runs (4 inputs, 3 ways): the Rust program and the C program agree on every one.\n\
\n\
## What this is, and is not\n\
\n\
It is a faithful translation: it behaves like the C wherever it was compared. Inside, the pieces still call each other through C-shaped functions, and the code reads like the C it came from. It is not yet idiomatic Rust, and no person has reviewed it.\n\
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
    }

    #[test]
    fn the_readme_without_scenarios_real_inputs_or_licence() {
        let mut f = facts();
        f.scenarios = 0;
        f.real_inputs = None;
        f.licence_files.clear();
        f.pieces.truncate(1);
        let text = readme_text(&f);
        assert!(
            text.contains("- Its one piece against its C, with its own test program.\n"),
            "{text}"
        );
        assert!(text.contains(
            "- The whole program against the C program, on the judge's three samples (no \
             scenarios of its use were written).\n"
        ));
        assert!(text.contains(
            "- The whole program has not been checked on many real inputs since its last \
             change.\n"
        ));
        assert!(text.ends_with(
            "No licence file was found in the root of `two-project`; the original program's \
             terms still apply.\n"
        ));
        f.licence_files = vec!["COPYING".into(), "NOTICE".into()];
        f.scenarios = 1;
        let text = readme_text(&f);
        assert!(text.contains("and on 1 scenario of its use.\n"), "{text}");
        assert!(text.contains("The licence files are copied from `two-project` beside this README: `COPYING`, `NOTICE`.\n"));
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
}
