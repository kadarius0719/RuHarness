//! Written by RuHarness, the same in every piece whose C takes memory from
//! C's allocator (malloc, calloc, realloc) and hands it to its caller, or
//! releases memory its caller hands in: never edited by hand or by a model.
//! This piece's Rust runs inside a C program that shares one allocator with
//! it: a block this piece hands out may be given back by the C side with
//! C's `free` (or with a release function the caller installed), and a block
//! the C side made may be handed in to be released here. So memory that
//! crosses the C interface is taken and given back exactly as the C does,
//! through C's own functions, never Rust's allocator. Rust's own values
//! (`Vec`, `String`, `Box`) stay right for everything that never crosses.
//!
//! Who releases what:
//! - a `Block` belongs to the safe code that made it and is given back when
//!   it is dropped, unless it is handed to the C side (`into_raw`,
//!   `into_text`); `place` hands a value to the C side at once;
//! - memory reached through a pointer from the C side (a struct the C side
//!   holds, a string in it, a pointer the caller passes in to be freed) is
//!   listed in a `Released`, which `ffi.rs` gives back after the call
//!   (`finish`); `release_text` is the one release safe code may do itself;
//! - memory handed to the C side may be released there without the Rust
//!   being told: never keep its address in a table;
//! - a piece whose C is itself a wrapper around the allocator resizes its
//!   caller's block with `resize_raw` in `ffi.rs`, and a table of allocation
//!   functions the C fills with C's own holds `C_MALLOC` and `C_FREE`.
#![allow(dead_code)]

use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::ptr::{self, NonNull};

unsafe extern "C" {
    /// C's `malloc`.
    fn malloc(size: usize) -> *mut c_void;
    /// C's `calloc`.
    fn calloc(count: usize, size: usize) -> *mut c_void;
    /// C's `realloc`.
    fn realloc(block: *mut c_void, size: usize) -> *mut c_void;
    /// C's `free`.
    fn free(block: *mut c_void);
}

/// A C allocation function a caller may install in place of `malloc`: C's `void *(*)(size_t)`.
pub type AllocFn = unsafe extern "C" fn(usize) -> *mut c_void;

/// A C release function a caller may install in place of `free`: C's `void (*)(void *)`.
pub type FreeFn = unsafe extern "C" fn(*mut c_void);

/// C's own `malloc`, by address: what a table of allocation functions holds where the C sets it to `malloc`. This piece never calls it.
pub const C_MALLOC: AllocFn = malloc;

/// C's own `free`, by address: what a table of allocation functions holds where the C sets it to `free`. This piece never calls it.
pub const C_FREE: FreeFn = free;

/// C's `realloc(block, len)` on a block the C side hands in (null: a new block), for a wrapper in `ffi.rs` whose C passes its caller's pointer straight to `realloc`: null when it fails (the block is then as it was). `len` is passed on as it is, 0 included, as the C passes it.
///
/// # Safety
/// `block` is null or a live block from C's own allocator, and after a
/// result that is not null the old address is not used again: what the C's
/// own `realloc` call at the same place requires.
pub unsafe fn resize_raw(block: *mut c_void, len: usize) -> *mut c_void {
    // SAFETY: the caller's promise above.
    unsafe { realloc(block, len) }
}

/// Where blocks come from and go back to: C's own `malloc` and `free`, or functions a caller installed in their place (`None` keeps C's own). `Copy`, `Send` and `Sync`: one may sit in a `static` behind a lock.
#[derive(Clone, Copy)]
pub struct Allocator {
    alloc: Option<AllocFn>,
    free: Option<FreeFn>,
}

impl Allocator {
    /// C's own `malloc`, `realloc` and `free`.
    pub const C: Allocator = Allocator { alloc: None, free: None };

