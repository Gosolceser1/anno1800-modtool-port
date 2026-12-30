use super::*;

// ---------------------------------------------------------------------------
// Real shipped data (skipped when the original distribution is absent)
// ---------------------------------------------------------------------------

#[test]
fn real_production_chain_queries() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let temp = tempfile::TempDir::new().unwrap();
    let layout = BuildMenuLayout::new(&app, temp.path().join("mods"));
    let assets = AssetFiles::new([
        layout.build_menu_all_dir(),
        layout.t_all_dir(),
        layout.production_chain_dir(),
    ]);
    let chains = production_chains_for_building(&layout, &assets, "114704", None).unwrap();
    assert!(chains.contains(&"112709".to_owned()), "chains: {chains:?}");
    let scoped =
        production_chains_for_building(&layout, &assets, "114704", Some("112790")).unwrap();
    assert_eq!(scoped, vec!["112709"]);
    assert!(
        production_chains_for_building(&layout, &assets, "999999999", None)
            .unwrap()
            .is_empty()
    );
    let menus = menus_using(&layout, &assets, "112709").unwrap();
    assert_eq!(menus, vec!["112790", "116342"]);
    assert!(
        menus_using(&layout, &assets, "999999999")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn real_production_chain_load_and_modes() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let temp = tempfile::TempDir::new().unwrap();
    let layout = BuildMenuLayout::new(&app, temp.path().join("mods"));
    let assets = AssetFiles::single(layout.production_chain_dir());
    // The Arctic timber chain has a binary 2x2x2 layout.
    assert_eq!(
        get_prodchain_mode(&assets, "112709").unwrap(),
        ChainMode::Binary
    );
    let loaded = new_prodchain_load(&assets, "112709").unwrap();
    assert_eq!(loaded.loaded_guid.as_deref(), Some("112709"));
    assert_eq!(loaded.slots.mode, ChainMode::Binary);
    assert_eq!(loaded.slots.tier0, "114704");
    assert_eq!(loaded.slots.tier1[0], "114703");
    assert_eq!(loaded.slots.tier1[1], "");
    assert!(loaded.slots.tier2.iter().all(String::is_empty));
    assert!(loaded.slots.tier3.iter().all(String::is_empty));

    // A ternary chain exists in the shipped African goods set.
    let ternary_asset = layout
        .production_chain_dir()
        .join("137596 [Spielwaren].xml");
    if ternary_asset.exists() {
        assert_eq!(
            get_prodchain_mode(&assets, "137596").unwrap(),
            ChainMode::Ternary
        );
        let ternary = new_prodchain_load(&assets, "137596").unwrap();
        assert_eq!(ternary.slots.mode, ChainMode::Ternary);
        assert_eq!(ternary.slots.tier0, "135669");
        assert_eq!(ternary.slots.tier1[0], "101415");
        assert_eq!(ternary.slots.tier1[1], "135224");
        assert_eq!(ternary.slots.tier1[2], "135133");
        assert_eq!(ternary.slots.tier2[0], "101272");
        assert_eq!(ternary.slots.tier2[2], "1010331");
        assert_eq!(ternary.slots.tier2[3], "134614");
        assert_eq!(ternary.slots.tier2[4], "1010560");
        assert_eq!(ternary.slots.tier2[5], "135085");
        assert!(ternary.slots.tier3.iter().all(String::is_empty));
    }
    let missing = new_prodchain_load(&assets, "987654321").unwrap();
    assert!(missing.loaded_guid.is_none());
    assert_eq!(
        get_prodchain_mode(&assets, "987654321").unwrap(),
        ChainMode::Binary
    );
}
