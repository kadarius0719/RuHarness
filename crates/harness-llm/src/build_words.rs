//! The `[BUILD AND MACHINE]` section both requests carry (the test
//! program's and the Rust's): how the judge compiles the piece's C — the
//! configuration's flags that change what the C means, whether `assert`
//! checks anything, the optimisation level being the harness's own — and
//! the machine the checks run on (the compiler's target, pointer size and
//! byte order). Seven writers of the zstd run (2026-12-19) asked for it:
//! is `ZSTD_MULTITHREAD` on, are asserts on, which platform's clock, which
//! `#if` branch applies. Read from `harness.toml` and the project map;
//! whether an `assert` checks, from the piece's compiled C where the compiler
//! was asked ([`harness_core::in_build`]).

use harness_core::config::flags::{check_flag, Flag};
use harness_core::config::TargetContext;
use harness_core::in_build::InBuild;

/// Longest flag the section shows, in bytes (a valid configuration holds
/// its flags to the grammar of [`check_flag`]).
const FLAG_MAX: usize = 200;

/// The section, starting with its blank line and heading. `built`: what the
/// compiler said of the piece's C, when it was asked: whether an `assert` of
/// it checks anything is then what the compiled C holds, and no rule.
pub(crate) fn build_section(target: &TargetContext, built: Option<&InBuild>) -> String {
    let flags: &[String] = target
        .config
        .target
        .file_list()
        .map_or(&[], |list| list.configuration.flags.as_slice());
    let machine = harness_core::ledger::map_compiler_target(&target.root);
    let asserts = built.and_then(assert_words);
    section(flags, machine.as_deref(), asserts.as_deref())
}

/// Most functions named that hold an `assert` that checks.
const SHOWN_ASSERTING: usize = 12;

/// What `assert` is in the piece's C as the judge compiles it; `None` where
/// the compiled C does not say.
fn assert_words(built: &InBuild) -> Option<String> {
    let own = built.macros.contains("assert");
    let read_it = "read that definition, it may check nothing";
    if !built.asserts()? {
        return Some(match own {
            true => format!(
                " As the judge compiles this piece's C, no assert() of <assert.h> that can fail is \
                 in it: where the C or one of its headers defines assert itself, only that \
                 definition counts ({read_it}), and every other assert() checks nothing."
            ),
            false => " As the judge compiles this piece's C, no assert() in it checks anything."
                .to_string(),
        });
    }
    let names: Vec<String> = (built.asserting.iter())
        .take(SHOWN_ASSERTING)
        .map(|n| crate::printable(n, FLAG_MAX))
        .collect();
    let more = match built.asserting.len().saturating_sub(SHOWN_ASSERTING) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let place = match names.is_empty() {
        true => String::new(),
        false => format!(", in {}{more}", names.join(", ")),
    };
    let own = match own {
        true => format!(
            " An assert() of this piece's C outside them is the one the C or one of its headers \
             defines itself ({read_it}), or checks nothing."
        ),
        false => String::new(),
    };
    Some(format!(
        " As the judge compiles this piece's C, assert() of <assert.h> checks its condition{place}: \
         a failed one writes C's own message to the error stream and ends the program as abort() \
         does.{own}"
    ))
}

/// Most values from outside the project shown, and the longest shown, in
/// characters.
const SHOWN_OUTSIDE: usize = 60;
const OUTSIDE_MAX: usize = 100;

/// What the C gets from outside the project and the request's C does not
/// show: the values of the macros of the computer's headers (zstd prints
/// `_POSIX_VERSION`), and what `__FILE__` stands for ([`file_name_words`]).
/// For the Rust's question; a test program is C and has the names themselves. Empty where
/// the piece uses none.
pub(crate) fn outside_words(built: &InBuild) -> String {
    let mut out = String::new();
    let fits = |value: &str| value.chars().count() <= OUTSIDE_MAX;
    let shown: Vec<_> = (built.outside.iter())
        .filter(|(_, value)| fits(value))
        .take(SHOWN_OUTSIDE)
        .collect();
    if !shown.is_empty() {
        out.push_str(
            "Macros this piece's C uses that the computer's headers or the compiler define, each \
             with what it stands for as the judge compiles the C here (every macro in it put in):\n",
        );
        for (name, value) in &shown {
            out.push_str(&format!(
                "- {} = {}\n",
                crate::printable(name, FLAG_MAX),
                crate::printable(value, FLAG_MAX)
            ));
        }
        let more = built.outside.len() - shown.len();
        out.push_str(&match more {
            0 => "A macro not listed here is one whose value could not be told.\n".to_string(),
            _ => format!(
                "{more} more have a value too, and are left out of this list. Any other macro not \
                 listed here is one whose value could not be told.\n"
            ),
        });
    }
    out.push_str(&file_name_words(built, true));
    out
}

