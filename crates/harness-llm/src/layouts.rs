//! The C compiler's sizes and offsets in a request and in a piece's crate.
//!
//! A piece's Rust that mirrors a C struct used to be written from the
//! headers by hand, and nothing checked it: a wrong mirror builds, and
//! reads the wrong memory (the zstd run of 2026-12-21: five pieces worked
//! layouts out by hand or took a lock's size from memory). So the numbers
//! ([`Layouts`], asked of the C compiler by harness-oracle) are told to the
//! model in the request's `[LAYOUTS]` section ([`section`]) and written
//! into the crate as `src/layout.rs` ([`module`]), whose `check!` makes a
//! mirror that differs a build error. The reply's screen
//! ([`crate::emission::layout_hits`]) sees that every mirror has its check.
//!
//! The names written here are plain C identifiers and the rest is numbers
//! and the harness's own words, so nothing of the C's text reaches the
//! request or the crate through this section.

use harness_core::hash;
use harness_core::layouts::{FieldPlace, Layouts, TypeLayout};

/// The path of the harness-owned module of a candidate asked with
/// `[LAYOUTS]`.
pub const LAYOUT_PATH: &str = "src/layout.rs";

/// The line that declares it, last in the crate's `src/lib.rs`: unsafe code
/// is forbidden in it, as in everything its check expands to.
pub const LAYOUT_LIB_LINE: &str = "#[forbid(unsafe_code)] mod layout;\n";

/// `src/layout.rs` before its numbers: the check, the same in every piece.
const MODULE_HEAD: &str = include_str!("harness_files/layout.rs");

/// The line the numbers start with.
const NUMBERS_START: &str = "pub mod c {\n";

/// The digests (`hash::bytes_hash`) of every [`MODULE_HEAD`] before the
/// current one, oldest first: a candidate holding one still holds the
/// harness's module ([`is_harness_module`]) and is replayed on it. Add the
/// outgoing text's digest here whenever `harness_files/layout.rs` changes.
const PAST_HEAD_DIGESTS: &[&str] = &[];

/// The section's header and first words, as a request shows them: what
/// tells an attempt asked with the numbers from one asked before
/// ([`asked`]). Quoted C source never makes these lines.
const MARKER: &str = "\n[LAYOUTS]\nThe C compiler's own numbers for this build";

/// The section's words before the list.
const LEAD: &str = ", in bytes: how large each struct and union that this unit's C uses is, and \
where its fields lie. They replace working a layout out from the headers, and a size known from \
memory: use them as they are.";

/// The section's words after the list.
const RULES: &str = "\
The harness writes these numbers into the crate as src/layout.rs (src/lib.rs declares `mod \
layout;`), with a check the Rust compiler runs: a mirror that differs from them does not build. \
So, in the same file and module as it, after every `#[repr(C)]` struct or union you write, put one of \
these lines:
- `crate::layout::check!(RustName as C_Name { field, rust_field: c_field });` when it mirrors a \
type listed above, whole. Name every field your type has, `rust_field: c_field` where the names differ. \
Its size, its alignment and each field's offset and size are then compared. When the Rust type \
has the C name: `crate::layout::check!(C_Name { field });`.
- `crate::layout::check!(RustName as prefix of C_Name { field });` when it stops before the C type \
ends, which is enough for a large type of which the C uses only early fields. The fields are \
compared; the size is only seen not to pass the C's. Use such a type through a pointer the C side \
gives you and in no other way: never make a value of it, copy one, hold one in another type or \
index an array of them, because it is shorter than the real one.
- `crate::layout::not_listed!(RustName);` when it stands for no type listed above.
Bytes you do not look into (padding, bit-fields, a stretch of fields the C does not use) are one \
byte array whose name begins with `_`, for example `_unused: [u8; 24]`; a name beginning with `_` \
is left out of the line. So is a field of your own kept in the place of a C type whose inside \
nobody else looks into (your lock in the bytes of a C lock): its name begins with `_` too. A type whose fields are not listed, or that you need not look into, is \
an opaque block of the stated size and alignment:
#[repr(C, align(8))]
struct Block { _bytes: [u8; 64] }
crate::layout::check!(Block as C_Name {});
A field listed as inside an unnamed member of the C type lies, in Rust, in a named field of yours, \
and you may put C fields that follow one another in a struct of your own: write the path, \
`part.rust_field: c_field`, for each. A C name that is a Rust keyword is written `r#name`. \
The harness owns src/layout.rs and src/lib.rs: never emit them, and never define a module named \
layout.";

/// Rust's words that a C name may be: written `r#name` in the module.
const RUST_KEYWORDS: [&str; 47] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "if", "impl", "in", "let", "loop",
    "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "static",
    "struct", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual",
    "where", "while", "yield",
];

