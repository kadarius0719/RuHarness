//! Schema and planner tests (docs/SCHEMAS.md): golden canonical bytes,
//! round-trip + idempotence, reconcile preservation, topological ordering.

use harness_core::facts::{FileRecord, RefRecord, SymbolRecord};
use harness_core::plan::{self, ComputedUnit, Plan, UnitStatus};
use harness_core::planner;
use harness_core::Facts;
use std::path::PathBuf;

fn sample_facts() -> Facts {
    Facts {
        frontend: "c-tree-sitter".into(),
        files: vec![
            FileRecord {
                path: "src/b.c".into(),
                hash: "blake3:bb".into(),
                includes: vec!["src/b.h".into()],
            },
            FileRecord {
                path: "src/a.c".into(),
                hash: "blake3:aa".into(),
                includes: vec![],
            },
            FileRecord {
                path: "src/b.h".into(),
                hash: "blake3:bh".into(),
                includes: vec![],
            },
        ],
        symbols: vec![
            SymbolRecord {
                name: "beta".into(),
                kind: "function".into(),
                file: "src/b.c".into(),
                visibility: "public".into(),
                signature: "int beta(void)".into(),
                span: (1, 3),
            },
            SymbolRecord {
                name: "alpha".into(),
                kind: "function".into(),
                file: "src/a.c".into(),
                visibility: "public".into(),
                signature: "int alpha(void)".into(),
                span: (1, 5),
            },
            SymbolRecord {
                name: "src/a.c::helper".into(),
                kind: "function".into(),
                file: "src/a.c".into(),
                visibility: "internal".into(),
                signature: "static int helper(void)".into(),
                span: (7, 9),
            },
        ],
        refs: vec![
            RefRecord {
                from: "alpha".into(),
                file: "src/a.c".into(),
                to: "beta".into(),
                refkind: "call".into(),
                resolved: true,
            },
            RefRecord {
                from: "alpha".into(),
                file: "src/a.c".into(),
                to: "src/a.c::helper".into(),
                refkind: "call".into(),
                resolved: true,
            },
            RefRecord {
                from: "beta".into(),
                file: "src/b.c".into(),
                to: "malloc".into(),
                refkind: "call".into(),
                resolved: false,
            },
        ],
    }
}

/// The canonical byte encoding is a public contract: any change to these
/// exact bytes for this input is a schema_version bump (docs/SCHEMAS.md).
#[test]
fn golden_canonical_bytes() {
    let expected = concat!(
        r#"{"k":"header","schema":"ruharness-facts","schema_version":1,"frontend":"c-tree-sitter"}"#,
        "\n",
        r#"{"k":"file","path":"src/a.c","hash":"blake3:aa","includes":[]}"#,
        "\n",
        r#"{"k":"file","path":"src/b.c","hash":"blake3:bb","includes":["src/b.h"]}"#,
        "\n",
        r#"{"k":"file","path":"src/b.h","hash":"blake3:bh","includes":[]}"#,
        "\n",
        r#"{"k":"symbol","name":"alpha","kind":"function","file":"src/a.c","visibility":"public","signature":"int alpha(void)","span":[1,5]}"#,
        "\n",
        r#"{"k":"symbol","name":"src/a.c::helper","kind":"function","file":"src/a.c","visibility":"internal","signature":"static int helper(void)","span":[7,9]}"#,
        "\n",
        r#"{"k":"symbol","name":"beta","kind":"function","file":"src/b.c","visibility":"public","signature":"int beta(void)","span":[1,3]}"#,
        "\n",
        r#"{"k":"ref","from":"alpha","file":"src/a.c","to":"beta","refkind":"call","resolved":true}"#,
        "\n",
        r#"{"k":"ref","from":"alpha","file":"src/a.c","to":"src/a.c::helper","refkind":"call","resolved":true}"#,
        "\n",
        r#"{"k":"ref","from":"beta","file":"src/b.c","to":"malloc","refkind":"call","resolved":false}"#,
        "\n",
    );
    let bytes = sample_facts().to_canonical_bytes().unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap(), expected);
}

