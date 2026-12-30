use super::*;

// ---------------------------------------------------------------------------
// Compiler integration (new engine)
// ---------------------------------------------------------------------------

#[test]
fn trigger_document_compiles_as_a_mod_fragment_with_the_new_compiler() {
    let mut registry = GuidRegistry::new();
    let names = names_for(&[(118_940, "Research Institute")]);
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = target(Some(114_330), Some(200));
    state.unlock_population = target(Some(114_330), Some(300));
    let document = create_trigger_document(
        &mut registry,
        g(118_940),
        &state,
        &TriggerCreateOptions::default().with_reset_trigger(true),
        &names,
    )
    .expect("create trigger document");
    assert_eq!(document.reset_guid, Some(g(1_400_000_002)));

    let compiled = compile_fragments(
        &[ModOpsFragment::new("triggers.xml", document.xml.clone())],
        &CompileOptions::default().without_markers(),
    )
    .expect("compile trigger fragment");
    assert_eq!(compiled.fragments.len(), 1);
    assert_eq!(compiled.fragments[0].op_count, 3);
    assert_eq!(
        compiled.guids_used,
        vec![g(1_400_000_000), g(1_400_000_001), g(1_400_000_002)]
    );
    assert!(compiled.issues.is_empty(), "{:?}", compiled.issues);
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).expect("parse compiled assets.xml");
    assert!(
        parsed.is_valid(),
        "{}",
        modtool_mods::summarize_issues(parsed.issues())
    );
    assert_eq!(parsed.ops().len(), 3);
    assert!(
        compiled
            .assets_xml
            .contains("<TriggerAsset>1400000000</TriggerAsset>")
    );
    assert!(
        compiled
            .assets_xml
            .contains("<TriggerAsset>1400000001</TriggerAsset>")
    );
    assert!(compiled.assets_xml.contains("<Name>MOD Trigger</Name>"));
    // The compiled output contains the exact AutoIt trigger body (only the
    // outer compiled wrapper/whitespace around it is the compiler's).
    let first = &document.generation.triggers[0].xml;
    assert!(compiled.assets_xml.contains(first.trim_end()));
}
