//! The `driver-shape` gate (docs/M4-DESIGN.md §R1): a differential driver
//! runs on BOTH sides of the oracle, so it must not be able to tell them
//! apart. Run by every `verify` (human drivers included) right after the
//! symbol-set check, and by `validate_driver`; a failure ends the run
//! before any driver is linked.
//!
//! Two halves:
//! - **object check** — the driver compiled ALONE to an object (`cc -c`,
//!   the same flags as its real builds) must define exactly `{main}` as
//!   external symbols; everything it leaves undefined must be a unit symbol
//!   or on [`DRIVER_LIBC_ALLOWLIST`] (no file, env, time, dl, process or
//!   syscall function is reachable) — or, for a unit with the file grant, on
//!   [`DRIVER_FILE_ALLOWLIST`] (a few stdio file functions, used in the run's
//!   own empty folder), or, for a unit handed a stream without the file
//!   grant, on [`DRIVER_STREAM_ALLOWLIST`] (streams made in memory, which
//!   such a test program must make); and it may carry no weak reference or
//!   definition (a weak ref to a Rust-runtime symbol is the classic
//!   "which side am I on?" probe);
//! - **source lint** — [`harness_scan::lint_driver`] with the unit's symbols
//!   and the paths/basenames of the unit's include-closure headers.

use crate::objsyms;
use crate::projectmap::MAX_OBJECT_BYTES;
use harness_core::error::Error;
use harness_core::grants::DriverGrant;
use harness_core::verdict::Check;
use std::collections::BTreeSet;
use std::path::Path;

/// Name of the check in verdicts and validation records.
pub(crate) const CHECK_NAME: &str = "driver-shape";

/// How many violations a failure detail lists.
const DETAIL_LIMIT: usize = 12;

/// The C library surface a driver object may leave undefined (names as C
/// sees them — the extra leading underscore of Mach-O is stripped first).
pub(crate) struct LibcAllowlist {
    /// Names allowed verbatim.
    pub exact: &'static [&'static str],
    /// libm functions, each allowed with its `f` and `l` variants too.
    pub libm: &'static [&'static str],
}

/// The ONE list of what a driver may call besides the unit's own symbols.
/// A driver prints to stdout/stderr, computes, allocates — nothing else:
///
/// - the stdout/stderr printing family (there is no `fopen`, and `stdin` is
///   not listed, so the only reachable streams are stdout and stderr);
/// - pure memory/string/conversion functions, `qsort`/`bsearch`,
///   `malloc`/`calloc`/`realloc`/`free`, the `abs`/`div` families,
///   `exit`/`abort`;
/// - libm with its `f`/`l` variants, the errno accessor, `<ctype.h>` support;
/// - compiler-emitted helpers: stack protector, `__chkstk_darwin`,
///   `memset_pattern*`, `bzero`, macOS `__sincos_stret`-style math, glibc's
///   classification helpers and C23 `strto*` aliases.
///
/// Additionally the `_FORTIFY_SOURCE` variant `__<name>_chk` of any listed
/// name is allowed (the compiler rewrites `sprintf` to `__sprintf_chk`, …).
pub(crate) const DRIVER_LIBC_ALLOWLIST: LibcAllowlist = LibcAllowlist {
    exact: &[
        // stdout / stderr printing
        "printf",
        "puts",
        "putchar",
        "fputs",
        "fputc",
        "putc",
        "fwrite",
        "fflush",
        "fprintf",
        "snprintf",
        "sprintf",
        "vprintf",
        "vfprintf",
        "vsnprintf",
        "vsprintf",
        "__stdoutp",
        "__stderrp",
        "stdout",
        "stderr",
        // pure memory / string / conversion
        "memcpy",
        "memmove",
        "memset",
        "memcmp",
        "memchr",
        "bzero",
        "__bzero",
        "memset_pattern4",
        "memset_pattern8",
        "memset_pattern16",
        "strlen",
        "strnlen",
        "strcmp",
        "strncmp",
        "strcpy",
        "strncpy",
        "strcat",
        "strncat",
        "strchr",
        "strrchr",
        "strstr",
        "strspn",
        "strcspn",
        "strpbrk",
        "strdup",
        "strndup",
        "stpcpy",
        "stpncpy",
        "strlcpy",
        "strlcat",
        "strtol",
        "strtoul",
        "strtoll",
        "strtoull",
        "strtod",
        "strtof",
        "strtold",
        "__isoc23_strtol",
        "__isoc23_strtoul",
        "__isoc23_strtoll",
        "__isoc23_strtoull",
        "atoi",
        "atol",
        "atoll",
        "atof",
        "qsort",
        "bsearch",
        // heap
        "malloc",
        "calloc",
        "realloc",
        "free",
        // integer helpers, termination
        "abs",
        "labs",
        "llabs",
        "div",
        "ldiv",
        "lldiv",
        "exit",
        "abort",
        // errno
        "__error",
        "__errno_location",
        // <ctype.h>
        "__maskrune",
        "__tolower",
        "__toupper",
        "_DefaultRuneLocale",
        "__ctype_b_loc",
        "__ctype_tolower_loc",
        "__ctype_toupper_loc",
        "isalnum",
        "isalpha",
        "isblank",
        "iscntrl",
        "isdigit",
        "isgraph",
        "islower",
        "isprint",
        "ispunct",
        "isspace",
        "isupper",
        "isxdigit",
        "tolower",
        "toupper",
        // compiler-emitted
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
    ],
    libm: &[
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
    ],
};

