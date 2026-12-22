//! The harness-owned `src/cmem.rs` of a candidate with the memory grant
//! (`harness_llm::CMEM_RS`), compiled from the very file that constant
//! reads, and exercised with counting allocation and release functions of
//! a caller: what is given back, when, and how often.
//!
//! The module's own text is kept as the harness writes it (never
//! reformatted here): a candidate gets those bytes.

#![allow(unsafe_code)]

// The candidate's text, as the harness writes it: a candidate is built by
// cargo alone, never under this workspace's rustfmt or clippy.
#[rustfmt::skip]
#[allow(clippy::manual_is_multiple_of)]
#[path = "../src/harness_files/cmem.rs"]
mod cmem;

use cmem::{AllocFn, Allocator, Block, CText, FreeFn, Released};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(block: *mut c_void);
}

/// What the counting functions saw: each allocation's address and size,
/// each release's address, in order.
#[derive(Default)]
struct Seen {
    taken: Vec<(usize, usize)>,
    given: Vec<usize>,
}

static SEEN: Mutex<Seen> = Mutex::new(Seen {
    taken: Vec::new(),
    given: Vec::new(),
});

/// One test at a time: they share the counters.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn start() -> MutexGuard<'static, ()> {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SEEN.lock().unwrap() = Seen::default();
    guard
}

unsafe extern "C" fn counting_alloc(size: usize) -> *mut c_void {
    // SAFETY: C's malloc.
    let p = unsafe { malloc(size) };
    SEEN.lock().unwrap().taken.push((p as usize, size));
    p
}

unsafe extern "C" fn counting_free(block: *mut c_void) {
    SEEN.lock().unwrap().given.push(block as usize);
    // SAFETY: a block of counting_alloc, or null.
    unsafe { free(block) }
}

fn counting() -> Allocator {
    Allocator::new(
        Some(counting_alloc as AllocFn),
        Some(counting_free as FreeFn),
    )
}

fn taken() -> Vec<(usize, usize)> {
    SEEN.lock().unwrap().taken.clone()
}

fn given() -> Vec<usize> {
    SEEN.lock().unwrap().given.clone()
}

/// A C string from the counting allocator, as the C side would hand one in.
fn c_text(bytes: &[u8]) -> *mut c_void {
    // SAFETY: a fresh block of the size asked; bytes and NUL fit.
    unsafe {
        let p = counting_alloc(bytes.len() + 1).cast::<u8>();
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        p.add(bytes.len()).write(0);
        p.cast()
    }
}

#[test]
fn a_dropped_block_is_given_back_once() {
    let _one = start();
    let block = Block::new(24, counting()).unwrap();
    assert_eq!(block.len(), 24);
    assert!(block.bytes().iter().all(|b| *b == 0), "set to zero");
    let (address, size) = taken()[0];
    assert_eq!(size, 24);
    assert!(given().is_empty());
    drop(block);
    assert_eq!(given(), [address]);
}

#[test]
fn a_block_handed_out_is_not_given_back() {
    let _one = start();
    let mut block = Block::new(4, counting()).unwrap();
    block.bytes_mut().copy_from_slice(b"abcd");
    let raw = block.into_raw();
    assert!(given().is_empty(), "into_raw gives nothing back");
    assert_eq!(taken()[0].0, raw as usize);

    // into_text: the last byte made NUL when the block holds none.
    let mut block = Block::new(3, counting()).unwrap();
    block.bytes_mut().copy_from_slice(b"xyz");
    let text = block.into_text();
    assert!(given().is_empty(), "into_text gives nothing back");
    assert_eq!(text.to_vec().unwrap(), b"xy");
    // A block that holds a NUL keeps its bytes.
    let mut block = Block::new(4, counting()).unwrap();
    block.bytes_mut().copy_from_slice(b"hi\0!");
    let hi = block.into_text();
    assert_eq!(hi.to_vec().unwrap(), b"hi");
    // A zero-length block cannot hold a string: given back, null.
    let empty = Block::new(0, counting());
    if let Some(empty) = empty {
        let before = given().len();
        assert!(empty.into_text().is_null());
        assert_eq!(given().len(), before + 1);
    }

    // The C side gives them back itself.
    // SAFETY: blocks of counting_alloc, handed out above.
    unsafe {
        counting_free(raw);
        counting_free(text.as_ptr().cast());
        counting_free(hi.as_ptr().cast());
    }
}

