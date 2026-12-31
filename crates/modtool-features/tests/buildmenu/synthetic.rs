use super::*;

// ---------------------------------------------------------------------------
// Synthetic production-chain loading and mode switching
// ---------------------------------------------------------------------------

fn synthetic_chain_asset(guid: &str, body: &str) -> String {
    format!(
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
  <Template>ProductionChain</Template>
  <Values><Standard><GUID>{guid}</GUID><Name>Chain {guid}</Name></Standard>
  <ProductionChain>{body}</ProductionChain></Values>
</Asset></ModOp></ModOps>"#
    )
}

#[test]
fn synthetic_prodchain_load() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let dir = layout.t_all_dir();
    write_file(
        &dir.join("200 [Binary].xml"),
        &synthetic_chain_asset(
            "200",
            r#"<Building>500</Building><Tier1>
  <Item><Building>10</Building><Tier2>
    <Item><Building>20</Building><Tier3><Item><Building>30</Building></Item><Item><Building>31</Building></Item></Tier3></Item>
    <Item><Building>21</Building></Item>
  </Tier2></Item>
  <Item><Building>11</Building><Tier2>
    <Item><Building>22</Building><Tier3><Item><Building>32</Building></Item></Tier3></Item>
    <Item><Building>23</Building></Item>
  </Tier2></Item>
</Tier1>"#,
        ),
    );
    write_file(
        &dir.join("201 [Ternary].xml"),
        &synthetic_chain_asset(
            "201",
            r#"<Building>600</Building><Tier1>
  <Item><Building>1</Building><Tier2><Item><Building>20</Building></Item><Item><Building>21</Building></Item></Tier2></Item>
  <Item><Building>2</Building><Tier2><Item><Building>22</Building></Item><Item><Building>23</Building></Item></Tier2></Item>
  <Item><Building>3</Building><Tier2><Item><Building>24</Building></Item><Item><Building>25</Building></Item><Item><Building>26</Building></Item></Tier2></Item>
</Tier1>"#,
        ),
    );
    let assets = AssetFiles::single(&dir);
    assert_eq!(
        get_prodchain_mode(&assets, "200").unwrap(),
        ChainMode::Binary
    );
    assert_eq!(
        get_prodchain_mode(&assets, "201").unwrap(),
        ChainMode::Ternary
    );
    assert_eq!(
        get_prodchain_mode(&assets, "999").unwrap(),
        ChainMode::Binary
    );

    let binary = new_prodchain_load(&assets, "200").unwrap();
    assert_eq!(binary.loaded_guid.as_deref(), Some("200"));
    assert_eq!(binary.slots.mode, ChainMode::Binary);
    assert_eq!(binary.slots.tier0, "500");
    assert_eq!(binary.slots.tier1, ["10", "11", ""]);
    assert_eq!(binary.slots.tier2, ["20", "21", "22", "23", "", ""]);
    assert_eq!(binary.slots.tier3, ["30", "31", "", "", "32", "", "", ""]);

    let ternary = new_prodchain_load(&assets, "201").unwrap();
    assert_eq!(ternary.slots.mode, ChainMode::Ternary);
    assert_eq!(ternary.slots.tier0, "600");
    assert_eq!(ternary.slots.tier1, ["1", "2", "3"]);
    // Only two Tier2 items per Tier1 are read; the third is ignored.
    assert_eq!(ternary.slots.tier2, ["20", "21", "22", "23", "24", "25"]);
    assert!(ternary.slots.tier3.iter().all(String::is_empty));
}

#[test]
fn remove_all_custom_assets_deletes_only_the_custom_folder() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_dir = layout.custom_mod_dir(CustomAssetKind::Menu);
    let chain_dir = layout.custom_mod_dir(CustomAssetKind::Chain);
    write_file(
        &menu_dir.join("data/config/export/main/asset/assets.xml"),
        "<ModOps></ModOps>",
    );
    write_file(
        &layout
            .custom_text_dir(CustomAssetKind::Menu)
            .join("texts_english.xml"),
        "<ModOps></ModOps>",
    );
    write_file(
        &chain_dir.join("data/config/export/main/asset/assets.xml"),
        "<ModOps></ModOps>",
    );
    assert!(menu_dir.exists());
    // BTMENUKILL for menus removes only the 0Menus folder.
    assert!(remove_all_custom_assets(&layout, CustomAssetKind::Menu).unwrap());
    assert!(!menu_dir.exists());
    assert!(chain_dir.exists());
    assert!(!remove_all_custom_assets(&layout, CustomAssetKind::Menu).unwrap());
    // Chains use the same guarded path.
    assert!(remove_all_custom_assets(&layout, CustomAssetKind::Chain).unwrap());
    assert!(!chain_dir.exists());
    // The mods root itself is never deleted.
    assert!(layout.mods_root.exists());
}