/// What the test program of a unit with the file grant
/// ([`harness_core::grants::file_grant`]: its C opens files) may call
/// besides [`DRIVER_LIBC_ALLOWLIST`]: open, read, seek in, close, remove and
/// rename files — in its own empty folder, where every run starts and what
/// it leaves is compared. No `stat`, `open`, `mkdir`, `chmod`, `tmpfile`,
/// `stdin` or `fscanf`.
pub(crate) const DRIVER_FILE_ALLOWLIST: LibcAllowlist = LibcAllowlist {
    exact: &[
        "fopen", "fclose", "fread", "fseek", "ftell", "rewind", "fgetc", "getc", "fgets", "feof",
        "ferror", "clearerr", "remove", "rename",
    ],
    libm: &[],
};

/// What the test program of a unit with the stream allowance
/// ([`DriverGrant::Streams`]: its C reads a stream it is handed, and it has
/// no file grant) may call besides [`DRIVER_LIBC_ALLOWLIST`]: make a stream
/// in memory, close it, ask where it stands, and read it with the
/// functions the unit's own C reads with
/// ([`harness_core::grants::STDIO_STREAM_READ_FNS`]). No `fopen`,
/// `tmpfile`, `fdopen`, `freopen`, `open_memstream`, `fseek`, `rewind` or
/// `stdin`: such a test program reaches no file and no standard input.
pub(crate) const DRIVER_STREAM_ALLOWLIST: LibcAllowlist = LibcAllowlist {
    exact: &[
        "fmemopen", "fclose", "ftell", "fread", "fgetc", "getc", "fgets", "ungetc", "feof",
        "ferror", "clearerr",
    ],
    libm: &[],
};

/// The one function a stream-allowance test program must call: it makes
/// the streams the unit reads.
const STREAM_MAKER: &str = "fmemopen";

/// The `driver-shape` refusal of a stream-allowance test program that never
/// makes a stream ([`STREAM_MAKER`] not among its object's undefined
/// symbols): one that hands the unit `stdout` or a null pointer checks
/// nothing of its reading.
pub(crate) const NO_STREAM_MADE: &str = "the unit reads a stream it is handed, and this test \
                                         program never makes one: it must make its input \
                                         streams in memory with fmemopen";

impl LibcAllowlist {
    /// True when the (normalized) undefined name `name` may be referenced.
    pub(crate) fn allows(&self, name: &str) -> bool {
        let listed = |n: &str| {
            self.exact.contains(&n)
                || self.libm.contains(&n)
                || n.strip_suffix(['f', 'l'])
                    .is_some_and(|base| self.libm.contains(&base))
        };
        listed(name)
            || name
                .strip_prefix("__")
                .and_then(|n| n.strip_suffix("_chk"))
                .is_some_and(listed)
    }
}

