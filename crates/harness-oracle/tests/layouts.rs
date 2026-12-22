//! The C compiler's sizes and offsets (`[LAYOUTS]`), with a real compiler:
//! what the probe says against what a C program says of itself under the
//! same flags; what the numbers do in a crate; and a wrong mirror's build
//! error reaching the model, which then puts it right.

mod common;

use common::{write, TempDir};
use harness_core::config::TargetContext;
use harness_core::facts::{FileRecord, SymbolRecord};
use harness_core::layouts::{FieldPlace, Layouts};
use harness_core::ledger::Ledger;
use harness_core::plan::Plan;
use harness_core::traits::{
    CompletionRequest, CompletionResponse, OracleStrategy, ProviderAdapter,
};
use harness_core::{Error, Facts, Unit};
use harness_llm::emission::{render_files, END_SENTINEL};
use harness_llm::{run_migration, CompilerProbe, MigrateParams, ResolvedProvider};
use harness_oracle::CAbiDifferential;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

const TOOL: &str = "t-shapes";

/// Every shape a layout takes: a member with no name in one with no name,
/// a type with no name in an array, a union, bit-fields, an array of no
/// stated length, one of the computer's own types, a field and a whole type
/// that this build switches off or widens, and a type the compiler lets
/// nobody use.
const SHAPES_H: &str = "#ifndef SHAPES_H\n#define SHAPES_H\n\
#include <pthread.h>\n#include <stddef.h>\n\
typedef unsigned char BYTE;\n\
typedef struct { BYTE tag; double weight; } Inner;\n\
typedef struct shape_s {\n\
  BYTE kind;\n\
  union { int whole; struct { char low; short high; }; };\n\
  Inner grid[2][3];\n\
  struct { short x, y; } at[WIDTH];\n\
  unsigned on : 1, level : 5;\n\
#ifdef TRACED\n  long long traced;\n#endif\n\
  pthread_mutex_t lock;\n\
  struct shape_s *next;\n\
} Shape;\n\
typedef union { char c; long long l; BYTE bytes[13]; } Any;\n\
typedef struct { int count; short tail[]; } Open;\n\
#if WIDTH > 100\ntypedef struct { int never; } Never;\n#endif\n\
typedef struct { int a; } Gone __attribute__((unavailable(\"no longer\")));\n\
int shape_sum(const Shape *s, const Any *a, const Open *o);\n\
#endif\n";

const SHAPES_C: &str = "#include \"shapes.h\"\n\
#if WIDTH > 100\nint never(Never n) { return n.never; }\n#endif\n\
__attribute__((unavailable)) void old(Gone *g);\n\
int shape_sum(const Shape *s, const Any *a, const Open *o) {\n\
  if (s->next != NULL) s = s->next;\n\
  return s->kind + s->whole + (int)s->level + s->at[1].y + a->c + o->count + o->tail[0]\n\
    + s->grid[1][2].tag;\n\
}\n";

const DRIVER_C: &str = "#include <stdio.h>\n#include <string.h>\n#include \"shapes.h\"\n\
static Shape s;\n\
static union { Open o; char room[64]; } open_;\n\
int main(void) {\n  Any a; int i;\n  memset(&a, 0, sizeof a);\n\
  for (i = 0; i < 60; i++) {\n    s.kind = (BYTE)i; s.whole = i * 3; s.level = i % 32;\n\
    s.at[1].y = (short)(i - 7); s.grid[1][2].tag = (BYTE)(i / 2); a.c = (char)(i % 5);\n\
    open_.o.count = -i; open_.o.tail[0] = (short)(i * 11);\n\
    printf(\"%d\\n\", shape_sum(&s, &a, &open_.o));\n  }\n  return 0;\n}\n";

