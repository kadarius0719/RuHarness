//! Mutation-site discovery for driver adequacy (docs/M4-DESIGN.md §5.4, R5).
//!
//! [`mutants`] is a pure function of one `.c` file's bytes: every site of
//! every operator class, sorted by byte offset, with no RNG and no I/O. The
//! oracle samples from this list ([`harness_core::driver::sample_mutants`])
//! and runs the sampled mutants against a generated driver.
//!
//! Operator classes (the `operator` field of [`Mutant`]); raise
//! `harness_core::driver::DRIVER_RULES` when an operator changes:
//!
//! | operator | site | replacement |
//! |---|---|---|
//! | `arith` | binary `+ - * / %` | `+`↔`-`, `*`→`/`, `/`→`*`, `%`→`*` |
//! | `relational` | binary `< <= > >= == !=` | `<`→`<=`, `<=`→`<`, `>`→`>=`, `>=`→`>`, `==`↔`!=` |
//! | `logical` | binary `&& \|\|` | `&&`↔`\|\|` |
//! | `bitwise` | binary `& \| ^` | `&`→`\|`, `\|`→`&`, `^`→`&` |
//! | `shift` | binary `<< >>` | `<<`↔`>>` |
//! | `literal` | decimal / hex integer literal | `n`→`n+1`, suffix and format kept |
//! | `literal-zero` | the same literal, when `n` ≠ 0 | `n`→`0`, suffix and prefix kept (a flag passed as `1` flips; `n+1` alone cannot kill it — the lz4 run of 2026-10-27) |
//! | `not-delete` | unary `!x` | `x` |
//! | `cast-delete` | `(T)x` | `x` |
//! | `signedness` | `unsigned`/`signed` keyword of a body declaration; plain `char` there | `unsigned`↔`signed`; `char`→`unsigned char` |
//! | `table-element` | integer literal that is an entry of an initializer list: any literal in a FILE-SCOPE list (`function` = `""`), and in a function body the entries themselves | every bit of `n` flipped, within the 8, 16, 32 or 64 bits the value needs (`0`→`255`, `128`→`127`); format and suffix kept. A body's entry gets this one mutant, not `literal` and `literal-zero`: a table is read through masks as often as by value, and `n+1` changes one low bit such code may never read (re2c's `yybm[c] & 64`; the cmark run of 2026-12-09) |
//! | `string-literal` | first content byte of a body string literal, when ASCII alphanumeric | next alnum, wrapping `z`→`a`, `Z`→`A`, `9`→`0` |
//!
//! Scope rules:
//! - every class applies inside function bodies, and such sites carry the
//!   enclosing function's (raw) name; at file scope only `table-element`
//!   applies;
//! - the code of every branch of an `#if`/`#ifdef`/`#elif`/`#else` group is
//!   mutated (since 2026-12-19), never a directive line, a group's
//!   condition or name, or a `#define`: a mutant in a branch this build
//!   drops compiles to the very same code as the original and is thrown out
//!   by the oracle's compare (Trivial Compiler Equivalence), which stays
//!   the judge of "made no difference" (zstd's pool.c, zstd_lazy.c: whole
//!   pieces inside `#if` groups, their test programs never measured
//!   before);
//! - what the parser could not read (a tree-sitter `ERROR` node) is walked as
//!   everything else is (since 2026-12-21): the parser puts whole functions it
//!   did read inside one, at worst the whole file (zstd's cover.c, whose
//!   function head stands once in each branch of an `#if`, and
//!   zstd_compress.c: no place found in either). Whose body the code it left
//!   loose there lies in is told without the grammar
//!   (`harness_core::c_code`); a condition or a `#define` it spread out is
//!   still a directive line, and never mutated.
//!   A site read wrong costs nothing: what is planted is a change of the
//!   text, and the compiler and the compare judge it.
//!
//! Integer literals: the unsigned digit part is incremented, keeping any
//! sign token tree-sitter folded into the literal, the `0x`/`0X` prefix, the
//! hex-digit case and the `u`/`l` suffix. Octal (`0NN`), binary, floating and
//! digit-separated literals, and any value that would exceed `u64::MAX`, are
//! not sites.

use harness_core::driver::Mutant;
use harness_core::error::Error;

/// Every mutation site of the `.c` file `rel_path` (repo-relative, recorded
/// verbatim in each [`Mutant::file`]), sorted by start offset (ties by end,
/// operator, replacement). `Err` only when tree-sitter cannot parse at all.
pub fn mutants(rel_path: &str, source: &[u8]) -> Result<Vec<Mutant>, Error> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_c::LANGUAGE.into())
        .map_err(|e| Error::Invariant(format!("tree-sitter C grammar mismatch: {e}")))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| Error::parse(rel_path, "tree-sitter parse failed"))?;
    let mut sites = Sites {
        file: rel_path,
        src: source,
        line_starts: line_starts(source),
        directives: harness_core::c_code::directive_spans(source),
        bodies: if tree.root_node().has_error() {
            harness_core::c_code::function_bodies(source)
        } else {
            Vec::new()
        },
        out: Vec::new(),
    };
    sites.visit(tree.root_node(), None);
    let mut out = sites.out;
    out.sort_by(|a, b| {
        (a.start, a.end, &a.operator, &a.replacement).cmp(&(
            b.start,
            b.end,
            &b.operator,
            &b.replacement,
        ))
    });
    out.dedup();
    Ok(out)
}

