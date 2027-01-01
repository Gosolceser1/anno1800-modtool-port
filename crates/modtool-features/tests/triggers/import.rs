use super::*;

#[test]
fn import_trigger_resolves_by_id_with_mod_preference_and_validates_the_id() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let base = trigger_definition_asset(
        111,
        "Base",
        &population_condition(15_000_002, 100),
        "UnlockAssets",
        601_470,
    );
    let modified = trigger_definition_asset(
        111,
        "Modified",
        &population_condition(15_000_002, 200),
        "UnlockAssets",
        601_470,
    );
    fs::write(root.join("Trigger/111 [Name].xml"), wrap_asset(&base)).expect("write base");
    fs::write(
        root.join("Trigger/111 [Name_MOD].xml"),
        wrap_asset(&modified),
    )
    .expect("write mod");

    let plain = TriggerCacheStore::new(&root);
    let imported = plain
        .import_trigger("111", TriggerRole::Unlock)
        .expect("import by id")
        .expect("file found");
    assert!(imported.file.ends_with("111 [Name].xml"));
    assert_eq!(imported.info.expect("info").amount, 100);

    let prefer = TriggerCacheStore::new(&root).with_prefer_mods(true);
    let imported = prefer
        .import_trigger("111", TriggerRole::Unlock)
        .expect("import mod")
        .expect("file found");
    assert!(imported.file.ends_with("111 [Name_MOD].xml"));
    assert_eq!(imported.info.expect("info").amount, 200);

    // Invalid IDs (wildcards, traversal, letters) are rejected before any
    // filesystem globbing.
    assert!(matches!(
        plain.import_trigger("abc", TriggerRole::Unlock),
        Err(TriggerError::InvalidTriggerId(_))
    ));
    assert!(matches!(
        plain.find_trigger_definition_file("1*"),
        Err(TriggerError::InvalidTriggerId(_))
    ));
    assert!(matches!(
        plain.find_trigger_definition_file("../111"),
        Err(TriggerError::InvalidTriggerId(_))
    ));
    assert!(
        plain
            .import_trigger("999", TriggerRole::Unlock)
            .expect("missing id")
            .is_none()
    );
}

#[test]
fn find_triggers_imports_the_selected_file_not_the_mod_variant() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    // Both files match the same asset; the selected (first) one is the
    // non-_MOD file. With prefer_mods enabled, IMPORTTRIGGERS by ID would
    // re-resolve to the _MOD sibling, but FINDTRIGGERS must import the exact
    // candidate that was selected.
    fs::write(
        root.join("Trigger/222 [A].xml"),
        wrap_asset(&trigger_definition_asset(
            222,
            "A",
            &population_condition(15_000_002, 111),
            "UnhideAssets",
            601_470,
        )),
    )
    .expect("write A");
    fs::write(
        root.join("Trigger/222 [A_MOD].xml"),
        wrap_asset(&trigger_definition_asset(
            222,
            "A_MOD",
            &population_condition(15_000_002, 222),
            "UnhideAssets",
            601_470,
        )),
    )
    .expect("write A_MOD");
    let store = TriggerCacheStore::new(&root).with_prefer_mods(true);
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find");
    let TriggerFindOutcome::Resolved {
        state,
        imports,
        unhide,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert_eq!(
        unhide.expect("unhide").path.file_name().expect("name"),
        "222 [A].xml"
    );
    assert_eq!(imports.len(), 1);
    assert!(imports[0].file.ends_with("222 [A].xml"));
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(111)));

    // The standalone FILENAMEWILD-style import still honours prefer_mods.
    let imported = store
        .import_trigger("222", TriggerRole::Unhide)
        .expect("import")
        .expect("file");
    assert!(imported.file.ends_with("222 [A_MOD].xml"));
    assert_eq!(imported.info.expect("info").amount, 222);
}

/// `FILENAMEWILD` looks for `<number>*` (63489, 48418), so the trigger 444 that is not there
/// was "found" in the file of 4445. A number is the whole number.
#[test]
fn a_trigger_is_not_found_by_the_start_of_a_longer_number() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("EditorFiles");
    for folder in ["Trigger", "_tAll"] {
        fs::create_dir_all(root.join(folder)).expect("folder");
    }
    fs::write(root.join("Trigger/4445 [Other].xml"), "<ModOps/>").expect("write");
    fs::write(root.join("_tAll/44456 [Another].xml"), "<ModOps/>").expect("write");
    let store = TriggerCacheStore::new(&root);
    assert_eq!(
        store.find_trigger_definition_file("444").expect("find"),
        None
    );
    assert_eq!(store.find_trigger_definition_file("4").expect("find"), None);
    let found = store.find_trigger_definition_file("4445").expect("find");
    assert!(found.is_some_and(|file| file.ends_with("Trigger/4445 [Other].xml")));
    let found = store.find_trigger_definition_file("44456").expect("find");
    assert!(found.is_some_and(|file| file.ends_with("_tAll/44456 [Another].xml")));
}
