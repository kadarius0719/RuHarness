//! What a piece's two requests, for its test program and for its Rust, say
//! its C uses: C's library, files, memory, streams, threads, locks. One reading for
//! both, so that a fact is never told one way in one and another way in the
//! other.
//!
//! Two readings of the same C:
//! - the **facts and the plan** ([`harness_core::grants`]) read the source
//!   text, every branch of every `#if`. They decide what the piece's Rust is
//!   allowed ([`Uses::from_source`]), and a grant is the person's recorded
//!   decision: nothing here changes one;
//! - the **C compiler** ([`InBuild`]) says what the C is in this build. It
//!   decides what the request tells the model ([`Uses::in_build`]): a name
//!   this build does not have is not told as something the C does, and one
//!   it reaches through a macro is told.
//!
//! Where the two differ the request says so: a grant the build never uses
//! ([`Grant::left_out`]) in one line, so the model writes no code for it, and
//! a call the piece has no permission for ([`Uses::without_permission`]) with
//! what to answer. Where they agree, the request is what it always was.

use harness_core::grants::{self, LibraryCall, STDIO_OUTPUT_FNS, STDIO_STREAM_READ_FNS};
use harness_core::in_build::InBuild;
use harness_core::plan::{Plan, Unit};
use harness_core::Facts;
use std::collections::BTreeSet;

/// Why a grant's section speaks of calls the build does not make: the words
/// after the calls the source names, in both requests. (A grant stays as the
/// person accepted it; what a request says the C does follows the build.)
pub(crate) const LEFT_OUT: &str =
    "but only in code this build leaves out (as under an #if that is false here)";

/// The calls of one kind that go with something the piece is allowed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Grant {
    /// The calls the request tells of. Empty with `left_out` empty: the
    /// piece's C has none, and the request has no such section.
    pub(crate) calls: Vec<&'static str>,
    /// When `calls` is empty: the calls the source has, none of them in this
    /// build.
    pub(crate) left_out: Vec<&'static str>,
}

impl Grant {
    fn told(calls: Vec<&'static str>) -> Grant {
        Grant {
            calls,
            left_out: Vec::new(),
        }
    }

    /// What this build has of the kind, for a piece that is allowed it.
    fn in_build(&self, built: Vec<&'static str>) -> Grant {
        if self.calls.is_empty() {
            return Grant::default();
        }
        Grant {
            left_out: if built.is_empty() {
                self.calls.clone()
            } else {
                Vec::new()
            },
            calls: built,
        }
    }

    /// Whether the piece is allowed this kind.
    pub(crate) fn held(&self) -> bool {
        !(self.calls.is_empty() && self.left_out.is_empty())
    }
}

/// What the request says the piece's C uses (module docs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Uses {
    /// The file grant's calls, for `[FILES]`.
    pub(crate) files: Grant,
    /// For a piece with the file grant whose build opens no file: its C
    /// still does something `[FILES]` says how to do (it prints, reads
    /// standard input, ends the program), so the rest of the section stays.
    pub(crate) files_rest: bool,
    /// The memory grant's calls, for `[MEMORY]`.
    pub(crate) memory: Grant,
    /// The calls that start threads, for `[THREADS]`.
    pub(crate) threads: Grant,
    /// The lock and condition-variable functions of C's library, for
    /// `[LOCKS]`. No grant goes with them: without one in the build there is
    /// nothing to say.
    pub(crate) locks: Vec<&'static str>,
    /// The C stdio output functions, for `[STDOUT]`.
    pub(crate) prints: Vec<&'static str>,
    /// The C stream-reading functions, for `[STREAMS]`.
    pub(crate) reads: Vec<&'static str>,
    /// The stream-reading functions the build calls that the scan saw no
    /// call of (a macro stands for them). Only the test program's request
    /// says these on their own: the Rust reaches them through `[C LIBRARY]`,
    /// and a test program may make no stream for them.
    pub(crate) reads_unseen: Vec<&'static str>,
    /// The names of C's library `src/sys.rs` stands for, for `[C LIBRARY]`.
    pub(crate) library: Vec<LibraryCall>,
    /// The output functions the C writes to its standard error with, when no
    /// other section says how, for `[STDERR]`.
    pub(crate) stderr: Vec<&'static str>,
    /// Calls the build makes that the piece has no permission for: neither
    /// the facts nor the plan know of them.
    pub(crate) without_permission: Vec<&'static str>,
}

