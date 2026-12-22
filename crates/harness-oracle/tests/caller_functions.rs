//! A piece that is handed functions by its caller: an allocator with an
//! address of the caller's beside it (as zstd's `customAlloc(opaque, size)`),
//! and a function it calls in the middle of its work. The Rust is written as
//! the question for the Rust says ("A function pointer the C is handed", and
//! the `[MEMORY]` lines on such an allocator and on memory that starts at a
//! multiple of 64), the test program as `[DRIVER MEMORY]` says, and the
//! harness's own checks judge both: the reply's text checks, the build with
//! unsafe code forbidden in `src/logic.rs`, and the judge.

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_oracle::{validate_driver, CAbiDifferential};
use std::path::Path;

const UNIT_H: &str = r#"#include <stddef.h>
typedef void *(*counter_alloc)(void *opaque, size_t size);
typedef void (*counter_release)(void *opaque, void *address);
typedef struct { counter_alloc customAlloc; counter_release customFree; void *opaque; } counter_mem;
typedef void (*counter_log)(void *to, int value);
typedef struct counter_s counter;
counter *counter_create(counter_mem mem);
void counter_listen(counter *c, counter_log log, void *to);
int counter_add(counter *c, const unsigned char *src, size_t n);
void counter_free(counter *c);
int counter_lined(size_t len);
"#;

const UNIT_C: &str = r#"#include <stdint.h>
#include <stdlib.h>
#include "unit.h"
struct counter_s { counter_mem mem; counter_log log; void *to; int *table; };
static void *take(counter_mem mem, size_t size) {
  return mem.customAlloc ? mem.customAlloc(mem.opaque, size) : malloc(size);
}
static void give(counter_mem mem, void *p) {
  if (!p) return;
  if (mem.customFree) mem.customFree(mem.opaque, p); else free(p);
}
counter *counter_create(counter_mem mem) {
  counter *c;
  if (!mem.customAlloc != !mem.customFree) return NULL;
  c = take(mem, sizeof(*c));
  if (!c) return NULL;
  c->table = take(mem, 256 * sizeof(int));
  if (!c->table) { give(mem, c); return NULL; }
  for (int i = 0; i < 256; i++) c->table[i] = 0;
  c->mem = mem;
  c->log = NULL;
  c->to = NULL;
  return c;
}
void counter_listen(counter *c, counter_log log, void *to) { c->log = log; c->to = to; }
int counter_add(counter *c, const unsigned char *src, size_t n) {
  int most = 0;
  for (size_t i = 0; i < n; i++) {
    int seen = ++c->table[src[i]];
    if (seen > most) most = seen;
    if (seen == 3 && c->log) c->log(c->to, src[i]);
  }
  return most;
}
void counter_free(counter *c) {
  counter_mem mem;
  if (!c) return;
  mem = c->mem;
  give(mem, c->table);
  give(mem, c);
}
int counter_lined(size_t len) {
  unsigned char *block = malloc(len + 63);
  unsigned char *part;
  int sum = 0;
  if (!block) return -1;
  part = (unsigned char *)(((uintptr_t)block + 63) & ~(uintptr_t)63);
  for (size_t i = 0; i < len; i++) part[i] = (unsigned char)(i * 7);
  for (size_t i = 0; i < len; i++) sum += part[i];
  sum += (int)((uintptr_t)part & 63);
  free(block);
  return sum;
}
"#;

const DRIVER_C: &str = r#"#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "unit.h"
static int marker;
static int taken, given, nulls, right, wrong, fail_at;
static unsigned long bytes;
static void came_back(const void *opaque) { if (opaque == &marker) right++; else wrong++; }
static void *my_alloc(void *opaque, size_t size) {
  came_back(opaque);
  taken++;
  bytes += size;
  if (taken == fail_at) return NULL;
  void *block = malloc(size);
  if (block) memset(block, 0x55, size);
  return block;
}
static void my_free(void *opaque, void *address) {
  came_back(opaque);
  given++;
  if (!address) nulls++;
  free(address);
}
static int heard;
static void my_log(void *to, int value) {
  heard++;
  *(int *)to += value;
  printf("log %d\n", value);
}
static void counts(const char *what) {
  printf("%s taken=%d bytes=%lu given=%d nulls=%d right=%d wrong=%d\n",
         what, taken, bytes, given, nulls, right, wrong);
}
static void run(counter_mem mem) {
  const unsigned char text[] = "abcabcabcaab";
  int total = 0;
  counter *c = counter_create(mem);
  printf("made %d\n", c != NULL);
  if (!c) return;
  printf("add %d\n", counter_add(c, text, 4));
  counter_listen(c, my_log, &total);
  printf("add %d\n", counter_add(c, text, 12));
  printf("total %d heard %d\n", total, heard);
  counter_listen(c, NULL, NULL);
  printf("add %d\n", counter_add(c, text + 4, 8));
  unsigned char all[256];
  for (int i = 0; i < 256; i++) all[i] = (unsigned char)i;
  printf("each %d\n", counter_add(c, all, 97));
  printf("each %d\n", counter_add(c, all + 100, 156));
  counter_free(c);
}
int main(void) {
  counter_mem mine = { my_alloc, my_free, &marker };
  counter_mem none = { NULL, NULL, NULL };
  counter_mem half = { my_alloc, NULL, &marker };
  for (int i = 0; i < 3; i++) { run(mine); counts("mine"); run(none); counts("none"); }
  run(half);
  counts("half");
  for (int n = 1; n <= 3; n++) {
    taken = given = nulls = right = wrong = 0;
    bytes = 0;
    fail_at = n;
    run(mine);
    counts("failing");
  }
  fail_at = 0;
  counter_free(NULL);
  counts("last");
  for (size_t len = 1; len < 400; len += 57) printf("lined %d\n", counter_lined(len));
  return 0;
}
"#;

