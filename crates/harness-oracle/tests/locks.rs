//! What `[LOCKS]` prescribes for a C lock, with a real compiler and the
//! whole judge: a piece with a lock in a struct its header shows, one in a
//! struct only its own `.c` file knows, and one in a static variable is
//! answered by Rust written the way the section says (its forms are
//! `harness_llm::LOCK_ROOM_FORM`, `LOCK_MADE` and `LOCK_DROPPED`), and that
//! Rust passes the reply screen, builds against the C compiler's own sizes
//! and is green, the memory checkers included.

mod common;

use common::{write, TempDir};
use harness_core::config::TargetContext;
use harness_core::layouts::Layouts;
use harness_core::ledger::Ledger;
use harness_core::plan::Plan;
use harness_core::traits::{
    CompletionRequest, CompletionResponse, LanguageFrontend, ProviderAdapter,
};
use harness_core::{Error, Facts};
use harness_llm::emission::{render_files, END_SENTINEL};
use harness_llm::{run_migration, CompilerProbe, MigrateParams, ResolvedProvider};
use harness_oracle::CAbiDifferential;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

const TOOL: &str = "t-gate";

const GATE_H: &str = "#ifndef GATE_H\n#define GATE_H\n#include <pthread.h>\n\
typedef struct {\n  pthread_mutex_t mutex;\n  pthread_cond_t changed;\n  int count;\n} Gate;\n\
int gate_init(Gate *g);\nvoid gate_add(Gate *g, int n);\nint gate_take(Gate *g, int n);\n\
void gate_destroy(Gate *g);\nlong gate_total(void);\n\
typedef struct tally_s Tally;\n\
Tally *tally_new(void);\nint tally_next(Tally *t);\nvoid tally_free(Tally *t);\n\
#endif\n";

const GATE_C: &str = "#include <stdlib.h>\n#include \"gate.h\"\n\
static pthread_mutex_t total_lock = PTHREAD_MUTEX_INITIALIZER;\nstatic long total;\n\
struct tally_s { pthread_mutex_t lock; int next; };\n\
int gate_init(Gate *g) {\n\
  if (pthread_mutex_init(&g->mutex, NULL)) return 1;\n\
  if (pthread_cond_init(&g->changed, NULL)) return 1;\n\
  g->count = 0;\n  return 0;\n}\n\
void gate_add(Gate *g, int n) {\n\
  pthread_mutex_lock(&g->mutex);\n  g->count += n;\n\
  pthread_cond_broadcast(&g->changed);\n  pthread_mutex_unlock(&g->mutex);\n\
  pthread_mutex_lock(&total_lock);\n  total += n;\n  pthread_mutex_unlock(&total_lock);\n}\n\
int gate_take(Gate *g, int n) {\n  int left;\n\
  pthread_mutex_lock(&g->mutex);\n\
  while (g->count < n) pthread_cond_wait(&g->changed, &g->mutex);\n\
  g->count -= n;\n  left = g->count;\n  pthread_mutex_unlock(&g->mutex);\n  return left;\n}\n\
void gate_destroy(Gate *g) {\n\
  pthread_cond_destroy(&g->changed);\n  pthread_mutex_destroy(&g->mutex);\n}\n\
long gate_total(void) {\n  long now;\n  pthread_mutex_lock(&total_lock);\n  now = total;\n\
  pthread_mutex_unlock(&total_lock);\n  return now;\n}\n\
Tally *tally_new(void) {\n  Tally *t = malloc(sizeof(Tally));\n  if (t == NULL) return NULL;\n\
  if (pthread_mutex_init(&t->lock, NULL)) { free(t); return NULL; }\n\
  t->next = 0;\n  return t;\n}\n\
int tally_next(Tally *t) {\n  int n;\n  pthread_mutex_lock(&t->lock);\n  n = t->next++;\n\
  pthread_mutex_unlock(&t->lock);\n  return n;\n}\n\
void tally_free(Tally *t) {\n  if (t == NULL) return;\n\
  pthread_mutex_destroy(&t->lock);\n  free(t);\n}\n";

const DRIVER_C: &str = "#include <stdio.h>\n#include \"gate.h\"\n\
int main(void) {\n  static Gate gates[3];\n  int round, i;\n\
  for (round = 0; round < 20; round++) {\n\
    Tally *t = tally_new();\n\
    for (i = 0; i < 3; i++) printf(\"%d\\n\", gate_init(&gates[i]));\n\
    for (i = 0; i < 30; i++) {\n\
      gate_add(&gates[i % 3], i + round);\n\
      printf(\"%d %d\\n\", gate_take(&gates[i % 3], i / 2), tally_next(t));\n    }\n\
    for (i = 0; i < 3; i++) gate_destroy(&gates[i]);\n\
    tally_free(t);\n    printf(\"%ld\\n\", gate_total());\n  }\n\
  tally_free(NULL);\n  return 0;\n}\n";