#[test]
fn resize_keeps_the_contents_and_only_for_cs_own_allocator() {
    let _one = start();
    let mut block = Block::new(3, Allocator::C).unwrap();
    block.bytes_mut().copy_from_slice(b"abc");
    assert!(block.resize(6));
    assert_eq!(block.bytes(), b"abc\0\0\0");
    assert!(block.resize(2));
    assert_eq!(block.bytes(), b"ab");
    // To nothing: still a live block of no bytes, given back once on drop.
    assert!(block.resize(0));
    assert_eq!(block.len(), 0);
    assert!(block.bytes().is_empty());
    assert!(block.resize(5));
    assert_eq!(block.bytes(), b"\0\0\0\0\0");
    drop(block);

    let calloced = Block::calloc(3, 4).unwrap();
    assert_eq!(calloced.bytes(), [0u8; 12]);
    assert!(Block::calloc(usize::MAX, 2).is_none(), "the size overflows");

    // A caller's allocator: no resize, the block unchanged.
    let mut theirs = Block::new(2, counting()).unwrap();
    theirs.bytes_mut().copy_from_slice(b"ok");
    assert!(!theirs.resize(8));
    assert_eq!(theirs.bytes(), b"ok");
    let address = taken()[0].0;
    drop(theirs);
    assert_eq!(given(), [address]);
}

#[test]
fn place_hands_a_value_to_the_c_side() {
    let _one = start();
    #[repr(C)]
    struct Node {
        value: u64,
        name: Cell<CText>,
    }
    let node = cmem::place(
        Node {
            value: 7,
            name: Cell::new(CText::NULL),
        },
        counting(),
    )
    .unwrap();
    assert_eq!(node.value, 7);
    assert!(node.name.get().is_null());
    let (address, size) = taken()[0];
    assert_eq!(address, node as *const Node as usize);
    assert_eq!(size, std::mem::size_of::<Node>());
    assert!(given().is_empty(), "placed, not given back");
    // The C side gives it back.
    // SAFETY: the block place took from counting_alloc.
    unsafe { counting_free(address as *mut c_void) };
    assert_eq!(given(), [address]);
}

/// `place` asks for no more than C's `malloc` does, so a type that must start
/// at a multiple of 64 is refused on a block that does not, as if there were
/// no memory, and the block goes back; the way the question gives instead
/// works on the same block.
#[test]
fn place_gives_nothing_for_a_type_the_block_is_not_lined_up_for() {
    let _one = start();
    #[repr(align(64))]
    struct Line([u8; 64]);
    /// Room whose first multiple of 64 is known: blocks start 16 past it.
    static ROOM: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe extern "C" fn sixteen_past(size: usize) -> *mut c_void {
        assert!(size <= 256);
        let room = ROOM.load(std::sync::atomic::Ordering::Relaxed);
        SEEN.lock().unwrap().taken.push((room + 16, size));
        (room + 16) as *mut c_void
    }
    unsafe extern "C" fn keep(block: *mut c_void) {
        SEEN.lock().unwrap().given.push(block as usize);
    }
    let room = Box::leak(Box::new([const { Line([0; 64]) }; 5]));
    ROOM.store(
        room.as_mut_ptr().expose_provenance(),
        std::sync::atomic::Ordering::Relaxed,
    );
    let allocator = Allocator::new(Some(sixteen_past as AllocFn), Some(keep as FreeFn));
    assert!(cmem::place(Line([1; 64]), allocator).is_none());
    assert_eq!(given(), [taken()[0].0], "taken and given back");
    assert_eq!(room[1].0, [0; 64], "nothing written");

    let mut block = Block::new(100 + 63, allocator).expect("there is room");
    let at = block.bytes().as_ptr().align_offset(64);
    assert_eq!(at, 48);
    let part = &mut block.bytes_mut()[at..at + 100];
    assert_eq!(part.as_ptr() as usize % 64, 0);
}

