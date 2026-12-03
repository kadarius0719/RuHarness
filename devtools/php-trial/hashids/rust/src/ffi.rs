//! The C interface PHP's FFI loads (declared in ../hashids.h). Every `unsafe` of the crate is
//! here: PHP's pointers and lengths turned into slices, and the boxed handle.
//!
//! Results go into a buffer PHP owns (`out`, `cap`). A call returns the result's length; when
//! that is more than `cap`, nothing was copied and PHP fetches it with `hx_take`.
#![allow(clippy::missing_safety_doc)]

use crate::logic::{self, Decoded, EncodeError, Hashids, NewError, Num, Work};
use std::slice;

pub struct Handle {
    h: Hashids,
    w: Work,
    nums: Vec<Num>,
    keys: Vec<i64>,
    cps: Vec<u32>,
    dec: Decoded,
    /// The last result as bytes (an id, or decode's text form), for `hx_take`.
    text: Vec<u8>,
}

unsafe fn bytes<'a>(p: *const u8, len: usize) -> &'a [u8] {
    if p.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: PHP passes a pointer to `len` readable bytes.
        unsafe { slice::from_raw_parts(p, len) }
    }
}

unsafe fn ints<'a>(p: *const i64, n: usize) -> &'a [i64] {
    if p.is_null() || n == 0 {
        &[]
    } else {
        // SAFETY: PHP passes an int64_t array of at least `n` elements.
        unsafe { slice::from_raw_parts(p, n) }
    }
}

/// Copies `text` into PHP's buffer if it fits; returns its length either way.
unsafe fn give(text: &[u8], out: *mut u8, cap: usize) -> i64 {
    if text.len() <= cap && !text.is_empty() && !out.is_null() {
        // SAFETY: `out` has `cap` writable bytes, PHP-owned.
        unsafe { slice::from_raw_parts_mut(out, text.len()) }.copy_from_slice(text);
    }
    text.len() as i64
}

