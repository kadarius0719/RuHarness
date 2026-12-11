//! Constant tables the harness carries itself (the one rule).
//!
//! A piece whose C is mostly a large constant table (cmark's `entities.inc`:
//! two arrays, 22 345 numbers) made the model spend its whole answer copying
//! numbers. A table that this module proves it can convert EXACTLY is instead
//! copied by the harness into the piece's crate (`src/tables.rs`, written by
//! [`tables_rs`]), its values are left out of the C the model is shown
//! ([`elide`]), and the model uses it by name. Anything this module cannot
//! prove stays in the request as it always was: exact or nothing.
//!
//! A file-scope definition is carried ([`carried_tables`]) only when ALL of
//! these hold:
//! - its file parses with no error anywhere;
//! - the declaration is a direct child of the translation unit (not inside
//!   any preprocessor construct, not in a function);
//! - its specifiers are exactly `static`, `const` and one type of
//!   [`rust_type_of`]'s map, and nothing else (no attributes, no other
//!   qualifier);
//! - it declares exactly one one-dimensional array of a plain name, whose
//!   size is absent or a number equal to the number of values;
//! - its initializer is a flat list of integer literals, each optionally
//!   negated (comments between them are fine);
//! - every literal is a decimal, hex or octal integer with an optional
//!   `u`/`l` suffix, and every value fits the Rust element type (no
//!   wrapping); a `char` table only when every value is in 0..=127;
//! - it has at least [`CARRIED_TABLE_MIN_VALUES`] values;
//! - across every file given: no other candidate has the same upper-cased
//!   name, no file `#define`s or `#undef`s its name, `static`, `const` or a
//!   word of its type, and no file `typedef`s a word of its type.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The fewest values a table must have to be carried: a small table costs
/// the model little to copy and stays in the request as it is.
pub const CARRIED_TABLE_MIN_VALUES: usize = 512;

/// The format number in the first line of every [`tables_rs`] text: a later
/// format can coexist with this one by its own number.
pub const TABLES_RS_FORMAT: u32 = 1;

/// One value of a carried table, as parsed from its C literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableValue {
    /// The value (negated when the C wrote `-` before the literal).
    pub value: i128,
    /// The C literal was written in hex (`0x`/`0X`): it is printed in hex.
    pub hex: bool,
}

/// A constant table of the C that the harness carries itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedTable {
    /// The C name (`cmark_entities`).
    pub c_name: String,
    /// The Rust name: the C name in ASCII upper case (`CMARK_ENTITIES`).
    pub rust_name: String,
    /// The C element type, whitespace-normalised (`unsigned char`).
    pub c_type: String,
    /// The Rust element type (`u8`).
    pub rust_type: &'static str,
    /// The file the table is defined in, project-relative, as given.
    pub file: String,
    /// The 1-based line the definition starts on.
    pub line: usize,
    /// The byte range strictly between the initializer's braces.
    pub body: Range<usize>,
    /// The values, in order.
    pub values: Vec<TableValue>,
}

/// The Rust element type of a whitespace-normalised C type spelling, for
/// the types whose width is the same on every platform. `char` maps to `u8`
/// (its signedness varies; [`carried_tables`] then demands values in
/// 0..=127). `long`, `unsigned long` and `size_t` are not here: their width
/// differs by platform.
pub fn rust_type_of(c_type: &str) -> Option<&'static str> {
    Some(match c_type {
        "unsigned char" | "uint8_t" | "char" => "u8",
        "signed char" | "int8_t" => "i8",
        "unsigned short" | "uint16_t" => "u16",
        "short" | "int16_t" => "i16",
        "unsigned int" | "unsigned" | "uint32_t" => "u32",
        "int" | "int32_t" => "i32",
        "unsigned long long" | "uint64_t" => "u64",
        "long long" | "int64_t" => "i64",
        _ => return None,
    })
}

/// The inclusive value range of a Rust element type [`rust_type_of`] gives.
fn range_of(rust_type: &str) -> (i128, i128) {
    match rust_type {
        "u8" => (0, i128::from(u8::MAX)),
        "i8" => (i128::from(i8::MIN), i128::from(i8::MAX)),
        "u16" => (0, i128::from(u16::MAX)),
        "i16" => (i128::from(i16::MIN), i128::from(i16::MAX)),
        "u32" => (0, i128::from(u32::MAX)),
        "i32" => (i128::from(i32::MIN), i128::from(i32::MAX)),
        "u64" => (0, i128::from(u64::MAX)),
        "i64" => (i128::from(i64::MIN), i128::from(i64::MAX)),
        // Unreachable for a type of the map; an empty range refuses it.
        _ => (1, 0),
    }
}

