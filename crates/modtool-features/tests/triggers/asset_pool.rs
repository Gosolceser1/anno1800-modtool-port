use super::*;

// ---------------------------------------------------------------------------
// FINDINASSETPOOL (document and legacy cache)
// ---------------------------------------------------------------------------

fn pool_asset_xml(pool_guid: u32, name: &str, member_texts: &[&str]) -> String {
    let items: Vec<String> = member_texts
        .iter()
        .map(|member| format!("<Item>\n<Asset>{member}</Asset>\n</Item>"))
        .collect();
    format!(
        "<Asset>\n<Template>AssetPool</Template>\n<Values>\n<Standard>\n<GUID>{pool_guid}</GUID>\n<Name>{name}</Name>\n</Standard>\n<AssetPool>\n<AssetList>\n{}\n</AssetList>\n</AssetPool>\n</Values>\n</Asset>",
        items.join("\n")
    )
}

fn assets_document(pool_assets: &[String]) -> Document {
    let text = format!(
        "<AssetList>\n<Assets>\n{}\n</Assets>\n</AssetList>",
        pool_assets.join("\n")
    );
    Document::parse(&text).expect("assets document")
}

#[test]
fn asset_pool_index_from_document_matches_find_in_asset_pool_semantics() {
    let document = assets_document(&[
        pool_asset_xml(
            100_653,
            "asset pool imperial kontors",
            &["118940", "118941"],
        ),
        pool_asset_xml(100_654, "pool with umlaut", &["118940", "999999"]),
        pool_asset_xml(100_655, "pool with bad member", &["118940", "oops"]),
    ]);
    let index = AssetPoolIndex::from_document(&document);
    assert_eq!(index.pools().len(), 3);
    assert_eq!(
        index.pools()[0],
        modtool_features::triggers::AssetPoolEntry {
            id: g(100_653),
            name: Some("asset pool imperial kontors".to_owned()),
            source_file: None,
            members: vec![g(118_940), g(118_941)],
        }
    );
    assert_eq!(index.warnings().len(), 1, "{:?}", index.warnings());
    assert!(index.warnings()[0].contains("oops"));

    let matches = index.find_in_asset_pool(g(118_940));
    assert_eq!(matches.requested, g(118_940));
    assert_eq!(matches.pool_ids, vec![g(100_653), g(100_654), g(100_655)]);
    assert_eq!(
        matches.reachable_guids(),
        vec![g(118_940), g(100_653), g(100_654), g(100_655)]
    );
    let matches = index.find_in_asset_pool(g(118_941));
    assert_eq!(matches.pool_ids, vec![g(100_653)]);
    let none = index.find_in_asset_pool(g(123_456));
    assert!(none.pool_ids.is_empty());
    assert_eq!(none.reachable_guids(), vec![g(123_456)]);

    // Duplicate members are deduplicated in the legacy return array.
    let duplicate = AssetPoolIndex::from_document(&assets_document(&[pool_asset_xml(
        100_656,
        "duplicate",
        &["118940", "118940"],
    )]));
    let matches = duplicate.find_in_asset_pool(g(118_940));
    assert_eq!(matches.pool_ids, vec![g(100_656)]);
    assert_eq!(matches.reachable_guids(), vec![g(118_940), g(100_656)]);
}

