//! `[LOCKS]`: what a piece's Rust does with a lock or a wake-up signal of
//! C's library (`pthread_mutex_t`, `pthread_cond_t`).
//!
//! No rule lets the Rust call C's lock functions, and for a while the request
//! said nothing of what to use instead: in the zstd run (2026-12-21) five
//! writers each worked it out alone, and one of them left what its locks held
//! behind at every use, because nothing had said that a value put into C
//! memory is never dropped. The section says which of Rust's own locks stand
//! for C's, where one may live, how it is made and dropped, when it cannot
//! stand for the C's at all, and what order between threads must stay.
//!
//! It is a section of its own, not a part of `[THREADS]`: most C that locks
//! starts no thread itself, and the rules of `[THREADS]` (which `[LAYOUTS]`
//! refers to) are for Rust that starts them.

use crate::uses::Uses;
use harness_core::layouts::Layouts;

/// C's types whose inside is a lock or a wake-up signal.
const LOCK_TYPES: [&str; 5] = [
    "pthread_mutex_t",
    "pthread_cond_t",
    "pthread_rwlock_t",
    "mtx_t",
    "cnd_t",
];

/// A Rust lock in the bytes of a C lock, as the section prescribes it: `SIZE`
/// and `ALIGN` are the C type's, from `[LAYOUTS]`. Compiled, checked and
/// judged with the harness's own files in harness-oracle's `tests/locks.rs`.
pub const LOCK_ROOM_FORM: &str = "\
#[repr(C, align(ALIGN))]
pub struct LockRoom {
    pub _lock: std::sync::Mutex<()>,
    _rest: [u8; SIZE - std::mem::size_of::<std::sync::Mutex<()>>()],
}
crate::layout::check!(LockRoom as pthread_mutex_t {});
impl LockRoom {
    pub fn new() -> LockRoom {
        LockRoom {
            _lock: std::sync::Mutex::new(()),
            _rest: [0; SIZE - std::mem::size_of::<std::sync::Mutex<()>>()],
        }
    }
}";

/// How `src/ffi.rs` makes such a lock where the C initialises it, `p` being
/// the struct's address.
pub const LOCK_MADE: &str = "std::ptr::write(&raw mut (*p).mutex, LockRoom::new())";

/// How `src/ffi.rs` drops it where the C destroys it.
pub const LOCK_DROPPED: &str = "std::ptr::drop_in_place(&raw mut (*p).mutex)";

/// What stands for what, after the names found.
const LOCKS_LEAD: &str = "\
None of them can be called from your Rust: src/ffi.rs may not declare them, and no module of the \
harness has them. Use Rust's own, from std::sync: Mutex for pthread_mutex_t, Condvar for \
pthread_cond_t, RwLock for pthread_rwlock_t, Once or OnceLock for pthread_once; try_lock and \
wait_timeout where the C has a trylock or a timed wait. A Rust lock and a C lock do not know of \
each other: holding one keeps out nobody who takes the other. So all the code that takes one lock \
in the C must take one and the same Rust lock, and all of that code must be in this unit.";

