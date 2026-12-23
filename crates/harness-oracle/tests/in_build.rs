//! What a piece's request says its C does follows the build, with a real
//! compiler: the real scan and planner of a small project, asked with the
//! compiler's answer and without it.

mod common;

use common::{write, TempDir};
use harness_core::config::TargetContext;
use harness_core::in_build::FileName;
use harness_core::ledger::Ledger;
use harness_core::observer::Finding;
use harness_core::plan::Plan;
use harness_core::traits::{
    CompletionRequest, CompletionResponse, LanguageFrontend, ProviderAdapter,
};
use harness_core::{Error, Facts};
use harness_llm::{
    run_driver_generation, run_migration, CompilerProbe, DirectivePass, MigrateParams,
    ResolvedProvider,
};
use harness_oracle::CAbiDifferential;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

/// A model that never answers and keeps the request it got.
struct Listener(Rc<RefCell<Vec<CompletionRequest>>>);

impl ProviderAdapter for Listener {
    fn name(&self) -> &'static str {
        "listener"
    }
    fn complete(&self, req: &CompletionRequest) -> Result<CompletionResponse, Error> {
        self.0.borrow_mut().push(req.clone());
        Err(Error::Invariant("only listening".into()))
    }
}

/// The first request for `piece`'s Rust, as `harness migrate` would ask it
/// today; with `built` false, as it was asked before the compiler was.
fn request(
    target: &TargetContext,
    facts: &Facts,
    plan: &Plan,
    piece: &str,
    built: bool,
) -> Result<CompletionRequest, Error> {
    request_with(target, facts, plan, piece, built, &[])
}

/// [`request`] of a piece with confirmed hazards.
fn request_with(
    target: &TargetContext,
    facts: &Facts,
    plan: &Plan,
    piece: &str,
    built: bool,
    hazards: &[Finding],
) -> Result<CompletionRequest, Error> {
    let unit = plan.unit(piece)?;
    let seen = Rc::default();
    let provider = ResolvedProvider {
        adapter: Box::new(Listener(Rc::clone(&seen))),
        profile: "listener".into(),
        kind: "anthropic".into(),
        context_tokens: None,
        live: false,
    };
    let as_built = || harness_oracle::directive_pass(target, unit);
    let layouts = || harness_oracle::layouts(target, unit);
    let in_build = || harness_oracle::in_build(target, unit);
    let traces = Ledger::of(target).unit_dir(piece).join("traces");
    let params = MigrateParams {
        as_built: Some(DirectivePass(&as_built)),
        layouts: Some(CompilerProbe {
            layouts: &layouts,
            in_build: if built { Some(&in_build) } else { None },
        }),
        requester: None,
        answer_key: None,
        provider: &provider,
        model: if built { "listener-built" } else { "listener" },
        max_tokens: 8192,
        max_repairs: 0,
        traces_dir: &traces,
        retry: false,
        attempt: None,
        steer: None,
    };
    let ran = run_migration(
        &params,
        &CAbiDifferential,
        target,
        facts,
        plan,
        unit,
        hazards,
    );
    let first = seen.borrow().first().cloned();
    match (first, ran) {
        (Some(request), _) => Ok(request),
        (None, Err(e)) => Err(e),
        (None, Ok(_)) => Err(Error::Invariant("the model was never asked".into())),
    }
}

/// The first request for `piece`'s test program, as `harness gen-driver`
/// would ask it today; with `built` false, as it was asked before the
/// compiler was.
fn driver_request(
    target: &TargetContext,
    facts: &Facts,
    plan: &Plan,
    piece: &str,
    built: bool,
) -> String {
    let unit = plan.unit(piece).expect("the piece");
    let seen = Rc::default();
    let provider = ResolvedProvider {
        adapter: Box::new(Listener(Rc::clone(&seen))),
        profile: "listener".into(),
        kind: "anthropic".into(),
        context_tokens: None,
        live: false,
    };
    let in_build = || harness_oracle::in_build(target, unit);
    let traces = Ledger::of(target).unit_dir(piece).join("driver-traces");
    let params = MigrateParams {
        as_built: None,
        layouts: Some(CompilerProbe {
            layouts: &|| panic!("a test program is asked for no layouts"),
            in_build: if built { Some(&in_build) } else { None },
        }),
        requester: None,
        answer_key: None,
        provider: &provider,
        model: if built { "listener-built" } else { "listener" },
        max_tokens: 8192,
        max_repairs: 0,
        traces_dir: &traces,
        retry: false,
        attempt: None,
        steer: None,
    };
    let judge = |_: &Path| panic!("nothing to judge");
    let ran = run_driver_generation(&params, &judge, target, facts, plan, unit);
    let first = seen.borrow().first().map(|r| r.user.clone());
    first.unwrap_or_else(|| panic!("the model was never asked: {:?}", ran.err()))
}