#[test]
fn a_c_string_is_read_and_overwritten_in_place() {
    let _one = start();
    let p = c_text(b"hello");
    // SAFETY: a live C string, alive while used here.
    let text = unsafe { CText::from_raw(p.cast()) };
    assert!(!text.is_null());
    assert_eq!(text.as_ptr().cast::<c_void>(), p);
    assert_eq!(text.to_vec().unwrap(), b"hello");
    assert!(text.overwrite(b"help"));
    assert_eq!(text.to_vec().unwrap(), b"help");
    assert!(text.overwrite(b""));
    assert_eq!(text.to_vec().unwrap(), b"");
    // Longer than the string is now: nothing written.
    assert!(!text.overwrite(b"x"));
    assert_eq!(text.to_vec().unwrap(), b"");
    assert!(CText::NULL.to_vec().is_none());
    assert!(!CText::NULL.overwrite(b""));
    // SAFETY: null is a C string pointer too.
    assert!(unsafe { CText::from_raw(std::ptr::null()) }.is_null());
    // SAFETY: the block c_text took.
    unsafe { counting_free(p) };
}

#[test]
fn finish_gives_back_what_was_listed_in_order() {
    let _one = start();
    let a = c_text(b"a");
    let b = c_text(b"b");
    let c = c_text(b"c");
    let mut released = Released::new(counting());
    released.push(c);
    released.push(std::ptr::null_mut());
    released.push(a);
    assert!(given().is_empty(), "nothing given back before finish");
    // SAFETY: live blocks of the list's allocator (and null), listed once.
    let value = unsafe { cmem::finish((42, released)) };
    assert_eq!(value, 42);
    assert_eq!(given(), [c as usize, 0, a as usize]);

    // Dropped without finish: kept (a leak, never a fault).
    let mut kept = Released::new(counting());
    kept.push(b);
    drop(kept);
    assert_eq!(given().len(), 3);
    // SAFETY: the block c_text took, still live.
    unsafe { counting_free(b) };
}

#[test]
fn release_text_gives_back_the_field_and_nulls_it() {
    let _one = start();
    let p = c_text(b"old key");
    // SAFETY: a live C string from the counting allocator.
    let field = Cell::new(unsafe { CText::from_raw(p.cast()) });
    cmem::release_text(&field, counting());
    assert!(field.get().is_null());
    assert_eq!(given(), [p as usize]);
    // A null field: C's free(NULL), passed on.
    cmem::release_text(&field, counting());
    assert_eq!(given(), [p as usize, 0]);
}

#[test]
fn cs_own_functions_by_address_count_as_cs_own() {
    let _one = start();
    assert!(Allocator::C.is_c());
    assert!(Allocator::new(None, None).is_c());
    let own = Allocator::new(Some(malloc as AllocFn), Some(free as FreeFn));
    assert!(own.is_c(), "C's malloc and free passed by address");
    assert!(!counting().is_c());
    assert!(!Allocator::new(Some(counting_alloc as AllocFn), Some(free as FreeFn)).is_c());
    assert!(!Allocator::new(Some(malloc as AllocFn), Some(counting_free as FreeFn)).is_c());
    // C's own: nothing goes through the counting functions.
    let block = Block::new(8, own).unwrap();
    drop(block);
    assert!(taken().is_empty() && given().is_empty());
}

/// A list of any length gives back every block exactly once, in the order
/// listed: within the blocks kept in place (4), across into the first
/// piece, across pieces (510 each), and none before `finish`.
#[test]
fn a_released_list_of_any_length_gives_back_each_block_once_in_order() {
    for count in [0, 1, 4, 5, 510 + 4, 510 + 5, 2_000] {
        let _one = start();
        let mut released = Released::new(counting());
        let mut listed = Vec::with_capacity(count);
        for _ in 0..count {
            // SAFETY: the counting allocator, one byte.
            let block = unsafe { counting_alloc(1) };
            assert!(!block.is_null());
            listed.push(block as usize);
            released.push(block);
        }
        assert!(given().is_empty(), "{count}: nothing before finish");
        // SAFETY: live blocks of the list's allocator, each listed once.
        let value = unsafe { cmem::finish((count, released)) };
        assert_eq!(value, count);
        assert_eq!(given(), listed, "{count}");
    }
    // Null is passed on wherever it falls in the list, as C's free(NULL).
    let _one = start();
    let mut released = Released::new(counting());
    let mut listed = Vec::new();
    for at in 0..8 {
        let block = if at % 3 == 0 {
            std::ptr::null_mut()
        } else {
            c_text(b"x")
        };
        listed.push(block as usize);
        released.push(block);
    }
    // SAFETY: live blocks of the list's allocator (and null), listed once.
    unsafe { cmem::finish(((), released)) };
    assert_eq!(given(), listed);
}

