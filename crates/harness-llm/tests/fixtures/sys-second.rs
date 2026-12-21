//! Written by RuHarness, the same in every piece that reads and writes files:
//! never edited by hand or by a model. This piece's Rust runs inside a C
//! program whose `main` and other parts are still C. They share the
//! process's standard output and input, which C buffers in its own library:
//! Rust's `std::io::stdout` and `std::io::stdin` keep buffers of their own
//! that the C never flushes or sees, so output would be lost or reordered and
//! input misread. These functions go through C's own streams instead, and end
//! the program, read the processor clock and name an error as C does. Files
//! the piece opens itself are Rust's own (`std::fs`). Standard error needs
//! nothing here: both sides leave it unbuffered, so `eprint!` is right.
#![allow(dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr};

/// C's `FILE`: only ever handled through a pointer, never looked into.
#[repr(C)]
struct CFile {
    _opaque: [u8; 0],
}

/// C's `clock_t` on Apple's systems.
#[cfg(target_vendor = "apple")]
type ClockTicks = std::ffi::c_ulong;
/// C's `clock_t` on other systems (glibc, musl).
#[cfg(not(target_vendor = "apple"))]
type ClockTicks = std::ffi::c_long;

unsafe extern "C" {
    /// C's standard output stream (named `__stdoutp` on Apple's systems).
    #[cfg_attr(target_vendor = "apple", link_name = "__stdoutp")]
    static mut stdout: *mut CFile;
    /// C's standard input stream (named `__stdinp` on Apple's systems).
    #[cfg_attr(target_vendor = "apple", link_name = "__stdinp")]
    static mut stdin: *mut CFile;
    /// C's `fwrite`.
    fn fwrite(data: *const c_void, size: usize, count: usize, stream: *mut CFile) -> usize;
    /// C's `fread`.
    fn fread(data: *mut c_void, size: usize, count: usize, stream: *mut CFile) -> usize;
    /// C's `fflush`.
    fn fflush(stream: *mut CFile) -> c_int;
    /// C's `fseeko`: `fseek` with a 64-bit offset.
    fn fseeko(stream: *mut CFile, offset: i64, whence: c_int) -> c_int;
    /// The place of C's `errno` (named `__error` on Apple's systems, `__errno_location` on glibc and musl).
    #[cfg_attr(target_vendor = "apple", link_name = "__error")]
    #[cfg_attr(not(target_vendor = "apple"), link_name = "__errno_location")]
    fn errno_place() -> *mut c_int;
    /// C's `getchar`.
    fn getchar() -> c_int;
    /// C's `exit`.
    fn exit(code: c_int) -> !;
    /// C's `clock`.
    fn clock() -> ClockTicks;
    /// C's `strerror`.
    fn strerror(code: c_int) -> *const c_char;
}

/// Write `bytes` to C's standard output stream; the count written, as C's `fwrite(bytes, 1, len, stdout)` returns it.
pub fn stdout_write(bytes: &[u8]) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    // SAFETY: the pointer and length come from a live slice, and `stdout` is
    // C's own stream, valid for the whole run of the program.
    unsafe { fwrite(bytes.as_ptr().cast(), 1, bytes.len(), stdout) }
}

/// Flush C's standard output stream, as C's `fflush(stdout)`; false when it failed.
pub fn stdout_flush() -> bool {
    // SAFETY: `stdout` is C's own stream, valid for the whole run.
    unsafe { fflush(stdout) == 0 }
}

/// Move the place the next byte written to C's standard output stream goes, by `offset` bytes from where it is now, as C's `fseek(stdout, offset, SEEK_CUR)`; `Err` holds C's error number (`errno`): 29 (`ESPIPE`) when standard output is a pipe.
pub fn stdout_seek(offset: i64) -> Result<(), i32> {
    // SAFETY: `stdout` is C's own stream, valid for the whole run; 1 is C's
    // `SEEK_CUR`.
    if unsafe { fseeko(stdout, offset, 1) } == 0 {
        return Ok(());
    }
    // SAFETY: C's errno accessor takes no argument and returns the place of
    // the calling thread's `errno`, valid for the whole thread.
    Err(unsafe { *errno_place() })
}

/// Read up to `buf.len()` bytes from C's standard input stream into `buf`; the count read, as C's `fread(buf, 1, len, stdin)` returns it (0 at the end of input).
pub fn stdin_read(buf: &mut [u8]) -> usize {
    if buf.is_empty() {
        return 0;
    }
    // SAFETY: the pointer and length come from a live mutable slice, and
    // `stdin` is C's own stream, valid for the whole run.
    unsafe { fread(buf.as_mut_ptr().cast(), 1, buf.len(), stdin) }
}

/// The next byte of C's standard input stream, as C's `getchar()` reads it; `None` at the end of input or on an error (C's `EOF`).
pub fn stdin_byte() -> Option<u8> {
    // SAFETY: `getchar` takes no argument and reads C's own stream.
    let c = unsafe { getchar() };
    u8::try_from(c).ok()
}

/// End the program with `code`, as C's `exit(code)` does: C's buffers are flushed and C's exit handlers run; never returns.
pub fn exit_program(code: i32) -> ! {
    // SAFETY: C's `exit` may be called at any point of the program.
    unsafe { exit(code) }
}

/// The processor time the program has used, in ticks of `CLOCKS_PER_SEC`, as C's `clock()` returns it.
pub fn cpu_clock() -> u64 {
    // SAFETY: `clock` takes no argument.
    let ticks = unsafe { clock() };
    ticks as u64
}

/// C's `CLOCKS_PER_SEC`: 1000000 on every system that follows POSIX's XSI rules (macOS, glibc, musl).
pub const CLOCKS_PER_SEC: u64 = 1_000_000;

/// The system's own words for the error number `code`, as C's `strerror(code)` gives them (`code` is `std::io::Error::raw_os_error()`, C's `errno`).
pub fn error_text(code: i32) -> String {
    // SAFETY: `strerror` returns a pointer to a NUL-terminated string that
    // stays valid at least until the next call; it is copied at once.
    let text = unsafe { strerror(code) };
    if text.is_null() {
        return String::new();
    }
    // SAFETY: not null, and NUL-terminated as above.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}