const TOOL: &str = "t-switch";

/// A helper that a macro stands for, one that nothing uses, one of another
/// platform, one only an `if (0)` calls, and a macro that prints.
const HELP_H: &str = "#ifndef HELP_H\n#define HELP_H\n\
static inline unsigned help_isError(unsigned long code) { return code > 100; }\n\
static inline int help_unused(int v) { return v + 1; }\n\
static inline void help_never(int v) { (void)v; }\n\
#ifdef _WIN32\n\
static inline int help_width(void *handle, int wide) { return handle != 0 && wide; }\n\
static inline int help_console(void *handle) { return handle != 0; }\n\
#else\n\
static inline int help_width(int wide) { return wide * 2; }\n\
#endif\n\
#define piece_isError(code) help_isError(code)\n\
#define SAY(...) do { fprintf(stderr, __VA_ARGS__); fflush(stderr); } while (0)\n\
#endif\n";

const PIECE_C: &str = "#include <stdio.h>\n#include <stdlib.h>\n\
#include \"help.h\"\n#include \"other.h\"\n\
#ifdef PRIVATE\n#define HIDE static\n#else\n#define HIDE\n#endif\n\
HIDE int piece_step(int v) { return v + 1; }\n\
#ifdef _WIN32\n\
int piece_windows(int v) { return help_console(&v); }\n\
#endif\n\
int piece(int v) {\n\
#if 0\n\
  v += other_never(v) + getchar();\n\
#endif\n\
#ifdef _WIN32\n\
  v += other_windows(v) + (int)clock();\n\
#endif\n\
#ifdef WITH_FILE\n\
  FILE *f = fopen(\"log\", \"r\");\n\
  if (f != NULL) { v += other_file(v); fclose(f); }\n\
#endif\n\
#ifdef WITH_MEMORY\n\
  char *room = malloc((size_t)v);\n\
  if (room != NULL) { v += 3; free(room); }\n\
#endif\n\
  if (0) help_never(v);\n\
  if (piece_isError((unsigned long)v)) SAY(\"bad %d\\n\", v);\n\
  return piece_step(other_used(v)) + help_width(v);\n\
}\n";

const OTHER_H: &str = "int other_never(int v);\nint other_windows(int v);\n\
int other_file(int v);\nint other_used(int v);\n";

const OTHER_C: &str = "#include \"other.h\"\n\
int other_never(int v) { return v; }\nint other_windows(int v) { return v; }\n\
int other_file(int v) { return v; }\nint other_used(int v) { return v ^ 5; }\n";

/// The project under `flags`: the real scan's facts, and a plan as `harness
/// plan` writes it for a project with no map of its compiled files.
fn tool(root: &Path, flags: &str) -> (TargetContext, Facts, Plan) {
    let ledger = format!("migration/tools/{TOOL}");
    write(
        &root.join(&ledger).join("harness.toml"),
        &format!(
            "schema_version = 2\n\n[target]\nname = \"switch\"\n\
             files = [{{ path = \"lib/piece.c\", include_dirs = [\"inc\"] }}, \
             {{ path = \"lib/other.c\", include_dirs = [\"inc\"] }}]\n\
             configuration = {{ name = \"make\", from = \"stated\", flags = [{flags}] }}\n\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n"
        ),
    );
    write(&root.join("inc/help.h"), HELP_H);
    write(&root.join("inc/other.h"), OTHER_H);
    write(&root.join("lib/piece.c"), PIECE_C);
    write(&root.join("lib/other.c"), OTHER_C);
    let driver = format!("{ledger}/units/u-piece/driver.c");
    write(&root.join(&driver), "int main(void) { return 0; }\n");
    write(
        &root.join(&ledger).join("plan.toml"),
        &format!(
            "schema_version = 1\n\n[[unit]]\nid = \"u-other\"\nstatus = \"pending\"\n\
             files = [\"lib/other.c\"]\n\
             symbols = [\"other_file\", \"other_never\", \"other_used\", \"other_windows\"]\n\
             interface = [\"int other_file(int v)\", \"int other_never(int v)\", \
             \"int other_used(int v)\", \"int other_windows(int v)\"]\n\n\
             [[unit]]\nid = \"u-piece\"\nstatus = \"pending\"\n\
             files = [\"lib/piece.c\"]\nsymbols = [\"piece\"]\ninterface = [\"int piece(int v)\"]\n\
             not_built = [\"piece_step\", \"piece_windows\"]\ndepends_on = [\"u-other\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\ndriver = \"{driver}\"\n\
             rust_crate = \"piece_rs\"\nreplaces = [\"lib/piece.c\"]\n"
        ),
    );
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::open(root, Some(TOOL)).expect("tool loads");
    let facts = harness_scan::CFrontend.scan(&target).expect("scan");
    facts
        .store(&Ledger::of(&target).facts_path())
        .expect("facts stored");
    let plan = Plan::load(&Ledger::of(&target).plan_path()).expect("plan loads");
    (target, facts, plan)
}

