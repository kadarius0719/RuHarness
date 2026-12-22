//! Written by RuHarness, the same in every piece whose C opens files or calls
//! what stands here of C's library: never edited by hand or by a model. This
//! piece's Rust runs inside a C program whose `main` and other parts are
//! still C. They share the process's standard output and input, which C
//! buffers in its own library: Rust's `std::io::stdout` and `std::io::stdin`
//! keep buffers of their own that the C never flushes or sees, so output
//! would be lost or reordered and input misread. These functions go through
//! C's own streams instead, and end the program, read the clocks, read the
//! environment, say what happens when a signal arrives and name an error as C
//! does. Files the piece opens and closes itself are Rust's own (`std::fs`).
//! Writing to standard error needs nothing here: both sides leave it
//! unbuffered, so `eprint!` is right.
//!
//! A `Stream` is a C stream (`FILE *`) that crosses the piece's C interface:
//! one its caller hands in, or one it opens to hand out. It cannot be copied,
//! and `close` takes it, so the compiler refuses any use of it afterwards.
//! What the compiler cannot see is the same stream reached another way: a
//! second `Stream` made of the same pointer, one of C's three standard
//! streams asked for again, or the C side closing what it was handed. There
//! the Rust keeps to what the C keeps to: a closed stream is not used again.
//! `errno` is one place per thread, shared by C and Rust.
#![allow(dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::os::fd::{AsRawFd, IntoRawFd, OwnedFd};

/// C's `FILE`: only ever handled through a pointer, never looked into.
#[repr(C)]
struct CFile {
    _opaque: [u8; 0],
}

/// C's `struct utimbuf`: two `time_t`, the time of access first (the same on Apple's systems, glibc and musl).
#[repr(C)]
struct FileTimes {
    access: Seconds,
    modification: Seconds,
}