/// A mapped tool of one piece, built under `flags`, with no Rust yet.
fn tool(root: &Path, flags: &str) -> (TargetContext, Facts, Plan) {
    let ledger = format!("migration/tools/{TOOL}");
    write(
        &root.join(&ledger).join("harness.toml"),
        &format!(
            "schema_version = 2\n\n[target]\nname = \"shapes\"\n\
             files = [{{ path = \"lib/shapes.c\", include_dirs = [\"inc\"] }}]\n\
             configuration = {{ name = \"make\", from = \"stated\", flags = [{flags}] }}\n\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n"
        ),
    );
    write(&root.join("inc/shapes.h"), SHAPES_H);
    write(&root.join("lib/shapes.c"), SHAPES_C);
    let unit_dir = format!("{ledger}/units/u-shapes");
    write(&root.join(&unit_dir).join("driver.c"), DRIVER_C);
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.into(),
        hash: harness_core::hash::file_hash(&root.join(path)).expect("hashed"),
        includes: includes.iter().map(|s| (*s).to_string()).collect(),
    };
    let facts = Facts {
        frontend: "c-tree-sitter".into(),
        files: vec![
            file("inc/shapes.h", &[]),
            file("lib/shapes.c", &["inc/shapes.h"]),
        ],
        symbols: vec![SymbolRecord {
            name: "shape_sum".into(),
            kind: "function".into(),
            file: "lib/shapes.c".into(),
            visibility: "public".into(),
            signature: String::new(),
            span: (1, 1),
        }],
        ..Facts::default()
    };
    facts
        .store(&root.join(&ledger).join("facts.jsonl"))
        .expect("facts stored");
    write(
        &root.join(&ledger).join("plan.toml"),
        &format!(
            "schema_version = 1\n\n[[unit]]\nid = \"u-shapes\"\nstatus = \"pending\"\n\
             files = [\"lib/shapes.c\"]\nsymbols = [\"shape_sum\"]\n\
             interface = [\"int shape_sum(const Shape *s, const Any *a, const Open *o)\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"{unit_dir}/driver.c\"\nrust_crate = \"shapes_rs\"\n\
             replaces = [\"lib/shapes.c\"]\n"
        ),
    );
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::open(root, Some(TOOL)).expect("tool loads");
    let plan = Plan::load(&Ledger::of(&target).plan_path()).expect("plan loads");
    (target, facts, plan)
}

fn unit(plan: &Plan) -> &Unit {
    plan.unit("u-shapes").expect("the piece")
}

/// The numbers a C program built with `flags` prints of itself: every
/// `sizeof`, `_Alignof` and `offsetof` of `layouts`, by the words C uses.
fn as_c_says(root: &Path, flags: &[&str], layouts: &Layouts) -> BTreeMap<String, u64> {
    let mut lines = String::new();
    let mut say = |key: String, value: String| {
        lines.push_str(&format!(
            "  printf(\"{key} %llu\\n\", (unsigned long long)({value}));\n"
        ));
    };
    for ty in &layouts.types {
        // The one type here that C gives no name.
        let c = match ty.name.as_str() {
            "Shape__at" => "__typeof__(((Shape *)0)->at[0])",
            name => name,
        };
        say(ty.name.clone(), format!("sizeof({c})"));
        say(format!("{} align", ty.name), format!("_Alignof({c})"));
        for f in ty.fields.iter().flatten() {
            let FieldPlace::At { size, .. } = f.place else {
                continue;
            };
            let key = format!("{}.{}", ty.name, f.name);
            say(key.clone(), format!("offsetof({c}, {})", f.name));
            if size.is_some() {
                say(
                    format!("{key} size"),
                    format!("sizeof((({c} *)0)->{})", f.name),
                );
            }
        }
    }
    for (name, _) in &layouts.plain {
        say(format!("plain {name}"), format!("sizeof({name})"));
    }
    let main_c = root.join("said.c");
    write(
        &main_c,
        &format!(
            "#include <stdio.h>\n#include \"shapes.h\"\nint main(void) {{\n{lines}  return 0;\n}}\n"
        ),
    );
    let program = root.join("said");
    let built = Command::new("cc")
        .args(flags)
        .arg(format!("-I{}", root.join("inc").display()))
        .arg("-o")
        .arg(&program)
        .arg(&main_c)
        .output()
        .expect("cc runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let said = Command::new(&program).output().expect("it runs");
    String::from_utf8(said.stdout)
        .expect("text")
        .lines()
        .map(|l| {
            let (key, n) = l.rsplit_once(' ').expect("a number");
            (key.to_string(), n.parse().expect("a number"))
        })
        .collect()
}

/// The same numbers as [`as_c_says`], from the probe's answer.
fn as_asked(layouts: &Layouts) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for ty in &layouts.types {
        out.insert(ty.name.clone(), ty.size);
        out.insert(format!("{} align", ty.name), ty.align);
        for f in ty.fields.iter().flatten() {
            if let FieldPlace::At { offset, size } = f.place {
                let key = format!("{}.{}", ty.name, f.name);
                if let Some(size) = size {
                    out.insert(format!("{key} size"), size);
                }
                out.insert(key, offset);
            }
        }
    }
    for (name, size) in &layouts.plain {
        out.insert(format!("plain {name}"), *size);
    }
    out
}

