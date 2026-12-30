use super::*;

// ---------------------------------------------------------------------------
// FINDTRIGGERS / IMPORTTRIGGERS
// ---------------------------------------------------------------------------

#[test]
fn find_triggers_imports_population_pair_and_then_uses_cache() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "130249 [Population Unhide].xml",
        &trigger_definition_asset(
            130_249,
            "Population Unhide",
            &population_condition(15_000_002, 250),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "130251 [Population Unlock].xml",
        &trigger_definition_asset(
            130_251,
            "Population Unlock",
            &population_condition(15_000_002, 750),
            "UnlockAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let pools = AssetPoolIndex::default();
    let mut chooser = FirstCandidate;
    let initial = TriggerState::default();
    let outcome = store
        .find_triggers(&pools, g(601_470), false, &initial, &mut chooser)
        .expect("find triggers");
    let (state, unlock, unhide, imports, cache_path, search) = match outcome {
        TriggerFindOutcome::Resolved {
            state,
            unlock,
            unhide,
            imports,
            cache_path,
            search,
        } => (state, unlock, unhide, imports, cache_path, search),
        other => panic!("expected Resolved, got {other:?}"),
    };
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(250)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(750)));
    assert_eq!(state.unhide_object, TriggerTarget::EMPTY);
    assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    assert_eq!(
        unlock.as_ref().expect("unlock").trigger_id,
        Some(g(130_251))
    );
    assert_eq!(
        unhide.as_ref().expect("unhide").trigger_id,
        Some(g(130_249))
    );
    assert_eq!(
        unlock.as_ref().expect("unlock").trigger_guid,
        Some(g(130_251))
    );
    assert_eq!(search.searched_files, 2);
    assert!(search.skipped.is_empty());
    assert_eq!(search.reachable_guids, vec![g(601_470)]);
    assert_eq!(cache_path, store.cache_path(g(601_470)));

    // Import order: unlock (mode 0) binds both halves to 750, then unhide
    // (mode 1) overrides only the unhide half to 250.
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0].role, TriggerRole::Unlock);
    assert_eq!(imports[1].role, TriggerRole::Unhide);
    let unlock_info = imports[0].info.expect("unlock info");
    assert_eq!(unlock_info.trigger_type, TriggerMode::Population);
    assert_eq!(unlock_info.action_code, 4);
    assert_eq!(unlock_info.amount, 750);
    assert_eq!(unlock_info.population_guid, g(15_000_002));
    let unhide_info = imports[1].info.expect("unhide info");
    assert_eq!(unhide_info.action_code, 5);
    assert_eq!(unhide_info.amount, 250);
    assert_eq!(
        imports[0].template.as_deref(),
        Some("ConditionPlayerCounter")
    );

    // Cache written with FORCE=1: 12 CRLF lines, binding/unhide values.
    assert_eq!(
        fs::read(&cache_path).expect("cache bytes"),
        b"1\r\n5\r\n250\r\n15000002\r\n1\r\n4\r\n750\r\n15000002\r\n\r\n\r\n\r\n\r\n"
    );

    // Second call: the cache is restored without scanning trigger definitions
    // (the directory is now gone).
    fs::remove_dir_all(root.join("Trigger")).expect("remove definitions");
    let mut chooser = FirstCandidate;
    let cached = store
        .find_triggers(&pools, g(601_470), false, &initial, &mut chooser)
        .expect("cached find");
    match cached {
        TriggerFindOutcome::Cached {
            state: restored,
            warnings,
        } => {
            assert_eq!(restored, state);
            assert!(warnings.is_empty());
        }
        other => panic!("expected Cached, got {other:?}"),
    }

    // Force deletes the cache and re-resolves. Recreate the definitions first.
    write_trigger_definition(
        &root,
        "130249 [Population Unhide].xml",
        &trigger_definition_asset(
            130_249,
            "Population Unhide",
            &population_condition(15_000_002, 250),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "130251 [Population Unlock].xml",
        &trigger_definition_asset(
            130_251,
            "Population Unlock",
            &population_condition(15_000_002, 750),
            "UnlockAssets",
            601_470,
        ),
    );
    let mut chooser = FirstCandidate;
    let forced = store
        .find_triggers(&pools, g(601_470), true, &initial, &mut chooser)
        .expect("forced find");
    let TriggerFindOutcome::Resolved {
        state: forced_state,
        ..
    } = forced
    else {
        panic!("expected Resolved after force");
    };
    assert_eq!(forced_state, state);
}