/// C's `time_t`: a `long` on Apple's systems, and on 64-bit glibc and musl.
type Seconds = std::ffi::c_long;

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
    /// C's standard error stream (named `__stderrp` on Apple's systems).
    #[cfg_attr(target_vendor = "apple", link_name = "__stderrp")]
    static mut stderr: *mut CFile;
    /// C's `fwrite`.
    fn fwrite(data: *const c_void, size: usize, count: usize, stream: *mut CFile) -> usize;
    /// C's `fread`.
    fn fread(data: *mut c_void, size: usize, count: usize, stream: *mut CFile) -> usize;
    /// C's `fflush`.
    fn fflush(stream: *mut CFile) -> c_int;
    /// C's `fseeko`: `fseek` with a 64-bit offset.
    fn fseeko(stream: *mut CFile, offset: i64, whence: c_int) -> c_int;
    /// C's `ftello`: `ftell` with a 64-bit result (`off_t` is 64 bits on Apple's systems, and on 64-bit glibc and musl).
    fn ftello(stream: *mut CFile) -> i64;
    /// C's `fgetc`.
    fn fgetc(stream: *mut CFile) -> c_int;
    /// C's `feof`.
    fn feof(stream: *mut CFile) -> c_int;
    /// C's `ferror`.
    fn ferror(stream: *mut CFile) -> c_int;
    /// C's `clearerr`.
    fn clearerr(stream: *mut CFile);
    /// C's `fileno`.
    fn fileno(stream: *mut CFile) -> c_int;
    /// C's `setvbuf`.
    fn setvbuf(stream: *mut CFile, buffer: *mut c_char, mode: c_int, size: usize) -> c_int;
    /// C's `fclose`.
    fn fclose(stream: *mut CFile) -> c_int;
    /// C's `fopen`.
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut CFile;
    /// C's `fdopen`.
    fn fdopen(descriptor: c_int, mode: *const c_char) -> *mut CFile;
    /// C's `isatty`.
    fn isatty(descriptor: c_int) -> c_int;
    /// C's `utime`.
    fn utime(path: *const c_char, times: *const FileTimes) -> c_int;
    /// C's `time`.
    fn time(place: *mut Seconds) -> Seconds;
    /// C's `perror`.
    fn perror(prefix: *const c_char);
    /// C's `sysctlbyname`, on Apple's systems only (glibc and musl have none).
    #[cfg(target_vendor = "apple")]
    fn sysctlbyname(
        name: *const c_char,
        value: *mut c_void,
        size: *mut usize,
        new_value: *mut c_void,
        new_size: usize,
    ) -> c_int;
    /// The place of C's `errno` (named `__error` on Apple's systems, `__errno_location` on glibc and musl).
    #[cfg_attr(target_vendor = "apple", link_name = "__error")]
    #[cfg_attr(not(target_vendor = "apple"), link_name = "__errno_location")]
    fn errno_place() -> *mut c_int;
    /// C's `getchar`.
    fn getchar() -> c_int;
    /// C's `getenv`.
    fn getenv(name: *const c_char) -> *mut c_char;
    /// C's `signal`, under a name of its own here: a handler's address, `SIG_DFL` (0) or `SIG_IGN` (1), and the same back, or `SIG_ERR` (-1).
    #[link_name = "signal"]
    fn c_signal(signal: c_int, action: usize) -> usize;
    /// C's `raise`, under a name of its own here: this module's is safe.
    #[link_name = "raise"]
    fn c_raise(signal: c_int) -> c_int;
    /// `backtrace` of Apple's systems and glibc.
    #[cfg(any(target_vendor = "apple", target_env = "gnu"))]
    fn backtrace(places: *mut *mut c_void, most: c_int) -> c_int;
    /// `backtrace_symbols` of the same.
    #[cfg(any(target_vendor = "apple", target_env = "gnu"))]
    fn backtrace_symbols(places: *const *mut c_void, count: c_int) -> *mut *mut c_char;
    /// C's `free`.
    #[cfg(any(target_vendor = "apple", target_env = "gnu"))]
    fn free(block: *mut c_void);
    /// C's `exit`.
    fn exit(code: c_int) -> !;
    /// C's `clock`.
    fn clock() -> ClockTicks;
    /// C's `strerror_r`, POSIX's own (glibc keeps that name for a function of another shape, and has this one, as musl does, as `__xpg_strerror_r`).
    #[cfg_attr(not(target_vendor = "apple"), link_name = "__xpg_strerror_r")]
    fn strerror_r(code: c_int, buffer: *mut c_char, size: usize) -> c_int;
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
///
/// As in C, one thread ends the program, once: two threads in `exit` at the
/// same time, or a call of it from an exit handler, are undefined. Called
/// only where the C calls `exit`.
pub fn exit_program(code: i32) -> ! {
    // SAFETY: C's `exit` may be called at any point of the program, by one
    // thread (the rule above, which no type can hold: the C calls it too).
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
    // `strerror` itself may keep its text in one place for all threads, which
    // another call overwrites; `strerror_r` writes the same words here.
    let mut text = [0u8; 1024];
    // SAFETY: the pointer and size come from a live array, which C writes a
    // NUL-terminated string into, cut to fit; for a number it does not know
    // it returns an error too, and writes `strerror`'s words for that.
    unsafe { strerror_r(code, text.as_mut_ptr().cast(), text.len()) };
    CStr::from_bytes_until_nul(&text)
        .map(|text| text.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A C stream (`FILE *`) this piece was handed by its caller, or opened to hand out: held by its address only, never looked into. It cannot be copied (pass `&Stream`), and dropping it closes nothing. As C requires, a `flush` or a `seek` stands between a write and a read of the same stream, and a `seek` between a read and a write unless the read met the end.
#[derive(PartialEq, Eq, Debug)]
pub struct Stream(*mut CFile);

// SAFETY: a `Stream` is an address. Everything done with it is one call of
// C's own stream functions, and each of those locks the stream for its whole
// call (POSIX), so any thread may make it.
unsafe impl Send for Stream {}
// SAFETY: as for `Send`: a shared `Stream` only ever passes its address to
// C's stream functions, which lock the stream themselves.
unsafe impl Sync for Stream {}

/// Where `Stream::seek` counts its offset from: C's `SEEK_SET` (0), `SEEK_CUR` (1) and `SEEK_END` (2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeekFrom { Start, Current, End }

/// How `Stream::set_buffering` keeps what is written: C's `_IOFBF` (0, until the buffer is full), `_IOLBF` (1, until the end of a line) and `_IONBF` (2, not at all).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Buffering { Full, Line, None }

impl Stream {
    /// The stream behind the `FILE *` a C caller passes, `None` for a null pointer; the caller promises that it is a stream C opened and has not closed, and that this piece makes no second `Stream` of the same pointer that is used after one of them is closed. Making a `Stream` again each time C passes the pointer is the normal way.
    pub unsafe fn from_raw(stream: *mut c_void) -> Option<Stream> {
        if stream.is_null() {
            return None;
        }
        Some(Stream(stream.cast()))
    }

    /// The stream as the `FILE *` the C side takes back or a C struct holds; once the C side has closed it, this `Stream` is not used again.
    pub fn as_raw(&self) -> *mut c_void {
        self.0.cast()
    }

    /// Read up to `buf.len()` bytes into `buf`; the count read, as C's `fread(buf, 1, len, stream)` returns it (fewer at the end of the stream or on an error: `at_end` and `failed` say which).
    pub fn read(&self, buf: &mut [u8]) -> usize {
        if buf.is_empty() {
            return 0;
        }
        // SAFETY: the pointer and length come from a live mutable slice, and
        // the stream is open (`from_raw`'s promise, or opened here).
        unsafe { fread(buf.as_mut_ptr().cast(), 1, buf.len(), self.0) }
    }

    /// The next byte, as C's `fgetc(stream)` (and `getc`) reads it; `None` at the end of the stream or on an error (C's `EOF`).
    pub fn read_byte(&self) -> Option<u8> {
        // SAFETY: the stream is open.
        let c = unsafe { fgetc(self.0) };
        u8::try_from(c).ok()
    }

    /// Write `bytes`; the count written, as C's `fwrite(bytes, 1, len, stream)` returns it.
    pub fn write(&self, bytes: &[u8]) -> usize {
        if bytes.is_empty() {
            return 0;
        }
        // SAFETY: the pointer and length come from a live slice, and the
        // stream is open.
        unsafe { fwrite(bytes.as_ptr().cast(), 1, bytes.len(), self.0) }
    }

    /// Write out what C still holds in the stream's buffer, as C's `fflush(stream)`; false when it failed.
    pub fn flush(&self) -> bool {
        // SAFETY: the stream is open.
        unsafe { fflush(self.0) == 0 }
    }

    /// Move the stream's place by `offset` bytes from `from`, as C's `fseek(stream, offset, from)` and `fseeko` do; `Err` holds C's error number (`errno`).
    pub fn seek(&self, offset: i64, from: SeekFrom) -> Result<(), i32> {
        let whence = match from {
            SeekFrom::Start => 0,
            SeekFrom::Current => 1,
            SeekFrom::End => 2,
        };
        // SAFETY: the stream is open, and `whence` is one of C's three.
        if unsafe { fseeko(self.0, offset, whence) } == 0 {
            return Ok(());
        }
        Err(errno())
    }

    /// The stream's place in bytes from its start, as C's `ftell(stream)` and `ftello` return it; `Err` holds C's error number (`errno`) where they return -1.
    pub fn position(&self) -> Result<i64, i32> {
        // SAFETY: the stream is open.
        let place = unsafe { ftello(self.0) };
        if place == -1 {
            return Err(errno());
        }
        Ok(place)
    }

    /// Whether a read has met the end of the stream, as C's `feof(stream) != 0`.
    pub fn at_end(&self) -> bool {
        // SAFETY: the stream is open.
        unsafe { feof(self.0) != 0 }
    }

    /// Whether a read or a write of the stream has failed, as C's `ferror(stream) != 0`.
    pub fn failed(&self) -> bool {
        // SAFETY: the stream is open.
        unsafe { ferror(self.0) != 0 }
    }

    /// Forget the stream's end and its failure, as C's `clearerr(stream)`.
    pub fn clear_error(&self) {
        // SAFETY: the stream is open.
        unsafe { clearerr(self.0) }
    }

    /// The number of the file descriptor under the stream, as C's `fileno(stream)` returns it.
    pub fn descriptor(&self) -> i32 {
        // SAFETY: the stream is open.
        unsafe { fileno(self.0) }
    }

    /// Set how the stream is buffered, in a buffer of `size` bytes that C takes itself, as C's `setvbuf(stream, NULL, mode, size)`; false when it failed. Called only before anything else is done with the stream: C leaves a later call undefined.
    pub fn set_buffering(&self, mode: Buffering, size: usize) -> bool {
        let mode = match mode {
            Buffering::Full => 0,
            Buffering::Line => 1,
            Buffering::None => 2,
        };
        // SAFETY: the stream is open, a null buffer lets C take its own, and
        // `mode` is one of C's three.
        unsafe { setvbuf(self.0, std::ptr::null_mut(), mode, size) == 0 }
    }

    /// Close the stream, as C's `fclose(stream)`: what it returns, 0, or C's `EOF` (-1) when it failed (`errno` says why). The stream is gone either way, for the whole program, the C included; `close` takes the `Stream`, so it cannot be used again.
    pub fn close(self) -> i32 {
        // SAFETY: the stream is open; this `Stream` ends here, and by
        // `from_raw`'s promise no other one of the same pointer is used.
        unsafe { fclose(self.0) }
    }

    /// Whether this is the very stream C calls `stdin`, as C's `stream == stdin`.
    pub fn is_standard_input(&self) -> bool {
        *self == standard_input()
    }

    /// Whether this is the very stream C calls `stdout`, as C's `stream == stdout`.
    pub fn is_standard_output(&self) -> bool {
        *self == standard_output()
    }

    /// Whether this is the very stream C calls `stderr`, as C's `stream == stderr`.
    pub fn is_standard_error(&self) -> bool {
        *self == standard_error()
    }
}

/// The stream C calls `stdin`; never closed by Rust code unless the C closes it at that place.
pub fn standard_input() -> Stream {
    // SAFETY: the value of C's own variable, set before the program's `main`.
    Stream(unsafe { stdin })
}

/// The stream C calls `stdout`; never closed by Rust code unless the C closes it at that place, and nothing is written to it afterwards.
pub fn standard_output() -> Stream {
    // SAFETY: the value of C's own variable, set before the program's `main`.
    Stream(unsafe { stdout })
}

/// The stream C calls `stderr`; never closed by Rust code unless the C closes it at that place, and nothing is written to it afterwards.
pub fn standard_error() -> Stream {
    // SAFETY: the value of C's own variable, set before the program's `main`.
    Stream(unsafe { stderr })
}

/// Open the file at `path` as C's `fopen(path, mode)`; `None` when it failed (`errno` says why). Only for a stream the C itself hands to another part of the program: a file this piece opens and closes itself is Rust's own (`std::fs`).
pub fn open_stream(path: &CStr, mode: &CStr) -> Option<Stream> {
    // SAFETY: both are NUL-terminated strings that live through the call.
    let stream = unsafe { fopen(path.as_ptr(), mode.as_ptr()) };
    (!stream.is_null()).then_some(Stream(stream))
}

/// Make a stream on the open file descriptor `descriptor`, as C's `fdopen(descriptor, mode)`: the stream owns the descriptor from then on, and closing it closes that too. `Err` gives the descriptor back, still open, when it failed (`errno` says why; dropping the descriptor closes it). An `int` from the C side becomes an `OwnedFd` in `src/ffi.rs` (`std::os::fd::OwnedFd::from_raw_fd`). Only for a stream the C itself hands to another part of the program.
pub fn stream_on_descriptor(descriptor: OwnedFd, mode: &CStr) -> Result<Stream, OwnedFd> {
    // SAFETY: `mode` is a NUL-terminated string that lives through the call,
    // and the descriptor is open and owned by nothing else.
    let stream = unsafe { fdopen(descriptor.as_raw_fd(), mode.as_ptr()) };
    if stream.is_null() {
        return Err(descriptor);
    }
    // The stream has it now: Rust no longer closes it.
    let _ = descriptor.into_raw_fd();
    Ok(Stream(stream))
}

/// Whether the file descriptor `descriptor` is a terminal, as C's `isatty(descriptor) != 0`.
pub fn is_terminal(descriptor: i32) -> bool {
    // SAFETY: `isatty` takes any number.
    unsafe { isatty(descriptor) != 0 }
}

/// C's `errno`: the error number the last failed call of C's library left in this thread.
pub fn errno() -> i32 {
    // SAFETY: C's errno accessor takes no argument and returns the place of
    // the calling thread's `errno`, valid for the whole thread.
    unsafe { *errno_place() }
}

/// Set C's `errno` to `code`, as C's `errno = code`.
pub fn set_errno(code: i32) {
    // SAFETY: as in `errno`; the place is the calling thread's own.
    unsafe { *errno_place() = code }
}

/// Set the times of the file at `path`, in whole seconds since 1970, as C's `utime(path, &{actime, modtime})`; what it returns, 0, or -1 when it failed (`errno` says why).
pub fn set_file_times(path: &CStr, access_seconds: i64, modification_seconds: i64) -> i32 {
    let times = FileTimes {
        access: access_seconds as Seconds,
        modification: modification_seconds as Seconds,
    };
    // SAFETY: a NUL-terminated string and a live struct of C's own layout.
    unsafe { utime(path.as_ptr(), &times) }
}

/// The time now, in whole seconds since 1970, as C's `time(NULL)` returns it.
pub fn now_seconds() -> i64 {
    // SAFETY: a null place is allowed: the time is only returned.
    let now = unsafe { time(std::ptr::null_mut()) };
    now as i64
}

/// The value of the environment variable `name`, as C's `getenv(name)` finds it: a copy, since C's own pointer is good only until the environment changes; `None` where `getenv` returns NULL, the variable is not set. C leaves it undefined to read the environment while another thread changes it: as the C does, call it only where nothing can be changing it.
pub fn env_var(name: &CStr) -> Option<CString> {
    // SAFETY: a NUL-terminated name that lives through the call; what C
    // returns is null or a NUL-terminated string that stays as it is until
    // the environment is changed (the rule above, which no type can hold: the
    // C of the program could change it), and it is copied here at once.
    unsafe {
        let value = getenv(name.as_ptr());
        (!value.is_null()).then(|| CStr::from_ptr(value).to_owned())
    }
}

/// What happens when a signal arrives, as C's `signal` takes it and gives it back: C's `SIG_DFL`, C's `SIG_IGN`, or a handler.
#[derive(Clone, Copy, Debug)]
pub enum SignalAction { Default, Ignore, Call(extern "C" fn(i32)) }

/// Say what happens from now on when `signal` arrives, as C's `signal(signal, action)`; `Ok` holds what happened until now, `Err` C's error number (`errno`): 22 (`EINVAL`) for a signal that cannot be handled. A handler runs between any two instructions of the program, in the middle of C's own library too: it does what the C's handler does and nothing more.
pub fn set_signal(signal: i32, action: SignalAction) -> Result<SignalAction, i32> {
    let given = match action {
        SignalAction::Default => 0,
        SignalAction::Ignore => 1,
        SignalAction::Call(handler) => handler as usize,
    };
    // SAFETY: 0 and 1 are C's `SIG_DFL` and `SIG_IGN`, anything else is the
    // address of a function of the type C asks for, which lives as long as
    // the program. What the handler does when it interrupts C's library no
    // type can hold: it keeps to what the C's own handler does (the rule
    // above).
    let before = unsafe { c_signal(signal, given) };
    match before {
        usize::MAX => Err(errno()),
        0 => Ok(SignalAction::Default),
        1 => Ok(SignalAction::Ignore),
        // SAFETY: C gives back what an earlier call was given: the address
        // of a handler of this type, the C side's or this piece's.
        handler => Ok(SignalAction::Call(unsafe {
            std::mem::transmute::<usize, extern "C" fn(i32)>(handler)
        })),
    }
}

/// Send `signal` to this program itself, as C's `raise(signal)`: 0 when it was sent. Its handler, when there is one, has run when this returns.
pub fn raise(signal: i32) -> i32 {
    // SAFETY: no memory is involved.
    unsafe { c_raise(signal) }
}

/// The calls the program is in, the innermost first, one line each, at most `most` of them, as C's `backtrace` and `backtrace_symbols` give them: the first is the function that calls this. Empty when there is nothing to tell. The lines hold addresses: no two runs give the same. On Apple's systems and glibc only.
#[cfg(any(target_vendor = "apple", target_env = "gnu"))]
#[inline(never)]
pub fn stack_lines(most: usize) -> Vec<CString> {
    // One more than asked for: the first is this function itself.
    let room = most.min(4096) + 1;
    let mut places: Vec<*mut c_void> = vec![std::ptr::null_mut(); room];
    // SAFETY: `places` has room for `room` addresses.
    let found = unsafe { backtrace(places.as_mut_ptr(), room as c_int) };
    // SAFETY: the first `found` places were just written.
    let lines = unsafe { backtrace_symbols(places.as_ptr(), found) };
    if lines.is_null() {
        return Vec::new();
    }
    // SAFETY: `lines` is an array of `found` NUL-terminated strings, copied
    // here, in one block that C says to give back with `free`.
    unsafe {
        let copied = (1..found.max(1) as usize)
            .map(|i| CStr::from_ptr(*lines.add(i)).to_owned())
            .collect();
        free(lines.cast());
        copied
    }
}

/// Write `prefix`, `: ` and the system's words for `errno` as one line to C's standard error stream, as C's `perror(prefix)`.
pub fn print_error(prefix: &CStr) {
    // SAFETY: a NUL-terminated string that lives through the call.
    unsafe { perror(prefix.as_ptr()) }
}

/// The system's value of the name `name` that holds a 32-bit integer, as C's `sysctlbyname(name, &value, &size, NULL, 0)` gives it (`hw.physicalcpu`, `hw.logicalcpu`); `Err` holds C's error number (`errno`): 2 (`ENOENT`) for a name the system does not know. On Apple's systems only.
#[cfg(target_vendor = "apple")]
pub fn system_number(name: &CStr) -> Result<i32, i32> {
    let mut value: i32 = 0;
    let mut size = std::mem::size_of::<i32>();
    // SAFETY: a NUL-terminated name, a live value of `size` bytes, and
    // nothing to set.
    let result = unsafe {
        sysctlbyname(
            name.as_ptr(),
            (&raw mut value).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if result != 0 {
        return Err(errno());
    }
    Ok(value)
}
