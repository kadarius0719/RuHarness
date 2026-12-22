//! The `[BUILD AND MACHINE]` section both requests carry (the test
//! program's and the Rust's): how the judge compiles the piece's C — the
//! configuration's flags that change what the C means, whether `assert`
//! checks anything, the optimisation level being the harness's own — and
//! the machine the checks run on (the compiler's target, pointer size and
//! byte order). Seven writers of the zstd run (2026-12-19) asked for it:
//! is `ZSTD_MULTITHREAD` on, are asserts on, which platform's clock, which
//! `#if` branch applies. Read from `harness.toml` and the project map, with
//! no compile.

use harness_core::config::flags::{check_flag, Flag};
use harness_core::config::TargetContext;

/// Longest flag the section shows, in bytes (a valid configuration holds
/// its flags to the grammar of [`check_flag`]).
const FLAG_MAX: usize = 200;

/// The section, starting with its blank line and heading.
pub(crate) fn build_section(target: &TargetContext) -> String {
    let flags: &[String] = target
        .config
        .target
        .file_list()
        .map_or(&[], |list| list.configuration.flags.as_slice());
    let machine = harness_core::ledger::map_compiler_target(&target.root);
    section(flags, machine.as_deref())
}

/// [`build_section`] from the configuration's flags (none for a folder
/// target) and the map's compiler target (`None`: the harness's own).
fn section(flags: &[String], compiler_target: Option<&str>) -> String {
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
    out.push_str(if ndebug {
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
        let text = build_section(&target);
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

    /// No settings (a folder target): said so; NDEBUG follows the last -D
    /// or -U of it; a forced include is shown; with no map the harness's
    /// own machine is named.
    #[test]
    fn no_settings_ndebug_and_a_forced_include() {
        let none = section(&[], None);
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
        let on = section(&flags(&["-DNDEBUG"]), Some("x86_64-pc-linux-gnu"));
        assert!(
            on.contains("is that of <assert.h>, and checks nothing, because NDEBUG is defined."),
            "{on}"
        );
        let off = section(&flags(&["-DNDEBUG=1", "-UNDEBUG"]), None);
        assert!(off.contains("NDEBUG is not defined"), "{off}");
        let forced = section(&flags(&["-includeconfig.h", "-isystemsys"]), None);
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
}
