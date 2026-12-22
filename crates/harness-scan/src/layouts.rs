//! Which layouts of a piece's C to ask the compiler for, and how: the text
//! of the probe and the reading of its answer.
//!
//! The harness never works a layout out itself. This module reads one C
//! file as the compiler's preprocessor printed it (`cc -E`, so what this
//! build switches off is already gone), finds which types the file's own
//! code uses, and appends to that same text one constant per number asked
//! for ([`Probe`]):
//!
//! ```c
//! typedef __typeof__(ZSTD_DCtx) ruharness_layout_t0;
//! const unsigned long long ruharness_layout_0_size = sizeof(ruharness_layout_t0);
//! const unsigned long long ruharness_layout_0_at3 = __builtin_offsetof(ruharness_layout_t0, dictID);
//! ```
//!
//! The caller (harness-oracle's `layouts`) compiles it to assembly, where
//! each constant's value stands as a number; nothing is run. Because the
//! compiler gives every number, this module's own reading of the C need not
//! be perfect: a name it misread is a constant the compiler refuses, each
//! on a line of its own, and only that one is left out ([`Probe::refuse`]).
//!
//! **What is listed** ([`wanted`]). The question must stay small, so:
//! - a type the piece's own code names, or one held by value in a type listed
//!   with its fields. Its own code is its `.c` file and the functions written
//!   in the project's headers that it calls (`static` ones, and those they
//!   call) or that it alone compiles: the piece's Rust writes those itself;
//! - a type that a function or variable that code uses is declared to hold,
//!   take or give by value (`g_prefs.level` names no type);
//! - a type reached only through a pointer field, when the piece's C names
//!   both that field and a field of the type (`ctx->next->rep`): the C
//!   looks into it although its name never appears;
//! - with its fields when that code names one of them, or when it is small
//!   ([`LARGE_FIELDS`]) and the project's own; otherwise by size and
//!   alignment alone;
//! - a system type (from the computer's own headers) the C only points to
//!   and never looks into (`FILE *`) is not listed.

use harness_core::layouts::{FieldLayout, FieldPlace, Layouts, TypeLayout};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

/// A type with more fields than this is listed with them only when the
/// piece's C names one of them.
pub const LARGE_FIELDS: usize = 24;

/// The file name the probe's own lines carry in the compiler's messages.
const PROBE_NAME: &str = "ruharness-layout-probe";

/// The start of every name the probe defines.
const PREFIX: &str = "ruharness_layout_";

/// How deep types may be written inside one another before the reading
/// stops (each level is one C declaration inside another).
const MAX_DEPTH: usize = 48;

/// What to ask the compiler about one C file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    types: Vec<WantedType>,
    /// The other named types of the fields asked about, as C writes them.
    plain: Vec<String>,
    /// Types no check could name.
    unnameable: Vec<String>,
}

impl Wanted {
    /// Whether there is nothing to ask.
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}

/// One type to ask about.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WantedType {
    name: String,
    c_words: Option<String>,
    aliases: Vec<String>,
    /// What `__typeof__` is given to name it.
    spelled: String,
    fields: Option<Vec<WantedField>>,
}

/// One field to ask about.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WantedField {
    name: String,
    bits: bool,
    in_unnamed: bool,
}

/// `struct` or `union`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Struct,
    Union,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Struct => "struct",
            Kind::Union => "union",
        }
    }
}

/// A C type, as far as layouts need it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Ty {
    /// A struct or union written out in place: its place in
    /// [`Reading::records`].
    Record(usize),
    /// `struct tag`, `union tag`.
    Tag(Kind, String),
    /// `enum tag`.
    Enum(String),
    /// A typedef's name.
    Name(String),
    Pointer(Box<Ty>),
    Array(Box<Ty>),
    /// Anything else (`int`, a function, a type with no name).
    Other,
}

/// One struct or union definition.
#[derive(Debug)]
struct Record {
    kind: Kind,
    tag: Option<String>,
    /// Defined in one of the computer's own headers.
    system: bool,
    fields: Vec<RawField>,
    /// The parser could not read all of its body.
    broken: bool,
    /// For a type C gives no name, written as a field's type: the type
    /// holding the field, the field, and how many `[0]` lead from it to
    /// this type.
    held_by: Option<(usize, String, usize)>,
}

#[derive(Debug, Clone)]
struct RawField {
    name: String,
    ty: Ty,
    bits: bool,
    in_unnamed: bool,
}

/// Every type definition of a preprocessed file.
#[derive(Debug, Default)]
struct Reading {
    records: Vec<Record>,
    typedefs: BTreeMap<String, Ty>,
    tags: BTreeMap<(Kind, String), usize>,
}

/// What a file's own code names.
#[derive(Debug, Default)]
struct Mentions {
    /// Each type named, in order of first mention, and whether it is ever
    /// named other than as `T *`.
    types: Vec<(Ty, bool)>,
    /// Every field named in code (`x.f`, `p->f`, `.f = `, `offsetof`).
    fields: BTreeSet<String>,
}

/// Per line of the preprocessed text: whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The C file asked about.
    Own,
    /// One of the computer's own headers.
    System,
    /// Another file of the project.
    Project,
    /// There, the declaration of a function or variable the piece's own code
    /// uses ([`own_in_headers`]).
    Declares,
}

/// The types to ask about for the C file `own_file` (its path exactly as
/// the compiler was given it), from `preprocessed`, what `cc -E` printed of
/// it.
pub fn wanted(preprocessed: &str, own_file: &str) -> Wanted {
    let (text, mut origins) = code_lines(preprocessed, own_file);
    let mut parser = tree_sitter::Parser::new();
    if parser
        .set_language(&tree_sitter_c::LANGUAGE.into())
        .is_err()
    {
        return Wanted::default();
    }
    let Some(tree) = parser.parse(text.as_bytes(), None) else {
        return Wanted::default();
    };
    for (rows, origin) in own_in_headers(tree.root_node(), text.as_bytes(), &origins) {
        origins[rows].fill(origin);
    }
    let file = File {
        src: text.as_bytes(),
        origins: &origins,
    };
    let mut reading = Reading::default();
    file.definitions(tree.root_node(), &mut reading, 0);
    let mentions = file.mentions(tree.root_node());
    select(&reading, &mentions)
}

