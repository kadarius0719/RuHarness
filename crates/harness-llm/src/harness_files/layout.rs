//! Written by RuHarness, not by a model: how large each C type listed below
//! is in this build, and where each of its fields lies, in the C compiler's
//! own numbers; and the check that a Rust struct standing for one agrees.
//!
//! `check!` costs nothing at run time: it is worked out while the crate is
//! compiled, and a size or an offset that differs stops the build with a
//! message naming the type and the field. Its forms:
//!
//! - `check!(Rust as C { field, rust_field: c_field });` — the whole type:
//!   its size and alignment, and each field named, are the C's.
//! - `check!(C { … });` — the same, for a Rust type with the C's own name.
//! - `check!(Rust as prefix of C { … });` — a type that stops before the
//!   C's end: the fields named are the C's, and it is no longer and no more
//!   strictly aligned than the C's. It must only ever be used through a
//!   pointer to a value the C side made.
//! - `not_listed!(Rust);` — a `#[repr(C)]` type that stands for none of the
//!   types below. It says so and checks nothing.
#![allow(dead_code, unused_imports, unused_macros)]

macro_rules! check {
    (@field $rust:ident $c:ident $($path:ident).+ : $field:ident) => {
        $crate::layout::field(
            [stringify!($rust), stringify!($($path).+), stringify!($c), stringify!($field)],
            [
                core::mem::offset_of!($rust, $($path).+),
                $crate::layout::size_of_field(|value: &mut $rust, field| value.$($path).+ = field),
            ],
            $crate::layout::c::$c::at::$field,
        );
    };
    (@field $rust:ident $c:ident $field:ident) => {
        $crate::layout::check!(@field $rust $c $field : $field)
    };
    (@field $rust:ident $c:ident $first:ident . $($path:ident).+) => {
        compile_error!(concat!(
            "layout: in the check of `", stringify!($rust), "`, say which field of the C's `",
            stringify!($c), "` `", stringify!($first.$($path).+), "` stands for: `",
            stringify!($first.$($path).+), ": c_field`"
        ))
    };
    ($rust:ident as prefix of $c:ident {
        $($($path:ident).+ $(: $field:ident)?),* $(,)?
    }) => {
        const _: () = {
            $($crate::layout::check!(@field $rust $c $($path).+ $(: $field)?);)*
            $crate::layout::prefix(
                [stringify!($rust), stringify!($c)],
                [core::mem::size_of::<$rust>(), core::mem::align_of::<$rust>()],
                $crate::layout::c::$c::WHOLE,
            );
        };
    };
    ($rust:ident as $c:ident {
        $($($path:ident).+ $(: $field:ident)?),* $(,)?
    }) => {
        const _: () = {
            $($crate::layout::check!(@field $rust $c $($path).+ $(: $field)?);)*
            $crate::layout::whole(
                [stringify!($rust), stringify!($c)],
                [core::mem::size_of::<$rust>(), core::mem::align_of::<$rust>()],
                $crate::layout::c::$c::WHOLE,
            );
        };
    };
    ($c:ident { $($fields:tt)* }) => {
        $crate::layout::check!($c as $c { $($fields)* });
    };
}
pub(crate) use check;

macro_rules! not_listed {
    ($rust:ident) => {
        const _: usize = core::mem::size_of::<$rust>();
    };
}
pub(crate) use not_listed;

/// Stands for the size of a C array with no stated length, which has none.
pub const OPEN: usize = usize::MAX;

/// The size of the field a function assigns, which it is never called to do:
/// the assignment only tells the compiler the field's type. Assigning is
/// what safe code may do with a union's field too (one in `ManuallyDrop`
/// since Rust 1.50); reading one is unsafe, and pointing at one was until
/// 1.92.
pub const fn size_of_field<T, F>(_: fn(&mut T, F)) -> usize {
    core::mem::size_of::<F>()
}

/// Stops the build unless a field's `[offset, size]` in the Rust type are
/// the C's. `names`: the Rust type and field, the C type and field.
#[track_caller]
pub const fn field(names: [&str; 4], rust: [usize; 2], c: [usize; 2]) {
    let [rust_type, rust_field, c_type, c_field] = names;
    let (what, ours, theirs) = if rust[0] != c[0] {
        ("at byte ", rust[0], c[0])
    } else if rust[1] != c[1] && c[1] != OPEN {
        ("as long as ", rust[1], c[1])
    } else {
        return;
    };
    let bytes = if rust[0] != c[0] { "" } else { " bytes" };
    stop([
        "layout: the C compiler has field `", c_field, "` of `", c_type, "` ", what,
        number(&mut [0; 20], theirs), bytes, "; your `", rust_type, ".", rust_field, "` is ", what,
        number(&mut [0; 20], ours), bytes, "",
    ])
}

/// Stops the build unless a Rust type's `[size, alignment]` are the C's.
#[track_caller]
pub const fn whole(names: [&str; 2], rust: [usize; 2], c: [usize; 2]) {
    if rust[0] != c[0] || rust[1] != c[1] {
        sizes(names, rust, c, "; a type that stops early is checked `as prefix of`")
    }
}

/// Stops the build when a Rust type that stands for the start of a C type
/// is longer, or more strictly aligned, than the C's.
#[track_caller]
pub const fn prefix(names: [&str; 2], rust: [usize; 2], c: [usize; 2]) {
    if rust[0] > c[0] || rust[1] > c[1] {
        sizes(names, rust, c, ", so it is no prefix of it")
    }
}

#[track_caller]
const fn sizes(names: [&str; 2], rust: [usize; 2], c: [usize; 2], hint: &str) -> ! {
    stop([
        "layout: the C compiler has `", names[1], "` ", number(&mut [0; 20], c[0]),
        " bytes long, aligned to ", number(&mut [0; 20], c[1]), "; your `", names[0], "` is ",
        number(&mut [0; 20], rust[0]), " bytes long, aligned to ", number(&mut [0; 20], rust[1]),
        hint, "", "", "", "",
    ])
}

/// `n` in decimal.
const fn number(room: &mut [u8; 20], mut n: usize) -> &str {
    let mut at = room.len();
    loop {
        at -= 1;
        room[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    text(room.split_at(at).1)
}

const fn text(bytes: &[u8]) -> &str {
    match core::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => "?",
    }
}

/// Stops the build with `parts` as its message.
#[track_caller]
const fn stop(parts: [&str; 17]) -> ! {
    let mut room = [0u8; 1024];
    let (mut used, mut part) = (0, 0);
    while part < parts.len() {
        let bytes = parts[part].as_bytes();
        let mut at = 0;
        while at < bytes.len() && used < room.len() {
            room[used] = bytes[at];
            used += 1;
            at += 1;
        }
        part += 1;
    }
    panic!("{}", text(room.split_at(used).0))
}

/// The C compiler's numbers, by the C's own names: `WHOLE` is a type's
/// `[size, alignment]`, `at::<field>` a field's `[offset, size]`, in bytes.
/// A type with no `at` is known by its size and alignment alone.
#[allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
