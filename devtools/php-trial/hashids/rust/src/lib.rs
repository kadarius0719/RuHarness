//! hashids (vinkla/hashids 5.x) in Rust, for the PHP trial's day two. All logic is safe Rust in
//! `logic` (and its `big` numbers); every `unsafe` line is in `ffi`, the C interface PHP's FFI
//! loads (header: ../hashids.h).

#[forbid(unsafe_code)]
pub mod logic;

mod ffi;