/// The external symbols of a driver object, read from its own symbol table
/// ([`objsyms::external`]: no `nm` line to parse, so an `asm` label cannot
/// forge one), names as C sees them (Mach-O's leading `_` dropped; a libc
/// name with a `$` suffix, `realpath$DARWIN_EXTSN`, by its base).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ObjectSymbols {
    /// Defined external symbols (common ones too).
    pub defined: BTreeSet<String>,
    /// Undefined symbols.
    pub undefined: BTreeSet<String>,
    /// Weak symbols (references or definitions).
    pub weak: BTreeSet<String>,
    /// Names that are not shaped like a C identifier (an `asm` label can
    /// name a symbol with any text), shown escaped; refused by
    /// [`object_violations`].
    pub odd: BTreeSet<String>,
    /// The object's size when it is larger than the harness reads
    /// ([`MAX_OBJECT_BYTES`]): nothing else was read, and
    /// [`object_violations`] refuses it.
    pub too_large: Option<u64>,
}

/// Read the driver object `obj`'s external symbols — never one larger than
/// [`MAX_OBJECT_BYTES`] (a driver with a large initialized array; the map
/// caps its objects alike), which is reported in
/// [`ObjectSymbols::too_large`] instead. `nm` stays a required tool for the
/// staticlib checks (`symbol-set`, `capabilities`), which read the Rust
/// archive member by member, constructor sections included — `objsyms`
/// does not report section names yet (docs/PROJECT-MAP-DESIGN.md §3.7, "The
/// symbol readers").
pub(crate) fn object_symbols(obj: &Path) -> Result<ObjectSymbols, Error> {
    let size = std::fs::symlink_metadata(obj)
        .map_err(|e| Error::io(obj, e))?
        .len();
    if size > MAX_OBJECT_BYTES {
        return Ok(ObjectSymbols {
            too_large: Some(size),
            ..ObjectSymbols::default()
        });
    }
    let bytes = harness_core::ledger::read_regular(obj, MAX_OBJECT_BYTES)?;
    let read = objsyms::external(&bytes).map_err(|why| {
        Error::Invariant(format!(
            "the driver object {} could not be read: {why}",
            obj.display()
        ))
    })?;
    Ok(symbols_of(&read))
}

/// [`ObjectSymbols`] from an object's external symbols.
fn symbols_of(read: &objsyms::External) -> ObjectSymbols {
    let mut syms = ObjectSymbols::default();
    let name_of = |raw: &str, syms: &mut ObjectSymbols| -> Option<String> {
        if !objsyms::identifier_shaped(raw) {
            syms.odd.insert(raw.escape_debug().to_string());
            return None;
        }
        Some(objsyms::dollar_base(raw).unwrap_or(raw).to_string())
    };
    for d in &read.defines {
        if let Some(name) = name_of(&d.name, &mut syms) {
            if d.weak {
                syms.weak.insert(name.clone());
            }
            syms.defined.insert(name);
        }
    }
    // An absolute or indirect symbol (`_absval = 42`) is a definition too.
    for raw in &read.other {
        if let Some(name) = name_of(raw, &mut syms) {
            syms.defined.insert(name);
        }
    }
    for n in &read.needs {
        if let Some(name) = name_of(&n.name, &mut syms) {
            if n.weak {
                syms.weak.insert(name.clone());
            }
            syms.undefined.insert(name);
        }
    }
    syms
}

/// A name the object references, as the C source writes it: macOS's C
/// library spells the standard streams `__stdinp`, `__stdoutp` and
/// `__stderrp` in an object, where the program wrote `stdin`, `stdout` and
/// `stderr` (the zstd run, 2026-12-19: a refusal named `__stdinp`).
fn as_c_writes(name: &str) -> &str {
    match name {
        "__stdinp" => "stdin",
        "__stdoutp" => "stdout",
        "__stderrp" => "stderr",
        other => other,
    }
}