/// The tables the harness carries out of `sources` (`(project-relative
/// path, bytes)` of every file a request shows), in source order: the order
/// of `sources`, then position in the file. The rule is the module's.
pub fn carried_tables(sources: &[(&str, &[u8])]) -> Vec<CarriedTable> {
    let mut banned: BTreeSet<String> = BTreeSet::new();
    let mut candidates: Vec<CarriedTable> = Vec::new();
    for (path, bytes) in sources {
        banned.extend(preprocessor_names(bytes));
        let Some(tree) = parse(bytes) else {
            continue;
        };
        let root = tree.root_node();
        banned.extend(typedef_names(root, bytes));
        if root.has_error() {
            continue;
        }
        let mut cursor = root.walk();
        for decl in root.named_children(&mut cursor) {
            if decl.kind() == "declaration" {
                if let Some(table) = candidate(decl, path, bytes) {
                    candidates.push(table);
                }
            }
        }
    }
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    for table in &candidates {
        *names.entry(table.rust_name.clone()).or_default() += 1;
    }
    candidates
        .into_iter()
        .filter(|t| names.get(&t.rust_name) == Some(&1))
        .filter(|t| {
            let mut words = vec![t.c_name.as_str(), "static", "const"];
            words.extend(t.c_type.split(' '));
            !words.iter().any(|w| banned.contains(*w))
        })
        .collect()
}

/// `bytes` with the body of each of `tables` (all of this file, from
/// [`carried_tables`]) replaced by ` /* N values not shown */ `, so the text
/// reads `= { /* 2125 values not shown */ };`. Everything else byte for byte;
/// no table, the bytes as they are.
pub fn elide(bytes: &[u8], tables: &[&CarriedTable]) -> Vec<u8> {
    let mut sorted: Vec<&&CarriedTable> = tables.iter().collect();
    sorted.sort_by_key(|t| t.body.start);
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    for table in sorted {
        let body = &table.body;
        if body.start < at || body.end > bytes.len() || body.start > body.end {
            // Not a body of these bytes: never cut what was not proved.
            continue;
        }
        out.extend_from_slice(&bytes[at..body.start]);
        out.extend_from_slice(
            format!(" /* {} values not shown */ ", table.values.len()).as_bytes(),
        );
        at = body.end;
    }
    out.extend_from_slice(&bytes[at..]);
    out
}

/// `mutants` less those whose span lies inside the body of one of `tables`
/// in the mutant's own file: the harness copies such a table itself, so a
/// planted bug in it tests for a miscopy that can no longer happen. With no
/// table, `mutants` as they are.
pub fn outside_tables(
    mutants: Vec<harness_core::driver::Mutant>,
    tables: &[CarriedTable],
) -> Vec<harness_core::driver::Mutant> {
    if tables.is_empty() {
        return mutants;
    }
    mutants
        .into_iter()
        .filter(|m| {
            !tables
                .iter()
                .any(|t| t.file == m.file && m.start < t.body.end && m.end > t.body.start)
        })
        .collect()
}

/// One value in the number form of [`tables_rs`] and the request: `0x` and
/// upper-case hex digits when the C wrote hex, else decimal; `-N` when
/// negative.
pub fn render_value(v: TableValue) -> String {
    let sign = if v.value < 0 { "-" } else { "" };
    let magnitude = v.value.unsigned_abs();
    if v.hex {
        format!("{sign}0x{magnitude:X}")
    } else {
        format!("{sign}{magnitude}")
    }
}

/// The C declaration a table is shown as: `static const uint32_t
/// cmark_entities[2125]` (the size is the number of values).
pub fn c_declaration(table: &CarriedTable) -> String {
    format!(
        "static const {} {}[{}]",
        table.c_type,
        table.c_name,
        table.values.len()
    )
}