/// The text of `[title]` in a request, up to the next section.
fn section<'a>(user: &'a str, title: &str) -> Option<&'a str> {
    let from = user.find(&format!("\n[{title}]\n"))? + 1;
    let text = &user[from..];
    Some(text.find("\n\n[").map_or(text, |end| &text[..end]))
}

/// What `u-piece`'s C takes from elsewhere, by the compiler.
fn names(target: &TargetContext, plan: &Plan) -> BTreeSet<String> {
    let unit = plan.unit("u-piece").expect("the piece");
    let built = harness_oracle::in_build(target, unit).expect("asked");
    built.expect("compiled").names
}

/// Calls under `#if 0`, under another platform's test and under a flag the
/// build does not give are not told; one made through a macro is; and the
/// facts follow the flag.
#[test]
fn what_the_c_calls_follows_the_flags_of_the_build() {
    let tmp = TempDir::new("in-build-flags");
    let (target, facts, plan) = tool(tmp.path(), "");
    assert_eq!(
        names(&target, &plan).into_iter().collect::<Vec<_>>(),
        ["fflush", "fprintf", "other_used", "stderr"]
    );
    let new = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let old = request(&target, &facts, &plan, "u-piece", false).expect("asked");
    let callees = |user: &str| {
        let title = "FUNCTIONS OF OTHER PIECES YOU MAY CALL";
        section(user, title).expect("callees").to_string()
    };
    for (name, there) in [
        ("other_used", true),
        ("other_never", false),
        ("other_windows", false),
        ("other_file", false),
    ] {
        assert!(callees(&old.user).contains(name), "{name}");
        assert_eq!(callees(&new.user).contains(name), there, "{name}");
    }

    // The file grant is held, by the source, and this build opens nothing:
    // one line, and the rest of the section for what the C does do.
    assert!(harness_core::grants::file_grant(
        &facts,
        plan.unit("u-piece").expect("the piece")
    ));
    let files = section(&new.user, "FILES").expect("the grant is held");
    assert!(
        files.starts_with(
            "[FILES]\nThis unit's C opens no file in this build. Its source names fopen, but \
             only in code this build leaves out"
        ),
        "{files}"
    );
    assert!(
        !files.contains("the ban on std::fs does not apply"),
        "{files}"
    );
    assert!(files.contains("std::io::stderr()"), "{files}");
    // C's library: what is really called, through a macro too.
    let library = section(&new.user, "C LIBRARY").expect("fflush of a stream");
    assert!(
        library.contains("uses these names of C's library: fflush, fprintf."),
        "{library}"
    );
    let library = section(&old.user, "C LIBRARY").expect("the source's list");
    for name in ["fopen", "fclose"] {
        assert!(library.contains(name), "{library}");
    }
    // The memory grant is the same: held, unused, and said so.
    let memory = section(&new.user, "MEMORY").expect("the grant is held");
    assert!(
        memory.contains("no memory from C's allocator in this build and gives none back. Its source names malloc, free"),
        "{memory}"
    );

    // With the flags, the same source does all of it.
    let tmp = TempDir::new("in-build-flags-on");
    let (target, facts, plan) = tool(tmp.path(), "\"-DWITH_FILE\", \"-DWITH_MEMORY\"");
    let new = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let files = section(&new.user, "FILES").expect("opens a file");
    assert!(
        files.starts_with("[FILES]\nThis unit's C opens files: fopen.\nFor this unit only"),
        "{files}"
    );
    assert!(callees(&new.user).contains("other_file"));
    assert!(!callees(&new.user).contains("other_never"));
    let memory = section(&new.user, "MEMORY").expect("takes memory");
    assert!(memory.contains(": malloc, free."), "{memory}");
}

/// A macro that stands for a private function shows the function; one that
/// nothing uses, another platform's, and one only an `if (0)` calls are not
/// listed; and a head is the one this build compiles.
#[test]
fn the_helpers_are_those_this_build_reaches() {
    let tmp = TempDir::new("in-build-helpers");
    let (target, facts, plan) = tool(tmp.path(), "");
    let new = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let helpers = section(&new.user, "HELPERS WRITTEN IN HEADERS").expect("helpers");
    let listed: Vec<&str> = helpers.lines().filter(|l| l.starts_with('"')).collect();
    assert_eq!(
        listed,
        [
            "\"inc/help.h: static inline unsigned help_isError(unsigned long code)\"",
            "\"inc/help.h: static inline int help_width(int wide)\"",
        ],
        "{helpers}"
    );
    let old = request(&target, &facts, &plan, "u-piece", false).expect("asked");
    let helpers = section(&old.user, "HELPERS WRITTEN IN HEADERS").expect("helpers");
    assert!(
        helpers.contains("help_width(void *handle, int wide)"),
        "{helpers}"
    );
    assert!(!helpers.contains("help_isError"), "{helpers}");
}