    /// `alloc` in place of `malloc` and `free_fn` in place of `free` (`None` keeps C's own, so `new(None, None)` is `Allocator::C`; C's own functions passed by address count as C's own).
    pub fn new(alloc: Option<AllocFn>, free_fn: Option<FreeFn>) -> Allocator {
        // The same test the C makes (`allocate == malloc`): comparing
        // function addresses is what it means here.
        #[allow(unpredictable_function_pointer_comparisons)]
        let alloc = alloc.filter(|f| *f != (malloc as AllocFn));
        #[allow(unpredictable_function_pointer_comparisons)]
        let free_fn = free_fn.filter(|f| *f != (free as FreeFn));
        Allocator { alloc, free: free_fn }
    }

    /// True when both are C's own, so a block may be resized with C's `realloc`.
    pub fn is_c(self) -> bool {
        self.alloc.is_none() && self.free.is_none()
    }

    /// Take `size` bytes, uninitialised; null when it fails.
    fn take(self, size: usize) -> *mut u8 {
        // SAFETY: both are C allocation functions taking a size; a caller's
        // function is trusted to behave like `malloc`, as the C trusts it.
        unsafe {
            match self.alloc {
                Some(f) => f(size).cast(),
                None => malloc(size).cast(),
            }
        }
    }

    /// Give `block` back (null included, as C passes it on).
    ///
    /// # Safety
    /// `block` is null or a block from this allocator not given back yet.
    unsafe fn give(self, block: *mut c_void) {
        // SAFETY: the caller's promise above.
        unsafe {
            match self.free {
                Some(f) => f(block),
                None => free(block),
            }
        }
    }
}

/// A block of bytes from an `Allocator`, owned by the safe code that made it: given back when dropped, unless handed to the C side.
pub struct Block {
    ptr: NonNull<u8>,
    len: usize,
    from: Allocator,
}

impl Block {
    /// `len` bytes from `from` (`malloc(len)` or the caller's function), set to zero; `None` when the allocation fails. `len` may be 0: the allocator is asked for 0 bytes, as C's `malloc(0)` is.
    pub fn new(len: usize, from: Allocator) -> Option<Block> {
        let ptr = NonNull::new(from.take(len))?;
        // SAFETY: a fresh block of `len` bytes.
        unsafe { ptr::write_bytes(ptr.as_ptr(), 0, len) };
        Some(Block { ptr, len, from })
    }

    /// `count * size` zero bytes from C's own `calloc(count, size)`; `None` when it fails or the size overflows.
    pub fn calloc(count: usize, size: usize) -> Option<Block> {
        let len = count.checked_mul(size)?;
        // SAFETY: `calloc` takes two sizes; it returns null or `len` zero bytes.
        let ptr = NonNull::new(unsafe { calloc(count, size) }.cast::<u8>())?;
        Some(Block { ptr, len, from: Allocator::C })
    }

    /// The size in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// The bytes.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `len` initialised bytes owned by this block.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }

    /// The bytes, to write.
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: `len` initialised bytes owned by this block alone.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }

    /// Resize to `len` bytes with C's `realloc`, keeping the contents (new bytes are zero); false when it fails or the block is not from C's own allocator (then the block is unchanged).
    pub fn resize(&mut self, len: usize) -> bool {
        if !self.from.is_c() {
            return false;
        }
        // SAFETY: the block came from C's `malloc`/`calloc`/`realloc` and is
        // still owned here. Never a size of 0: what `realloc(p, 0)` does is
        // the C library's choice (glibc gives the block back and returns
        // null), and this block would then be given back twice.
        let p = unsafe { realloc(self.ptr.as_ptr().cast(), len.max(1)) }.cast::<u8>();
        let Some(p) = NonNull::new(p) else {
            return false;
        };
        if len > self.len {
            // SAFETY: the bytes past the old size are part of the new block.
            unsafe { ptr::write_bytes(p.as_ptr().add(self.len), 0, len - self.len) };
        }
        self.ptr = p;
        self.len = len;
        true
    }

    /// Hand the block to the C side for good, as the address C's `malloc` would return: from now on the C side gives it back (with `free`, or through a function of this piece that lists it in a `Released`).
    pub fn into_raw(self) -> *mut c_void {
        let p = self.ptr.as_ptr().cast();
        std::mem::forget(self);
        p
    }

    /// Hand the block to the C side for good as a C string (when no byte of the block is NUL, its last byte is made NUL; a zero-length block cannot hold one: it is given back and the result is null).
    pub fn into_text(mut self) -> CText {
        if self.len == 0 {
            return CText::NULL;
        }
        if !self.bytes().contains(&0) {
            let last = self.len - 1;
            self.bytes_mut()[last] = 0;
        }
        CText(self.into_raw().cast())
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: the block came from `from` and is still owned here.
        unsafe { self.from.give(self.ptr.as_ptr().cast()) }
    }
}

