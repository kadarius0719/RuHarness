//! What a piece's Rust may use, from what its C uses (DECISIONS 2026-11-28,
//! "A piece that reads and writes files"): the one list the prompt, the reply
//! screen and the judge all read.
//!
//! The capability classes are the judge's (`capabilities`, docs/M4-DESIGN.md
//! §R2 "Capability parity"): a class of std module and C library entry
//! points that a translated function may only reach when its C unit does.
//! [`unit_classes`] is that list for one unit, a pure function of the facts
//! (its files' unresolved call refs) and the plan entry (its `built_calls`:
//! what its compiled files call that the scan does not see).
//!
//! On top of it, version 1 of the grants:
//! - the **file grant** ([`file_grant`]): a unit whose C opens files (the
//!   `fs` class) may use Rust's own `std::fs`, and gets the harness-owned
//!   `src/sys.rs` for what it shares with the C around it;
//! - the classes **that cannot be granted** ([`CANNOT_GRANT`]): a unit whose
//!   C starts programs, uses the network, changes the environment, changes
//!   how signals reach it, loads code or makes raw system calls stays in C,
//!   refused before any question ([`cannot_move_refusal`]). The other
//!   classes (`time`, `thread`, `os`, `mem`) are left exactly as the judge
//!   treats them.
//!
//! Since 2026-12-21 a few names of such classes can be allowed by the person,
//! one piece at a time ([`crate::allowed`]: `getenv`, which reads the
//! environment; `signal` and `raise`): with their yes the piece's Rust gets
//! the item of `src/sys.rs` that stands for the name, and nothing else of
//! the class.
//!
//! Version 2 of the grants adds the **memory grant** ([`memory_grant`]): a
//! unit whose C takes memory from C's allocator or gives memory back to it
//! ([`MEMORY_FNS`]) gets the harness-owned `src/cmem.rs`, items over C's
//! own allocator, for memory that crosses its C interface.
//!
//! And the **C library calls** ([`library_calls`], since 2026-12-21): what a
//! piece's C calls in C's library, its Rust may reach too, through safe
//! items the harness writes in `src/sys.rs`. [`LIBRARY_NAMES`] is the list
//! of names and of the items that stand for them. A piece gets the module
//! when it has the file grant, as before, or when its C calls a name of the
//! list that nothing else in its request serves ([`sys_module`]).
//!
//! And the **stream allowance** of a test program ([`driver_grant`]): a
//! unit whose C reads a stream it is handed ([`STDIO_STREAM_READ_FNS`]) and
//! has no file grant gets a test program that makes its streams in memory.

use crate::facts::Facts;
use crate::plan::Unit;
use std::collections::BTreeSet;

/// A capability class: the std module it maps to and its C library entry
/// points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Class {
    /// The class's name (`fs`, `env`, …).
    pub name: &'static str,
    /// The std module, as a legacy-mangled path component (`2fs` for
    /// `std::fs`); `None` = no std module.
    pub std_module: Option<&'static str>,
    /// The C library names, as C sees them (`$…` variant suffixes are
    /// stripped before comparing).
    pub libc: &'static [&'static str],
}

/// The capability classes a candidate may only reach when its C unit does.
pub const CLASSES: &[Class] = &[
    Class {
        name: "fs",
        std_module: Some("2fs"),
        libc: &[
            "open",
            "openat",
            "open64",
            "openat64",
            "__open_2",
            "__openat_2",
            "creat",
            "fopen",
            "fopen64",
            "freopen",
            "freopen64",
            "fdopen",
            "stat",
            "lstat",
            "fstat",
            "stat64",
            "lstat64",
            "fstat64",
            "fstatat",
            "fstatat64",
            "statx",
            "__xstat",
            "__lxstat",
            "__fxstat",
            "__xstat64",
            "__lxstat64",
            "__fxstat64",
            "opendir",
            "fdopendir",
            "readdir",
            "readdir64",
            "readdir_r",
            "access",
            "faccessat",
            "realpath",
            "readlink",
            "readlinkat",
            "getcwd",
            "chdir",
            "mkdir",
            "unlink",
            "rename",
            "truncate",
        ],
    },
    Class {
        name: "env",
        std_module: Some("3env"),
        libc: &[
            "getenv",
            "secure_getenv",
            "setenv",
            "unsetenv",
            "putenv",
            "environ",
            "_NSGetEnviron",
            "_NSGetArgv",
            "_NSGetArgc",
        ],
    },
    Class {
        name: "process",
        std_module: Some("7process"),
        libc: &[
            "fork",
            "vfork",
            "clone",
            "execve",
            "execv",
            "execvp",
            "execvpe",
            "execl",
            "execlp",
            "execle",
            "fexecve",
            "posix_spawn",
            "posix_spawnp",
            "system",
            "popen",
            // Process control: at score time the candidate runs inside the
            // corpus runner's process tree, so signalling or tracing it (or
            // its parent) must be as unreachable as spawning.
            "kill",
            "killpg",
            "ptrace",
            "getppid",
            "pthread_kill",
            "_exit",
            "_Exit",
        ],
    },
    Class {
        name: "net",
        std_module: Some("3net"),
        libc: &[
            "socket",
            "connect",
            "bind",
            "listen",
            "accept",
            "getaddrinfo",
            "gethostbyname",
        ],
    },
    Class {
        name: "os",
        std_module: Some("2os"),
        libc: &[],
    },
    Class {
        name: "thread",
        std_module: Some("6thread"),
        libc: &["pthread_create"],
    },
    Class {
        name: "time",
        std_module: Some("4time"),
        libc: &[
            "time",
            "clock",
            "clock_gettime",
            "clock_gettime_nsec_np",
            "gettimeofday",
            "mach_absolute_time",
            "mach_continuous_time",
        ],
    },
    Class {
        name: "dl",
        std_module: None,
        libc: &["dlopen", "dlsym", "dlvsym"],
    },
    Class {
        name: "syscall",
        std_module: None,
        libc: &["syscall"],
    },
    // Fault interception (design B, docs/ORACLE-HARDENING.md §B.8): signal
    // dispositions, Mach exception ports and the raw messaging/thread
    // primitives that reach them. Split out of `process` so a boundary-checked
    // unit's candidate can be refused this class whatever its C uses. `raise`
    // is here and not beside `kill`: it reaches its own program alone. With
    // them, what holds signals back, waits for one or has one sent later.
    Class {
        name: "signal",
        std_module: None,
        libc: &[
            "sigaction",
            "__sigaction",
            "signal",
            "raise",
            "bsd_signal",
            "sigvec",
            "sigset",
            "sigaltstack",
            "sigprocmask",
            "pthread_sigmask",
            "siginterrupt",
            "sigpending",
            "sigsuspend",
            "sigwait",
            "pause",
            "alarm",
            "ualarm",
            "setitimer",
            "task_set_exception_ports",
            "thread_set_exception_ports",
            "task_swap_exception_ports",
            "thread_swap_exception_ports",
            "mach_msg",
            "mach_msg_overwrite",
            "mach_msg2",
            "mach_msg_trap",
            "mach_msg2_trap",
            "mach_port_allocate",
            "mach_port_insert_right",
            "mach_port_construct",
            "thread_create",
            "thread_create_running",
            "thread_set_state",
            "thread_resume",
        ],
    },
    // Mapping and protecting memory (design B, docs/ORACLE-HARDENING.md
    // §B.8): the boundary check's guard pages prove nothing if the candidate
    // can re-protect them. Its own class, not `os`, which fs/process/net
    // admit implicitly.
    Class {
        name: "mem",
        std_module: None,
        libc: &[
            "mmap",
            "munmap",
            "mprotect",
            "madvise",
            "minherit",
            "mremap",
            "mlock",
            "munlock",
            "mach_vm_protect",
            "mach_vm_allocate",
            "mach_vm_deallocate",
            "mach_vm_map",
            "mach_vm_remap",
            "vm_protect",
            "vm_allocate",
            "vm_deallocate",
            "vm_map",
            "vm_remap",
            "mach_vm_remap_new",
            "vm_remap_new",
            "vm_copy",
            "mach_make_memory_entry",
            "mach_make_memory_entry_64",
            "mach_task_self",
            "mach_task_self_",
            "task_for_pid",
        ],
    },
];

