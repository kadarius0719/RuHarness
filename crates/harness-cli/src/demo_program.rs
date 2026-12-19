//! The made-up program `harness demo` moves, and the answers written for
//! it beforehand: one copy, read by the command and by its tests (and by
//! `harness run`'s tests, which answer the same questions through the
//! hand-off). Four pieces: `mix`, `fold` which calls it, `twist`, and
//! `main`, which reads a file and calls `fold` and `twist`. The files live
//! in `crates/harness-cli/demo/`.

/// The program's files, by their path in the project: its `harness.toml`
/// and its C.
pub const FILES: &[(&str, &str)] = &[
    ("harness.toml", include_str!("../demo/harness.toml")),
    ("src/mix.h", include_str!("../demo/src/mix.h")),
    ("src/mix.c", include_str!("../demo/src/mix.c")),
    ("src/fold.h", include_str!("../demo/src/fold.h")),
    ("src/fold.c", include_str!("../demo/src/fold.c")),
    ("src/twist.h", include_str!("../demo/src/twist.h")),
    ("src/twist.c", include_str!("../demo/src/twist.c")),
    ("src/main.c", include_str!("../demo/src/main.c")),
];

/// The program's name (its `harness.toml`'s), which its Rust is written
/// under.
pub const NAME: &str = "demo";

/// The pieces, in the order the plan moves them.
pub const PIECES: [&str; 4] = ["u-mix", "u-fold", "u-twist", "u-main"];

/// The piece whose first Rust is wrong on purpose.
pub const WRONG_FIRST: &str = "u-mix";

/// What the wrong answer does differently, in words.
pub const WRONG_WORDS: &str = "it adds 8 where the C adds 7";

/// The test program written for `unit`; `None` for the piece holding
/// `main` (judged as the whole program) or a piece the demo does not have.
pub fn driver(unit: &str) -> Option<&'static str> {
    Some(match unit {
        "u-mix" => include_str!("../demo/answers/u-mix/driver.c"),
        "u-fold" => include_str!("../demo/answers/u-fold/driver.c"),
        "u-twist" => include_str!("../demo/answers/u-twist/driver.c"),
        _ => return None,
    })
}

/// The Rust written for `unit`: its safe part (`src/logic.rs`) and its
/// C-facing part (`src/ffi.rs`). `wrong` gives the wrong one, which only
/// [`WRONG_FIRST`] has.
pub fn rust(unit: &str, wrong: bool) -> Option<(&'static str, &'static str)> {
    Some(match (unit, wrong) {
        ("u-mix", true) => (
            include_str!("../demo/answers/u-mix/logic-wrong.rs"),
            include_str!("../demo/answers/u-mix/ffi.rs"),
        ),
        ("u-mix", false) => (
            include_str!("../demo/answers/u-mix/logic.rs"),
            include_str!("../demo/answers/u-mix/ffi.rs"),
        ),
        ("u-fold", false) => (
            include_str!("../demo/answers/u-fold/logic.rs"),
            include_str!("../demo/answers/u-fold/ffi.rs"),
        ),
        ("u-twist", false) => (
            include_str!("../demo/answers/u-twist/logic.rs"),
            include_str!("../demo/answers/u-twist/ffi.rs"),
        ),
        ("u-main", false) => (
            include_str!("../demo/answers/u-main/logic.rs"),
            include_str!("../demo/answers/u-main/ffi.rs"),
        ),
        _ => return None,
    })
}

/// `driver` as a reply in the layout the test-program step asks for.
pub fn driver_reply(driver: &str) -> String {
    format!("driver.c\n```c\n{driver}```\nRUHARNESS_END_OF_OUTPUT\n")
}

/// `(logic, ffi)` as a reply in the layout the Rust step asks for.
pub fn rust_reply((logic, ffi): (&str, &str)) -> String {
    format!(
        "src/logic.rs\n```rust\n{logic}```\nsrc/ffi.rs\n```rust\n{ffi}```\n\
         RUHARNESS_END_OF_OUTPUT\n"
    )
}