/// `src/ffi.rs`: the C's types under names, the only calls through them, and
/// the order of the releases by hand.
const FFI_RS: &str = r#"use crate::cmem;
use crate::logic::{self, Counter};
use std::ffi::c_void;
use std::ptr;

pub type CustomAlloc = Option<unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void>;
pub type CustomFree = Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>;
pub type Callback = Option<unsafe extern "C" fn(*mut c_void, i32)>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CustomMem {
    pub custom_alloc: CustomAlloc,
    pub custom_free: CustomFree,
    pub opaque: *mut c_void,
}

unsafe fn take(mem: CustomMem, size: usize) -> *mut c_void {
    match mem.custom_alloc {
        Some(f) => f(mem.opaque, size),
        None => cmem::Block::new(size, cmem::Allocator::C)
            .map_or(ptr::null_mut(), cmem::Block::into_raw),
    }
}

unsafe fn give(mem: CustomMem, block: *mut c_void) {
    if block.is_null() {
        return;
    }
    match mem.custom_free {
        Some(f) => f(mem.opaque, block),
        None => {
            let mut released = cmem::Released::new(cmem::Allocator::C);
            released.push(block);
            cmem::finish(((), released))
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn counter_create(mem: CustomMem) -> *mut Counter {
    if mem.custom_alloc.is_none() != mem.custom_free.is_none() {
        return ptr::null_mut();
    }
    let c = take(mem, std::mem::size_of::<Counter>()).cast::<Counter>();
    if c.is_null() {
        return ptr::null_mut();
    }
    let table = take(mem, 256 * 4).cast::<i32>();
    if table.is_null() {
        give(mem, c.cast());
        return ptr::null_mut();
    }
    ptr::write_bytes(table, 0, 256);
    c.write(Counter::new(mem, table));
    c
}

#[no_mangle]
pub unsafe extern "C" fn counter_listen(c: *mut Counter, log: Callback, to: *mut c_void) {
    (*c).listen(log, to);
}

#[no_mangle]
pub unsafe extern "C" fn counter_add(c: *mut Counter, src: *const u8, n: usize) -> i32 {
    let (log, to) = (*c).listener();
    let table = std::slice::from_raw_parts_mut((*c).table, 256);
    let src = if n == 0 { &[] } else { std::slice::from_raw_parts(src, n) };
    logic::add(table, src, &mut |value| {
        if let Some(f) = log {
            f(to, value);
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn counter_free(c: *mut Counter) {
    if c.is_null() {
        return;
    }
    let mem = (*c).mem;
    give(mem, (*c).table.cast());
    give(mem, c.cast());
}

#[no_mangle]
pub extern "C" fn counter_lined(len: usize) -> i32 {
    logic::lined(len, cmem::Allocator::C).unwrap_or(-1)
}
"#;

/// `src/logic.rs`: the names of the C's function types in a struct and an
/// argument, a closure where the logic calls the caller's function, and the
/// question's own lines for memory that starts at a multiple of 64.
fn logic_rs() -> String {
    format!(
        r#"use crate::cmem;
use crate::ffi::{{Callback, CustomMem}};
use std::ffi::c_void;

#[repr(C)]
pub struct Counter {{
    pub mem: CustomMem,
    log: Callback,
    to: *mut c_void,
    pub table: *mut i32,
}}

impl Counter {{
    pub fn new(mem: CustomMem, table: *mut i32) -> Counter {{
        Counter {{ mem, log: None, to: std::ptr::null_mut(), table }}
    }}

    pub fn listen(&mut self, log: Callback, to: *mut c_void) {{
        self.log = log;
        self.to = to;
    }}

    pub fn listener(&self) -> (Callback, *mut c_void) {{
        (self.log, self.to)
    }}
}}

pub fn add(table: &mut [i32], src: &[u8], call: &mut dyn FnMut(i32)) -> i32 {{
    let mut most = 0;
    for &byte in src {{
        let seen = &mut table[usize::from(byte)];
        *seen = seen.wrapping_add(1);
        most = most.max(*seen);
        if *seen == 3 {{
            call(i32::from(byte));
        }}
    }}
    most
}}

pub fn lined(len: usize, allocator: cmem::Allocator) -> Option<i32> {{
{}
    for (i, byte) in part.iter_mut().enumerate() {{
        *byte = i.wrapping_mul(7) as u8;
    }}
    let sum: i32 = part.iter().map(|b| i32::from(*b)).sum();
    Some(sum + (part.as_ptr() as usize % 64) as i32)
}}
"#,
        harness_llm::ALIGNED_BLOCK_FORM
    )
}

/// The piece, its crate laid out as migrate writes one with the memory grant.
fn lay_out(root: &Path, logic: &str, ffi: &str) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"counter\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/unit.h"), UNIT_H);
    write(&root.join("src/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-counter/driver.c"), DRIVER_C);
    let dir = root.join("migration/units/u-counter/counter_rs");
    write(
        &dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("counter_rs"),
    );
    write(
        &dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(false, true, false),
    );
    write(&dir.join(harness_llm::CMEM_PATH), harness_llm::CMEM_RS);
    write(&dir.join("src/logic.rs"), logic);
    write(&dir.join("src/ffi.rs"), ffi);
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.to_string(),
        hash: String::new(),
        includes: includes.iter().map(|i| (*i).to_string()).collect(),
    };
    Facts {
        frontend: "test-inline".to_string(),
        files: vec![file("src/unit.c", &["src/unit.h"]), file("src/unit.h", &[])],
        refs: ["malloc", "free"]
            .into_iter()
            .map(|to| RefRecord {
                from: "take".into(),
                file: "src/unit.c".into(),
                to: to.into(),
                refkind: "call".into(),
                resolved: false,
            })
            .collect(),
        ..Facts::default()
    }
    .store(&root.join("migration/facts.jsonl"))
    .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-counter\"\nstatus = \"pending\"\nfiles = [\"src/unit.c\"]\n\
         symbols = [\"counter_create\", \"counter_listen\", \"counter_add\", \"counter_free\", \
         \"counter_lined\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-counter/driver.c\"\nrust_crate = \"counter_rs\"\n\
         replaces = [\"src/unit.c\"]\n",
    )
    .expect("unit parses");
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

/// The Rust written as the question says passes the reply's text checks,
/// builds, and is judged the same as the C: with the caller's functions, with
/// none, and with a caller's function that finds no memory.
#[test]
fn rust_that_is_handed_functions_is_judged_green_when_written_as_the_question_says() {
    let logic = logic_rs();
    assert_eq!(harness_llm::deny_scan(&logic, FFI_RS), Vec::<String>::new());
    assert_eq!(
        harness_llm::emission::rust_allocator_hits(&logic, FFI_RS),
        Vec::<String>::new()
    );
    let tmp = TempDir::new("caller-functions-green");
    let (target, unit) = lay_out(tmp.path(), &logic, FFI_RS);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-counter/drv_rs.out"))
        .expect("the Rust side's output is kept");
    for line in [
        "log 97\n",
        "mine taken=2 bytes=1072 given=2 nulls=0 right=4 wrong=0\n",
        "failing taken=2 bytes=1072 given=1 nulls=0 right=3 wrong=0\n",
    ] {
        assert!(out.contains(line), "{line}: {out}");
    }
}

/// A test program written as `[DRIVER MEMORY]` says is accepted, and catches
/// Rust that calls the caller's functions without the caller's address.
#[test]
fn rust_that_loses_the_callers_address_is_judged_red() {
    let ffi = FFI_RS.replace("f(mem.opaque, block)", "f(ptr::null_mut(), block)");
    assert_ne!(ffi, FFI_RS);
    let tmp = TempDir::new("caller-functions-red");
    let (target, unit) = lay_out(tmp.path(), &logic_rs(), &ffi);
    let driver = tmp.path().join("migration/units/u-counter/driver.c");
    let measured = validate_driver(&target, &unit, &driver).expect("validation runs");
    assert!(measured.green, "{:#?}", measured.checks);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    let said = describe(&verdict);
    assert!(!verdict.green && said.contains("wrong=0"), "{said}");
}