/// The classes the rules cannot grant in this version, in the order a
/// refusal names them: a unit whose C uses one stays in C.
pub const CANNOT_GRANT: [&str; 6] = ["process", "net", "env", "signal", "dl", "syscall"];

/// The classes of which the person allows a few names one piece at a time,
/// each with the permission that covers them ([`crate::allowed`]).
pub const BY_NAME: [(&str, crate::allowed::Permission); 2] = [
    ("env", crate::allowed::Permission::Environment),
    ("signal", crate::allowed::Permission::Signals),
];

/// The class of a C library name (after stripping a `$…` variant suffix).
pub fn libc_class(name: &str) -> Option<&'static str> {
    let base = name.split('$').next().unwrap_or(name);
    CLASSES
        .iter()
        .find(|c| c.libc.contains(&base))
        .map(|c| c.name)
}

/// The names outside the project the unit's C calls, a `$…` variant suffix
/// stripped: its files' unresolved refs in the facts, and the library names
/// its compiled files need that the scan does not see (the plan's
/// `built_calls`, [`crate::planner::keep_built_calls`]). The one list
/// [`unit_classes`], [`class_calls`] and [`memory_calls`] read, so a call
/// made through a macro counts as much as one the scan follows. May repeat
/// a name.
fn unit_library_names<'a>(facts: &'a Facts, unit: &'a Unit) -> impl Iterator<Item = &'a str> {
    let base = |name: &'a str| name.split('$').next().unwrap_or(name);
    facts
        .refs
        .iter()
        .filter(|r| !r.resolved && unit.files.contains(&r.file))
        .map(move |r| base(&r.to))
        .chain(unit.built_calls.iter().map(move |n| base(n)))
}

/// [`unit_library_names`], each once.
pub fn library_names<'a>(facts: &'a Facts, unit: &'a Unit) -> BTreeSet<&'a str> {
    unit_library_names(facts, unit).collect()
}

/// Whether a C library name is one the grants read: in a capability class
/// ([`CLASSES`]), in the memory list ([`MEMORY_FNS`]) or in the list of what
/// `src/sys.rs` stands for ([`LIBRARY_NAMES`]), after stripping a `$…`
/// variant suffix. What the plan's `built_calls` keeps.
pub fn granted_name(name: &str) -> bool {
    let base = name.split('$').next().unwrap_or(name);
    libc_class(base).is_some()
        || MEMORY_FNS.contains(&base)
        || LIBRARY_NAMES.iter().any(|n| n.is(base))
}

/// The capability classes the C unit itself uses: its files' unresolved
/// call refs, and the plan's `built_calls`, mapped through [`CLASSES`]
/// ([`unit_library_names`]). Using any of fs/process/net also
/// admits `os` (the `std::os::unix::…` extension traits those need). A unit
/// opted into the boundary check (`[unit.oracle] boundary = true`) is never
/// granted `mem` or `signal`, whatever its C uses: the guard pages and the
/// runtime's fault handler are the check (docs/ORACLE-HARDENING.md §B.8).
/// A class whose names the person allows one piece at a time ([`BY_NAME`]) is
/// in the list only with their yes ([`crate::allowed::holds`]); the judge
/// then lets those names through and no other of the class.
pub fn unit_classes(facts: &Facts, unit: &Unit) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    for name in unit_library_names(facts, unit) {
        if let Some(class) = libc_class(name) {
            out.insert(class);
        }
    }
    if ["fs", "process", "net"].iter().any(|c| out.contains(c)) {
        out.insert("os");
    }
    for (class, permission) in BY_NAME {
        if !crate::allowed::holds(facts, unit, permission) {
            out.remove(class);
        }
    }
    if unit.oracle_param_bool("boundary") == Some(true) {
        out.remove("mem");
        out.remove("signal");
    }
    out
}

/// The C library names of class `class` that the unit's C calls (the names
/// [`unit_classes`] reads), in the class's own order in [`CLASSES`] — a
/// harness-chosen order, whatever the facts hold — each once.
pub fn class_calls(facts: &Facts, unit: &Unit, class: &str) -> Vec<&'static str> {
    let Some(c) = CLASSES.iter().find(|c| c.name == class) else {
        return Vec::new();
    };
    let called: BTreeSet<&str> = unit_library_names(facts, unit).collect();
    c.libc
        .iter()
        .copied()
        .filter(|name| called.contains(name))
        .collect()
}

/// The file grant: the unit's C opens files (it uses the `fs` class), so
/// its Rust may use `std::fs` and gets the harness-owned `src/sys.rs`.
pub fn file_grant(facts: &Facts, unit: &Unit) -> bool {
    unit_classes(facts, unit).contains("fs")
}

/// Version 2 of the grants (DECISIONS 2026-12-15, "The memory module,
/// proved by hand"): C's allocator, in the order the `[MEMORY]` section of
/// a request names what a unit's C calls. Not a capability class of the
/// judge ([`CLASSES`]): the judge never refuses them.
pub const MEMORY_FNS: [&str; 6] = ["malloc", "calloc", "realloc", "free", "strdup", "strndup"];

/// The names of [`MEMORY_FNS`] the unit's C uses, read as [`class_calls`]
/// reads its class (the unit's files' unresolved refs and its plan's
/// `built_calls`, a `$…` suffix stripped), in that constant's order, each
/// once.
pub fn memory_calls(facts: &Facts, unit: &Unit) -> Vec<&'static str> {
    let called: BTreeSet<&str> = unit_library_names(facts, unit).collect();
    MEMORY_FNS
        .iter()
        .copied()
        .filter(|name| called.contains(name))
        .collect()
}

/// The memory grant: the unit's C takes memory from C's allocator or gives
/// memory back to it ([`memory_calls`] is not empty), so its candidate gets
/// the harness-owned `src/cmem.rs`, items over C's own allocator. As with
/// the file grant, the piece holding the program's `main` never has it
/// (its caller decides that, as for [`file_grant`]).
pub fn memory_grant(facts: &Facts, unit: &Unit) -> bool {
    !memory_calls(facts, unit).is_empty()
}

/// A name of C's library that the harness-owned `src/sys.rs` stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryName {
    /// The name as C's text has it, which a request shows.
    pub name: &'static str,
    /// Other names a compiled file may need for it: `errno` is a macro over
    /// a function whose name each C library chooses, and 64-bit file offsets
    /// rename some functions on glibc.
    pub linked_as: &'static [&'static str],
    /// The items of `src/sys.rs` that stand for it, as the request names
    /// them (`Stream::close`, `now_seconds`).
    pub items: &'static [&'static str],
}

impl LibraryName {
    /// Whether `base` (a name without its `$…` suffix) is this one.
    fn is(&self, base: &str) -> bool {
        self.name == base || self.linked_as.contains(&base)
    }

    /// Whether a compiled file that takes the names `used` from elsewhere
    /// uses this one.
    pub fn used_in(&self, used: &BTreeSet<&str>) -> bool {
        used.iter().any(|name| self.is(name))
    }
}

