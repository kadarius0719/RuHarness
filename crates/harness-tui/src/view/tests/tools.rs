//! A project of tools: the tool open named on the title, its outside files
//! marked apart, its journey's earliest unfinished stage, and the notice when
//! the project changed.

use super::*;

/// The whole-journey check, item 8: the tool's journey stays on its
/// earliest unfinished stage — a Re-check of a done piece is no reason
/// to say "Step 8 of 8" while other pieces have no test program.
#[test]
fn the_tools_journey_is_at_its_earliest_unfinished_stage() {
    let app = zopfli_with_features("journey-earliest", FEATURES_TOML);
    write_current_map(&app);
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    app.select(Selection::Project);
    let next = app.next_step().unwrap().text;
    assert_eq!(next, "Re-check the 1 piece not yet checked");
    assert!(
        app.journey()
            .short()
            .starts_with("Step 6 of 8: Test program"),
        "{}",
        app.journey().short()
    );
}

/// An accepted tool whose map digests differ from the project map's
/// shows the "project changed" notice: on the project summary and in
/// the notice row (docs/PROJECT-MAP-DESIGN.md §3.7).
#[test]
fn the_project_changed_notice_is_shown() {
    use crate::testutil::{file_list_tool, LZG_TOOL};
    let dir = file_list_tool("view-project-notice");
    let config = dir
        .0
        .join("migration/tools")
        .join(LZG_TOOL)
        .join("harness.toml");
    let stamped = std::fs::read_to_string(&config).unwrap().replace(
        "configuration = {",
        &format!(
            "map = {{ root_hash = \"blake3:{}\", inputs_hash = \"blake3:{}\" }}\n\
                 configuration = {{",
            "a".repeat(64),
            "b".repeat(64)
        ),
    );
    std::fs::write(&config, stamped).unwrap();
    std::fs::create_dir_all(dir.0.join("migration/map")).unwrap();
    std::fs::write(
        dir.0.join("migration/map/project-map.json"),
        format!(
            "{{\"root_hash\": \"blake3:{}\", \"inputs_hash\": \"blake3:{}\"}}",
            "c".repeat(64),
            "b".repeat(64)
        ),
    )
    .unwrap();
    let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
    let mut app = App::new(
        crate::app::Config {
            target: dir.0.clone(),
            tool: Some(LZG_TOOL.into()),
            harness: Some(PathBuf::from(crate::app::tests::HARNESS)),
            allow_unsandboxed: false,
            layout: LayoutMode::Auto,
            providers: vec!["external".into()],
        },
        read,
    );
    const SAYS: &str = "the project changed since this tool was accepted: run `harness \
                            project map`, then `accept` again";
    assert_eq!(app.snapshot.project_notice.as_deref(), Some(SAYS));
    let mut links = Vec::new();
    let said: String = summary(&app, 400, &mut links)
        .iter()
        .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
        .collect();
    assert!(said.contains(&format!("Project: {SAYS}")), "{said}");
    let row: String = notice_row(&app, 400)
        .spans
        .iter()
        .map(|s| s.content.to_string())
        .collect();
    assert_eq!(row, format!(" {SAYS}"));
    let screen = text(&render(&mut app, 200, 40));
    assert!(
        screen.contains("the project changed since this tool was accepted"),
        "{screen}"
    );
}

/// In a project of tools the screen names the tool open, on the title
/// row; a project file outside it has a mark of its own (not the
/// Features legend's `◌`), listed in the help's States, its label
/// read whole on a narrow row.
#[test]
fn the_open_tool_is_named_and_its_outside_files_marked_apart() {
    use crate::testutil::{file_list_tool, LZG_TOOL};
    let dir = file_list_tool("view-tool-title");
    let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
    let mut app = App::new(
        crate::app::Config {
            target: dir.0.clone(),
            tool: Some(LZG_TOOL.into()),
            harness: Some(PathBuf::from(crate::app::tests::HARNESS)),
            allow_unsandboxed: false,
            layout: LayoutMode::Auto,
            providers: vec!["external".into()],
        },
        read,
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 140, 30));
    assert!(screen.contains("· tool t-lzg"), "{screen}");
    assert!(view_title(&app).contains("· tool t-lzg"));
    // The mark: its own, and in the States legend.
    let outside = Selection::File("src/other/decode.c".into());
    let (glyph, word) = row_label(&app, &outside);
    assert_eq!(
        (glyph, word.as_str()),
        (files::NOT_IN_TOOL, "not part of this tool")
    );
    assert!(HELP_FEATURE_LEGEND.iter().all(|(g, _)| *g != glyph));
    assert!(HELP_LEGEND
        .iter()
        .any(|(g, w)| *g == glyph && w.starts_with("not part of this tool")));
    // The selected row: the word whole when there is room for both.
    let row = Row {
        depth: 3,
        kind: RowKind::Node(outside),
        expandable: false,
        open: false,
    };
    let shown = |width| -> String {
        let line = tree_row(&app, &row, width);
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    };
    assert!(shown(40).contains("decode.c"), "{:?}", shown(40));
    assert!(
        shown(40).ends_with("not part of this tool"),
        "{:?}",
        shown(40)
    );
    // On a narrow pane the name stays whole and the word gives way: the
    // mark and the View's title say the rest.
    for width in [24, 20] {
        let s = shown(width);
        assert!(s.contains("decode.c"), "{width}: {s:?}");
        assert!(!s.contains("not part of this tool"), "{width}: {s:?}");
    }
    // Too narrow for any of the word: it is dropped, not left as "…".
    assert!(
        shown(20).trim_end().ends_with("decode.c"),
        "{:?}",
        shown(20)
    );
}
