use super::*;

// ---------------------------------------------------------------------------
// Encoding, FILENAMEWILD fallback and dictionary integration
// ---------------------------------------------------------------------------

#[test]
fn legacy_windows1252_trigger_file_reads() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("legacy-trigger.xml");
    // Declared ISO-8859-1, CRLF, 'ä' as byte 0xE4, no XML declaration BOM.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\r\n<ModOps>\r\n<ModOp Type=\"addNextSibling\" GUID='130248'><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID><Name>Forschungsinstitut ");
    bytes.push(0xE4);
    bytes.extend_from_slice(b"</Name></Standard><Trigger><TriggerCondition><Template>ConditionAlwaysTrue</Template></TriggerCondition></Trigger></Values></Asset></ModOp>\r\n</ModOps>\r\n");
    fs::write(&path, &bytes).expect("write legacy file");

    let read = read_trigger_state_file(&path).expect("read Windows-1252 trigger file");
    assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);
}

#[test]
fn trigger_names_use_editor_cache_global_lang() {
    use modtool_features::triggers::TriggerNames;

    let mut cache = modtool_anno::cache::EditorCache::new("english");
    cache
        .global_lang
        .insert("118940".to_owned(), "Research &amp; Institute".to_owned());
    cache.global_lang.insert("0".to_owned(), "Zero".to_owned());
    cache
        .global_lang
        .insert("not-a-guid".to_owned(), "Ignored".to_owned());
    let names = TriggerNames::from_editor_cache(&cache);
    assert_eq!(names.len(), 2);
    assert!(!names.is_empty());
    assert_eq!(names.text_for(g(118_940)), "Research & Institute");
    assert_eq!(names.text_for_id("0"), "Zero");
    assert_eq!(names.text_for_id("777"), "777");

    // Same construction from a raw global_lang map.
    let mut map = std::collections::HashMap::new();
    map.insert("118940".to_owned(), "Research Institute".to_owned());
    let from_map = TriggerNames::from_global_lang(&map);
    assert_eq!(from_map.text_for(g(118_940)), "Research Institute");
}

#[test]
fn import_trigger_falls_back_to_t_all_when_trigger_file_is_missing_or_empty() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    fs::create_dir_all(root.join("_tAll")).expect("create _tAll");
    let all_asset = trigger_definition_asset(
        333,
        "FromAll",
        &population_condition(15_000_002, 333),
        "UnlockAssets",
        601_470,
    );
    fs::write(root.join("_tAll/333 [FromAll].xml"), wrap_asset(&all_asset))
        .expect("write _tAll asset");
    // An empty file in Trigger/ triggers the _tAll fallback (legacy
    // `FileGetSize($RET) = 0` check).
    fs::write(root.join("Trigger/333 [FromAll].xml"), b"").expect("write empty trigger file");
    let store = TriggerCacheStore::new(&root);
    let imported = store
        .import_trigger("333", TriggerRole::Unlock)
        .expect("fallback import")
        .expect("found in _tAll");
    assert!(imported.file.ends_with("_tAll/333 [FromAll].xml"));
    assert_eq!(imported.info.expect("info").amount, 333);
    assert!(
        store
            .find_trigger_definition_file("333")
            .expect("find")
            .is_some()
    );

    // No Trigger/*.xml file at all, only _tAll: FILENAMEWILD's second
    // FileFindFirstFile searches _tAll/<GUID>* and finds it there.
    fs::write(
        root.join("_tAll/444 [OnlyAll].xml"),
        wrap_asset(&trigger_definition_asset(
            444,
            "OnlyAll",
            &population_condition(15_000_002, 444),
            "UnlockAssets",
            601_470,
        )),
    )
    .expect("write only _tAll");
    let only_all = store
        .find_trigger_definition_file("444")
        .expect("find")
        .expect("found in _tAll");
    assert!(only_all.ends_with("_tAll/444 [OnlyAll].xml"));
    let imported = store
        .import_trigger("444", TriggerRole::Unlock)
        .expect("import from _tAll")
        .expect("found");
    assert_eq!(imported.info.expect("info").amount, 444);
}

#[test]
fn bundled_autoi_saved_trigger_files_round_trip_through_modtriggerfromfile() {
    let editor_files = repo_root().join("ModTool_5.5/ModTool/EditorFiles");
    let research = editor_files.join("Godlike/ResearchInstituteTrigger.xml");
    let docklands = editor_files.join("TradeContractFeature/DocklandsTrigger.xml");
    if !research.is_file() || !docklands.is_file() {
        eprintln!(
            "skipping bundled AutoIt-saved trigger files: not present under ModTool_5.5/ModTool/EditorFiles"
        );
        return;
    }

    // ResearchInstituteTrigger.xml: two population triggers for 118940,
    // context 114330, amounts 200 (unhide) and 300 (unlock).
    let read = read_trigger_state_file(&research).expect("read ResearchInstituteTrigger.xml");
    assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(read.condition_count, 2);
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(114_330), Some(200)));
    assert_eq!(state.unlock_population, target(Some(114_330), Some(300)));
    // The header GUIDs were allocated by AutoIt (1400000025/26).
    assert_eq!(read.trigger_guids, vec![g(1_400_000_025), g(1_400_000_026)]);

    // DocklandsTrigger.xml: population 1 and 250 at 15000002.
    let read = read_trigger_state_file(&docklands).expect("read DocklandsTrigger.xml");
    assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(1)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(250)));
    assert_eq!(read.trigger_guids, vec![g(1_400_000_023), g(1_400_000_024)]);

    // Regenerating from the parsed state yields the same trigger elements
    // (GUIDs/names/template/condition/actions) as the AutoIt-saved file. The
    // old file additionally has an XML declaration and per-ModOp `Autor:`
    // comments from an older beautifier; the 5.5 OUTPUTTRIGGER* bytes do not
    // contain those, so compare parsed trigger assets instead of raw bytes.
    let mut registry = registry_reserving(1_400_000_000, 23);
    let names = names_for(&[(118_940, "Forschungsinstitut")]);
    let mut docklands_state = TriggerState::new(TriggerMode::Population);
    docklands_state.unhide_population = target(Some(15_000_002), Some(1));
    docklands_state.unlock_population = target(Some(15_000_002), Some(250));
    let generated = create_trigger_document(
        &mut registry,
        g(601_470),
        &docklands_state,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("regenerate docklands trigger");
    let generated_doc = Document::parse(&generated.xml).expect("parse generated");
    let old_doc =
        Document::parse(&fs::read_to_string(&docklands).expect("read old")).expect("parse old");
    let generated_assets = collect_trigger_assets(&generated_doc);
    let old_assets = collect_trigger_assets(&old_doc);
    assert_eq!(generated_assets.len(), old_assets.len());
    for (new_asset, old_asset) in generated_assets.iter().zip(old_assets.iter()) {
        assert_eq!(new_asset.guid, old_asset.guid);
        assert_eq!(new_asset.name.as_deref(), Some("MOD Trigger"));
        assert_eq!(new_asset.conditions, old_asset.conditions);
        assert_eq!(new_asset.actions, old_asset.actions);
        assert_eq!(new_asset.has_reset_trigger, old_asset.has_reset_trigger);
        assert_eq!(new_asset.has_trigger_setup, old_asset.has_trigger_setup);
    }
}