#[test]
fn facts_round_trip_and_idempotence() {
    let dir = temp_dir("facts-rt");
    let path = dir.join("facts.jsonl");
    let facts = sample_facts();
    facts.store(&path).unwrap();
    let loaded = Facts::load(&path).unwrap();
    // Store-load-store is byte-identical (canonical writer is idempotent).
    assert_eq!(
        facts.to_canonical_bytes().unwrap(),
        loaded.to_canonical_bytes().unwrap()
    );
    // Unknown record kinds and a same-version header survive loading.
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("{\"k\":\"future-kind\",\"x\":1}\n");
    std::fs::write(&path, text).unwrap();
    let loaded2 = Facts::load(&path).unwrap();
    assert_eq!(loaded2.symbols.len(), 3);
}

#[test]
fn facts_newer_schema_refused() {
    let dir = temp_dir("facts-ver");
    let path = dir.join("facts.jsonl");
    std::fs::write(
        &path,
        "{\"k\":\"header\",\"schema\":\"ruharness-facts\",\"schema_version\":99}\n",
    )
    .unwrap();
    let err = Facts::load(&path).unwrap_err();
    assert!(err.to_string().contains("schema_version 99"), "{err}");
}

#[test]
fn include_closure_is_transitive() {
    let facts = sample_facts();
    let closure = facts.include_closure(&["src/b.c".to_string()]);
    assert_eq!(closure, vec!["src/b.c".to_string(), "src/b.h".to_string()]);
}

#[test]
fn planner_orders_dependencies_first() {
    let units = planner::compute_units(&sample_facts()).unwrap();
    // a.c calls into b.c, so u-b must come first; helper stays internal.
    let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
    assert_eq!(ids, vec!["u-b", "u-a"]);
    assert_eq!(units[1].depends_on, vec!["u-b".to_string()]);
    assert_eq!(units[1].symbols, vec!["alpha".to_string()]);
    // b.c's source hash covers its include closure (b.h).
    assert_ne!(units[0].source_hash, units[1].source_hash);
}

/// docs/HEADER-FUNCTIONS-DESIGN.md §3–§4 (the lz4 run of 2026-10-30): a
/// header never seeds a piece, even with a public function written in it;
/// the helpers a piece's C calls in headers are listed per header,
/// transitively (a helper calling a helper), own statics excluded.
#[test]
fn planner_never_cuts_a_piece_from_a_header_and_lists_its_helpers() {
    let mut facts = sample_facts();
    facts.files.push(FileRecord {
        path: "src/util.h".into(),
        hash: "blake3:u".into(),
        includes: vec![],
    });
    for (name, visibility) in [
        ("src/util.h::is_dir", "internal"),
        ("src/util.h::stat_of", "internal"),
        ("src/util.h::unused", "internal"),
        ("odd_public_in_header", "public"),
    ] {
        facts.symbols.push(SymbolRecord {
            name: name.into(),
            kind: "function".into(),
            file: "src/util.h".into(),
            visibility: visibility.into(),
            signature: format!("int {}(void)", name.rsplit("::").next().unwrap()),
            span: (1, 1),
        });
    }
    for (from, file, to) in [
        ("alpha", "src/a.c", "src/util.h::is_dir"),
        ("alpha", "src/a.c", "odd_public_in_header"),
        ("src/util.h::is_dir", "src/util.h", "src/util.h::stat_of"),
        ("src/util.h::unused", "src/util.h", "src/util.h::stat_of"),
    ] {
        facts.refs.push(RefRecord {
            from: from.into(),
            file: file.into(),
            to: to.into(),
            refkind: "call".into(),
            resolved: true,
        });
    }
    let units = planner::compute_units(&facts).unwrap();
    let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
    assert_eq!(ids, vec!["u-b", "u-a"], "no u-util");
    assert_eq!(units[1].depends_on, vec!["u-b".to_string()]);
    assert_eq!(
        facts.header_helpers(&["src/a.c".to_string()]),
        vec![(
            "src/util.h".to_string(),
            vec![
                "src/util.h::is_dir".to_string(),
                "src/util.h::stat_of".to_string()
            ]
        )],
        "the helpers a.c reaches, not `unused`, not a.c's own static"
    );
    assert!(facts.header_helpers(&["src/b.c".to_string()]).is_empty());
    assert!(
        planner::is_header("x/y.h") && planner::is_header("y.hpp") && !planner::is_header("y.c")
    );
}

#[test]
fn planner_merges_cycles() {
    let mut facts = sample_facts();
    facts.refs.push(RefRecord {
        from: "beta".into(),
        file: "src/b.c".into(),
        to: "alpha".into(),
        refkind: "call".into(),
        resolved: true,
    });
    let units = planner::compute_units(&facts).unwrap();
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].id, "u-a-b");
    assert!(units[0].depends_on.is_empty());
}