/// `name` as Rust writes it.
fn rust_name(name: &str) -> String {
    if RUST_KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

/// The `[LAYOUTS]` section, or nothing at all when no type is listed: such
/// a unit's request is byte for byte what it was before the section.
pub fn section(layouts: &Layouts) -> String {
    if layouts.is_empty() {
        return String::new();
    }
    let mut out = format!("{MARKER}{LEAD}\n");
    for ty in &layouts.types {
        out.push_str(&type_lines(ty));
    }
    if !layouts.plain.is_empty() {
        let sizes: Vec<String> = layouts
            .plain
            .iter()
            .map(|(name, size)| format!("{name} {size}"))
            .collect();
        out.push_str(&format!(
            "Sizes of the other named types those fields are made of: {}.\n",
            sizes.join(", ")
        ));
    }
    if !layouts.left_out.is_empty() {
        out.push_str(&format!(
            "The compiler gave no number for: {}.\n",
            layouts.left_out.join(", ")
        ));
    }
    out.push_str(RULES);
    out.push('\n');
    out.push_str(&unwritable(layouts));
    out
}

/// What to do about the listed names that hold the letters `env`, which the
/// judge lets no Rust that starts threads write, not even in a check line
/// (harness-oracle's `capabilities`); nothing when no name holds them.
fn unwritable(layouts: &Layouts) -> String {
    let mut fields: Vec<String> = Vec::new();
    let mut types: Vec<&str> = Vec::new();
    for ty in &layouts.types {
        // Another name of the type does in a check line.
        if std::iter::once(&ty.name)
            .chain(&ty.aliases)
            .all(|n| n.contains("env"))
        {
            types.push(&ty.name);
        }
        for field in ty.fields.iter().flatten() {
            if field.name.contains("env") {
                fields.push(format!("{}.{}", ty.name, field.name));
            }
        }
    }
    if fields.is_empty() && types.is_empty() {
        return String::new();
    }
    let mut out = "Only if this request has a [THREADS] section, whose rule lets your Rust write \
                   the letters `env` nowhere, not even in a check line:"
        .to_string();
    if !fields.is_empty() {
        out.push_str(&format!(
            " declare the C field `{}` in its place with its listed size, under a name of your \
             own that begins with `_` and holds no such letters, and leave it out of the line (you \
             may still read it; the fields after it and the size of the type are still compared).",
            fields.join("`, `")
        ));
    }
    if !types.is_empty() {
        out.push_str(&format!(
            " A Rust type that mirrors `{}` cannot be compared: write \
             `crate::layout::not_listed!(RustName);` after it and take its size and offsets from \
             the list with care.",
            types.join("`, `")
        ));
    }
    out.push('\n');
    out
}

/// One type's lines: its names, size and alignment, then its fields.
fn type_lines(ty: &TypeLayout) -> String {
    let mut words: Vec<String> = ty.c_words.iter().cloned().collect();
    let aliases: Vec<&str> = ty
        .aliases
        .iter()
        .map(String::as_str)
        .filter(|a| !words.iter().any(|w| w.split(' ').next_back() == Some(a)))
        .collect();
    if !aliases.is_empty() {
        words.push(format!("also {}", aliases.join(", ")));
    }
    let words = match words.len() {
        0 => String::new(),
        _ => format!(" ({})", words.join("; ")),
    };
    let mut out = format!(
        "- {}{words}: size {}, alignment {}",
        ty.name, ty.size, ty.align
    );
    let Some(fields) = &ty.fields else {
        out.push_str("; fields not listed\n");
        return out;
    };
    out.push('\n');
    for field in fields {
        let place = match field.place {
            FieldPlace::At {
                offset,
                size: Some(size),
            } => format!("at {offset}, size {size}"),
            FieldPlace::At { offset, size: None } => {
                format!("at {offset}, an array of no stated length")
            }
            FieldPlace::Bits => "a bit-field, no offset of its own".to_string(),
        };
        let inside = if field.in_unnamed {
            " (inside an unnamed member)"
        } else {
            ""
        };
        out.push_str(&format!("    {}: {place}{inside}\n", field.name));
    }
    out
}

/// Whether a request (its user text) holds the section. An attempt's first
/// request decides the shape of its candidate for good.
pub(crate) fn asked(user: &str) -> bool {
    user.contains(MARKER)
}

/// The `src/layout.rs` of a crate whose C types are `layouts`, or `None`
/// when no type is listed: such a crate has no such file.
pub fn module(layouts: &Layouts) -> Option<String> {
    if layouts.is_empty() {
        return None;
    }
    let mut out = format!("{MODULE_HEAD}{NUMBERS_START}");
    for ty in &layouts.types {
        let name = rust_name(&ty.name);
        out.push_str(&format!(
            "    pub mod {name} {{\n        pub const WHOLE: [usize; 2] = [{}, {}];\n",
            ty.size, ty.align
        ));
        if let Some(fields) = &ty.fields {
            out.push_str("        pub mod at {\n");
            for field in fields {
                if let FieldPlace::At { offset, size } = field.place {
                    let size = size.map_or_else(|| "crate::layout::OPEN".into(), |s| s.to_string());
                    out.push_str(&format!(
                        "            pub const {}: [usize; 2] = [{offset}, {size}];\n",
                        rust_name(&field.name)
                    ));
                }
            }
            out.push_str("        }\n");
        }
        out.push_str("    }\n");
        for alias in &ty.aliases {
            out.push_str(&format!(
                "    pub use self::{name} as {};\n",
                rust_name(alias)
            ));
        }
    }
    out.push_str("}\n");
    Some(out)
}

/// Whether `text` is a `src/layout.rs` the harness wrote, for whatever
/// types: today's check or an older one, then nothing but names and
/// numbers. A copy that holds anything else was edited by hand.
pub fn is_harness_module(text: &str) -> bool {
    let Some(at) = text.find(&format!("\n{NUMBERS_START}")) else {
        return false;
    };
    let (head, numbers) = text.split_at(at + 1);
    let known = head == MODULE_HEAD
        || PAST_HEAD_DIGESTS.contains(&hash::bytes_hash(head.as_bytes()).as_str());
    known && numbers.ends_with("}\n") && numbers.lines().skip(1).all(is_number_line)
}

/// One line of the module after `pub mod c {`, in one of the few forms
/// [`module`] writes.
fn is_number_line(line: &str) -> bool {
    let name = |n: &str| {
        let n = n.strip_prefix("r#").unwrap_or(n);
        !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let number = |n: &str| {
        n == "crate::layout::OPEN" || (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let line = line.trim_start_matches(' ');
    if line == "}" {
        return true;
    }
    if let Some(module) = line.strip_prefix("pub mod ") {
        return module.strip_suffix(" {").is_some_and(name);
    }
    if let Some(alias) = line.strip_prefix("pub use self::") {
        return alias
            .strip_suffix(';')
            .and_then(|a| a.split_once(" as "))
            .is_some_and(|(a, b)| name(a) && name(b));
    }
    line.strip_prefix("pub const ")
        .and_then(|l| l.strip_suffix("];"))
        .and_then(|l| l.split_once(": [usize; 2] = ["))
        .and_then(|(n, numbers)| Some((n, numbers.split_once(", ")?)))
        .is_some_and(|(n, (a, b))| name(n) && number(a) && number(b))
}

/// The names a check may use, read from a `src/layout.rs` ([`module`]).
pub(crate) fn names_in(module: &str) -> Vec<String> {
    let numbers = module
        .split_once(&format!("\n{NUMBERS_START}"))
        .map_or("", |(_, numbers)| numbers);
    numbers
        .lines()
        .filter_map(|line| {
            let name = line
                .strip_prefix("    pub mod ")
                .and_then(|l| l.strip_suffix(" {"))
                .or_else(|| {
                    line.strip_prefix("    pub use self::")
                        .and_then(|l| l.strip_suffix(';'))
                        .and_then(|l| l.split_once(" as "))
                        .map(|(_, alias)| alias)
                })?;
            Some(name.trim_start_matches("r#").to_string())
        })
        .collect()
}

/// The numbers of a made-up piece's C, for this crate's tests: a struct of
/// two fields, one of each other shape a line can have.
#[cfg(test)]
pub(crate) fn sample() -> Layouts {
    use harness_core::layouts::FieldLayout;
    let at = |name: &str, offset, size| FieldLayout {
        name: name.into(),
        place: FieldPlace::At {
            offset,
            size: Some(size),
        },
        in_unnamed: false,
    };
    let ty = |name: &str, size, align, fields| TypeLayout {
        name: name.into(),
        c_words: None,
        aliases: vec![],
        size,
        align,
        fields,
    };
    Layouts {
        types: vec![
            TypeLayout {
                c_words: Some("struct pair_s".into()),
                aliases: vec!["pair_s".into(), "Couple".into()],
                ..ty("Pair", 16, 8, Some(vec![at("len", 0, 4), at("data", 8, 8)]))
            },
            ty("Big", 95968, 8, None),
            ty(
                "Mixed",
                12,
                4,
                Some(vec![
                    FieldLayout {
                        in_unnamed: true,
                        ..at("type", 0, 4)
                    },
                    FieldLayout {
                        name: "flags".into(),
                        place: FieldPlace::Bits,
                        in_unnamed: false,
                    },
                    FieldLayout {
                        name: "rest".into(),
                        place: FieldPlace::At {
                            offset: 12,
                            size: None,
                        },
                        in_unnamed: false,
                    },
                ]),
            ),
        ],
        plain: vec![("U32".into(), 4), ("size_t".into(), 8)],
        left_out: vec!["Mixed.odd".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_lists_types_and_says_what_to_do() {
        let text = section(&sample());
        assert!(asked(&text));
        let list = text
            .strip_prefix(&format!("{MARKER}{LEAD}\n"))
            .and_then(|t| t.strip_suffix(&format!("{RULES}\n")))
            .expect("the lead, the list, the rules");
        assert_eq!(
            list,
            "- Pair (struct pair_s; also Couple): size 16, alignment 8\n    \
             len: at 0, size 4\n    data: at 8, size 8\n\
             - Big: size 95968, alignment 8; fields not listed\n\
             - Mixed: size 12, alignment 4\n    \
             type: at 0, size 4 (inside an unnamed member)\n    \
             flags: a bit-field, no offset of its own\n    \
             rest: at 12, an array of no stated length\n\
             Sizes of the other named types those fields are made of: U32 4, size_t 8.\n\
             The compiler gave no number for: Mixed.odd.\n"
        );
    }

    #[test]
    fn no_type_no_section_and_no_module() {
        assert_eq!(section(&Layouts::default()), "");
        assert_eq!(module(&Layouts::default()), None);
        // Sizes and refusals alone are no types.
        let bare = Layouts {
            types: vec![],
            ..sample()
        };
        assert_eq!(section(&bare), "");
        assert_eq!(module(&bare), None);
        assert!(!asked("[C SOURCE] src/a.c\n    [LAYOUTS]\n"));
    }

    #[test]
    fn the_module_holds_the_numbers_and_is_known_again() {
        let text = module(&sample()).expect("a module");
        let numbers = text.strip_prefix(MODULE_HEAD).expect("the check first");
        assert_eq!(
            numbers,
            "pub mod c {\n    pub mod Pair {\n        \
             pub const WHOLE: [usize; 2] = [16, 8];\n        pub mod at {\n            \
             pub const len: [usize; 2] = [0, 4];\n            \
             pub const data: [usize; 2] = [8, 8];\n        }\n    }\n    \
             pub use self::Pair as pair_s;\n    pub use self::Pair as Couple;\n    \
             pub mod Big {\n        pub const WHOLE: [usize; 2] = [95968, 8];\n    }\n    \
             pub mod Mixed {\n        pub const WHOLE: [usize; 2] = [12, 4];\n        \
             pub mod at {\n            pub const r#type: [usize; 2] = [0, 4];\n            \
             pub const rest: [usize; 2] = [12, crate::layout::OPEN];\n        }\n    }\n}\n"
        );
        assert_eq!(
            names_in(&text),
            ["Pair", "pair_s", "Couple", "Big", "Mixed"]
        );
        assert!(is_harness_module(&text));
        // Anything else in it is not the harness's.
        for edited in [
            text.replace("[16, 8]", "[16, 8 + 1]"),
            text.replace("    pub mod Big {\n", "    pub mod Big { fn f() {} }\n"),
            text.replace("macro_rules! not_listed", "macro_rules! never_listed"),
            format!("{text}pub fn extra() {{}}\n"),
            MODULE_HEAD.to_string(),
            String::new(),
        ] {
            assert!(!is_harness_module(&edited));
        }
    }

    /// Names a piece that starts threads may not write get words of their
    /// own, and no other section does.
    #[test]
    fn names_a_threaded_piece_may_not_write_get_a_way_out() {
        assert!(!section(&sample()).contains("[THREADS]"));
        let mut layouts = sample();
        layouts.types[0].fields.as_mut().unwrap()[0].name = "envelope".into();
        let text = section(&layouts);
        let words = text
            .split_once("layout.\nOnly if")
            .expect("after the rules")
            .1;
        assert!(words.contains("[THREADS]"), "{words}");
        assert!(words.contains("the C field `Pair.envelope`"), "{words}");
        assert!(!words.contains("cannot be compared"), "{words}");
        layouts.types[1].name = "env_t".into();
        let text = section(&layouts);
        assert!(
            text.contains("mirrors `env_t` cannot be compared"),
            "{text}"
        );
        assert!(text.ends_with("with care.\n"));
    }

    /// The model's Rust is refused unsafe code by words; the module's text
    /// stands under `forbid(unsafe_code)`.
    #[test]
    fn the_module_has_no_unsafe_code() {
        assert!(!harness_core::worth_knowing::code_only(MODULE_HEAD).contains("unsafe"));
    }
}