#[test]
fn asset_pool_index_from_legacy_cache_handles_legacy_encoding_and_bad_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("EditorFiles");
    fs::create_dir_all(root.join("_lAssets")).expect("create _lAssets");
    fs::create_dir_all(root.join("_tAll")).expect("create _tAll");
    fs::create_dir_all(root.join("_lAssets_Items")).expect("create _lAssets_Items");

    // xml.list written as Windows-1252 with CRLF and a mixed-case name
    // ("Xml.List", no exact "xml.list" file).
    let mut list = Vec::new();
    list.extend_from_slice(b"100653 [asset pool imperial kontors].xml\r\n");
    list.extend_from_slice("100654 [pool umlaut ".as_bytes());
    list.push(0xE4); // Windows-1252 'ä'
    list.extend_from_slice(b"].xml\r\n");
    list.extend_from_slice(b"100655 [missing].xml\r\n");
    list.extend_from_slice(b"100656 [malformed].xml\r\n");
    list.extend_from_slice(b"badname [x].xml\r\n");
    list.extend_from_slice(b"../evil.xml\r\n");
    fs::write(root.join("_lAssets/Xml.List"), &list).expect("write list");
    fs::write(
        root.join("_tAll/100653 [asset pool imperial kontors].xml"),
        wrap_asset(&pool_asset_xml(
            100_653,
            "Imperial Kontors",
            &["118940", "118941"],
        )),
    )
    .expect("write pool 100653");
    fs::write(
        root.join("_tAll/100654 [pool umlaut ä].xml"),
        wrap_asset(&pool_asset_xml(100_654, "Umlaut Pool", &["118940"])),
    )
    .expect("write pool 100654");
    fs::write(
        root.join("_tAll/100656 [malformed].xml"),
        "<Asset><AssetPool>",
    )
    .expect("write malformed pool");

    let index = AssetPoolIndex::from_legacy_cache(&root, AssetPoolScope::Default)
        .expect("legacy asset pool index");
    assert_eq!(index.pools().len(), 2);
    assert_eq!(index.pools()[0].id, g(100_653));
    assert_eq!(index.pools()[0].name.as_deref(), Some("Imperial Kontors"));
    assert_eq!(
        index.pools()[0].source_file.as_deref(),
        Some("100653 [asset pool imperial kontors].xml")
    );
    assert_eq!(index.pools()[0].members, vec![g(118_940), g(118_941)]);
    assert_eq!(
        index.pools()[1].id,
        g(100_654),
        "Windows-1252 list name resolved"
    );
    assert_eq!(index.pools()[1].members, vec![g(118_940)]);
    assert!(
        index.warnings().len() >= 4,
        "warnings: {:?}",
        index.warnings()
    );
    let joined = index.warnings().join("\n");
    assert!(
        joined.contains("100655"),
        "missing pool file is reported: {joined}"
    );
    assert!(
        joined.contains("100656"),
        "malformed pool file is reported: {joined}"
    );
    assert!(
        joined.contains("badname"),
        "non-numeric prefix is reported: {joined}"
    );
    assert!(
        joined.contains("unsafe"),
        "path traversal is reported: {joined}"
    );

    let matches = index.find_in_asset_pool(g(118_940));
    assert_eq!(matches.pool_ids, vec![g(100_653), g(100_654)]);
    assert_eq!(
        matches.reachable_guids(),
        vec![g(118_940), g(100_653), g(100_654)]
    );
    assert_eq!(
        index.find_in_asset_pool(g(118_941)).pool_ids,
        vec![g(100_653)]
    );

    // Item scope uses _lAssets_Items.
    fs::write(
        root.join("_lAssets_Items/xml.list"),
        "100700 [item pool].xml\n",
    )
    .expect("write item list");
    fs::write(
        root.join("_tAll/100700 [item pool].xml"),
        "<Asset><AssetPool><AssetList><Item><Asset>191388</Asset></Item></AssetList></AssetPool></Asset>",
    )
    .expect("write item pool");
    let items =
        AssetPoolIndex::from_legacy_cache(&root, AssetPoolScope::Items).expect("item index");
    assert_eq!(items.pools().len(), 1);
    assert_eq!(
        items.find_in_asset_pool(g(191_388)).pool_ids,
        vec![g(100_700)]
    );

    // A missing xml.list in an existing scope directory is a structured error.
    fs::create_dir_all(root.join("empty/_lAssets")).expect("create empty scope");
    assert!(matches!(
        AssetPoolIndex::from_legacy_cache(&root.join("empty"), AssetPoolScope::Default),
        Err(TriggerError::MissingFile(_))
    ));
}