#[test]
fn reconcile_preserves_human_state() {
    let dir = temp_dir("plan-rec");
    let path = dir.join("plan.toml");
    let mut computed = vec![ComputedUnit {
        id: "u-a".into(),
        files: vec!["src/a.c".into()],
        symbols: vec!["alpha".into()],
        interface: vec!["int alpha(void)".into()],
        not_built: vec![],
        build_only: vec![],
        link_names: Default::default(),
        variables: Vec::new(),
        variable_interface: Vec::new(),
        depends_on: vec![],
        needs: vec![],
        uses_variables: vec![],
        uses_functions: vec![],
        built_calls: vec![],
        cut: None,
        cut_from: None,
        source_hash: "blake3:v1".into(),
    }];
    plan::reconcile(&path, "demo", &computed).unwrap();

    // A human edits: status, a comment, and an unknown field.
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replace(
        "status = \"pending\"",
        "status = \"in-progress\" # reviewed by human\nrisk_notes = \"tricky aliasing\"",
    );
    std::fs::write(&path, &text).unwrap();

    // Replan with a changed hash and a new unit. The scanner has learnt
    // that one of u-a's functions was static all along (the lz4 run of
    // 2026-11-08): its symbol goes, and so must its signature.
    computed[0].source_hash = "blake3:v2".into();
    computed[0].symbols = vec!["alpha".into(), "gamma".into()];
    computed[0].interface = vec!["int alpha(void)".into(), "int gamma(int)".into()];
    computed.push(ComputedUnit {
        id: "u-b".into(),
        files: vec!["src/b.c".into()],
        symbols: vec!["beta".into()],
        interface: vec![],
        not_built: vec![],
        build_only: vec![],
        link_names: Default::default(),
        variables: Vec::new(),
        variable_interface: Vec::new(),
        depends_on: vec![],
        needs: vec![],
        uses_variables: vec![],
        uses_functions: vec![],
        built_calls: vec![],
        cut: None,
        cut_from: None,
        source_hash: "blake3:bb".into(),
    });
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert_eq!(changes.len(), 2, "{changes:?}");

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("# reviewed by human"),
        "comment lost:\n{text}"
    );
    assert!(text.contains("risk_notes"), "unknown field lost:\n{text}");
    assert!(text.contains("blake3:v2"), "hash not updated:\n{text}");
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(loaded.units.len(), 2);
    assert_eq!(loaded.units[0].status, UnitStatus::InProgress);
    assert_eq!(loaded.units[0].symbols, ["alpha", "gamma"]);
    assert_eq!(
        loaded.units[0].interface,
        ["int alpha(void)", "int gamma(int)"],
        "the signatures follow the symbols on a refresh"
    );

    // A third replan without u-b blocks it but keeps it.
    let u_b = computed.pop().unwrap();
    plan::reconcile(&path, "demo", &computed).unwrap();
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(loaded.units[1].status, UnitStatus::Blocked);

    // Computed again (a scanner fix gave its functions back), the planner
    // lifts its own block; a block a person set by hand it leaves alone.
    computed.push(u_b);
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert!(
        changes.iter().any(|c| c.contains("u-b: pending again")),
        "{changes:?}"
    );
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(loaded.units[1].status, UnitStatus::Pending);
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replacen(
        "status = \"pending\"",
        "status = \"blocked\" # not this version",
        1,
    );
    std::fs::write(&path, &text).unwrap();
    plan::reconcile(&path, "demo", &computed).unwrap();
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(
        loaded.units[1].status,
        UnitStatus::Blocked,
        "a person's block stays"
    );
}

fn lz4hc_unit() -> ComputedUnit {
    ComputedUnit {
        id: "u-lz4hc".into(),
        files: vec!["lib/lz4hc.c".into()],
        symbols: vec!["LZ4_compressHC".into()],
        interface: vec!["int LZ4_compressHC(void)".into()],
        not_built: vec![],
        build_only: vec![],
        link_names: Default::default(),
        variables: Vec::new(),
        variable_interface: Vec::new(),
        depends_on: vec![],
        needs: vec![],
        uses_variables: vec![],
        uses_functions: vec![],
        built_calls: vec![],
        cut: None,
        cut_from: None,
        source_hash: "blake3:v1".into(),
    }
}