/// What `__FILE__` is in the piece's C as the judge builds it, for the Rust's
/// question (`rust`) or the test program's: what was read from the build
/// ([`FileName`]), and never a path of this computer's. Empty where the piece
/// does not use it.
pub(crate) fn file_name_words(built: &InBuild, rust: bool) -> String {
    let mut out = String::new();
    for (file, is) in &built.file_names {
        let file = crate::printable(file, FLAG_MAX);
        let names: Vec<String> = (is.names.iter())
            .map(|name| format!("\"{}\"", crate::printable(name, FLAG_MAX)))
            .collect();
        let names = names.join(", ");
        let known = !is.full_path && !is.names.is_empty();
        out.push_str(&match (is.names.len(), is.full_path) {
            (0, true) => format!(
                "__FILE__ in {file} stands for the full path the judge hands the compiler, another \
                 on every machine: this request leaves it out."
            ),
            (0, false) => format!(
                "__FILE__ is used in {file}, and what it stands for as the judge compiles the C \
                 here could not be read: it may be the full path of the file on this machine."
            ),
            (1, false) => {
                format!("__FILE__ in {file} stands for {names} as the judge compiles the C here.")
            }
            (_, false) => format!(
                "__FILE__ in {file} is not one name as the judge compiles the C here: it stands \
                 for {names}, in one place or another. A #line gives the name of the code after \
                 it; a header has the name it was included by."
            ),
            (_, true) => format!(
                "__FILE__ in {file} is not one name as the judge compiles the C here: in one place \
                 or another it stands for {names} (what a #line above the place says), and \
                 elsewhere for the full path the judge hands the compiler, another on every \
                 machine, which this request leaves out."
            ),
        });
        out.push_str(&match (known, rust) {
            (true, _) => "\n".to_string(),
            (false, true) => format!(
                " Where the C prints such a path, write \"{file}\", and say so in your notes.\n"
            ),
            (false, false) => {
                " No Rust can print such a path. Leave out every call that makes the \
                               unit print a message holding __FILE__ there, and say so in the \
                               notes.\n"
                    .to_string()
            }
        });
    }
    out
}