impl Uses {
    /// What the facts and the plan say of `unit`, whose request shows
    /// `closure`: what the piece's Rust is allowed, and, when the compiler
    /// was not asked, what the request tells. The piece holding `main`
    /// (`program`) reads and prints through Rust's own streams, and gets of
    /// the harness's modules only what the person allowed it of C's library
    /// ([`grants::program_library_calls`]).
    pub(crate) fn from_source(facts: &Facts, unit: &Unit, closure: &[&str], program: bool) -> Uses {
        let threads = Grant::told(grants::class_calls(facts, unit, "thread"));
        let locks = grants::lock_calls_in(facts, &unit.files);
        if program {
            return Uses {
                threads,
                locks,
                library: grants::program_library_calls(facts, unit),
                ..Uses::default()
            };
        }
        let files = if grants::file_grant(facts, unit) {
            grants::class_calls(facts, unit, "fs")
        } else {
            Vec::new()
        };
        Uses {
            files_rest: !files.is_empty(),
            files: Grant::told(files),
            memory: Grant::told(grants::memory_calls(facts, unit)),
            threads,
            locks,
            prints: grants::print_calls_in(facts, closure),
            reads: grants::stream_read_calls_in(facts, closure),
            library: grants::library_calls(facts, unit),
            ..Uses::default()
        }
    }

