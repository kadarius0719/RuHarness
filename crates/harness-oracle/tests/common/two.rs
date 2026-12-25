//! The two-piece fixture of docs/BEYOND-LEAVES-DESIGN.md §7: a callee
//! (`u-callee`, `callee_mix`) and a caller (`u-caller`, `caller_sum`) whose
//! C calls it, a whole program that calls both, a test program (driver)
//! for each, a plan that knows the caller depends on the callee, and the
//! facts a scan would record.

use super::write;
use harness_core::facts::{FileRecord, RefRecord, SymbolRecord};
use harness_core::{Facts, Plan, TargetContext, Unit};
use std::path::{Path, PathBuf};

const CALLEE_H: &str = "int callee_mix(int a);\n";
const CALLEE_C: &str = "#include \"callee.h\"\n\
int callee_mix(int a) { return (int)((unsigned)a * 31u + 7u); }\n";
const CALLER_H: &str = "int caller_sum(int n);\n";
const CALLER_C: &str = "#include \"caller.h\"\n#include \"callee.h\"\n\
int caller_sum(int n) {\n\
  unsigned s = 0;\n\
  for (int i = 0; i < n; i++) s += (unsigned)callee_mix(i) ^ (unsigned)i;\n\
  return (int)(s % 100000u);\n\
}\n";
const MAIN_C: &str = "#include <stdio.h>\n#include \"caller.h\"\n#include \"callee.h\"\n\
int main(int argc, char** argv) {\n\
  int count = 0, c;\n\
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  if (!f) return 2;\n\
  while ((c = fgetc(f)) != EOF) count++;\n\
  fclose(f);\n\
  printf(\"%d %d\\n\", caller_sum(count % 50), callee_mix(count));\n\
  return 0;\n\
}\n";
const CALLEE_DRIVER: &str = "#include <stdio.h>\n#include \"callee.h\"\n\
int main(void) {\n\
  for (int a = -300; a <= 300; a++) printf(\"%d %d\\n\", a, callee_mix(a));\n\
  printf(\"%d\\n\", callee_mix(2147483647));\n\
  return 0;\n\
}\n";
const CALLER_DRIVER: &str = "#include <stdio.h>\n#include \"caller.h\"\n\
int main(void) {\n\
  for (int n = -3; n <= 80; n++) printf(\"%d %d\\n\", n, caller_sum(n));\n\
  return 0;\n\
}\n";

/// The callee's faithful Rust.
pub const CALLEE_RS: &str = "#[no_mangle]\n\
pub extern \"C\" fn callee_mix(a: i32) -> i32 {\n\
    (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n";

/// The caller's faithful Rust: it calls the callee through an `extern`
/// block, as the program stands.
pub const CALLER_RS: &str = "extern \"C\" {\n    fn callee_mix(a: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn caller_sum(n: i32) -> i32 {\n\
    let mut s: u32 = 0;\n\
    let mut i = 0;\n\
    while i < n {\n\
        s = s.wrapping_add((unsafe { callee_mix(i) } as u32) ^ (i as u32));\n\
        i += 1;\n\
    }\n\
    (s % 100000) as i32\n}\n";

/// A caller Rust that names the callee wrongly: nothing defines it.
pub const CALLER_RS_FORGETS: &str = "extern \"C\" {\n    fn callee_mixx(a: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn caller_sum(n: i32) -> i32 {\n\
    let mut s: u32 = 0;\n\
    let mut i = 0;\n\
    while i < n {\n\
        s = s.wrapping_add((unsafe { callee_mixx(i) } as u32) ^ (i as u32));\n\
        i += 1;\n\
    }\n\
    (s % 100000) as i32\n}\n";