#[test]
fn chain_based_menu_usage() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let t_all = layout.t_all_dir();
    write_file(
        &t_all.join("900 [Bread Menu].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>900</GUID><Name>Bread Menu</Name></Standard><ConstructionCategory><BuildingList><Item><Building>200</Building></Item><Item><Building>777</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &t_all.join("901 [Other Menu].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>901</GUID><Name>Other Menu</Name></Standard><ConstructionCategory><BuildingList><Item><Building>777</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &layout.menu_summary_list_path(),
        "900 [Bread Menu]\n901 [Other Menu]\n902 [Missing]\n",
    );
    write_file(
        &layout.production_chain_dir().join("200 [Bread].xml"),
        &synthetic_chain_asset(
            "200",
            "<Building>500</Building><Tier1><Item><Building>10</Building></Item></Tier1>",
        ),
    );
    let assets = AssetFiles::new([t_all, layout.production_chain_dir()]);
    // "500" is the output building of chain 200; menu 900 contains chain 200.
    assert_eq!(
        production_chains_for_building(&layout, &assets, "500", None).unwrap(),
        vec!["200"]
    );
    assert_eq!(
        production_chains_for_building(&layout, &assets, "500", Some("900")).unwrap(),
        vec!["200"]
    );
    assert!(
        production_chains_for_building(&layout, &assets, "500", Some("901"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(menus_using(&layout, &assets, "500").unwrap(), vec!["900"]);
    // A non-chain object falls back to direct `<Building>` search; missing
    // menu wrappers in the list are skipped.
    assert_eq!(
        menus_using(&layout, &assets, "777").unwrap(),
        vec!["900", "901"]
    );
    assert!(menus_using(&layout, &assets, "123456").unwrap().is_empty());
    // The menus of the first chain come first, not those of the list.
    write_file(
        &layout.production_chain_dir().join("100 [Other].xml"),
        &synthetic_chain_asset("100", "<Building>777</Building>"),
    );
    write_file(
        &layout.production_chain_dir().join("777 [Last].xml"),
        &synthetic_chain_asset("777", "<Building>777</Building>"),
    );
    write_file(
        &layout.t_all_dir().join("903 [Third Menu].xml"),
        "<Asset><Building>100</Building></Asset>",
    );
    write_file(
        &layout.menu_summary_list_path(),
        "900 [a]\n901 [b]\n903 [c]\n",
    );
    assert_eq!(
        menus_using(&layout, &assets, "777").unwrap(),
        vec!["903", "900", "901"]
    );
}

#[test]
fn duplicate_production_chain_guid_keeps_current_file() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let chain_dir = layout.production_chain_dir();
    let old = chain_dir.join("112712 [Schlafsaecke].xml");
    let current = chain_dir.join("112712 [Schlafsäcke].xml");
    let current_body = synthetic_chain_asset("112712", "<Building>777</Building>");
    write_file(
        &old,
        &synthetic_chain_asset("112712", "<Building>500</Building>"),
    );
    write_file(&current, &current_body);
    write_file(
        &layout.t_all_dir().join("112712 [Schlafsäcke].xml"),
        &current_body,
    );
    let assets = AssetFiles::new([layout.t_all_dir(), chain_dir]);

    // The stale leftover says 500, the current file says 777.
    assert!(
        production_chains_for_building(&layout, &assets, "500", None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        production_chains_for_building(&layout, &assets, "777", None).unwrap(),
        vec!["112712"]
    );
    // Two files of the same GUID must not list the chain twice.
    write_file(&old, &current_body);
    assert_eq!(
        production_chains_for_building(&layout, &assets, "777", None).unwrap(),
        vec!["112712"]
    );
}

#[test]
fn real_res_chain_templates_expand_to_valid_modops() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let res = app.join("res");
    let add_template = res.join("chain_add.xml");
    let replace_template = res.join("chain_replace.xml");
    if !add_template.exists() || !replace_template.exists() {
        return;
    }
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(
        &layout.res_dir().join("chain_add.xml"),
        &read_file(&add_template),
    );
    write_file(
        &layout.res_dir().join("chain_replace.xml"),
        &read_file(&replace_template),
    );
    let names = NameTable::from_pairs([("1400000002", "Goods")]);
    let tiers = FactoryTierData {
        branches: vec![Tier1Branch {
            building: "10".to_owned(),
            tier2: vec![Tier2Branch {
                building: "20".to_owned(),
                tier3: vec!["30".to_owned()],
            }],
        }],
    };
    let mut allocator = || Ok("1400000999".to_owned());
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "data/modgraphics/icons/icon_goods.png",
            object_guid: "1400000002",
            chain_guid: "1400000009",
            tiers: &tiers,
        },
        &names,
        &mut allocator,
    )
    .unwrap();
    assert_eq!(outcome.template, "chain_add.xml");
    assert_modops_valid(&outcome.t_all_file);
    let doc = parse_file(&outcome.t_all_file);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 1);
    assert_eq!(doc.attr(ops[0], "GUID").as_deref(), Some("500029"));
    assert_eq!(doc.attr(ops[0], "Type").as_deref(), Some("addNextSibling"));
    assert_eq!(
        text_of(
            &doc,
            ops[0],
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("1400000002")
    );
    assert_eq!(
        text_of(
            &doc,
            ops[0],
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("chain")
    );
    let tier1 = doc
        .find_path(ops[0], &["Asset", "Values", "ProductionChain", "Tier1"])
        .unwrap();
    let items = child_elements(&doc, tier1, "Item");
    assert_eq!(items.len(), 1);
    assert_eq!(
        text_of(&doc, items[0], &["Building"]).as_deref(),
        Some("10")
    );

    let mut allocator = || Ok("unused".to_owned());
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "data/icon.png",
            object_guid: "112700",
            chain_guid: "112701",
            tiers: &tiers,
        },
        &names,
        &mut allocator,
    )
    .unwrap();
    assert_eq!(outcome.template, "chain_replace.xml");
    let doc = parse_file(&outcome.t_all_file);
    let op = modops(&doc)[0];
    assert_eq!(doc.attr(op, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(op, "Path").as_deref(), Some("/"));
    assert_eq!(doc.attr(op, "GUID").as_deref(), Some("112701"));
    assert_eq!(
        text_of(
            &doc,
            op,
            &[
                "Asset",
                "Values",
                "ProductionChain",
                "Tier1",
                "Item",
                "Building"
            ]
        )
        .as_deref(),
        Some("10")
    );
}