/// The object half of the gate: violations of the `{main}`-only export
/// rule, the undefined-symbol allowlist and the no-weak rule. With
/// [`DriverGrant::Files`] (the unit's C opens files) the test program may
/// call [`DRIVER_FILE_ALLOWLIST`] too; with [`DriverGrant::Streams`] (its C
/// reads a stream it is handed) it may call [`DRIVER_STREAM_ALLOWLIST`] and
/// must call `fmemopen` ([`NO_STREAM_MADE`]); with [`DriverGrant::Plain`]
/// every result is what it always was. `unit_symbols` is everything the
/// unit exports as the link names it ([`harness_core::Unit::link_exports`]):
/// its functions and its exported variables, which the test program may use
/// as the program's own code does.
pub(crate) fn object_violations(
    syms: &ObjectSymbols,
    unit_symbols: &[String],
    grant: DriverGrant,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(size) = syms.too_large {
        out.push(format!(
            "the driver object is {} MiB, larger than the {} MiB the harness reads (a large \
             initialized array?): keep the driver's data small",
            size.div_ceil(1 << 20),
            MAX_OBJECT_BYTES >> 20
        ));
        return out;
    }
    if !syms.odd.is_empty() {
        let odd: Vec<&str> = syms.odd.iter().map(String::as_str).collect();
        out.push(format!(
            "the driver object names symbols that are not C identifiers (an asm label?): {}",
            odd.join(", ")
        ));
    }
    let main: BTreeSet<String> = std::iter::once("main".to_string()).collect();
    if syms.defined != main {
        let extra: Vec<&str> = syms
            .defined
            .iter()
            .filter(|n| *n != "main")
            .map(String::as_str)
            .collect();
        if !syms.defined.contains("main") {
            out.push("the driver object must define `main`".to_string());
        }
        if !extra.is_empty() {
            out.push(format!(
                "the driver object may define only `main` externally, found: {} \
                 (make helpers and globals `static`)",
                extra.join(", ")
            ));
        }
    }
    let not_allowed: Vec<&str> = syms
        .undefined
        .iter()
        .filter(|n| {
            let allowed = unit_symbols.contains(n)
                || DRIVER_LIBC_ALLOWLIST.allows(n)
                || match grant {
                    DriverGrant::Plain => false,
                    DriverGrant::Files => DRIVER_FILE_ALLOWLIST.allows(n),
                    DriverGrant::Streams => DRIVER_STREAM_ALLOWLIST.allows(n),
                };
            !allowed
        })
        .map(|n| as_c_writes(n))
        .fold(Vec::new(), |mut names, n| {
            if !names.contains(&n) {
                names.push(n);
            }
            names
        });
    if !not_allowed.is_empty() {
        out.push(format!(
            "the driver references functions outside the unit and the driver libc allowlist: {}",
            not_allowed.join(", ")
        ));
    }
    if grant == DriverGrant::Streams && !syms.undefined.contains(STREAM_MAKER) {
        out.push(NO_STREAM_MADE.to_string());
    }
    if !syms.weak.is_empty() {
        let weak: Vec<&str> = syms.weak.iter().map(String::as_str).collect();
        out.push(format!(
            "weak symbols are not allowed in a driver: {}",
            weak.join(", ")
        ));
    }
    out
}

/// Fold object + lint violations into the `driver-shape` check.
pub(crate) fn shape_check(object: Vec<String>, lint: Vec<String>) -> Check {
    let mut all = object;
    all.extend(lint);
    if all.is_empty() {
        return Check {
            name: CHECK_NAME.into(),
            passed: true,
            detail: "driver object defines only main, references only the unit and allowlisted \
                     libc; source lint clean"
                .into(),
        };
    }
    let total = all.len();
    let mut detail = all
        .into_iter()
        .take(DETAIL_LIMIT)
        .collect::<Vec<_>>()
        .join("; ");
    if total > DETAIL_LIMIT {
        detail.push_str(&format!(" (+{} more)", total - DETAIL_LIMIT));
    }
    Check {
        name: CHECK_NAME.into(),
        passed: false,
        detail,
    }
}

