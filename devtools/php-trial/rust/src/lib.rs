//! The PHP trial's Rust library: the crossing-cost probes (part B) and a hashids core (part D).
//! All logic is safe Rust in `logic`; every `unsafe` line is in `ffi`, the C interface PHP's
//! FFI loads.

#[forbid(unsafe_code)]
pub mod logic;

mod ffi;