/// The harness-owned `src/tables.rs` of a piece with carried tables
/// (format 1): a header, then each table as a `pub(crate) static`, 12 values
/// to a line, printed from the parsed values (never copied text).
pub fn tables_rs(tables: &[CarriedTable]) -> String {
    let mut out = format!(
        "// RuHarness tables, format {TABLES_RS_FORMAT}. Copied from this piece's C by the \
         harness, value for value.\n\
         // Not written by a model and not for editing: the harness writes this file itself.\n\
         #![allow(dead_code)]\n"
    );
    for table in tables {
        out.push_str(&format!(
            "\n/// C: `{}` ({}:{})\npub(crate) static {}: [{}; {}] = [\n",
            c_declaration(table),
            printable_path(&table.file),
            table.line,
            table.rust_name,
            table.rust_type,
            table.values.len()
        ));
        for row in table.values.chunks(12) {
            let cells: Vec<String> = row
                .iter()
                .map(|v| format!("{},", render_value(*v)))
                .collect();
            out.push_str("    ");
            out.push_str(&cells.join(" "));
            out.push('\n');
        }
        out.push_str("];\n");
    }
    out
}

/// A path as one printable-ASCII line (a doc comment must not be broken by
/// a newline or a control byte in a file name).
fn printable_path(path: &str) -> String {
    path.chars().filter(|c| (' '..='~').contains(c)).collect()
}

/// Parse C bytes with tree-sitter (`None` only when the grammar cannot load
/// or the parser gives up, which carries nothing).
fn parse(bytes: &[u8]) -> Option<tree_sitter::Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_c::LANGUAGE.into()).ok()?;
    parser.parse(bytes, None)
}

/// The text of `node`.
fn text<'a>(node: tree_sitter::Node, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

/// The table `decl` (a direct child of the translation unit) defines, when
/// it meets every per-declaration condition of the rule.
fn candidate(decl: tree_sitter::Node, path: &str, src: &[u8]) -> Option<CarriedTable> {
    let ty = decl.child_by_field_name("type")?;
    let mut statics = 0;
    let mut consts = 0;
    let mut declarators = Vec::new();
    let mut cursor = decl.walk();
    for child in decl.named_children(&mut cursor) {
        match child.kind() {
            _ if child == ty => {}
            "storage_class_specifier" if text(child, src) == "static" => statics += 1,
            "type_qualifier" if text(child, src) == "const" => consts += 1,
            "init_declarator" => declarators.push(child),
            "comment" => {}
            _ => return None,
        }
    }
    if statics != 1 || consts != 1 || declarators.len() != 1 {
        return None;
    }
    let c_type = text(ty, src)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let rust_type = rust_type_of(&c_type)?;
    let init = declarators[0];
    let array = init.child_by_field_name("declarator")?;
    let list = init.child_by_field_name("value")?;
    if array.kind() != "array_declarator" || list.kind() != "initializer_list" {
        return None;
    }
    let name = array.child_by_field_name("declarator")?;
    if name.kind() != "identifier" {
        return None;
    }
    let c_name = text(name, src).to_string();
    if c_name.is_empty()
        || c_name.chars().all(|c| c == '_')
        || !c_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let size = array.child_by_field_name("size");
    let mut array_cursor = array.walk();
    if array
        .named_children(&mut array_cursor)
        .any(|c| c != name && Some(c) != size)
    {
        return None;
    }
    let values = list_values(list, src)?;
    if let Some(size) = size {
        if size.kind() != "number_literal" {
            return None;
        }
        let (n, _) = parse_literal(text(size, src))?;
        if usize::try_from(n).ok()? != values.len() {
            return None;
        }
    }
    if values.len() < CARRIED_TABLE_MIN_VALUES {
        return None;
    }
    let (lo, hi) = if c_type == "char" {
        (0, 127)
    } else {
        range_of(rust_type)
    };
    if values.iter().any(|v| v.value < lo || v.value > hi) {
        return None;
    }
    // The braces themselves are the list's first and last children.
    let open = list.child(0)?;
    let close = list.child(list.child_count().checked_sub(1)?)?;
    if open.kind() != "{" || close.kind() != "}" {
        return None;
    }
    Some(CarriedTable {
        rust_name: c_name.to_ascii_uppercase(),
        c_name,
        c_type,
        rust_type,
        file: path.to_string(),
        line: decl.start_position().row + 1,
        body: open.end_byte()..close.start_byte(),
        values,
    })
}