/// The names of C's library that `src/sys.rs` stands for, in the order a
/// request names them: streams, then files by name or number, then the
/// clocks, the errors and the program itself. A name here changes nothing
/// of the judge's: one that is also in a capability class ([`CLASSES`]:
/// `fopen` and `fdopen` in `fs`, `time` and `clock` in `time`) is granted
/// there because the same C calls it, by the same list of names.
pub const LIBRARY_NAMES: &[LibraryName] = &[
    library("fopen", &["fopen64"], &["open_stream"]),
    library("fdopen", &[], &["stream_on_descriptor"]),
    library("fclose", &[], &["Stream::close"]),
    library("fread", &[], &["Stream::read"]),
    library("fgetc", &[], &["Stream::read_byte"]),
    library("getc", &[], &["Stream::read_byte"]),
    library("fwrite", &[], &["Stream::write"]),
    library("fflush", &[], &["Stream::flush"]),
    library("fseek", &[], &["SeekFrom", "Stream::seek"]),
    library("fseeko", &["fseeko64"], &["SeekFrom", "Stream::seek"]),
    library("ftell", &[], &["Stream::position"]),
    library("ftello", &["ftello64"], &["Stream::position"]),
    library("feof", &[], &["Stream::at_end"]),
    library("ferror", &[], &["Stream::failed"]),
    library("clearerr", &[], &["Stream::clear_error"]),
    library("fileno", &[], &["Stream::descriptor"]),
    library("setvbuf", &[], &["Buffering", "Stream::set_buffering"]),
    library("getchar", &[], &["stdin_byte"]),
    library("isatty", &[], &["is_terminal"]),
    library("utime", &[], &["set_file_times"]),
    library("time", &[], &["now_seconds"]),
    library("clock", &[], &["cpu_clock", "CLOCKS_PER_SEC"]),
    library("sysctlbyname", &[], &["system_number"]),
    library(
        "errno",
        // Apple's systems; glibc and musl.
        &["__error", "__errno_location"],
        &["errno", "set_errno"],
    ),
    library("strerror", &[], &["error_text"]),
    library("perror", &[], &["print_error"]),
    library("exit", &[], &["exit_program"]),
    library("getenv", &[], &["env_var"]),
    library("signal", &[], &["SignalAction", "set_signal"]),
    library("raise", &[], &["raise"]),
    library("backtrace", &[], &["stack_lines"]),
    library("backtrace_symbols", &[], &["stack_lines"]),
];

/// The names of [`LIBRARY_NAMES`] a request names only beside a call the
/// signals permission covers: they print the program's own calls, which a
/// handler does when its program is about to end. Nothing refuses them on
/// their own, and a piece that has them without a signal is asked what it
/// always was.
const BESIDE_SIGNALS: [&str; 2] = ["backtrace", "backtrace_symbols"];

/// One line of [`LIBRARY_NAMES`].
const fn library(
    name: &'static str,
    linked_as: &'static [&'static str],
    items: &'static [&'static str],
) -> LibraryName {
    LibraryName {
        name,
        linked_as,
        items,
    }
}

/// The items of `src/sys.rs` the request of a unit with the file grant lists
/// under `[FILES]`, in the module's order: what the module held before it
/// stood for more of C's library, so that section stays what it was.
pub const FILE_GRANT_ITEMS: [&str; 9] = [
    "stdout_write",
    "stdout_flush",
    "stdout_seek",
    "stdin_read",
    "stdin_byte",
    "exit_program",
    "cpu_clock",
    "CLOCKS_PER_SEC",
    "error_text",
];

/// One name of C's library a unit's C uses, with the items of `src/sys.rs`
/// its request offers for it ([`library_calls`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryCall {
    /// The name ([`LibraryName::name`]).
    pub name: &'static str,
    /// The items that stand for it, without those `[FILES]` already lists
    /// for a unit with the file grant. Never empty.
    pub items: Vec<&'static str>,
}

/// What a unit's request says of C's library (its `[C LIBRARY]`): the names
/// of [`LIBRARY_NAMES`] the unit's C uses, in that constant's order, each
/// once, read as [`class_calls`] reads its class (its files' unresolved refs
/// and its plan's `built_calls`). Empty when the unit uses none, and when
/// other sections of the request serve every one of them, so such a unit's
/// request and crate are what they always were:
/// - a stream-reading function the scan sees called is served by
///   `[STREAMS]` ([`stream_read_calls`]);
/// - with the file grant, `[FILES]` lists items of its own
///   ([`FILE_GRANT_ITEMS`]), which are not listed twice, and serves `fopen`
///   with `std::fs`;
/// - without it, an `fwrite` the scan sees called is served by `[STDOUT]`.
///
/// An `fwrite` only the compiled files show is mostly the compiler's own: it
/// makes one of an `fprintf` or `fputs` of a constant text (zopfli's
/// `u-blocksplitter-deflate-squeeze` and four pieces of zstd need `fwrite`
/// for messages on standard error alone). So it is never a reason to say
/// anything, and it is named only beside another call that works on a
/// stream, where it may be a call through a macro.
///
/// As with the file grant, the piece holding the program's `main` never has
/// any (its caller decides that).
pub fn library_calls(facts: &Facts, unit: &Unit) -> Vec<LibraryCall> {
    let mut used: BTreeSet<&str> = unit_library_names(facts, unit).collect();
    used.retain(|name| said_of(facts, unit, name));
    let fwrite_in_text = facts
        .refs
        .iter()
        .any(|r| !r.resolved && r.to == "fwrite" && unit.files.contains(&r.file));
    let mut calls = named_in_library(&used, file_grant(facts, unit));
    if !fwrite_in_text && !calls.iter().any(on_a_stream) {
        calls.retain(|call| call.name != "fwrite");
    }
    let closure = facts.include_closure(&unit.files);
    let streams = stream_read_calls_in(facts, &closure);
    unless_served(calls, file_grant(facts, unit), |name| {
        streams.contains(&name)
            || (name == "fwrite"
                && (!fwrite_in_text
                    || (!file_grant(facts, unit)
                        && !calls_in(&["fwrite"], facts, &closure).is_empty())))
    })
}

/// Whether a request about `unit` may say that `src/sys.rs` stands for
/// `name`: any name but one that needs the person's yes and has none. (A
/// piece accepted before anyone was asked can still be revised, and is asked
/// what it always was.)
pub fn said_of(facts: &Facts, unit: &Unit, name: &str) -> bool {
    crate::allowed::covered(name).is_none_or(|p| crate::allowed::holds(facts, unit, p))
}

/// Whether `name`, one of [`LIBRARY_NAMES`], has nothing to do with C's
/// streams nor anything a question said before the person could allow
/// something (2026-12-21).
pub fn beside_the_streams(name: &str) -> bool {
    crate::allowed::covered(name).is_some() || BESIDE_SIGNALS.contains(&name)
}

/// What the request of the piece holding the program's `main` says of C's
/// library: only the names the person allowed ([`crate::allowed`]), each with
/// the items of `src/sys.rs` that stand for it. Everything else that piece's
/// C asks of its library, its Rust asks of Rust's own. Empty without such a
/// yes, and its crate is then what it always was.
pub fn program_library_calls(facts: &Facts, unit: &Unit) -> Vec<LibraryCall> {
    let used = library_names(facts, unit);
    let mut calls = named_in_library(&used, false);
    calls.retain(|call| {
        let covered = match BESIDE_SIGNALS.contains(&call.name) {
            true => Some(crate::allowed::Permission::Signals),
            false => crate::allowed::covered(call.name),
        };
        covered.is_some_and(|p| crate::allowed::holds(facts, unit, p))
    });
    calls
}

/// [`library_calls`] of a unit whose compiled C is known: `used` holds the
/// names it takes from elsewhere in this build
/// ([`crate::in_build::InBuild::names`]), so what each is needs no guess: an
/// `fwrite` there is the C's own. `streams` are the stream-reading functions
/// `[STREAMS]` tells it of, and `may_print` the output functions the scan
/// saw called, which `[STDOUT]` (without the file grant) lets its Rust
/// declare. An output function called through a macro alone, which the scan
/// did not see, is named too where nothing else says how its Rust does the
/// same: beside a call that works on a stream, or when the C writes to
/// anything but C's standard error, which has a section of its own.
pub fn library_calls_in_build(
    used: &BTreeSet<&str>,
    file_grant: bool,
    streams: &[&str],
    may_print: &[&str],
) -> Vec<LibraryCall> {
    let mut calls = named_in_library(used, file_grant);
    let hidden: Vec<LibraryCall> = STDIO_OUTPUT_FNS
        .iter()
        .copied()
        .filter(|name| *name != "fwrite" && used.contains(name) && !may_print.contains(name))
        .map(|name| LibraryCall {
            name,
            items: match name {
                "printf" | "puts" | "putchar" | "vprintf" => vec!["stdout_write"],
                _ => vec!["Stream::write"],
            },
        })
        .filter(|call| !(file_grant && FILE_GRANT_ITEMS.contains(&call.items[0])))
        .collect();
    let told_to_print = !file_grant && !may_print.is_empty();
    if !told_to_print && (calls.iter().any(on_a_stream) || !only_standard_error(used)) {
        calls.extend(hidden);
    }
    unless_served(calls, file_grant, |name| {
        streams.contains(&name) || (name == "fwrite" && !file_grant && may_print.contains(&name))
    })
}