/// The lines of the project's headers that concern the piece, and how.
/// [`Origin::Own`]: every function written there that is the piece's own
/// all the same: one the rest of the program can call (neither `static` nor
/// `inline`: xxhash.c is a header's functions compiled once), one the
/// file's own code calls, and one that any of those calls.
/// [`Origin::Declares`]: the declaration of what that code uses.
pub(crate) fn own_in_headers(
    root: Node,
    src: &[u8],
    origins: &[Origin],
) -> Vec<(Range<usize>, Origin)> {
    // By name; the file's own code first in the queue.
    let mut written: BTreeMap<&str, Node> = BTreeMap::new();
    let mut declared: BTreeMap<&str, Node> = BTreeMap::new();
    let mut queue: Vec<Node> = Vec::new();
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        let rows = lines(node);
        let origin = origins.get(rows.start).copied();
        if origins.get(rows).is_some_and(|o| o.contains(&Origin::Own)) {
            queue.push(node);
        } else if node.kind() == "function_definition" && origin == Some(Origin::Project) {
            if !shared_only(node, src) {
                out.push((lines(node), Origin::Own));
                queue.push(node);
            } else if let Some(name) = declared_name(node, src) {
                written.insert(name, node);
            }
        } else if node.kind() == "declaration" && origin == Some(Origin::Project) {
            if let Some(name) = declared_name(node, src) {
                declared.insert(name, node);
            }
        }
    }
    while let Some(node) = queue.pop() {
        let mut cursor = node.walk();
        let mut more = true;
        while more {
            let here = cursor.node();
            if here.kind() == "identifier" {
                let name = here.utf8_text(src).unwrap_or("");
                if let Some(function) = written.remove(name) {
                    out.push((lines(function), Origin::Own));
                    queue.push(function);
                }
                if let Some(declaration) = declared.remove(name) {
                    out.push((lines(declaration), Origin::Declares));
                }
            }
            more = cursor.goto_first_child();
            while !more {
                if cursor.goto_next_sibling() {
                    more = true;
                } else if !cursor.goto_parent() {
                    break;
                }
            }
        }
    }
    out
}

/// The lines of a node.
pub(crate) fn lines(node: Node) -> Range<usize> {
    node.start_position().row..node.end_position().row + 1
}

/// Whether a function definition is `static` or `inline`: a copy for each
/// file that includes it.
pub(crate) fn shared_only(node: Node, src: &[u8]) -> bool {
    let mut cursor = node.walk();
    let found = node.named_children(&mut cursor).any(|c| {
        c.kind() == "storage_class_specifier"
            && c.utf8_text(src)
                .is_ok_and(|t| t == "static" || t.contains("inline"))
    });
    found
}

/// The name a function definition or a declaration (its first) declares.
pub(crate) fn declared_name<'a>(node: Node, src: &'a [u8]) -> Option<&'a str> {
    let mut at = node.child_by_field_name("declarator")?;
    for _ in 0..MAX_DEPTH {
        if at.kind() == "identifier" {
            return at.utf8_text(src).ok();
        }
        at = at.child_by_field_name("declarator")?;
    }
    None
}

/// The text to parse (each directive line emptied, so line numbers stay),
/// and whose each line is.
pub(crate) fn code_lines(preprocessed: &str, own_file: &str) -> (String, Vec<Origin>) {
    let own_quoted = own_file.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = String::with_capacity(preprocessed.len());
    let mut origins = Vec::new();
    let mut now = Origin::Project;
    for line in preprocessed.split('\n') {
        if let Some((name, flags)) = line_marker(line) {
            now = if name == own_quoted {
                Origin::Own
            } else if flags.split_whitespace().any(|f| f == "3") {
                Origin::System
            } else {
                Origin::Project
            };
        }
        if !line.trim_start().starts_with('#') {
            out.push_str(line);
        }
        out.push('\n');
        origins.push(now);
    }
    (out, origins)
}

/// A line marker of the preprocessor, `# <n> "<file>" <flags>`: its file as
/// written, and its flags.
pub(crate) fn line_marker(line: &str) -> Option<(&str, &str)> {
    let (n, rest) = line.strip_prefix("# ")?.split_once(' ')?;
    n.parse::<u32>().ok()?;
    rest.strip_prefix('"')?.rsplit_once('"')
}

/// The parsed file.
struct File<'a> {
    src: &'a [u8],
    origins: &'a [Origin],
}

