//! A C file added to a project given as a folder, after its scan: the
//! command line's count (the core's one rule) and the cockpit's agree —
//! "1 file not scanned yet" on both — and a C file outside the folder the
//! scan reads counts on neither. Drawn at 80 columns; set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawing.

use crate::app::tests::{app, app_of_path};
use crate::view::tests::{render, text};

/// The command line's count: what `harness status` prints as "stale vs
/// tree" and what plan and detect refuse on.
fn command_line_count(target: &std::path::Path, app: &crate::app::App) -> usize {
    let ctx = harness_core::config::TargetContext::open(target, None).unwrap();
    harness_core::features::since_scan(&ctx, app.snapshot.facts.as_ref().unwrap()).count()
}

#[test]
fn a_new_c_file_in_a_folder_project_is_counted_once_on_both_sides() {
    let target = app("scan-folder-new").config.target.clone();
    // Scanned and current: nothing behind on either side.
    let before = app_of_path(&target);
    assert_eq!(command_line_count(&target, &before), 0);
    // A C file outside the folder the scan reads (`source_dir` is
    // `test_case`): never scanned, never counted.
    std::fs::write(
        target.join("outside.c"),
        "int outside(void) { return 1; }\n",
    )
    .unwrap();
    let app = app_of_path(&target);
    assert_eq!(command_line_count(&target, &app), 0);
    assert!(
        !app.next_step()
            .is_some_and(|n| n.text.contains("not scanned yet")),
        "{:?}",
        app.next_step()
    );
    // A new C file inside it.
    std::fs::write(
        target.join("test_case/src/extra.c"),
        "int extra(void) { return 4; }\n",
    )
    .unwrap();
    let mut app = app_of_path(&target);
    assert_eq!(command_line_count(&target, &app), 1);
    let next = app.next_step().unwrap();
    assert_eq!(next.text, "1 file not scanned yet — Scan the project again");
    let screen = text(&render(&mut app, 80, 24));
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== a new C file in a folder project, 80 columns =====\n{screen}");
    }
    assert!(
        screen.contains("1 file not scanned yet — Scan the project again"),
        "{screen}"
    );
}