/// A function the build leaves out is written to `not_built` with a change
/// line; when the build has it again the key goes, with no line of its own.
#[test]
fn reconcile_writes_and_clears_not_built() {
    let dir = temp_dir("plan-notbuilt");
    let path = dir.join("plan.toml");
    let mut computed = vec![lz4hc_unit()];
    computed[0].not_built = vec!["LZ4HC_hexOut".into(), "LZ4HC_dump".into()];
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert!(
        changes.contains(
            &"unit u-lz4hc: left out LZ4HC_hexOut, LZ4HC_dump — in the source, not compiled in \
              this build"
                .to_string()
        ),
        "{changes:?}"
    );
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(loaded.units[0].not_built, ["LZ4HC_hexOut", "LZ4HC_dump"]);
    assert!(loaded.units[0].build_only.is_empty());

    // The same again: nothing new to say.
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert!(changes.is_empty(), "{changes:?}");

    // Cleared: the key goes, and the plan says the functions are back.
    computed[0].not_built.clear();
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert_eq!(
        changes,
        ["unit u-lz4hc: no longer leaves out LZ4HC_hexOut, LZ4HC_dump"]
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("not_built"), "{text}");
}

/// Build names the scan does not know are written to `build_only` with a
/// change line that says nothing was left out; cleared, the key goes.
#[test]
fn reconcile_writes_and_clears_build_only() {
    let dir = temp_dir("plan-buildonly");
    let path = dir.join("plan.toml");
    let mut computed = vec![ComputedUnit {
        id: "u-xxhash".into(),
        ..lz4hc_unit()
    }];
    plan::reconcile(&path, "demo", &computed).unwrap();
    computed[0].build_only = vec!["LZ4_XXH32".into(), "LZ4_XXH64".into()];
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert_eq!(
        changes,
        [
            "unit u-xxhash: the build's function names differ from the source's (2 the scan does \
          not know) — nothing left out"
        ],
    );
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(loaded.units[0].build_only, ["LZ4_XXH32", "LZ4_XXH64"]);
    assert!(loaded.units[0].not_built.is_empty());

    computed[0].build_only.clear();
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert!(changes.is_empty(), "{changes:?}");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("build_only"), "{text}");
}