#[test]
fn the_probe_says_what_a_c_program_says_of_itself() {
    let mut lock_at = Vec::new();
    for flags in [
        &["-DWIDTH=2"][..],
        &["-DWIDTH=9", "-DTRACED"],
        &["-DWIDTH=101"],
    ] {
        let tmp = TempDir::new("layouts-said");
        let quoted: Vec<String> = flags.iter().map(|f| format!("\"{f}\"")).collect();
        let (target, _, plan) = tool(tmp.path(), &quoted.join(", "));
        let layouts = harness_oracle::layouts(&target, unit(&plan))
            .expect("asked")
            .expect("the compiler took the C");
        let names: Vec<&str> = layouts.types.iter().map(|t| t.name.as_str()).collect();
        let mut listed = vec![
            "pthread_mutex_t",
            "Inner",
            "Shape",
            "Shape__at",
            "Any",
            "Open",
        ];
        // Switched off by an `#if` in every build but the widest.
        if flags == ["-DWIDTH=101"] {
            listed.push("Never");
        }
        assert_eq!(names, listed, "{flags:?}");
        let numbers = as_asked(&layouts);
        assert!(numbers.len() > 40, "{numbers:?}");
        assert_eq!(numbers, as_c_says(tmp.path(), flags, &layouts), "{flags:?}");
        // The type the compiler lets nobody use cost only itself.
        assert_eq!(layouts.left_out, ["Gone"]);
        let shape = layouts.types[2].fields.as_ref().expect("its fields");
        let place = |name: &str| shape.iter().find(|f| f.name == name).map(|f| f.place);
        assert_eq!(place("on"), Some(FieldPlace::Bits));
        assert_eq!(place("traced").is_some(), flags.contains(&"-DTRACED"));
        assert!(shape.iter().any(|f| f.name == "high" && f.in_unnamed));
        assert_eq!(layouts.types[0].fields, None, "a system type, by its size");
        lock_at.push(numbers["Shape.lock"]);
    }
    assert!(
        lock_at[0] < lock_at[1] && lock_at[1] < lock_at[2],
        "the numbers follow the flags: {lock_at:?}"
    );
}

/// C the compiler refuses gets no numbers, and says so.
#[test]
fn c_the_compiler_refuses_has_no_layouts() {
    let tmp = TempDir::new("layouts-refused");
    // Without `-DWIDTH` the header does not compile.
    let (target, _, plan) = tool(tmp.path(), "");
    assert_eq!(harness_oracle::layouts(&target, unit(&plan)).unwrap(), None);
}

/// The numbers for the crate tests below: `SHAPES_H` under `-DWIDTH=2`.
fn sample_module(root: &Path) -> String {
    let (target, _, plan) = tool(root, "\"-DWIDTH=2\"");
    let layouts = harness_oracle::layouts(&target, unit(&plan))
        .expect("asked")
        .expect("taken");
    harness_llm::layouts::module(&layouts).expect("types")
}

/// `Shape` as this build lays it out on macOS and Linux alike: the lock is
/// an opaque block, whose size the C compiler gives.
fn shape_rs(lock: u64, grid: &str) -> String {
    format!(
        "#[repr(C)]\npub struct Node {{\n    pub kind: u8,\n    pub whole: i32,\n    \
         {grid}\n    pub at: [Point; 2],\n    pub _bits: u32,\n    pub lock: Lock,\n    \
         pub next: *const Node,\n}}\n\
         crate::layout::check!(Node as Shape {{ kind, whole, cells: grid, at, lock, next }});\n\
         #[repr(C)]\n#[derive(Clone, Copy)]\npub struct Inner {{ pub tag: u8, pub weight: f64 }}\n\
         crate::layout::check!(Inner {{ tag, weight }});\n\
         #[repr(C)]\n#[derive(Clone, Copy)]\npub struct Point {{ pub x: i16, pub y: i16 }}\n\
         crate::layout::check!(Point as Shape__at {{ x, y }});\n\
         #[repr(C, align(8))]\npub struct Lock {{ _bytes: [u8; {lock}] }}\n\
         crate::layout::check!(Lock as pthread_mutex_t {{}});\n"
    )
}

const RIGHT_GRID: &str = "pub cells: [[Inner; 3]; 2],";
/// One row short: the fields after it lie 48 bytes early.
const WRONG_GRID: &str = "pub cells: [[Inner; 3]; 1],";

