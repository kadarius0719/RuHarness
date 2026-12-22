//! What the harness's `src/sys.rs` stands for of C's library (2026-12-21),
//! compiled and run for real through the public texts of harness-llm.
//!
//! - Every item beside the nine a file piece always had, under a C `main`
//!   that opens the streams, hands them to a Rust library laid out as
//!   migrate writes it, and checks with C's own library what the Rust did
//!   and what it left behind.
//! - A piece that opens no file and works on a stream it is handed, judged
//!   end to end: the names the module stands for are in no class of the
//!   judge's, so its import check needs nothing new; and the module's items
//!   that are in one (`open_stream`, `now_seconds`) are refused when the
//!   piece's C does not call what they stand for.

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The crate `name` in `crate_dir`, laid out as migrate writes it for a
/// piece that gets the module and not the memory grant.
fn write_crate(crate_dir: &Path, name: &str, logic: &str, ffi: &str) {
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest(name),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(true, false, false),
    );
    write(&crate_dir.join(harness_llm::SYS_PATH), harness_llm::SYS_RS);
    write(&crate_dir.join("src/logic.rs"), logic);
    write(&crate_dir.join("src/ffi.rs"), ffi);
}

/// Safe Rust over the module's items, each function one thing a C piece
/// does with C's library.
const ALL_LOGIC: &str = r#"use crate::sys::{self, Buffering, SeekFrom, Stream};
use std::ffi::CStr;
use std::os::fd::OwnedFd;

/// Write, move, read back; bit by bit what went as C says it goes.
pub fn round_trip(stream: &Stream) -> i32 {
    let mut ok = stream.write(b"hello world") == 11 && stream.write(&[]) == 0;
    ok &= stream.flush() && stream.position() == Ok(11);
    ok &= stream.seek(6, SeekFrom::Start).is_ok() && stream.position() == Ok(6);
    let mut buf = [0u8; 3];
    ok &= stream.read(&mut buf) == 3 && &buf == b"wor" && stream.read(&mut []) == 0;
    ok &= stream.seek(-1, SeekFrom::Current).is_ok() && stream.read_byte() == Some(b'r');
    ok &= stream.seek(-1, SeekFrom::End).is_ok() && stream.read_byte() == Some(b'd');
    ok &= !stream.at_end() && stream.read_byte().is_none() && stream.at_end();
    ok &= !stream.failed();
    stream.clear_error();
    ok &= !stream.at_end();
    let mut buf = [0u8; 64];
    ok &= stream.seek(0, SeekFrom::Start).is_ok() && stream.read(&mut buf) == 11;
    ok &= stream.at_end() && !stream.failed() && &buf[..11] == b"hello world";
    ok &= stream.seek(2, SeekFrom::Start).is_ok() && !stream.at_end();
    ok as i32
}

/// Reading a stream opened only for writing fails, and says so.
pub fn failing_read(stream: &Stream) -> i32 {
    let mut ok = !stream.failed() && stream.read(&mut [0u8; 4]) == 0;
    ok &= stream.failed() && !stream.at_end() && stream.read_byte().is_none();
    stream.clear_error();
    ok &= !stream.failed();
    ok as i32
}

/// Where a stream that has no place says so: C's error number.
pub fn no_place(stream: &Stream) -> i32 {
    let moved = stream.seek(0, SeekFrom::Start);
    let place = stream.position();
    match (moved, place) {
        (Err(a), Err(b)) if a == b => a,
        _ => 0,
    }
}

pub fn descriptor(stream: &Stream) -> i32 {
    stream.descriptor()
}

pub fn buffering(stream: &Stream, mode: i32) -> i32 {
    let mode = match mode {
        0 => Buffering::Full,
        1 => Buffering::Line,
        _ => Buffering::None,
    };
    stream.set_buffering(mode, 4096) as i32
}

pub fn put(stream: &Stream, bytes: &[u8]) -> i32 {
    stream.write(bytes) as i32
}

pub fn close(stream: Stream) -> i32 {
    stream.close()
}

/// Which of C's three streams: 1 input, 2 output, 4 error.
pub fn which(stream: &Stream) -> i32 {
    (stream.is_standard_input() as i32)
        | (stream.is_standard_output() as i32) << 1
        | (stream.is_standard_error() as i32) << 2
}