/// Whether what a unit's compiled C prints through C's streams goes to C's
/// standard error alone (`used`: the names it takes from elsewhere).
pub fn only_standard_error(used: &BTreeSet<&str>) -> bool {
    used.contains("stderr")
        && !["stdout", "printf", "puts", "putchar", "vprintf"]
            .iter()
            .any(|name| used.contains(name))
}

/// The names of [`LIBRARY_NAMES`] in `used`, in that constant's order, each
/// with its items, without those `[FILES]` already lists.
fn named_in_library(used: &BTreeSet<&str>, file_grant: bool) -> Vec<LibraryCall> {
    let signals = crate::allowed::Permission::Signals.covers();
    let signals = signals.iter().any(|name| used.contains(name));
    LIBRARY_NAMES
        .iter()
        .filter(|n| n.used_in(used))
        .filter(|n| signals || !BESIDE_SIGNALS.contains(&n.name))
        .map(|n| LibraryCall {
            name: n.name,
            items: n
                .items
                .iter()
                .copied()
                .filter(|item| !(file_grant && FILE_GRANT_ITEMS.contains(item)))
                .collect(),
        })
        .filter(|call| !call.items.is_empty())
        .collect()
}

/// Whether a call, other than `fwrite`, works on a stream.
fn on_a_stream(call: &LibraryCall) -> bool {
    call.name != "fwrite" && call.items.iter().any(|i| i.starts_with("Stream::"))
}

/// `calls`, or none when other sections of the request serve every one of
/// them (`served`, and `fopen` for a unit with the file grant).
fn unless_served(
    calls: Vec<LibraryCall>,
    file_grant: bool,
    served: impl Fn(&str) -> bool,
) -> Vec<LibraryCall> {
    if calls
        .iter()
        .all(|call| served(call.name) || (call.name == "fopen" && file_grant))
    {
        return Vec::new();
    }
    calls
}

/// Whether a candidate of the unit gets the harness-owned `src/sys.rs`: it
/// has the file grant ([`file_grant`]), or its request names calls of C's
/// library that the module stands for ([`library_calls`]). As with the file
/// grant, the piece holding the program's `main` has it by another rule (its
/// caller decides that): [`program_library_calls`].
pub fn sys_module(facts: &Facts, unit: &Unit) -> bool {
    file_grant(facts, unit) || !library_calls(facts, unit).is_empty()
}

/// The C stream-reading functions, each of which takes a `FILE *`: a unit
/// whose C calls any of them reads from a stream it is handed. Its Rust may
/// then declare them in `src/ffi.rs` (harness-llm's `[STREAMS]`), and its
/// test program may make streams in memory to hand it
/// ([`DriverGrant::Streams`]). Neither `fopen` nor the `stdin` variable is
/// here: this opens no file and reaches no standard stream. None of them is
/// in a capability class of the judge ([`CLASSES`]), so the judge never
/// refuses what the screen allows.
pub const STDIO_STREAM_READ_FNS: [&str; 8] = [
    "fread", "fgetc", "getc", "fgets", "ungetc", "feof", "ferror", "clearerr",
];

/// The C stdio output functions: a unit whose C calls any of them prints
/// (harness-llm's `[STDOUT]` lets its `src/ffi.rs` declare them).
pub const STDIO_OUTPUT_FNS: [&str; 9] = [
    "printf", "puts", "putchar", "fputs", "fputc", "putc", "fwrite", "fprintf", "vprintf",
];

/// The functions of C's library that make, take, release, wait on and signal
/// a lock or a condition variable, POSIX's and C11's. In no capability class
/// ([`CLASSES`]): Rust's own locks, which stand for them, need no permission,
/// and no request lets a unit's Rust call these.
pub const LOCK_FNS: [&str; 32] = [
    "pthread_mutex_init",
    "pthread_mutex_destroy",
    "pthread_mutex_lock",
    "pthread_mutex_trylock",
    "pthread_mutex_unlock",
    "pthread_cond_init",
    "pthread_cond_destroy",
    "pthread_cond_wait",
    "pthread_cond_timedwait",
    "pthread_cond_signal",
    "pthread_cond_broadcast",
    "pthread_rwlock_init",
    "pthread_rwlock_destroy",
    "pthread_rwlock_rdlock",
    "pthread_rwlock_tryrdlock",
    "pthread_rwlock_wrlock",
    "pthread_rwlock_trywrlock",
    "pthread_rwlock_unlock",
    "pthread_once",
    "mtx_init",
    "mtx_destroy",
    "mtx_lock",
    "mtx_trylock",
    "mtx_timedlock",
    "mtx_unlock",
    "cnd_init",
    "cnd_destroy",
    "cnd_wait",
    "cnd_timedwait",
    "cnd_signal",
    "cnd_broadcast",
    "call_once",
];

/// The names of [`LOCK_FNS`] called from one of `files`, as
/// [`stream_read_calls_in`] reads its list.
pub fn lock_calls_in<S: AsRef<str>>(facts: &Facts, files: &[S]) -> Vec<&'static str> {
    calls_in(&LOCK_FNS, facts, files)
}

/// The names of [`STDIO_STREAM_READ_FNS`] called from one of `files`
/// (unresolved `call` refs, the name exactly as recorded), in that
/// constant's order — a harness-chosen order, whatever the facts hold.
/// harness-llm's translate request asks it of the files it read (the unit's
/// include closure); [`stream_read_calls`] asks it of the same closure from
/// the facts.
pub fn stream_read_calls_in<S: AsRef<str>>(facts: &Facts, files: &[S]) -> Vec<&'static str> {
    calls_in(&STDIO_STREAM_READ_FNS, facts, files)
}

/// The names of [`STDIO_OUTPUT_FNS`] called from one of `files`, as
/// [`stream_read_calls_in`] reads its list.
pub fn print_calls_in<S: AsRef<str>>(facts: &Facts, files: &[S]) -> Vec<&'static str> {
    calls_in(&STDIO_OUTPUT_FNS, facts, files)
}

/// The names of `names` called from one of `files` (unresolved `call` refs,
/// the name exactly as recorded), in `names`' order.
fn calls_in<S: AsRef<str>>(
    names: &[&'static str],
    facts: &Facts,
    files: &[S],
) -> Vec<&'static str> {
    names
        .iter()
        .copied()
        .filter(|name| {
            facts.refs.iter().any(|r| {
                !r.resolved
                    && r.refkind == "call"
                    && r.to == *name
                    && files.iter().any(|f| f.as_ref() == r.file)
            })
        })
        .collect()
}

/// The stream-reading functions the unit's C calls: [`stream_read_calls_in`]
/// over its include closure ([`Facts::include_closure`] of its files), the
/// files its translate request reads. Non-empty = the unit reads a stream
/// it is handed.
pub fn stream_read_calls(facts: &Facts, unit: &Unit) -> Vec<&'static str> {
    stream_read_calls_in(facts, &facts.include_closure(&unit.files))
}

/// What a unit's test program may do beyond the common rules, from what its
/// C does. The file grant wins: a unit whose C opens files has a test
/// program that may already make, read and remove files in its own folder,
/// and hand the unit a stream on one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverGrant {
    /// The common rules only.
    Plain,
    /// The unit has the file grant ([`file_grant`]): its test program may
    /// work with files in its run's own folder.
    Files,
    /// The unit reads a stream it is handed ([`stream_read_calls`]) and has
    /// no file grant: its test program may make streams in memory
    /// (`fmemopen`) and read them, and must make at least one.
    Streams,
}

