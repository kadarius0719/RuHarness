//! The C compiler's own numbers for the types a piece's C uses: how large a
//! struct is and where each field lies in this build.
//!
//! A piece's Rust often mirrors a C struct that crosses its C interface. A
//! mirror worked out by hand from the headers can be wrong and still build,
//! and then reads the wrong memory. So the harness asks the compiler
//! (harness-oracle's `layouts`), tells the model (`[LAYOUTS]` in the
//! request) and has the Rust compiler compare the mirror with the numbers
//! (`src/layout.rs` in the piece's crate; harness-llm writes both). This
//! module is only the data the three share.

/// What the C compiler says of the types a piece's C uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layouts {
    /// The struct and union types, and the system types known by size alone
    /// (`pthread_mutex_t`), each under one name.
    pub types: Vec<TypeLayout>,
    /// The other named types (number types, enums, pointers) that fields of
    /// [`Layouts::types`] have: name, size.
    pub plain: Vec<(String, u64)>,
    /// Types (`name`) and fields (`type.field`) the compiler would not
    /// measure, or that this module has no way to name: left out above.
    pub left_out: Vec<String>,
}

impl Layouts {
    /// Whether there is nothing to tell a model: no type is listed.
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}

/// One type: its size and alignment in bytes, and its fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeLayout {
    /// The name a check uses: a plain identifier (the typedef's name, a
    /// struct's tag, or `Outer__field` for a type C gives no name).
    pub name: String,
    /// The type in C's words, when they say more than the name: `struct
    /// ZSTD_DCtx_s`, `the unnamed struct of Outer.field`.
    pub c_words: Option<String>,
    /// Other names of the same type a check may use.
    pub aliases: Vec<String>,
    /// Its size.
    pub size: u64,
    /// Its alignment.
    pub align: u64,
    /// Its fields in the order C declares them; `None` when the type is
    /// known by size and alignment alone.
    pub fields: Option<Vec<FieldLayout>>,
}

/// One named field of a struct or union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldLayout {
    /// Its name.
    pub name: String,
    /// Where it lies.
    pub place: FieldPlace,
    /// It is inside a member C gives no name (`struct S { union { int a; };
    /// }`): C reaches it as if it were the outer type's own.
    pub in_unnamed: bool,
}

/// Where a field lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldPlace {
    /// At `offset` bytes from the start; `size` is `None` for an array with
    /// no stated length (it has none of its own).
    At {
        /// Bytes from the start of the type.
        offset: u64,
        /// The field's size in bytes.
        size: Option<u64>,
    },
    /// A bit-field: C gives it no offset.
    Bits,
}