pub fn standard(which: i32) -> Stream {
    match which {
        0 => sys::standard_input(),
        1 => sys::standard_output(),
        _ => sys::standard_error(),
    }
}

pub fn open(path: &CStr, mode: &CStr) -> Option<Stream> {
    sys::open_stream(path, mode)
}

/// A stream may be used from another thread, as C's may, and handed to it.
/// A descriptor no stream could be made on comes back, still open: closed
/// here without losing `errno`, as C does it.
pub fn on_descriptor(descriptor: OwnedFd, mode: &CStr) -> Option<Stream> {
    let stream = match sys::stream_on_descriptor(descriptor, mode) {
        Ok(stream) => stream,
        Err(descriptor) => {
            let code = sys::errno();
            drop(descriptor);
            sys::set_errno(code);
            return None;
        }
    };
    let start = std::thread::Builder::new().stack_size(1 << 16);
    let wrote = start.spawn(move || (stream.write(b"thread ") == 7).then_some(stream));
    wrote.ok()?.join().ok()?
}

/// The system's words for `code`, asked by four threads at once: each gets
/// its own, not another's.
pub fn words(code: i32) -> String {
    std::thread::scope(|scope| {
        for other in 1..4 {
            let start = std::thread::Builder::new().stack_size(1 << 16);
            let _ = start.spawn_scoped(scope, move || {
                (0..500).for_each(|n| drop(sys::error_text(n % 40 + other * 1000)));
            });
        }
        let first = sys::error_text(code);
        let same = (0..500).all(|_| sys::error_text(code) == first);
        same.then_some(first).unwrap_or_default()
    })
}

pub fn terminal(descriptor: i32) -> i32 {
    sys::is_terminal(descriptor) as i32
}

pub fn error_number() -> i32 {
    sys::errno()
}

pub fn set_error_number(code: i32) {
    sys::set_errno(code);
}

pub fn times(path: &CStr, access: i64, modification: i64) -> i32 {
    sys::set_file_times(path, access, modification)
}

pub fn now() -> i64 {
    sys::now_seconds()
}

pub fn complain(prefix: &CStr) {
    sys::print_error(prefix);
}

/// The copy of a variable's value outlives a change of the environment.
pub fn variable(name: &CStr, change: impl Fn()) -> Option<std::ffi::CString> {
    let value = sys::env_var(name);
    change();
    value
}

static ARRIVED: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub fn arrived(signal: i32) {
    ARRIVED.store(signal, std::sync::atomic::Ordering::SeqCst);
}

/// A handler set, reached by a signal this very program raises, ignored,
/// taken away again; and the calls the program is in.
pub fn signals() -> i32 {
    use sys::SignalAction::{Call, Default, Ignore};
    let handler: extern "C" fn(i32) = crate::ffi::on_signal;
    let is_ours = |a| matches!(a, Ok(Call(h)) if h as usize == handler as usize);
    let mut ok = matches!(sys::set_signal(15, Call(handler)), Ok(Default));
    ok &= sys::raise(15) == 0;
    ok &= ARRIVED.swap(0, std::sync::atomic::Ordering::SeqCst) == 15;
    ok &= is_ours(sys::set_signal(15, Ignore)) && sys::raise(15) == 0;
    ok &= ARRIVED.load(std::sync::atomic::Ordering::SeqCst) == 0;
    ok &= matches!(sys::set_signal(15, Default), Ok(Ignore));
    ok &= matches!(sys::set_signal(9, Ignore), Err(22));
    let lines = sys::stack_lines(3);
    ok &= lines.len() == 3 && lines.iter().all(|l| !l.is_empty());
    ok &= sys::stack_lines(0).is_empty();
    ok as i32
}
"#;

/// The wrapper: every `FILE *` becomes a `Stream` here, and one the Rust
/// made goes back as a pointer.
const ALL_FFI: &str = r#"use crate::logic;
use crate::sys::Stream;
use std::ffi::{c_char, c_void, CStr};
use std::os::fd::{FromRawFd, OwnedFd};