/// Byte offsets at which each line starts (line 1 starts at 0).
fn line_starts(src: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(
        src.iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .map(|(i, _)| i + 1),
    );
    starts
}

/// Whether `node`, at file scope as the parser read it, can only be code of
/// a function whose head it could not read. An expression statement is
/// not: a macro call on a line of its own (`DECLARE(3);`) is one.
fn is_loose_code(node: tree_sitter::Node) -> bool {
    let kind = node.kind();
    kind.ends_with("_statement") && kind != "expression_statement"
}

/// The site collector for one file.
struct Sites<'a> {
    file: &'a str,
    src: &'a [u8],
    line_starts: Vec<usize>,
    /// The file's directives ([`harness_core::c_code::directive_spans`]):
    /// no site is ever inside one.
    directives: Vec<std::ops::Range<usize>>,
    /// The bodies of its functions as a reader without a grammar finds them
    /// ([`harness_core::c_code::function_bodies`]), for a file the parser
    /// did not read cleanly; none for one it did, whose tree says it all.
    bodies: Vec<harness_core::c_code::Body>,
    out: Vec<Mutant>,
}

/// The code of an `#if`-group node's branch (`preproc_if`, `preproc_ifdef`,
/// `preproc_elif`, `preproc_elifdef`, `preproc_else`): its named children
/// but the condition and the name; a nested `#elif`/`#else` is one of them.
/// Empty for any other preprocessor node (a directive, a `#define`).
fn branch_code(node: tree_sitter::Node) -> Vec<tree_sitter::Node> {
    let group = matches!(
        node.kind(),
        "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_elifdef" | "preproc_else"
    );
    let mut code = Vec::new();
    let mut cursor = node.walk();
    if group && cursor.goto_first_child() {
        loop {
            let field = cursor.field_name();
            let child = cursor.node();
            if child.is_named() && !matches!(field, Some("condition" | "name")) {
                code.push(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    code
}

impl Sites<'_> {
    /// 1-based line of byte `offset`.
    fn line_of(&self, offset: usize) -> u32 {
        let idx = self.line_starts.partition_point(|s| *s <= offset);
        u32::try_from(idx).unwrap_or(u32::MAX)
    }

    fn push(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
        operator: &str,
        function: &str,
    ) {
        let next = self.directives.partition_point(|d| d.end <= start);
        if self.directives.get(next).is_some_and(|d| d.start < end) {
            return;
        }
        self.out.push(Mutant {
            file: self.file.to_string(),
            start,
            end,
            replacement: replacement.to_string(),
            operator: operator.to_string(),
            line: self.line_of(start),
            function: function.to_string(),
            was: String::from_utf8_lossy(self.src.get(start..end).unwrap_or_default()).into_owned(),
        });
    }

    fn text(&self, node: tree_sitter::Node) -> &str {
        node.utf8_text(self.src).unwrap_or("")
    }

    /// The name of the function whose body `node` lies in, as the reader
    /// without a grammar says; `None` when it lies in none.
    fn enclosing(&self, node: tree_sitter::Node) -> Option<String> {
        self.bodies
            .iter()
            .find(|b| b.span.start <= node.start_byte() && node.end_byte() <= b.span.end)
            .map(|b| b.name.clone())
    }

    /// The code between the head and the body of a definition not read
    /// cleanly. Macro calls with no `;` on the lines above a function run
    /// together with it and with the next one (zstd_opt.c's
    /// `GEN_ZSTD_BT_GET_ALL_MATCHES(noDict)`): the parser takes the first
    /// for a head, the last function's body for its body, and all the code
    /// between for the declarations of old-style parameters.
    fn run_together(
        &mut self,
        definition: tree_sitter::Node,
        body: Option<tree_sitter::Node>,
        name: &str,
    ) {
        let mut cursor = definition.walk();
        let between: Vec<tree_sitter::Node> = definition
            .children(&mut cursor)
            .filter(|c| Some(*c) != body)
            .filter(|c| c.kind() == "declaration" || c.is_error())
            .collect();
        for node in between {
            let own = self.enclosing(node);
            self.visit(node, Some(own.as_deref().unwrap_or(name)));
        }
    }

    /// Walk `node`; `function` is the enclosing function's name inside a
    /// body, `None` at file scope.
    fn visit(&mut self, node: tree_sitter::Node, function: Option<&str>) {
        let kind = node.kind();
        if node.is_missing() {
            return;
        }
        if kind.starts_with("preproc_") {
            // A branch's code, never its condition or name, never another
            // directive.
            for child in branch_code(node) {
                self.visit(child, function);
            }
            return;
        }
        if kind == "function_definition" {
            // The signature and parameter list are never mutated; only the
            // body is, attributed to this function.
            let body = node.child_by_field_name("body");
            let name = crate::function_name(node, self.src)
                .or_else(|| self.enclosing(body?))
                .unwrap_or_default();
            if node.has_error() {
                self.run_together(node, body, &name);
            }
            if let Some(body) = body {
                self.visit(body, Some(&name));
            }
            return;
        }
        // Code the parser left at file scope, its function never closed or
        // never recognised: it is still a function's.
        let mut loose = None;
        if function.is_none() && !node.is_error() {
            loose = self.enclosing(node);
            if loose.is_none() && is_loose_code(node) {
                loose = Some(String::new());
            }
        }
        let function = function.or(loose.as_deref());
        match function {
            None => {
                if kind == "declaration" {
                    self.file_scope_tables(node);
                    return;
                }
            }
            Some(f) => self.body_site(node, f),
        }
        let mut cursor = node.walk();
        let children: Vec<tree_sitter::Node> = node.children(&mut cursor).collect();
        for child in children {
            self.visit(child, function);
        }
    }

    /// Sites anchored at `node` itself, inside the body of `function`.
    fn body_site(&mut self, node: tree_sitter::Node, function: &str) {
        match node.kind() {
            "binary_expression" => {
                let Some(op) = node.child_by_field_name("operator") else {
                    return;
                };
                if let Some((operator, replacement)) = binary_swap(op.kind()) {
                    self.push(
                        op.start_byte(),
                        op.end_byte(),
                        replacement,
                        operator,
                        function,
                    );
                }
            }
            "unary_expression" => {
                if let Some(op) = node.child_by_field_name("operator") {
                    if op.kind() == "!" {
                        self.push(op.start_byte(), op.end_byte(), "", "not-delete", function);
                    }
                }
            }
            "cast_expression" => {
                if let Some(value) = node.child_by_field_name("value") {
                    // A single space keeps the neighbouring tokens apart
                    // (`return(int)x` → `return x`, `a-(int)-b` → `a- -b`).
                    self.push(
                        node.start_byte(),
                        value.start_byte(),
                        " ",
                        "cast-delete",
                        function,
                    );
                }
            }
            "number_literal" if is_table_element(node) => {
                if let Some(flipped) = flip_int_literal(self.text(node)) {
                    self.push(
                        node.start_byte(),
                        node.end_byte(),
                        &flipped,
                        "table-element",
                        function,
                    );
                }
            }
            "number_literal" => {
                if let Some(bumped) = bump_int_literal(self.text(node)) {
                    self.push(
                        node.start_byte(),
                        node.end_byte(),
                        &bumped,
                        "literal",
                        function,
                    );
                }
                if let Some(zeroed) = zero_int_literal(self.text(node)) {
                    self.push(
                        node.start_byte(),
                        node.end_byte(),
                        &zeroed,
                        "literal-zero",
                        function,
                    );
                }
            }
            "declaration" => self.signedness(node, function),
            "string_literal" => self.string_first_char(node, function),
            _ => {}
        }
    }

    /// `signedness` sites of a body declaration's type.
    fn signedness(&mut self, decl: tree_sitter::Node, function: &str) {
        let Some(ty) = decl.child_by_field_name("type") else {
            return;
        };
        match ty.kind() {
            "sized_type_specifier" => {
                let mut cursor = ty.walk();
                let keywords: Vec<(usize, usize, &str)> = ty
                    .children(&mut cursor)
                    .filter_map(|c| match c.kind() {
                        "unsigned" => Some((c.start_byte(), c.end_byte(), "signed")),
                        "signed" => Some((c.start_byte(), c.end_byte(), "unsigned")),
                        _ => None,
                    })
                    .collect();
                for (start, end, replacement) in keywords {
                    self.push(start, end, replacement, "signedness", function);
                }
            }
            "primitive_type" if self.text(ty) == "char" => {
                self.push(
                    ty.start_byte(),
                    ty.end_byte(),
                    "unsigned char",
                    "signedness",
                    function,
                );
            }
            _ => {}
        }
    }

    /// `string-literal` site: the first content byte, when alphanumeric.
    fn string_first_char(&mut self, lit: tree_sitter::Node, function: &str) {
        let text = self.text(lit).as_bytes();
        let Some(quote) = text.iter().position(|b| *b == b'"') else {
            return;
        };
        let offset = lit.start_byte() + quote + 1;
        // The content must be non-empty: the byte is not the closing quote.
        if offset + 1 >= lit.end_byte() {
            return;
        }
        if let Some(next) = self.src.get(offset).and_then(|b| next_alnum(*b)) {
            self.push(
                offset,
                offset + 1,
                &char::from(next).to_string(),
                "string-literal",
                function,
            );
        }
    }

    /// `table-element` sites of a file-scope declaration: integer literals
    /// inside the initializer lists of its declarators (designator indices
    /// excluded — they select a slot, they are not an element).
    fn file_scope_tables(&mut self, decl: tree_sitter::Node) {
        let mut cursor = decl.walk();
        let inits: Vec<tree_sitter::Node> = decl
            .children(&mut cursor)
            .filter(|c| c.kind() == "init_declarator")
            .filter_map(|c| c.child_by_field_name("value"))
            .filter(|v| v.kind() == "initializer_list")
            .collect();
        for list in inits {
            self.table_literals(list);
        }
    }

    fn table_literals(&mut self, node: tree_sitter::Node) {
        let kind = node.kind();
        if node.is_missing() || kind.ends_with("_designator") {
            return;
        }
        if kind.starts_with("preproc_") {
            for child in branch_code(node) {
                self.table_literals(child);
            }
            return;
        }
        if kind == "number_literal" {
            if let Some(flipped) = flip_int_literal(self.text(node)) {
                self.push(
                    node.start_byte(),
                    node.end_byte(),
                    &flipped,
                    "table-element",
                    "",
                );
            }
            return;
        }
        let mut cursor = node.walk();
        let children: Vec<tree_sitter::Node> = node.children(&mut cursor).collect();
        for child in children {
            self.table_literals(child);
        }
    }
}

/// `(operator class, replacement)` for a binary operator token.
fn binary_swap(op: &str) -> Option<(&'static str, &'static str)> {
    Some(match op {
        "+" => ("arith", "-"),
        "-" => ("arith", "+"),
        "*" => ("arith", "/"),
        "/" => ("arith", "*"),
        "%" => ("arith", "*"),
        "<" => ("relational", "<="),
        "<=" => ("relational", "<"),
        ">" => ("relational", ">="),
        ">=" => ("relational", ">"),
        "==" => ("relational", "!="),
        "!=" => ("relational", "=="),
        "&&" => ("logical", "||"),
        "||" => ("logical", "&&"),
        "&" => ("bitwise", "|"),
        "|" => ("bitwise", "&"),
        "^" => ("bitwise", "&"),
        "<<" => ("shift", ">>"),
        ">>" => ("shift", "<<"),
        _ => return None,
    })
}

/// The next ASCII alphanumeric byte, wrapping within each class.
fn next_alnum(b: u8) -> Option<u8> {
    match b {
        b'z' => Some(b'a'),
        b'Z' => Some(b'A'),
        b'9' => Some(b'0'),
        b'a'..=b'y' | b'A'..=b'Y' | b'0'..=b'8' => Some(b + 1),
        _ => None,
    }
}

/// Whether the integer literal `node`, inside a function body, is an entry
/// of an initializer list (a table the function declares: `static const
/// unsigned char yybm[] = { 0, 128, … }`): the literal itself, or under a
/// sign, parentheses or a cast, directly in the list. A designator's index
/// selects a slot and is not an entry.
fn is_table_element(node: tree_sitter::Node) -> bool {
    let mut at = node;
    while let Some(parent) = at.parent() {
        match parent.kind() {
            "initializer_list" => return true,
            "initializer_pair" => {
                // `[3] = 5`, `.x = 5`: only the value side is an entry.
                if parent.child_by_field_name("value") != Some(at) {
                    return false;
                }
            }
            // `{ 16 KB }`: the parser cannot place the number beside a macro.
            "unary_expression" | "parenthesized_expression" | "cast_expression" | "ERROR" => {}
            _ => return false,
        }
        at = parent;
    }
    false
}

/// The `table-element` replacement of an integer literal: every bit of its
/// value flipped, within the narrowest of 8, 16, 32 or 64 bits that holds
/// the value (`0` → `255`, `128` → `127`, `0x8000` → `0x7fff`), the sign,
/// prefix, hex-digit case and suffix kept. `None` for a literal
/// [`bump_int_literal`] would not take.
///
/// Why a flip and not `n+1`: a table entry is read through whatever its
/// code makes of it, often a mask (`yybm[c] & 64`, re2c's bitmaps). `n+1`
/// changes one low bit, which such code may never read: the mutant then
/// behaves exactly as the original and no test program can tell them apart
/// (the cmark run of 2026-12-09, `scanners.c`: 10 of 11 survivors were
/// `128` → `129` in such tables). A flip changes every bit any reader of the
/// entry can look at, so a test program that reaches the entry sees it.
pub(crate) fn flip_int_literal(text: &str) -> Option<String> {
    bump_int_literal(text)?;
    let (sign, rest) = match text.strip_prefix('-') {
        Some(r) => ("-", r.trim_start()),
        None => ("", text),
    };
    let digits_end = rest.trim_end_matches(['u', 'U', 'l', 'L']).len();
    let (body, suffix) = rest.split_at(digits_end);
    let (prefix, digits, radix) = match body.strip_prefix("0x").or_else(|| body.strip_prefix("0X"))
    {
        Some(h) => (&body[..2], h, 16),
        None => ("", body, 10),
    };
    let value = u64::from_str_radix(digits, radix).ok()?;
    let mask = [0xFF_u64, 0xFFFF, 0xFFFF_FFFF]
        .into_iter()
        .find(|m| value <= *m)
        .unwrap_or(u64::MAX);
    let flipped = value ^ mask;
    let rendered = if radix == 16 {
        if digits.chars().any(|c| c.is_ascii_uppercase()) {
            format!("{flipped:X}")
        } else {
            format!("{flipped:x}")
        }
    } else {
        flipped.to_string()
    };
    Some(format!("{sign}{prefix}{rendered}{suffix}"))
}

/// `n` → `n+1` for a decimal or hex integer literal, keeping a leading sign,
/// the prefix, the hex-digit case and the suffix. `None` for anything else.
pub(crate) fn bump_int_literal(text: &str) -> Option<String> {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(r) => ("-", r.trim_start()),
        None => ("", text),
    };
    let digits_end = rest.trim_end_matches(['u', 'U', 'l', 'L']).len();
    let (body, suffix) = rest.split_at(digits_end);
    let suffix_ok = matches!(
        suffix.to_ascii_lowercase().as_str(),
        "" | "u" | "l" | "ul" | "lu" | "ll" | "ull" | "llu"
    );
    if !suffix_ok || body.is_empty() {
        return None;
    }
    let (prefix, digits, radix) = if let Some(h) = body.strip_prefix("0x") {
        ("0x", h, 16)
    } else if let Some(h) = body.strip_prefix("0X") {
        ("0X", h, 16)
    } else {
        ("", body, 10)
    };
    let valid = !digits.is_empty()
        && digits.chars().all(|c| c.is_digit(radix))
        // A leading 0 with more digits is octal in C.
        && !(radix == 10 && digits.len() > 1 && digits.starts_with('0'));
    if !valid {
        return None;
    }
    let value = u128::from_str_radix(digits, radix).ok()? + 1;
    if value > u128::from(u64::MAX) {
        return None;
    }
    let rendered = if radix == 16 {
        if digits.chars().any(|c| c.is_ascii_uppercase()) {
            format!("{value:X}")
        } else {
            format!("{value:x}")
        }
    } else {
        value.to_string()
    };
    Some(format!("{sign}{prefix}{rendered}{suffix}"))
}

/// The `literal-zero` replacement of an integer literal: `0` with the
/// literal's prefix and suffix kept (`7u` → `0u`, `0x1F` → `0x0`); `None`
/// for a literal `bump_int_literal` would not take, and for a literal that
/// is already zero (its `literal` mutant, `1`, is the flip).
pub(crate) fn zero_int_literal(text: &str) -> Option<String> {
    bump_int_literal(text)?;
    let rest = text.strip_prefix('-').map(str::trim_start).unwrap_or(text);
    let digits_end = rest.trim_end_matches(['u', 'U', 'l', 'L']).len();
    let (body, suffix) = rest.split_at(digits_end);
    let (prefix, digits) = match body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        Some(h) => (&body[..2], h),
        None => ("", body),
    };
    if digits.chars().all(|c| c == '0') {
        return None;
    }
    Some(format!("{prefix}0{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(operator, line, function, original text, replacement)` per mutant.
    fn describe(src: &str) -> Vec<(String, u32, String, String, String)> {
        mutants("src/t.c", src.as_bytes())
            .expect("parses")
            .into_iter()
            .map(|m| {
                (
                    m.operator.clone(),
                    m.line,
                    m.function.clone(),
                    src[m.start..m.end].to_string(),
                    m.replacement.clone(),
                )
            })
            .collect()
    }

    fn ops(src: &str, operator: &str) -> Vec<(String, String)> {
        describe(src)
            .into_iter()
            .filter(|d| d.0 == operator)
            .map(|d| (d.3, d.4))
            .collect()
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect()
    }

    #[test]
    fn arith_swaps_binary_operators_only() {
        let src = "int f(int a, int b) { return -a + b - a * b / a % b; }\n";
        assert_eq!(
            ops(src, "arith"),
            pairs(&[("+", "-"), ("-", "+"), ("*", "/"), ("/", "*"), ("%", "*")])
        );
    }

    #[test]
    fn relational_logical_bitwise_and_shift() {
        let src = "int f(int a, int b) {\n  int r = (a < b) + (a <= b) + (a > b) + (a >= b) + (a == b) + (a != b);\n\
                   r += (a && b) + (a || b) + (a & b) + (a | b) + (a ^ b) + (a << 1) + (a >> 1);\n  return r;\n}\n";
        assert_eq!(
            ops(src, "relational"),
            pairs(&[
                ("<", "<="),
                ("<=", "<"),
                (">", ">="),
                (">=", ">"),
                ("==", "!="),
                ("!=", "==")
            ])
        );
        assert_eq!(ops(src, "logical"), pairs(&[("&&", "||"), ("||", "&&")]));
        assert_eq!(
            ops(src, "bitwise"),
            pairs(&[("&", "|"), ("|", "&"), ("^", "&")])
        );
        assert_eq!(ops(src, "shift"), pairs(&[("<<", ">>"), (">>", "<<")]));
    }

    #[test]
    fn literals_keep_format_and_suffix() {
        let src =
            "unsigned long f(void) { return 0 + 7u + 0x1F + 0xffUL + 10LL + 017 + 1.5 + 0b1; }\n";
        assert_eq!(
            ops(src, "literal"),
            pairs(&[
                ("0", "1"),
                ("7u", "8u"),
                ("0x1F", "0x20"),
                ("0xffUL", "0x100UL"),
                ("10LL", "11LL")
            ])
        );
        assert_eq!(bump_int_literal("18446744073709551615"), None);
        assert_eq!(bump_int_literal("-3"), Some("-4".into()));
        assert_eq!(bump_int_literal("1e3"), None);
        assert_eq!(bump_int_literal("1'000"), None);
        // The zero mutant: every nonzero literal, format kept; a zero has
        // none (its +1 is the flip); what bump refuses, zero refuses.
        assert_eq!(
            ops(src, "literal-zero"),
            pairs(&[
                ("7u", "0u"),
                ("0x1F", "0x0"),
                ("0xffUL", "0x0UL"),
                ("10LL", "0LL")
            ])
        );
        assert_eq!(zero_int_literal("-3"), Some("0".into()));
        assert_eq!(zero_int_literal("0"), None);
        assert_eq!(zero_int_literal("0x0"), None);
        assert_eq!(zero_int_literal("1e3"), None);
        assert_eq!(zero_int_literal("1'000"), None);
    }

    /// A flag passed as a constant `1`: `n+1` is behaviour-preserving, the
    /// zero mutant flips it — the lz4 wall of 2026-10-27 (LOREM_genBuffer).
    #[test]
    fn a_constant_flag_gets_a_mutant_that_flips_it() {
        let src = "int g(int first); int f(void) { return g(1); }\n";
        assert_eq!(ops(src, "literal"), pairs(&[("1", "2")]));
        assert_eq!(ops(src, "literal-zero"), pairs(&[("1", "0")]));
    }

    #[test]
    fn not_and_cast_deletion() {
        let src = "int f(int a) { return !a + (int)(unsigned)a; }\n";
        assert_eq!(ops(src, "not-delete"), pairs(&[("!", "")]));
        assert_eq!(
            ops(src, "cast-delete"),
            pairs(&[("(int)", " "), ("(unsigned)", " ")])
        );
    }

    #[test]
    fn signedness_flips_body_declarations_only() {
        let src = "unsigned g;\nint f(unsigned p) {\n  unsigned int a = p;\n  signed char s = 1;\n  char c = 2;\n  long z = 3;\n  for (unsigned i = 0; i < 2; i++) a += i;\n  return a + s + c + z;\n}\n";
        let found: Vec<(String, u32)> = describe(src)
            .into_iter()
            .filter(|d| d.0 == "signedness")
            .map(|d| (format!("{}->{}", d.3, d.4), d.1))
            .collect();
        assert_eq!(
            found,
            vec![
                ("unsigned->signed".to_string(), 3),
                ("signed->unsigned".to_string(), 4),
                ("char->unsigned char".to_string(), 5),
                ("unsigned->signed".to_string(), 7),
            ]
        );
    }

    #[test]
    fn table_elements_are_initializer_literals_and_every_bit_flips() {
        let src = "static const int t[2][2] = {{1, 0x10}, {[1] = 5, -3}};\nstatic int x = 4;\n\
                   int f(void) { static const int local[] = {9}; return t[0][0] + local[0] + x; }\n";
        let tables: Vec<(String, String, String)> = describe(src)
            .into_iter()
            .filter(|d| d.0 == "table-element")
            .map(|d| (d.2, d.3, d.4))
            .collect();
        assert_eq!(
            tables,
            vec![
                (String::new(), "1".to_string(), "254".to_string()),
                (String::new(), "0x10".to_string(), "0xef".to_string()),
                (String::new(), "5".to_string(), "250".to_string()),
                (String::new(), "-3".to_string(), "-252".to_string()),
                // A function's own table is a table too, attributed to it.
                ("f".to_string(), "9".to_string(), "246".to_string()),
            ]
        );
        // ... and its entry is that one site: no `n+1`, no `n → 0`.
        assert!(!describe(src)
            .iter()
            .any(|d| d.0.starts_with("literal") && d.3 == "9"));
        // The index of `t[0][0]` and `local[0]` is an ordinary literal.
        assert!(describe(src)
            .iter()
            .any(|d| d.0 == "literal" && d.2 == "f" && d.3 == "0"));
    }

    /// The cmark run of 2026-12-09: re2c writes each scanner's character
    /// classes as a bitmap in the function (`yybm[c] & 64`), and `128` →
    /// `129` changed a bit no code reads. Every bit of an entry flips; what
    /// is not an entry (a slot's index, an operand, an argument, the mask in
    /// the code) keeps its own operators.
    #[test]
    fn a_functions_bitmap_entries_flip_and_only_entries_do() {
        let src = "int g(int);\nint f(int c) {\n  static const unsigned char yybm[] = \
                   {0, 128, 0x40, [3] = 64, (unsigned char)7, -2};\n  \
                   int a[2] = {1 + 2, g(5)};\n  return (yybm[c] & 64) + a[0];\n}\n";
        assert_eq!(
            ops(src, "table-element"),
            pairs(&[
                ("0", "255"),
                ("128", "127"),
                ("0x40", "0xbf"),
                ("64", "191"),
                ("7", "248"),
                ("-2", "-253"),
            ])
        );
        let plain: Vec<String> = ops(src, "literal").into_iter().map(|d| d.0).collect();
        assert_eq!(plain, ["3", "2", "1", "2", "5", "64", "0"]);
    }

    #[test]
    fn a_flip_stays_within_the_width_the_value_needs() {
        for (from, to) in [
            ("0", "255"),
            ("255", "0"),
            ("1u", "254u"),
            ("256", "65279"),
            ("0x8000", "0x7fff"),
            ("0XFFFF", "0X0"),
            ("0x10000", "0xfffeffff"),
            ("0x100000000ULL", "0xfffffffeffffffffULL"),
            ("-1", "-254"),
        ] {
            assert_eq!(flip_int_literal(from).as_deref(), Some(to), "{from}");
        }
        for not in ["017", "1.5", "0b1", "1'000", "x"] {
            assert_eq!(flip_int_literal(not), None, "{not}");
        }
    }

    #[test]
    fn string_literal_first_char_wraps_within_its_class() {
        let src = "const char *f(int i) {\n  if (i == 1) return \"zebra\";\n  if (i == 2) return \"Zulu\";\n  if (i == 3) return \"9lives\";\n  if (i == 4) return \"%d\";\n  return L\"abc\" \"\";\n}\n";
        assert_eq!(
            ops(src, "string-literal"),
            pairs(&[("z", "a"), ("Z", "A"), ("9", "0"), ("a", "b")])
        );
    }

    #[test]
    fn sites_carry_function_and_line_and_skip_directives() {
        let src = "#define TWICE(x) ((x) + (x))\n#if 1 + 1\nint dead(int a) { return a + 1; }\n#endif\n\
                   static int helper(int a)\n{\n  return a - 1;\n}\nint api(int a) {\n#ifdef FAST\n  a = a * 2;\n#endif\n  return helper(a) + 2;\n}\n";
        let found = describe(src);
        let branch = |op: &str, line: u32, f: &str, from: &str, to: &str| {
            (
                op.to_string(),
                line,
                f.to_string(),
                from.to_string(),
                to.to_string(),
            )
        };
        // The code inside the `#if` and `#ifdef` branches (lines 3 and 11),
        // never the `#define` or the condition `1 + 1`.
        assert_eq!(
            found[..3],
            [
                branch("arith", 3, "dead", "+", "-"),
                branch("literal", 3, "dead", "1", "2"),
                branch("literal-zero", 3, "dead", "1", "0"),
            ]
        );
        assert_eq!(
            found[6..9],
            [
                branch("arith", 11, "api", "*", "/"),
                branch("literal", 11, "api", "2", "3"),
                branch("literal-zero", 11, "api", "2", "0"),
            ]
        );
        let found: Vec<_> = found[3..6].iter().chain(&found[9..]).cloned().collect();
        assert_eq!(
            found,
            vec![
                (
                    "arith".to_string(),
                    7,
                    "helper".to_string(),
                    "-".to_string(),
                    "+".to_string()
                ),
                (
                    "literal".to_string(),
                    7,
                    "helper".to_string(),
                    "1".to_string(),
                    "2".to_string()
                ),
                (
                    "literal-zero".to_string(),
                    7,
                    "helper".to_string(),
                    "1".to_string(),
                    "0".to_string()
                ),
                (
                    "arith".to_string(),
                    13,
                    "api".to_string(),
                    "+".to_string(),
                    "-".to_string()
                ),
                (
                    "literal".to_string(),
                    13,
                    "api".to_string(),
                    "2".to_string(),
                    "3".to_string()
                ),
                (
                    "literal-zero".to_string(),
                    13,
                    "api".to_string(),
                    "2".to_string(),
                    "0".to_string()
                ),
            ]
        );
    }

    #[test]
    fn mutants_are_sorted_deterministic_and_apply_cleanly() {
        let src = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../targets/zopfli/src/zopfli/katajainen.c"),
        )
        .expect("katajainen.c");
        let a = mutants("src/zopfli/katajainen.c", &src).expect("parses");
        let b = mutants("src/zopfli/katajainen.c", &src).expect("parses");
        assert_eq!(a, b);
        assert!(a.len() > 50, "{} sites", a.len());
        assert!(a.windows(2).all(|w| w[0].start <= w[1].start));
        assert!(a
            .iter()
            .any(|m| m.function == "ZopfliLengthLimitedCodeLengths"));
        assert!(a.iter().any(|m| m.function == "BoundaryPM"));
        for m in &a {
            let mutated = m.apply(&src).expect("span fits");
            assert_ne!(mutated, src, "{m:?} changes nothing");
            assert_eq!(m.file, "src/zopfli/katajainen.c");
        }
    }

    /// zstd's pool.c (the run of 2026-12-19): every function inside `#ifdef
    /// … #else … #endif`, so no bug was planted and its test program was
    /// never measured. Every branch's code is planted now, never a
    /// condition, a name or a `#define`; which branch the build compiles is
    /// the compare's to find (a bug in a dropped one compiles to the same
    /// code).
    #[test]
    fn sites_inside_conditional_branches_are_planted() {
        let src = "#define LIMIT (1 + 2)\n#ifdef THREADS\nint f(int x) { return x + 1; }\n\
                   #elif LEVEL > 3\nint f(int x) { return x - 1; }\n#else\nint f(int x) { return x; }\n\
                   #endif\nint g(int y) { return y * 2; }\n\
                   #if 0\nstatic const int t[] = {7};\n#endif\n";
        let found: Vec<(String, u32, String, String)> = describe(src)
            .into_iter()
            .map(|d| (d.0, d.1, d.2, d.3))
            .collect();
        let want: Vec<(&str, u32, &str, &str)> = vec![
            ("arith", 3, "f", "+"),
            ("literal", 3, "f", "1"),
            ("literal-zero", 3, "f", "1"),
            ("arith", 5, "f", "-"),
            ("literal", 5, "f", "1"),
            ("literal-zero", 5, "f", "1"),
            ("literal", 9, "g", "2"),
            ("literal-zero", 9, "g", "2"),
            ("arith", 9, "g", "*"),
            ("table-element", 11, "", "7"),
        ];
        let mut want: Vec<(String, u32, String, String)> = want
            .into_iter()
            .map(|(o, l, f, t)| (o.to_string(), l, f.to_string(), t.to_string()))
            .collect();
        let mut got = found.clone();
        got.sort();
        want.sort();
        assert_eq!(got, want, "{found:?}");
    }

    /// `(line, function, text)` of every site but the zero mutants, which
    /// repeat their number's.
    fn places(src: &str) -> Vec<(u32, String, String)> {
        describe(src)
            .into_iter()
            .filter(|d| d.0 != "literal-zero")
            .map(|d| (d.1, d.2, d.3))
            .collect()
    }

    fn at(want: &[(u32, &str, &str)]) -> Vec<(u32, String, String)> {
        want.iter()
            .map(|(l, f, t)| (*l, (*f).to_string(), (*t).to_string()))
            .collect()
    }

    /// The smallest text of zstd's cover.c that had no place at all (the
    /// run of 2026-12-21): a function's head once in each branch of an
    /// `#if`, each opening a brace, and one brace that closes. The parser
    /// reads every branch, so one brace is never closed and it gives up: all
    /// it read, whatever it is, is inside one parse error.
    #[test]
    fn a_head_in_each_branch_of_an_if_hides_nothing() {
        let src = "#if A\nint f(long a) {\n#else\nint f(int a) {\n#endif\n  return a + 1;\n}\n";
        assert_eq!(places(src), at(&[(6, "f", "+"), (6, "f", "1")]));
    }

    /// The same with functions around it, all in the one parse error; the
    /// condition the error spreads out, the `#define` in a branch and the
    /// head's own numbers still get no site.
    #[test]
    fn a_parse_error_hides_no_function_before_or_after_it() {
        let src = "static const int t[] = {7};\nint e(int b) { return b - 2; }\n\
                   #if (A == 1) || (B > 2)\nstatic int CDECL f(int a[8]) {\n#elif C + 3\n\
                   static int f(long a) {\n#else\n#define D (3 + 4)\nstatic int f(char a) {\n\
                   #endif\n  int r = g(a);\n  if (r == 5) {\n    r = 6;\n  }\n  return r;\n}\n\
                   int h(int b) { return b * 9; }\nstatic const int u[] = {8};\n";
        assert_eq!(
            places(src),
            at(&[
                (1, "", "7"),
                (2, "e", "-"),
                (2, "e", "2"),
                (12, "f", "=="),
                (12, "f", "5"),
                (13, "f", "6"),
                (17, "h", "*"),
                (17, "h", "9"),
                (18, "", "8"),
            ])
        );
    }

    /// The other ways a file of zstd's lost some of its places: a brace
    /// opened in both branches of an `#if` inside a body (fileio.c: 1,870
    /// places of 2,230), macro calls with no `;` that run together with the
    /// functions after them (zstd_opt.c), and a macro after a number
    /// (`16 KB`, in most of the others).
    #[test]
    fn code_the_parser_left_loose_belongs_to_its_function() {
        let split = "int f(int a) {\n  a = a + 1;\n#ifdef W\n  if (a) {\n#else\n  if (!a) {\n\
                     #endif\n    a = 2;\n  }\n  return a - 3;\n}\nint g(int b) { return b * 4; }\n";
        assert_eq!(
            places(split),
            at(&[
                (2, "f", "+"),
                (2, "f", "1"),
                (6, "f", "!"),
                (8, "f", "2"),
                (10, "f", "-"),
                (10, "f", "3"),
                (12, "g", "*"),
                (12, "g", "4"),
            ])
        );
        let run = "GEN(a)\nGEN(b)\n#define ARRAY(x) \\\n  { x, 3 }\nstatic fn\npick(int m)\n{\n  \
                   fn const all[3] = { ARRAY(a) };\n  return all[m - 5];\n}\n\
                   static int g(int b)\n{\n  return b * 4;\n}\n";
        let found = places(run);
        for want in at(&[(8, "pick", "3"), (9, "pick", "-"), (9, "pick", "5")]) {
            assert!(found.contains(&want), "{want:?} in {found:?}");
        }
        assert!(found.iter().any(|p| p.0 == 13), "{found:?}");
        assert!(found.iter().all(|p| p.0 != 4), "a `#define`: {found:?}");
        let sized = "static const int t[] = { 16 KB };\nint f(int a) { return a > (8 KB); }\n";
        assert_eq!(
            places(sized),
            at(&[(1, "", "16"), (2, "f", ">"), (2, "f", "8")])
        );
    }

    /// The two readers agree on this repository's real C: no line that holds
    /// something to change, as the one without a grammar reads it, is left
    /// without a site.
    #[test]
    fn every_line_the_plain_reader_names_has_a_site() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../targets/zopfli/src/zopfli");
        let mut read = 0;
        for entry in std::fs::read_dir(dir).expect("zopfli's folder") {
            let path = entry.expect("entry").path();
            if path.extension().is_none_or(|e| e != "c") {
                continue;
            }
            let src = std::fs::read(&path).expect("a file");
            let lines: std::collections::BTreeSet<u32> = mutants("x.c", &src)
                .expect("parses")
                .iter()
                .map(|m| m.line)
                .collect();
            let named = harness_core::c_code::plantable_lines(&src);
            let without: Vec<&u32> = named.difference(&lines).collect();
            assert!(without.is_empty(), "{}: {without:?}", path.display());
            read += named.len();
        }
        assert!(read > 500, "{read} lines");
    }

    /// A `#define` inside a branch is a directive and gets no site.
    #[test]
    fn a_define_in_a_branch_gets_no_site() {
        let src = "#ifdef X\n#define Y (3 + 4)\n#endif\nint g(int b) { return b; }\n";
        assert_eq!(describe(src), vec![]);
    }
}