/// The size of a lock here, by the C compiler.
fn lock_size(module: &str) -> u64 {
    let at = module.find("pub mod pthread_mutex_t {").expect("listed");
    let numbers = module[at..].split("= [").nth(1).expect("its size");
    numbers
        .split(',')
        .next()
        .and_then(|n| n.parse().ok())
        .expect("a number")
}

/// The check itself, by the Rust compiler: what builds, and the words of
/// each refusal.
#[test]
fn the_check_builds_a_right_mirror_and_names_what_is_wrong_in_another() {
    let tmp = TempDir::new("layouts-check");
    let module = sample_module(tmp.path());
    let lock = lock_size(&module);
    let build = |rust: &str| -> Result<(), String> {
        let src = tmp.path().join("src");
        write(&src.join("layout.rs"), &module);
        write(&src.join("logic.rs"), rust);
        write(
            &src.join("lib.rs"),
            &format!(
                "#[forbid(unsafe_code)] mod logic;\n{}",
                harness_llm::layouts::LAYOUT_LIB_LINE
            ),
        );
        let ran = Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "rlib", "--emit"])
            .arg(format!(
                "metadata={}",
                tmp.path().join("lib.rmeta").display()
            ))
            .arg(src.join("lib.rs"))
            .output()
            .expect("rustc runs");
        if ran.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&ran.stderr).into_owned())
        }
    };
    build(&shape_rs(lock, RIGHT_GRID)).expect("the right mirror builds");
    for right in [
        // A type that stops early; one inside a member C gives no name;
        // a union; a tail of no stated length; one of nothing listed.
        "#[repr(C)] pub struct Early { kind: u8, whole: i32 }\n\
         crate::layout::check!(Early as prefix of Shape { kind, whole });\n",
        "#[repr(C)] pub struct Early { kind: u8, part: Part }\n\
         crate::layout::check!(Early as prefix of Shape { kind, part.low: low, part.high: high });\n\
         #[repr(C, align(4))] pub struct Part { low: u8, high: i16 }\n\
         crate::layout::not_listed!(Part);\n",
        // A union on its own, and one in a struct, read through by path.
        "#[repr(C)] pub union Any { c: i8, l: i64, bytes: [u8; 13] }\n\
         crate::layout::check!(Any { c, l, bytes });\n\
         #[repr(C)] pub struct Early { kind: u8, part: Part }\n\
         crate::layout::check!(Early as prefix of Shape {\n\
           kind, part.all: whole, part.half.low: low, part.half.high: high });\n\
         #[repr(C)] pub union Part { all: i32, half: Half }\n\
         #[repr(C)] #[derive(Clone, Copy)] pub struct Half { low: i8, high: i16 }\n\
         crate::layout::not_listed!(Part);\ncrate::layout::not_listed!(Half);\n",
        // Fields that own, lock, borrow or point.
        "use std::{cell::Cell, sync::Mutex};\n\
         #[repr(C)] pub struct Inner<'a> { tag: Cell<bool>, weight: &'a u64 }\n\
         crate::layout::check!(Inner { tag, weight });\n\
         #[repr(C)] pub struct Early { kind: Mutex<()>, whole: Option<Box<u8>> }\n\
         crate::layout::not_listed!(Early);\n",
        // A field left out of the line under a `_` name still has its place
        // held by the ones after it.
        "#[repr(C)] pub struct Inner { _t: u8, weight: f64 }\n\
         crate::layout::check!(Inner { weight });\n",
        "#[repr(C)] pub struct Open { count: i32, tail: [i16; 0] }\n\
         crate::layout::check!(Open { count, tail });\n",
    ] {
        if let Err(why) = build(right) {
            panic!("{right}\n{why}");
        }
    }

    let at_wrong = "layout: the C compiler has field `at` of `Shape` at byte 104; your `Node.at` \
                    is at byte 56";
    for (wrong, words) in [
        (
            shape_rs(lock, WRONG_GRID),
            "layout: the C compiler has field `grid` of `Shape` as long \
          as 96 bytes; your `Node.cells` is as long as 48 bytes",
        ),
        (
            shape_rs(lock, "pub cells: [[Inner; 3]; 1],").replace(" cells: grid,", ""),
            at_wrong,
        ),
        (
            "#[repr(C)] pub struct Inner { tag: u8 }\ncrate::layout::check!(Inner { tag });\n"
                .into(),
            "layout: the C compiler has `Inner` 16 bytes long, aligned to 8; your `Inner` is 1 \
             bytes long, aligned to 1; a type that stops early is checked `as prefix of`",
        ),
        (
            "#[repr(C)] pub struct Long { tag: u8, weight: f64, more: u8 }\n\
             crate::layout::check!(Long as prefix of Inner { tag, weight });\n"
                .into(),
            "your `Long` is 24 bytes long, aligned to 8, so it is no prefix of it",
        ),
        // A union's field of another size, and one too many in its size.
        (
            "#[repr(C)] pub union Any { c: i8, l: i32, bytes: [u8; 13] }\n\
             crate::layout::check!(Any { c, l, bytes });\n"
                .into(),
            "layout: the C compiler has field `l` of `Any` as long as 8 bytes; your `Any.l` is as \
             long as 4 bytes",
        ),
        (
            "#[repr(C)] pub union Any { c: i8, l: i64, _more: [u8; 17] }\n\
             crate::layout::check!(Any { c, l });\n"
                .into(),
            "the C compiler has `Any` 16 bytes long, aligned to 8; your `Any` is 24 bytes long",
        ),
        // A struct in a union's place: its second field is not at byte 0.
        (
            "#[repr(C)] pub struct Any { c: i8, l: i64 }\n\
             crate::layout::check!(Any { c, l });\n"
                .into(),
            "field `l` of `Any` at byte 0; your `Any.l` is at byte 8",
        ),
        (
            "#[repr(C)] pub struct Inner { tag: u8, weight: f64 }\n\
             crate::layout::check!(Inner { tag, heavy });\n"
                .into(),
            "heavy",
        ),
        (
            "#[repr(C)] pub struct Mine { tag: u8 }\n\
             crate::layout::check!(Mine as Nothing { tag });\n"
                .into(),
            "Nothing",
        ),
    ] {
        let why = build(&wrong).expect_err(&wrong);
        assert!(why.contains(words), "{words}\n---\n{why}");
    }
}