/// The values of a flat initializer list of integer literals, each
/// optionally negated; `None` for anything else in it.
fn list_values(list: tree_sitter::Node, src: &[u8]) -> Option<Vec<TableValue>> {
    let mut values = Vec::new();
    let mut cursor = list.walk();
    for item in list.named_children(&mut cursor) {
        match item.kind() {
            "comment" => {}
            "number_literal" => {
                // tree-sitter may fold a leading `-` into the literal.
                let literal = text(item, src);
                let value = match literal.strip_prefix('-') {
                    Some(rest) => {
                        let (value, hex) = parse_literal(rest.trim_start())?;
                        TableValue { value: -value, hex }
                    }
                    None => {
                        let (value, hex) = parse_literal(literal)?;
                        TableValue { value, hex }
                    }
                };
                values.push(value);
            }
            "unary_expression" => {
                let op = item.child_by_field_name("operator")?;
                let arg = item.child_by_field_name("argument")?;
                if op.kind() != "-" || arg.kind() != "number_literal" {
                    return None;
                }
                // Nothing but the sign and the literal (no comment between).
                if item.named_child_count() != 1 {
                    return None;
                }
                let (value, hex) = parse_literal(text(arg, src))?;
                values.push(TableValue { value: -value, hex });
            }
            _ => return None,
        }
    }
    Some(values)
}

/// `(value, written in hex)` of a C integer literal: decimal, hex
/// (`0x`/`0X`) or octal (a leading `0`), with an optional `u`/`l` suffix of
/// a form C allows. `None` for anything else (floats, exponents, `'` digit
/// separators, `0b`, a value past `u64::MAX`).
pub fn parse_literal(literal: &str) -> Option<(i128, bool)> {
    let digits_end = literal.trim_end_matches(['u', 'U', 'l', 'L']).len();
    let (body, suffix) = literal.split_at(digits_end);
    let suffix_ok = matches!(
        suffix,
        "" | "u"
            | "U"
            | "l"
            | "L"
            | "ul"
            | "uL"
            | "Ul"
            | "UL"
            | "lu"
            | "lU"
            | "Lu"
            | "LU"
            | "ll"
            | "LL"
            | "ull"
            | "uLL"
            | "Ull"
            | "ULL"
            | "llu"
            | "llU"
            | "LLu"
            | "LLU"
    );
    if !suffix_ok || body.is_empty() {
        return None;
    }
    let (digits, radix, hex) =
        if let Some(h) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
            (h, 16, true)
        } else if body.len() > 1 && body.starts_with('0') {
            (&body[1..], 8, false)
        } else {
            (body, 10, false)
        };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = u64::from_str_radix(digits, radix).ok()?;
    Some((i128::from(value), hex))
}