unsafe fn with(stream: *mut c_void, f: impl Fn(&Stream) -> i32) -> i32 {
    match unsafe { Stream::from_raw(stream) } {
        Some(stream) => f(&stream),
        None => -99,
    }
}

fn out(stream: Option<Stream>) -> *mut c_void {
    stream.map_or(std::ptr::null_mut(), |s| s.as_raw())
}

#[no_mangle]
pub unsafe extern "C" fn rs_round_trip(stream: *mut c_void) -> i32 {
    unsafe { with(stream, logic::round_trip) }
}
#[no_mangle]
pub unsafe extern "C" fn rs_failing_read(stream: *mut c_void) -> i32 {
    unsafe { with(stream, logic::failing_read) }
}
#[no_mangle]
pub unsafe extern "C" fn rs_no_place(stream: *mut c_void) -> i32 {
    unsafe { with(stream, logic::no_place) }
}
#[no_mangle]
pub unsafe extern "C" fn rs_descriptor(stream: *mut c_void) -> i32 {
    unsafe { with(stream, logic::descriptor) }
}
#[no_mangle]
pub unsafe extern "C" fn rs_buffering(stream: *mut c_void, mode: i32) -> i32 {
    unsafe { with(stream, |s| logic::buffering(s, mode)) }
}
#[no_mangle]
pub unsafe extern "C" fn rs_put(stream: *mut c_void, bytes: *const c_char) -> i32 {
    let bytes = unsafe { CStr::from_ptr(bytes) }.to_bytes();
    unsafe { with(stream, |s| logic::put(s, bytes)) }
}
#[no_mangle]
pub unsafe extern "C" fn rs_close(stream: *mut c_void) -> i32 {
    unsafe { Stream::from_raw(stream) }.map_or(-99, logic::close)
}
#[no_mangle]
pub unsafe extern "C" fn rs_which(stream: *mut c_void) -> i32 {
    unsafe { with(stream, logic::which) }
}
#[no_mangle]
pub extern "C" fn rs_standard(which: i32) -> *mut c_void {
    logic::standard(which).as_raw()
}
#[no_mangle]
pub unsafe extern "C" fn rs_open(path: *const c_char, mode: *const c_char) -> *mut c_void {
    out(logic::open(unsafe { CStr::from_ptr(path) }, unsafe { CStr::from_ptr(mode) }))
}
#[no_mangle]
pub unsafe extern "C" fn rs_on_descriptor(descriptor: i32, mode: *const c_char) -> *mut c_void {
    let descriptor = unsafe { OwnedFd::from_raw_fd(descriptor) };
    out(logic::on_descriptor(descriptor, unsafe { CStr::from_ptr(mode) }))
}
/// Whether the Rust's words for `code` are `words`.
#[no_mangle]
pub unsafe extern "C" fn rs_same_words(code: i32, words: *const c_char) -> i32 {
    (logic::words(code).as_bytes() == unsafe { CStr::from_ptr(words) }.to_bytes()) as i32
}
#[no_mangle]
pub extern "C" fn rs_terminal(descriptor: i32) -> i32 {
    logic::terminal(descriptor)
}
#[no_mangle]
pub extern "C" fn rs_errno() -> i32 {
    logic::error_number()
}
#[no_mangle]
pub extern "C" fn rs_set_errno(code: i32) {
    logic::set_error_number(code);
}
#[no_mangle]
pub unsafe extern "C" fn rs_times(path: *const c_char, access: i64, modification: i64) -> i32 {
    logic::times(unsafe { CStr::from_ptr(path) }, access, modification)
}
pub(crate) extern "C" fn on_signal(signal: i32) {
    logic::arrived(signal);
}
#[no_mangle]
pub extern "C" fn rs_signals() -> i32 {
    logic::signals()
}
#[no_mangle]
pub extern "C" fn rs_now() -> i64 {
    logic::now()
}
#[no_mangle]
pub unsafe extern "C" fn rs_complain(prefix: *const c_char) {
    logic::complain(unsafe { CStr::from_ptr(prefix) });
}
/// Whether the variable `name` is `value` (null: not set), and the copy of
/// it stays so once `change` has set it to something else.
#[no_mangle]
pub unsafe extern "C" fn rs_variable(
    name: *const c_char,
    value: *const c_char,
    change: extern "C" fn(),
) -> i32 {
    let found = logic::variable(unsafe { CStr::from_ptr(name) }, || change());
    match (found, value.is_null()) {
        (None, true) => 1,
        (Some(found), false) => (found.as_c_str() == unsafe { CStr::from_ptr(value) }) as i32,
        _ => 0,
    }
}
"#;