impl File<'_> {
    fn text(&self, node: Node) -> &str {
        node.utf8_text(self.src).unwrap_or("")
    }

    fn origin(&self, node: Node) -> Origin {
        self.origins
            .get(node.start_position().row)
            .copied()
            .unwrap_or(Origin::Project)
    }

    /// Read every type definition at file scope under `node` (a type inside
    /// a function has no name the probe could use).
    fn definitions(&self, node: Node, reading: &mut Reading, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match child.kind() {
                "type_definition" => {
                    let Some(ty) = child.child_by_field_name("type") else {
                        continue;
                    };
                    let base = self.type_of(ty, reading, depth);
                    let mut names = child.walk();
                    for d in child.children_by_field_name("declarator", &mut names) {
                        if let Some((name, ty)) = self.declared(d, base.clone(), 0) {
                            reading.typedefs.insert(name, ty);
                        }
                    }
                }
                "declaration" | "function_definition" => {
                    if let Some(ty) = child.child_by_field_name("type") {
                        self.type_of(ty, reading, depth);
                    }
                }
                "struct_specifier" | "union_specifier" => {
                    self.type_of(child, reading, depth);
                }
                "linkage_specification" | "declaration_list" | "ERROR" => {
                    self.definitions(child, reading, depth + 1)
                }
                _ => {}
            }
        }
    }

    /// The type a specifier names; a struct or union written out in it is
    /// read into `reading`.
    fn type_of(&self, node: Node, reading: &mut Reading, depth: usize) -> Ty {
        let kind = match node.kind() {
            "struct_specifier" => Kind::Struct,
            "union_specifier" => Kind::Union,
            "enum_specifier" => {
                return match node.child_by_field_name("name") {
                    Some(name) => Ty::Enum(self.text(name).to_string()),
                    None => Ty::Other,
                }
            }
            // The grammar counts `size_t` and its like among C's own words.
            "type_identifier" | "primitive_type" => {
                let name = self.text(node);
                return if node.kind() == "type_identifier" || name.ends_with("_t") {
                    Ty::Name(name.to_string())
                } else {
                    Ty::Other
                };
            }
            _ => return Ty::Other,
        };
        let tag = node
            .child_by_field_name("name")
            .map(|n| self.text(n).to_string());
        let Some(body) = node.child_by_field_name("body") else {
            return tag.map_or(Ty::Other, |t| Ty::Tag(kind, t));
        };
        if depth > MAX_DEPTH {
            return Ty::Other;
        }
        let id = reading.records.len();
        reading.records.push(Record {
            kind,
            tag: tag.clone(),
            system: self.origin(node) == Origin::System,
            fields: Vec::new(),
            broken: body.has_error(),
            held_by: None,
        });
        if let Some(tag) = tag {
            reading.tags.insert((kind, tag), id);
        }
        let fields = self.fields(body, id, false, reading, depth + 1);
        reading.records[id].fields = fields;
        Ty::Record(id)
    }

    /// The fields of a struct's or union's `body`, those of a member with
    /// no name among them (C reaches them as the outer type's own). `owner`
    /// is the type they are reached through.
    fn fields(
        &self,
        body: Node,
        owner: usize,
        in_unnamed: bool,
        reading: &mut Reading,
        depth: usize,
    ) -> Vec<RawField> {
        let mut out: Vec<RawField> = Vec::new();
        if depth > MAX_DEPTH {
            return out;
        }
        let mut cursor = body.walk();
        for decl in body.named_children(&mut cursor) {
            if decl.kind() != "field_declaration" {
                continue;
            }
            let Some(ty_node) = decl.child_by_field_name("type") else {
                continue;
            };
            let declares = decl.child_by_field_name("declarator").is_some();
            let unnamed_member = !declares
                && matches!(ty_node.kind(), "struct_specifier" | "union_specifier")
                && ty_node.child_by_field_name("name").is_none();
            if unnamed_member {
                if let Some(inner) = ty_node.child_by_field_name("body") {
                    out.extend(self.fields(inner, owner, true, reading, depth + 1));
                }
                continue;
            }
            let base = self.type_of(ty_node, reading, depth);
            // The declarators and bit-field widths in order: a width
            // belongs to the declarator before it.
            let mut last: Option<usize> = None;
            let mut parts = decl.walk();
            let mut more = parts.goto_first_child();
            while more {
                let node = parts.node();
                if parts.field_name() == Some("declarator") {
                    if let Some((name, ty)) = self.declared(node, base.clone(), 0) {
                        if let (Ty::Record(id), steps) = held(&ty) {
                            let inner = &mut reading.records[*id];
                            if inner.tag.is_none() && inner.held_by.is_none() {
                                inner.held_by = Some((owner, name.clone(), steps));
                            }
                        }
                        last = Some(out.len());
                        out.push(RawField {
                            name,
                            ty,
                            bits: false,
                            in_unnamed,
                        });
                    }
                } else if node.kind() == "bitfield_clause" {
                    if let Some(field) = last.and_then(|i| out.get_mut(i)) {
                        field.bits = true;
                    }
                }
                more = parts.goto_next_sibling();
            }
        }
        out
    }

    /// The name a declarator declares and its type, `base` being what the
    /// declaration's specifier says.
    fn declared(&self, node: Node, base: Ty, depth: usize) -> Option<(String, Ty)> {
        if depth > MAX_DEPTH {
            return None;
        }
        let ty = match node.kind() {
            "field_identifier" | "type_identifier" | "identifier" | "primitive_type" => {
                return Some((self.text(node).to_string(), base));
            }
            "pointer_declarator" => Ty::Pointer(Box::new(base)),
            "array_declarator" => Ty::Array(Box::new(base)),
            "function_declarator" => Ty::Other,
            "parenthesized_declarator" | "attributed_declarator" => base,
            _ => return None,
        };
        let inner = node.child_by_field_name("declarator").or_else(|| {
            let mut cursor = node.walk();
            let found = node
                .named_children(&mut cursor)
                .find(|c| c.kind().ends_with("declarator") || c.kind().ends_with("identifier"));
            found
        })?;
        self.declared(inner, ty, depth + 1)
    }

    /// What the file's own lines name.
    fn mentions(&self, root: Node) -> Mentions {
        let mut own_before = vec![0usize];
        for o in self.origins {
            let own = matches!(o, Origin::Own | Origin::Declares);
            own_before.push(own_before[own_before.len() - 1] + usize::from(own));
        }
        let holds_own = |node: Node| {
            let last = own_before.len() - 1;
            let from = node.start_position().row.min(last);
            let to = (node.end_position().row + 1).min(last);
            own_before[to] > own_before[from]
        };
        let mut out = Mentions::default();
        let mut known: BTreeMap<Ty, usize> = BTreeMap::new();
        // Of a declaration, only what it holds or hands over by value: a
        // type it points to may be nothing to this piece.
        let mut add = |ty: Ty, by_value: bool, origin: Origin| match known.get(&ty) {
            _ if origin == Origin::Declares && !by_value => {}
            Some(&at) => out.types[at].1 |= by_value,
            None => {
                known.insert(ty.clone(), out.types.len());
                out.types.push((ty, by_value));
            }
        };
        // Walked with one cursor: C nests expressions deeper than a
        // recursion should go. The nodes above are kept: asking a node for
        // its parent searches from the root each time.
        let mut above: Vec<Node> = Vec::new();
        let mut cursor = root.walk();
        loop {
            let node = cursor.node();
            let mut enter = holds_own(node);
            let origin = self.origin(node);
            if enter && matches!(origin, Origin::Own | Origin::Declares) {
                match node.kind() {
                    "struct_specifier" | "union_specifier" => {
                        let kind = if node.kind() == "struct_specifier" {
                            Kind::Struct
                        } else {
                            Kind::Union
                        };
                        if let Some(name) = node.child_by_field_name("name") {
                            add(
                                Ty::Tag(kind, self.text(name).to_string()),
                                !self.points(node),
                                origin,
                            );
                        }
                    }
                    "type_identifier" | "primitive_type" | "identifier" => {
                        // A struct's tag is a name of its own kind.
                        let tag = above.last().is_some_and(|p| {
                            p.kind().ends_with("_specifier")
                                && p.child_by_field_name("name") == Some(node)
                        });
                        if !tag {
                            let ty = Ty::Name(self.text(node).to_string());
                            add(ty, !self.points(node), origin);
                        }
                    }
                    "field_identifier" => {
                        let declared = above.last().is_some_and(|p| {
                            p.kind() == "field_declaration" || p.kind().ends_with("_declarator")
                        });
                        if !declared {
                            out.fields.insert(self.text(node).to_string());
                        }
                    }
                    "string_literal" | "char_literal" => enter = false,
                    _ => {}
                }
            }
            if enter && cursor.goto_first_child() {
                above.push(node);
                continue;
            }
            loop {
                if cursor.goto_next_sibling() {
                    break;
                }
                if !cursor.goto_parent() {
                    return out;
                }
                above.pop();
            }
        }
    }

    /// Whether what follows the type named by `node` is a `*`: the C there
    /// points to one and holds none.
    fn points(&self, node: Node) -> bool {
        let mut rest = self
            .src
            .get(node.end_byte()..)
            .map(|b| &b[..b.len().min(200)])
            .unwrap_or_default();
        loop {
            rest = rest.trim_ascii_start();
            let word = ["const", "volatile", "restrict"].iter().find_map(|w| {
                rest.strip_prefix(w.as_bytes()).filter(|r| {
                    !r.first()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
                })
            });
            match word {
                Some(after) => rest = after,
                None => return rest.first() == Some(&b'*'),
            }
        }
    }
}

