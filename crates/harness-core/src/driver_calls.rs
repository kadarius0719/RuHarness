//! What a test program (a unit's `driver.c`) may name besides the unit's own
//! symbols: the one list that the test-program question states
//! (harness-llm) and the `driver-shape` check holds the test program's
//! object to (harness-oracle). Both read it here, so a writer is never
//! refused for a name the question did not rule out (the zstd run of
//! 2026-12-21: two whole answers were refused for calling functions of other
//! pieces, which the question had not said were out).
//!
//! The list is closed on purpose (docs/M4-DESIGN.md R1): the same test
//! program is linked with the C and with the Rust, so nothing it can reach
//! may tell it which of the two it is running with, and nothing may make its
//! output depend on anything but the unit. No file, clock, environment,
//! process or system call is on it, and neither is a function of another
//! piece.

use crate::grants::DriverGrant;

/// Names of one kind on the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallGroup {
    /// The kind, as the question says it.
    pub what: &'static str,
    /// The names, as C writes them.
    pub names: &'static [&'static str],
}

/// The C library names every test program may use, by kind. The question
/// lists exactly these, [`DRIVER_MATH`], [`DRIVER_STREAMS`] and `errno`.
pub const DRIVER_CALLS: [CallGroup; 9] = [
    CallGroup {
        what: "printing",
        names: &[
            "printf", "puts", "putchar", "fprintf", "fputs", "fputc", "putc", "fwrite", "vprintf",
            "vfprintf", "fflush",
        ],
    },
    CallGroup {
        what: "text into a buffer",
        names: &["snprintf", "sprintf", "vsnprintf", "vsprintf"],
    },
    CallGroup {
        what: "memory",
        names: &["memcpy", "memmove", "memset", "memcmp", "memchr", "bzero"],
    },
    CallGroup {
        what: "strings",
        names: &[
            "strlen", "strnlen", "strcmp", "strncmp", "strcpy", "strncpy", "strcat", "strncat",
            "strchr", "strrchr", "strstr", "strspn", "strcspn", "strpbrk", "strdup", "strndup",
            "stpcpy", "stpncpy", "strlcpy", "strlcat",
        ],
    },
    CallGroup {
        what: "numbers from text",
        names: &[
            "strtol", "strtoul", "strtoll", "strtoull", "strtod", "strtof", "strtold", "atoi",
            "atol", "atoll", "atof",
        ],
    },
    CallGroup {
        what: "sorting and searching",
        names: &["qsort", "bsearch"],
    },
    CallGroup {
        what: "the heap",
        names: &["malloc", "calloc", "realloc", "free"],
    },
    CallGroup {
        what: "whole numbers",
        names: &["abs", "labs", "llabs", "div", "ldiv", "lldiv"],
    },
    CallGroup {
        what: "characters",
        names: &[
            "isalnum", "isalpha", "isblank", "iscntrl", "isdigit", "isgraph", "islower", "isprint",
            "ispunct", "isspace", "isupper", "isxdigit", "tolower", "toupper",
        ],
    },
];

/// One function of the harness's own that a test program may call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarnessCall {
    /// Its name.
    pub name: &'static str,
    /// Its declaration, which the test program writes itself.
    pub declaration: &'static str,
}

/// The one of [`DRIVER_SIGNAL_CALLS`] a test program must call.
pub const SIGNAL_RECORD: &str = "ruharness_signal_record";

/// What the harness links into the test program of a unit the person allowed
/// to handle signals ([`crate::allowed::Permission::Signals`]), beside a
/// stand-in for C's `signal` and `raise`. No other test program may name
/// them.
pub const DRIVER_SIGNAL_CALLS: [HarnessCall; 3] = [
    HarnessCall {
        name: SIGNAL_RECORD,
        declaration: "const char *ruharness_signal_record(void);",
    },
    HarnessCall {
        name: "ruharness_signal_arrives",
        declaration: "int ruharness_signal_arrives(int number);",
    },
    HarnessCall {
        name: "ruharness_signal_arrives_when_set",
        declaration: "void ruharness_signal_arrives_when_set(int number);",
    },
];