/// [`build_section`] from the configuration's flags (none for a folder
/// target), the map's compiler target (`None`: the harness's own) and what
/// `assert` is in the compiled C (`None`: not asked, or not known).
fn section(flags: &[String], compiler_target: Option<&str>, asserts: Option<&str>) -> String {
    let mut shown: Vec<String> = Vec::new();
    let mut level: Option<&str> = None;
    // Whether NDEBUG ends up defined: the last -D or -U of it wins.
    let mut ndebug = false;
    for flag in flags {
        match check_flag(flag) {
            Ok(Flag::Define) => {
                let name = flag[2..].split('=').next().unwrap_or_default();
                if name == "NDEBUG" {
                    ndebug = true;
                }
                shown.push(crate::printable(flag, FLAG_MAX));
            }
            Ok(Flag::Undefine) => {
                if &flag[2..] == "NDEBUG" {
                    ndebug = false;
                }
                shown.push(crate::printable(flag, FLAG_MAX));
            }
            Ok(Flag::Plain) => shown.push(crate::printable(flag, FLAG_MAX)),
            // A forced include changes what the C means; a folder does not.
            Ok(Flag::Path(_)) if flag.starts_with("-include") => {
                shown.push(crate::printable(flag, FLAG_MAX));
            }
            Ok(Flag::Optimization) => level = Some(flag),
            Ok(Flag::Path(_)) | Err(_) => {}
        }
    }
    let mut out = String::from("\n[BUILD AND MACHINE]\n");
    if shown.is_empty() {
        out.push_str(
            "The judge compiles this piece's C with no -D or -U settings of its own: read every \
             #if and #ifdef of [C SOURCE] with only what the C itself defines and what the \
             compiler defines for the machine below.",
        );
    } else {
        out.push_str(&format!(
            "The judge compiles this piece's C with these settings of the project's build, in \
             this order: {}. Read every #if and #ifdef of [C SOURCE] with them: a name set \
             neither here, nor by the C itself, nor by the compiler for the machine below is \
             not defined.",
            shown.join(" ")
        ));
    }
    out.push_str(if let Some(asserts) = asserts {
        asserts
    } else if ndebug {
        " Where the C or one of its headers defines assert itself in this build, only that \
         definition counts: read it, it may check nothing. Every other assert() is that of \
         <assert.h>, and checks nothing, because NDEBUG is defined."
    } else {
        " Where the C or one of its headers defines assert itself in this build, only that \
         definition counts: read it, it may check nothing. Every other assert() is that of \
         <assert.h>, and checks its condition, a failed one ending the run, because NDEBUG is \
         not defined."
    });
    out.push_str(
        " The optimisation level is the harness's own (mostly -O2; some checks build at -O0 or \
         -O1)",
    );
    if let Some(level) = level {
        out.push_str(&format!(": the build's {level} is not used"));
    }
    out.push_str("; every compile adds -ffp-contract=off (no fused multiply-add).\n");
    let machine = match compiler_target {
        Some(t) => format!("compiler target {t}, {}", sizes()),
        // The crate's own tests render requests that committed fixtures
        // and pinned digests hold: the same words on every machine.
        None if cfg!(test) => TEST_MACHINE.to_string(),
        None => own_machine(),
    };
    out.push_str(&format!(
        "The checks run on one machine, and both the C and the Rust are built for it: \
         {machine}.\n"
    ));
    out
}

/// A request asked with nothing compiled, as it reads once the compiler was
/// asked of a piece whose compiled C has no `assert` that checks.
#[cfg(test)]
pub(crate) fn as_compiled_without_assert(asked: &str) -> String {
    let from = (asked.find(" Where the C or one of its headers defines assert")).unwrap();
    let to = from + asked[from..].find(" The optimisation level").unwrap();
    let says = assert_words(&InBuild::default()).unwrap();
    format!("{}{says}{}", &asked[..from], &asked[to..])
}

/// What the crate's own tests say for a target with no project map, in
/// place of [`own_machine`].
const TEST_MACHINE: &str = "the machine the tests run on";

/// The machine the harness runs on, for a target with no project map: its
/// processor and system as the harness was built for them (the C compiler
/// and cargo build for the same), with [`sizes`].
fn own_machine() -> String {
    format!(
        "{} running {}, {}",
        std::env::consts::ARCH,
        os_words(std::env::consts::OS),
        sizes()
    )
}

/// The pointer size and byte order of the machine the harness runs on (the
/// one its compiler and cargo build for).
fn sizes() -> String {
    let bits = usize::BITS;
    let order = if cfg!(target_endian = "little") {
        "little-endian"
    } else {
        "big-endian"
    };
    format!(
        "{bits}-bit pointers ({} bytes), {order} byte order",
        bits / 8
    )
}