/// A model that answers from a script and keeps every request it got.
struct Scripted {
    replies: RefCell<VecDeque<String>>,
    seen: Rc<RefCell<Vec<CompletionRequest>>>,
}

impl ProviderAdapter for Scripted {
    fn name(&self) -> &'static str {
        "scripted"
    }
    fn complete(&self, req: &CompletionRequest) -> Result<CompletionResponse, Error> {
        self.seen.borrow_mut().push(req.clone());
        let text = self
            .replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| Error::Invariant("script exhausted".into()))?;
        Ok(CompletionResponse {
            text,
            input_tokens: 0,
            output_tokens: 0,
            stop_reason: "end_turn".into(),
        })
    }
}

/// The whole way: the numbers are asked and told, a mirror that is wrong
/// stops the real build, the message naming type and field is what the
/// model is sent, and its corrected mirror is judged green on the C's own
/// values. The same Rust accepted before the module existed still is.
#[test]
fn a_wrong_mirror_stops_the_build_and_its_words_reach_the_repair() {
    let tmp = TempDir::new("layouts-migrate");
    let root = tmp.path();
    let (target, facts, plan) = tool(root, "\"-DWIDTH=2\"");
    let ask = || harness_oracle::layouts(&target, unit(&plan));
    let layouts = ask().expect("asked").expect("taken");
    let lock = lock_size(&harness_llm::layouts::module(&layouts).expect("types"));
    let logic = "pub fn sum(parts: [i32; 8]) -> i32 {\n    \
                 parts.iter().fold(0i32, |a, b| a.wrapping_add(*b))\n}\n";
    let ffi = |grid: &str| {
        format!(
            "{}#[repr(C)]\npub union Any {{ pub c: i8, pub l: i64, pub bytes: [u8; 13] }}\n\
             crate::layout::check!(Any {{ c, l, bytes }});\n\
             #[repr(C)]\npub struct Open {{ pub count: i32, pub tail: [i16; 0] }}\n\
             crate::layout::check!(Open {{ count, tail }});\n\n\
             #[no_mangle]\npub unsafe extern \"C\" fn shape_sum(s: *const Node, a: *const Any, \
             o: *const Open) -> i32 {{\n    \
             let s = if (*s).next.is_null() {{ s }} else {{ (*s).next }};\n    \
             crate::logic::sum([(*s).kind as i32, (*s).whole, (((*s)._bits >> 1) & 31) as i32,\n        \
             (*s).at[1].y as i32, (*a).c as i32, (*o).count,\n        \
             *(&raw const (*o).tail).cast::<i16>() as i32,\n        \
             (*(&raw const (*s).cells).cast::<Inner>().add(5)).tag as i32])\n}}\n",
            shape_rs(lock, grid)
        )
    };
    let answer = |grid: &str| format!("{}{END_SENTINEL}\n", render_files(logic, &ffi(grid)));
    let seen = Rc::default();
    let provider = ResolvedProvider {
        adapter: Box::new(Scripted {
            replies: RefCell::new([answer(WRONG_GRID), answer(RIGHT_GRID)].into()),
            seen: Rc::clone(&seen),
        }),
        profile: "scripted".into(),
        kind: "anthropic".into(),
        context_tokens: None,
        live: false,
    };
    let traces = Ledger::of(&target).unit_dir("u-shapes").join("traces");
    let params = MigrateParams {
        as_built: None,
        layouts: Some(CompilerProbe {
            layouts: &ask,
            in_build: None,
        }),
        requester: None,
        answer_key: None,
        provider: &provider,
        model: "fixture-model",
        max_tokens: 8192,
        max_repairs: 2,
        traces_dir: &traces,
        retry: false,
        attempt: None,
        steer: None,
    };
    let outcome = run_migration(
        &params,
        &CAbiDifferential,
        &target,
        &facts,
        &plan,
        unit(&plan),
        &[],
    )
    .expect("the migration runs");
    let seen = seen.borrow();
    let results: Vec<&str> = outcome
        .record
        .turns
        .iter()
        .map(|t| t.result.as_str())
        .collect();
    assert_eq!(
        results,
        ["build", "green"],
        "{}",
        seen.last().map_or("", |r| r.user.as_str())
    );
    assert!(seen[0]
        .user
        .contains(&harness_llm::layouts::section(&layouts)));
    let repair = &seen[1].user;
    let evidence = &repair[repair.find("\n[EVIDENCE]\n").expect("evidence")..];
    for words in [
        "check `rust-build` failed:",
        "layout: the C compiler has field `grid` of `Shape` as long as 96 bytes; your \
         `Node.cells` is as long as 48 bytes",
    ] {
        assert!(evidence.contains(words), "{evidence}");
    }
    println!("{evidence}");

    // The accepted Rust as an older harness would have it: no module, no
    // lines, a lib.rs that never heard of either.
    let old = outcome.candidate_dir.expect("a candidate");
    let crate_dir = Ledger::of(&target).unit_dir("u-shapes").join("shapes_rs");
    let without: String = ffi(RIGHT_GRID)
        .lines()
        .filter(|l| !l.starts_with("crate::layout::"))
        .map(|l| format!("{l}\n"))
        .collect();
    write(
        &crate_dir.join("Cargo.toml"),
        &std::fs::read_to_string(old.join("Cargo.toml")).expect("a manifest"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(false, false, false),
    );
    write(&crate_dir.join("src/logic.rs"), logic);
    write(&crate_dir.join("src/ffi.rs"), &without);
    let verdict = CAbiDifferential
        .verify(&target, unit(&plan))
        .expect("oracle runs");
    assert!(verdict.green, "{:?}", verdict.checks);
}

/// What the request of a piece of a project already on this computer would
/// say of its types, and its crate's `src/layout.rs`:
/// `RUHARNESS_LAYOUTS_OF=<project>:<tool>:<piece>`. Not a check: it prints
/// them, for a person to read.
#[test]
#[ignore = "prints one real piece's section, for a person to read"]
fn print_a_real_piece() {
    let of = std::env::var("RUHARNESS_LAYOUTS_OF").expect("RUHARNESS_LAYOUTS_OF");
    let parts: Vec<&str> = of.split(':').collect();
    let root = PathBuf::from(parts[0]);
    let target = TargetContext::open(&root, Some(parts[1])).expect("target");
    let plan = Plan::load(&Ledger::of(&target).plan_path()).expect("plan");
    let unit = plan.unit(parts[2]).expect("piece");
    let started = std::time::Instant::now();
    let found = harness_oracle::layouts(&target, unit).expect("asked");
    let took = started.elapsed();
    let found = found.expect("the compiler took the piece's C");
    print!("{}", harness_llm::layouts::section(&found));
    println!("({} ms)\n---- src/layout.rs ----", took.as_millis());
    let module = harness_llm::layouts::module(&found).unwrap_or_default();
    println!("{module}---- end ----");
}
