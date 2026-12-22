//! A C file cut into several (`harness_scan::cut_file`) is the same program:
//! a real compiler, a real linker, real runs. The program is this file's own.

mod common;
#[path = "common/cut_proof.rs"]
mod cut_proof;

use common::TempDir;
use cut_proof::{link, prove, CFile};
use std::path::Path;
use std::process::Command;

/// A program with most of what makes a cut hard, in one file.
const SMALL: &str = r#"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#define FNS(n) static int add_##n(int x) { return x + n; }
#define LIMIT 10
typedef struct { int kept; } State;
static int calls;
static const int table[] = { 1, 2, 3 };
static const char *names[] = { "a", "bc", NULL };
static int later(State *s, int x);
FNS(3)
static inline int twice(int x) { calls++; return 2 * x; }
static int first(State *s, int x)
{
#undef LIMIT
#define LIMIT 20
    s->kept += table[x % 3];
    return x > 5 ? later(s, x - 1) : twice(x);
}
#if defined(NEVER)
static int branch(int a) {
    return a +
#else
static int branch(int a) {
    return a -
#endif
        1;
}
static int
later(State *s, int x)
{
    s->kept += LIMIT + branch(x);
    return first(s, add_3(x) - 5);
}
int main(int argc, char **argv)
{
    State s = { argc };
    int n = 0;
    while (names[n]) printf("%s\n", names[n++]);
    printf("%d %d %d %d\n", later(&s, 9), s.kept, calls, __LINE__);
    fprintf(stderr, "%s\n", strrchr(__FILE__, '/'));
    assert(argc == 1 && argv);
    return twice(3);
}
"#;

#[test]
fn a_small_program_cut_in_parts_is_the_same_program() {
    let scratch = TempDir::new("cut-file");
    let dir = scratch.path();
    let path = dir.join("small.c");
    std::fs::write(&path, SMALL).expect("written");
    let file = CFile {
        path,
        flags: vec!["-O2".into()],
    };
    let proved = prove(&file, &[], 100, dir);
    assert!(proved.cut.parts.len() >= 4, "{:#?}", proved.cut.decisions);
    let (whole, cut) = (dir.join("whole"), dir.join("cut"));
    link(&[dir.join("small.o")], &whole);
    link(&proved.objects, &cut);
    // One more argument makes the `assert` fail and print its line.
    for args in [&[][..], &["x"][..]] {
        let run = |program: &Path| Command::new(program).args(args).output().expect("it runs");
        let (one, two) = (run(&whole), run(&cut));
        assert!(!one.stdout.is_empty());
        assert_eq!(one, two);
    }
}
