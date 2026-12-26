//! A C file cut into several (`harness_scan::cut_file`) is the same program:
//! a real compiler, a real linker, real runs. The program is this file's own.

mod common;
#[path = "common/cut_proof.rs"]
mod cut_proof;

use common::TempDir;
use cut_proof::{left_in, link, prove, CFile};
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
#define ADD(a, b) \
    ((a) + \
     (b)) /* a macro of several lines,
             and a comment that goes on */
// add_3(): a line that goes on \
   on the next, with a " and a { in it
FNS(3)
/* twice(): counts its calls. */
static inline int twice(int x) { calls++; return 2 * x; }

/** first():
 * `s` must have been set up; "x" must not be negative: '{' and #define are only words here.
 */
static int first(State *s, int x) /* later() calls it back */
{
#undef LIMIT
#define LIMIT 20
    s->kept += ADD(table[x % 3], 0);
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
/* later():
#error a comment is not read by the preprocessor
 * x is lowered until it is 5. */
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
    // What a function asks of its callers is in every part that names it, and
    // what `later` says is no part of a macro or of a string there: the parts
    // compiled, and print what the file prints.
    for part in &proved.cut.parts {
        let text = String::from_utf8_lossy(&part.text);
        for (name, words) in [
            ("first(s, ", "`s` must have been set up"),
            ("later(&s", "x is lowered until it is 5"),
        ] {
            assert!(!text.contains(name) || text.contains(words), "{text}");
        }
    }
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

/// What a run left is read and emptied where it is a plain file, and nothing
/// else is touched: not what a link leads to, and no pipe is waited for.
#[test]
fn what_a_run_left_is_emptied_and_no_link_is_followed() {
    use std::os::unix::fs::symlink;
    let scratch = TempDir::new("cut-left");
    let outside = scratch.path().join("outside");
    let (dir, moved) = (
        scratch.path().join("run/files"),
        scratch.path().join("moved"),
    );
    for folder in [&outside, &dir.join("folder"), &moved] {
        std::fs::create_dir_all(folder).expect("folder");
    }
    let kept = outside.join("kept");
    std::fs::write(&kept, "kept").expect("written");
    std::fs::write(dir.join("plain"), "text").expect("written");
    symlink(&kept, dir.join("link")).expect("link");
    let pipe = Command::new("/usr/bin/mkfifo")
        .arg(dir.join("pipe"))
        .status();
    assert!(pipe.expect("mkfifo").success());
    let left = |dir: &Path| -> Vec<(String, String)> {
        left_in(dir)
            .into_iter()
            .map(|(name, bytes)| (name, String::from_utf8(bytes).expect("text")))
            .collect()
    };
    let said = |pairs: [(&str, &str); 4]| pairs.map(|(a, b)| (a.to_string(), b.to_string()));
    let rest = [
        ("folder", "(a folder)"),
        ("link", "(a link)"),
        ("pipe", "(no plain file)"),
    ];
    let [folder, link, pipe] = rest;
    assert_eq!(left(&dir), said([folder, link, pipe, ("plain", "text")]));
    assert_eq!(left(&dir), said([folder, link, pipe, ("plain", "")]));
    // The folder itself, or the one it lies in, put elsewhere by the program.
    symlink(&outside, moved.join("files")).expect("link");
    symlink(scratch.path().join("run"), scratch.path().join("link")).expect("link");
    for dir in [moved.join("files"), scratch.path().join("link/files")] {
        let one = ("its folder".to_string(), "(no folder any more)".to_string());
        assert_eq!(left(&dir), [one]);
    }
    assert_eq!(std::fs::read_to_string(&kept).expect("there"), "kept");
}