/// Move `value`, of any type, into a fresh block of `size_of::<T>()` bytes from `from` and hand it to the C side for good, as C does with `p = malloc(sizeof *p); *p = value;`: `None` when the allocation fails (or the block is not aligned for `T`: it is given back). Its destructor never runs; the C side gives it back, or a `Released` lists it.
pub fn place<T>(value: T, from: Allocator) -> Option<&'static T> {
    let size = std::mem::size_of::<T>();
    let p = from.take(size);
    if p.is_null() {
        return None;
    }
    if (p as usize) % std::mem::align_of::<T>() != 0 {
        // SAFETY: the block just came from `from`.
        unsafe { from.give(p.cast()) };
        return None;
    }
    let p = p.cast::<T>();
    // SAFETY: a fresh, aligned block of `size_of::<T>()` bytes, never given
    // back while the reference is used (the C side's promise, as in C).
    unsafe {
        p.write(value);
        Some(&*p)
    }
}

/// A C string pointer (`char *`) as it sits in a C struct or crosses the C interface: null, or the address of bytes ending in NUL that stay alive while it is used. `Copy`; same size and layout as `char *` (`repr(transparent)`).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CText(*mut c_char);

impl CText {
    /// The null pointer.
    pub const NULL: CText = CText(ptr::null_mut());

    /// A C string the C side handed in (`p` may be null).
    ///
    /// # Safety
    /// `p` is null, or points to bytes ending in NUL that stay alive and are
    /// not given back while this value or a copy of it is used.
    pub unsafe fn from_raw(p: *const c_char) -> CText {
        CText(p.cast_mut())
    }

    /// True for the null pointer.
    pub fn is_null(self) -> bool {
        self.0.is_null()
    }

    /// The address, as C sees it.
    pub fn as_ptr(self) -> *mut c_char {
        self.0
    }

    /// A copy of the bytes before the NUL; `None` for the null pointer.
    pub fn to_vec(self) -> Option<Vec<u8>> {
        if self.0.is_null() {
            return None;
        }
        // SAFETY: a `CText` is null or a live string ending in NUL.
        Some(unsafe { CStr::from_ptr(self.0) }.to_bytes().to_vec())
    }

    /// The number of bytes before the NUL, as C's `strlen`; `None` for the null pointer.
    pub fn len(self) -> Option<usize> {
        if self.0.is_null() {
            return None;
        }
        // SAFETY: a `CText` is null or a live string ending in NUL.
        Some(unsafe { CStr::from_ptr(self.0) }.to_bytes().len())
    }

    /// True when the bytes before the NUL are `bytes` (false for the null pointer): a comparison that copies nothing.
    pub fn eq_bytes(self, bytes: &[u8]) -> bool {
        if self.0.is_null() {
            return false;
        }
        // SAFETY: a `CText` is null or a live string ending in NUL.
        unsafe { CStr::from_ptr(self.0) }.to_bytes() == bytes
    }