/// What a type is once its arrays and pointers are taken off, and how many
/// there were.
fn held(ty: &Ty) -> (&Ty, usize) {
    let (mut ty, mut steps) = (ty, 0);
    while let Ty::Array(inner) | Ty::Pointer(inner) = ty {
        ty = inner;
        steps += 1;
    }
    (ty, steps)
}

/// Where a field's declared type leads.
enum Leads {
    /// To a struct or union held by value (in the field, or in an array of
    /// it), and the name the declaration used.
    ByValue(usize, Option<Ty>),
    /// To one behind a pointer.
    Behind(usize, Option<Ty>),
    /// To neither: the name to list its size under, when it has one.
    Plain(Option<String>),
}

impl Reading {
    /// Follow `ty` through typedefs and arrays, and through one pointer.
    fn leads(&self, ty: &Ty) -> Leads {
        let mut pointed = false;
        let mut named: Option<Ty> = None;
        let mut ty = ty;
        // The first name met without a pointer: what a size is listed under.
        let mut plain: Option<String> = None;
        for _ in 0..MAX_DEPTH {
            match ty {
                Ty::Array(inner) => ty = inner,
                Ty::Pointer(inner) if !pointed => {
                    pointed = true;
                    named = None;
                    ty = inner;
                }
                Ty::Name(name) => {
                    named = named.or_else(|| Some(ty.clone()));
                    if !pointed {
                        plain = plain.or_else(|| Some(name.clone()));
                    }
                    match self.typedefs.get(name) {
                        Some(next) => ty = next,
                        None => return Leads::Plain(plain),
                    }
                }
                Ty::Tag(kind, tag) => {
                    named = named.or_else(|| Some(ty.clone()));
                    return match self.tags.get(&(*kind, tag.clone())) {
                        Some(id) if pointed => Leads::Behind(*id, named),
                        Some(id) => Leads::ByValue(*id, named),
                        None => Leads::Plain(plain),
                    };
                }
                Ty::Record(id) if pointed => return Leads::Behind(*id, named),
                Ty::Record(id) => return Leads::ByValue(*id, named),
                Ty::Enum(tag) => {
                    return Leads::Plain(
                        plain.or_else(|| (!pointed).then(|| format!("enum {tag}"))),
                    )
                }
                Ty::Pointer(_) | Ty::Other => return Leads::Plain(plain),
            }
        }
        Leads::Plain(None)
    }
}

/// A type picked so far.
#[derive(Debug, Default, Clone)]
struct Picked {
    by_value: bool,
    /// The names it was reached by, in order.
    names: Vec<Ty>,
}

/// Choose what to ask about (module docs).
fn select(reading: &Reading, mentions: &Mentions) -> Wanted {
    let mut picked: BTreeMap<usize, Picked> = BTreeMap::new();
    let mut queue: Vec<usize> = Vec::new();
    let pick = |id: usize,
                name: Option<Ty>,
                by_value: bool,
                picked: &mut BTreeMap<usize, Picked>,
                queue: &mut Vec<usize>| {
        let new = !picked.contains_key(&id);
        let p = picked.entry(id).or_default();
        p.by_value |= by_value;
        if let Some(name) = name.filter(|n| !p.names.contains(n)) {
            p.names.push(name);
        }
        if new {
            queue.push(id);
        }
    };
    for (ty, by_value) in &mentions.types {
        if let Leads::ByValue(id, name) = reading.leads(ty) {
            pick(id, name, *by_value, &mut picked, &mut queue);
        }
    }
    let looked_into = |id: usize| {
        reading.records[id]
            .fields
            .iter()
            .any(|f| mentions.fields.contains(&f.name))
    };
    let with_fields = |id: usize| {
        let r = &reading.records[id];
        !r.broken
            && !r.fields.is_empty()
            && (looked_into(id) || (!r.system && r.fields.len() <= LARGE_FIELDS))
    };
    while let Some(id) = queue.pop() {
        if !with_fields(id) {
            continue;
        }
        for field in &reading.records[id].fields {
            match reading.leads(&field.ty) {
                Leads::ByValue(inner, name) => pick(inner, name, true, &mut picked, &mut queue),
                Leads::Behind(inner, name)
                    if mentions.fields.contains(&field.name) && looked_into(inner) =>
                {
                    pick(inner, name, false, &mut picked, &mut queue)
                }
                _ => {}
            }
        }
    }

    // A system type the C only points to and never looks into.
    picked.retain(|&id, p| !reading.records[id].system || p.by_value || looked_into(id));

    let mut out = Wanted::default();
    // Every name a check may use is one type's alone: the typedefs' first,
    // then the tags', so that no unnamed type takes a name from one.
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut named: BTreeMap<usize, Named> = BTreeMap::new();
    for by in [typedef_name, tag_name] {
        for (&id, p) in &picked {
            if named.contains_key(&id) {
                continue;
            }
            if let Some(n) = by(&reading.records[id], p, &taken) {
                taken.insert(n.name.clone());
                named.insert(id, n);
            }
        }
    }
    // In order: the type holding an unnamed one is defined before it.
    for &id in picked.keys() {
        if named.contains_key(&id) {
            continue;
        }
        if let Some(n) = held_name(&reading.records[id], &named, &taken) {
            taken.insert(n.name.clone());
            named.insert(id, n);
        }
    }
    for (&id, p) in &picked {
        let r = &reading.records[id];
        let Some(n) = named.remove(&id) else {
            out.unnameable.push(
                r.tag
                    .clone()
                    .unwrap_or_else(|| "a type with no name".into()),
            );
            continue;
        };
        let tag = r.tag.iter().filter(|_| !r.system).cloned();
        let aliases = p
            .names
            .iter()
            .filter_map(ty_name)
            .chain(tag)
            .filter(|alias| nameable(alias) && taken.insert(alias.clone()))
            .collect();
        let fields = with_fields(id).then(|| {
            for f in r.fields.iter().filter(|f| !f.bits) {
                if let Leads::Plain(Some(name)) = reading.leads(&f.ty) {
                    if !out.plain.contains(&name) {
                        out.plain.push(name);
                    }
                }
            }
            r.fields
                .iter()
                .map(|f| WantedField {
                    name: f.name.clone(),
                    bits: f.bits,
                    in_unnamed: f.in_unnamed,
                })
                .collect()
        });
        out.types.push(WantedType {
            name: n.name,
            c_words: n.c_words,
            aliases,
            spelled: n.spelled,
            fields,
        });
    }
    out
}