/// The [`DriverGrant`] of `unit`: the one rule the test-program request,
/// the `driver-shape` check and the validation's record all read.
pub fn driver_grant(facts: &Facts, unit: &Unit) -> DriverGrant {
    if file_grant(facts, unit) {
        DriverGrant::Files
    } else if !stream_read_calls(facts, unit).is_empty() {
        DriverGrant::Streams
    } else {
        DriverGrant::Plain
    }
}

/// What a generated test program of a unit must have been checked under to
/// count today, beside its digests: the rules a record tells of by an entry
/// of its toolchain ([`crate::driver::DriverValidation::is_fresh`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckedUnder {
    /// The unit has the stream allowance ([`DriverGrant::Streams`]): its
    /// test program made its streams in memory.
    pub streams: bool,
    /// The person allowed the unit to handle signals: its test program
    /// looked at what it did with them.
    pub signals: bool,
}

impl CheckedUnder {
    /// What `unit`'s test program must have been checked under today.
    pub fn of(facts: &Facts, unit: &Unit) -> CheckedUnder {
        CheckedUnder {
            streams: driver_grant(facts, unit) == DriverGrant::Streams,
            signals: !unit.holds_main()
                && crate::allowed::holds(facts, unit, crate::allowed::Permission::Signals),
        }
    }
}

/// The classes of [`CANNOT_GRANT`] the unit's C uses a name of that the
/// person cannot allow either ([`crate::allowed::covered`]), in that order.
/// Empty for a unit that can move, and for one that waits for the person's
/// yes only.
pub fn cannot_grant(facts: &Facts, unit: &Unit) -> Vec<&'static str> {
    CANNOT_GRANT
        .iter()
        .copied()
        .filter(|c| !never_allowed(facts, unit, c).is_empty())
        .collect()
}

/// The names of `class` the unit's C calls that no permission covers.
pub(crate) fn never_allowed(facts: &Facts, unit: &Unit, class: &str) -> Vec<&'static str> {
    let mut names = class_calls(facts, unit, class);
    names.retain(|n| crate::allowed::covered(n).is_none());
    names
}

/// What a class the rules cannot grant does, in words a person reads.
fn cannot_grant_words(class: &str) -> &'static str {
    match class {
        "process" => "starts or signals other programs",
        "net" => "uses the network",
        "env" => "changes the environment or walks all of it",
        "signal" => "changes how signals reach it",
        "dl" => "loads code while it runs",
        _ => "makes raw system calls",
    }
}

/// [`cannot_move_refusal_in`] for a project with no mapped tool, or a caller
/// that knows of none.
pub fn cannot_move_refusal(facts: &Facts, unit: &Unit) -> Option<String> {
    cannot_move_refusal_in(facts, unit, None)
}

/// The one plain line that refuses a unit whose C does what its Rust may
/// not, with the way out — `None` for a unit that can move. Said by
/// `harness migrate` and `harness gen-driver` before any request is written,
/// by the cockpit's menu (the model acts greyed with it) and its card, and
/// by the chat's ask. Two kinds:
/// - what cannot be allowed: "u-x stays in C for now: its C starts or signals
///   other programs (system, popen), which the harness cannot yet move —
///   nothing else is affected";
/// - what waits for the person's yes ([`crate::allowed::waiting`]): "u-x
///   stays in C until you allow what its C does: it reads the program's
///   environment (getenv). `harness allow u-x environment` shows what that
///   means and what the checks see of it — nothing else is affected". `tool` is the
///   mapped tool open, for that command.
///
/// The first kind wins: a yes would not move such a unit.
///
/// A piece already in Rust ([`crate::allowed::in_rust`]) was accepted before
/// the harness looked at signals (2026-12-21) when nobody was ever asked
/// about them: it is not refused for them, so its Rust can be revised as
/// before, and its status line says what was never compared. A yes that came
/// with the project refuses it all the same: its Rust may use what that yes
/// allows.
pub fn cannot_move_refusal_in(facts: &Facts, unit: &Unit, tool: Option<&str>) -> Option<String> {
    let id = &unit.id;
    let accepted = crate::allowed::in_rust(unit);
    let asked = |p| crate::allowed::standing(unit, p) != crate::allowed::Standing::NotSaid;
    let signals = !accepted || asked(crate::allowed::Permission::Signals);
    if let Some(why) = held(facts, unit, signals) {
        return Some(why);
    }
    let elsewhere =
        |p| crate::allowed::standing(unit, p) == crate::allowed::Standing::SaidElsewhere;
    let mut waiting = crate::allowed::waiting(facts, unit);
    waiting.retain(|(p, _)| {
        !(accepted && *p == crate::allowed::Permission::Signals && !elsewhere(*p))
    });
    if waiting.is_empty() {
        return None;
    }
    let does: Vec<String> = waiting
        .iter()
        .map(|(p, names)| {
            let unseen = match p {
                crate::allowed::Permission::Environment => "",
                crate::allowed::Permission::Signals => "no test ever sends a signal, and it ",
            };
            // "it reads …", "no test ever sends a signal, and it says …".
            let lead = if unseen.is_empty() { "it " } else { unseen };
            format!("{lead}{} ({})", p.does(), names.join(", "))
        })
        .collect();
    let asks: Vec<String> = waiting
        .iter()
        .map(|(p, _)| {
            let command = format!("allow {id} {}", p.word());
            format!("`{}`", crate::runtime_view::command_line(&command, tool))
        })
        .collect();
    let show = if asks.len() == 1 { "shows" } else { "show" };
    let head = if accepted {
        format!("{id}'s Rust stays in use as it is until you allow what its C does")
    } else {
        format!("{id} stays in C until you allow what its C does")
    };
    let came = (waiting.iter())
        .find(|(p, _)| elsewhere(*p))
        .map(|(p, _)| format!(" ({})", crate::allowed::elsewhere_words(unit, *p)))
        .unwrap_or_default();
    Some(format!(
        "{head}{came}: {}. {} {show} what that means and what the checks see of it — nothing else \
         is affected",
        in_words(&does),
        in_words(&asks)
    ))
}

/// What a yes would not change, as a refusal says it: the unit's C does
/// something no yes covers, or its plan entry asks for the check that
/// handles signals itself. `None` when a yes is all that is missing, or
/// nothing is. For a piece already in Rust the same reasons keep a yes from
/// helping, in words that do not say it stays in C.
pub fn held_whatever_is_allowed(facts: &Facts, unit: &Unit) -> Option<String> {
    held(facts, unit, true)
}

/// [`held_whatever_is_allowed`]; without `signals`, only for what has
/// nothing to do with them.
fn held(facts: &Facts, unit: &Unit, signals: bool) -> Option<String> {
    let id = &unit.id;
    let accepted = crate::allowed::in_rust(unit);
    let never: Vec<String> = cannot_grant(facts, unit)
        .iter()
        .filter(|class| signals || **class != "signal")
        .map(|class| {
            let calls = never_allowed(facts, unit, class).join(", ");
            let note = match *class {
                "env" => "; reading one variable with getenv is all that can be allowed",
                "signal" => {
                    "; saying what happens when one arrives with signal, and raising one with \
                     raise, is all that can be allowed"
                }
                _ => "",
            };
            format!("{} ({calls}{note})", cannot_grant_words(class))
        })
        .collect();
    if !never.is_empty() {
        let head = if accepted {
            format!("{id}'s Rust stays in use as it is, and a yes would change nothing for it")
        } else {
            format!("{id} stays in C for now")
        };
        return Some(format!(
            "{head}: its C {}, which the harness cannot yet move — nothing else is affected",
            in_words(&never)
        ));
    }
    let names = crate::allowed::needed(facts, unit)
        .into_iter()
        .find(|(p, _)| *p == crate::allowed::Permission::Signals)?
        .1
        .join(", ");
    if !signals || unit.oracle_param_bool("boundary") != Some(true) {
        return None;
    }
    let head = if accepted {
        format!(
            "{id}'s Rust stays in use as it is, and a yes would change nothing for it while its \
             entry in the plan has"
        )
    } else {
        format!("{id} stays in C while its entry in the plan has")
    };
    Some(format!(
        "{head} `boundary = true`: that check handles signals itself, and this piece's C does \
         too ({names}). Take the line out to go on — nothing else is affected"
    ))
}