/// What only Apple's systems have.
const APPLE_LOGIC: &str = "\npub fn number(name: &CStr) -> i32 {\n    \
match sys::system_number(name) {\n        Ok(n) => n,\n        Err(code) => -code,\n    }\n}\n";
const APPLE_FFI: &str = "#[no_mangle]\n\
pub unsafe extern \"C\" fn rs_number(name: *const c_char) -> i32 {\n    \
logic::number(unsafe { CStr::from_ptr(name) })\n}\n";

/// The C side: argument 1 is a folder of its own to write in. Prints one
/// line per failed check, then the count.
const ALL_MAIN: &str = r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#ifdef __APPLE__
#include <sys/sysctl.h>
int rs_number(const char *name);
#endif

int rs_round_trip(FILE *f);
int rs_failing_read(FILE *f);
int rs_no_place(FILE *f);
int rs_descriptor(FILE *f);
int rs_buffering(FILE *f, int mode);
int rs_put(FILE *f, const char *bytes);
int rs_close(FILE *f);
int rs_which(FILE *f);
FILE *rs_standard(int which);
FILE *rs_open(const char *path, const char *mode);
FILE *rs_on_descriptor(int fd, const char *mode);
int rs_same_words(int code, const char *words);
int rs_terminal(int fd);
int rs_errno(void);
void rs_set_errno(int code);
int rs_times(const char *path, int64_t access, int64_t modification);
int64_t rs_now(void);
int rs_signals(void);
void rs_complain(const char *prefix);
int rs_variable(const char *name, const char *value, void (*change)(void));

static void change(void) { setenv("RS_NAME", "another value, and a longer one", 1); }