/// The "not compiled in this build" list names what this build has nowhere,
/// not a function it compiles as the file's own.
#[test]
fn a_function_made_private_by_a_flag_is_not_called_absent() {
    let tmp = TempDir::new("in-build-private");
    let (target, facts, plan) = tool(tmp.path(), "\"-DPRIVATE\"");
    let absent = |built: bool| -> Vec<String> {
        let asked = request(&target, &facts, &plan, "u-piece", built).expect("asked");
        let contract = section(&asked.user, "ABI CONTRACT").expect("contract");
        let from = contract.find("kind=\"not_built\"").expect("a list");
        let lines = contract[from..].lines().skip(1);
        lines
            .take_while(|l| l.starts_with('"'))
            .map(|l| l.trim_matches('"').to_string())
            .collect()
    };
    assert_eq!(absent(false), ["piece_step", "piece_windows"]);
    assert_eq!(absent(true), ["piece_windows"]);
}

/// The names under `not compiled in this build` of a request.
fn absent(user: &str) -> Vec<String> {
    let contract = section(user, "ABI CONTRACT").expect("contract");
    let Some(from) = contract.find("kind=\"not_built\"") else {
        return Vec::new();
    };
    let lines = contract[from..].lines().skip(1);
    lines
        .take_while(|l| l.starts_with('"'))
        .map(|l| l.trim_matches('"').to_string())
        .collect()
}

/// The question for a piece's test program tells the same facts as the one
/// for its Rust, from the same answer of the compiler: which functions this
/// build has nowhere, whether its C opens files, takes memory; and with the
/// flags that turn the code on, the question is what the source alone gives.
#[test]
fn the_two_questions_of_a_piece_tell_the_same_build() {
    let tmp = TempDir::new("in-build-driver");
    let (target, facts, plan) = tool(tmp.path(), "\"-DPRIVATE\"");
    let rust = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let test = driver_request(&target, &facts, &plan, "u-piece", true);
    assert_eq!(absent(&test), ["piece_windows"]);
    assert_eq!(absent(&test), absent(&rust.user));
    let files = section(&test, "DRIVER FILES").expect("the grant is held");
    for words in [
        "This unit's C opens no file in this build. Its source names fopen, but only in code this \
         build leaves out",
        "It does use C's streams",
        "for that alone the contract's rule against files is lifted",
    ] {
        assert!(files.contains(words), "{words}: {files}");
    }
    let memory = section(&test, "DRIVER MEMORY").expect("the grant is held");
    assert!(
        memory.starts_with(
            "[DRIVER MEMORY]\nThis unit's C takes no memory from C's allocator in this build and \
             gives none back. Its source names malloc, free, but only in code this build leaves out"
        ) && memory.ends_with("So the driver has no block to release for the unit."),
        "{memory}"
    );
    assert!(section(&test, "DRIVER LIMITS").is_none(), "{test}");
    let old = driver_request(&target, &facts, &plan, "u-piece", false);
    assert_eq!(absent(&old), ["piece_step", "piece_windows"]);
    assert!(old.contains("[DRIVER FILES]\nThis unit's C reads and writes files"));

    let tmp = TempDir::new("in-build-driver-on");
    let (target, facts, plan) = tool(
        tmp.path(),
        "\"-DPRIVATE\", \"-DWITH_FILE\", \"-DWITH_MEMORY\"",
    );
    let new = driver_request(&target, &facts, &plan, "u-piece", true);
    let old = driver_request(&target, &facts, &plan, "u-piece", false);
    let list = "\"piece_step\"\n";
    assert!(!new.contains(list));
    // But for `assert`: the rule, and what the compiled C says of it.
    let from = old
        .find(" Where the C or one of its headers defines assert")
        .unwrap();
    let to = old.find(" The optimisation level is").unwrap();
    let says = " As the judge compiles this piece's C, no assert() in it checks anything.";
    let old = format!("{}{says}{}", &old[..from], &old[to..]);
    assert_eq!(new, old.replacen(list, "", 1));
}