#[test]
fn find_triggers_binds_single_unlock_and_respects_unhide_only_imports() {
    // Only an unlock trigger -> mode 0 binds both halves to its value.
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "130240 [LockOnly].xml",
        &trigger_definition_asset(
            130_240,
            "LockOnly",
            &population_condition(15_000_002, 500),
            "UnlockAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find unlock only");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        unhide,
        imports,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert_eq!(
        unlock.expect("unlock candidate").trigger_id,
        Some(g(130_240))
    );
    assert!(unhide.is_none());
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(500)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(500)));
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].role, TriggerRole::Unlock);

    // Only an unhide trigger -> mode 1 overrides only the unhide half; the
    // previous unlock target stays untouched.
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "130241 [HideOnly].xml",
        &trigger_definition_asset(
            130_241,
            "HideOnly",
            &population_condition(15_000_002, 600),
            "UnhideAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut initial = TriggerState::new(TriggerMode::Population);
    initial.unhide_population = target(Some(15_000_002), Some(111));
    initial.unlock_population = target(Some(15_000_002), Some(999));
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("find unhide only");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        unhide,
        imports,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert!(unlock.is_none());
    assert_eq!(
        unhide.expect("unhide candidate").trigger_id,
        Some(g(130_241))
    );
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(600)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(999)));
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].role, TriggerRole::Unhide);
}

#[test]
fn find_triggers_sets_always_true_and_saves_cache_when_nothing_matches() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    // A valid trigger definition that references a different asset.
    write_trigger_definition(
        &root,
        "130250 [Other].xml",
        &trigger_definition_asset(
            130_250,
            "Other",
            &population_condition(15_000_002, 100),
            "UnlockAssets",
            999_999,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut initial = TriggerState::new(TriggerMode::Objects);
    initial.unhide_object = target(Some(1_010_052), Some(5));
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("find none");
    let TriggerFindOutcome::AlwaysTrue {
        state,
        cache_path,
        search,
    } = outcome
    else {
        panic!("expected AlwaysTrue, got {outcome:?}");
    };
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(
        state.unhide_object, initial.unhide_object,
        "other fields are preserved"
    );
    assert_eq!(search.unlock.len() + search.unhide.len(), 0);
    assert_eq!(search.searched_files, 1);
    assert_eq!(search.skipped.len(), 0);
    assert_eq!(cache_path, store.cache_path(g(601_470)));
    assert_eq!(
        fs::read(&cache_path).expect("cache"),
        b"0\r\n5\r\n\r\n\r\n0\r\n4\r\n\r\n\r\n5\r\n1010052\r\n\r\n\r\n"
    );
}

#[test]
fn find_triggers_reports_no_definitions_and_force_deletes_stale_cache() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let store = TriggerCacheStore::new(&root);
    let mut chooser = FirstCandidate;
    let initial = TriggerState::default();
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("empty definitions");
    assert!(matches!(outcome, TriggerFindOutcome::NoTriggerDefinitions));
    assert!(!store.cache_path(g(601_470)).exists());

    // Existing cache: force=false restores it; force=true deletes it and then
    // reports NoTriggerDefinitions because Trigger/ is still empty.
    store
        .save_state(g(601_470), &TriggerState::new(TriggerMode::Objects), true)
        .expect("seed cache");
    assert!(store.cache_path(g(601_470)).exists());
    let mut chooser = FirstCandidate;
    let cached = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("cached");
    assert!(matches!(cached, TriggerFindOutcome::Cached { .. }));
    let mut chooser = FirstCandidate;
    let forced = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            true,
            &initial,
            &mut chooser,
        )
        .expect("forced no definitions");
    assert!(matches!(forced, TriggerFindOutcome::NoTriggerDefinitions));
    assert!(!store.cache_path(g(601_470)).exists());
}

#[test]
fn find_triggers_skips_malformed_definitions_and_still_writes_cache() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    fs::write(
        root.join("Trigger").join("900 [broken].xml"),
        "<ModOps><ModOp Type=\"addNextSibling\" GUID='130248'><Asset><Template>Trigger</Template>",
    )
    .expect("write broken definition");
    fs::write(
        root.join("Trigger").join("901 [not-a-trigger].xml"),
        "<ModOps><ModOp Type=\"addNextSibling\" GUID='130248'><Asset><Template>Product</Template></Asset></ModOp></ModOps>",
    )
    .expect("write unrelated definition");
    let store = TriggerCacheStore::new(&root);
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find with broken definition");
    let TriggerFindOutcome::AlwaysTrue {
        state,
        search,
        cache_path,
    } = outcome
    else {
        panic!("expected AlwaysTrue");
    };
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(search.searched_files, 2);
    assert_eq!(
        search.skipped.len(),
        1,
        "malformed definition is reported: {:?}",
        search.skipped
    );
    assert!(search.skipped[0].message.contains("malformed"));
    assert!(cache_path.is_file());
}