/// The plan; `caller_status` and `callee_status` are plan status words,
/// `caller_deps` the caller's `depends_on` line.
pub fn plan_toml(callee_status: &str, caller_status: &str, caller_deps: &str) -> String {
    format!(
        "schema_version = 1\ntarget = \"two\"\n\n\
         [[unit]]\nid = \"u-caller\"\nstatus = \"{caller_status}\"\nfiles = [\"src/two/caller.c\"]\n\
         symbols = [\"caller_sum\"]\ninterface = [\"int caller_sum(int n)\"]\n\
         depends_on = [{caller_deps}]\n\n\
         [unit.oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-caller/driver.c\"\nrust_crate = \"caller_rs\"\n\
         replaces = [\"src/two/caller.c\"]\n\n\
         [[unit]]\nid = \"u-callee\"\nstatus = \"{callee_status}\"\nfiles = [\"src/two/callee.c\"]\n\
         symbols = [\"callee_mix\"]\ninterface = [\"int callee_mix(int a)\"]\ndepends_on = []\n\n\
         [unit.oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-callee/driver.c\"\nrust_crate = \"callee_rs\"\n\
         replaces = [\"src/two/callee.c\"]\n"
    )
}

/// Write (or rewrite) the plan.
pub fn set_plan(root: &Path, callee_status: &str, caller_status: &str, caller_deps: &str) {
    write(
        &root.join("migration/plan.toml"),
        &plan_toml(callee_status, caller_status, caller_deps),
    );
}

/// A unit crate `migration/units/<unit>/<name>` whose `src/lib.rs` is
/// `lib_rs`; returns its folder.
pub fn write_crate(root: &Path, unit: &str, name: &str, lib_rs: &str) -> PathBuf {
    let dir = root.join("migration/units").join(unit).join(name);
    write(
        &dir.join("Cargo.toml"),
        &format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\n"
        ),
    );
    write(&dir.join("src/lib.rs"), lib_rs);
    dir
}