static int failures = 0;
static int checks = 0;
#define CHECK(cond) do { checks++; if (!(cond)) { failures++; \
  printf("line %d failed: %s (errno %d)\n", __LINE__, #cond, errno); } } while (0)

static long long size_of(const char *path) {
  struct stat st;
  return stat(path, &st) == 0 ? (long long)st.st_size : -1;
}

int main(int argc, char **argv) {
  if (argc != 2 || chdir(argv[1]) != 0) return 2;
  char back[64];

  /* A null pointer is no stream. */
  CHECK(rs_descriptor(NULL) == -99);

  /* Written, moved in, read back; then left where the Rust left it. */
  FILE *f = fopen("round.bin", "w+b");
  CHECK(rs_descriptor(f) == fileno(f));
  CHECK(rs_round_trip(f) == 1);
  CHECK(ftell(f) == 2);
  CHECK(fgetc(f) == 'l');
  CHECK(rs_which(f) == 0);
  CHECK(rs_close(f) == 0);
  CHECK(size_of("round.bin") == 11);

  /* A read that fails, and its mark cleared, as C sees them. */
  f = fopen("write-only.bin", "wb");
  CHECK(rs_failing_read(f) == 1);
  CHECK(ferror(f) == 0);
  CHECK(fclose(f) == 0);

  /* A close that fails: the descriptor under the stream is gone. */
  f = fopen("gone.bin", "wb");
  CHECK(close(fileno(f)) == 0);
  CHECK(rs_close(f) == EOF && errno == EBADF);

  /* Buffering: whole blocks, whole lines, nothing kept. */
  for (int mode = 0; mode < 3; mode++) {
    f = fopen("buffered.bin", "wb");
    CHECK(rs_buffering(f, mode) == 1);
    CHECK(rs_put(f, "ab") == 2);
    CHECK(size_of("buffered.bin") == (mode == 2 ? 2 : 0));
    CHECK(rs_put(f, "c\n") == 2);
    CHECK(size_of("buffered.bin") == (mode == 0 ? 0 : 4));
    CHECK(rs_close(f) == 0);
    CHECK(size_of("buffered.bin") == 4);
  }

  /* The three standard streams, by identity both ways. */
  CHECK(rs_which(stdin) == 1);
  CHECK(rs_which(stdout) == 2);
  CHECK(rs_which(stderr) == 4);
  CHECK(rs_standard(0) == stdin);
  CHECK(rs_standard(1) == stdout);
  CHECK(rs_standard(2) == stderr);

  /* A stream the Rust opens and hands out; one it cannot open. */
  f = rs_open("handed.txt", "w+");
  CHECK(f != NULL);
  CHECK(fputs("from C", f) >= 0 && fflush(f) == 0);
  CHECK(size_of("handed.txt") == 6);
  CHECK(fclose(f) == 0);
  errno = 0;
  CHECK(rs_open("no-such-file", "rb") == NULL);
  CHECK(errno == ENOENT && rs_errno() == 2);

  /* A stream the Rust makes on a descriptor: a pipe's end. It has no
     place to move to. */
  int ends[2];
  CHECK(pipe(ends) == 0);
  f = rs_on_descriptor(ends[1], "wb");
  CHECK(f != NULL);
  CHECK(rs_no_place(f) == ESPIPE);
  CHECK(fputs("both", f) >= 0);
  CHECK(rs_close(f) == 0);
  CHECK(read(ends[0], back, sizeof(back)) == 11 && memcmp(back, "thread both", 11) == 0);
  CHECK(read(ends[0], back, sizeof(back)) == 0);
  CHECK(rs_terminal(ends[0]) == 0);
  /* No stream can be made: the descriptor is given back, and closed. */
  errno = 0;
  CHECK(rs_on_descriptor(ends[0], "no mode") == NULL && errno == EINVAL);
  errno = 0;
  CHECK(close(ends[0]) == -1 && errno == EBADF);

  /* Terminals: a pipe and /dev/null are none, a pseudo-terminal is one. */
  CHECK(!isatty(0) && rs_terminal(0) == 0);
  int null_fd = open("/dev/null", O_RDWR);
  CHECK(rs_terminal(null_fd) == 0);
  close(null_fd);
  CHECK(rs_terminal(-1) == 0);
  int master = posix_openpt(O_RDWR | O_NOCTTY);
  CHECK(master >= 0 && grantpt(master) == 0 && unlockpt(master) == 0);
  int slave = open(ptsname(master), O_RDWR | O_NOCTTY);
  CHECK(slave >= 0 && rs_terminal(slave) == 1);
  close(slave);
  close(master);

  /* errno, read and set on one side, seen on the other. */
  errno = 34;
  CHECK(rs_errno() == 34);
  rs_set_errno(17);
  CHECK(errno == 17);
  rs_set_errno(0);
  CHECK(errno == 0);

  /* The words for an error number, known or not, are strerror's. */
  int codes[] = {0, 1, ENOENT, EINVAL, ESPIPE, 9999, -1};
  for (int i = 0; i < 7; i++) {
    snprintf(back, sizeof(back), "%s", strerror(codes[i]));
    CHECK(rs_same_words(codes[i], back) == 1);
  }

  /* A file's times, by its name. */
  struct stat st;
  CHECK(rs_times("round.bin", 1000000007, 1234567890) == 0);
  CHECK(stat("round.bin", &st) == 0);
  CHECK(st.st_atime == 1000000007 && st.st_mtime == 1234567890);
  errno = 0;
  CHECK(rs_times("no-such-file", 1, 2) == -1 && errno == ENOENT);

  /* The clock on the wall. */
  time_t before = time(NULL);
  int64_t now = rs_now();
  CHECK(before <= now && now <= time(NULL));

#ifdef __APPLE__
  int cores = 0;
  size_t size = sizeof(cores);
  CHECK(sysctlbyname("hw.physicalcpu", &cores, &size, NULL, 0) == 0);
  CHECK(rs_number("hw.physicalcpu") >= 1 && rs_number("hw.physicalcpu") == cores);
  CHECK(rs_number("hw.no.such.name") == -ENOENT);
#endif

  /* An environment variable: its value whatever its bytes, an empty one,
     one that is not set. */
  setenv("RS_NAME", "one \xff two", 1);
  CHECK(rs_variable("RS_NAME", "one \xff two", change) == 1);
  CHECK(strcmp(getenv("RS_NAME"), "another value, and a longer one") == 0);
  setenv("RS_EMPTY", "", 1);
  CHECK(rs_variable("RS_EMPTY", "", change) == 1);
  unsetenv("RS_NOT_SET");
  CHECK(rs_variable("RS_NOT_SET", NULL, change) == 1);

  /* Signals: this program's own, raised by itself. */
  CHECK(rs_signals() == 1);

  /* The system's words for errno, on standard error. */
  rs_set_errno(ENOENT);
  rs_complain("piece");
  errno = ENOENT;
  perror("piece");

  printf("%d checks, %d failed\n", checks, failures);
  return failures != 0;
}
"#;

/// Build the crate as a static library and link it with a C `main`.
fn program(root: &Path) -> PathBuf {
    let crate_dir = root.join("all_rs");
    let (mut logic, mut ffi) = (ALL_LOGIC.to_string(), ALL_FFI.to_string());
    if cfg!(target_vendor = "apple") {
        logic.push_str(APPLE_LOGIC);
        ffi.push_str(APPLE_FFI);
    }
    write_crate(&crate_dir, "all_rs", &logic, &ffi);
    let built = std::process::Command::new("cargo")
        .args([
            "rustc",
            "--release",
            "--offline",
            "--quiet",
            "--manifest-path",
        ])
        .arg(crate_dir.join("Cargo.toml"))
        .args(["--crate-type", "staticlib"])
        .env_remove("RUSTFLAGS")
        .output()
        .expect("cargo runs");
    // The module compiles without a warning, whatever the piece leaves
    // unused of it.
    assert!(
        built.status.success() && built.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let main_c = root.join("main.c");
    write(&main_c, ALL_MAIN);
    let program = root.join("all");
    let mut cc = std::process::Command::new("cc");
    cc.args(["-Wall", "-Werror"])
        .arg(&main_c)
        .arg(crate_dir.join("target/release/liball_rs.a"))
        .arg("-o")
        .arg(&program);
    if !cfg!(target_vendor = "apple") {
        // Rust's std in a static library, on glibc: never built here.
        cc.args(["-lpthread", "-ldl", "-lm"]);
    }
    let linked = cc.output().expect("cc runs");
    assert!(
        linked.status.success(),
        "{}",
        String::from_utf8_lossy(&linked.stderr)
    );
    program
}

/// Every item of the module beside a file piece's nine, run for real.
#[test]
fn every_item_does_what_the_c_call_it_names_does() {
    // The program below names each of them: an item added to the module is
    // added here.
    for item in harness_core::grants::LIBRARY_NAMES
        .iter()
        .flat_map(|n| n.items)
        .filter(|item| !harness_core::grants::FILE_GRANT_ITEMS.contains(item))
    {
        let name = item.rsplit("::").next().unwrap();
        assert!(
            ALL_LOGIC.contains(name) || APPLE_LOGIC.contains(name),
            "{item} is not exercised"
        );
    }
    let tmp = TempDir::new("library-piece-items");
    let program = program(tmp.path());
    let folder = tmp.path().join("work");
    std::fs::create_dir_all(&folder).expect("folder made");
    // Standard input, output and error are pipes.
    let mut child = std::process::Command::new(&program)
        .arg(&folder)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("program starts");
    child
        .stdin
        .take()
        .expect("a pipe")
        .flush()
        .expect("nothing to write");
    let run = child.wait_with_output().expect("program runs");
    let out = String::from_utf8_lossy(&run.stdout);
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{:?}\n{out}{err}", run.status);
    assert!(out.ends_with(" checks, 0 failed\n"), "{out}");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 2, "{err}");
    assert_eq!(lines[0], lines[1], "the Rust's words are C's own");
    assert!(lines[0].starts_with("piece: "), "{err}");
}

/// Safe code cannot use a stream it closed, nor keep a copy of one: the
/// compiler refuses both. The same code without the last use compiles.
#[test]
fn a_closed_stream_cannot_be_used_from_safe_code() {
    let tmp = TempDir::new("library-piece-closed");
    write(&tmp.path().join("sys.rs"), harness_llm::SYS_RS);
    let compile = |after: &str| {
        let lib = tmp.path().join("lib.rs");
        write(
            &lib,
            &format!(
                "#![deny(unsafe_code)]\n#[allow(unsafe_code)] mod sys;\n\
                 pub fn f() -> bool {{\n    \
                 let Some(stream) = sys::open_stream(c\"x\", c\"rb\") else {{ return false }};\n    \
                 {after}\n}}\n"
            ),
        );
        let out = std::process::Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "lib"])
            .args(["--emit", "metadata", "--out-dir"])
            .arg(tmp.path())
            .arg(&lib)
            .output()
            .expect("rustc runs");
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        (out.status.success(), said)
    };
    let (compiled, said) = compile("stream.close() == 0");
    assert!(compiled, "{said}");
    for (after, code) in [
        ("stream.close(); stream.at_end()", "E0382"),
        (
            "let kept = stream; stream.close() == 0 && kept.at_end()",
            "E0382",
        ),
        ("let kept = stream.clone(); kept.at_end()", "E0599"),
    ] {
        let (compiled, said) = compile(after);
        assert!(!compiled && said.contains(code), "{after}: {said}");
    }
}