/// Where the Rust lock lives: the ways, the first that fits.
const LOCKS_WAYS: &str = "\
Find where the C keeps each lock, and take the first of these ways that fits:
1. The lock is this unit's alone: a static variable of its .c files, or a field of a struct whose \
fields only its own .c files define (no header shows them, so code outside holds at most its \
address). Then the Rust lock is an ordinary one, and the C lock's bytes are not needed:
- for a static, `static NAME: Mutex<State> = Mutex::new(…);`, with the state it guards inside it. \
Like the C's, it lives as long as the program;
- for a struct, give your struct (without #[repr(C)]) a `Mutex<State>` that holds the fields the C \
reads and writes under the lock, and a `Condvar` for each signal. What a caller can see of the \
C's size (a size the C returns, the bytes it asks of an allocator the caller installed) stays the \
C's number.
2. The lock is in a struct that a header shows, or in one another piece holds or allocates. The \
struct keeps the C's layout, and the Rust lock sits in the bytes of the C lock, with SIZE and \
ALIGN as [LAYOUTS] gives them for the C's type:";

/// The second way after [`LOCK_ROOM_FORM`], up to the shared rules.
const LOCKS_WAYS_REST: &str = "\
Do the same for a pthread_cond_t with a `Condvar`. The struct's field is of this type, and is \
named in the struct's own check line like any other field. Where Rust's lock is larger than the C's \
(the line that takes one size from the other then does not build), or [LAYOUTS] does not list the \
C's type, take way 3.
3. The struct is as in way 2, but this unit does not itself make the lock (the C has it from \
PTHREAD_MUTEX_INITIALIZER somewhere else, or never destroys what it initialises). Keep the C \
lock's bytes as an opaque block of its size and alignment, never read or written, and guard every \
such struct with one `static` Mutex<()> and one `static` Condvar. Only where no code of the C \
holds two of these locks at once, or holds one while it calls a function that may take another: \
it would wait for itself for ever. Every wake is then notify_all, also where the C has \
pthread_cond_signal, because the threads that wait on all the structs share the one Condvar.";

/// How a lock that lives in C memory begins and ends. `MADE` and `DROPPED`
/// stand for the two calls.
const LOCKS_LIFE: &str = "\
A Rust lock in memory from C's allocator or in a struct the C side owns (ways 1 and 2) begins and \
ends by hand, since Rust drops nothing there: cmem::place never runs a destructor, nor does \
giving the block back.
- It is made once, where the C initialises its lock: as part of the struct you put there whole, \
or by src/ffi.rs with `MADE`. Zero bytes, or whatever the C left there, are not a Rust lock: \
never lock one before it is made, and never make it again while it lives.
- It is dropped once, where the C destroys its lock, by src/ffi.rs: `DROPPED`, or \
`std::ptr::drop_in_place(p)` for a struct of yours as a whole. That is after its last use, when \
no thread holds it or waits on it, and before the memory is given back. Left out, what the lock \
holds is lost each time; done twice, or followed by a use, it is a memory fault.
- In between it stays where it is: never copy or move the struct that holds it (no `*a = *b`, no \
std::ptr::read or copy, no taking it out by value), and never write over it. Where the C copies \
such a struct, copy the other fields one by one.
- Several threads reach the struct at once, so work on it through `&`, never through `&mut`: the \
fields that change are Cell (read and written only while the lock is held, as in the C) or, where \
the C does it without the lock, atomics. If the compiler asks for Sync or Send, the `unsafe impl` \
goes in src/ffi.rs.";

/// The case no Rust lock covers.
const LOCKS_BLOCKED: &str = "\
When code outside this unit takes the same lock directly, no Rust lock can stand for it. Look for \
this in [C SOURCE] before you write: a macro or an inline function of a header that locks, \
unlocks, waits on or signals the struct's field; a comment that tells callers to lock it; a \
function this unit exports that hands out the lock itself or its address, or is handed one as an \
argument; a lock that is a variable of another piece; a condition variable that this unit \
waits on and nothing in this unit ever signals. That other code merely has the struct, passes its \
address or reads its other fields is no such sign. When you find one, reply with \
<blocked>reason</blocked> that names the lock (its struct and field, or its variable) and what \
shows that others take it. Never guess, and never go on with a lock that only one side takes.";

/// What order the Rust keeps, up to the sentence on memory.
const LOCKS_ORDER: &str = "\
What the C promises between threads, the Rust keeps:
- Do while the lock is held what the C does while it is held, no less and no more. Let go where \
the C unlocks, with `drop(guard)`, not at the end of the function. Above all, where the C holds \
no lock while it calls a callback, starts or joins a thread or waits for other work, hold none.
- What the C has finished before it unlocks, signals, or in any other way lets another thread go \
on, is finished by then in the Rust too: written, counted, closed, put back, given back. The \
other thread acts on it at once.";

/// The same for memory, for a unit with `[MEMORY]`.
const LOCKS_ORDER_MEMORY: &str = " \
That goes for memory as well: blocks listed in a cmem::Released go back only after the call into \
src/logic.rs has returned. Where the C frees before it wakes another thread, let that call end \
there: src/ffi.rs then calls cmem::finish, and a second function of src/logic.rs for what \
follows. Where that cannot be split (the body of a thread, a loop), hand src/logic.rs a function \
of src/ffi.rs that takes the Released and calls cmem::finish at that very place.";

/// The rest of the order.
const LOCKS_ORDER_REST: &str = "
- Once another thread may go on, touch nothing that it may free or use again, the lock and the \
struct that holds it included, unless the C does: read what you still need before.
- Wait in a loop on the C's own condition, `while … { guard = cond.wait(guard)…; }`, with the \
Mutex that guards it: a wait may end without a signal. pthread_cond_signal is notify_one and \
pthread_cond_broadcast is notify_all, in the same place and on the same side of the unlock.
- Take several locks in the C's order. A Mutex cannot be taken again by the thread that holds it: \
a function called with the lock held is given the guard or the state, and does not lock.
- A lock that the C takes in one exported function and lets go in another cannot be a guard kept \
between two calls: keep a `Mutex<bool>` (taken or not) and a Condvar, wait until it is false, set \
it, and in the other function clear it and notify_one.
- Lock with `.lock().unwrap_or_else(std::sync::PoisonError::into_inner)`, and wait the same way: \
a C lock has no poisoned state. Making a Rust lock cannot fail, so the C's path for an \
initialisation that failed has nothing to do.";

/// The `[LOCKS]` section, or nothing at all for a unit whose C has no such
/// lock in this build: its request is byte for byte what it was. `layouts`
/// are the types its C uses.
pub(crate) fn section(uses: &Uses, layouts: &Layouts) -> String {
    if uses.locks.is_empty() {
        return only_held(layouts);
    }
    let life = LOCKS_LIFE
        .replace("MADE", LOCK_MADE)
        .replace("DROPPED", LOCK_DROPPED);
    let memory = if uses.memory.calls.is_empty() {
        ""
    } else {
        LOCKS_ORDER_MEMORY
    };
    format!(
        "\n[LOCKS]\nThis unit's C uses locks or wake-up signals of C's library: {}. {LOCKS_LEAD}\n\
         {LOCKS_WAYS}\n{LOCK_ROOM_FORM}\n{LOCKS_WAYS_REST}\n{life}\n{LOCKS_BLOCKED}\n\
         {LOCKS_ORDER}{memory}{LOCKS_ORDER_REST}\n",
        uses.locks.join(", ")
    )
}

/// What the section says after the types, for a unit whose C calls no lock
/// function and holds a lock all the same.
const LOCKS_HELD: &str = "\
Another piece makes, takes and destroys the lock, through its own functions. In your Rust those \
bytes are an opaque block of the size and alignment [LAYOUTS] gives, which you never read or \
write and never put a lock of your own in: the other piece may keep its own there. From the call \
that makes the lock to the one that destroys it, the struct stays in one place: never move it, \
copy it or write over it whole, and hand every call the same address. Where the C has the struct \
as a local variable, make it once where it stays (`MaybeUninit` in src/ffi.rs, or a local never \
passed or returned by value) and use only its address. Its other fields are read and written \
where the C does it.";

/// The section of a unit whose C has a struct with a lock and calls no lock
/// function: `COVER_best_t` of zstd's `fastcover.c`, whose every use goes
/// through functions of `cover.c`.
fn only_held(layouts: &Layouts) -> String {
    let held: Vec<&str> = layouts
        .types
        .iter()
        .filter(|ty| {
            let names = std::iter::once(&ty.name).chain(&ty.aliases);
            names.into_iter().any(|n| LOCK_TYPES.contains(&n.as_str()))
        })
        .map(|ty| ty.name.as_str())
        .collect();
    if held.is_empty() {
        return String::new();
    }
    format!(
        "\n[LOCKS]\nThis unit's C has structs with a lock or a wake-up signal of C's library in \
         them ({}) and calls none of its lock functions. {LOCKS_HELD}\n",
        held.join(", ")
    )
}

/// Every text of the section as requests show it, for the test that each is
/// in some fixture.
#[cfg(test)]
pub(crate) fn texts() -> [(&'static str, String); 11] {
    let life = LOCKS_LIFE
        .replace("MADE", LOCK_MADE)
        .replace("DROPPED", LOCK_DROPPED);
    [
        ("LOCK_ROOM_FORM", LOCK_ROOM_FORM.into()),
        ("LOCKS_LEAD", LOCKS_LEAD.into()),
        ("LOCKS_WAYS", LOCKS_WAYS.into()),
        ("LOCKS_WAYS_REST", LOCKS_WAYS_REST.into()),
        ("LOCKS_LIFE", life),
        ("LOCKS_BLOCKED", LOCKS_BLOCKED.into()),
        ("LOCKS_ORDER", LOCKS_ORDER.into()),
        ("LOCKS_ORDER_MEMORY", LOCKS_ORDER_MEMORY.into()),
        ("LOCKS_ORDER_REST", LOCKS_ORDER_REST.into()),
        ("LOCKS_HELD", LOCKS_HELD.into()),
        (
            "the lead of LOCKS_HELD",
            "calls none of its lock functions".into(),
        ),
    ]
}

/// The layouts of a unit whose C has `types`, by size and alignment alone.
#[cfg(test)]
pub(crate) fn sized(types: &[(&str, u64)]) -> Layouts {
    let types = types
        .iter()
        .map(|(name, size)| harness_core::layouts::TypeLayout {
            name: (*name).to_string(),
            c_words: None,
            aliases: Vec::new(),
            size: *size,
            align: 8,
            fields: None,
        })
        .collect();
    Layouts {
        types,
        ..Layouts::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uses::Grant;

    fn using(locks: &[&'static str], memory: &[&'static str]) -> Uses {
        Uses {
            locks: locks.to_vec(),
            memory: Grant {
                calls: memory.to_vec(),
                left_out: Vec::new(),
            },
            ..Uses::default()
        }
    }

    /// No lock, no words, whatever else the unit's C does.
    #[test]
    fn a_unit_without_a_lock_gets_no_word() {
        assert_eq!(section(&Uses::default(), &Layouts::default()), "");
        let types = sized(&[("Pair", 16), ("pthread_t", 8)]);
        assert_eq!(section(&using(&[], &["malloc"]), &types), "");
    }

    /// A lock the unit's C takes: the calls found, where the Rust lock may
    /// live, its beginning and end, when the answer is blocked, the order.
    #[test]
    fn a_unit_that_locks_is_told_what_stands_for_the_c_lock() {
        let names = ["pthread_mutex_lock", "pthread_cond_signal"];
        let text = section(&using(&names, &["malloc"]), &Layouts::default());
        assert!(
            text.starts_with(
                "\n[LOCKS]\nThis unit's C uses locks or wake-up signals of C's library: \
                 pthread_mutex_lock, pthread_cond_signal. None of them can be called"
            ),
            "{text}"
        );
        for words in [LOCK_ROOM_FORM, LOCK_MADE, LOCK_DROPPED] {
            assert_eq!(text.matches(words).count(), 1, "{words}");
        }
        for left in ["`MADE`", "`DROPPED`"] {
            assert!(!text.contains(left), "{left}");
        }
        assert!(text.contains(LOCKS_BLOCKED));
        assert!(text.contains(LOCKS_ORDER_MEMORY));
        // Without cmem in the crate, not a word of `Released`.
        let text = section(&using(&names, &[]), &Layouts::default());
        assert!(!text.contains("Released"), "{text}");
    }

    /// What the section prescribes, the reply screen takes: the form in a
    /// reply is no violation, and its mirror has its check line.
    #[test]
    fn the_prescribed_forms_pass_the_screen() {
        let logic = LOCK_ROOM_FORM.replace("SIZE", "64").replace("ALIGN", "8");
        let ffi = format!(
            "use crate::logic::LockRoom;\n#[no_mangle]\npub unsafe extern \"C\" fn g(p: *mut G) \
             {{\n    {LOCK_MADE};\n    {LOCK_DROPPED};\n}}\n"
        );
        assert_eq!(
            crate::emission::deny_scan(&logic, &ffi),
            Vec::<String>::new()
        );
        let listed = ["pthread_mutex_t".to_string()];
        assert_eq!(
            crate::emission::layout_hits(&logic, &ffi, &listed),
            Vec::<String>::new()
        );
    }

    /// A struct with a lock that only other pieces' functions touch.
    #[test]
    fn a_unit_that_only_holds_a_lock_is_told_to_leave_it() {
        let types = sized(&[
            ("Best", 160),
            ("pthread_cond_t", 48),
            ("pthread_mutex_t", 64),
        ]);
        let text = section(&Uses::default(), &types);
        assert!(
            text.starts_with(
                "\n[LOCKS]\nThis unit's C has structs with a lock or a wake-up signal of C's \
                 library in them (pthread_cond_t, pthread_mutex_t) and calls none of its lock \
                 functions. Another piece makes"
            ),
            "{text}"
        );
        assert!(!text.contains(LOCK_ROOM_FORM));
    }
}