#[test]
fn missing_pool_lists_are_completed_and_find_triggers_resolves() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    fs::create_dir_all(root.join("_tAll")).expect("create _tAll");
    let write_pool = |file: &str, pool: u32, name: &str, members: &[&str]| {
        fs::write(
            root.join("_tAll").join(file),
            wrap_asset(&pool_asset_xml(pool, name, members)),
        )
        .expect("write pool");
    };
    write_pool(
        "8394 [DLC12ItemsUnlockPool].xml",
        8_394,
        "DLC12ItemsUnlockPool",
        &["8348"],
    );
    write_pool(
        "5812 [AssetPool Ventilators].xml",
        5_812,
        "AssetPool Ventilators",
        &["5862"],
    );
    write_pool(
        "2011 [Airship_Early_Group].xml",
        2_011,
        "Airship_Early_Group",
        &["1654"],
    );
    for folder in ["_lAssets", "_lAssets_Items"] {
        fs::create_dir_all(root.join(folder)).expect("create list folder");
        fs::write(root.join(folder).join("xml.list"), "").expect("empty list");
    }
    for (file, guid, name, target) in [
        ("6020 [item pool].xml", 6_020, "ItemPool", 8_394),
        ("7222 [factory pool].xml", 7_222, "FactoryPool", 5_812),
        ("2006 [ship pool].xml", 2_006, "ShipPool", 2_011),
    ] {
        write_trigger_definition(
            &root,
            file,
            &trigger_definition_asset(
                guid,
                name,
                &population_condition(15_000_002, 100),
                "UnlockAssets",
                target,
            ),
        );
    }
    modtool_anno::cache::complete_lists(&root).expect("complete lists");
    let items_list =
        fs::read_to_string(root.join("_lAssets_Items/xml.list")).expect("items list");
    assert_eq!(items_list, "8394 [DLC12ItemsUnlockPool].xml\r\n");
    let default_list = fs::read_to_string(root.join("_lAssets/xml.list")).expect("default list");
    assert_eq!(
        default_list,
        "2011 [Airship_Early_Group].xml\r\n5812 [AssetPool Ventilators].xml\r\n"
    );

    let store = TriggerCacheStore::new(&root);
    for (scope, asset, trigger) in [
        (
            AssetPoolScope::Items,
            8_348,
            (6_020, vec![g(8_348), g(8_394)]),
        ),
        (
            AssetPoolScope::Default,
            5_862,
            (7_222, vec![g(5_862), g(5_812)]),
        ),
        (
            AssetPoolScope::Default,
            1_654,
            (2_006, vec![g(1_654), g(2_011)]),
        ),
    ] {
        let pools =
            AssetPoolIndex::from_legacy_cache(&root, scope).expect("legacy pool cache");
        let mut chooser = FirstCandidate;
        let outcome = store
            .find_triggers(
                &pools,
                g(asset),
                false,
                &TriggerState::default(),
                &mut chooser,
            )
            .expect("find triggers");
        let TriggerFindOutcome::Resolved {
            unlock, search, ..
        } = outcome
        else {
            panic!("expected Resolved for {asset}, got {outcome:?}");
        };
        assert_eq!(unlock.expect("trigger").trigger_id, Some(g(trigger.0)));
        assert_eq!(search.reachable_guids, trigger.1);
    }
}

#[test]
fn find_triggers_matches_assets_through_pool_membership_only() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let pools = AssetPoolIndex::from_document(&assets_document(&[pool_asset_xml(
        100_653,
        "pool",
        &["118940"],
    )]));
    // Trigger unlocks pool 100653 (not the asset itself).
    write_trigger_definition(
        &root,
        "150001 [PoolUnlock].xml",
        &trigger_definition_asset(
            150_001,
            "PoolUnlock",
            &population_condition(15_000_002, 100),
            "UnlockAssets",
            100_653,
        ),
    );
    // Trigger only references an UnlockGroups entry: legacy XPath only reads
    // UnlockAssets/UnhideAssets item assets, so it must not match.
    let group_only = "<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>150002</GUID>\n<Name>GroupOnly</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n<Template>ConditionAlwaysTrue</Template>\n</TriggerCondition>\n<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n<UnlockGroups>\n<Item>\n<Group>100653</Group>\n</Item>\n</UnlockGroups>\n</ActionUnlockAsset>\n</Values>\n</TriggerAction>\n</Item>\n</TriggerActions>\n</Trigger>\n</Values>\n</Asset>";
    fs::write(
        root.join("Trigger/150002 [GroupOnly].xml"),
        wrap_asset(group_only),
    )
    .expect("write group-only trigger");
    let store = TriggerCacheStore::new(&root);

    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &pools,
            g(118_940),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find by pool");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        search,
        ..
    } = outcome
    else {
        panic!("expected Resolved through pool membership");
    };
    assert_eq!(search.reachable_guids, vec![g(118_940), g(100_653)]);
    assert_eq!(search.unlock.len(), 1);
    assert_eq!(unlock.expect("unlock").trigger_id, Some(g(150_001)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(100)));
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(100)));

    // A different asset is not matched by the pool or by the group entry.
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &pools,
            g(118_941),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find other asset");
    let TriggerFindOutcome::AlwaysTrue { search, .. } = outcome else {
        panic!("expected AlwaysTrue for an unrelated asset");
    };
    assert!(search.unlock.is_empty());
    assert!(search.unhide.is_empty());
}