// ---------- judged as a piece ----------

const UNIT_H: &str = "#include <stdio.h>\nint finish(FILE* f, const char* text, long at);\n";

/// What zstd's fileio_asyncio.c does to a stream it is handed, in small:
/// write, move, look back, close, and end the program when a write fails.
const UNIT_C: &str = "#include <errno.h>\n#include <stdlib.h>\n#include <string.h>\n\
#include \"unit.h\"\n\
int finish(FILE* f, const char* text, long at) {\n\
  char c[1];\n\
  size_t n = strlen(text);\n\
  if (fwrite(text, 1, n, f) != n) exit(3);\n\
  errno = 0;\n\
  if (fseek(f, at, SEEK_SET) != 0) return -errno;\n\
  int got = fread(c, 1, 1, f) == 1 ? c[0] : (feof(f) ? 0 : -1);\n\
  fflush(f);\n\
  return got;\n\
}\n";

const DRIVER_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
static void feed(const char* text, long at) {\n\
  char bytes[32] = {0};\n\
  FILE* f = fmemopen(bytes, sizeof(bytes), \"w+b\");\n\
  if (f == NULL) return;\n\
  int r = finish(f, text, at);\n\
  printf(\"%s at %ld: %d, then %ld\\n\", text, at, r, ftell(f));\n\
  fclose(f);\n\
  printf(\"holds %s\\n\", bytes);\n\
}\n\
int main(void) {\n\
  feed(\"abcdef\", 0);\n  feed(\"abcdef\", 3);\n  feed(\"xyz\", 2);\n  feed(\"q\", -5);\n  \
return 0;\n}\n";

const FFI_RS: &str = "use core::ffi::{c_char, c_long, c_void, CStr};\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn finish(f: *mut c_void, text: *const c_char, at: c_long) -> i32 {\n    \
let text = unsafe { CStr::from_ptr(text) }.to_bytes();\n    \
match unsafe { crate::sys::Stream::from_raw(f) } {\n        \
Some(stream) => crate::logic::finish(&stream, text, at as i64),\n        \
None => -1,\n    }\n}\n";

const LOGIC_RS: &str = "use crate::sys::{self, SeekFrom, Stream};\n\n\
pub fn finish(stream: &Stream, text: &[u8], at: i64) -> i32 {\n    \
if stream.write(text) != text.len() {\n        sys::exit_program(3);\n    }\n    \
sys::set_errno(0);\n    \
if stream.seek(at, SeekFrom::Start).is_err() {\n        return -sys::errno();\n    }\n    \
let mut c = [0u8; 1];\n    \
let got = if stream.read(&mut c) == 1 {\n        c[0] as i8 as i32\n    \
} else if stream.at_end() {\n        0\n    } else {\n        -1\n    };\n    \
stream.flush();\n    got\n}\n";

/// A tiny target whose one unit works on a stream it is handed and opens no
/// file.
fn library_target(root: &Path, logic: &str) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"library\"\nsource_dir = \"src/library\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/library/unit.h"), UNIT_H);
    write(&root.join("src/library/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-library/driver.c"), DRIVER_C);
    write_crate(
        &root.join("migration/units/u-library/library_rs"),
        "library_rs",
        logic,
        FFI_RS,
    );
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.to_string(),
        hash: String::new(),
        includes: includes.iter().map(|i| i.to_string()).collect(),
    };
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            file("src/library/unit.c", &["src/library/unit.h"]),
            file("src/library/unit.h", &[]),
        ],
        refs: ["fwrite", "fseek", "fread", "feof", "fflush", "exit"]
            .into_iter()
            .map(|to| RefRecord {
                from: "finish".into(),
                file: "src/library/unit.c".into(),
                to: to.into(),
                refkind: "call".into(),
                resolved: false,
            })
            .collect(),
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    // `errno` as the plan keeps it: the compiled file alone shows it.
    let unit: Unit = toml::from_str(
        "id = \"u-library\"\nstatus = \"pending\"\nfiles = [\"src/library/unit.c\"]\n\
         symbols = [\"finish\"]\nbuilt_calls = [\"__error\"]\n\n[oracle]\n\
         kind = \"c-abi-differential\"\ndriver = \"migration/units/u-library/driver.c\"\n\
         rust_crate = \"library_rs\"\nreplaces = [\"src/library/unit.c\"]\n",
    )
    .expect("unit parses");
    assert!(!harness_core::grants::file_grant(&facts, &unit));
    assert!(harness_core::grants::sys_module(&facts, &unit));
    let names: Vec<&str> = harness_core::grants::library_calls(&facts, &unit)
        .iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(
        names,
        ["fread", "fwrite", "fflush", "fseek", "feof", "errno", "exit"]
    );
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