/// The plain name in a type's name (`foo` of `struct foo`).
fn ty_name(ty: &Ty) -> Option<String> {
    match ty {
        Ty::Name(n) | Ty::Tag(_, n) => Some(n.clone()),
        _ => None,
    }
}

/// How a picked type is named.
struct Named {
    /// The name a check uses.
    name: String,
    /// What `__typeof__` is given.
    spelled: String,
    /// Its words in C, when they say more than the name.
    c_words: Option<String>,
}

/// The typedef the C reached a type by, when a check can use its name and
/// no other type has it.
fn typedef_name(r: &Record, p: &Picked, taken: &BTreeSet<String>) -> Option<Named> {
    let name = p.names.iter().find_map(|t| match t {
        Ty::Name(n) if nameable(n) && !taken.contains(n) => Some(n.clone()),
        _ => None,
    })?;
    let kind = r.kind.word();
    let tagged = r.tag.as_ref().map(|t| format!("{kind} {t}"));
    Some(Named {
        spelled: name.clone(),
        name,
        c_words: match tagged.filter(|_| !r.system) {
            None if r.kind == Kind::Union => Some("a union".to_string()),
            words => words,
        },
    })
}

/// A type's tag, or `struct_<tag>` when another type has that name (C keeps
/// tags and typedefs apart, a Rust module does not).
fn tag_name(r: &Record, _: &Picked, taken: &BTreeSet<String>) -> Option<Named> {
    let kind = r.kind.word();
    let tag = r.tag.clone()?;
    let name = [tag.clone(), format!("{kind}_{tag}")]
        .into_iter()
        .find(|n| nameable(n) && !taken.contains(n))?;
    Some(Named {
        name,
        spelled: format!("{kind} {tag}"),
        c_words: Some(format!("{kind} {tag}")),
    })
}

/// The name of a type C gives none, written as a field's type: the name of
/// the type holding the field (among `named`), two underscores, the field.
fn held_name(
    r: &Record,
    named: &BTreeMap<usize, Named>,
    taken: &BTreeSet<String>,
) -> Option<Named> {
    let (owner, field, steps) = r.held_by.as_ref()?;
    let outer = named.get(owner)?;
    let name = format!("{}__{field}", outer.name);
    (nameable(&name) && !taken.contains(&name)).then(|| Named {
        name,
        spelled: format!(
            "__typeof__((({} *)0)->{field}{})",
            outer.spelled,
            "[0]".repeat(*steps)
        ),
        c_words: Some(format!(
            "the unnamed {} of {}.{field}",
            r.kind.word(),
            outer.name
        )),
    })
}

/// Whether a check line can name `name`: a plain identifier that Rust can
/// write, as it is or as `r#name`.
fn nameable(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.chars().all(|c| c == '_')
        && !matches!(name, "self" | "Self" | "super" | "crate")
}

/// One number a line of the probe asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// The name the type's other lines use.
    Type(usize),
    Size(usize),
    Align(usize),
    Offset(usize, usize),
    FieldSize(usize, usize),
    Plain(usize),
}

/// The probe of one C file: the preprocessed text, then one line per number
/// asked for, less those the compiler refused.
#[derive(Debug)]
pub struct Probe<'a> {
    preprocessed: &'a str,
    wanted: Wanted,
    /// Every line asked for, in order, and whether it was refused.
    lines: Vec<(Asked, bool)>,
}