    /// Put the bytes before the NUL into `out` in place of what it held, taking no memory when `out` is already large enough: for reading many strings through one buffer. False, and `out` empty, for the null pointer.
    pub fn read_into(self, out: &mut Vec<u8>) -> bool {
        out.clear();
        if self.0.is_null() {
            return false;
        }
        // SAFETY: a `CText` is null or a live string ending in NUL.
        out.extend_from_slice(unsafe { CStr::from_ptr(self.0) }.to_bytes());
        true
    }

    /// Write `bytes` and a NUL over the string in place, as C's `strcpy(s, bytes)`; false (nothing written) for the null pointer or when `bytes` is longer than the string is now. The result need not be used.
    pub fn overwrite(self, bytes: &[u8]) -> bool {
        if self.0.is_null() {
            return false;
        }
        // SAFETY: a `CText` is null or a live string ending in NUL; the
        // string has room for its length plus the NUL.
        unsafe {
            let room = CStr::from_ptr(self.0).to_bytes().len();
            if bytes.len() > room {
                return false;
            }
            ptr::copy(bytes.as_ptr(), self.0.cast::<u8>(), bytes.len());
            self.0.cast::<u8>().add(bytes.len()).write(0);
        }
        true
    }
}

/// Blocks reached through pointers from the C side that a call of this piece gives back, in order: `logic.rs` lists them, `ffi.rs` gives them back after the call with `finish`. Dropped without `finish`, the blocks are kept (a leak, never a fault).
pub struct Released {
    from: Allocator,
    count: usize,
    /// The first blocks, kept in place: a short list takes no memory.
    first: [*mut c_void; Released::IN_PLACE],
    /// The others, a page of addresses at a time: a long list never moves.
    rest: Vec<Vec<*mut c_void>>,
}

impl Released {
    /// An empty list whose blocks go back to `from`.
    pub fn new(from: Allocator) -> Released {
        Released {
            from,
            count: 0,
            first: [ptr::null_mut(); Released::IN_PLACE],
            rest: Vec::new(),
        }
    }

    /// How many blocks are kept in place.
    const IN_PLACE: usize = 4;

    /// How many blocks one further piece of the list holds.
    const PIECE: usize = 510;

    /// Add `block` (null included: it is passed on to the release function, as C does) to be given back after the call.
    pub fn push(&mut self, block: *mut c_void) {
        if self.count < Released::IN_PLACE {
            self.first[self.count] = block;
        } else {
            match self.rest.last_mut() {
                Some(piece) if piece.len() < Released::PIECE => piece.push(block),
                _ => {
                    let mut piece = Vec::with_capacity(Released::PIECE);
                    piece.push(block);
                    self.rest.push(piece);
                }
            }
        }
        self.count += 1;
    }
}

/// Give back every block the call listed, in order, and return its value: the only thing `ffi.rs` does after its one call into `logic.rs`.
///
/// # Safety
/// Every block listed is null or a live block from the list's allocator,
/// listed once, and nothing uses it afterwards: what the C's own
/// `free`/`deallocate` calls at the same places require.
pub unsafe fn finish<T>(result: (T, Released)) -> T {
    let (value, released) = result;
    let from = released.from;
    let in_place = released.count.min(Released::IN_PLACE);
    for &block in &released.first[..in_place] {
        // SAFETY: the caller's promise above.
        unsafe { from.give(block) };
    }
    // Each piece of the list is dropped once its blocks are given back.
    for piece in released.rest {
        for block in piece {
            // SAFETY: the caller's promise above.
            unsafe { from.give(block) };
        }
    }
    value
}

/// Give back now the C string `field` holds and set the field to null, as C's `free(s->field); s->field = NULL;`: the one release safe code may do itself, for a C that releases a string before it allocates again in the same call. A mistake here (the string is also held elsewhere, or was given back already) is a memory fault the compiler does not stop.
pub fn release_text(field: &Cell<CText>, from: Allocator) {
    let text = field.replace(CText::NULL);
    // SAFETY: none: safe code may call this. The C side's promise is that a
    // string field it lets this piece release holds a live block of `from`.
    unsafe { from.give(text.0.cast()) }
}