fn capabilities(verdict: &Verdict) -> &harness_core::verdict::Check {
    verdict
        .checks
        .iter()
        .find(|c| c.name == "capabilities")
        .unwrap_or_else(|| panic!("no capabilities check:\n{}", describe(verdict)))
}

#[test]
fn a_piece_that_works_on_a_stream_through_the_module_is_judged_green() {
    let tmp = TempDir::new("library-piece-green");
    let (target, unit) = library_target(tmp.path(), LOGIC_RS);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    // Nothing had to be allowed for it.
    let detail = &capabilities(&verdict).detail;
    assert!(detail.contains("(allowed: none)"), "{detail}");
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-library/drv_rs.out"))
        .expect("the Rust side's output is kept");
    assert!(out.starts_with("abcdef at 0: 97, then 1\n"), "{out}");
    // A move that fails gives C's own error number, 22 (EINVAL).
    assert!(out.contains("q at -5: -22, then "), "{out}");
}

/// The module's items whose C names are in a class of the judge's stay the
/// C's own: a piece whose C opens no file and reads no clock may not.
#[test]
fn the_modules_files_and_clock_are_refused_when_the_c_does_not_call_them() {
    for (name, call, says) in [
        (
            "open",
            "sys::open_stream(c\"x\", c\"rb\").is_none() as i32 & 0",
            "fopen (fs)",
        ),
        (
            "on",
            "std::os::fd::AsFd::as_fd(&std::io::stdin()).try_clone_to_owned().ok()\
             .is_some_and(|fd| sys::stream_on_descriptor(fd, c\"rb\").is_err()) as i32 & 0",
            "fdopen (fs)",
        ),
        ("now", "sys::now_seconds() as i32 & 0", "time (time)"),
    ] {
        let tmp = TempDir::new(&format!("library-piece-{name}"));
        let logic = LOGIC_RS.replace(
            "    got\n}\n",
            &format!("    got.wrapping_add({call})\n}}\n"),
        );
        assert_ne!(logic, LOGIC_RS);
        let (target, unit) = library_target(tmp.path(), &logic);
        let verdict = CAbiDifferential
            .verify(&target, &unit)
            .expect("oracle runs");
        let caps = capabilities(&verdict);
        assert!(!caps.passed, "{name}: {}", describe(&verdict));
        assert!(caps.detail.contains(says), "{name}: {}", caps.detail);
    }
}