/// The `<math.h>` functions every test program may use, each with its `f`
/// and `l` variants too.
pub const DRIVER_MATH: &[&str] = &[
    "acos",
    "asin",
    "atan",
    "atan2",
    "cos",
    "sin",
    "tan",
    "acosh",
    "asinh",
    "atanh",
    "cosh",
    "sinh",
    "tanh",
    "exp",
    "exp2",
    "expm1",
    "log",
    "log10",
    "log1p",
    "log2",
    "logb",
    "ilogb",
    "pow",
    "sqrt",
    "cbrt",
    "hypot",
    "erf",
    "erfc",
    "tgamma",
    "lgamma",
    "ceil",
    "floor",
    "trunc",
    "round",
    "lround",
    "llround",
    "rint",
    "lrint",
    "llrint",
    "nearbyint",
    "fmod",
    "remainder",
    "remquo",
    "fdim",
    "fmax",
    "fmin",
    "fma",
    "fabs",
    "copysign",
    "nan",
    "nextafter",
    "nexttoward",
    "frexp",
    "ldexp",
    "modf",
    "scalbn",
    "scalbln",
];

/// The streams every test program may name. (`errno` may be named too: it is
/// a macro, and what it leaves in the object is among [`COMPILER_NAMES`].)
pub const DRIVER_STREAMS: [&str; 2] = ["stdout", "stderr"];

/// Accepted by the check, and left out of the question's list: the contract
/// asks the test program to end by returning from `main`, so that what it
/// printed is whole.
pub const DRIVER_ENDS_NOT_TOLD: [&str; 2] = ["exit", "abort"];

/// Names no C source writes, which the compiler or a system header puts in
/// the object for a name of the lists above: macOS's spelling of the
/// streams, `errno`'s and `<ctype.h>`'s helpers, the stack protector, the
/// `memset_pattern*` calls, math helpers, C23's `strto*` aliases. The
/// `_FORTIFY_SOURCE` variant `__<name>_chk` of any listed name is accepted
/// beside them ([`driver_may_name`]).
const COMPILER_NAMES: &[&str] = &[
    "__stdoutp",
    "__stderrp",
    "__bzero",
    "memset_pattern4",
    "memset_pattern8",
    "memset_pattern16",
    "__isoc23_strtol",
    "__isoc23_strtoul",
    "__isoc23_strtoll",
    "__isoc23_strtoull",
    "__error",
    "__errno_location",
    "__maskrune",
    "__tolower",
    "__toupper",
    "_DefaultRuneLocale",
    "__ctype_b_loc",
    "__ctype_tolower_loc",
    "__ctype_toupper_loc",
    "__stack_chk_fail",
    "__stack_chk_guard",
    "__chk_fail",
    "__chkstk_darwin",
    "__sincos_stret",
    "__sincosf_stret",
    "__sincospi_stret",
    "__sincospif_stret",
    "__exp10",
    "__exp10f",
    "__sinpi",
    "__sinpif",
    "__cospi",
    "__cospif",
    "__tanpi",
    "__tanpif",
    "__isnan",
    "__isnanf",
    "__isinf",
    "__isinff",
    "__finite",
    "__finitef",
    "__fpclassify",
    "__fpclassifyf",
    "__signbit",
    "__signbitf",
];

/// What the test program of a unit with the file grant
/// ([`DriverGrant::Files`]: its C opens files) may call besides: open, read,
/// seek in, close, remove and rename files, in its own empty folder, where
/// every run starts and what it leaves is compared. No `stat`, `open`,
/// `mkdir`, `chmod`, `tmpfile`, `stdin` or `fscanf`. In the order the
/// question lists them.
pub const DRIVER_FILE_CALLS: &[&str] = &[
    "fopen", "fclose", "fread", "fgetc", "getc", "fgets", "fseek", "ftell", "rewind", "feof",
    "ferror", "clearerr", "remove", "rename",
];

/// What the test program of a unit with the stream allowance
/// ([`DriverGrant::Streams`]: its C reads a stream it is handed, and it has
/// no file grant) may call besides: make a stream in memory, close it, ask
/// where it stands, and read it with the functions the unit's own C reads
/// with ([`crate::grants::STDIO_STREAM_READ_FNS`]). No `fopen`, `tmpfile`,
/// `fdopen`, `freopen`, `open_memstream`, `fseek`, `rewind` or `stdin`: such
/// a test program reaches no file and no standard input. In the order the
/// question lists them.
pub const DRIVER_STREAM_CALLS: &[&str] = &[
    "fmemopen", "fclose", "ftell", "fread", "fgetc", "getc", "fgets", "ungetc", "feof", "ferror",
    "clearerr",
];