fn file(path: &str, includes: &[&str]) -> FileRecord {
    FileRecord {
        path: path.into(),
        hash: String::new(),
        includes: includes.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn symbol(name: &str, path: &str, signature: &str) -> SymbolRecord {
    SymbolRecord {
        name: name.into(),
        kind: "function".into(),
        file: path.into(),
        visibility: "public".into(),
        signature: signature.into(),
        span: (1, 3),
    }
}

fn call(from: &str, path: &str, to: &str, resolved: bool) -> RefRecord {
    RefRecord {
        from: from.into(),
        file: path.into(),
        to: to.into(),
        refkind: "call".into(),
        resolved,
    }
}

/// What a scan would record of today's files and of the `new` ones, each
/// with the function it defines (name, signature): what finishes the program
/// refuses facts of any others, and a plan with other pieces than these make.
#[allow(dead_code)] // Not every test file changes the C.
pub fn scanned(root: &Path, new: &[(&str, &str, &str)]) {
    let path = root.join("migration/facts.jsonl");
    let mut facts = Facts::load(&path).expect("facts");
    for (path, name, signature) in new {
        facts.files.push(file(path, &[]));
        facts.symbols.push(symbol(name, path, signature));
    }
    for file in &mut facts.files {
        file.hash = harness_core::hash::file_hash(&root.join(&file.path)).expect("hash");
    }
    facts.store(&path).expect("facts stored");
}

/// Lay out the whole fixture under `root` (the whole-program check on,
/// `-c <sample>`), the callee and the caller both pending, the caller's Rust
/// [`CALLER_RS`]; returns the target.
pub fn lay_out(root: &Path) -> TargetContext {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"two\"\nsource_dir = \"src/two\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
         [oracle.whole_program]\nargs = [\"-c\"]\n",
    );
    write(&root.join("src/two/callee.h"), CALLEE_H);
    write(&root.join("src/two/callee.c"), CALLEE_C);
    write(&root.join("src/two/caller.h"), CALLER_H);
    write(&root.join("src/two/caller.c"), CALLER_C);
    write(&root.join("src/two/main.c"), MAIN_C);
    write(
        &root.join("migration/units/u-callee/driver.c"),
        CALLEE_DRIVER,
    );
    write(
        &root.join("migration/units/u-caller/driver.c"),
        CALLER_DRIVER,
    );
    set_plan(root, "pending", "pending", "\"u-callee\"");
    write_crate(root, "u-caller", "caller_rs", CALLER_RS);
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            file("src/two/callee.c", &["src/two/callee.h"]),
            file("src/two/callee.h", &[]),
            file(
                "src/two/caller.c",
                &["src/two/callee.h", "src/two/caller.h"],
            ),
            file("src/two/caller.h", &[]),
            file("src/two/main.c", &["src/two/callee.h", "src/two/caller.h"]),
        ],
        symbols: vec![
            symbol("callee_mix", "src/two/callee.c", "int callee_mix(int a)"),
            symbol("caller_sum", "src/two/caller.c", "int caller_sum(int n)"),
            symbol("main", "src/two/main.c", "int main(int argc, char** argv)"),
        ],
        refs: vec![
            call("caller_sum", "src/two/caller.c", "callee_mix", true),
            call("main", "src/two/main.c", "caller_sum", true),
            call("main", "src/two/main.c", "callee_mix", true),
            call("main", "src/two/main.c", "fopen", false),
            call("main", "src/two/main.c", "printf", false),
        ],
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    scanned(root, &[]);
    harness_core::adopt::testing::adopt(root);
    TargetContext::load(root).expect("target loads")
}

/// Make the callee's build rename its function, as lz4's
/// `-DXXH_NAMESPACE=LZ4_` does xxhash's: its header turns `callee_mix` into
/// `NS_callee_mix` for every file that includes it (the callee's own C, the
/// caller's, the program's, both test programs), and the plan records the
/// rename on `u-callee` as the plan step would (`link_names`).
pub fn rename_callee(root: &Path, callee_status: &str, caller_status: &str) {
    write(
        &root.join("src/two/callee.h"),
        &format!("#define callee_mix NS_callee_mix\n{CALLEE_H}"),
    );
    write(
        &root.join("migration/plan.toml"),
        &plan_toml(callee_status, caller_status, "\"u-callee\"").replace(
            "symbols = [\"callee_mix\"]\n",
            "symbols = [\"callee_mix\"]\nlink_names = { callee_mix = \"NS_callee_mix\" }\n",
        ),
    );
}

/// [`CALLEE_RS`] under the built name of [`rename_callee`].
pub const CALLEE_RS_RENAMED: &str = "#[no_mangle]\n\
pub extern \"C\" fn NS_callee_mix(a: i32) -> i32 {\n\
    (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n";

/// [`CALLER_RS`] calling the callee by the built name of [`rename_callee`].
pub const CALLER_RS_RENAMED: &str = "extern \"C\" {\n    fn NS_callee_mix(a: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn caller_sum(n: i32) -> i32 {\n\
    let mut s: u32 = 0;\n\
    let mut i = 0;\n\
    while i < n {\n\
        s = s.wrapping_add((unsafe { NS_callee_mix(i) } as u32) ^ (i as u32));\n\
        i += 1;\n\
    }\n\
    (s % 100000) as i32\n}\n";

/// The plan with a third piece, `u-main`: the program's `main.c`, judged
/// as the program (`[unit.oracle] kind = "program-differential"`, no test
/// program), calling both pieces; `main_kind` replaces that kind when
/// given.
pub fn plan_with_main(
    callee_status: &str,
    caller_status: &str,
    main_status: &str,
    main_kind: Option<&str>,
) -> String {
    format!(
        "{}\n[[unit]]\nid = \"u-main\"\nstatus = \"{main_status}\"\nfiles = [\"src/two/main.c\"]\n\
         symbols = [\"main\"]\ninterface = [\"int main(int argc, char** argv)\"]\n\
         depends_on = [\"u-caller\", \"u-callee\"]\n\n\
         [unit.oracle]\nkind = \"{}\"\nrust_crate = \"u_main_rs\"\n\
         replaces = [\"src/two/main.c\"]\n",
        plan_toml(callee_status, caller_status, "\"u-callee\""),
        main_kind.unwrap_or("program-differential")
    )
}

/// Write (or rewrite) the plan with `u-main` ([`plan_with_main`]).
pub fn set_plan_with_main(
    root: &Path,
    callee_status: &str,
    caller_status: &str,
    main_status: &str,
) {
    write(
        &root.join("migration/plan.toml"),
        &plan_with_main(callee_status, caller_status, main_status, None),
    );
}

/// Add a unit set aside (`blocked`) that holds `file` to the plan as it is: no
/// piece of the program when the facts do not hold the file, a piece that
/// stays C when they do.
pub fn add_set_aside(root: &Path, id: &str, file: &str) {
    let path = root.join("migration/plan.toml");
    let plan = std::fs::read_to_string(&path).expect("the plan");
    write(
        &path,
        &format!("{plan}\n[[unit]]\nid = \"{id}\"\nstatus = \"blocked\"\nfiles = [\"{file}\"]\n"),
    );
}

/// A piece's crate as the harness lays one out (`staticlib` and `rlib`,
/// so the program crate can depend on it by path), `src/lib.rs` holding
/// `lib_rs`; returns its folder.
pub fn write_piece_crate(root: &Path, unit: &str, name: &str, lib_rs: &str) -> PathBuf {
    let dir = root.join("migration/units").join(unit).join(name);
    write(
        &dir.join("Cargo.toml"),
        &format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [lib]\ncrate-type = [\"staticlib\", \"rlib\"]\n\n[profile.release]\n\
             panic = \"abort\"\n\n[workspace]\n"
        ),
    );
    write(&dir.join("src/lib.rs"), lib_rs);
    dir
}

/// Make the crate `migration/units/<unit>/<name>` one that builds as a part
/// of the program and not as a library of its own: cargo refuses a
/// `Cargo.lock` it cannot read, and reads only that of the crate it is run
/// on, never a dependency's.
pub fn break_own_library(root: &Path, unit: &str, name: &str) {
    let dir = root.join("migration/units").join(unit).join(name);
    write(&dir.join("Cargo.lock"), "no lock file\n");
}

/// `main.c` in safe Rust: the bytes of the file it is given, counted.
pub const MAIN_LOGIC_RS: &str = "//! The program's safe part.\n\
/// How many bytes the file at `path` holds; `None` when it cannot be read.\n\
pub fn count_bytes(path: &std::ffi::OsStr) -> Option<i32> {\n\
    std::fs::read(path).ok().map(|bytes| bytes.len() as i32)\n}\n";

/// `main.c`'s door: `main`, C-shaped, calling both pieces through their
/// C-shaped functions; `{FORMAT}` is the line it prints.
const MAIN_FFI_RS_TEMPLATE: &str = "use std::ffi::{c_char, c_int, CStr, OsStr};\n\
use std::io::Write;\n\
use std::os::unix::ffi::OsStrExt;\n\
\n\
extern \"C\" {\n\
    fn caller_sum(n: c_int) -> c_int;\n\
    fn callee_mix(a: c_int) -> c_int;\n\
}\n\
\n\
/// The program's start, as the C's.\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {\n\
    if argc <= 2 {\n\
        return 2;\n\
    }\n\
    let path = CStr::from_ptr(*argv.add(2));\n\
    let Some(count) = crate::logic::count_bytes(OsStr::from_bytes(path.to_bytes())) else {\n\
        return 2;\n\
    };\n\
    let line = format!(\"{FORMAT}\\n\", caller_sum(count % 50), callee_mix(count));\n\
    let mut out = std::io::stdout().lock();\n\
    if out.write_all(line.as_bytes()).and_then(|()| out.flush()).is_err() {\n\
        return 1;\n\
    }\n\
    0\n\
}\n";

/// The faithful door.
pub fn main_ffi_rs() -> String {
    MAIN_FFI_RS_TEMPLATE.replace("{FORMAT}", "{} {}")
}

/// A door whose line differs from the C's: a `;` for the space.
pub fn main_ffi_rs_wrong() -> String {
    MAIN_FFI_RS_TEMPLATE.replace("{FORMAT}", "{};{}")
}

/// Place the two model-written files of the program crate by hand
/// (`migration/units/u-main/u_main_rs/src/`); returns the crate folder.
pub fn place_main(root: &Path, ffi_rs: &str) -> PathBuf {
    let dir = root.join("migration/units/u-main/u_main_rs");
    write(&dir.join("src/logic.rs"), MAIN_LOGIC_RS);
    write(&dir.join("src/ffi.rs"), ffi_rs);
    dir
}

/// The unit `id` as the plan on disk holds it.
pub fn unit(root: &Path, id: &str) -> Unit {
    let plan = Plan::load(&root.join("migration/plan.toml")).expect("plan loads");
    plan.unit(id).expect("unit").clone()
}