#[test]
fn real_org_snapshot_update_roundtrip_in_temp_layout() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let real_org = app
        .join("EditorFiles")
        .join("_lGlobalBuildMenu")
        .join("org")
        .join("000000 BuildMenus.xml");
    write_file(&layout.build_menu_original_path(), &read_file(&real_org));
    let real_demands = app
        .join("EditorFiles")
        .join("Population")
        .join("000000 [Demands].xml");
    if real_demands.exists() {
        write_file(&layout.demands_original_path(), &read_file(&real_demands));
    }
    let report = update_menus(&layout, &UpdateBuildMenusOptions::default()).unwrap();
    assert_eq!(report.mods_scanned, 0);
    assert_eq!(report.menu_ops_applied, 0);
    assert!(layout.build_menu_path().exists());
    assert_modops_valid(&layout.build_menu_path());
    let working = parse_file(&layout.build_menu_path());
    let items = menu_items(&working, "112790");
    assert_eq!(items.len(), 13, "org snapshot menu has 13 items");
    assert_eq!(items[0], "601873");
    assert!(items.contains(&"112709".to_owned()));
    assert!(!items.contains(&"1400000226".to_owned()));
    let expected = [
        "601873", "112113", "114889", "112091", "112656", "112856", "112709", "112710", "112669",
        "112712", "112713", "117077", "134880",
    ];
    assert_eq!(items, expected);
}

#[test]
fn new_menu_write_sanitizes_names_and_rejects_unsafe_icon_paths() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let outside = temp.path().join("outside.png");
    write_file(&outside, "png");
    let raw_icon = layout
        .modgraphics_dir()
        .join("..")
        .join("..")
        .join("outside.png");
    let mut icons = IconTable::new();
    icons.insert("1400000007", raw_icon.to_string_lossy().into_owned());
    let items = vec!["1".to_owned()];
    let write = NewMenuWrite {
        id: "1400000007",
        name: "../Weird:Name?*",
        insert_menu: None,
        position_id: "0",
        fallback_position: 0,
        insert_mode: InsertMode::After,
        items: &items,
    };
    let report = new_menu_write_file(&layout, &write, &icons).unwrap();
    assert_eq!(report.clean_name, "___weirdname");
    assert!(report.per_asset_file.starts_with(layout.menu_mods_dir()));
    assert!(
        report
            .aggregate_file
            .starts_with(layout.custom_mod_dir(CustomAssetKind::Menu))
    );
    assert!(report.t_all_file.starts_with(layout.t_all_dir()));
    assert!(!report.icon_copied);
    assert!(report.icon_file.is_none());
    assert!(report.per_asset_file.exists());
    assert!(report.t_all_file.exists());
    // The icon source path used `..`; it must not have been copied anywhere
    // inside the custom mod folder.
    assert!(
        !layout
            .custom_mod_dir(CustomAssetKind::Menu)
            .join("outside.png")
            .exists()
    );
    let doc = parse_file(&report.per_asset_file);
    assert_eq!(
        text_of(
            &doc,
            modops(&doc)[0],
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("../../outside.png")
    );
    assert_modops_valid(&report.per_asset_file);
}

#[test]
fn malformed_mod_and_menu_inputs_are_reported() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(&layout.build_menu_original_path(), base_menu_xml());
    let bad_mod = layout
        .mods_root
        .join("_Bad")
        .join("data/config/export/main/asset/assets.xml");
    write_file(&bad_mod, r#"<!DOCTYPE ModOps [<!ENTITY x "y">]><ModOps/>"#);
    let report = update_menus(&layout, &UpdateBuildMenusOptions::default()).unwrap();
    assert_eq!(report.mods_scanned, 1);
    assert_eq!(report.menu_patches_applied, 0);
    assert!(!report.warnings.is_empty());
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        base_menu_items()
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("_Bad"))
    );
}