/// Every name a `#define` (object-like or function-like) or an `#undef` of
/// `bytes` names, read from the text (so a file that does not parse is read
/// too): a line whose first token is `#`, then `define` or `undef`.
/// Backslash-newline splices are joined first, as the preprocessor does.
fn preprocessor_names(bytes: &[u8]) -> BTreeSet<String> {
    let text = String::from_utf8_lossy(bytes)
        .replace("\\\r\n", "")
        .replace("\\\n", "");
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest
            .strip_prefix("define")
            .or_else(|| rest.strip_prefix("undef"))
        else {
            continue;
        };
        if !rest.starts_with([' ', '\t']) {
            continue;
        }
        let name: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

/// Every type name a `typedef` anywhere in the tree declares (a header's
/// own `typedef short uint32_t;` would make the type map wrong).
fn typedef_names(node: tree_sitter::Node, src: &[u8]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![node];
    while let Some(at) = stack.pop() {
        if at.kind() == "type_definition" {
            let mut cursor = at.walk();
            for declarator in at.children_by_field_name("declarator", &mut cursor) {
                let mut inner = vec![declarator];
                while let Some(d) = inner.pop() {
                    if matches!(d.kind(), "type_identifier" | "primitive_type") {
                        out.insert(text(d, src).to_string());
                    }
                    let mut c = d.walk();
                    inner.extend(d.named_children(&mut c));
                }
            }
        }
        let mut cursor = at.walk();
        stack.extend(at.named_children(&mut cursor));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list of `n` values `start, start+1, …` written as `form` gives.
    fn list(n: usize, form: impl Fn(usize) -> String) -> String {
        (0..n).map(form).collect::<Vec<_>>().join(", ")
    }

    /// The tables of one file `src/t.c` holding `src`.
    fn tables(src: &str) -> Vec<CarriedTable> {
        carried_tables(&[("src/t.c", src.as_bytes())])
    }

    /// A 520-value decimal table declared with `head` (`static const int t`).
    fn table_with(head: &str) -> String {
        format!("{head}[520] = {{ {} }};\n", list(520, |i| i.to_string()))
    }

    #[test]
    fn a_uint32_hex_table_is_carried_value_for_value() {
        let values = list(2125, |i| format!("0x{:X}", i * 0x1000 + 7));
        let src = format!(
            "/* gen */\n#define ENT_MIN 2\n\nstatic const uint32_t cmark_entities[2125] = {{\n  \
             {values}\n}};\nint f(void) {{ return 1; }}\n"
        );
        let got = tables(&src);
        assert_eq!(got.len(), 1);
        let t = &got[0];
        assert_eq!(t.c_name, "cmark_entities");
        assert_eq!(t.rust_name, "CMARK_ENTITIES");
        assert_eq!(t.c_type, "uint32_t");
        assert_eq!(t.rust_type, "u32");
        assert_eq!(t.line, 4);
        assert_eq!(t.values.len(), 2125);
        assert_eq!(
            t.values[1],
            TableValue {
                value: 0x1007,
                hex: true
            }
        );
        let elided = String::from_utf8(elide(src.as_bytes(), &[t])).unwrap();
        assert!(elided.contains(
            "static const uint32_t cmark_entities[2125] = { /* 2125 values not shown */ };\n"
        ));
        assert!(elided.ends_with("int f(void) { return 1; }\n"));
        assert!(elided.starts_with("/* gen */\n#define ENT_MIN 2\n"));
    }

    #[test]
    fn an_unsigned_char_table_with_explicit_size_is_carried() {
        let src = format!(
            "static const unsigned   char cmark_entity_text[600] = {{\n{}\n}};\n",
            list(600, |i| format!("0x{:X}", i % 256))
        );
        let got = tables(&src);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].c_type, "unsigned char");
        assert_eq!(got[0].rust_type, "u8");
        assert_eq!(got[0].values[255].value, 255);
    }

    #[test]
    fn the_size_may_be_absent_and_comments_and_a_trailing_comma_are_fine() {
        let src = format!(
            "static const short t[] = {{ /* first */ {}, /* last */ -7, }};\n",
            list(600, |i| format!("{i}"))
        );
        let got = tables(&src);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].values.len(), 601);
        assert_eq!(got[0].values[600].value, -7);
    }

    #[test]
    fn the_emitted_numbers_read_back_as_the_parsed_values() {
        // Every literal form: decimal, hex (both cases), octal, suffixes,
        // negatives; comments inside; a trailing comma.
        let forms = |i: usize| match i % 7 {
            0 => format!("{i}"),
            1 => format!("0x{i:x}"),
            2 => format!("0X{i:X}u"),
            3 => format!("0{i:o}"),
            4 => format!("-{i}"),
            5 => format!("{i}LL"),
            _ => format!("-0x{i:X} /* n */"),
        };
        let src = format!("static const int64_t t[] = {{ {}, }};\n", list(700, forms));
        let got = tables(&src);
        assert_eq!(got.len(), 1);
        let rs = tables_rs(&got);
        let start = rs.find("= [\n").unwrap() + 4;
        let end = rs.rfind("];").unwrap();
        let reread: Vec<i128> = rs[start..end]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (neg, s) = s.strip_prefix('-').map_or((false, s), |r| (true, r));
                let v = parse_literal(s).unwrap().0;
                if neg {
                    -v
                } else {
                    v
                }
            })
            .collect();
        let want: Vec<i128> = got[0].values.iter().map(|v| v.value).collect();
        assert_eq!(reread, want);
        // And the C read the same: octal 0{i:o} is i.
        assert_eq!(want[3], 3);
        assert_eq!(want[4], -4);
        assert_eq!(want[6], -6);
        for line in rs[start..end].lines() {
            assert!(line.starts_with("    ") && line.ends_with(','), "{line}");
            assert!(line.split(", ").count() <= 12, "{line}");
        }
    }

    /// Format 1, pinned: a change to this text is a new format.
    #[test]
    fn golden_tables_rs_format_1() {
        let t = CarriedTable {
            c_name: "small".into(),
            rust_name: "SMALL".into(),
            c_type: "uint16_t".into(),
            rust_type: "u16",
            file: "src/x.inc".into(),
            line: 3,
            body: 0..0,
            values: (0..14)
                .map(|i| TableValue {
                    value: i * 300,
                    hex: i % 2 == 1,
                })
                .collect(),
        };
        let mut u = t.clone();
        u.c_name = "neg".into();
        u.rust_name = "NEG".into();
        u.c_type = "signed char".into();
        u.rust_type = "i8";
        u.line = 9;
        u.values = vec![
            TableValue {
                value: -1,
                hex: false,
            },
            TableValue {
                value: -16,
                hex: true,
            },
        ];
        assert_eq!(
            tables_rs(&[t, u]),
            "// RuHarness tables, format 1. Copied from this piece's C by the harness, value for value.\n\
             // Not written by a model and not for editing: the harness writes this file itself.\n\
             #![allow(dead_code)]\n\
             \n\
             /// C: `static const uint16_t small[14]` (src/x.inc:3)\n\
             pub(crate) static SMALL: [u16; 14] = [\n    \
             0, 0x12C, 600, 0x384, 1200, 0x5DC, 1800, 0x834, 2400, 0xA8C, 3000, 0xCE4,\n    \
             3600, 0xF3C,\n\
             ];\n\
             \n\
             /// C: `static const signed char neg[2]` (src/x.inc:9)\n\
             pub(crate) static NEG: [i8; 2] = [\n    \
             -1, -0x10,\n\
             ];\n"
        );
    }

    #[test]
    fn a_file_with_a_parse_error_carries_nothing() {
        let src = format!("{}int f( {{\n", table_with("static const int t"));
        assert!(tables(&src).is_empty());
        assert_eq!(tables(&table_with("static const int t")).len(), 1);
    }

    #[test]
    fn a_table_inside_a_preprocessor_block_or_a_function_is_not_carried() {
        let src = format!("#ifdef X\n{}#endif\n", table_with("static const int t"));
        assert!(tables(&src).is_empty());
        let src = format!("void f(void) {{\n{}}}\n", table_with("static const int t"));
        assert!(tables(&src).is_empty());
    }

    #[test]
    fn the_specifiers_must_be_exactly_static_const_and_a_mapped_type() {
        for head in [
            "const int t",
            "static int t",
            "static const volatile int t",
            "static const long t",
            "static const unsigned long t",
            "static const size_t t",
            "static const myint t",
            "__attribute__((aligned(4))) static const int t",
            "static const float t",
            "extern const int t",
        ] {
            assert!(tables(&table_with(head)).is_empty(), "{head}");
        }
        for (head, ty) in [
            ("static const int t", "i32"),
            ("const static unsigned t", "u32"),
            ("static int const t", "i32"),
            ("static const unsigned short t", "u16"),
            ("static const int16_t t", "i16"),
            ("static const long long t", "i64"),
            ("static const unsigned long long t", "u64"),
        ] {
            let got = tables(&table_with(head));
            assert_eq!(got.len(), 1, "{head}");
            assert_eq!(got[0].rust_type, ty, "{head}");
        }
    }

    #[test]
    fn exactly_one_one_dimensional_array_of_a_plain_name() {
        let vals = list(520, |i| i.to_string());
        for src in [
            format!("static const int a[520] = {{ {vals} }}, b[520] = {{ {vals} }};\n"),
            format!("static const int t[2][260] = {{ {vals} }};\n"),
            format!("static const int *t[520] = {{ {vals} }};\n"),
            format!("static const int t[521] = {{ {vals} }};\n"),
            format!("static const int t[N] = {{ {vals} }};\n"),
        ] {
            assert!(tables(&src).is_empty(), "{}", &src[..40]);
        }
    }

    #[test]
    fn only_a_flat_list_of_integer_literals_is_carried() {
        let vals = list(519, |i| i.to_string());
        for extra in [
            "[3] = 4", "{1}", "N", "(int)4", "+4", "~4", "1 + 2", "1.5", "1e3", "0b101", "1'000",
            "'a'", "08", "4z",
        ] {
            let src = format!("static const int t[] = {{ {vals}, {extra} }};\n");
            assert!(tables(&src).is_empty(), "{extra}");
        }
        let src = format!("static const int t[] = {{ {vals},\n#if X\n 1,\n#endif\n 2 }};\n");
        assert!(tables(&src).is_empty());
    }

    #[test]
    fn a_value_out_of_the_types_range_is_not_carried() {
        let vals = list(519, |i| (i % 100).to_string());
        for (ty, bad) in [
            ("uint8_t", "256"),
            ("uint8_t", "-1"),
            ("int8_t", "128"),
            ("int8_t", "-129"),
            ("uint32_t", "0x100000000"),
            ("int", "0xFFFFFFFF"),
            ("uint64_t", "18446744073709551616"),
            ("char", "128"),
            ("char", "-1"),
        ] {
            let src = format!("static const {ty} t[] = {{ {vals}, {bad} }};\n");
            assert!(tables(&src).is_empty(), "{ty} {bad}");
        }
        let src = format!("static const char t[] = {{ {vals}, 127 }};\n");
        assert_eq!(tables(&src)[0].rust_type, "u8");
        let src = format!("static const int8_t t[] = {{ {vals}, -128 }};\n");
        assert_eq!(tables(&src).len(), 1);
    }

    #[test]
    fn a_small_table_is_not_carried() {
        let src = format!(
            "static const int t[{n}] = {{ {} }};\n",
            list(CARRIED_TABLE_MIN_VALUES - 1, |i| i.to_string()),
            n = CARRIED_TABLE_MIN_VALUES - 1
        );
        assert!(tables(&src).is_empty());
        let src = format!(
            "static const int t[] = {{ {} }};\n",
            list(CARRIED_TABLE_MIN_VALUES, |i| i.to_string())
        );
        assert_eq!(tables(&src).len(), 1);
    }

    #[test]
    fn two_candidates_with_the_same_upper_cased_name_are_both_dropped() {
        let a = table_with("static const int Tab");
        let b = table_with("static const int TAB");
        let got = carried_tables(&[("a.c", a.as_bytes()), ("b.c", b.as_bytes())]);
        assert!(got.is_empty());
        let c = table_with("static const int other");
        let got = carried_tables(&[("a.c", a.as_bytes()), ("c.c", c.as_bytes())]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].file, "a.c");
        assert_eq!(got[1].file, "c.c");
    }

    #[test]
    fn a_define_or_undef_of_a_word_of_the_table_in_any_file_refuses_it() {
        let t = table_with("static const uint32_t tab");
        for header in [
            "#define tab other\n",
            "#  define static\n",
            "#define const /* nothing */\n",
            "#define uint32_t int\n",
            "#undef tab\n",
            "#define tab(x) x\n",
            "#define \\\n  uint32_t short\n",
        ] {
            let got = carried_tables(&[("h.h", header.as_bytes()), ("t.c", t.as_bytes())]);
            assert!(got.is_empty(), "{header}");
        }
        // Even from a file that does not parse.
        let broken = "#define tab 1\nint f( {\n";
        assert!(carried_tables(&[("b.h", broken.as_bytes()), ("t.c", t.as_bytes())]).is_empty());
        // Another name is fine.
        let other = "#define TAB_SIZE 520\n#define tabx 1\n";
        assert_eq!(
            carried_tables(&[("h.h", other.as_bytes()), ("t.c", t.as_bytes())]).len(),
            1
        );
    }

    #[test]
    fn a_typedef_of_a_word_of_the_type_refuses_it() {
        let t = table_with("static const uint32_t tab");
        let header = "typedef unsigned short uint32_t;\n";
        assert!(carried_tables(&[("h.h", header.as_bytes()), ("t.c", t.as_bytes())]).is_empty());
    }

    #[test]
    fn elide_leaves_every_other_byte_alone() {
        let a = table_with("static const int a");
        let b = table_with("static const int b");
        let src = format!("int x;\n{a}/* mid */\n{b}int y;\n");
        let got = tables(&src);
        assert_eq!(got.len(), 2);
        let refs: Vec<&CarriedTable> = got.iter().collect();
        let out = String::from_utf8(elide(src.as_bytes(), &refs)).unwrap();
        assert_eq!(
            out,
            "int x;\nstatic const int a[520] = { /* 520 values not shown */ };\n/* mid */\n\
             static const int b[520] = { /* 520 values not shown */ };\nint y;\n"
        );
        assert_eq!(elide(src.as_bytes(), &[]), src.as_bytes());
    }
}