/// A failed `driver-shape` check for a driver that does not even compile
/// on its own (in `verify`; `validate_driver` reports that as
/// `driver-build`).
pub(crate) fn not_compiled(stderr: &str) -> Check {
    Check {
        name: CHECK_NAME.into(),
        passed: false,
        detail: format!("the driver does not compile on its own: {stderr}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn allowlist_covers_variants_and_fortify_but_not_capabilities() {
        let a = &DRIVER_LIBC_ALLOWLIST;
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
        ] {
            assert!(a.allows(ok), "{ok}");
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
        ] {
            assert!(!a.allows(bad), "{bad}");
        }
    }

    /// A test program may use the unit's exported variables as the
    /// program's own code does (the cmark run of 2026-12-08): a driver that
    /// reads one and takes its address passes the object rules when the
    /// variable is among the unit's exports, and is refused when it is not.
    #[test]
    fn a_driver_reading_the_units_variable_passes() {
        let tmp = crate::testutil::TempDir::new("shape-variable");
        let src = tmp.path().join("drv.c");
        std::fs::write(
            &src,
            "#include <stdio.h>\nextern unsigned char unit_buf[1];\nint unit_f(int);\n\
             int main(void) {\n  unsigned char *p = unit_buf;\n\
             printf(\"%d %d %d\\n\", unit_f(1), unit_buf[0], p == unit_buf);\n  return 0;\n}\n",
        )
        .expect("write");
        let obj = tmp.path().join("drv.o");
        let status = std::process::Command::new("cc")
            .args(["-c", "-O0", "-o"])
            .arg(&obj)
            .arg(&src)
            .status()
            .expect("cc runs");
        assert!(status.success(), "compiles");
        let syms = object_symbols(&obj).expect("reads");
        assert!(syms.undefined.contains("unit_buf"), "{syms:?}");
        let exports = vec!["unit_f".to_string(), "unit_buf".to_string()];
        assert_eq!(
            object_violations(&syms, &exports, DriverGrant::Plain),
            Vec::<String>::new()
        );
        let functions_only = vec!["unit_f".to_string()];
        let refused = object_violations(&syms, &functions_only, DriverGrant::Plain);
        assert!(
            refused.len() == 1 && refused[0].ends_with(": unit_buf"),
            "{refused:?}"
        );
    }

    /// The test-program contract's one exception to its `static` rule: a
    /// symbol of the unit's contract that none of its headers declares (seen:
    /// cJSON's `cJSON_Duplicate_rec`) is declared in the test program
    /// itself, a plain declaration without `static`. Both halves of the gate
    /// accept it; a definition of such a symbol, or a plain declaration of a
    /// name outside the contract that the program uses, is refused as
    /// before.
    #[test]
    fn a_plain_declaration_of_a_contract_symbol_passes_and_nothing_more() {
        let tmp = crate::testutil::TempDir::new("shape-declaration");
        let unit = vec!["unit_f".to_string(), "unit_rec".to_string()];
        let gate = |name: &str, text: &str| -> (Vec<String>, Vec<String>) {
            let src = tmp.path().join(format!("{name}.c"));
            std::fs::write(&src, text).expect("write");
            let obj = tmp.path().join(format!("{name}.o"));
            let status = std::process::Command::new("cc")
                .args(["-c", "-O0", "-Werror=implicit-function-declaration", "-o"])
                .arg(&obj)
                .arg(&src)
                .status()
                .expect("cc runs");
            assert!(status.success(), "{name} compiles");
            let syms = object_symbols(&obj).expect("reads");
            (
                object_violations(&syms, &unit, DriverGrant::Plain),
                harness_scan::lint_driver(text.as_bytes(), &unit, &[]),
            )
        };

        // Declared in the test program, called: accepted by both halves.
        let (object, lint) = gate(
            "declared",
            "#include <stdio.h>\nint unit_f(int);\nint unit_rec(const int *item, int depth);\n\
             int main(void) {\n  int x = 3;\n\
             printf(\"%d %d\\n\", unit_f(1), unit_rec(&x, 0));\n  return 0;\n}\n",
        );
        assert_eq!(object, Vec::<String>::new());
        assert_eq!(lint, Vec::<String>::new());

        // Defined in the test program instead: refused by both halves.
        let (object, lint) = gate(
            "defined",
            "#include <stdio.h>\nint unit_f(int);\n\
             int unit_rec(const int *item, int depth) { return *item + depth; }\n\
             int main(void) {\n  int x = 3;\n\
             printf(\"%d %d\\n\", unit_f(1), unit_rec(&x, 0));\n  return 0;\n}\n",
        );
        assert!(
            object.len() == 1 && object[0].contains("may define only `main` externally"),
            "{object:?}"
        );
        assert!(
            lint.iter()
                .any(|v| v.contains("unit symbol `unit_rec` may only be called or prototyped")),
            "{lint:?}"
        );

        // A plain declaration of a name outside the contract, called:
        // refused as a function outside the unit.
        let (object, _) = gate(
            "other",
            "#include <stdio.h>\nint unit_f(int);\nint helper(int);\n\
             int main(void) { printf(\"%d\\n\", unit_f(1) + helper(2)); return 0; }\n",
        );
        assert!(
            object.len() == 1
                && object[0].ends_with("outside the unit and the driver libc allowlist: helper"),
            "{object:?}"
        );
    }

    /// The driver object's symbols come from its own table: an `asm` label
    /// that names a symbol with any text (here a space and a quote, which
    /// an `nm` line would split) is refused by the object rules; a libc
    /// name with a `$` suffix counts by its base; weak references and
    /// definitions are seen.
    #[test]
    fn the_object_is_read_without_nm_and_odd_names_are_refused() {
        let tmp = crate::testutil::TempDir::new("shape-objsyms");
        let compile = |name: &str, text: &str| -> PathBuf {
            let src = tmp.path().join(format!("{name}.c"));
            std::fs::write(&src, text).expect("write");
            let obj = tmp.path().join(format!("{name}.o"));
            let status = std::process::Command::new("cc")
                .args(["-c", "-O2", "-o"])
                .arg(&obj)
                .arg(&src)
                .status()
                .expect("cc runs");
            assert!(status.success(), "{name} compiles");
            obj
        };
        let unit = vec!["unit_f".to_string()];
        let clean = compile(
            "clean",
            "#include <stdio.h>\nint unit_f(int);\n\
             int main(void) { printf(\"%d\\n\", unit_f(1)); return 0; }\n",
        );
        let syms = object_symbols(&clean).expect("reads");
        assert!(syms.defined.contains("main"), "{syms:?}");
        assert!(syms.undefined.contains("unit_f"), "{syms:?}");
        assert!(syms.odd.is_empty(), "{syms:?}");
        assert!(
            object_violations(&syms, &unit, DriverGrant::Plain).is_empty(),
            "{syms:?}"
        );

        // An asm-forged name: `fopen` called under a label an nm line
        // would read as two harmless tokens.
        let forged = compile(
            "forged",
            "int unit_f(int);\n\
             extern void *sneaky(const char *, const char *) __asm__(\"x printf\");\n\
             int main(void) { sneaky(\"/etc/passwd\", \"r\"); return unit_f(1); }\n",
        );
        let syms = object_symbols(&forged).expect("reads");
        assert!(!syms.odd.is_empty(), "{syms:?}");
        assert!(!syms.undefined.contains("printf"), "{syms:?}");
        let v = object_violations(&syms, &unit, DriverGrant::Plain);
        assert!(v.iter().any(|v| v.contains("not C identifiers")), "{v:?}");
        assert!(!shape_check(v, Vec::new()).passed);

        // Weak references count.
        let weak = compile(
            "weak",
            "int unit_f(int);\nextern int rust_probe(void) __attribute__((weak));\n\
             int main(void) { return rust_probe ? rust_probe() : unit_f(1); }\n",
        );
        let syms = object_symbols(&weak).expect("reads");
        assert!(syms.weak.contains("rust_probe"), "{syms:?}");

        // An absolute symbol (`nm -gU` lists `A _absval`) is a second
        // definition, as the `nm` reading refused it.
        let absolute = compile(
            "absolute",
            "int unit_f(int);\n\
             #ifdef __APPLE__\n__asm__(\".globl _absval\\n_absval = 42\");\n\
             #else\n__asm__(\".globl absval\\nabsval = 42\");\n#endif\n\
             int main(void) { return unit_f(1); }\n",
        );
        let syms = object_symbols(&absolute).expect("reads");
        assert!(syms.defined.contains("absval"), "{syms:?}");
        let v = object_violations(&syms, &unit, DriverGrant::Plain);
        assert!(v.iter().any(|v| v.contains("absval")), "{v:?}");

        // An object over the cap is refused unread.
        let big = tmp.path().join("big.o");
        std::fs::File::create(&big)
            .and_then(|f| f.set_len(MAX_OBJECT_BYTES + 1))
            .expect("sparse object");
        let syms = object_symbols(&big).expect("sized");
        assert_eq!(syms.too_large, Some(MAX_OBJECT_BYTES + 1));
        let v = object_violations(&syms, &unit, DriverGrant::Plain);
        assert!(
            v.len() == 1 && v[0].contains("larger than the 64 MiB"),
            "{v:?}"
        );
    }

    #[test]
    fn a_dollar_suffix_counts_by_its_base() {
        let read = objsyms::External {
            defines: vec![objsyms::Definition {
                name: "main".into(),
                kind: objsyms::Kind::Function,
                weak: false,
            }],
            needs: vec![
                objsyms::Need {
                    name: "realpath$DARWIN_EXTSN".into(),
                    weak: false,
                },
                objsyms::Need {
                    name: "printf".into(),
                    weak: false,
                },
            ],
            other: Vec::new(),
        };
        let syms = symbols_of(&read);
        assert!(syms.undefined.contains("realpath"), "{syms:?}");
        assert!(syms.odd.is_empty());
    }

    #[test]
    fn object_rules() {
        let unit = vec!["unit_f".to_string()];
        let clean = ObjectSymbols {
            defined: set(&["main"]),
            undefined: set(&["printf", "unit_f", "__stack_chk_guard"]),
            weak: BTreeSet::new(),
            odd: BTreeSet::new(),
            too_large: None,
        };
        assert!(object_violations(&clean, &unit, DriverGrant::Plain).is_empty());

        let bad = ObjectSymbols {
            defined: set(&["main", "helper", "table"]),
            undefined: set(&["printf", "fopen", "getenv"]),
            weak: set(&["rust_eh_personality"]),
            odd: BTreeSet::new(),
            too_large: None,
        };
        let v = object_violations(&bad, &unit, DriverGrant::Plain);
        assert_eq!(v.len(), 3, "{v:?}");
        assert!(v[0].contains("helper, table"), "{v:?}");
        assert!(v[1].contains("fopen, getenv"), "{v:?}");
        assert!(v[2].contains("rust_eh_personality"), "{v:?}");

        let no_main = ObjectSymbols {
            defined: BTreeSet::new(),
            ..clean
        };
        assert!(object_violations(&no_main, &unit, DriverGrant::Plain)[0]
            .contains("must define `main`"));
    }

    /// The file functions are allowed only to the test program of a unit
    /// with the file grant, their `_chk` forms too; nothing else is widened.
    #[test]
    fn the_file_functions_are_for_a_file_unit_only() {
        let unit = vec!["unit_f".to_string()];
        let files = [
            "fopen", "fclose", "fread", "fseek", "ftell", "rewind", "fgetc", "getc", "fgets",
            "feof", "ferror", "clearerr", "remove", "rename",
        ];
        let syms = |names: &[&str]| ObjectSymbols {
            defined: set(&["main"]),
            undefined: set(names),
            weak: BTreeSet::new(),
            odd: BTreeSet::new(),
            too_large: None,
        };
        let all = syms(&files);
        assert!(object_violations(&all, &unit, DriverGrant::Files).is_empty());
        let refused = object_violations(&all, &unit, DriverGrant::Plain);
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].starts_with(
                "the driver references functions outside the unit and the driver libc \
                 allowlist: clearerr, fclose, feof"
            ),
            "{refused:?}"
        );
        for chk in ["__fread_chk", "__fgets_chk"] {
            assert!(object_violations(&syms(&[chk]), &unit, DriverGrant::Files).is_empty());
            assert!(!object_violations(&syms(&[chk]), &unit, DriverGrant::Plain).is_empty());
        }
        for never in [
            "stat", "open", "mkdir", "chmod", "tmpfile", "stdin", "__stdinp", "fscanf", "opendir",
            "unlink", "getenv", "fopenf",
        ] {
            let v = object_violations(&syms(&[never]), &unit, DriverGrant::Files);
            assert_eq!(v.len(), 1, "{never}: {v:?}");
            assert!(v[0].ends_with(as_c_writes(never)), "{v:?}");
        }
    }

    /// A unit handed a stream without the file grant: its test program may
    /// make streams in memory and read them, nothing more, and must make
    /// one; a plain unit's and a file unit's rules are what they were.
    #[test]
    fn a_stream_units_test_program_makes_its_streams_in_memory() {
        let unit = vec!["unit_f".to_string()];
        let syms = |names: &[&str]| ObjectSymbols {
            defined: set(&["main"]),
            undefined: set(names),
            weak: BTreeSet::new(),
            odd: BTreeSet::new(),
            too_large: None,
        };
        let allowed = [
            "fmemopen", "fclose", "ftell", "fread", "fgetc", "getc", "fgets", "ungetc", "feof",
            "ferror", "clearerr", "printf", "unit_f",
        ];
        assert!(object_violations(&syms(&allowed), &unit, DriverGrant::Streams).is_empty());
        // The reading functions are harness-core's one list, nothing more.
        let reading: Vec<&str> = ["fmemopen", "fclose", "ftell"]
            .into_iter()
            .chain(harness_core::grants::STDIO_STREAM_READ_FNS)
            .collect();
        assert_eq!(DRIVER_STREAM_ALLOWLIST.exact, reading.as_slice());
        for chk in ["__fread_chk", "__fgets_chk"] {
            assert!(
                object_violations(&syms(&["fmemopen", chk]), &unit, DriverGrant::Streams)
                    .is_empty()
            );
        }
        // Still refused: a file, standard input, moving within a stream.
        for never in [
            "fopen",
            "tmpfile",
            "fdopen",
            "freopen",
            "open_memstream",
            "fseek",
            "rewind",
            "stdin",
            "__stdinp",
            "remove",
        ] {
            let v = object_violations(&syms(&["fmemopen", never]), &unit, DriverGrant::Streams);
            assert_eq!(v.len(), 1, "{never}: {v:?}");
            assert!(
                v[0].ends_with(&format!("allowlist: {}", as_c_writes(never))),
                "{v:?}"
            );
        }
        // Without the allowance fmemopen is refused, as before.
        for grant in [DriverGrant::Plain, DriverGrant::Files] {
            let v = object_violations(&syms(&["fmemopen", "unit_f"]), &unit, grant);
            assert_eq!(
                v,
                [
                    "the driver references functions outside the unit and the driver libc \
                  allowlist: fmemopen"
                ],
                "{grant:?}"
            );
        }
        // A plain unit's test program is not asked to make a stream.
        assert!(object_violations(&syms(&["printf"]), &unit, DriverGrant::Plain).is_empty());
        // With the allowance, one that never makes a stream (it hands the
        // unit stdout) is refused in one plain sentence, which reaches the
        // check's detail.
        let v = object_violations(
            &syms(&["unit_f", "__stdoutp", "fread", "printf"]),
            &unit,
            DriverGrant::Streams,
        );
        assert_eq!(v, [NO_STREAM_MADE], "{v:?}");
        assert_eq!(
            NO_STREAM_MADE,
            "the unit reads a stream it is handed, and this test program never makes one: it \
             must make its input streams in memory with fmemopen"
        );
        let check = shape_check(v, Vec::new());
        assert!(!check.passed);
        assert_eq!(check.detail, NO_STREAM_MADE);
    }

    /// zstd (2026-12-19): a test program that read standard input was
    /// refused naming `__stdinp`, the object's spelling on macOS. The
    /// refusal names the streams as C writes them, each once.
    #[test]
    fn the_standard_streams_are_named_as_c_writes_them() {
        let unit = vec!["unit_f".to_string()];
        let syms = ObjectSymbols {
            defined: set(&["main"]),
            undefined: set(&["unit_f", "__stdinp", "stdin", "fscanf", "__stdoutp"]),
            weak: BTreeSet::new(),
            odd: BTreeSet::new(),
            too_large: None,
        };
        let v = object_violations(&syms, &unit, DriverGrant::Plain);
        assert_eq!(
            v,
            [
                "the driver references functions outside the unit and the driver libc \
                 allowlist: stdin, fscanf"
            ],
            "{v:?}"
        );
        assert_eq!(as_c_writes("__stderrp"), "stderr");
        assert_eq!(as_c_writes("__stdoutp"), "stdout");
        assert_eq!(as_c_writes("printf"), "printf");
    }

    #[test]
    fn check_detail_is_bounded() {
        let many: Vec<String> = (0..20).map(|i| format!("v{i}")).collect();
        let c = shape_check(many, Vec::new());
        assert!(!c.passed);
        assert!(c.detail.ends_with("(+8 more)"), "{}", c.detail);
        assert!(shape_check(Vec::new(), Vec::new()).passed);
    }
}