impl<'a> Probe<'a> {
    /// The probe asking for `wanted` after the text it was read from.
    pub fn new(preprocessed: &'a str, wanted: Wanted) -> Probe<'a> {
        let mut lines = Vec::new();
        for (t, ty) in wanted.types.iter().enumerate() {
            lines.extend([Asked::Type(t), Asked::Size(t), Asked::Align(t)]);
            let fields = ty.fields.iter().flatten().enumerate();
            for (f, _) in fields.filter(|(_, field)| !field.bits) {
                lines.extend([Asked::Offset(t, f), Asked::FieldSize(t, f)]);
            }
        }
        lines.extend((0..wanted.plain.len()).map(Asked::Plain));
        Probe {
            preprocessed,
            wanted,
            lines: lines.into_iter().map(|l| (l, false)).collect(),
        }
    }

    /// The C text to compile, as already preprocessed (`-x cpp-output`).
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.preprocessed.len() + 128 * self.lines.len());
        out.push_str(self.preprocessed);
        out.push_str(&format!("\n# 1 \"{PROBE_NAME}\"\n"));
        for (asked, refused) in &self.lines {
            if !refused {
                out.push_str(&self.line(*asked));
            }
            out.push('\n');
        }
        out
    }

    fn line(&self, asked: Asked) -> String {
        let number = |value: String| {
            format!(
                "const unsigned long long {} = {value};",
                symbol(asked).unwrap_or_default()
            )
        };
        let ty = |t: usize| format!("{PREFIX}t{t}");
        match asked {
            Asked::Type(t) => format!(
                "typedef __typeof__({}) {};",
                self.wanted.types[t].spelled,
                ty(t)
            ),
            Asked::Size(t) => number(format!("sizeof({})", ty(t))),
            Asked::Align(t) => number(format!("_Alignof({})", ty(t))),
            Asked::Offset(t, f) => number(format!(
                "__builtin_offsetof({}, {})",
                ty(t),
                self.field(t, f)
            )),
            Asked::FieldSize(t, f) => {
                number(format!("sizeof((({} *)0)->{})", ty(t), self.field(t, f)))
            }
            Asked::Plain(p) => number(format!("sizeof({})", self.wanted.plain[p])),
        }
    }

    fn field(&self, t: usize, f: usize) -> &str {
        self.wanted.types[t]
            .fields
            .as_ref()
            .and_then(|fields| fields.get(f))
            .map_or("", |f| f.name.as_str())
    }

    /// Leave out the lines the compiler's messages (`stderr`) call errors.
    /// False when none of the probe's lines is among them: the errors are
    /// the C file's own, and asking again would change nothing.
    pub fn refuse(&mut self, stderr: &str) -> bool {
        let mut any = false;
        for line in stderr.lines() {
            let Some(rest) = line.strip_prefix(PROBE_NAME) else {
                continue;
            };
            let mut parts = rest.splitn(4, ':');
            let (Some(""), Some(n), Some(_), Some(words)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if !words.contains("error:") {
                continue;
            }
            let at = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            if let Some((_, refused)) = at.and_then(|i| self.lines.get_mut(i)) {
                any |= !*refused;
                *refused = true;
            }
        }
        any
    }

    /// The numbers, read from the assembly the compiler made of
    /// [`Probe::text`].
    pub fn read(&self, assembly: &str) -> Layouts {
        let values = constants(assembly);
        let value = |asked: Asked| symbol(asked).and_then(|s| values.get(s.as_str()).copied());
        let mut out = Layouts {
            left_out: self.wanted.unnameable.clone(),
            ..Layouts::default()
        };
        for (t, ty) in self.wanted.types.iter().enumerate() {
            let (Some(size), Some(align)) = (value(Asked::Size(t)), value(Asked::Align(t))) else {
                out.left_out.push(ty.name.clone());
                continue;
            };
            let fields = ty.fields.as_ref().map(|fields| {
                let mut kept = Vec::with_capacity(fields.len());
                for (f, field) in fields.iter().enumerate() {
                    let place = if field.bits {
                        FieldPlace::Bits
                    } else if let Some(offset) = value(Asked::Offset(t, f)) {
                        FieldPlace::At {
                            offset,
                            size: value(Asked::FieldSize(t, f)),
                        }
                    } else {
                        out.left_out.push(format!("{}.{}", ty.name, field.name));
                        continue;
                    };
                    kept.push(FieldLayout {
                        name: field.name.clone(),
                        place,
                        in_unnamed: field.in_unnamed,
                    });
                }
                kept
            });
            out.types.push(TypeLayout {
                name: ty.name.clone(),
                c_words: ty.c_words.clone(),
                aliases: ty.aliases.clone(),
                size,
                align,
                fields,
            });
        }
        for (p, name) in self.wanted.plain.iter().enumerate() {
            if let Some(size) = value(Asked::Plain(p)) {
                out.plain.push((name.clone(), size));
            }
        }
        out
    }
}

/// The constant a line defines; `None` for the line naming a type.
fn symbol(asked: Asked) -> Option<String> {
    Some(match asked {
        Asked::Type(_) => return None,
        Asked::Size(t) => format!("{PREFIX}{t}_size"),
        Asked::Align(t) => format!("{PREFIX}{t}_align"),
        Asked::Offset(t, f) => format!("{PREFIX}{t}_at{f}"),
        Asked::FieldSize(t, f) => format!("{PREFIX}{t}_long{f}"),
        Asked::Plain(p) => format!("{PREFIX}plain{p}"),
    })
}

/// The value of each of the probe's constants in `assembly`: the number of
/// the 8-byte directive after its label (`_name:` / `.quad 64`).
fn constants(assembly: &str) -> BTreeMap<&str, u64> {
    let mut out = BTreeMap::new();
    let mut label: Option<&str> = None;
    for line in assembly.lines() {
        let line = line.trim();
        if let Some((name, _)) = line.split_once(':') {
            let name = name.strip_prefix('_').unwrap_or(name);
            if name.starts_with(PREFIX) {
                label = Some(name);
                continue;
            }
        }
        let Some(name) = label else { continue };
        let mut words = line.split_whitespace();
        let (Some(directive), Some(number)) = (words.next(), words.next()) else {
            continue;
        };
        let value = match directive {
            ".quad" | ".xword" | ".8byte" => match number.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16).ok(),
                None => number.parse().ok(),
            },
            // How some compilers write eight bytes of zero.
            ".zero" | ".space" if number == "8" => Some(0),
            _ => continue,
        };
        if let Some(value) = value {
            out.insert(name, value);
        }
        label = None;
    }
    out
}