/// A confirmed hazard is told wherever it lies; one in lines this build
/// leaves out says so.
#[test]
fn a_hazard_in_code_left_out_says_so() {
    let tmp = TempDir::new("in-build-hazard");
    let (target, facts, plan) = tool(tmp.path(), "");
    let line = |text: &str| {
        let at = PIECE_C.lines().position(|l| l.contains(text));
        at.expect("a line") as u32 + 1
    };
    let hazard = |category: &str, line: u32| Finding {
        id: "f-0123456789abcdef".into(),
        detector: "oracle".into(),
        category: category.into(),
        severity: "high".into(),
        blocker: false,
        human_mandatory: true,
        file: "lib/piece.c".into(),
        file_hash: "blake3:0".into(),
        span: (line, line),
        occurrence: 0,
        message: String::new(),
        evidence: String::new(),
    };
    let (out, there) = (line("other_never(v)"), line("return piece_step"));
    let hazards = [hazard("ub-reliance", out), hazard("impl-contract", there)];
    let asked = |built: bool| {
        let asked = request_with(&target, &facts, &plan, "u-piece", built, &hazards);
        let user = asked.expect("asked").user;
        let hazards = section(&user, "HAZARDS").expect("hazards");
        hazards
            .lines()
            .filter(|l| l.starts_with("- "))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let first = format!("- impl-contract lib/piece.c:{there}-{there}");
    let second = format!("- ub-reliance lib/piece.c:{out}-{out}");
    assert_eq!(asked(false), [first.clone(), second.clone()]);
    let second = format!("{second} (this build does not compile these lines)");
    assert_eq!(asked(true), [first, second]);
}

/// Whether an `assert` checks is what the compiled C says: under a header
/// that makes it do nothing, once `<assert.h>` is read after that header,
/// and with NDEBUG in the build. The Rust's question and the test program's
/// say the same.
#[test]
fn whether_an_assert_checks_is_read_from_the_compiled_c() {
    let quiet = "#ifndef HELP_H\n#define HELP_H\n#define assert(c) ((void)0)\n#endif\n";
    let piece = |second: &str| {
        format!(
            "#include \"help.h\"\n#include \"other.h\"\n\
             static int early(int v) {{ assert(v != 76); return v; }}\n{second}\
             int piece(int v) {{ assert(v != 77); return early(other_used(v)); }}\n"
        )
    };
    let real = "#include <assert.h>\n";
    let asked = |tag: &str, flags: &str, header: &str, second: &str| {
        let tmp = TempDir::new(tag);
        let (target, _, plan) = tool(tmp.path(), flags);
        write(&tmp.path().join("inc/help.h"), header);
        write(&tmp.path().join("lib/piece.c"), &piece(second));
        let facts = harness_scan::CFrontend.scan(&target).expect("scan");
        let unit = plan.unit("u-piece").expect("the piece");
        let built = harness_oracle::in_build(&target, unit).expect("asked");
        let built = built.expect("compiled");
        let build = |user: &str| {
            let text = section(user, "BUILD AND MACHINE").expect("the build");
            text.to_string()
        };
        let rust = request(&target, &facts, &plan, "u-piece", true).expect("asked");
        let test = driver_request(&target, &facts, &plan, "u-piece", true);
        assert_eq!(build(&rust.user), build(&test));
        (built, build(&test))
    };
    // The header's own, then the C library's: one function checks.
    let (built, says) = asked("in-build-assert-both", "", quiet, real);
    assert_eq!(built.asserts(), Some(true), "{:?}", built.names);
    assert_eq!(built.asserting, ["piece".to_string()].into());
    assert!(
        says.contains("assert() of <assert.h> checks its condition, in piece: a failed one")
            && says.contains("outside them is the one the C or one of its headers defines itself"),
        "{says}"
    );
    // The header's own alone.
    let (built, says) = asked("in-build-assert-own", "", quiet, "");
    assert_eq!(built.asserts(), Some(false), "{:?}", built.names);
    assert!(built.asserting.is_empty());
    assert!(
        says.contains("no assert() of <assert.h> that can fail"),
        "{says}"
    );
    // The C library's under NDEBUG.
    let header = "#ifndef HELP_H\n#define HELP_H\n#include <assert.h>\n#endif\n";
    let (built, says) = asked("in-build-assert-ndebug", "\"-DNDEBUG\"", header, "");
    assert_eq!(built.asserts(), Some(false), "{:?}", built.names);
    assert!(
        says.contains("no assert() in it checks anything."),
        "{says}"
    );
    let (built, _) = asked("in-build-assert-all", "", header, "");
    assert_eq!(built.asserting.len(), 2, "{:?}", built.asserting);
}

/// What the C gets from outside the project (zstd prints `_POSIX_VERSION`
/// and its file's name) is in the question for the Rust, with the value it
/// has as built; and the test program's question names the lines that ask for
/// a memory checker.
#[test]
fn the_values_from_outside_the_project_are_in_the_question() {
    let tmp = TempDir::new("in-build-outside");
    let (target, _, plan) = tool(tmp.path(), "");
    let help = "#ifndef HELP_H\n#define HELP_H\n#include <errno.h>\n#include <limits.h>\n\
                #define STAMP _POSIX_VERSION\n#define WHERE __FILE__\n\
                #ifdef __SANITIZE_ADDRESS__\n#define CHECKED 1\n#endif\n\
                static inline const char *help_where(void) { return __FILE__; }\n#endif\n";
    write(&tmp.path().join("inc/help.h"), help);
    write(
        &tmp.path().join("lib/piece.c"),
        "#include <stdio.h>\n#include <unistd.h>\n#include \"help.h\"\n#include \"other.h\"\n\
         /* ERANGE is not used */\n\
         int piece(int v) {\n\
         #ifndef CHECKED\n  v += 0;\n#endif\n\
         \x20 if (v == INT_MAX) return EINTR;\n\
         \x20 fprintf(stderr, \"%s %s %ld\\n\", WHERE, help_where(), (long)STAMP);\n\
         \x20 return other_used(v);\n}\n",
    );
    let facts = harness_scan::CFrontend.scan(&target).expect("scan");
    let unit = plan.unit("u-piece").expect("the piece");
    let built = harness_oracle::in_build(&target, unit).expect("asked");
    let built = built.expect("compiled");
    let value = |name: &str| built.outside.get(name).map(String::as_str);
    assert_eq!(value("INT_MAX"), Some("2147483647"));
    assert_eq!(value("EINTR"), Some("4"));
    let posix = value("_POSIX_VERSION").expect("its value");
    assert!(posix.starts_with("20") && posix.ends_with('L'), "{posix}");
    // Not used, a pointer, and the project's own.
    for name in ["ERANGE", "stderr", "STAMP", "INT_MIN"] {
        assert_eq!(value(name), None, "{name}");
    }
    assert_eq!(
        built.file_names,
        named(&[
            ("inc/help.h", &["inc/help.h"], false),
            ("lib/piece.c", &["lib/piece.c"], false)
        ])
    );

    let rust = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let says = section(&rust.user, "BUILD AND MACHINE").expect("the build");
    for words in [
        "- EINTR = 4\n",
        "- INT_MAX = 2147483647\n",
        &format!("- _POSIX_VERSION = {posix}\n"),
        "__FILE__ in lib/piece.c stands for \"lib/piece.c\" as the judge compiles the C here.",
        "__FILE__ in inc/help.h stands for \"inc/help.h\" as the judge compiles the C here.",
    ] {
        assert!(says.contains(words), "{words}: {says}");
    }
    // `stderr` is a macro here with no plain value: it is in no line, and the
    // list does not read as a whole one.
    assert!(!says.contains("- stderr"), "{says}");
    assert!(
        says.contains("A macro not listed here is one whose value could not be told.\n"),
        "{says}"
    );
    let root = target.root.to_string_lossy().into_owned();
    assert!(!rust.user.contains(&root), "{says}");
    // Nothing to say when the compiler was not asked.
    let old = request(&target, &facts, &plan, "u-piece", false).expect("asked");
    assert!(!old.user.contains("EINTR = 4"));

    let test = driver_request(&target, &facts, &plan, "u-piece", true);
    let says = section(&test, "BUILD AND MACHINE").expect("the build");
    assert!(says.contains("lib/piece.c:7 (CHECKED)."), "{says}");
    assert!(
        says.contains(
            "__FILE__ in lib/piece.c stands for \"lib/piece.c\" as the judge compiles the C here."
        ),
        "{says}"
    );
    assert!(!says.contains("EINTR"), "{says}");
}

/// A file that includes itself by `#include __FILE__` is found by its full
/// path only: such C is built as ever, and both writers are told.
#[test]
fn c_that_includes_itself_is_still_built() {
    let tmp = TempDir::new("in-build-itself");
    let (target, _, plan) = tool(tmp.path(), "");
    write(
        &tmp.path().join("inc/help.h"),
        "#ifndef HELP_AGAIN\n#define HELP_AGAIN\n#define ITSELF __FILE__ /* again */\n\
         # include ITSELF\n#else\n\
         static inline int help_width(int v) { return v * 2; }\n#endif\n",
    );
    write(
        &tmp.path().join("lib/piece.c"),
        "#include \"help.h\"\nconst char *piece_name = __FILE__;\n\
         int piece(int v) { return help_width(v); }\n",
    );
    let unit = plan.unit("u-piece").expect("the piece");
    let built = harness_oracle::in_build(&target, unit).expect("asked");
    let built = built.expect("it compiles");
    assert_eq!(built.helpers.len(), 1, "{built:?}");
    assert_eq!(built.file_names, named(&[("lib/piece.c", &[], true)]));

    // A name the header holds in a form no search finds (here: made a string
    // once more) is said to be used, and not to be read.
    write(
        &tmp.path().join("inc/help.h"),
        "#ifndef HELP_AGAIN\n#define HELP_AGAIN\n#include __FILE__\n#else\n\
         #define TEXT_(x) #x\n#define TEXT(x) TEXT_(x)\n\
         static inline int help_width(int v) { return v + (int)sizeof(TEXT(__FILE__)); }\n\
         #endif\n",
    );
    let built = harness_oracle::in_build(&target, unit).expect("asked");
    assert_eq!(
        built.expect("it compiles").file_names,
        named(&[("inc/help.h", &[], false), ("lib/piece.c", &[], true)])
    );

    // A macro that stands for another file is no such thing.
    write(
        &tmp.path().join("inc/help.h"),
        "static inline int help_width(int v) { return v * 2; }\n",
    );
    write(
        &tmp.path().join("lib/piece.c"),
        "#define HELP_H \"help.h\"\n#include HELP_H\nconst char *piece_name = __FILE__;\n\
         int piece(int v) { return help_width(v); }\n",
    );
    let built = harness_oracle::in_build(&target, unit).expect("asked");
    let built = built.expect("it compiles");
    let from_root = named(&[("lib/piece.c", &["lib/piece.c"], false)]);
    assert_eq!(built.file_names, from_root);
}

/// The same C, itself included by `__BASE_FILE__`, by a macro that is only
/// another macro's name, or by one the configuration defines: with the
/// project's folder taken out of those names the include finds nothing.
#[test]
fn c_that_includes_itself_by_another_name_is_still_built() {
    for (tag, flag, define, include) in [
        ("base", "", "", "__BASE_FILE__"),
        (
            "chain",
            "",
            "#define ITSELF AGAIN_FILE\n#define AGAIN_FILE __FILE__\n",
            "ITSELF",
        ),
        ("flag", "\"-DITSELF=__FILE__\"", "", "ITSELF"),
    ] {
        let tmp = TempDir::new(&format!("in-build-itself-{tag}"));
        let (target, _, plan) = tool(tmp.path(), flag);
        write(
            &tmp.path().join("lib/piece.c"),
            &format!(
                "#ifndef AGAIN\n#define AGAIN\n{define}#include {include}\n#else\n\
                 const char *piece_name = __FILE__;\n\
                 int piece(int v) {{ return v * 2; }}\n#endif\n"
            ),
        );
        let unit = plan.unit("u-piece").expect("the piece");
        let built = harness_oracle::in_build(&target, unit).expect("asked");
        let built = built.unwrap_or_else(|| panic!("{tag}: it does not compile"));
        assert_eq!(
            built.file_names,
            named(&[("lib/piece.c", &[], true)]),
            "{tag}"
        );
    }
}

/// What `__FILE__` is, by file: its names, and whether it is the full path.
fn named(of: &[(&str, &[&str], bool)]) -> BTreeMap<String, FileName> {
    of.iter()
        .map(|(file, names, full_path)| {
            let names = names.iter().map(|n| n.to_string()).collect();
            let full_path = *full_path;
            (file.to_string(), FileName { names, full_path })
        })
        .collect()
}

/// `__FILE__` is told as this build has it, not as the file's path would
/// have it: generated C names the file it was made from, a header the way it
/// was asked for, and a `.c` file reached by an include is a file like any
/// other.
#[test]
fn what_file_stands_for_is_what_the_compiler_printed() {
    let tmp = TempDir::new("in-build-line");
    let (target, _, plan) = tool(tmp.path(), "");
    write(
        &tmp.path().join("lib/deep/impl.c"),
        "static const char *impl_name(void) { return __FILE__; }\n",
    );
    write(
        &tmp.path().join("inc/help.h"),
        "#line 3 \"help.in\"\n\
         static inline const char *help_where(void) { return __FILE__; }\n",
    );
    write(
        &tmp.path().join("lib/piece.c"),
        "#include \"./deep/impl.c\"\n#include \"help.h\"\n\
         #line 12 \"parser.y\"\n\
         const char *piece_name(int v) {\n\
         \x20 return v ? __FILE__ : v > 1 ? impl_name() : help_where();\n}\n\
         int piece(int v) { return piece_name(v)[0]; }\n",
    );
    let facts = harness_scan::CFrontend.scan(&target).expect("scan");
    let unit = plan.unit("u-piece").expect("the piece");
    let built = harness_oracle::in_build(&target, unit).expect("asked");
    let mut names = built.expect("compiled").file_names;
    // Which spelling is the compiler's own affair.
    let spelt = names.remove("lib/deep/impl.c").expect("a file it includes");
    assert!(!spelt.full_path && spelt.names.len() == 1, "{spelt:?}");
    assert!(spelt.names.iter().all(|n| n.ends_with("deep/impl.c")));
    assert_eq!(
        names,
        named(&[
            ("inc/help.h", &["help.in"], false),
            ("lib/piece.c", &["parser.y"], false)
        ])
    );
    let rust = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let says = section(&rust.user, "BUILD AND MACHINE").expect("the build");
    assert!(
        says.contains("__FILE__ in lib/piece.c stands for \"parser.y\" as the judge"),
        "{says}"
    );
    assert!(!says.contains("stands for \"lib/piece.c\""), "{says}");

    // Used above the `#line` too, it is no one name.
    let c = std::fs::read_to_string(tmp.path().join("lib/piece.c")).expect("read");
    write(
        &tmp.path().join("lib/piece.c"),
        &format!("const char *piece_above = __FILE__;\n{c}"),
    );
    let rust = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let says = section(&rust.user, "BUILD AND MACHINE").expect("the build");
    assert!(
        says.contains("__FILE__ in lib/piece.c is not one name")
            && says.contains("it stands for \"lib/piece.c\", \"parser.y\", in one place"),
        "{says}"
    );
}

/// Where the flag cannot be given (here: `=` in the project's path; a
/// compiler that does not know it ends in the same place), `__FILE__` is this
/// computer's path: the Rust's writer is told what to print, and the test
/// program's to keep it out of what is printed.
#[test]
fn where_file_cannot_be_named_from_the_root_both_writers_are_told() {
    let tmp = TempDir::new("in-build-equals");
    let root = tmp.path().join("a=b");
    let (target, _, plan) = tool(&root, "");
    write(
        &root.join("inc/help.h"),
        "static inline const char *help_where(void) { return __FILE__; }\n",
    );
    write(
        &root.join("lib/piece.c"),
        "#include <stdio.h>\n#include \"help.h\"\n#include \"other.h\"\n\
         int piece(int v) {\n\
         \x20 if (v > 9) fprintf(stderr, \"%s%s\\n\", __FILE__, help_where());\n\
         \x20 return other_used(v);\n}\n",
    );
    let facts = harness_scan::CFrontend.scan(&target).expect("scan");
    let rust = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let says = section(&rust.user, "BUILD AND MACHINE").expect("the build");
    assert!(
        says.contains("__FILE__ in lib/piece.c stands for the full path the judge hands")
            && says.contains("write \"lib/piece.c\", and say so in your notes."),
        "{says}"
    );
    assert!(
        says.contains("__FILE__ in inc/help.h stands for the full path the judge hands"),
        "{says}"
    );
    let test = driver_request(&target, &facts, &plan, "u-piece", true);
    let says = section(&test, "BUILD AND MACHINE").expect("the build");
    assert!(
        says.contains("Leave out every call that makes the unit print a message holding __FILE__"),
        "{says}"
    );
}

/// C the compiler refuses is asked about from its source, and the request
/// says that its lists are.
#[test]
fn a_piece_the_compiler_refuses_is_told_from_its_source() {
    let tmp = TempDir::new("in-build-refused");
    let (target, facts, plan) = tool(tmp.path(), "\"-Dpiece=1\"");
    let unit = plan.unit("u-piece").expect("the piece");
    assert_eq!(
        harness_oracle::in_build(&target, unit).expect("asked"),
        None
    );
    let new = request(&target, &facts, &plan, "u-piece", true).expect("asked");
    let old = request(&target, &facts, &plan, "u-piece", false).expect("asked");
    let build = section(&new.user, "BUILD AND MACHINE").expect("the build");
    let added = "The C compiler could not say which of this unit's C this build compiles";
    assert!(build.contains(added), "{build}");
    let without: String = new
        .user
        .split_inclusive('\n')
        .filter(|l| !l.starts_with(added))
        .collect();
    assert_eq!(without, old.user);
}

/// The requests of every piece of a COPY of a project already on this
/// computer, `<piece>.old.txt` without the compiler's answer and
/// `<piece>.new.txt` with it, written into an existing folder:
/// `RUHARNESS_REQUESTS_OF=<project>:<tool>:<folder>[:<piece>]`. Not a check: they are
/// for a person to compare. It leaves an unfinished attempt per request in
/// the copy, and no model is asked.
#[test]
#[ignore = "writes a real project's requests, for a person to compare"]
fn write_a_real_projects_requests() {
    let of = std::env::var("RUHARNESS_REQUESTS_OF").expect("RUHARNESS_REQUESTS_OF");
    let parts: Vec<&str> = of.split(':').collect();
    let target = TargetContext::open(Path::new(parts[0]), Some(parts[1])).expect("target");
    let ledger = Ledger::of(&target);
    let plan = Plan::load(&ledger.plan_path()).expect("plan");
    let facts = Facts::load(&ledger.facts_path()).expect("facts");
    let asked = |id: &str| parts.get(3).is_none_or(|piece| *piece == id);
    for unit in plan.units.iter().filter(|u| asked(&u.id)) {
        for (built, name) in [(false, "old"), (true, "new")] {
            match request(&target, &facts, &plan, &unit.id, built) {
                Ok(request) => {
                    let out = Path::new(parts[2]).join(format!("{}.{name}.txt", unit.id));
                    std::fs::write(&out, request.user).expect("written");
                }
                Err(e) => println!("{} ({name}): {e}", unit.id),
            }
        }
    }
}