/// `a`, `a and b`, `a, b and c`.
fn in_words(parts: &[String]) -> String {
    match parts {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::RefRecord;

    fn call(file: &str, to: &str, resolved: bool) -> RefRecord {
        RefRecord {
            from: "f".into(),
            file: file.into(),
            to: to.into(),
            refkind: "call".into(),
            resolved,
        }
    }

    fn unit(extra: &str) -> Unit {
        toml::from_str(&format!(
            "id = \"u-x\"\nstatus = \"pending\"\nfiles = [\"src/u.c\"]\nsymbols = [\"f\"]\n{extra}"
        ))
        .expect("unit")
    }

    fn facts(refs: Vec<RefRecord>) -> Facts {
        Facts {
            frontend: "t".into(),
            refs,
            ..Facts::default()
        }
    }

    #[test]
    fn the_file_grant_comes_from_the_units_own_unresolved_file_calls() {
        let u = unit("");
        assert!(!file_grant(&facts(Vec::new()), &u));
        assert!(file_grant(
            &facts(vec![call("src/u.c", "fopen", false)]),
            &u
        ));
        assert!(file_grant(
            &facts(vec![call("src/u.c", "open$NOCANCEL", false)]),
            &u
        ));
        // Another file's call, or a project function of that name: nothing.
        assert!(!file_grant(
            &facts(vec![call("src/other.c", "fopen", false)]),
            &u
        ));
        assert!(!file_grant(
            &facts(vec![call("src/u.c", "fopen", true)]),
            &u
        ));
        // Output alone is no file grant.
        assert!(!file_grant(
            &facts(vec![call("src/u.c", "fwrite", false)]),
            &u
        ));
    }

    /// A call the scan does not see (one made through a macro, kept in the
    /// plan's `built_calls`) counts for every grant as one the facts show:
    /// the classes, the names a refusal gives, and the memory grant.
    #[test]
    fn the_plans_built_calls_count_with_the_facts() {
        let none = facts(Vec::new());
        let pool = unit("built_calls = [\"calloc\", \"free\", \"pthread_create\"]");
        assert_eq!(
            unit_classes(&none, &pool).into_iter().collect::<Vec<_>>(),
            ["thread"]
        );
        assert_eq!(class_calls(&none, &pool, "thread"), ["pthread_create"]);
        assert_eq!(memory_calls(&none, &pool), ["calloc", "free"]);
        assert!(memory_grant(&none, &pool));
        // With the facts: one list, each name once.
        let both = facts(vec![call("src/u.c", "free", false)]);
        assert_eq!(memory_calls(&both, &pool), ["calloc", "free"]);
        // What waits for the person's yes, seen only by the build, refuses.
        let cli = unit("built_calls = [\"getenv\"]");
        assert!(cannot_grant(&none, &cli).is_empty());
        assert_eq!(
            cannot_move_refusal(&none, &cli).as_deref(),
            Some(
                "u-x stays in C until you allow what its C does: it reads the program's \
                 environment (getenv). `harness allow u-x environment` shows what that means and \
                 what the checks see of it — nothing else is affected"
            )
        );
        assert!(granted_name("pthread_create") && granted_name("realloc$DARWIN_EXTSN"));
        assert!(!granted_name("memcpy") && !granted_name("pthread_join"));
    }

    #[test]
    fn the_memory_grant_comes_from_the_units_own_unresolved_allocator_calls() {
        let u = unit("");
        assert!(!memory_grant(&facts(Vec::new()), &u));
        assert!(memory_calls(&facts(Vec::new()), &u).is_empty());
        // Each name alone gives it.
        for name in MEMORY_FNS {
            let f = facts(vec![call("src/u.c", name, false)]);
            assert!(memory_grant(&f, &u), "{name}");
            assert_eq!(memory_calls(&f, &u), [name]);
        }
        // A `$…` variant counts as its name; a ref that is not a call (C's
        // `free` stored as a function value) counts too, as for the classes.
        let suffixed = facts(vec![call("src/u.c", "realloc$DARWIN_EXTSN", false)]);
        assert_eq!(memory_calls(&suffixed, &u), ["realloc"]);
        let stored = facts(vec![RefRecord {
            refkind: "ref".into(),
            ..call("src/u.c", "free", false)
        }]);
        assert_eq!(memory_calls(&stored, &u), ["free"]);
        // Another file's call, or a project function of that name: nothing.
        assert!(!memory_grant(
            &facts(vec![call("src/other.c", "malloc", false)]),
            &u
        ));
        assert!(!memory_grant(
            &facts(vec![call("src/u.c", "malloc", true)]),
            &u
        ));
        // Neighbours of the allocator are not it.
        for name in ["mmap", "alloca", "posix_memalign", "memcpy", "strcpy"] {
            assert!(!memory_grant(
                &facts(vec![call("src/u.c", name, false)]),
                &u
            ));
        }
        // In the harness's order, each once, whatever the facts' order.
        let many = facts(vec![
            call("src/u.c", "strndup", false),
            call("src/u.c", "free", false),
            call("src/u.c", "free", false),
            call("src/u.c", "strdup", false),
            call("src/u.c", "calloc", false),
            call("src/u.c", "malloc", false),
            call("src/u.c", "realloc", false),
        ]);
        assert_eq!(
            memory_calls(&many, &u),
            ["malloc", "calloc", "realloc", "free", "strdup", "strndup"]
        );
        // Not a capability class of the judge: no class, nothing refused.
        assert_eq!(libc_class("malloc"), None);
        assert!(unit_classes(&many, &u).is_empty());
        assert_eq!(cannot_move_refusal(&many, &u), None);
    }

    fn names(calls: &[LibraryCall]) -> Vec<&'static str> {
        calls.iter().map(|c| c.name).collect()
    }

    /// Each name of the list, alone in a unit's C: what the request says of
    /// it, and whether the unit gets the module.
    #[test]
    fn each_library_name_alone_gives_the_module_unless_another_section_serves_it() {
        let u = unit("");
        assert!(library_calls(&facts(Vec::new()), &u).is_empty());
        assert!(!sys_module(&facts(Vec::new()), &u));
        for n in LIBRARY_NAMES {
            assert!(!n.items.is_empty(), "{}", n.name);
            assert!(granted_name(n.name), "{}", n.name);
            // Named only beside a signal (its own test, below).
            if BESIDE_SIGNALS.contains(&n.name) {
                continue;
            }
            assert!(n.linked_as.iter().all(|l| granted_name(l)), "{}", n.name);
            // Seen by the scan, called from the unit's own file. One that
            // needs the person's yes is given nothing without it.
            let f = facts(vec![call("src/u.c", n.name, false)]);
            let mut u = u.clone();
            if let Some(p) = crate::allowed::covered(n.name) {
                assert!(library_calls(&f, &u).is_empty() && !sys_module(&f, &u));
                u.say_yes(p);
            }
            let served = ["fread", "fgetc", "getc", "feof", "ferror", "clearerr"].contains(&n.name)
                || n.name == "fwrite"
                || n.name == "fopen";
            let calls = library_calls(&f, &u);
            if served {
                assert!(calls.is_empty(), "{}: {calls:?}", n.name);
            } else {
                assert_eq!(names(&calls), [n.name]);
                assert_eq!(calls[0].items, n.items);
            }
            assert_eq!(sys_module(&f, &u), !served || n.name == "fopen");
            // Seen by the build alone (a call through a macro), under any
            // of its names: no section but this one can serve it.
            for linked in [n.name].iter().chain(n.linked_as) {
                let mut built = unit(&format!("built_calls = [\"{linked}\"]"));
                if let Some(p) = crate::allowed::covered(n.name) {
                    built.say_yes(p);
                }
                let calls = library_calls(&facts(Vec::new()), &built);
                // (An `fwrite` there may be the compiler's own.)
                if n.name == "fopen" || n.name == "fwrite" {
                    assert!(calls.is_empty());
                } else {
                    assert_eq!(names(&calls), [n.name], "{linked}");
                }
                assert_eq!(
                    sys_module(&facts(Vec::new()), &built),
                    n.name != "fwrite",
                    "{linked}"
                );
            }
        }
        // Another file's call, or a project function of that name: nothing.
        for f in [
            facts(vec![call("src/other.c", "exit", false)]),
            facts(vec![call("src/u.c", "exit", true)]),
        ] {
            assert!(library_calls(&f, &u).is_empty() && !sys_module(&f, &u));
        }
        // Neighbours that stand for nothing in the module.
        for name in ["printf", "fputs", "fgets", "ungetc", "abort", "atexit"] {
            let f = facts(vec![call("src/u.c", name, false)]);
            assert!(library_calls(&f, &u).is_empty() && !sys_module(&f, &u));
        }
    }

    /// Once one name needs the module, the request names every one the C
    /// uses, in the list's order, each once, whatever the facts' order: the
    /// stream it reads as `[STREAMS]` allows is the one it closes.
    #[test]
    fn the_library_calls_are_named_together_in_the_lists_order() {
        // zstd's fileio_asyncio.c: `LONG_SEEK`, `EXM_THROW` and `errno` are
        // macros, seen by the build alone.
        let pool = unit("built_calls = [\"__error\", \"exit\", \"fseek\"]");
        let f = facts(vec![
            call("src/u.c", "strerror", false),
            call("src/u.c", "fwrite", false),
            call("src/u.c", "fread", false),
            call("src/u.c", "fclose", false),
            call("src/u.c", "fclose", false),
            call("src/u.c", "malloc", false),
        ]);
        assert!(!file_grant(&f, &pool));
        let calls = library_calls(&f, &pool);
        assert_eq!(
            names(&calls),
            ["fclose", "fread", "fwrite", "fseek", "errno", "strerror", "exit"]
        );
        assert_eq!(calls[3].items, ["SeekFrom", "Stream::seek"]);
        assert_eq!(calls[6].items, ["exit_program"]);
        assert!(sys_module(&f, &pool));
        // The judge's classes are what they were: none of these is in one.
        assert!(unit_classes(&f, &pool).is_empty());
    }

    /// An `fwrite` only the compiled files show (the compiler makes one of an
    /// `fprintf` of a constant text) says nothing alone, nor beside a call
    /// that works on no stream, nor beside one another section serves; it is
    /// named beside one that needs the section.
    #[test]
    fn an_fwrite_only_the_build_shows_is_no_reason_for_the_section() {
        let built = |also: &str| unit(&format!("built_calls = [\"fwrite\"{also}]"));
        // zopfli's u-blocksplitter-deflate-squeeze; and with files opened.
        let none = facts(Vec::new());
        assert!(!sys_module(&none, &built(", \"calloc\"")));
        assert!(library_calls(&none, &built(", \"fopen\"")).is_empty());
        let time = library_calls(&none, &built(", \"time\""));
        assert_eq!(names(&time), ["time"]);
        let reads = facts(vec![call("src/u.c", "fread", false)]);
        assert!(library_calls(&reads, &built("")).is_empty());
        let flushes = library_calls(&none, &built(", \"fflush\""));
        assert_eq!(names(&flushes), ["fwrite", "fflush"]);
    }

    /// With the file grant, what `[FILES]` lists is not listed again, and
    /// only a name with a further item is named.
    #[test]
    fn with_the_file_grant_only_the_further_items_are_offered() {
        let u = unit("");
        // What `[FILES]` serves whole: no further section.
        let f = facts(
            ["fopen", "exit", "strerror", "clock", "getchar"]
                .iter()
                .map(|n| call("src/u.c", n, false))
                .collect(),
        );
        assert!(file_grant(&f, &u) && sys_module(&f, &u));
        assert!(library_calls(&f, &u).is_empty());
        // And `fread` beside it is `[STREAMS]`'s.
        let mut reading = f.clone();
        reading.refs.push(call("src/u.c", "fread", false));
        assert!(library_calls(&reading, &u).is_empty());
        // A stream closed, the clock on the wall: named, `fopen` with them.
        let mut more = f.clone();
        more.refs.push(call("src/u.c", "time", false));
        more.refs.push(call("src/u.c", "fclose", false));
        let calls = library_calls(&more, &u);
        assert_eq!(names(&calls), ["fopen", "fclose", "time"]);
        assert!(calls
            .iter()
            .flat_map(|c| &c.items)
            .all(|item| !FILE_GRANT_ITEMS.contains(item)));
    }

    /// The names of the list that are in a class of the judge's: the class
    /// holds for the unit because its C calls the very name, as before.
    #[test]
    fn the_library_names_in_a_class_are_granted_by_the_same_call() {
        let in_a_class: Vec<(&str, &str)> = LIBRARY_NAMES
            .iter()
            .filter_map(|n| libc_class(n.name).map(|class| (n.name, class)))
            .collect();
        assert_eq!(
            in_a_class,
            [
                ("fopen", "fs"),
                ("fdopen", "fs"),
                ("time", "time"),
                ("clock", "time"),
                ("getenv", "env"),
                ("signal", "signal"),
                ("raise", "signal")
            ]
        );
        for (name, class) in in_a_class {
            // The environment and signals are given only with the person's
            // yes.
            let mut built = unit(&format!("built_calls = [\"{name}\"]"));
            if let Some(p) = crate::allowed::covered(name) {
                assert!(!unit_classes(&facts(Vec::new()), &built).contains(class));
                built.say_yes(p);
            }
            assert!(unit_classes(&facts(Vec::new()), &built).contains(class));
        }
    }

    #[test]
    fn a_unit_handed_a_stream_may_make_one_unless_it_has_the_file_grant() {
        let u = unit("");
        // No stream calls: the common rules.
        assert_eq!(driver_grant(&facts(Vec::new()), &u), DriverGrant::Plain);
        let printing = facts(vec![call("src/u.c", "fwrite", false)]);
        assert_eq!(driver_grant(&printing, &u), DriverGrant::Plain);
        // Each of the eight alone: streams.
        for name in STDIO_STREAM_READ_FNS {
            let f = facts(vec![call("src/u.c", name, false)]);
            assert_eq!(driver_grant(&f, &u), DriverGrant::Streams, "{name}");
            assert_eq!(stream_read_calls(&f, &u), [name]);
        }
        // A header the unit's file includes counts (the include closure).
        let mut through_header = facts(vec![call("src/u.h", "getc", false)]);
        through_header.files = vec![crate::facts::FileRecord {
            path: "src/u.c".into(),
            hash: String::new(),
            includes: vec!["src/u.h".into()],
        }];
        assert_eq!(
            driver_grant(&through_header, &u),
            DriverGrant::Streams,
            "a header of its closure"
        );
        // Another file's call, a project function of that name, a `$`
        // variant or a non-call ref: nothing.
        for r in [
            call("src/other.c", "fread", false),
            call("src/u.c", "fread", true),
            call("src/u.c", "fread$UNIX2003", false),
            RefRecord {
                refkind: "ref".into(),
                ..call("src/u.c", "fread", false)
            },
        ] {
            assert_eq!(
                driver_grant(&facts(vec![r.clone()]), &u),
                DriverGrant::Plain,
                "{r:?}"
            );
        }
        // The file grant wins: such a unit's test program changes in nothing.
        let both = facts(vec![
            call("src/u.c", "fread", false),
            call("src/u.c", "fopen", false),
        ]);
        assert_eq!(driver_grant(&both, &u), DriverGrant::Files);
        assert_eq!(
            driver_grant(&facts(vec![call("src/u.c", "fopen", false)]), &u),
            DriverGrant::Files
        );
        // In the constant's order, each once.
        let many = facts(vec![
            call("src/u.c", "clearerr", false),
            call("src/u.c", "fread", false),
            call("src/u.c", "fread", false),
        ]);
        assert_eq!(stream_read_calls(&many, &u), ["fread", "clearerr"]);
    }

    #[test]
    fn calls_are_named_in_the_harness_order_each_once() {
        let f = facts(vec![
            call("src/u.c", "unlink", false),
            call("src/u.c", "stat", false),
            call("src/u.c", "fopen", false),
            call("src/u.c", "fopen", false),
            call("src/u.c", "malloc", false),
        ]);
        assert_eq!(
            class_calls(&f, &unit(""), "fs"),
            ["fopen", "stat", "unlink"]
        );
        assert!(class_calls(&f, &unit(""), "nope").is_empty());
    }

    #[test]
    fn what_cannot_be_granted_is_refused_in_one_plain_line() {
        let u = unit("");
        // Files, the clock, threads and memory can move.
        let movable = facts(vec![
            call("src/u.c", "fopen", false),
            call("src/u.c", "clock", false),
            call("src/u.c", "pthread_create", false),
            call("src/u.c", "mmap", false),
        ]);
        assert!(cannot_grant(&movable, &u).is_empty());
        assert_eq!(cannot_move_refusal(&movable, &u), None);

        let spawns = facts(vec![
            call("src/u.c", "popen", false),
            call("src/u.c", "system", false),
        ]);
        assert_eq!(
            cannot_move_refusal(&spawns, &u).unwrap(),
            "u-x stays in C for now: its C starts or signals other programs (system, popen), \
             which the harness cannot yet move — nothing else is affected"
        );
        let many = facts(vec![
            call("src/u.c", "getenv", false),
            call("src/u.c", "socket", false),
            call("src/u.c", "dlopen", false),
            call("src/u.c", "syscall", false),
        ]);
        // Reading the environment could be allowed: it is not what stops it.
        assert_eq!(cannot_grant(&many, &u), ["net", "dl", "syscall"]);
        assert_eq!(
            cannot_move_refusal(&many, &u).unwrap(),
            "u-x stays in C for now: its C uses the network (socket), loads code while it runs \
             (dlopen) and makes raw system calls (syscall), which the harness cannot yet move — \
             nothing else is affected"
        );
    }

    /// Setting what happens on a signal with `signal`, and raising one, wait
    /// for the person's yes; the rest of how signals reach a program stays
    /// refused, and the refusal says what can be allowed.
    #[test]
    fn signals_wait_for_the_persons_yes_and_the_rest_is_refused() {
        let handles = facts(vec![
            call("src/u.c", "signal", false),
            call("src/u.c", "raise", false),
            call("src/u.c", "backtrace", false),
        ]);
        let u = unit("");
        assert!(cannot_grant(&handles, &u).is_empty());
        assert_eq!(
            cannot_move_refusal(&handles, &u).unwrap(),
            "u-x stays in C until you allow what its C does: no test ever sends a signal, and it \
             says what happens when a signal arrives, or raises one (signal, raise). `harness \
             allow u-x signals` shows what that means and what the checks see of it — nothing \
             else is affected"
        );
        assert!(!unit_classes(&handles, &u).contains("signal"));
        let mut yes = unit("");
        yes.say_yes(crate::allowed::Permission::Signals);
        assert_eq!(cannot_move_refusal(&handles, &yes), None);
        assert!(unit_classes(&handles, &yes).contains("signal"));
        let names = |calls: Vec<LibraryCall>| calls.iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(
            names(library_calls(&handles, &yes)),
            ["signal", "raise", "backtrace"]
        );
        assert_eq!(
            names(program_library_calls(&handles, &yes)),
            ["signal", "raise", "backtrace"]
        );
        assert!(program_library_calls(&handles, &u).is_empty());
        // The boundary check handles signals itself.
        let mut guarded = unit("[oracle]\nkind = \"c-abi-differential\"\nboundary = true\n");
        guarded.say_yes(crate::allowed::Permission::Signals);
        assert_eq!(
            cannot_move_refusal(&handles, &guarded).unwrap(),
            "u-x stays in C while its entry in the plan has `boundary = true`: that check \
             handles signals itself, and this piece's C does too (signal, raise). Take the line \
             out to go on — nothing else is affected"
        );
        assert!(!unit_classes(&handles, &guarded).contains("signal"));
        // A piece that only prints its own calls is asked what it always was.
        let prints = facts(vec![call("src/u.c", "backtrace", false)]);
        assert!(library_calls(&prints, &u).is_empty());
        assert_eq!(cannot_move_refusal(&prints, &u), None);

        let masks = facts(vec![
            call("src/u.c", "signal", false),
            call("src/u.c", "sigaction", false),
            call("src/u.c", "alarm", false),
        ]);
        assert_eq!(
            cannot_move_refusal(&masks, &yes).unwrap(),
            "u-x stays in C for now: its C changes how signals reach it (sigaction, alarm; \
             saying what happens when one arrives with signal, and raising one with raise, is \
             all that can be allowed), which the harness cannot yet move — nothing else is \
             affected"
        );
    }

    /// A yes in the plan that nobody said on this computer gives nothing: the
    /// refusal says so, and the Rust of the piece gets no class and no name.
    #[test]
    fn a_yes_that_came_with_the_project_gives_nothing() {
        let handles = facts(vec![call("src/u.c", "signal", false)]);
        let came = unit("allowed = [\"signals\"]\n");
        assert_eq!(
            cannot_move_refusal(&handles, &came).unwrap(),
            "u-x stays in C until you allow what its C does (the plan says this was allowed, but \
             no yes of yours is recorded on this computer): no test ever sends a signal, and it says what \
             happens when a signal arrives, or raises one (signal). `harness allow u-x signals` \
             shows what that means and what the checks see of it — nothing else is affected"
        );
        assert!(!unit_classes(&handles, &came).contains("signal"));
        assert!(library_calls(&handles, &came).is_empty());
        assert!(!CheckedUnder::of(&handles, &came).signals);
        // A piece already in Rust is not said to stay in C, and is refused
        // only over a yes that came from elsewhere: one nobody was ever
        // asked about is changed as it always was.
        let mut accepted = came.clone();
        accepted.status = crate::UnitStatus::Verified;
        let why = cannot_move_refusal(&handles, &accepted).unwrap();
        assert!(
            why.starts_with(
                "u-x's Rust stays in use as it is until you allow what its C does (the"
            ),
            "{why}"
        );
        accepted.allowed.clear();
        assert_eq!(cannot_move_refusal(&handles, &accepted), None);
        let timers = facts(vec![call("src/u.c", "alarm", false)]);
        assert_eq!(cannot_move_refusal(&timers, &accepted), None);
    }

    /// Reading the environment waits for the person's yes; changing it stays
    /// impossible, and its refusal says what is possible.
    #[test]
    fn reading_the_environment_needs_a_yes_and_changing_it_cannot_have_one() {
        let reads = facts(vec![call("src/u.c", "getenv", false)]);
        assert!(cannot_grant(&reads, &unit("")).is_empty());
        assert_eq!(
            cannot_move_refusal_in(&reads, &unit(""), Some("t-x")).unwrap(),
            "u-x stays in C until you allow what its C does: it reads the program's environment \
             (getenv). `harness allow u-x environment --tool t-x` shows what that means and what \
             the checks see of it — nothing else is affected"
        );
        let mut yes = unit("");
        yes.say_yes(crate::allowed::Permission::Environment);
        assert_eq!(cannot_move_refusal(&reads, &yes), None);
        assert!(crate::allowed::holds(
            &reads,
            &yes,
            crate::allowed::Permission::Environment
        ));
        // A yes the C no longer needs gives nothing.
        let none = facts(Vec::new());
        assert!(!crate::allowed::holds(
            &none,
            &yes,
            crate::allowed::Permission::Environment
        ));
        assert!(!sys_module(&none, &yes));

        let sets = facts(vec![
            call("src/u.c", "getenv", false),
            call("src/u.c", "setenv", false),
        ]);
        assert_eq!(cannot_grant(&sets, &yes), ["env"]);
        assert_eq!(
            cannot_move_refusal(&sets, &yes).unwrap(),
            "u-x stays in C for now: its C changes the environment or walks all of it (setenv; \
             reading one variable with getenv is all that can be allowed), which the harness \
             cannot yet move — nothing else is affected"
        );
    }
}