/// Whether a test program under `grant` may leave `name` undefined in its
/// object (a name as C sees it: Mach-O's extra leading underscore already
/// off). The unit's own symbols are the caller's to know; every other name,
/// a function of another piece included, is refused.
pub fn driver_may_name(name: &str, grant: DriverGrant) -> bool {
    let granted: &[&str] = match grant {
        DriverGrant::Plain => &[],
        DriverGrant::Files => DRIVER_FILE_CALLS,
        DriverGrant::Streams => DRIVER_STREAM_CALLS,
    };
    let listed = |n: &str, more: &[&str]| {
        DRIVER_CALLS.iter().any(|g| g.names.contains(&n))
            || DRIVER_STREAMS.contains(&n)
            || DRIVER_ENDS_NOT_TOLD.contains(&n)
            || COMPILER_NAMES.contains(&n)
            || more.contains(&n)
            || DRIVER_MATH.contains(&n)
            || n.strip_suffix(['f', 'l'])
                .is_some_and(|base| DRIVER_MATH.contains(&base))
    };
    listed(name, granted)
        || name
            .strip_prefix("__")
            .and_then(|n| n.strip_suffix("_chk"))
            .is_some_and(|n| listed(n, granted))
}

/// The list as the question states it: one line a kind, each name once.
pub fn driver_calls_words() -> String {
    let mut out = String::new();
    for group in &DRIVER_CALLS {
        out.push_str(&format!("  - {}: {}\n", group.what, group.names.join(", ")));
    }
    out.push_str(&format!(
        "  - mathematics (each also with an f or an l at its end): {}\n",
        DRIVER_MATH.join(", ")
    ));
    out.push_str(&format!(
        "  - variables: {}, errno",
        DRIVER_STREAMS.join(", ")
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_covers_variants_and_fortify_but_not_capabilities() {
        let plain = |n: &str| driver_may_name(n, DriverGrant::Plain);
        for ok in [
            "printf",
            "__sprintf_chk",
            "__memcpy_chk",
            "sqrt",
            "sqrtf",
            "sqrtl",
            "__stack_chk_fail",
            "__stdoutp",
            "_DefaultRuneLocale",
            "memset_pattern16",
            "exit",
        ] {
            assert!(plain(ok), "{ok}");
        }
        for bad in [
            "fopen",
            "open",
            "getenv",
            "time",
            "clock_gettime",
            "dlsym",
            "syscall",
            "system",
            "rand",
            "__stdinp",
            "stdin",
            "__open_chk",
            "__readlink_chk",
            "fread",
            "fscanf",
            "pthread_create",
            "pthread_join",
            "sleep",
            "usleep",
            "nanosleep",
            "sched_yield",
            "setvbuf",
            "freopen",
            "dup2",
            "__atomic_load",
        ] {
            assert!(!plain(bad), "{bad}");
        }
        for f in DRIVER_FILE_CALLS {
            assert!(!plain(f) && driver_may_name(f, DriverGrant::Files), "{f}");
        }
        for f in DRIVER_STREAM_CALLS {
            assert!(!plain(f) && driver_may_name(f, DriverGrant::Streams), "{f}");
        }
        assert!(!driver_may_name("fopen", DriverGrant::Streams));
        assert!(!driver_may_name("fmemopen", DriverGrant::Files));
    }

    /// The words and the rule are the same list: every name the words give
    /// passes the rule, and every name the rule takes is given, but for the
    /// two that end a program and the compiler's own.
    #[test]
    fn the_words_list_exactly_what_the_rule_accepts() {
        let words = driver_calls_words();
        let told: Vec<&str> = words
            .lines()
            .flat_map(|l| {
                l.split_once(": ")
                    .expect("a kind and its names")
                    .1
                    .split(", ")
            })
            .collect();
        for name in told.iter().filter(|n| **n != "errno") {
            assert!(driver_may_name(name, DriverGrant::Plain), "{name}");
        }
        let mut unique = told.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), told.len(), "each name once");
        let rule = DRIVER_CALLS
            .iter()
            .flat_map(|g| g.names)
            .chain(DRIVER_MATH)
            .chain(&DRIVER_STREAMS);
        for name in rule {
            assert!(told.contains(name), "{name} is accepted and not told");
        }
        for name in DRIVER_ENDS_NOT_TOLD.iter().chain(COMPILER_NAMES) {
            assert!(!told.contains(name), "{name}");
        }
    }
}