#[test]
fn find_triggers_uses_the_chosen_unlock_trigger_for_both_conditions() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "140001 [Unlock A].xml",
        &trigger_definition_asset(
            140_001,
            "Unlock A",
            &population_condition(15_000_002, 100),
            "UnlockAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "140002 [Unlock B].xml",
        &trigger_definition_asset(
            140_002,
            "Unlock B",
            &population_condition(15_000_002, 200),
            "UnlockAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "140003 [Unhide C].xml",
        &trigger_definition_asset(
            140_003,
            "Unhide C",
            &population_condition(15_000_002, 300),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "140004 [Unhide D].xml",
        &trigger_definition_asset(
            140_004,
            "Unhide D",
            &population_condition(15_000_002, 400),
            "UnhideAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    // Choose the second candidate: Unlock B.
    let mut seen = Vec::new();
    let mut closure =
        |role: TriggerRole, candidates: &[modtool_features::triggers::TriggerDefinitionFile]| {
            seen.push((
                role,
                candidates
                    .iter()
                    .map(|candidate| {
                        candidate
                            .path
                            .file_name()
                            .expect("file name")
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect::<Vec<_>>(),
            ));
            Some(1)
        };
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut closure,
        )
        .expect("find with chooser");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        unhide,
        imports,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    // 63440: asked once, the answer gives both conditions.
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, TriggerRole::Unlock);
    assert_eq!(
        seen[0].1,
        vec!["140001 [Unlock A].xml", "140002 [Unlock B].xml"]
    );
    assert_eq!(unlock.expect("unlock").trigger_id, Some(g(140_002)));
    assert_eq!(unhide.expect("unhide").trigger_id, Some(g(140_002)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(200)));
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(200)));
    assert_eq!(imports.len(), 2);
    assert!(imports[0].file.ends_with("140002 [Unlock B].xml"));
    assert!(imports[1].file.ends_with("140002 [Unlock B].xml"));

    // An out-of-range chooser answer falls back to the first candidate.
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "150001 [First].xml",
        &trigger_definition_asset(
            150_001,
            "First",
            &population_condition(15_000_002, 100),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "150002 [Second].xml",
        &trigger_definition_asset(
            150_002,
            "Second",
            &population_condition(15_000_002, 200),
            "UnhideAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut out_of_range =
        |_: TriggerRole, _: &[modtool_features::triggers::TriggerDefinitionFile]| Some(99);
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut out_of_range,
        )
        .expect("find out of range");
    let TriggerFindOutcome::Resolved { state, imports, .. } = outcome else {
        panic!("expected Resolved");
    };
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(100)));
    assert!(imports[0].file.ends_with("150001 [First].xml"));
}

#[test]
fn only_population_conditions_change_the_editor() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("trigger.xml");
    let import = |condition: &str| {
        let asset = trigger_definition_asset(160_001, "T", condition, "UnlockAssets", 601_470);
        fs::write(&path, wrap_asset(&asset)).expect("write");
        import_trigger_file(&path, TriggerRole::Unlock).expect("import")
    };
    for (template, value) in [
        (
            "ConditionEvent",
            "<ConditionEvent><ConditionEvent>ObjectBuilt</ConditionEvent><ContextAsset>1010052</ContextAsset><EventCount>4</EventCount></ConditionEvent>",
        ),
        (
            "ConditionUnlocked",
            "<ConditionUnlocked><UnlockNeeded>1010520</UnlockNeeded></ConditionUnlocked>",
        ),
        ("ConditionAlwaysTrue", ""),
        (
            "ConditionIsDLCActive",
            "<ConditionIsDLCActive><DLC>10</DLC></ConditionIsDLCActive>",
        ),
    ] {
        let imported = import(&format!(
            "<Template>{template}</Template><Values><Condition/>{value}</Values>"
        ));
        assert_eq!(imported.template.as_deref(), Some(template));
        assert_eq!(imported.trigger_guid, Some(g(160_001)));
        assert!(
            imported.update.is_none() && imported.info.is_none(),
            "{template}"
        );
    }

    // With one value missing only the radio button changes.
    let partial = "<Template>ConditionPlayerCounter</Template><Values><Condition/><ConditionPlayerCounter><PlayerCounter>PopulationByLevel</PlayerCounter><Context>15000002</Context></ConditionPlayerCounter></Values>";
    let imported = import(partial);
    assert!(imported.info.is_none());
    let mut state = TriggerState::default();
    imported.apply_to(&mut state);
    assert_eq!(state, TriggerState::new(TriggerMode::Population));
}