    /// The same, `self` being what the piece is allowed
    /// ([`Uses::from_source`]) and `built` what the C compiler said.
    pub(crate) fn in_build(
        &self,
        facts: &Facts,
        plan: &Plan,
        unit: &Unit,
        built: &InBuild,
        program: bool,
    ) -> Uses {
        let used = library_names(facts, plan, built);
        let have = |names: &[&'static str]| -> Vec<&'static str> {
            names.iter().copied().filter(|n| used.contains(n)).collect()
        };
        let class = |name: &str| {
            grants::CLASSES
                .iter()
                .find(|c| c.name == name)
                .map_or(Vec::new(), |c| have(c.libc))
        };
        let threads = self.threads.in_build(class("thread"));
        let locks = have(&grants::LOCK_FNS);
        if program {
            let mut library = self.library.clone();
            library.retain(|call| used.contains(call.name));
            return Uses {
                threads,
                locks,
                library,
                ..Uses::default()
            };
        }
        let files = self.files.in_build(class("fs"));
        let file_grant = files.held();
        let prints = have(&STDIO_OUTPUT_FNS);
        // `[STREAMS]` lets the Rust declare the reading functions when the
        // scan saw one called; one the scan did not see is `[C LIBRARY]`'s.
        let (reads, reads_unseen) = match have(&STDIO_STREAM_READ_FNS) {
            unseen if self.reads.is_empty() => (Vec::new(), unseen),
            reads => (reads, Vec::new()),
        };
        // The judge refuses a name of a class the unit has no call of in the
        // facts or the plan, reached through `src/sys.rs` or not.
        let mut without_permission: Vec<&'static str> = grants::CLASSES
            .iter()
            .filter(|c| grants::class_calls(facts, unit, c.name).is_empty())
            .flat_map(|c| have(c.libc))
            .collect();
        let mut for_library = used.clone();
        for_library.retain(|name| {
            !without_permission.contains(name) && grants::said_of(facts, unit, name)
        });
        let library =
            grants::library_calls_in_build(&for_library, file_grant, &reads, &self.prints);
        if !self.memory.held() {
            without_permission.extend(have(&grants::MEMORY_FNS));
        }
        let uses_c_streams = !(prints.is_empty() && reads.is_empty())
            || ["stdin", "stdout", "stderr"]
                .iter()
                .any(|n| used.contains(n))
            || grants::LIBRARY_NAMES
                .iter()
                .any(|n| !grants::beside_the_streams(n.name) && n.used_in(&used));
        let told_to_print = file_grant || !self.prints.is_empty();
        Uses {
            files_rest: file_grant && (!files.calls.is_empty() || uses_c_streams),
            memory: self.memory.in_build(have(&grants::MEMORY_FNS)),
            threads,
            locks,
            stderr: if used.contains("stderr") && !told_to_print {
                prints.clone()
            } else {
                Vec::new()
            },
            prints: if self.prints.is_empty() {
                Vec::new()
            } else {
                prints
            },
            reads,
            reads_unseen,
            library,
            files,
            without_permission,
        }
    }
}

/// The head of a function to show: `signature`, the facts' (as the source
/// has it, the first branch's where an `#if` holds several), unless this
/// build has another of that name (`built`, macros expanded): one with other
/// parameters. A declaration may name its parameters otherwise than the
/// definition, or not at all, so with `count_only` only their number counts.
pub(crate) fn head_in_build(
    name: &str,
    signature: &str,
    built: Option<&String>,
    count_only: bool,
) -> String {
    let Some(built) = built else {
        return signature.to_string();
    };
    let same = match (parameters(signature, name), parameters(built, name)) {
        (Some(a), Some(b)) if count_only => a.len() == b.len(),
        (Some(a), Some(b)) => a == b,
        // A head this reading cannot take apart is left as it was.
        _ => true,
    };
    if same { signature } else { built }.to_string()
}

/// The parameters of a function's head, each by its name (the last name in
/// it; empty for one written with parentheses, a function's address); none
/// for `(void)` and `()`. `None` when `name` is not followed by a list.
fn parameters(head: &str, name: &str) -> Option<Vec<String>> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let head = without_comments(head);
    let (at, _) = head.match_indices(name).find(|(at, _)| {
        !head[..*at].ends_with(word) && head[at + name.len()..].trim_start().starts_with('(')
    })?;
    let list = head[at + name.len()..].trim_start().strip_prefix('(')?;
    let mut depth = 0usize;
    let mut out = vec![String::new()];
    for c in list.chars() {
        match c {
            ')' if depth == 0 => break,
            ',' if depth == 0 => {
                out.push(String::new());
                continue;
            }
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    if out.len() == 1 && ["", "void"].contains(&out[0].trim()) {
        return Some(Vec::new());
    }
    Some(
        out.iter()
            .map(|one| {
                if one.contains('(') {
                    return String::new();
                }
                let one = one.split('[').next().unwrap_or_default().trim_end();
                one.rsplit(|c| !word(c)).next().unwrap_or_default().into()
            })
            .collect(),
    )
}

/// `head` with each comment made one space.
fn without_comments(head: &str) -> String {
    let mut out = String::with_capacity(head.len());
    let mut rest = head;
    while let Some((before, after)) = rest.split_once("/*") {
        out.push_str(before);
        out.push(' ');
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    out + rest
}

/// The names the piece's compiled C takes from elsewhere that no piece of
/// the program defines: the project's own `open` is not C's. (A piece whose
/// files left the project stays in the plan, and defines nothing.)
fn library_names<'a>(facts: &Facts, plan: &Plan, built: &'a InBuild) -> BTreeSet<&'a str> {
    let there = |unit: &&Unit| {
        let listed = |f: &String| facts.files.iter().any(|file| file.path == *f);
        unit.files.iter().any(listed)
    };
    let own: BTreeSet<String> = plan
        .units
        .iter()
        .filter(there)
        .flat_map(Unit::link_exports)
        .collect();
    built
        .names
        .iter()
        .filter(|n| !own.contains(*n))
        .map(String::as_str)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_is_the_facts_unless_this_build_has_another() {
        let head = |signature: &str, built: &str, count_only: bool| {
            head_in_build("f", signature, Some(&built.to_string()), count_only)
        };
        // The same function, its macros expanded: the source's words stay.
        for (signature, built) in [
            (
                "MEM_STATIC int f(U32 a, char b[4])",
                "static __inline int f(unsigned a, char b[4])",
            ),
            ("API int f(void)", "int f(void)"),
            (
                "int f(int* a, /* may be 0, a list */ int b)",
                "int f(int* a, int b)",
            ),
            (
                "int f(int (*of)(int), void* p)",
                "int f(int (*of)(int), void* p)",
            ),
        ] {
            assert_eq!(head(signature, built, false), signature);
        }
        // Another branch's: this build's is shown.
        for (signature, built) in [
            ("int f(HANDLE h)", "int f(int fd)"),
            ("int f(HANDLE h, int x)", "int f(int fd)"),
        ] {
            assert_eq!(head(signature, built, false), built);
        }
        assert_eq!(head("int f(int a)", "int f(int)", true), "int f(int a)");
        assert_eq!(
            head("int f(int a)", "int f(int, int)", true),
            "int f(int, int)"
        );
        assert_eq!(
            head_in_build("f", "int f(int a)", None, false),
            "int f(int a)"
        );
        // A bare name, and one the head does not hold, stay.
        assert_eq!(head("f", "int f(int a)", false), "f");
    }

    /// The names that go with a yes (`backtrace` beside `signal`, `getenv`)
    /// say nothing of C's streams: with nothing allowed, a piece whose build
    /// calls them is told what it always was.
    #[test]
    fn a_name_beside_a_yes_adds_nothing_to_a_piece_with_nothing_allowed() {
        let call = |name: &str| harness_core::facts::RefRecord {
            from: "f".into(),
            file: "u.c".into(),
            to: name.into(),
            refkind: "call".into(),
            resolved: false,
        };
        let plan = Plan::parse(
            std::path::Path::new("plan.toml"),
            "schema_version = 1\n\n[[unit]]\nid = \"u\"\nsymbols = [\"f\"]\n\
             files = [\"u.c\"]\nstatus = \"pending\"\n",
        )
        .expect("plan");
        let unit = &plan.units[0];
        // Its C opens a file; this build does not.
        let told = |more: &[&str]| {
            let facts = Facts {
                frontend: "t".into(),
                refs: ["fopen"].iter().chain(more).map(|n| call(n)).collect(),
                ..Facts::default()
            };
            let built = InBuild {
                names: more.iter().map(|n| (*n).to_string()).collect(),
                ..InBuild::default()
            };
            let uses = Uses::from_source(&facts, unit, &["u.c"], false);
            assert!(uses.files.held());
            uses.in_build(&facts, &plan, unit, &built, false)
        };
        let plain = told(&[]);
        assert!(!plain.files_rest);
        let beside = told(&["backtrace", "backtrace_symbols"]);
        assert_eq!(beside, plain);
        // Printing is another matter: `[FILES]` says how.
        assert!(told(&["printf"]).files_rest);
    }
}