/// A new handle, or null with `*err`: 1 = alphabet too short, 2 = alphabet has a space,
/// 3 = hand this object to the PHP class (see `NewError::Fallback`), 4 = not UTF-8.
#[no_mangle]
pub unsafe extern "C" fn hx_new(
    salt: *const u8,
    salt_len: usize,
    min_len: i64,
    alphabet: *const u8,
    alphabet_len: usize,
    err: *mut i32,
) -> *mut Handle {
    let (salt, alphabet) = unsafe { (bytes(salt, salt_len), bytes(alphabet, alphabet_len)) };
    let made = match (std::str::from_utf8(salt), std::str::from_utf8(alphabet)) {
        (Ok(s), Ok(a)) => Hashids::new(s, min_len, a),
        _ => Err(NewError::Fallback),
    };
    let code = match made {
        Ok(h) => {
            let handle = Handle {
                h,
                w: Work::default(),
                nums: Vec::new(),
                keys: Vec::new(),
                cps: Vec::new(),
                dec: Decoded::default(),
                text: Vec::new(),
            };
            return Box::into_raw(Box::new(handle));
        }
        Err(NewError::TooShort) => 1,
        Err(NewError::Space) => 2,
        Err(NewError::Fallback) => 3,
    };
    if !err.is_null() {
        // SAFETY: PHP passes one int32_t it owns.
        unsafe { *err = code };
    }
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn hx_free(h: *mut Handle) {
    if !h.is_null() {
        // SAFETY: `h` came from `hx_new` and is freed once (PHP's __destruct).
        drop(unsafe { Box::from_raw(h) });
    }
}

fn encode_text(h: &mut Handle) -> Result<(), EncodeError> {
    h.cps.clear();
    let r = h.h.encode(&h.nums, if h.keys.is_empty() { None } else { Some(&h.keys) }, &mut h.w, &mut h.cps);
    h.text.clear();
    logic::push_utf8(&h.cps, &mut h.text);
    r
}

/// encode() of non-negative ints with list keys (PHP checked them). Returns the id's length.
#[no_mangle]
pub unsafe extern "C" fn hx_encode_ints(h: *mut Handle, nums: *const i64, n: usize, out: *mut u8, cap: usize) -> i64 {
    // SAFETY: `h` is a live handle from `hx_new`, used by one PHP object at a time.
    let h = unsafe { &mut *h };
    h.nums.clear();
    h.keys.clear();
    h.nums.extend(unsafe { ints(nums, n) }.iter().map(|&v| Num::Small(v.max(0) as u64)));
    let _ = encode_text(h);
    unsafe { give(&h.text, out, cap) }
}

/// encode() of any digit strings: `digits` is the values joined by ','; `keys` (nullable) the
/// array's keys when it is not a list. Returns the id's length, -1 for DivisionByZeroError in
/// the first loop, -2 for one in the main loop at element `*at`, -3 for malformed input.
#[no_mangle]
pub unsafe extern "C" fn hx_encode_list(
    h: *mut Handle,
    digits: *const u8,
    len: usize,
    keys: *const i64,
    n: usize,
    out: *mut u8,
    cap: usize,
    at: *mut i64,
) -> i64 {
    let h = unsafe { &mut *h };
    let digits = unsafe { bytes(digits, len) };
    h.nums.clear();
    for part in digits.split(|&b| b == b',') {
        match Num::from_decimal(part) {
            Some(v) => h.nums.push(v),
            None => return -3,
        }
    }
    h.keys.clear();
    if !keys.is_null() {
        h.keys.extend_from_slice(unsafe { ints(keys, n) });
    }
    if h.nums.len() != n || (!h.keys.is_empty() && h.keys.len() != n) {
        return -3;
    }
    match encode_text(h) {
        Ok(()) => unsafe { give(&h.text, out, cap) },
        Err(EncodeError::First) => -1,
        Err(EncodeError::Main { at: p }) => {
            if !at.is_null() {
                // SAFETY: PHP passes one int64_t it owns.
                unsafe { *at = p as i64 };
            }
            -2
        }
    }
}

/// decode(). Returns k >= 0: the values are k ints in `out` (none above PHP_INT_MAX, no
/// notices); -1: fetch the text form with `hx_take` ("i123,s18446744073709551616|s1844..."
/// values, then after '|' the values PHP's `%` sees as float-strings); -3: not UTF-8, ask PHP.
#[no_mangle]
pub unsafe extern "C" fn hx_decode(h: *mut Handle, s: *const u8, len: usize, out: *mut i64, cap: usize) -> i64 {
    let h = unsafe { &mut *h };
    let s = unsafe { bytes(s, len) };
    if h.h.decode(s, &mut h.w, &mut h.dec).is_err() {
        return -3;
    }
    let simple = h.dec.notices.is_empty() && h.dec.values.len() <= cap && !h.dec.values.iter().any(Num::above_i64);
    if simple {
        if !h.dec.values.is_empty() {
            // SAFETY: `out` is PHP's int64_t array of `cap` elements.
            let o = unsafe { slice::from_raw_parts_mut(out, cap) };
            for (d, v) in o.iter_mut().zip(&h.dec.values) {
                if let Num::Small(x) = v {
                    *d = *x as i64;
                }
            }
        }
        return h.dec.values.len() as i64;
    }
    h.text.clear();
    for (i, v) in h.dec.values.iter().enumerate() {
        if i > 0 {
            h.text.push(b',');
        }
        h.text.push(if v.above_i64() { b's' } else { b'i' });
        v.write_decimal(&mut h.text);
    }
    h.text.push(b'|');
    for (i, v) in h.dec.notices.iter().enumerate() {
        if i > 0 {
            h.text.push(b',');
        }
        v.write_decimal(&mut h.text);
    }
    -1
}

/// encodeHex(). Returns the id's length ("" when not hex).
#[no_mangle]
pub unsafe extern "C" fn hx_encode_hex(h: *mut Handle, s: *const u8, len: usize, out: *mut u8, cap: usize) -> i64 {
    let h = unsafe { &mut *h };
    let s = unsafe { bytes(s, len) };
    h.cps.clear();
    h.h.encode_hex(s, &mut h.w, &mut h.cps);
    h.text.clear();
    logic::push_utf8(&h.cps, &mut h.text);
    unsafe { give(&h.text, out, cap) }
}

/// decodeHex(). Returns the hex text's length; -1: a value is above PHP_INT_MAX or there are
/// notices (PHP runs decode() and dechex() itself, which throws or notices as the original);
/// -3: not UTF-8, ask PHP.
#[no_mangle]
pub unsafe extern "C" fn hx_decode_hex(h: *mut Handle, s: *const u8, len: usize, out: *mut u8, cap: usize) -> i64 {
    let h = unsafe { &mut *h };
    let s = unsafe { bytes(s, len) };
    if h.h.decode(s, &mut h.w, &mut h.dec).is_err() {
        return -3;
    }
    h.text.clear();
    if !h.dec.notices.is_empty() || !logic::hex_of(&h.dec.values, &mut h.text) {
        return -1;
    }
    unsafe { give(&h.text, out, cap) }
}

/// Copies the last result (see each call) into `out` if it fits; returns its length.
#[no_mangle]
pub unsafe extern "C" fn hx_take(h: *const Handle, out: *mut u8, cap: usize) -> i64 {
    let h = unsafe { &*h };
    unsafe { give(&h.text, out, cap) }
}