/// The piece as `harness scan` and `harness plan` leave it, with no Rust.
fn tool(root: &Path) -> (TargetContext, Facts, Plan) {
    let ledger = format!("migration/tools/{TOOL}");
    write(
        &root.join(&ledger).join("harness.toml"),
        "schema_version = 2\n\n[target]\nname = \"gate\"\n\
         files = [{ path = \"lib/gate.c\", include_dirs = [\"inc\"] }]\n\
         configuration = { name = \"make\", from = \"stated\", flags = [] }\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("inc/gate.h"), GATE_H);
    write(&root.join("lib/gate.c"), GATE_C);
    let unit_dir = format!("{ledger}/units/u-gate");
    write(&root.join(&unit_dir).join("driver.c"), DRIVER_C);
    write(
        &root.join(&ledger).join("plan.toml"),
        &format!(
            "schema_version = 1\n\n[[unit]]\nid = \"u-gate\"\nstatus = \"pending\"\n\
             files = [\"lib/gate.c\"]\n\
             symbols = [\"gate_add\", \"gate_destroy\", \"gate_init\", \"gate_take\", \
             \"gate_total\", \"tally_free\", \"tally_new\", \"tally_next\"]\n\
             interface = [\"void gate_add(Gate *g, int n)\", \"void gate_destroy(Gate *g)\", \
             \"int gate_init(Gate *g)\", \"int gate_take(Gate *g, int n)\", \
             \"long gate_total(void)\", \"void tally_free(Tally *t)\", \"Tally *tally_new(void)\", \
             \"int tally_next(Tally *t)\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"{unit_dir}/driver.c\"\nrust_crate = \"gate_rs\"\n\
             replaces = [\"lib/gate.c\"]\n"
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

/// The prescribed form with the numbers `[LAYOUTS]` has for `c_type`; `type`,
/// `field` and `rust` are the names a writer gives the one for a signal.
fn room(layouts: &Layouts, c_type: &str, name: &str, field: &str, rust: (&str, &str)) -> String {
    let found = layouts.types.iter().find(|t| t.name == c_type);
    let found = found.unwrap_or_else(|| panic!("{c_type} is listed"));
    harness_llm::LOCK_ROOM_FORM
        .replace("SIZE", &found.size.to_string())
        .replace("ALIGN", &found.align.to_string())
        .replace("std::sync::Mutex<()>", rust.0)
        .replace("std::sync::Mutex::new(())", rust.1)
        .replace("pthread_mutex_t", c_type)
        .replace("LockRoom", name)
        .replace("_lock", field)
}

const LOGIC: &str = "\
#[repr(C)]
pub struct Gate {
    pub mutex: LockRoom,
    pub changed: SignalRoom,
    pub count: Cell<i32>,
}
crate::layout::check!(Gate { mutex, changed, count });

static TOTAL: Mutex<i64> = Mutex::new(0);

pub fn gate_add(g: &Gate, n: i32) {
    let guard = g.mutex._lock.lock().unwrap_or_else(PoisonError::into_inner);
    g.count.set(g.count.get().wrapping_add(n));
    g.changed._signal.notify_all();
    drop(guard);
    let mut total = TOTAL.lock().unwrap_or_else(PoisonError::into_inner);
    *total = total.wrapping_add(i64::from(n));
}

pub fn gate_take(g: &Gate, n: i32) -> i32 {
    let mut guard = g.mutex._lock.lock().unwrap_or_else(PoisonError::into_inner);
    while g.count.get() < n {
        guard = g.changed._signal.wait(guard).unwrap_or_else(PoisonError::into_inner);
    }
    let left = g.count.get().wrapping_sub(n);
    g.count.set(left);
    drop(guard);
    left
}

pub fn gate_total() -> i64 {
    *TOTAL.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Tally {
    next: Mutex<i32>,
}

pub fn tally_new() -> Option<&'static Tally> {
    place(Tally { next: Mutex::new(0) }, Allocator::C)
}

pub fn tally_next(t: &Tally) -> i32 {
    let mut next = t.next.lock().unwrap_or_else(PoisonError::into_inner);
    let n = *next;
    *next = n.wrapping_add(1);
    n
}

pub fn tally_free(t: &Tally) -> ((), Released) {
    let mut listed = Released::new(Allocator::C);
    listed.push((t as *const Tally).cast_mut().cast());
    ((), listed)
}
";

/// The wrappers; the lock and the signal are made and dropped as prescribed.
fn ffi() -> String {
    let signal = |form: &str| {
        form.replace("LockRoom", "SignalRoom")
            .replace(".mutex", ".changed")
    };
    let (made, dropped) = (harness_llm::LOCK_MADE, harness_llm::LOCK_DROPPED);
    format!(
        "use crate::logic::{{self, Gate, LockRoom, SignalRoom, Tally}};\n\
         #[no_mangle]\npub unsafe extern \"C\" fn gate_init(p: *mut Gate) -> i32 {{\n    \
         {made};\n    {};\n    (*p).count.set(0);\n    0\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn gate_destroy(p: *mut Gate) {{\n    \
         {};\n    {dropped};\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn gate_add(p: *mut Gate, n: i32) {{\n    \
         logic::gate_add(&*p, n)\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn gate_take(p: *mut Gate, n: i32) -> i32 {{\n    \
         logic::gate_take(&*p, n)\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn gate_total() -> i64 {{\n    \
         logic::gate_total()\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn tally_new() -> *mut Tally {{\n    \
         logic::tally_new().map_or(std::ptr::null_mut(), |t| (t as *const Tally).cast_mut())\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn tally_next(p: *mut Tally) -> i32 {{\n    \
         logic::tally_next(&*p)\n}}\n\
         #[no_mangle]\npub unsafe extern \"C\" fn tally_free(p: *mut Tally) {{\n    \
         if p.is_null() {{\n        return;\n    }}\n    \
         let listed = logic::tally_free(&*p);\n    std::ptr::drop_in_place(p);\n    \
         crate::cmem::finish(listed)\n}}\n",
        signal(made),
        signal(dropped)
    )
}

/// A model that gives one answer and keeps the request it got.
struct OneAnswer {
    text: String,
    seen: Rc<RefCell<Vec<CompletionRequest>>>,
}

impl ProviderAdapter for OneAnswer {
    fn name(&self) -> &'static str {
        "one-answer"
    }
    fn complete(&self, req: &CompletionRequest) -> Result<CompletionResponse, Error> {
        self.seen.borrow_mut().push(req.clone());
        Ok(CompletionResponse {
            text: self.text.clone(),
            input_tokens: 0,
            output_tokens: 0,
            stop_reason: "end_turn".into(),
        })
    }
}

#[test]
fn rust_written_as_the_section_says_is_green() {
    let tmp = TempDir::new("locks");
    let (target, facts, plan) = tool(tmp.path());
    let unit = plan.unit("u-gate").expect("the piece");
    let ask = || harness_oracle::layouts(&target, unit);
    let in_build = || harness_oracle::in_build(&target, unit);
    let layouts = ask().expect("asked").expect("taken");
    let logic = format!(
        "use crate::cmem::{{place, Allocator, Released}};\nuse std::cell::Cell;\n\
         use std::sync::{{Mutex, PoisonError}};\n\n{}\n\n{}\n\n{LOGIC}",
        room(
            &layouts,
            "pthread_mutex_t",
            "LockRoom",
            "_lock",
            ("std::sync::Mutex<()>", "std::sync::Mutex::new(())")
        ),
        room(
            &layouts,
            "pthread_cond_t",
            "SignalRoom",
            "_signal",
            ("std::sync::Condvar", "std::sync::Condvar::new()")
        ),
    );
    let seen = Rc::default();
    let provider = ResolvedProvider {
        adapter: Box::new(OneAnswer {
            text: format!("{}{END_SENTINEL}\n", render_files(&logic, &ffi())),
            seen: Rc::clone(&seen),
        }),
        profile: "one-answer".into(),
        kind: "anthropic".into(),
        context_tokens: None,
        live: false,
    };
    let traces = Ledger::of(&target).unit_dir("u-gate").join("traces");
    let params = MigrateParams {
        as_built: None,
        layouts: Some(CompilerProbe {
            layouts: &ask,
            in_build: Some(&in_build),
        }),
        requester: None,
        answer_key: None,
        provider: &provider,
        model: "fixture-model",
        max_tokens: 8192,
        max_repairs: 1,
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
        unit,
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
    let last = seen.last().map_or("", |r| r.user.as_str());
    let evidence = last.find("\n[EVIDENCE]\n").map_or("", |at| &last[at..]);
    assert_eq!(results, ["green"], "{evidence}");
    let user = &seen[0].user;
    assert!(
        user.contains(
            "\n[LOCKS]\nThis unit's C uses locks or wake-up signals of C's library: \
             pthread_mutex_init, pthread_mutex_destroy, pthread_mutex_lock, pthread_mutex_unlock, \
             pthread_cond_init, pthread_cond_destroy, pthread_cond_wait, pthread_cond_broadcast. "
        ),
        "{user}"
    );
    for form in [
        harness_llm::LOCK_ROOM_FORM,
        harness_llm::LOCK_MADE,
        harness_llm::LOCK_DROPPED,
    ] {
        assert!(user.contains(form), "{form}");
    }
}