/// The system's name as a person writes it.
fn os_words(os: &str) -> &str {
    match os {
        "macos" => "macOS",
        "linux" => "Linux",
        "freebsd" => "FreeBSD",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(list: &[&str]) -> Vec<String> {
        list.iter().map(|f| (*f).to_string()).collect()
    }

    /// zstd's build: the -D settings in order, the build's -O3 said not
    /// to be used, a folder left out, asserts on, the machine in words.
    #[test]
    fn zstds_build_is_stated_in_words() {
        let text = section(
            &flags(&[
                "-O3",
                "-DXXH_NAMESPACE=ZSTD_",
                "-DDEBUGLEVEL=0",
                "-DZSTD_MULTITHREAD",
                "-DZSTD_LEGACY_SUPPORT=0",
                "-Ilib/common",
                "-pthread",
            ]),
            Some("arm64-apple-darwin"),
            None,
        );
        let bits = usize::BITS;
        let order = if cfg!(target_endian = "little") {
            "little-endian"
        } else {
            "big-endian"
        };
        assert_eq!(
            text,
            format!(
                "\n[BUILD AND MACHINE]\nThe judge compiles this piece's C with these settings of \
                 the project's build, in this order: -DXXH_NAMESPACE=ZSTD_ -DDEBUGLEVEL=0 \
                 -DZSTD_MULTITHREAD -DZSTD_LEGACY_SUPPORT=0 -pthread. Read every #if and #ifdef \
                 of [C SOURCE] with them: a name set neither here, nor by the C itself, nor by \
                 the compiler for the machine below is not defined. Where the C or one of its \
                 headers defines assert itself in this build, only that definition counts: read \
                 it, it may check nothing. Every other assert() is that of <assert.h>, and checks \
                 its condition, a failed one ending the run, because NDEBUG is not defined. The \
                 optimisation level is the harness's own (mostly -O2; \
                 some checks build at -O0 or -O1): the build's -O3 is not used; every compile adds \
                 -ffp-contract=off (no fused multiply-add).\nThe checks run on one machine, and \
                 both the C and the Rust are built for it: compiler target arm64-apple-darwin, \
                 {bits}-bit pointers ({} bytes), {order} byte order.\n",
                bits / 8
            )
        );
    }

    /// A mapped tool: the configuration's flags from its `harness.toml`, the
    /// compiler's target from the project map, without its system version.
    #[test]
    fn a_mapped_tool_reads_its_flags_and_the_maps_target() {
        let root =
            std::env::temp_dir().join(format!("ruharness-build-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(harness_core::ledger::MAP_DIR)).unwrap();
        std::fs::write(
            root.join(harness_core::ledger::PROJECT_MAP_FILE),
            "{\"toolchain\": {\"cc\": \"x\", \"target\": \"arm64-apple-darwin27.0.0\"}}",
        )
        .unwrap();
        let config: harness_core::TargetConfig = toml::from_str(
            "schema_version = 2\n[target]\nname = \"t\"\n\
             files = [{ path = \"lib/a.c\", include_dirs = [] }]\n\
             configuration = { name = \"make\", from = \"make\", flags = \
             [\"-O3\", \"-DZSTD_MULTITHREAD\", \"-Ilib\"] }\n",
        )
        .unwrap();
        let target = TargetContext {
            ledger: root.join("migration/tools/t-x"),
            tool: Some("t-x".into()),
            root: root.clone(),
            config,
        };
        let text = build_section(&target, None);
        assert!(
            text.contains("in this order: -DZSTD_MULTITHREAD. Read every"),
            "{text}"
        );
        assert!(text.contains("the build's -O3 is not used"), "{text}");
        assert!(
            text.ends_with(&format!(
                "built for it: compiler target arm64-apple-darwin, {}.\n",
                sizes()
            )),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What the compiler said decides what is said of `assert`, whatever the
    /// flags are.
    #[test]
    fn whether_assert_checks_is_what_the_compiled_c_says() {
        let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        let built = |names: &[&str], macros: &[&str], asserting: &[&str]| InBuild {
            names: set(names),
            macros: set(macros),
            asserting: set(asserting),
            ..InBuild::default()
        };
        let checks = "assert() of <assert.h> checks its condition";
        for fails in harness_core::in_build::ASSERT_FAILS {
            let words = assert_words(&built(&[fails, "malloc"], &[], &["a", "b"])).unwrap();
            assert!(
                words.contains(&format!("{checks}, in a, b: a failed one")),
                "{words}"
            );
            assert!(
                words.contains("ends the program as abort() does."),
                "{words}"
            );
        }
        // A header of the project's that defines one that does nothing, and
        // <assert.h> read after it: both are said.
        let both = assert_words(&built(&["__assert_fail"], &["assert"], &["a"])).unwrap();
        assert!(
            both.contains(checks) && both.contains("defines itself"),
            "{both}"
        );
        let many: Vec<String> = (0..14).map(|n| format!("f{n:02}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let words = assert_words(&built(&["__assert_fail"], &[], &many)).unwrap();
        assert!(words.contains("f11 and 2 more: a failed"), "{words}");
        // None: said where this system's C library is known.
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            assert_eq!(
                assert_words(&built(&["malloc"], &[], &[])).as_deref(),
                Some(" As the judge compiles this piece's C, no assert() in it checks anything.")
            );
            let own = assert_words(&built(&[], &["assert"], &[])).unwrap();
            assert!(
                own.contains("no assert() of <assert.h> that can fail"),
                "{own}"
            );
        }
        // Said in place of the rule, never beside it.
        let text = section(&flags(&["-DNDEBUG"]), None, Some(&both));
        assert!(
            text.contains(&both) && !text.contains("NDEBUG is defined"),
            "{text}"
        );
    }

    /// No settings (a folder target): said so; NDEBUG follows the last -D
    /// or -U of it; a forced include is shown; with no map the harness's
    /// own machine is named.
    #[test]
    fn no_settings_ndebug_and_a_forced_include() {
        let none = section(&[], None, None);
        assert!(
            none.contains("with no -D or -U settings of its own"),
            "{none}"
        );
        assert!(!none.contains("is not used"), "{none}");
        assert!(
            none.ends_with(&format!("built for it: {TEST_MACHINE}.\n")),
            "{none}"
        );
        // Outside the tests, the harness's own machine in words.
        assert_eq!(
            own_machine(),
            format!(
                "{} running {}, {}",
                std::env::consts::ARCH,
                os_words(std::env::consts::OS),
                sizes()
            )
        );
        assert!(sizes().ends_with("-endian byte order"), "{}", sizes());
        let on = section(&flags(&["-DNDEBUG"]), Some("x86_64-pc-linux-gnu"), None);
        assert!(
            on.contains("is that of <assert.h>, and checks nothing, because NDEBUG is defined."),
            "{on}"
        );
        let off = section(&flags(&["-DNDEBUG=1", "-UNDEBUG"]), None, None);
        assert!(off.contains("NDEBUG is not defined"), "{off}");
        let forced = section(&flags(&["-includeconfig.h", "-isystemsys"]), None, None);
        assert!(
            forced.contains("in this order: -includeconfig.h."),
            "{forced}"
        );
        assert!(!forced.contains("-isystem"), "{forced}");
        assert_eq!(os_words("macos"), "macOS");
        assert_eq!(os_words("linux"), "Linux");
        assert_eq!(os_words("freebsd"), "FreeBSD");
        assert_eq!(os_words("plan9"), "plan9");
    }

    /// Only what is so is said of the macros left out, and of `__FILE__` only
    /// what was read.
    #[test]
    fn what_is_not_shown_and_what_was_not_read_are_said_as_they_are() {
        let mut built = InBuild::default();
        for n in 0..SHOWN_OUTSIDE {
            built.outside.insert(format!("SIZE_{n:02}"), "1".into());
        }
        let unknown = "A macro not listed here is one whose value could not be told.\n";
        assert!(outside_words(&built).ends_with(unknown));
        built.outside.insert("SIZE_99".into(), "1".into());
        let says = outside_words(&built);
        assert!(!says.contains(unknown), "{says}");
        assert!(
            says.ends_with(
                "1 more have a value too, and are left out of this list. Any other macro not \
                 listed here is one whose value could not be told.\n"
            ),
            "{says}"
        );

        let named = |names: &[&str], full_path| {
            let names = names.iter().map(|n| n.to_string()).collect();
            let is = harness_core::in_build::FileName { names, full_path };
            let built = InBuild {
                file_names: [("a.c".to_string(), is)].into(),
                ..InBuild::default()
            };
            (
                file_name_words(&built, true),
                file_name_words(&built, false),
            )
        };
        for (names, full_path, said) in [
            (&[][..], false, "could not be read"),
            (&[][..], true, "stands for the full path"),
            (&["a.y"][..], true, "stands for \"a.y\" (what a #line"),
        ] {
            let (rust, test) = named(names, full_path);
            assert!(rust.contains(said) && test.contains(said), "{rust}{test}");
            assert!(rust.contains("write \"a.c\", and say so"), "{rust}");
            assert!(test.contains("Leave out every call"), "{test}");
        }
        let (rust, test) = named(&["a.y", "b.y"], false);
        assert!(rust.contains("\"a.y\", \"b.y\"") && rust == test, "{rust}");
    }
}
