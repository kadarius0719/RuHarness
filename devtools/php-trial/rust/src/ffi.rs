//! The C interface PHP's FFI loads (header: php/trial.h). Every `unsafe` of the crate is here:
//! turning PHP's pointers and lengths into slices, and the boxed hashids handle.
#![allow(clippy::missing_safety_doc)]

use crate::logic;
use std::slice;

/// A slice from a pointer and length; a null pointer or zero length is the empty slice.
unsafe fn bytes<'a>(p: *const u8, len: usize) -> &'a [u8] {
    if p.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: the caller (PHP) passes a pointer to `len` readable bytes.
        unsafe { slice::from_raw_parts(p, len) }
    }
}

unsafe fn bytes_mut<'a>(p: *mut u8, len: usize) -> &'a mut [u8] {
    if p.is_null() || len == 0 {
        &mut []
    } else {
        // SAFETY: the caller passes a buffer of `len` writable bytes it owns.
        unsafe { slice::from_raw_parts_mut(p, len) }
    }
}

// --- Part B probes ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn rt_zero() -> i64 {
    0
}

#[no_mangle]
pub extern "C" fn rt_inc(x: i64) -> i64 {
    x.wrapping_add(1)
}

#[no_mangle]
pub unsafe extern "C" fn rt_sum_bytes(s: *const u8, len: usize) -> i64 {
    logic::sum_bytes(unsafe { bytes(s, len) })
}

/// Reverse into PHP's buffer; returns the length, or -1 if it does not fit.
#[no_mangle]
pub unsafe extern "C" fn rt_rev_into(s: *const u8, len: usize, out: *mut u8, cap: usize) -> i64 {
    let (s, out) = unsafe { (bytes(s, len), bytes_mut(out, cap)) };
    logic::reverse_into(s, out).map_or(-1, |n| n as i64)
}

/// Reverse into a buffer Rust allocates; its length goes to `*out_len`. Free it with `rt_free`.
#[no_mangle]
pub unsafe extern "C" fn rt_rev_alloc(s: *const u8, len: usize, out_len: *mut usize) -> *mut u8 {
    let s = unsafe { bytes(s, len) };
    let v: Vec<u8> = s.iter().rev().copied().collect();
    into_raw(v, out_len)
}

fn into_raw(v: Vec<u8>, out_len: *mut usize) -> *mut u8 {
    let b = v.into_boxed_slice();
    if !out_len.is_null() {
        // SAFETY: PHP passes a pointer to one size_t it owns.
        unsafe { *out_len = b.len() };
    }
    Box::into_raw(b) as *mut u8
}

#[no_mangle]
pub unsafe extern "C" fn rt_free(p: *mut u8, len: usize) {
    if !p.is_null() {
        // SAFETY: `p` and `len` came from `into_raw` and are freed once.
        drop(unsafe { Box::from_raw(slice::from_raw_parts_mut(p, len) as *mut [u8]) });
    }
}

/// Integers in, "1,22,333" out into PHP's buffer; returns the length or -1 if it does not fit.
#[no_mangle]
pub unsafe extern "C" fn rt_ints_to_str(nums: *const i64, n: usize, out: *mut u8, cap: usize) -> i64 {
    let nums: &[i64] = if nums.is_null() || n == 0 { &[] } else { unsafe { slice::from_raw_parts(nums, n) } };
    let mut v = Vec::with_capacity(32);
    logic::ints_to_str(nums, &mut v);
    copy_out(&v, out, cap)
}

/// "1,22,333" in, integers out into PHP's int64_t buffer; returns how many, or -1.
#[no_mangle]
pub unsafe extern "C" fn rt_str_to_ints(s: *const u8, len: usize, out: *mut i64, cap: usize) -> i64 {
    let s = unsafe { bytes(s, len) };
    let out: &mut [i64] = if out.is_null() || cap == 0 { &mut [] } else { unsafe { slice::from_raw_parts_mut(out, cap) } };
    logic::str_to_ints(s, out).map_or(-1, |n| n as i64)
}

fn copy_out(v: &[u8], out: *mut u8, cap: usize) -> i64 {
    let out = unsafe { bytes_mut(out, cap) };
    match out.get_mut(..v.len()) {
        Some(d) => {
            d.copy_from_slice(v);
            v.len() as i64
        }
        None => -1,
    }
}

// --- Part D: hashids --------------------------------------------------------------------------

/// A new hashids handle, or null with `*err` set: 1 = the alphabet is too short, 2 = it has a
/// space (PHP's two exceptions), 3 = unsupported here (non-ASCII; the caller uses PHP).
#[no_mangle]
pub unsafe extern "C" fn rt_hashids_new(
    salt: *const u8,
    salt_len: usize,
    min_len: i64,
    alphabet: *const u8,
    alphabet_len: usize,
    err: *mut i32,
) -> *mut logic::Hashids {
    let (salt, alphabet) = unsafe { (bytes(salt, salt_len), bytes(alphabet, alphabet_len)) };
    let code = match logic::Hashids::new(salt, min_len, alphabet) {
        Ok(h) => return Box::into_raw(Box::new(h)),
        Err(logic::Error::Invalid(m)) if m.contains("16") => 1,
        Err(logic::Error::Invalid(_)) => 2,
        Err(logic::Error::Unsupported) => 3,
    };
    if !err.is_null() {
        unsafe { *err = code };
    }
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn rt_hashids_free(h: *mut logic::Hashids) {
    if !h.is_null() {
        // SAFETY: `h` came from `rt_hashids_new` and is freed once.
        drop(unsafe { Box::from_raw(h) });
    }
}

/// Encode into PHP's buffer; returns the length, or -1 if `cap` is too small.
#[no_mangle]
pub unsafe extern "C" fn rt_hashids_encode(
    h: *const logic::Hashids,
    nums: *const i64,
    n: usize,
    out: *mut u8,
    cap: usize,
) -> i64 {
    // SAFETY: `h` is a live handle from `rt_hashids_new`.
    let h = unsafe { &*h };
    let nums: &[i64] = if nums.is_null() || n == 0 { &[] } else { unsafe { slice::from_raw_parts(nums, n) } };
    let mut v = Vec::with_capacity(32);
    h.encode(nums, &mut v);
    copy_out(&v, out, cap)
}

/// Decode into PHP's int64_t buffer; returns how many (0 = PHP's `[]`), -1 if `cap` is too
/// small, -2 if unsupported here (the caller asks PHP).
#[no_mangle]
pub unsafe extern "C" fn rt_hashids_decode(
    h: *const logic::Hashids,
    s: *const u8,
    len: usize,
    out: *mut i64,
    cap: usize,
) -> i64 {
    let h = unsafe { &*h };
    let s = unsafe { bytes(s, len) };
    let mut v = Vec::with_capacity(8);
    match h.decode(s, &mut v) {
        Err(_) => -2,
        Ok(()) if v.len() > cap => -1,
        Ok(()) => {
            let out: &mut [i64] = if v.is_empty() { &mut [] } else { unsafe { slice::from_raw_parts_mut(out, cap) } };
            out[..v.len()].copy_from_slice(&v);
            v.len() as i64
        }
    }
}