/// `resize_raw` is C's `realloc` on a pointer the C side hands in: null
/// makes a new block; a block keeps its bytes at its new size.
#[test]
fn resize_raw_is_cs_realloc_on_a_handed_in_pointer() {
    let _one = start();
    // SAFETY: null is what C's realloc takes for a new block.
    let fresh = unsafe { cmem::resize_raw(std::ptr::null_mut(), 8) };
    assert!(!fresh.is_null());
    // SAFETY: a live block of C's allocator, 8 bytes.
    unsafe { std::ptr::copy_nonoverlapping(b"abcdefgh".as_ptr(), fresh.cast::<u8>(), 8) };
    // SAFETY: the live block above, not used again after the call.
    let grown = unsafe { cmem::resize_raw(fresh, 4096) };
    assert!(!grown.is_null());
    // SAFETY: the first 8 bytes are kept by realloc.
    let kept = unsafe { std::slice::from_raw_parts(grown.cast::<u8>(), 8) };
    assert_eq!(kept, b"abcdefgh");
    // SAFETY: the live block above, not used again after the call.
    let shrunk = unsafe { cmem::resize_raw(grown, 3) };
    assert!(!shrunk.is_null());
    // SAFETY: the first 3 bytes are kept by realloc.
    let kept = unsafe { std::slice::from_raw_parts(shrunk.cast::<u8>(), 3) };
    assert_eq!(kept, b"abc");
    // A block from C's own malloc, as a caller hands one in.
    // SAFETY: C's malloc; then the block resized and given back once.
    unsafe {
        let p = malloc(2);
        let q = cmem::resize_raw(p, 64);
        assert!(!q.is_null());
        free(q);
        free(shrunk);
    }
    // Nothing went through a caller's functions.
    assert!(taken().is_empty() && given().is_empty());
}

/// `C_MALLOC` and `C_FREE` are C's own functions by address: an allocator
/// made of them is C's own, as a table the C fills with `malloc` and
/// `free` is.
#[test]
fn c_malloc_and_c_free_are_cs_own() {
    let _one = start();
    assert!(Allocator::new(Some(cmem::C_MALLOC), Some(cmem::C_FREE)).is_c());
    assert!(Allocator::new(Some(cmem::C_MALLOC), None).is_c());
    assert!(Allocator::new(None, Some(cmem::C_FREE)).is_c());
    assert!(!Allocator::new(Some(cmem::C_MALLOC), Some(counting_free as FreeFn)).is_c());
    // A block of that allocator resizes, as one of Allocator::C does.
    let own = Allocator::new(Some(cmem::C_MALLOC), Some(cmem::C_FREE));
    let mut block = Block::new(2, own).unwrap();
    assert!(block.resize(16));
    drop(block);
    assert!(taken().is_empty() && given().is_empty());
}

/// Reading a C string without a copy: its length, a comparison, and many
/// strings through one buffer; the null pointer in each.
#[test]
fn a_c_string_is_measured_compared_and_read_into_one_buffer() {
    let _one = start();
    let hello = c_text(b"hello");
    let empty = c_text(b"");
    // SAFETY: live C strings, alive while used here.
    let (h, e) = unsafe { (CText::from_raw(hello.cast()), CText::from_raw(empty.cast())) };
    assert_eq!(h.len(), Some(5));
    assert_eq!(e.len(), Some(0));
    assert_eq!(CText::NULL.len(), None);

    assert!(h.eq_bytes(b"hello"));
    assert!(!h.eq_bytes(b"hell"));
    assert!(!h.eq_bytes(b"hello!"));
    assert!(e.eq_bytes(b""));
    assert!(!CText::NULL.eq_bytes(b""));

    let mut buf = Vec::with_capacity(64);
    let room = buf.capacity();
    assert!(h.read_into(&mut buf));
    assert_eq!(buf, b"hello");
    assert!(e.read_into(&mut buf));
    assert!(buf.is_empty());
    assert!(h.read_into(&mut buf));
    assert!(!CText::NULL.read_into(&mut buf));
    assert!(buf.is_empty(), "null: the buffer is left empty");
    assert_eq!(buf.capacity(), room, "the one buffer is kept");
    // SAFETY: the blocks c_text took.
    unsafe {
        counting_free(hello);
        counting_free(empty);
    }
}

#[test]
fn the_text_tested_here_is_the_harness_constant() {
    assert_eq!(
        harness_llm::CMEM_RS,
        include_str!("../src/harness_files/cmem.rs")
    );
}