/// One answer from the answers for a piece's several C files. A type two
/// files agree on is listed once, with its fields when either file asked
/// for them; a name that stands for different layouts in two files is left
/// out, since a check line could not say which it means.
pub fn merged(all: Vec<Layouts>) -> Layouts {
    let mut out = Layouts::default();
    let mut clash: BTreeSet<String> = BTreeSet::new();
    for one in all {
        for ty in one.types {
            match out.types.iter_mut().find(|t| t.name == ty.name) {
                None => out.types.push(ty),
                Some(known) => {
                    let same_fields = match (&known.fields, &ty.fields) {
                        (Some(a), Some(b)) => a == b,
                        _ => true,
                    };
                    if (known.size, known.align) != (ty.size, ty.align) || !same_fields {
                        clash.insert(ty.name.clone());
                    }
                    if known.fields.is_none() {
                        known.fields = ty.fields;
                    }
                }
            }
        }
        for (name, size) in one.plain {
            match out.plain.iter().find(|(n, _)| *n == name) {
                None => out.plain.push((name, size)),
                Some((_, known)) if *known != size => {
                    clash.insert(name);
                }
                Some(_) => {}
            }
        }
        out.left_out.extend(one.left_out);
    }
    out.types.retain(|t| !clash.contains(&t.name));
    out.plain.retain(|(n, _)| !clash.contains(n));
    // An alias must not hide a type of that name from another file.
    let names: BTreeSet<String> = out.types.iter().map(|t| t.name.clone()).collect();
    let mut seen = names;
    for ty in &mut out.types {
        ty.aliases.retain(|a| seen.insert(a.clone()));
    }
    out.left_out.extend(clash);
    out.left_out.sort();
    out.left_out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preprocessed file: `system` from a header of the computer's own,
    /// `header` from one of the project's, `own` from `/t/unit.c` itself.
    fn preprocessed(system: &str, header: &str, own: &str) -> String {
        format!(
            "# 1 \"/t/unit.c\"\n# 1 \"<built-in>\" 1\n# 1 \"/t/unit.c\" 2\n\
             # 1 \"/usr/include/sys.h\" 1 3 4\n{system}\n\
             # 2 \"/t/unit.c\" 2\n# 1 \"/t/unit.h\" 1\n{header}\n\
             # 3 \"/t/unit.c\" 2\n{own}\n"
        )
    }

    /// What is asked about, one word a type: its name, and its fields after
    /// a colon when they are asked for (`!` a bit-field, `~` one reached
    /// through a member with no name).
    fn asked(wanted: &Wanted) -> Vec<String> {
        wanted
            .types
            .iter()
            .map(|t| match &t.fields {
                None => t.name.clone(),
                Some(fields) => {
                    let fields: Vec<String> = fields
                        .iter()
                        .map(|f| {
                            let bits = if f.bits { "!" } else { "" };
                            let inside = if f.in_unnamed { "~" } else { "" };
                            format!("{bits}{inside}{}", f.name)
                        })
                        .collect();
                    format!("{}: {}", t.name, fields.join(" "))
                }
            })
            .collect()
    }

    #[test]
    fn types_the_c_names_and_types_held_in_them_are_asked_about() {
        let text = preprocessed(
            "typedef struct __sFILE { int fd; } FILE;\n\
             typedef struct { long sig; char opaque[56]; } lock_t;",
            "typedef unsigned int U32;\n\
             typedef struct { U32 lo, hi; } Pair;\n\
             struct node { struct node *next; Pair pairs[4]; lock_t lock; U32 a : 3; };\n\
             typedef struct node Node;\n\
             typedef struct { int unused; } Unnamed_here;\n\
             FILE *out(void);",
            "/* Unnamed_here */ const char *words = \"Unnamed_here\";\n\
             U32 sum(const Node *n, FILE *f) { return n->pairs[0].lo; }",
        );
        let wanted = wanted(&text, "/t/unit.c");
        assert_eq!(
            asked(&wanted),
            ["lock_t", "Pair: lo hi", "Node: next pairs lock !a"]
        );
        assert_eq!(wanted.types[2].c_words.as_deref(), Some("struct node"));
        assert_eq!(wanted.types[2].aliases, ["node"]);
        assert_eq!(wanted.plain, ["U32"]);
    }

    #[test]
    fn a_large_type_shows_its_fields_only_when_the_c_reads_one() {
        let fields: String = (0..=LARGE_FIELDS).map(|i| format!("int f{i};")).collect();
        let header = format!("typedef struct {{ {fields} }} Big;");
        let size_only = preprocessed("", &header, "unsigned long n(void) { return sizeof(Big); }");
        assert_eq!(asked(&wanted(&size_only, "/t/unit.c")), ["Big"]);
        let reads = preprocessed("", &header, "int f(Big *b) { return b->f3; }");
        let whole = asked(&wanted(&reads, "/t/unit.c"));
        assert!(whole[0].starts_with("Big: f0 f1 "), "{whole:?}");
        // A small one is shown whole, whatever the C does with it.
        let small = preprocessed("", "typedef struct { int a; } S;", "void g(S *s) { }");
        assert_eq!(asked(&wanted(&small, "/t/unit.c")), ["S: a"]);
    }

    /// The Rust of a piece writes the header functions its C calls, so what
    /// those look into counts, through every call; what others do does not.
    #[test]
    fn header_functions_the_c_calls_are_read_as_its_own() {
        let text = preprocessed(
            "struct sys { int a; };\nstatic int sys_read(struct sys *s) { return s->a; }",
            "typedef struct { int left; } Deep;\ntypedef struct { int never; } Other;\n\
             static int deep(void *p) { return ((Deep *)p)->left; }\n\
             static inline int *shallow(void *p)\n{ return deep(p) ? p : 0; }\n\
             static int other(void *p) { return ((Other *)p)->never; }",
            "int f(void *p) { return *shallow(p) + sys_read(p); }",
        );
        assert_eq!(asked(&wanted(&text, "/t/unit.c")), ["Deep: left"]);
        // What it uses is declared to hold or hand over by value.
        let text = preprocessed(
            "",
            "typedef struct { int level; } Prefs;\ntypedef struct { int n; } Given;\n\
             typedef struct { int n; } Behind;\ntypedef struct { int n; } Unused;\n\
             extern Prefs g_prefs;\nGiven give(const Behind *b);\nUnused never(void);",
            "int f(void) { return g_prefs.level + (give(0), 0); }",
        );
        assert_eq!(
            asked(&wanted(&text, "/t/unit.c")),
            ["Prefs: level", "Given: n"]
        );
        // A file whose functions are written in its header.
        let text = preprocessed(
            "",
            "typedef struct { int left; } State;\nint whole(void *p) { return ((State *)p)->left; }",
            "",
        );
        assert_eq!(asked(&wanted(&text, "/t/unit.c")), ["State: left"]);
    }

    #[test]
    fn members_with_no_name_and_types_with_no_name() {
        let text = preprocessed(
            "",
            "typedef struct {\n  int kind;\n  union { int i; struct { char c; long l; }; };\n  \
             struct { short x, y; } at[2];\n  union { float f; } *far;\n} Shape;",
            "int f(Shape *s) { return s->at[0].x + (int)s->l + (int)s->far->f; }",
        );
        let wanted = wanted(&text, "/t/unit.c");
        assert_eq!(
            asked(&wanted),
            [
                "Shape: kind ~i ~c ~l at far",
                "Shape__at: x y",
                "Shape__far: f"
            ]
        );
        assert_eq!(wanted.types[1].spelled, "__typeof__(((Shape *)0)->at[0])");
        assert_eq!(
            wanted.types[1].c_words.as_deref(),
            Some("the unnamed struct of Shape.at")
        );
    }

    #[test]
    fn a_type_reached_only_through_a_pointer_field_the_c_follows() {
        let header = "struct inner { int rep; int other; };\n\
                      struct outer { struct inner *next; struct inner *prev; };";
        let follows = preprocessed(
            "",
            header,
            "int f(struct outer *o) { return o->next->rep; }",
        );
        assert_eq!(
            asked(&wanted(&follows, "/t/unit.c")),
            ["inner: rep other", "outer: next prev"]
        );
        let passes = preprocessed("", header, "void *f(struct outer *o) { return o->next; }");
        assert_eq!(asked(&wanted(&passes, "/t/unit.c")), ["outer: next prev"]);
    }

    /// A tag and a typedef may share a name in C for two different types; a
    /// check line has one name for each.
    #[test]
    fn a_tag_and_a_typedef_of_one_name() {
        let text = preprocessed(
            "",
            "struct pair { int a; };\ntypedef struct { long b; } pair;",
            "long f(struct pair *x, pair *y) { return x->a + y->b; }",
        );
        let wanted = wanted(&text, "/t/unit.c");
        assert_eq!(asked(&wanted), ["struct_pair: a", "pair: b"]);
        assert_eq!(wanted.types[0].spelled, "struct pair");
    }

    #[test]
    fn nothing_to_ask_and_c_the_parser_cannot_read() {
        let plain = preprocessed(
            "typedef struct { int fd; } FILE;",
            "",
            "int f(int a) { return a; }",
        );
        assert!(wanted(&plain, "/t/unit.c").is_empty());
        assert!(wanted("", "/t/unit.c").is_empty());
        assert!(wanted("}}}} struct {{{ \" # 1 \"x\u{0}", "/t/unit.c").is_empty());
        // Deeper than any reading goes: no overflow.
        let deep = format!(
            "typedef {} int x; {} T; T t;",
            "struct { ".repeat(5000),
            "} f; ".repeat(5000)
        );
        let _ = wanted(&preprocessed("", "", &deep), "/t/unit.c");
    }

    #[test]
    fn the_probe_and_its_answer() {
        let text = preprocessed(
            "",
            "typedef unsigned int U32;\ntypedef struct { U32 a; int odd; U32 bits : 2; } S;",
            "U32 f(S s) { return s.a; }",
        );
        let mut probe = Probe::new(&text, wanted(&text, "/t/unit.c"));
        let own = |probe: &Probe| {
            let all = probe.text();
            let at = all.find("# 1 \"ruharness-layout-probe\"\n").unwrap();
            assert_eq!(all[..at - 1], text);
            all[at..]
                .lines()
                .skip(1)
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            own(&probe),
            [
                "typedef __typeof__(S) ruharness_layout_t0;",
                "const unsigned long long ruharness_layout_0_size = sizeof(ruharness_layout_t0);",
                "const unsigned long long ruharness_layout_0_align = _Alignof(ruharness_layout_t0);",
                "const unsigned long long ruharness_layout_0_at0 = \
                 __builtin_offsetof(ruharness_layout_t0, a);",
                "const unsigned long long ruharness_layout_0_long0 = \
                 sizeof(((ruharness_layout_t0 *)0)->a);",
                "const unsigned long long ruharness_layout_0_at1 = \
                 __builtin_offsetof(ruharness_layout_t0, odd);",
                "const unsigned long long ruharness_layout_0_long1 = \
                 sizeof(((ruharness_layout_t0 *)0)->odd);",
                "const unsigned long long ruharness_layout_plain0 = sizeof(U32);",
            ]
        );
        // The compiler refuses the field `odd`; a warning, and an error in
        // the C itself, refuse nothing.
        assert!(!probe.refuse("/t/unit.c:3:1: error: no\nruharness-layout-probe:1:1: warning: x"));
        assert!(probe.refuse(
            "ruharness-layout-probe:6:9: error: no member named 'odd'\n\
             ruharness-layout-probe:7:9: error: no member named 'odd'\n1 error generated."
        ));
        assert!(!probe.refuse("ruharness-layout-probe:6:9: error: the same again"));
        let lines = own(&probe);
        assert_eq!((lines[5].as_str(), lines[6].as_str()), ("", ""));
        // A later line keeps its number.
        assert!(lines[7].contains("plain0"));

        // Both kinds of assembly: macOS's labels and ELF's.
        let assembly = "\t.globl _ruharness_layout_0_size ; @x\n\t.p2align 3\n\
                        _ruharness_layout_0_size:\n\t.quad\t12 ; 0xc\n\
                        ruharness_layout_0_align:\n\t.xword 4 // 0x4\n\
                        _ruharness_layout_0_at0:\n\t.quad 0\n\
                        _ruharness_layout_0_long0:\n\t.quad 4\n\
                        _ruharness_layout_plain0:\n\t.quad 4\n_other:\n\t.quad 9\n";
        let layouts = probe.read(assembly);
        assert_eq!(layouts.types.len(), 1);
        let s = &layouts.types[0];
        assert_eq!((s.size, s.align), (12, 4));
        let fields = s.fields.as_ref().unwrap();
        assert_eq!(
            fields[0].place,
            FieldPlace::At {
                offset: 0,
                size: Some(4)
            }
        );
        assert_eq!(
            (fields[1].name.as_str(), fields[1].place),
            ("bits", FieldPlace::Bits)
        );
        assert_eq!(layouts.left_out, ["S.odd"]);
        assert_eq!(layouts.plain, [("U32".to_string(), 4)]);
        // A type with no size is left out, and named.
        assert_eq!(probe.read("").left_out, ["S"]);
    }

    #[test]
    fn two_files_answers_become_one() {
        let ty = |name: &str, size: u64, fields: Option<Vec<FieldLayout>>| TypeLayout {
            name: name.into(),
            c_words: None,
            aliases: vec![],
            size,
            align: 4,
            fields,
        };
        let field = |offset| {
            Some(vec![FieldLayout {
                name: "a".into(),
                place: FieldPlace::At {
                    offset,
                    size: Some(4),
                },
                in_unnamed: false,
            }])
        };
        let of = |types| Layouts {
            types,
            ..Layouts::default()
        };
        let one = merged(vec![
            of(vec![
                ty("S", 8, None),
                ty("T", 4, None),
                ty("V", 8, field(0)),
            ]),
            of(vec![
                ty("S", 8, field(4)),
                ty("T", 12, None),
                ty("V", 8, field(4)),
            ]),
        ]);
        // `T` and `V` differ between the files: a check could not say which.
        assert_eq!(one.types, [ty("S", 8, field(4))]);
        assert_eq!(one.left_out, ["T", "V"]);
    }
}