/// A rename the build makes certain is written to `link_names` with a change
/// line in words, replacing the unexplained `build_only` the plan held
/// before; the plan's `symbols` stay the source's and the unit answers each
/// name's link name. Cleared, the key goes with a line of its own.
#[test]
fn reconcile_writes_and_clears_link_names() {
    let dir = temp_dir("plan-linknames");
    let path = dir.join("plan.toml");
    let base = ComputedUnit {
        id: "u-xxhash".into(),
        files: vec!["lib/xxhash.c".into()],
        symbols: vec!["XXH32".into(), "XXH64".into(), "XXH_versionNumber".into()],
        interface: vec![
            "unsigned int XXH32 (const void* input, size_t len, unsigned int seed)".into(),
            "unsigned long long XXH64 (const void* input, size_t len, unsigned long long s)".into(),
            "unsigned XXH_versionNumber (void)".into(),
        ],
        ..lz4hc_unit()
    };
    let mut computed = vec![ComputedUnit {
        build_only: vec!["LZ4_XXH32".into(), "LZ4_XXH64".into()],
        ..base.clone()
    }];
    plan::reconcile(&path, "demo", &computed).unwrap();
    computed[0].build_only.clear();
    computed[0].link_names = [
        ("XXH32", "LZ4_XXH32"),
        ("XXH64", "LZ4_XXH64"),
        ("XXH_versionNumber", "LZ4_XXH_versionNumber"),
    ]
    .into_iter()
    .map(|(s, b)| (s.to_string(), b.to_string()))
    .collect();
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert_eq!(
        changes,
        [
            "unit u-xxhash: this build puts LZ4_ in front of its 3 function names (XXH32 is \
             built as LZ4_XXH32) — recorded"
        ]
    );
    let loaded = Plan::load(&path).unwrap();
    let u = &loaded.units[0];
    assert!(u.build_only.is_empty());
    assert_eq!(u.symbols, ["XXH32", "XXH64", "XXH_versionNumber"]);
    assert_eq!(u.link_name("XXH64"), "LZ4_XXH64");
    assert_eq!(u.link_name("unknown"), "unknown");
    assert_eq!(
        u.link_symbols(),
        ["LZ4_XXH32", "LZ4_XXH64", "LZ4_XXH_versionNumber"]
    );
    assert_eq!(plan::link_prefix(&u.link_names), Some("LZ4_"));

    // The same again: nothing new to say, nothing rewritten.
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(plan::reconcile(&path, "demo", &computed)
        .unwrap()
        .is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // A partial rename says how many of the functions it covers.
    computed[0].link_names.remove("XXH_versionNumber");
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert_eq!(
        changes,
        [
            "unit u-xxhash: this build puts LZ4_ in front of 2 of its 3 function names (XXH32 \
             is built as LZ4_XXH32) — recorded"
        ]
    );

    // Cleared: the key goes, said in words.
    computed[0].link_names.clear();
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert_eq!(
        changes,
        ["unit u-xxhash: the build no longer renames its functions"]
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("link_names"), "{text}");
}

/// A plan written with neither field reconciles to the very same text.
#[test]
fn reconcile_without_build_fields_keeps_the_plan_byte_identical() {
    let dir = temp_dir("plan-nobuild");
    let path = dir.join("plan.toml");
    let computed = vec![lz4hc_unit()];
    plan::reconcile(&path, "demo", &computed).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    assert!(!before.contains("not_built") && !before.contains("build_only"));
    assert!(!before.contains("link_names"));
    let changes = plan::reconcile(&path, "demo", &computed).unwrap();
    assert!(changes.is_empty(), "{changes:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn adopt_existing_ids_matches_by_file_overlap() {
    let dir = temp_dir("plan-adopt");
    let path = dir.join("plan.toml");
    std::fs::write(
        &path,
        "schema_version = 1\ntarget = \"demo\"\n\n[[unit]]\nid = \"u001-legacy\"\nstatus = \"verified\"\nfiles = [\"src/a.c\"]\n",
    )
    .unwrap();
    let existing = Plan::load(&path).unwrap();
    let mut computed = vec![
        ComputedUnit {
            id: "u-a".into(),
            files: vec!["src/a.c".into()],
            symbols: vec![],
            interface: vec![],
            not_built: vec![],
            build_only: vec![],
            link_names: Default::default(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: vec![],
            needs: vec![],
            uses_variables: vec![],
            uses_functions: vec![],
            built_calls: vec![],
            cut: None,
            cut_from: None,
            source_hash: "blake3:x".into(),
        },
        ComputedUnit {
            id: "u-b".into(),
            files: vec!["src/b.c".into()],
            symbols: vec![],
            interface: vec![],
            not_built: vec![],
            build_only: vec![],
            link_names: Default::default(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: vec!["u-a".into()],
            needs: vec![],
            uses_variables: vec![],
            uses_functions: vec![],
            built_calls: vec![],
            cut: None,
            cut_from: None,
            source_hash: "blake3:y".into(),
        },
    ];
    plan::adopt_existing_ids(&mut computed, &existing);
    assert_eq!(computed[0].id, "u001-legacy");
    assert_eq!(computed[1].depends_on, vec!["u001-legacy".to_string()]);
    plan::reconcile(&path, "demo", &computed).unwrap();
    let loaded = Plan::load(&path).unwrap();
    assert_eq!(loaded.units.len(), 2);
    assert_eq!(
        loaded.units[0].status,
        UnitStatus::Verified,
        "status must survive"
    );
}

#[test]
fn execution_order_rejects_missing_and_cycles() {
    let dir = temp_dir("plan-order");
    let path = dir.join("plan.toml");
    std::fs::write(
        &path,
        "schema_version = 1\n[[unit]]\nid = \"a\"\nstatus = \"pending\"\ndepends_on = [\"ghost\"]\n",
    )
    .unwrap();
    let plan_doc = Plan::load(&path).unwrap();
    assert!(plan_doc.execution_order().is_err());

    std::fs::write(
        &path,
        "schema_version = 1\n[[unit]]\nid = \"a\"\nstatus = \"pending\"\ndepends_on = [\"b\"]\n[[unit]]\nid = \"b\"\nstatus = \"pending\"\ndepends_on = [\"a\"]\n",
    )
    .unwrap();
    let plan_doc = Plan::load(&path).unwrap();
    let err = plan_doc.execution_order().unwrap_err();
    assert!(err.to_string().contains("cycle"), "{err}");
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ruharness-test-{tag}-{}", std::process::id()));
    harness_core::test_folders::register(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn split_cycle_keeps_both_units() {
    // Regression (M1 review blocker): a merged cycle unit that splits must
    // not collapse both clusters onto one id / corrupt the plan. Neither
    // cluster is that unit any more, so neither takes its id: the unit
    // someone worked on is set aside, never deleted.
    let dir = temp_dir("plan-split");
    let path = dir.join("plan.toml");
    std::fs::write(
        &path,
        "schema_version = 1\ntarget = \"demo\"\n\n[[unit]]\nid = \"u-a-b\"\nstatus = \"in-progress\"\nfiles = [\"src/a.c\", \"src/b.c\"]\n",
    )
    .unwrap();
    let existing = Plan::load(&path).unwrap();
    let mut computed = vec![
        ComputedUnit {
            id: "u-b".into(),
            files: vec!["src/b.c".into()],
            symbols: vec![],
            interface: vec![],
            not_built: vec![],
            build_only: vec![],
            link_names: Default::default(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: vec![],
            needs: vec![],
            uses_variables: vec![],
            uses_functions: vec![],
            built_calls: vec![],
            cut: None,
            cut_from: None,
            source_hash: "blake3:b".into(),
        },
        ComputedUnit {
            id: "u-a".into(),
            files: vec!["src/a.c".into()],
            symbols: vec![],
            interface: vec![],
            not_built: vec![],
            build_only: vec![],
            link_names: Default::default(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: vec!["u-b".into()],
            needs: vec![],
            uses_variables: vec![],
            uses_functions: vec![],
            built_calls: vec![],
            cut: None,
            cut_from: None,
            source_hash: "blake3:a".into(),
        },
    ];
    plan::adopt_existing_ids(&mut computed, &existing);
    let ids: Vec<&str> = computed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, vec!["u-b", "u-a"], "each keeps its own id");
    plan::reconcile(&path, "demo", &computed).unwrap();
    let loaded = Plan::load(&path).unwrap();
    assert!(loaded.execution_order().is_ok());
    let now: Vec<(&str, UnitStatus)> = loaded
        .units
        .iter()
        .map(|u| (u.id.as_str(), u.status))
        .collect();
    assert_eq!(
        now,
        [
            ("u-a-b", UnitStatus::Blocked),
            ("u-b", UnitStatus::Pending),
            ("u-a", UnitStatus::Pending),
        ]
    );
}

/// `compute_units_in` sizes a call circle's files on disk and reads the
/// target's own limit: over it the circle is cut, unless the plan as it
/// stands holds it as one piece someone worked on; a file that is not there
/// to be sized leaves it whole.
#[test]
fn a_circle_is_cut_by_its_size_on_disk_and_the_targets_limit() {
    let dir = temp_dir("cut-on-disk");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for name in ["src/a.c", "src/b.c"] {
        std::fs::write(dir.join(name), "x".repeat(6_000)).unwrap();
    }
    let limit = |value: &str| {
        std::fs::write(
            dir.join("harness.toml"),
            format!("schema_version = 1\n[target]\nname = \"demo\"\nsource_dir = \"src\"\n{value}"),
        )
        .unwrap();
        harness_core::TargetContext::load(&dir).unwrap()
    };
    let mut facts = sample_facts();
    facts.refs.push(RefRecord {
        from: "beta".into(),
        file: "src/b.c".into(),
        to: "alpha".into(),
        refkind: "call".into(),
        resolved: true,
    });
    let ids = |ctx: &harness_core::TargetContext, existing: Option<&Plan>| -> Vec<String> {
        planner::compute_units_in(ctx, &facts, existing)
            .unwrap()
            .into_iter()
            .map(|u| u.id)
            .collect()
    };
    // 12,000 bytes: under the default limit, and exactly this one.
    assert_eq!(ids(&limit(""), None), ["u-a-b"]);
    assert_eq!(
        ids(&limit("[plan]\ncut_cycles_above_bytes = 12000\n"), None),
        ["u-a-b"]
    );
    let small = limit("[plan]\ncut_cycles_above_bytes = 11999\n");
    assert_eq!(ids(&small, None), ["u-a", "u-b"]);
    for (status, want) in [
        ("pending", &["u-a", "u-b"][..]),
        ("in-progress", &["u-a-b"]),
        ("verified", &["u-a-b"]),
        ("merged", &["u-a-b"]),
        ("blocked", &["u-a-b"]),
    ] {
        let plan = Plan::parse(
            &dir.join("plan.toml"),
            &format!(
                "schema_version = 1\n[[unit]]\nid = \"u-a-b\"\nstatus = \"{status}\"\n\
                 files = [\"src/a.c\", \"src/b.c\"]\n"
            ),
        )
        .unwrap();
        assert_eq!(ids(&small, Some(&plan)), want, "{status}");
    }
    std::fs::remove_file(dir.join("src/b.c")).unwrap();
    assert_eq!(ids(&small, None), ["u-a-b"]);
}

#[test]
fn reconcile_rejects_duplicate_computed_ids() {
    let dir = temp_dir("plan-dup");
    let path = dir.join("plan.toml");
    let cu = ComputedUnit {
        id: "u-x".into(),
        files: vec!["src/x.c".into()],
        symbols: vec![],
        interface: vec![],
        not_built: vec![],
        build_only: vec![],
        link_names: Default::default(),
        variables: Vec::new(),
        variable_interface: Vec::new(),
        depends_on: vec![],
        needs: vec![],
        uses_variables: vec![],
        uses_functions: vec![],
        built_calls: vec![],
        cut: None,
        cut_from: None,
        source_hash: "blake3:x".into(),
    };
    let err = plan::reconcile(&path, "demo", &[cu.clone(), cu]).unwrap_err();
    assert!(err.to_string().contains("duplicate unit id"), "{err}");
}

#[test]
fn stem_collision_units_both_survive() {
    // Regression (M1 review blocker): same-stem files in different dirs must
    // not silently drop a unit.
    let mut facts = sample_facts();
    facts.files.push(FileRecord {
        path: "src2/a.c".into(),
        hash: "blake3:a2".into(),
        includes: vec![],
    });
    facts.symbols.push(SymbolRecord {
        name: "alpha2".into(),
        kind: "function".into(),
        file: "src2/a.c".into(),
        visibility: "public".into(),
        signature: "int alpha2(void)".into(),
        span: (1, 2),
    });
    let units = planner::compute_units(&facts).unwrap();
    assert_eq!(
        units.len(),
        3,
        "{:?}",
        units.iter().map(|u| &u.id).collect::<Vec<_>>()
    );
    let ids: std::collections::BTreeSet<&str> = units.iter().map(|u| u.id.as_str()).collect();
    assert!(ids.contains("u-src-a"), "{ids:?}");
    assert!(ids.contains("u-src2-a"), "{ids:?}");
}

#[test]
fn target_config_cannot_request_unbounded_llm_spend() {
    // Regression (M3 review): harness.toml is hostile input.
    let dir = temp_dir("cfg-clamp");
    let base = "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n";
    std::fs::write(
        dir.join("harness.toml"),
        format!("{base}[llm.migrate]\nmax_repairs = 4294967295\n"),
    )
    .unwrap();
    let err = harness_core::TargetContext::load(&dir).unwrap_err();
    assert!(err.to_string().contains("max_repairs"), "{err}");
    std::fs::write(
        dir.join("harness.toml"),
        format!("{base}[llm]\nmax_tokens = 1000000\n"),
    )
    .unwrap();
    assert!(harness_core::TargetContext::load(&dir).is_err());
    std::fs::write(
        dir.join("harness.toml"),
        format!("{base}[llm.migrate]\nmax_repairs = 3\n"),
    )
    .unwrap();
    assert!(harness_core::TargetContext::load(&dir).is_ok());
}

/// `source_dir = "."` (the target root) and `"./src"` are spellings of their
/// folders: include_dirs inside them load (check 7); outside still refused.
#[test]
fn include_dirs_are_read_against_the_source_dirs_own_spelling() {
    let dir = temp_dir("cfg-include-dirs");
    let write = |source: &str, include: &str| {
        std::fs::write(
            dir.join("harness.toml"),
            format!(
                "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"{source}\"\n\
                 include_dirs = [\"{include}\"]\n"
            ),
        )
        .unwrap();
    };
    for (source, include) in [
        (".", "include"),
        ("./", "src/inc"),
        ("./src", "src/inc"),
        ("src", "src"),
    ] {
        write(source, include);
        assert!(
            harness_core::TargetContext::load(&dir).is_ok(),
            "{source} with {include}"
        );
    }
    write("src", "other");
    assert!(harness_core::TargetContext::load(&dir).is_err());
    write("src", "srcother");
    assert!(harness_core::TargetContext::load(&dir).is_err());
}

#[test]
fn hostile_plan_paths_are_refused_at_load() {
    // Regression (M3 design review): plan fields become path components.
    let dir = temp_dir("plan-paths");
    let path = dir.join("plan.toml");
    for bad in [
        "id = \"../../etc\"\nstatus = \"pending\"\n",
        "id = \"ok\"\nstatus = \"pending\"\nfiles = [\"/etc/passwd\"]\n",
        "id = \"ok\"\nstatus = \"pending\"\n[unit.oracle]\nkind = \"x\"\nrust_crate = \"../up\"\n",
        "id = \"ok\"\nstatus = \"pending\"\n[unit.oracle]\nkind = \"x\"\ndriver = \"a/../../b.c\"\n",
    ] {
        std::fs::write(&path, format!("schema_version = 1\n[[unit]]\n{bad}")).unwrap();
        assert!(Plan::load(&path).is_err(), "accepted hostile plan: {bad}");
    }
}

/// §R4 CR-11 (docs/CHAT-PANE-DESIGN.md): a FIFO planted where a trace file
/// is expected is refused without blocking (here, not in the lib's tests:
/// making one forks, and a fork there can hold the lock tests' lock).
#[test]
fn read_regular_never_blocks_on_a_fifo() {
    let dir = std::env::temp_dir().join(format!("ruharness-fifo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join("k.response.json");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let err = harness_core::ledger::read_regular(&fifo, 10)
        .unwrap_err()
        .to_string();
    assert!(err.contains("not a regular file"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fix check 2 N4 (moved here from the lib's tests, review: the fork that
/// makes a FIFO held the lock tests' lock — `a_reader_never_makes_a_writer_fail`
/// failed under load for that): a FIFO named `x.c` in source_dir is no sign
/// of stale facts.
#[test]
fn a_fifo_named_like_a_c_file_is_no_sign_of_stale_facts() {
    let dir = std::env::temp_dir().join(format!("ruharness-stale-fifo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let dir = dir.canonicalize().unwrap();
    std::fs::write(
        dir.join("harness.toml"),
        "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/main.c"), "int main;").unwrap();
    let ctx = harness_core::config::TargetContext::load(&dir).unwrap();
    let facts = harness_core::Facts {
        files: vec![harness_core::facts::FileRecord {
            path: "src/main.c".into(),
            hash: harness_core::hash::file_hash(&dir.join("src/main.c")).unwrap(),
            includes: Vec::new(),
        }],
        ..harness_core::Facts::default()
    };
    let made = std::process::Command::new("mkfifo")
        .arg(dir.join("src/pipe.c"))
        .status()
        .unwrap();
    assert!(made.success());
    assert!(harness_core::features::program_digest_now(&ctx, &facts).starts_with("blake3:"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// docs/PROJECT-MAP-DESIGN.md §3.7: the folder form keeps its v1 program
/// record byte for byte — zopfli's committed digest (in its features map and
/// its unit's last green verdict) does not move.
#[test]
fn zopfli_keeps_its_committed_v1_program_digest() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli");
    harness_core::adopt::testing::adopt(&root);
    let ctx = harness_core::config::TargetContext::load(&root).unwrap();
    let facts = Facts::load(&root.join("migration/facts.jsonl")).unwrap();
    assert_eq!(
        harness_core::features::program_digest_now(&ctx, &facts),
        "blake3:d191be5c4b9a2380dc6a075da3c8dccc92216562d1103bc82c7dc6d8a9e75d64"
    );
    assert!(harness_core::features::unrecorded_program_files(&ctx, &facts).is_empty());
}

/// A reply limit is real, and a reported size measured, only where the
/// harness calls the model itself.
#[test]
fn the_harness_calls_the_model_only_through_a_live_provider() {
    use harness_core::config::harness_calls_the_model;
    for calls in ["anthropic", "openai-compat", "my-gateway", "demo"] {
        assert!(harness_calls_the_model(calls), "{calls}");
    }
    for does_not in ["external", "replay", "human"] {
        assert!(!harness_calls_the_model(does_not), "{does_not}");
    }
}

/// What the shell itself makes of a line the program's path was put in. Here,
/// and not beside the function's other test: a process that is starting holds
/// a copy of every open file for a moment, so a lock another test of the same
/// test program has just dropped would still read as held.
#[test]
fn the_shell_reads_the_programs_path_as_one_word() {
    let path = "/t/my tool's $x";
    for line in ["{program}", "\"{program}\"", "'{program}'"] {
        let line = harness_core::own_tests::line_with(&format!("printf %s {line}"), path);
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &line])
            .output()
            .expect("sh");
        assert!(out.status.success(), "{line}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), path, "{line}");
    }
}
