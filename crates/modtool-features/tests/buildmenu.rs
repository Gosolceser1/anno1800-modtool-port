//! English integration tests for the build-menu / production-chain backend.
//!
//! Synthetic fixtures cover every backend operation; tests that use the
//! shipped `ModTool_5.5/ModTool` data skip gracefully when the original
//! distribution (or a specific file) is absent.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_features::buildmenu::{
    AssetFiles, BuildMenuEditor, BuildMenuLayout, BuildMenuList, BuildMenuRow, ChainMode,
    CustomAssetKind, CustomMenuCommand, CustomMenuOutcome, FactoryTierData, IconTable, InsertMode,
    ModeLabels, NameTable, NewMenuPart, NewMenuWrite, NewProdChainPart, NewProdChainWrite,
    PoolListRow, ProductionChainExport, Tier1Branch, Tier2Branch, TierSlots,
    UpdateBuildMenusOptions, append_new_menu_xml_part, append_new_prodchain_xml_part,
    apply_menu_modops, arr_to_lv, bm_load, bm_refresh_label_text, bm_scroll, bm_update,
    check_custom_menu_command, clean_string, compose_menu_preview, decal_option_enabled,
    delete_custom_asset, delete_custom_menu, fix_build_menus, get_custom_mods, get_prodchain_mode,
    insert_new_menu, insert_new_prodchain, is_custom_menu, load_menu_from_db,
    load_region_menu_categories, menu_in_use, menu_show_selected, menus_using,
    merge_modops_fragment, new_menu_btn_delete, new_menu_btn_insert, new_menu_btn_load,
    new_menu_btn_move, new_menu_get_mods, new_menu_write_file, new_prodchain_load,
    new_prodchain_write_file, new_prodchains_get_mods, output_build_menu, output_pool_lists,
    output_production_chain, production_chains_for_building, refresh_global_build_menu_copy,
    remove_all_custom_assets, remove_empty_modops, render_tier_data, unhook_menu,
    update_build_menus,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root above crates/modtool-features")
        .to_path_buf()
}

fn real_app_dir() -> Option<PathBuf> {
    let app = workspace_root().join("ModTool_5.5").join("ModTool");
    let menus = app
        .join("EditorFiles")
        .join("_lGlobalBuildMenu")
        .join("000000 BuildMenus.xml");
    menus.exists().then_some(app)
}

fn temp_layout(temp: &tempfile::TempDir) -> BuildMenuLayout {
    BuildMenuLayout::new(
        temp.path().join("app"),
        temp.path().join("anno").join("mods"),
    )
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, text).expect("write fixture file");
}

fn read_file(path: &Path) -> String {
    fs::read_to_string(path).expect("read fixture file")
}

fn parse_file(path: &Path) -> Document {
    let bytes = fs::read(path).expect("read XML fixture");
    Document::parse_bytes(&bytes).expect("parse XML fixture")
}

fn parse_text(text: &str) -> Document {
    Document::parse(text).expect("parse XML text")
}

/// Validate a generated file with the new `modtool-mods` ModOps model.
fn assert_modops_valid(path: &Path) {
    let doc = modtool_mods::ModOpsDocument::parse_file(path).expect("parse generated ModOps");
    assert!(
        !doc.has_errors(),
        "generated ModOps have errors: {:?}",
        doc.issues()
    );
}

fn text_of(doc: &Document, node: modtool_core::asset_xml::NodeId, path: &[&str]) -> Option<String> {
    doc.find_path(node, path)
        .and_then(|id| doc.text_content(id))
        .map(|value| value.trim().to_owned())
}

fn modops(doc: &Document) -> Vec<modtool_core::asset_xml::NodeId> {
    doc.descendants_named(doc.root(), "ModOp").collect()
}

fn child_elements(doc: &Document, parent: NodeId, name: &str) -> Vec<NodeId> {
    doc.children(parent)
        .filter(|child| {
            doc.node_kind(*child) == Some(NodeKind::Element) && doc.name(*child) == Some(name)
        })
        .collect()
}

fn std_guids(doc: &Document) -> Vec<String> {
    modops(doc)
        .into_iter()
        .filter_map(|modop| text_of(doc, modop, &["Asset", "Values", "Standard", "GUID"]))
        .collect()
}

fn menu_items(doc: &Document, menu_guid: &str) -> Vec<String> {
    let mut items = Vec::new();
    for modop in modops(doc) {
        for asset in doc.descendants_named(modop, "Asset").collect::<Vec<_>>() {
            if text_of(doc, asset, &["Values", "Standard", "GUID"]).as_deref() == Some(menu_guid) {
                for item in doc.descendants_named(asset, "Item") {
                    if let Some(building) = text_of(doc, item, &["Building"]) {
                        items.push(building);
                    }
                }
            }
        }
    }
    items
}

fn base_menu_xml() -> &'static str {
    r#"<ModOps>
  <ModOp GUID="112790" Type="Replace" Path="/">
    <Asset>
      <Template>ConstructionCategory</Template>
      <Values>
        <Standard><GUID>112790</GUID><Name>Base Menu</Name></Standard>
        <ConstructionCategory>
          <BuildingList>
            <Item><Building>1</Building></Item>
            <Item><Building>2</Building></Item>
            <Item><Building>3</Building></Item>
          </BuildingList>
        </ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
}

fn base_menu_items() -> Vec<String> {
    vec!["1".to_owned(), "2".to_owned(), "3".to_owned()]
}

fn demands_xml() -> &'static str {
    r#"<ModOps>
  <ModOp GUID="1010343" Type="Replace" Path="/">
    <Asset>
      <Template>PopulationLevel7</Template>
      <Values>
        <Standard>
          <GUID>1010343</GUID>
          <Name>Pop Original</Name>
          <PopulationInputs>
            <Item><Product>1</Product></Item>
          </PopulationInputs>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
}

fn update_fixture(temp: &tempfile::TempDir) -> BuildMenuLayout {
    let layout = temp_layout(temp);
    let mut org = base_menu_xml().trim_end().to_owned();
    org.push_str("\nJUNK TRAILING ONE\nJUNK TRAILING TWO\n");
    write_file(&layout.build_menu_original_path(), &org);
    write_file(&layout.demands_original_path(), demands_xml());
    let mod_assets = r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard><GUID>1400000001</GUID><Name>new chain</Name></Standard>
        <ProductionChain><Building>500</Building></ProductionChain>
      </Values>
    </Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="replace" GUID="1400000002" Path="/">
    <Asset>
      <Template>Product</Template>
      <Values><Standard><GUID>1400000002</GUID><Name>unrelated product</Name></Standard></Values>
    </Asset>
  </ModOp>
  <ModOp Type="replace" GUID="1010343" Path="/">
    <Asset>
      <Template>PopulationLevel7</Template>
      <Values>
        <Standard>
          <GUID>1010343</GUID>
          <Name>Mod Pop</Name>
          <PopulationInputs><Item><Product>7</Product></Item></PopulationInputs>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;
    write_file(
        &layout
            .mods_root
            .join("_MyMod")
            .join("data/config/export/main/asset/assets.xml"),
        mod_assets,
    );
    let ignored_assets = r#"<ModOps>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000003</Building></Item>
  </ModOp>
</ModOps>
"#;
    write_file(
        &layout
            .mods_root
            .join("_Ignored")
            .join("data/config/export/main/asset/assets.xml"),
        ignored_assets,
    );
    write_file(
        &layout
            .mods_root
            .join("-skip")
            .join("data/config/export/main/asset/assets.xml"),
        ignored_assets,
    );
    layout
}

// ---------------------------------------------------------------------------
// Names, cleaning and lookups
// ---------------------------------------------------------------------------

#[test]
fn name_table_textforid_and_clean_string() {
    let mut names = NameTable::new();
    names.insert("100", "Alpha &amp; Beta");
    assert_eq!(names.text_for_id("100"), "Alpha & Beta");
    assert_eq!(names.text_for_id("999"), "999");
    assert_eq!(names.text_for_id("0"), "");
    assert_eq!(names.text_for_id(""), "");
    assert!(names.is_named("100"));
    assert!(!names.is_named("999"));

    assert_eq!(clean_string("My Menu 1.0"), "my_menu_1_0");
    assert_eq!(clean_string("ÄÖÜ / x"), "aeoeue___x");
    assert_eq!(clean_string("A|B?C\\D/E@F"), "abcd_e_f");
    assert_eq!(clean_string("a/b"), "a_b");
    assert_eq!(clean_string("x*y:z"), "xyz");
    assert_eq!(clean_string(""), "");
}

#[test]
fn menu_database_load_filters_icons_and_keeps_order() {
    let temp = tempfile::TempDir::new().unwrap();
    let menu_file = temp.path().join("BuildMenus.xml");
    write_file(
        &menu_file,
        r#"<ModOps>
  <ModOp GUID="900" Type="Replace" Path="/">
    <Asset>
      <Template>ConstructionCategory</Template>
      <Values>
        <Standard><GUID>900</GUID><Name>Test Menu</Name></Standard>
        <ConstructionCategory><BuildingList>
          <Item><Building>1001</Building></Item>
          <Item><Building>1002</Building></Item>
          <Item><Building>1003</Building></Item>
          <Item><Building>1004</Building></Item>
        </BuildingList></ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#,
    );
    let icons = IconTable::from_pairs([
        ("1001", "icon1.png"),
        ("1003", "icon3.png"),
        ("1004", "icon4.png"),
    ]);
    let items = load_menu_from_db(&menu_file, "900", &icons).unwrap();
    assert_eq!(items, vec!["1001", "1003", "1004"]);
    assert_eq!(bm_load(&menu_file, "900", &icons).unwrap(), items);
    assert!(
        load_menu_from_db(&menu_file, "901", &icons)
            .unwrap()
            .is_empty()
    );
    assert!(
        load_menu_from_db(&temp.path().join("missing.xml"), "900", &icons)
            .unwrap()
            .is_empty()
    );

    let names = NameTable::from_pairs([("1001", "One")]);
    let rows = arr_to_lv(
        &["1001".to_owned(), "9999".to_owned(), "0".to_owned()],
        &names,
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text, "One");
    assert_eq!(rows[0].id, "1001");
}

#[test]
fn region_menu_categories_parse() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path().join("_tAll");
    write_file(
        &dir.join("25000035 [Construction].xml"),
        r#"<ModOps>
  <ModOp GUID="25000035" Type="Replace" Path="/">
    <Asset>
      <Template>RegionMenu</Template>
      <Values>
        <RegionMenu>
          <Moderate>
            <CategoryMode>
              <Tier><Categories>
                <Item><Category>Tier 1</Category></Item>
                <Item><Category>Tier 2</Category></Item>
              </Categories></Tier>
              <BuildingCategory><Categories>
                <Item><Category>Harbours</Category></Item>
              </Categories></BuildingCategory>
            </CategoryMode>
          </Moderate>
          <Colony01>
            <CategoryMode>
              <Tier><Categories><Item><Category>NW Tier</Category></Item></Categories></Tier>
              <BuildingCategory><Categories><Item><Category>NW Harbour</Category></Item></Categories></BuildingCategory>
            </CategoryMode>
          </Colony01>
        </RegionMenu>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#,
    );
    let assets = AssetFiles::single(&dir);
    let moderate = load_region_menu_categories(&assets, "Moderate").unwrap();
    assert_eq!(moderate.tiers, vec!["Tier 1", "Tier 2"]);
    assert_eq!(moderate.building_categories, vec!["Harbours"]);
    let colony = load_region_menu_categories(&assets, "Colony01").unwrap();
    assert_eq!(colony.tiers, vec!["NW Tier"]);
    let arctic = load_region_menu_categories(&assets, "Arctic").unwrap();
    assert!(arctic.tiers.is_empty());
    assert!(arctic.building_categories.is_empty());
    // Missing construction-menu asset yields empty lists.
    let empty = AssetFiles::single(temp.path().join("does-not-exist"));
    assert!(
        load_region_menu_categories(&empty, "Moderate")
            .unwrap()
            .tiers
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// Real shipped data (skipped when the original distribution is absent)
// ---------------------------------------------------------------------------

#[test]
fn real_menu_database_load_and_icon_filter() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let temp = tempfile::TempDir::new().unwrap();
    let layout = BuildMenuLayout::new(&app, temp.path().join("mods"));
    let expected = [
        "601873",
        "112113",
        "114889",
        "112091",
        "112656",
        "1400000226",
        "112856",
        "112709",
        "112710",
        "112669",
        "112712",
        "112713",
        "117077",
        "134880",
    ];
    let icons = IconTable::from_pairs(expected.iter().map(|id| (*id, "icon.png")));
    let items = load_menu_from_db(&layout.build_menu_path(), "112790", &icons).unwrap();
    assert_eq!(items, expected);
    // Dropping one icon entry removes exactly that menu entry.
    let mut reduced = icons.clone();
    let mut map = IconTable::new();
    for id in expected.iter().filter(|id| **id != "112113") {
        map.insert(*id, "icon.png");
    }
    let _ = &mut reduced;
    let filtered = load_menu_from_db(&layout.build_menu_path(), "112790", &map).unwrap();
    assert_eq!(filtered.len(), expected.len() - 1);
    assert!(!filtered.iter().any(|id| id == "112113"));
    // The untouched org snapshot has 13 items (one insertion fewer).
    let org_items =
        load_menu_from_db(&layout.build_menu_original_path(), "112790", &icons).unwrap();
    assert_eq!(org_items.len(), 13);
}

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

// ---------------------------------------------------------------------------
// 36-tile menu editor model and menu asset loading
// ---------------------------------------------------------------------------

#[test]
fn new_menu_button_slot_operations() {
    let mut slots: Vec<String> = ["a", "b", "c", "d", "e"]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(new_menu_btn_delete(&mut slots, 2));
    assert_eq!(slots, ["a", "c", "d", "e", ""]);
    assert!(!new_menu_btn_delete(&mut slots, 0));
    assert!(!new_menu_btn_delete(&mut slots, 9));

    let mut s = vec![String::new(); 5];
    assert!(new_menu_btn_insert(&mut s, 5, "x"));
    assert_eq!(s, ["x", "", "", "", ""]);
    assert!(new_menu_btn_insert(&mut s, 5, "y"));
    assert_eq!(s, ["x", "y", "", "", ""]);
    assert!(new_menu_btn_insert(&mut s, 1, "w"));
    assert_eq!(s, ["w", "x", "y", "", ""]);
    // Occupied target: insert at the target, pushing the old tile right.
    assert!(new_menu_btn_insert(&mut s, 2, "n"));
    assert_eq!(s, ["w", "n", "x", "y", ""]);
    // Empty target beyond the list: append at the first free tile.
    assert!(new_menu_btn_insert(&mut s, 5, "z"));
    assert_eq!(s, ["w", "n", "x", "y", "z"]);
    // Full list: the last tile is replaced/shifted out.
    assert!(new_menu_btn_insert(&mut s, 5, "q"));
    assert_eq!(s, ["w", "n", "x", "y", "q"]);
    assert!(!new_menu_btn_insert(&mut s, 5, ""));

    let mut m: Vec<String> = ["a", "b", "c", "d", "e", ""]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(new_menu_btn_move(&mut m, 4, 2));
    assert_eq!(m, ["a", "d", "b", "c", "e", ""]);
    let mut m2: Vec<String> = ["a", "b", "c", "d", "e", ""]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(new_menu_btn_move(&mut m2, 1, 3));
    assert_eq!(m2, ["b", "a", "c", "d", "e", ""]);
    assert!(!new_menu_btn_move(&mut m2, 1, 0));
    let empty = vec![String::new(); 4];
    assert!(!new_menu_btn_move(&mut empty.clone(), 1, 2));
}

#[test]
fn new_menu_button_load_fills_slots_and_checks_icon() {
    let temp = tempfile::TempDir::new().unwrap();
    let dir = temp.path().join("_tAll");
    write_file(
        &dir.join("1400000001 [Test].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>ConstructionCategory</Template>
          <Values><Standard><GUID>1400000001</GUID><Name>Test</Name><IconFilename>data/icons/test.png</IconFilename></Standard>
          <ConstructionCategory><BuildingList>
            <Item><Building>10</Building></Item>
            <Item><Building>20</Building></Item>
            <Item><Building>30</Building></Item>
          </BuildingList></ConstructionCategory></Values>
        </Asset></ModOp></ModOps>"#,
    );
    write_file(
        &dir.join("1400000002 [NoList].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>Product</Template>
          <Values><Standard><GUID>1400000002</GUID><Name>Not a menu</Name><IconFilename>data/icons/p.png</IconFilename></Standard></Values>
        </Asset></ModOp></ModOps>"#,
    );
    write_file(
        &dir.join("1400000003 [NoIcon].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>ConstructionCategory</Template>
          <Values><Standard><GUID>1400000003</GUID><Name>No Icon</Name></Standard>
          <ConstructionCategory><BuildingList><Item><Building>40</Building></Item></BuildingList></ConstructionCategory></Values>
        </Asset></ModOp></ModOps>"#,
    );
    let long_items: String = (1..=7)
        .map(|index| format!("<Item><Building>{}00</Building></Item>", index))
        .collect();
    write_file(
        &dir.join("1400000004 [Long].xml"),
        &format!(
            r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset>
          <Template>ConstructionCategory</Template>
          <Values><Standard><GUID>1400000004</GUID><Name>Long</Name><IconFilename>i.png</IconFilename></Standard>
          <ConstructionCategory><BuildingList>{long_items}</BuildingList></ConstructionCategory></Values>
        </Asset></ModOp></ModOps>"#
        ),
    );
    let assets = AssetFiles::single(&dir);

    let mut slots = vec!["old".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000001", &mut slots).unwrap();
    assert_eq!(loaded.loaded_guid.as_deref(), Some("1400000001"));
    assert!(loaded.has_building_list);
    assert_eq!(loaded.icon_filename.as_deref(), Some("data/icons/test.png"));
    assert!(!loaded.missing_icon_filename);
    assert_eq!(loaded.truncated_items, 0);
    assert_eq!(slots, ["10", "20", "30", "", ""]);

    // File present but no matching asset: all slots cleared; GUID returned.
    let mut slots = vec!["old".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000002", &mut slots).unwrap();
    assert_eq!(loaded.loaded_guid.as_deref(), Some("1400000002"));
    assert!(!loaded.has_building_list);
    assert_eq!(slots, ["", "", "", "", ""]);

    // Building list present but no IconFilename: slots are filled, GUID is not
    // returned (the AutoIt `SHOWINFOMSG("Error", "IconFilename")` path).
    let mut slots = vec!["old".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000003", &mut slots).unwrap();
    assert!(loaded.missing_icon_filename);
    assert!(loaded.loaded_guid.is_none());
    assert_eq!(slots, ["40", "", "", "", ""]);

    // Missing file: no slot change, no GUID.
    let mut slots = vec!["keep".to_owned(); 5];
    let loaded = new_menu_btn_load(&assets, "555555555", &mut slots).unwrap();
    assert!(loaded.loaded_guid.is_none());
    assert_eq!(slots, ["keep", "keep", "keep", "keep", "keep"]);

    // Overflow: only the first five items fit; truncation is reported.
    let mut slots = vec![String::new(); 5];
    let loaded = new_menu_btn_load(&assets, "1400000004", &mut slots).unwrap();
    assert_eq!(loaded.truncated_items, 2);
    assert_eq!(loaded.loaded_guid.as_deref(), Some("1400000004"));
    assert_eq!(slots, ["100", "200", "300", "400", "500"]);
}

// ---------------------------------------------------------------------------
// Custom-menu store operations
// ---------------------------------------------------------------------------

fn menu_aggregate_fixture() -> String {
    r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ConstructionCategory</Template>
      <Values><Standard><GUID>1400000001</GUID><Name>Custom Menu</Name></Standard>
        <ConstructionCategory><BuildingList><Item><Building>10</Building></Item></BuildingList></ConstructionCategory>
      </Values>
    </Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addNextSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112791" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
</ModOps>
"#
    .to_owned()
}

#[test]
fn custom_menu_usage_unhook_and_delete() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menu_path = layout.custom_assets_path(CustomAssetKind::Menu);
    let chain_path = layout.custom_assets_path(CustomAssetKind::Chain);
    write_file(&menu_path, &menu_aggregate_fixture());
    write_file(&chain_path, base_menu_xml());

    assert!(is_custom_menu(&layout, "1400000001").unwrap());
    assert!(!is_custom_menu(&layout, "1400000099").unwrap());
    assert!(menu_in_use(&menu_path, "1400000001").unwrap());
    assert!(!menu_in_use(&menu_path, "1400000099").unwrap());
    assert!(!menu_in_use(&temp.path().join("missing.xml"), "1400000001").unwrap());

    // Host-scoped unhook removes both insertion rows for 112790, not 112791.
    let report = unhook_menu(&menu_path, "1400000001", Some("112790")).unwrap();
    assert_eq!(report.removed, 2);
    assert!(report.changed);
    assert!(menu_in_use(&menu_path, "1400000001").unwrap());
    let doc = parse_file(&menu_path);
    assert_eq!(modops(&doc).len(), 2);
    // Global unhook removes the remaining insertion; the asset definition stays.
    let report = unhook_menu(&menu_path, "1400000001", None).unwrap();
    assert_eq!(report.removed, 1);
    assert!(!menu_in_use(&menu_path, "1400000001").unwrap());
    assert!(is_custom_menu(&layout, "1400000001").unwrap());
    assert_eq!(std_guids(&parse_file(&menu_path)), vec!["1400000001"]);
    let again = unhook_menu(&menu_path, "1400000001", None).unwrap();
    assert_eq!(again.removed, 0);
    assert!(!again.changed);

    // DELCUSTOMMENU: removes host items from both aggregates and cleans empty
    // ModOps; the asset definition of the custom menu/chain stays.
    let chain_fixture = r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset>
      <Template>ProductionChain</Template>
      <Values><Standard><GUID>1400000002</GUID><Name>Custom Chain</Name></Standard>
        <ProductionChain><Building>500</Building></ProductionChain>
      </Values>
    </Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000002</Building></Item>
  </ModOp>
  <ModOp Type="remove" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building='9']"/>
  <ModOp Type="addPrevSibling" GUID="112791" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000009</Building></Item>
  </ModOp>
</ModOps>
"#;
    write_file(&chain_path, chain_fixture);
    write_file(&menu_path, &menu_aggregate_fixture());
    let report = delete_custom_menu(&layout, "112790", "1400000002").unwrap();
    assert!(report.chains_updated);
    assert!(report.menus_updated);
    assert_eq!(report.items_removed, 1);
    // The insertion ModOp became empty after its only item was removed, in
    // addition to the already empty remove ModOp.
    assert_eq!(report.empty_modops_removed, 2);
    let chain_doc = parse_file(&chain_path);
    assert!(
        !chain_doc
            .descendants_named(chain_doc.root(), "Item")
            .any(|item| text_of(&chain_doc, item, &["Building"]).as_deref() == Some("1400000002"))
    );
    assert!(!modops(&chain_doc).iter().any(|modop| {
        chain_doc
            .attr(*modop, "Path")
            .is_some_and(|path| path.contains("Item[Building='9']"))
    }));
    assert!(is_custom_menu(&layout, "1400000002").unwrap());
    // Menu aggregate untouched (no item for 1400000002), still reports updated.
    let menu_doc = parse_file(&menu_path);
    assert_eq!(modops(&menu_doc).len(), 4);
}

#[test]
fn delete_custom_asset_removes_modops_and_gui_text() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let touched = modtool_features::buildmenu::add_gui_text(
        &layout,
        CustomAssetKind::Menu,
        "1400000001",
        "Custom Menu",
    )
    .unwrap();
    assert_eq!(touched, 11);
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    let doc = parse_file(&english);
    assert_eq!(std_guids(&doc), Vec::<String>::new());
    assert_eq!(
        text_of(
            &doc,
            doc.root_element().unwrap(),
            &["ModOp", "Text", "GUID"]
        )
        .as_deref(),
        Some("1400000001")
    );

    let aggregate = layout.custom_assets_path(CustomAssetKind::Menu);
    write_file(
        &aggregate,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>Custom Menu</Name></Standard>
      <ConstructionCategory><BuildingList><Item><Building>10</Building></Item></BuildingList></ConstructionCategory></Values></Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/x"><Item><Asset>1400000001</Asset></Item></ModOp>
  <ModOp Type="addnextsibling" GUID="130248">
    <Asset><Template>Trigger</Template><Values><Standard><GUID>1400000099</GUID></Standard>
      <Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets>
        <Item><Asset>1400000001</Asset></Item>
      </UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger>
    </Values></Asset>
  </ModOp>
  <ModOp Type="addnextsibling" GUID="130248">
    <Asset><Template>Trigger</Template><Values><Standard><GUID>1400000098</GUID></Standard></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    let report = delete_custom_asset(&layout, CustomAssetKind::Menu, "1400000001").unwrap();
    assert_eq!(report.modops_removed, 4);
    assert_eq!(report.text_files_updated, 11);
    assert!(report.changed);
    let doc = parse_file(&aggregate);
    assert_eq!(modops(&doc).len(), 1);
    assert_eq!(
        text_of(
            &doc,
            doc.root_element().unwrap(),
            &["ModOp", "Asset", "Values", "Standard", "GUID"]
        )
        .as_deref(),
        Some("1400000098")
    );
    let english_doc = parse_file(&english);
    assert!(
        english_doc
            .descendants_named(english_doc.root(), "GUID")
            .all(|node| english_doc.text_content(node).as_deref() != Some("1400000001"))
    );

    // Empty ModOp cleanup works on its own as well.
    let mut doc = parse_text(
        "<ModOps><ModOp Type=\"remove\" GUID=\"1\" Path=\"/x\"/><ModOp Type=\"add\" Path=\"/y\"><Item/></ModOp></ModOps>",
    );
    assert_eq!(remove_empty_modops(&mut doc), 1);
    assert_eq!(modops(&doc).len(), 1);
}

#[test]
fn custom_mods_listing_pairs_assets_and_marks_usage() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let menus = layout.custom_assets_path(CustomAssetKind::Menu);
    write_file(
        &menus,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>Alpha</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Values><Standard><GUID>1400000002</GUID><Name>NoTemplate</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000003</GUID><Name>Chain</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/x"><Item><Building>1400000001</Building></Item></ModOp>
</ModOps>"#,
    );
    let names = NameTable::from_pairs([("1400000001", "Custom One"), ("1400000003", "Chain One")]);
    let list = new_menu_get_mods(&layout, &names, None, false).unwrap();
    assert_eq!(list.entries.len(), 1);
    assert_eq!(list.entries[0].guid, "1400000001");
    assert_eq!(list.entries[0].name, "Custom One");
    assert_eq!(list.entries[0].folder, "0Menus");
    assert!(list.entries[0].used);
    assert_eq!(list.row_texts, vec!["Custom One|1400000001|0Menus"]);
    let count_only = new_menu_get_mods(&layout, &names, None, true).unwrap();
    assert_eq!(count_only.count(), 1);
    assert!(count_only.row_texts.is_empty());
    // A file without the matching template yields an empty list.
    assert!(
        new_prodchains_get_mods(&layout, &names, None, false)
            .unwrap()
            .entries
            .is_empty()
    );

    let chains = layout.custom_assets_path(CustomAssetKind::Chain);
    write_file(
        &chains,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000003</GUID><Name>Chain</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/x"><Item><Building>1400000003</Building></Item></ModOp>
</ModOps>"#,
    );
    let list = new_prodchains_get_mods(&layout, &names, None, false).unwrap();
    assert_eq!(list.entries.len(), 1);
    assert_eq!(list.entries[0].guid, "1400000003");
    assert_eq!(list.entries[0].name, "Chain One");
    assert_eq!(list.entries[0].folder, "0Chains");
    assert!(list.entries[0].used);
    assert_eq!(list.row_texts, vec!["Chain One|1400000003|0Chains"]);
    // Explicit mod_root override behaves like the default root.
    let overridden = new_menu_get_mods(&layout, &names, Some(&layout.mods_root), false).unwrap();
    assert_eq!(overridden.entries.len(), 1);
    let empty_root =
        new_menu_get_mods(&layout, &names, Some(&temp.path().join("none")), false).unwrap();
    assert!(empty_root.entries.is_empty());
    assert_eq!(
        get_custom_mods(&layout, CustomAssetKind::Menu, "Other", &names, None, false)
            .unwrap()
            .entries
            .len(),
        0
    );
}

// ---------------------------------------------------------------------------
// In-process ModOp patcher
// ---------------------------------------------------------------------------

#[test]
fn apply_menu_modops_inserts_new_assets_and_items() {
    let mut base = parse_text(base_menu_xml());
    let patch = parse_text(
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000001</GUID><Name>Chain</Name></Standard>
      <ProductionChain><Building>500</Building></ProductionChain></Values></Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addNextSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=3 or (position()=3 and (not(../Item[Building='3'])))]">
    <Item><Building>1400000002</Building></Item>
  </ModOp>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 3);
    assert_eq!(report.ops_applied, 3);
    assert_eq!(report.asset_ops_applied, 1);
    assert_eq!(report.path_ops_applied, 2);
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert_eq!(
        menu_items(&base, "112790"),
        ["1", "1400000001", "2", "3", "1400000002"]
    );
    let anchor = modops(&base)
        .into_iter()
        .find(|modop| base.attr(*modop, "GUID").as_deref() == Some("112790"))
        .unwrap();
    let assets: Vec<_> = base.descendants_named(anchor, "Asset").collect();
    assert_eq!(assets.len(), 2);
    assert_eq!(
        text_of(&base, assets[1], &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
}

#[test]
fn apply_menu_modops_fallback_replace_remove_and_whole_asset() {
    let mut base = parse_text(base_menu_xml());
    // Fallback position is used when the position building is absent.
    let fallback = parse_text(
        r#"<ModOps><ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=99 or (position()=2 and (not(../Item[Building='99'])))]"><Item><Building>1400000009</Building></Item></ModOp></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &fallback);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["1", "1400000009", "2", "3"]);

    // Path replace swaps an Item node in place.
    let replace_item = parse_text(
        r#"<ModOps><ModOp Type="Replace" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2]"><Item><Building>77</Building></Item></ModOp></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &replace_item);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["1", "1400000009", "77", "3"]);

    // Path remove deletes the matched Item.
    let remove = parse_text(
        r#"<ModOps><ModOp Type="remove" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building='1']"/></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &remove);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["1400000009", "77", "3"]);

    // Whole-asset Replace by GUID.
    let replace_asset = parse_text(
        r#"<ModOps><ModOp GUID="112790" Type="replace" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>112790</GUID><Name>Replaced Menu</Name></Standard><ConstructionCategory><BuildingList><Item><Building>9</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &replace_asset);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(report.asset_ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["9"]);
    assert_eq!(
        text_of(
            &base,
            modops(&base)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Replaced Menu")
    );
}

#[test]
fn apply_menu_modops_reports_unsupported_and_missing_targets() {
    let mut base = parse_text(base_menu_xml());
    let patch = parse_text(
        r#"<ModOps>
  <ModOp Type="merge" GUID="112790" Path="/"/>
  <ModOp Type="bogus" GUID="112790" Path="/"/>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[position()=last()]"><Item><Building>5</Building></Item></ModOp>
  <ModOp Type="replace" GUID="999" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>999</GUID></Standard></Values></Asset></ModOp>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 4);
    assert_eq!(report.ops_applied, 0);
    assert_eq!(report.ops_skipped_unsupported, 3);
    assert_eq!(report.ops_skipped_no_match, 1);
    assert_eq!(menu_items(&base, "112790"), ["1", "2", "3"]);
    assert!(report.warnings.len() >= 3);
}

#[test]
fn merge_modops_fragment_wrapped_and_bare() {
    let mut target = parse_text(
        r#"<ModOps><ModOp GUID="1" Type="replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let count = merge_modops_fragment(
        &mut target,
        r#"<ModOps><ModOp GUID="2" Type="replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>2</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    assert_eq!(count, 1);
    assert_eq!(modops(&target).len(), 2);
    let count = merge_modops_fragment(
        &mut target,
        r#"<ModOp GUID="3" Type="replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>3</GUID></Standard></Values></Asset></ModOp>"#,
    )
    .unwrap();
    assert_eq!(count, 1);
    assert_eq!(modops(&target).len(), 3);
    assert_eq!(merge_modops_fragment(&mut target, "   ").unwrap(), 0);
    assert_eq!(modops(&target).len(), 3);
}

// ---------------------------------------------------------------------------
// Menu preview composition, editor state and the standalone pager
// ---------------------------------------------------------------------------

fn numbered(count: usize) -> Vec<String> {
    (1..=count).map(|index| index.to_string()).collect()
}

#[test]
fn menu_show_selected_centres_and_clamps() {
    assert_eq!(menu_show_selected(None, 40), 0);
    assert_eq!(menu_show_selected(Some(10), 40), 0);
    assert_eq!(menu_show_selected(Some(15), 40), 0);
    assert_eq!(menu_show_selected(Some(30), 40), 22);
    assert_eq!(menu_show_selected(Some(30), 25), 10);
    assert_eq!(menu_show_selected(Some(20), 20), 5);
    assert_eq!(menu_show_selected(Some(3), 0), 0);
}

#[test]
fn preview_composition_modes_and_page_boundaries() {
    let loaded: Vec<String> = ["a", "b", "c"].into_iter().map(String::from).collect();
    let before = compose_menu_preview("900", &loaded, 0, Some(2), InsertMode::Before, true, "x");
    assert_eq!(before.page_start, 0);
    assert_eq!(before.marker_position, Some(2));
    assert_eq!(before.selected_slot, Some(3));
    assert!(!before.contains_object);
    assert_eq!(before.slots[0].guid, "a");
    assert_eq!(before.slots[1].guid, "x");
    assert_eq!(
        before.slots[1].kind,
        modtool_features::buildmenu::PreviewSlotKind::Inserted
    );
    assert_eq!(before.slots[2].guid, "b");
    assert_eq!(before.slots[3].guid, "c");
    assert_eq!(
        before.slots[4].kind,
        modtool_features::buildmenu::PreviewSlotKind::Empty
    );

    let after = compose_menu_preview("900", &loaded, 0, Some(2), InsertMode::After, true, "x");
    assert_eq!(after.marker_position, Some(3));
    assert_eq!(after.selected_slot, Some(2));
    assert_eq!(after.slots[1].guid, "b");
    assert_eq!(after.slots[2].guid, "x");
    assert_eq!(after.slots[3].guid, "c");

    let replace = compose_menu_preview("900", &loaded, 0, Some(2), InsertMode::Replace, true, "x");
    assert_eq!(replace.marker_position, Some(2));
    assert_eq!(replace.selected_slot, Some(2));
    assert_eq!(replace.slots[1].guid, "x");
    assert_eq!(
        replace.slots[1].kind,
        modtool_features::buildmenu::PreviewSlotKind::Replacement
    );
    assert_eq!(replace.slots[2].guid, "c");

    let disabled = compose_menu_preview("900", &loaded, 0, Some(2), InsertMode::Before, false, "x");
    assert_eq!(disabled.marker_position, None);
    assert_eq!(disabled.slots[0].guid, "a");
    assert_eq!(disabled.slots[1].guid, "b");
    assert_eq!(disabled.slots[2].guid, "c");
    assert_eq!(disabled.selected_slot, Some(2));

    // Page offset: selected item "2" at absolute 2 with page_start 1.
    let paged = numbered(20);
    let offset = compose_menu_preview("900", &paged, 1, Some(2), InsertMode::Before, true, "x");
    assert_eq!(offset.page_start, 1);
    assert_eq!(offset.marker_position, Some(1));
    assert_eq!(offset.selected_slot, Some(2));
    assert_eq!(offset.slots[0].guid, "x");
    assert_eq!(offset.slots[1].guid, "2");
    assert_eq!(offset.slots[2].guid, "3");

    // `contains_object` detects an existing object.
    let contained = compose_menu_preview("900", &loaded, 0, None, InsertMode::Before, true, "b");
    assert!(contained.contains_object);
    assert_eq!(contained.marker_position, None);

    // Last visible slot with "after": insertion would be off-page, so it is
    // not shown and the marker is absent instead of pointing past the page.
    let page = numbered(20);
    let edge = compose_menu_preview("900", &page, 0, Some(15), InsertMode::After, true, "x");
    assert_eq!(edge.marker_position, None);
    assert_eq!(edge.slots[14].guid, "15");
    assert!(edge.can_page_next);
}

#[test]
fn build_menu_editor_selection_paging_and_list_actions() {
    let mut editor = BuildMenuEditor::new();
    editor.set_loaded_menu("900", numbered(40));
    editor.select(Some(30));
    let preview = editor.show_selected();
    assert_eq!(preview.page_start, 22);
    assert_eq!(preview.selected_slot, Some(8));
    assert_eq!(preview.slots[7].guid, "30");
    assert!(preview.can_page_prev);
    assert!(preview.can_page_next);

    editor.current_object = "x".to_owned();
    let preview = editor.preview();
    // Default mode is "after": x appears right after the selected item.
    assert_eq!(preview.marker_position, Some(9));
    assert_eq!(preview.selected_slot, Some(8));
    assert_eq!(preview.slots[7].guid, "30");
    assert_eq!(preview.slots[8].guid, "x");

    editor.mode = InsertMode::Before;
    let preview = editor.preview();
    assert_eq!(preview.marker_position, Some(8));
    assert_eq!(preview.selected_slot, Some(9));
    assert_eq!(preview.slots[7].guid, "x");
    assert_eq!(preview.slots[8].guid, "30");

    assert_eq!(editor.cycle_mode(), InsertMode::After);
    assert_eq!(editor.cycle_mode(), InsertMode::Replace);
    assert_eq!(editor.cycle_mode(), InsertMode::Before);
    editor.set_insert_enabled(false);
    let preview = editor.preview();
    assert_eq!(preview.marker_position, None);
    assert_eq!(preview.slots[7].guid, "30");
    editor.set_insert_enabled(true);

    // Paging keeps the absolute selection; selecting a visible slot maps back
    // to the absolute index.
    let preview = editor.page_by(100);
    assert_eq!(preview.page_start, 25);
    // Mode is "before" again: selected "30" is shown after the inserted object.
    assert_eq!(preview.selected_slot, Some(6));
    assert_eq!(preview.slots[0].guid, "26");
    let preview = editor.page_by(-100);
    assert_eq!(preview.page_start, 0);
    assert_eq!(preview.selected_slot, None);
    let guid = editor.select_slot(2).unwrap();
    assert_eq!(guid, "2");
    assert_eq!(editor.selected_index, Some(2));
    assert_eq!(editor.item_at_slot(2), Some("2"));
    assert_eq!(editor.item_at_slot(16), None);
    assert!(editor.select_by_guid("3"));
    assert_eq!(editor.selected_index, Some(3));
    assert!(!editor.select_by_guid("nope"));

    // BTADDBUILDMENU data action.
    let names = NameTable::from_pairs([
        ("900", "My Menu"),
        ("2", "Second Item"),
        ("3", "Third Item"),
    ]);
    let labels = ModeLabels::default();
    let mut list = BuildMenuList::new();
    editor.select(Some(2));
    editor.mode = InsertMode::After;
    assert!(editor.add_to_list(&mut list, &names, &labels));
    assert_eq!(list.rows.len(), 1);
    let row = &list.rows[0];
    assert_eq!(row.menu_name, "My Menu");
    assert_eq!(row.position_label, "after");
    assert_eq!(row.object_name, "Second Item");
    assert_eq!(row.menu_id, "900");
    assert_eq!(row.position_id, "2");
    assert_eq!(row.mode, InsertMode::After);
    assert_eq!(row.emergency_position, 2);
    // Same menu GUID replaces the previous row.
    editor.mode = InsertMode::Before;
    editor.select(Some(3));
    assert!(editor.add_to_list(&mut list, &names, &labels));
    assert_eq!(list.rows.len(), 1);
    assert_eq!(list.rows[0].position_id, "3");
    assert_eq!(list.rows[0].mode, InsertMode::Before);
    assert!(list.remove_menu("900"));
    assert!(list.rows.is_empty());
    assert!(!list.remove_menu("900"));
    // An unknown name (TEXTFORID == GUID) is not added.
    editor.select(Some(4));
    assert!(!editor.add_to_list(&mut list, &names, &labels));
}

#[test]
fn bm_pager_update_scroll_and_caption() {
    let entries: Vec<String> = (1..=20).map(|index| index.to_string()).collect();
    let mut names = NameTable::new();
    for index in 1..=18 {
        names.insert(index.to_string(), format!("Name {index}"));
    }
    names.insert("20".to_owned(), "Name 20".to_owned());
    // "19" has no display name and must be skipped by BMUPDATE.
    let assets = AssetFiles::default();

    let page = bm_update(&entries, 0, &names, &assets).unwrap();
    assert_eq!(page.start, 0);
    assert_eq!(page.slots.len(), 18);
    assert_eq!(page.skipped_unnamed, 0);
    assert_eq!(page.slots[0].guid, "1");
    assert_eq!(page.slots[0].name, "Name 1");
    assert_eq!(page.slots[17].guid, "18");
    assert_eq!(page.slots[17].slot, 18);
    assert_eq!(page.slots[17].entry_index, 18);

    let page = bm_update(&entries, 17, &names, &assets).unwrap();
    assert_eq!(page.slots.len(), 2);
    assert_eq!(page.skipped_unnamed, 1);
    assert_eq!(page.slots[0].guid, "18");
    assert_eq!(page.slots[1].guid, "20");
    assert_eq!(page.slots[1].entry_index, 20);

    // BMSCROLL clamps to 0..=(total - 17) and reports changes.
    let scroll = bm_scroll(0, 5, 20);
    assert_eq!(scroll.start, 3);
    assert!(scroll.changed);
    let scroll = bm_scroll(3, 100, 20);
    assert_eq!(scroll.start, 3);
    assert!(!scroll.changed);
    let scroll = bm_scroll(3, -100, 20);
    assert_eq!(scroll.start, 0);
    assert!(scroll.changed);
    assert_eq!(bm_scroll(0, 10, 5).start, 0);

    // Template marker data is read from the asset wrapper.
    let temp = tempfile::TempDir::new().unwrap();
    let t_all = temp.path().join("_tAll");
    write_file(
        &t_all.join("3 [Chain].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>3</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let template_assets = AssetFiles::single(&t_all);
    let page = bm_update(&entries, 0, &names, &template_assets).unwrap();
    assert_eq!(page.slots[2].guid, "3");
    assert_eq!(page.slots[2].template.as_deref(), Some("ProductionChain"));
    assert_eq!(page.slots[0].template, None);

    let caption = bm_refresh_label_text(0, "1", "2", "900", &names);
    assert_eq!(caption, "Insert Name 1 before Name 2 in menu 900");
    let caption = bm_refresh_label_text(1, "1", "2", "900", &names);
    assert_eq!(caption, "Insert Name 1 after Name 2 in menu 900");
    let caption = bm_refresh_label_text(2, "1", "2", "900", &names);
    assert_eq!(caption, "Replace Name 2 in menu 900 with Name 1");
}

// ---------------------------------------------------------------------------
// ModOp builders for new menus and chains
// ---------------------------------------------------------------------------

#[test]
fn append_new_menu_xml_part_builds_legacy_structure() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let mut doc = parse_text("<ModOps></ModOps>");
    let items: Vec<String> = ["10", "20", ""].into_iter().map(String::from).collect();
    let icon_raw = layout
        .modgraphics_dir()
        .join("data/icons/icon.png")
        .to_string_lossy()
        .into_owned();
    let part = NewMenuPart {
        id: "1400000001",
        name: "Test Menu 1.0",
        icon_raw: Some(&icon_raw),
        insert_menu: Some("112790"),
        position_id: "500",
        fallback_position: 4,
        insert_mode: InsertMode::After,
        items: &items,
    };
    let language_files = append_new_menu_xml_part(&layout, &mut doc, &part).unwrap();
    assert_eq!(language_files, 11);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 2);
    let asset_op = ops[0];
    assert_eq!(
        doc.attr(asset_op, "Type").as_deref(),
        Some("addnextsibling")
    );
    assert_eq!(doc.attr(asset_op, "GUID").as_deref(), Some("112790"));
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Template"]).as_deref(),
        Some("ConstructionCategory")
    );
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("test_menu_1_0")
    );
    assert_eq!(
        text_of(
            &doc,
            asset_op,
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/icons/icon.png")
    );
    assert_eq!(
        text_of(
            &doc,
            asset_op,
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("Test Menu 1.0")
    );
    assert_eq!(
        text_of(&doc, asset_op, &["Asset", "Values", "Text", "LineID"]).as_deref(),
        Some("45755")
    );
    assert_eq!(menu_items(&doc, "1400000001"), ["10", "20"]);

    let insert_op = ops[1];
    assert_eq!(
        doc.attr(insert_op, "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(doc.attr(insert_op, "GUID").as_deref(), Some("112790"));
    let expected_path = r#"/Values/ConstructionCategory/BuildingList/Item[Building=500 or (position()=4 and (not(../Item[Building='500'])))]"#;
    assert_eq!(doc.attr(insert_op, "Path").as_deref(), Some(expected_path));
    assert_eq!(
        text_of(&doc, insert_op, &["Item", "Building"]).as_deref(),
        Some("1400000001")
    );

    // Base-game GUID: Replace "/" form, no insertion ModOp, no language files.
    let base_part = NewMenuPart {
        id: "112790",
        name: "Base Menu",
        icon_raw: None,
        insert_menu: None,
        position_id: "0",
        fallback_position: 0,
        insert_mode: InsertMode::After,
        items: &[],
    };
    let before = modops(&doc).len();
    let touched = append_new_menu_xml_part(&layout, &mut doc, &base_part).unwrap();
    assert_eq!(touched, 0);
    let base_op = modops(&doc)[before];
    assert_eq!(doc.attr(base_op, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(base_op, "GUID").as_deref(), Some("112790"));
    assert_eq!(doc.attr(base_op, "Path").as_deref(), Some("/"));
    assert!(menu_items(&doc, "112790").is_empty());

    // The mod-GUID call created every language file with the add/TextExport op.
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    let text_doc = parse_file(&english);
    let text_ops = modops(&text_doc);
    assert_eq!(text_ops.len(), 1);
    assert_eq!(text_doc.attr(text_ops[0], "Type").as_deref(), Some("add"));
    assert_eq!(
        text_doc.attr(text_ops[0], "Path").as_deref(),
        Some("/TextExport/Texts")
    );
    assert_eq!(
        text_of(&text_doc, text_ops[0], &["Text", "GUID"]).as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(&text_doc, text_ops[0], &["Text", "Text"]).as_deref(),
        Some("Test Menu 1.0")
    );
}

#[test]
fn append_new_prodchain_xml_part_maps_binary_and_ternary_slots() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let mut slots = TierSlots::new(ChainMode::Binary);
    slots.tier0 = "500".to_owned();
    assert!(slots.set_tier1(1, "10"));
    assert!(slots.set_tier1(2, "11"));
    assert!(slots.set_tier2(1, 1, "20"));
    assert!(slots.set_tier2(1, 2, "21"));
    assert!(slots.set_tier2(2, 1, "22"));
    assert!(slots.set_tier3(1, 1, 1, "30"));
    assert!(slots.set_tier3(1, 1, 2, "31"));
    assert!(slots.set_tier3(1, 2, 1, "32"));
    assert!(slots.set_tier3(2, 1, 1, "34"));
    assert!(!slots.set_tier3(3, 1, 1, "nope"));
    assert!(!slots.set_tier2(3, 1, "nope"));
    assert!(!slots.set_tier1(0, "nope"));
    let mut doc = parse_text("<ModOps></ModOps>");
    let icon = layout
        .modgraphics_dir()
        .join("x.png")
        .to_string_lossy()
        .into_owned();
    let part = NewProdChainPart {
        id: "1400000010",
        name: "Tier Chain",
        icon_raw: Some(&icon),
        insert_menu: Some("112790"),
        position_id: "777",
        fallback_position: 2,
        insert_mode: InsertMode::Replace,
        slots: &slots,
    };
    let language_files = append_new_prodchain_xml_part(&layout, &mut doc, &part).unwrap();
    assert_eq!(language_files, 11);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 2);
    let op = ops[0];
    assert_eq!(doc.attr(op, "Type").as_deref(), Some("addnextsibling"));
    assert_eq!(doc.attr(op, "GUID").as_deref(), Some("112790"));
    assert_eq!(
        text_of(&doc, op, &["Asset", "Template"]).as_deref(),
        Some("ProductionChain")
    );
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("tier_chain")
    );
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Standard", "IconFilename"]).as_deref(),
        Some("x.png")
    );
    let chain = doc
        .find_path(op, &["Asset", "Values", "ProductionChain"])
        .unwrap();
    let child_names: Vec<String> = doc
        .children(chain)
        .filter(|child| doc.name(*child).is_some())
        .map(|child| doc.name(child).unwrap().to_owned())
        .collect();
    assert_eq!(child_names, ["Building", "Tier1"]);
    assert_eq!(text_of(&doc, chain, &["Building"]).as_deref(), Some("500"));
    let tier1 = doc.find_path(chain, &["Tier1"]).unwrap();
    let t1_items = child_elements(&doc, tier1, "Item");
    assert_eq!(t1_items.len(), 2);
    assert_eq!(
        text_of(&doc, t1_items[0], &["Building"]).as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(&doc, t1_items[1], &["Building"]).as_deref(),
        Some("11")
    );
    let t2_first = child_elements(&doc, t1_items[0], "Tier2");
    assert_eq!(t2_first.len(), 1);
    let t2_items = child_elements(&doc, t2_first[0], "Item");
    assert_eq!(t2_items.len(), 2);
    assert_eq!(
        text_of(&doc, t2_items[0], &["Building"]).as_deref(),
        Some("20")
    );
    assert_eq!(
        text_of(&doc, t2_items[1], &["Building"]).as_deref(),
        Some("21")
    );
    let t3_first = child_elements(&doc, t2_items[0], "Tier3");
    assert_eq!(t3_first.len(), 1);
    let t3_items = child_elements(&doc, t3_first[0], "Item");
    assert_eq!(t3_items.len(), 2);
    assert_eq!(
        text_of(&doc, t3_items[0], &["Building"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        text_of(&doc, t3_items[1], &["Building"]).as_deref(),
        Some("31")
    );
    let t3_second = child_elements(&doc, t2_items[1], "Tier3");
    assert_eq!(t3_second.len(), 1);
    assert_eq!(
        text_of(&doc, t3_second[0], &["Item", "Building"]).as_deref(),
        Some("32")
    );
    let t2_second = child_elements(&doc, t1_items[1], "Tier2");
    assert_eq!(t2_second.len(), 1);
    let t2_second_items = child_elements(&doc, t2_second[0], "Item");
    assert_eq!(t2_second_items.len(), 1);
    assert_eq!(
        text_of(&doc, t2_second_items[0], &["Building"]).as_deref(),
        Some("22")
    );
    let t3_second_branch = child_elements(&doc, t2_second_items[0], "Tier3");
    assert_eq!(t3_second_branch.len(), 1);
    assert_eq!(
        text_of(&doc, t3_second_branch[0], &["Item", "Building"]).as_deref(),
        Some("34")
    );
    assert_eq!(
        text_of(
            &doc,
            op,
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("Tier Chain")
    );
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Text", "LineID"]).as_deref(),
        Some("14911")
    );
    let insert_op = ops[1];
    assert_eq!(doc.attr(insert_op, "Type").as_deref(), Some("Replace"));
    assert_eq!(doc.attr(insert_op, "GUID").as_deref(), Some("112790"));
    let expected_path = r#"/Values/ConstructionCategory/BuildingList/Item[Building=777 or (position()=2 and (not(../Item[Building='777'])))]"#;
    assert_eq!(doc.attr(insert_op, "Path").as_deref(), Some(expected_path));
    assert_eq!(
        text_of(&doc, insert_op, &["Item", "Building"]).as_deref(),
        Some("1400000010")
    );

    // Ternary chain: three Tier1 items, no Tier3, no insertion ModOp.
    let mut ternary = TierSlots::new(ChainMode::Ternary);
    ternary.tier0 = "600".to_owned();
    assert!(ternary.set_tier1(1, "1"));
    assert!(ternary.set_tier1(2, "2"));
    assert!(ternary.set_tier1(3, "3"));
    assert!(ternary.set_tier2(2, 2, "202"));
    assert!(!ternary.set_tier3(1, 1, 1, "nope"));
    let mut doc = parse_text("<ModOps></ModOps>");
    let part = NewProdChainPart {
        id: "1400000011",
        name: "Ternary Chain",
        icon_raw: None,
        insert_menu: None,
        position_id: "0",
        fallback_position: 0,
        insert_mode: InsertMode::After,
        slots: &ternary,
    };
    append_new_prodchain_xml_part(&layout, &mut doc, &part).unwrap();
    let ops = modops(&doc);
    assert_eq!(ops.len(), 1);
    let chain = doc
        .find_path(ops[0], &["Asset", "Values", "ProductionChain"])
        .unwrap();
    let tier1 = doc.find_path(chain, &["Tier1"]).unwrap();
    let t1_items = child_elements(&doc, tier1, "Item");
    assert_eq!(t1_items.len(), 3);
    assert_eq!(
        text_of(&doc, t1_items[2], &["Building"]).as_deref(),
        Some("3")
    );
    // set_tier2(2, 2, "202") maps to the second Tier1 item's second Tier2 slot.
    let second = child_elements(&doc, t1_items[1], "Tier2");
    assert_eq!(second.len(), 1);
    assert_eq!(
        text_of(&doc, second[0], &["Item", "Building"]).as_deref(),
        Some("202")
    );
    assert!(child_elements(&doc, t1_items[2], "Tier2").is_empty());
    assert!(doc.descendants_named(chain, "Tier3").next().is_none());
    assert_eq!(
        text_of(&doc, ops[0], &["Asset", "Values", "Text", "LineID"]).as_deref(),
        Some("14911")
    );
    // Language files were already created by the first call.
    let updated = modtool_features::buildmenu::add_gui_text(
        &layout,
        CustomAssetKind::Chain,
        "1400000011",
        "Ternary Chain",
    )
    .unwrap();
    assert_eq!(updated, 11);
}

// ---------------------------------------------------------------------------
// NEWMENUWRITEFILE / NEWPRODCHAINWRITEFILE round-trips
// ---------------------------------------------------------------------------

#[test]
fn new_menu_write_file_and_insert_roundtrip() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let icon_path = layout
        .modgraphics_dir()
        .join("data/modgraphics/icons/icon_test.png");
    write_file(&icon_path, "png-bytes");
    let mut icons = IconTable::new();
    icons.insert("1400000001", icon_path.to_string_lossy().into_owned());
    let items: Vec<String> = ["1", "2"].into_iter().map(String::from).collect();
    let write = NewMenuWrite {
        id: "1400000001",
        name: "My Menu 1.0",
        insert_menu: Some("112790"),
        position_id: "500",
        fallback_position: 3,
        insert_mode: InsertMode::After,
        items: &items,
    };
    let report = new_menu_write_file(&layout, &write, &icons).unwrap();
    assert_eq!(report.clean_name, "my_menu_1_0");
    assert!(report.per_asset_file.exists());
    assert!(report.aggregate_file.exists());
    assert!(report.t_all_file.exists());
    assert!(report.icon_copied);
    assert!(report.t_all_written);
    assert_eq!(report.language_files, 11);
    assert_eq!(report.stale_modops_removed, 0);
    assert_modops_valid(&report.per_asset_file);
    assert_modops_valid(&report.aggregate_file);
    assert_modops_valid(&report.t_all_file);
    assert_eq!(
        report.per_asset_file.file_name().unwrap().to_string_lossy(),
        "1400000001 [my_menu_1_0_MOD].xml"
    );
    let per_doc = parse_file(&report.per_asset_file);
    assert_eq!(modops(&per_doc).len(), 2);
    let agg_doc = parse_file(&report.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 2);
    assert_eq!(menu_items(&agg_doc, "1400000001"), ["1", "2"]);
    assert!(is_custom_menu(&layout, "1400000001").unwrap());
    let listing = new_menu_get_mods(&layout, &NameTable::new(), None, false).unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert!(listing.entries[0].used);
    assert_eq!(listing.row_texts, vec!["1400000001|1400000001|0Menus"]);
    let icon_dest = layout
        .custom_mod_dir(CustomAssetKind::Menu)
        .join("data/modgraphics/icons/icon_test.png");
    assert!(icon_dest.exists());

    // The wrapper copied to _tAll can be loaded back through NEWMENUBTN_LOAD.
    let assets = AssetFiles::single(layout.t_all_dir());
    let mut slots = vec![String::new(); 4];
    let loaded = new_menu_btn_load(&assets, "1400000001", &mut slots).unwrap();
    assert!(loaded.loaded_guid.is_some());
    assert_eq!(slots, ["1", "2", "", ""]);
    assert_eq!(
        loaded.icon_filename.as_deref(),
        Some("data/modgraphics/icons/icon_test.png")
    );

    // Save without insertion: old asset definition replaced, old insertion
    // remains (the original leaves cleanup to BTINSERT/UNHOOKMENU).
    let write2 = NewMenuWrite {
        insert_menu: None,
        items: &items[..1],
        ..write.clone()
    };
    let report2 = new_menu_write_file(&layout, &write2, &icons).unwrap();
    assert_eq!(report2.stale_modops_removed, 1);
    let agg_doc = parse_file(&report2.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 2);
    assert!(menu_in_use(&report2.aggregate_file, "1400000001").unwrap());

    // BTINSERT flow: unhook old insertion, then write a new insertion.
    let write3 = NewMenuWrite {
        insert_mode: InsertMode::Before,
        ..write.clone()
    };
    let report3 = insert_new_menu(&layout, &write3, &icons).unwrap();
    let agg_doc = parse_file(&report3.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 2);
    let insertion: Vec<_> = modops(&agg_doc)
        .into_iter()
        .filter(|modop| agg_doc.attr(*modop, "Type").as_deref() == Some("addPrevSibling"))
        .collect();
    assert_eq!(insertion.len(), 1);
    assert_eq!(
        text_of(&agg_doc, insertion[0], &["Item", "Building"]).as_deref(),
        Some("1400000001")
    );
    // Exactly one language entry per language file after repeated writes.
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    let text_doc = parse_file(&english);
    let text_entries = text_doc
        .descendants_named(text_doc.root(), "Text")
        .filter(|node| text_of(&text_doc, *node, &["GUID"]).as_deref() == Some("1400000001"))
        .count();
    assert_eq!(text_entries, 1);
    let _ = read_file;
}

#[test]
fn new_prodchain_write_file_merges_triggers_and_replaces_old_entries() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let icon_path = layout
        .modgraphics_dir()
        .join("data/modgraphics/icons/icon_chain.png");
    write_file(&icon_path, "png");
    let mut icons = IconTable::new();
    icons.insert("1400000010", icon_path.to_string_lossy().into_owned());
    let mut slots = TierSlots::new(ChainMode::Binary);
    slots.tier0 = "500".to_owned();
    assert!(slots.set_tier1(1, "10"));
    assert!(slots.set_tier2(1, 1, "20"));
    assert!(slots.set_tier3(1, 1, 1, "30"));

    let aggregate = layout.custom_assets_path(CustomAssetKind::Chain);
    write_file(
        &aggregate,
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000010</GUID><Name>Old Chain</Name></Standard><ProductionChain><Building>400</Building></ProductionChain></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="130248"><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000099</GUID></Standard><Trigger><TriggerActions><Item><TriggerAction><Values><ActionUnlockAsset><UnhideAssets><Item><Asset>1400000010</Asset></Item></UnhideAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger></Values></Asset></ModOp>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000011</GUID><Name>Other Chain</Name></Standard><ProductionChain><Building>700</Building></ProductionChain></Values></Asset></ModOp>
</ModOps>"#,
    );
    let triggers = r#"<ModOps><ModOp Type="addnextsibling" GUID="130248"><Asset><Template>ConditionEvent</Template><Values><Standard><GUID>1400000098</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let write = NewProdChainWrite {
        id: "1400000010",
        name: "My Chain 1.0",
        insert_menu: Some("112790"),
        position_id: "777",
        fallback_position: 2,
        insert_mode: InsertMode::Before,
        slots: &slots,
        triggers_xml: Some(triggers),
    };
    let report = new_prodchain_write_file(&layout, &write, &icons).unwrap();
    assert_eq!(report.clean_name, "my_chain_1_0");
    assert_eq!(report.asset_modops_removed, 1);
    assert_eq!(report.trigger_modops_removed, 1);
    assert_eq!(report.trigger_modops_merged, 1);
    assert_eq!(report.language_files, 11);
    assert!(report.icon_copied);
    assert!(report.t_all_written);
    assert_modops_valid(&report.per_asset_file);
    assert_modops_valid(&report.aggregate_file);
    assert_modops_valid(&report.t_all_file);
    assert_eq!(
        report.aggregate_file.file_name().unwrap().to_string_lossy(),
        "assets.xml"
    );

    // Per-asset wrapper: asset + insertion, no trigger ModOps.
    let per_doc = parse_file(&report.per_asset_file);
    assert_eq!(modops(&per_doc).len(), 2);
    assert_eq!(std_guids(&per_doc), vec!["1400000010"]);
    assert!(
        per_doc
            .descendants_named(per_doc.root(), "Template")
            .all(|template| per_doc.text_content(template).as_deref() != Some("ConditionEvent"))
    );

    // Aggregate: new chain asset + insertion + untouched chain + merged trigger.
    let agg_doc = parse_file(&report.aggregate_file);
    assert_eq!(modops(&agg_doc).len(), 4);
    let guids = std_guids(&agg_doc);
    assert!(guids.contains(&"1400000010".to_owned()));
    assert!(guids.contains(&"1400000011".to_owned()));
    assert!(guids.contains(&"1400000098".to_owned()));
    assert!(!guids.contains(&"1400000099".to_owned()));
    let new_op = modops(&agg_doc)
        .into_iter()
        .find(|modop| {
            text_of(&agg_doc, *modop, &["Asset", "Values", "Standard", "GUID"]).as_deref()
                == Some("1400000010")
        })
        .unwrap();
    assert_eq!(
        text_of(
            &agg_doc,
            new_op,
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("500")
    );
    assert_eq!(
        text_of(&agg_doc, new_op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("my_chain_1_0")
    );
    assert_eq!(
        text_of(
            &agg_doc,
            new_op,
            &["Asset", "Values", "Text", "LocaText", "English", "Text"]
        )
        .as_deref(),
        Some("My Chain 1.0")
    );
    let listing = new_prodchains_get_mods(&layout, &NameTable::new(), None, false).unwrap();
    assert_eq!(listing.entries.len(), 2);
    let mine = listing
        .entries
        .iter()
        .find(|entry| entry.guid == "1400000010")
        .unwrap();
    assert!(mine.used);
    let other = listing
        .entries
        .iter()
        .find(|entry| entry.guid == "1400000011")
        .unwrap();
    assert!(!other.used);

    // BTINSERT for chains: unhook the old insertion, then write addNextSibling.
    let write2 = NewProdChainWrite {
        insert_mode: InsertMode::After,
        triggers_xml: None,
        ..write.clone()
    };
    let report2 = insert_new_prodchain(&layout, &write2, &icons).unwrap();
    assert_eq!(report2.asset_modops_removed, 1);
    let agg_doc = parse_file(&report2.aggregate_file);
    let insertions: Vec<_> = modops(&agg_doc)
        .into_iter()
        .filter(|modop| agg_doc.attr(*modop, "Path").is_some())
        .collect();
    assert_eq!(insertions.len(), 1);
    assert_eq!(
        agg_doc.attr(insertions[0], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        text_of(&agg_doc, insertions[0], &["Item", "Building"]).as_deref(),
        Some("1400000010")
    );
    assert_modops_valid(&report2.aggregate_file);
}

// ---------------------------------------------------------------------------
// Output generation (OUTPUTBUILDMENU / OUTPUTPOOLLISTS / OUTPUTPRODUCTIONCHAIN)
// ---------------------------------------------------------------------------

#[test]
fn output_build_menu_writes_modops_and_menu_string() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let mut list = BuildMenuList::new();
    list.add_row(BuildMenuRow {
        menu_name: "Beta".to_owned(),
        position_label: "replace".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "1400000001".to_owned(),
        position_id: "1400000002".to_owned(),
        mode: InsertMode::Replace,
        emergency_position: 3,
    });
    list.add_row(BuildMenuRow {
        menu_name: "Alpha".to_owned(),
        position_label: "before".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "112790".to_owned(),
        position_id: "777".to_owned(),
        mode: InsertMode::Before,
        emergency_position: 2,
    });
    list.add_row(BuildMenuRow {
        menu_name: "Gamma".to_owned(),
        position_label: "after".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "112791".to_owned(),
        position_id: "778".to_owned(),
        mode: InsertMode::After,
        emergency_position: 0,
    });
    assert_eq!(
        list.rows
            .iter()
            .map(|row| row.menu_name.as_str())
            .collect::<Vec<_>>(),
        ["Alpha", "Beta", "Gamma"]
    );
    let output = output_build_menu(&list, "1400000005", Some("1400000009"), 7, &layout).unwrap();
    assert_eq!(output.rows_written, 3);
    assert_eq!(
        output.menu_string,
        "prev;112790;777;7;replace;1400000001;1400000002;7;next;112791;778;7"
    );
    let wrapped_output = format!("<ModOps>{}</ModOps>", output.xml);
    let checked = modtool_mods::ModOpsDocument::parse(&wrapped_output).unwrap();
    assert!(
        !checked.has_errors(),
        "OUTPUTBUILDMENU fragment errors: {:?}",
        checked.issues()
    );
    let xml_doc = parse_text(&wrapped_output);
    let ops = modops(&xml_doc);
    assert_eq!(ops.len(), 5);
    // Row Alpha: original menu + chain GUID => chain GUID is inserted.
    assert_eq!(
        xml_doc.attr(ops[0], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(xml_doc.attr(ops[0], "GUID").as_deref(), Some("112790"));
    assert_eq!(
        xml_doc.attr(ops[0], "Path").as_deref(),
        Some(
            r#"/Values/ConstructionCategory/BuildingList/Item[Building=777 or (position()=2 and (not(../Item[Building='777'])))]"#
        )
    );
    assert_eq!(
        text_of(&xml_doc, ops[0], &["Item", "Building"]).as_deref(),
        Some("1400000009")
    );
    // Row Beta: mod menu => object GUID; replace emits the three-op sequence.
    assert_eq!(
        xml_doc.attr(ops[1], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(xml_doc.attr(ops[1], "GUID").as_deref(), Some("1400000001"));
    assert_eq!(
        text_of(&xml_doc, ops[1], &["Item", "Building"]).as_deref(),
        Some("1400000005")
    );
    assert_eq!(
        xml_doc.attr(ops[2], "Path").as_deref(),
        Some("/Values/ConstructionCategory/BuildingList/Item[1]")
    );
    assert_eq!(
        text_of(&xml_doc, ops[2], &["Item", "Building"]).as_deref(),
        Some("1400000002")
    );
    assert_eq!(xml_doc.attr(ops[3], "Type").as_deref(), Some("remove"));
    assert_eq!(
        xml_doc.attr(ops[3], "Path").as_deref(),
        Some("/Values/ConstructionCategory/BuildingList/Item[Building='1400000002']")
    );
    // Row Gamma: emergency position 0 becomes 1; original menu => chain GUID.
    assert_eq!(
        xml_doc.attr(ops[4], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(xml_doc.attr(ops[4], "GUID").as_deref(), Some("112791"));
    assert_eq!(
        xml_doc.attr(ops[4], "Path").as_deref(),
        Some(
            r#"/Values/ConstructionCategory/BuildingList/Item[Building=778 or (position()=1 and (not(../Item[Building='778'])))]"#
        )
    );
    assert_eq!(
        text_of(&xml_doc, ops[4], &["Item", "Building"]).as_deref(),
        Some("1400000009")
    );
    assert!(output.xml.contains("<!-- Build Menu -->"));
    assert!(
        output
            .xml
            .contains("<!-- replace building: first add object BEFORE building")
    );

    // Replace row whose position equals the effective object emits nothing.
    let mut skipped = BuildMenuList::new();
    skipped.add_row(BuildMenuRow {
        menu_name: "Same".to_owned(),
        position_label: "replace".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "1400000001".to_owned(),
        position_id: "1400000005".to_owned(),
        mode: InsertMode::Replace,
        emergency_position: 1,
    });
    let output = output_build_menu(&skipped, "1400000005", None, 0, &layout).unwrap();
    assert_eq!(output.rows_written, 0);
    assert!(output.xml.is_empty());
    assert!(output.menu_string.is_empty());

    // Seed rows from MENUSUSING are sorted by menu name and use replace mode.
    let names = NameTable::from_pairs([
        ("112790", "Arctic Menu"),
        ("112791", "Temperate Menu"),
        ("1400000005", "My Object"),
    ]);
    let seeded = BuildMenuList::from_menus_using(
        &["112791".to_owned(), "112790".to_owned()],
        "1400000005",
        &names,
        &ModeLabels::default(),
    );
    assert_eq!(
        seeded
            .rows
            .iter()
            .map(|row| row.menu_name.as_str())
            .collect::<Vec<_>>(),
        ["Arctic Menu", "Temperate Menu"]
    );
    assert!(
        seeded
            .rows
            .iter()
            .all(|row| row.mode == InsertMode::Replace)
    );
    assert!(
        seeded
            .rows
            .iter()
            .all(|row| row.position_label == "replace")
    );
    assert!(seeded.rows.iter().all(|row| row.object_name == "My Object"));
    assert!(seeded.rows.iter().all(|row| row.emergency_position == 1));
}

#[test]
fn output_pool_lists_formats_targets() {
    let rows = vec![
        PoolListRow {
            name: "A".to_owned(),
            guid: "101".to_owned(),
        },
        PoolListRow {
            name: "B".to_owned(),
            guid: "102".to_owned(),
        },
    ];
    let output = output_pool_lists(&rows, "1400000001").unwrap();
    assert_eq!(
        output,
        "<ModOp Type=\"add\" GUID='101,102' Path=\"/Values/ItemEffectTargetPool/EffectTargetGUIDs\">\n<!-- Pool Lists -->\n<Item>\n<GUID>1400000001</GUID>\n</Item>\n</ModOp>\n"
    );
    assert!(output_pool_lists(&[], "1400000001").is_none());
    let blank = vec![PoolListRow {
        name: "A".to_owned(),
        guid: String::new(),
    }];
    assert!(output_pool_lists(&blank, "1400000001").is_none());
    assert!(output_pool_lists(&rows, "").is_none());
    let parsed = parse_text(&format!("<ModOps>{output}</ModOps>"));
    assert_eq!(modops(&parsed).len(), 1);
}

fn chain_template(add: bool) -> String {
    let header = if add {
        r#"<ModOp GUID="500029" Type="addNextSibling">"#
    } else {
        r#"<ModOp GUID="@guid" Type="replace" Path="/">"#
    };
    format!(
        r#"{header}
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard>
          <GUID>@guid</GUID>
          <Name>production chain</Name>
          <IconFilename>@icon</IconFilename>
        </Standard>
        <ProductionChain>
          <Building>@building</Building>
          @tiers
        </ProductionChain>
        <Text><LocaText><English><Text>chain</Text><Status>Exported</Status><ExportCount>2</ExportCount></English></LocaText><LineID>14906</LineID></Text>
      </Values>
    </Asset>
  </ModOp>"#
    )
}

fn tier_fixture() -> FactoryTierData {
    FactoryTierData {
        branches: vec![
            Tier1Branch {
                building: "10".to_owned(),
                tier2: vec![
                    Tier2Branch {
                        building: "20".to_owned(),
                        tier3: vec!["30".to_owned(), "31".to_owned()],
                    },
                    Tier2Branch {
                        building: "21".to_owned(),
                        tier3: vec![],
                    },
                ],
            },
            Tier1Branch {
                building: "11".to_owned(),
                tier2: vec![],
            },
            Tier1Branch {
                building: "12".to_owned(),
                tier2: vec![Tier2Branch {
                    building: "22".to_owned(),
                    tier3: vec!["32".to_owned()],
                }],
            },
        ],
    }
}

#[test]
fn output_production_chain_templates_tiers_and_guid_allocation() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(
        &layout.res_dir().join("chain_add.xml"),
        &chain_template(true),
    );
    write_file(
        &layout.res_dir().join("chain_replace.xml"),
        &chain_template(false),
    );
    let names = NameTable::from_pairs([
        ("1400000002", "Goods"),
        ("112700", "Old Goods"),
        ("10", "Wood"),
        ("20", "Planks"),
        ("30", "Logs"),
        ("31", "Timber"),
        ("11", "Iron"),
    ]);
    let tiers = tier_fixture();

    // New chain GUID (>= base) -> chain_add.xml, tiers rendered with comments.
    let mut allocated = 0usize;
    let mut allocator = || {
        allocated += 1;
        Ok("1400000999".to_owned())
    };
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
    assert_eq!(outcome.chain_guid, "1400000009");
    assert_eq!(outcome.template, "chain_add.xml");
    assert_eq!(allocated, 0);
    assert_modops_valid(&outcome.t_all_file);
    assert_eq!(
        outcome.t_all_file.file_name().unwrap().to_string_lossy(),
        "1400000009 [ PC Goods_MOD].xml"
    );
    assert!(outcome.t_all_file.exists());
    let wrapped = read_file(&outcome.t_all_file);
    assert!(wrapped.starts_with("<ModOps>"));
    let doc = parse_text(&wrapped);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 1);
    assert_eq!(doc.attr(ops[0], "GUID").as_deref(), Some("500029"));
    assert_eq!(doc.attr(ops[0], "Type").as_deref(), Some("addNextSibling"));
    assert_eq!(
        text_of(&doc, ops[0], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000009")
    );
    assert_eq!(
        text_of(
            &doc,
            ops[0],
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/modgraphics/icons/icon_goods.png")
    );
    let chain = doc
        .find_path(ops[0], &["Asset", "Values", "ProductionChain"])
        .unwrap();
    assert_eq!(
        text_of(&doc, chain, &["Building"]).as_deref(),
        Some("1400000002")
    );
    let tier1 = doc.find_path(chain, &["Tier1"]).unwrap();
    let t1_items = child_elements(&doc, tier1, "Item");
    assert_eq!(
        t1_items.len(),
        2,
        "only two branches fit the factory editor"
    );
    assert_eq!(
        text_of(&doc, t1_items[0], &["Building"]).as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(&doc, t1_items[1], &["Building"]).as_deref(),
        Some("11")
    );
    let comments: Vec<String> = doc
        .children(t1_items[0])
        .filter_map(|child| doc.comment(child).map(str::to_owned))
        .collect();
    assert_eq!(comments, vec!["Wood"]);
    let t2 = child_elements(&doc, t1_items[0], "Tier2");
    assert_eq!(t2.len(), 1);
    let t2_items = child_elements(&doc, t2[0], "Item");
    assert_eq!(t2_items.len(), 2);
    let t3 = child_elements(&doc, t2_items[0], "Tier3");
    assert_eq!(t3.len(), 1);
    let t3_items = child_elements(&doc, t3[0], "Item");
    assert_eq!(t3_items.len(), 2);
    assert_eq!(
        text_of(&doc, t3_items[0], &["Building"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        text_of(&doc, t3_items[1], &["Building"]).as_deref(),
        Some("31")
    );
    let t3_comments: Vec<String> = doc
        .children(t3_items[0])
        .filter_map(|child| doc.comment(child).map(str::to_owned))
        .collect();
    assert_eq!(t3_comments, vec!["Logs"]);
    assert!(!outcome.modop_xml.contains("@icon"));
    assert!(!outcome.modop_xml.contains("@building"));
    assert!(!outcome.modop_xml.contains("@guid"));
    assert!(!outcome.modop_xml.contains("@tiers"));

    // Object GUID == chain GUID: allocate first, then choose chain_add (fix).
    let mut allocator = || {
        allocated += 1;
        Ok("1400000100".to_owned())
    };
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "icon.png",
            object_guid: "112700",
            chain_guid: "112700",
            tiers: &FactoryTierData::default(),
        },
        &names,
        &mut allocator,
    )
    .unwrap();
    assert_eq!(allocated, 1);
    assert_eq!(outcome.chain_guid, "1400000100");
    assert_eq!(outcome.template, "chain_add.xml");
    let doc = parse_text(&read_file(&outcome.t_all_file));
    assert_eq!(doc.attr(modops(&doc)[0], "GUID").as_deref(), Some("500029"));
    assert_eq!(
        outcome.t_all_file.file_name().unwrap().to_string_lossy(),
        "1400000100 [ PC Old Goods_MOD].xml"
    );
    // Empty tier data: the @tiers placeholder is removed and no Tier1 is emitted.
    assert!(doc.descendants_named(doc.root(), "Tier1").next().is_none());

    // Distinct original GUIDs: chain_replace.xml with Type=replace.
    let mut allocator = || -> Result<String, modtool_features::buildmenu::BuildMenuError> {
        panic!("allocator must not be called for distinct GUIDs")
    };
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
    let doc = parse_text(&read_file(&outcome.t_all_file));
    let op = modops(&doc)[0];
    assert_eq!(doc.attr(op, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(op, "Path").as_deref(), Some("/"));
    assert_eq!(doc.attr(op, "GUID").as_deref(), Some("112701"));
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("112701")
    );

    // Missing template is reported as a structured error.
    let missing_layout = temp_layout(&tempfile::TempDir::new().unwrap());
    let error = output_production_chain(
        &missing_layout,
        &ProductionChainExport {
            icon: "i",
            object_guid: "112700",
            chain_guid: "112701",
            tiers: &tiers,
        },
        &names,
        &mut allocator,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        modtool_features::buildmenu::BuildMenuError::Missing(_)
    ));
}

#[test]
fn render_tier_data_sanitizes_comments() {
    let names = NameTable::from_pairs([("10", "A--B-"), ("20", "T2")]);
    let tiers = FactoryTierData {
        branches: vec![Tier1Branch {
            building: "10".to_owned(),
            tier2: vec![Tier2Branch {
                building: "20".to_owned(),
                tier3: vec![],
            }],
        }],
    };
    let xml = render_tier_data(&tiers, &names).unwrap();
    let doc = parse_text(&xml);
    let item = child_elements(&doc, doc.root_element().unwrap(), "Item")[0];
    let comments: Vec<String> = doc
        .children(item)
        .filter_map(|child| doc.comment(child).map(str::to_owned))
        .collect();
    assert_eq!(comments, vec!["A- -B- "]);
    assert!(xml.contains("<Tier1>"));
    assert!(xml.contains("<Tier2>"));
    assert!(xml.contains("<Building>10</Building>"));
    assert!(xml.contains("<Building>20</Building>"));
    assert!(!xml.contains("<Tier3>"));
}

// ---------------------------------------------------------------------------
// UPDATEBUILDMENUS / FIXBUILDMENUS
// ---------------------------------------------------------------------------

#[test]
fn update_build_menus_rebuilds_menu_and_population() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = update_fixture(&temp);
    let ignore = vec!["_Ignored".to_owned()];
    let options = UpdateBuildMenusOptions {
        ignore_mods: &ignore,
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_build_menus(&layout, &options).unwrap();
    assert_eq!(report.mods_scanned, 3);
    assert_eq!(report.menu_patches_applied, 1);
    assert_eq!(report.population_patches_applied, 1);
    assert_eq!(report.menu_ops_applied, 2);
    assert_eq!(report.population_ops_applied, 1);
    // Unrelated product/population actions are filtered out before patching.
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert_modops_valid(&layout.build_menu_path());
    assert_modops_valid(&layout.working_demands_path());
    let menu_text = read_file(&layout.build_menu_path());
    assert!(!menu_text.contains("JUNK TRAILING"));
    let menu_doc = parse_file(&layout.build_menu_path());
    assert_eq!(
        menu_items(&menu_doc, "112790"),
        ["1", "1400000001", "2", "3"]
    );
    let anchor = modops(&menu_doc)
        .into_iter()
        .find(|modop| menu_doc.attr(*modop, "GUID").as_deref() == Some("112790"))
        .unwrap();
    let assets: Vec<_> = menu_doc.descendants_named(anchor, "Asset").collect();
    assert_eq!(assets.len(), 2);
    assert_eq!(
        text_of(&menu_doc, assets[1], &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(&menu_doc, assets[1], &["Template"]).as_deref(),
        Some("ProductionChain")
    );
    assert!(!std_guids(&menu_doc).contains(&"1400000002".to_owned()));
    assert!(!menu_items(&menu_doc, "112790").contains(&"1400000003".to_owned()));
    assert!(!menu_items(&menu_doc, "112790").contains(&"999".to_owned()));
    let pop_doc = parse_file(&layout.working_demands_path());
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Mod Pop")
    );
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &[
                "Asset",
                "Values",
                "Standard",
                "PopulationInputs",
                "Item",
                "Product"
            ]
        )
        .as_deref(),
        Some("7")
    );
}

#[test]
fn update_build_menus_only_pop_single_folder_and_ignore() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = update_fixture(&temp);
    let ignore = vec!["_Ignored".to_owned()];
    let options = UpdateBuildMenusOptions {
        ignore_mods: &ignore,
        ..UpdateBuildMenusOptions::default()
    };
    update_build_menus(&layout, &options).unwrap();
    assert!(
        !menu_items(&parse_file(&layout.build_menu_path()), "112790")
            .contains(&"1400000003".to_owned())
    );

    // ONLYPOP: menu restored from the org snapshot, population still patched.
    let only_pop = UpdateBuildMenusOptions {
        only_pop: true,
        ignore_mods: &ignore,
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_build_menus(&layout, &only_pop).unwrap();
    assert_eq!(report.menu_patches_applied, 0);
    assert_eq!(report.menu_ops_applied, 0);
    assert_eq!(report.population_ops_applied, 1);
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        base_menu_items()
    );
    let pop_doc = parse_file(&layout.working_demands_path());
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Mod Pop")
    );

    // Single-folder update applies only that mod on top of the existing menu.
    let single = UpdateBuildMenusOptions {
        folder: Some("_MyMod"),
        root_folder: Some(&layout.mods_root),
        ignore_mods: &[],
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_build_menus(&layout, &single).unwrap();
    assert_eq!(report.mods_scanned, 1);
    assert_eq!(report.menu_patches_applied, 1);
    assert_eq!(report.menu_ops_applied, 2);
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        ["1", "1400000001", "2", "3"]
    );

    // Ignoring the single folder leaves the existing menu untouched.
    let single_ignored = UpdateBuildMenusOptions {
        folder: Some("_MyMod"),
        root_folder: Some(&layout.mods_root),
        ignore_mods: &["_MyMod".to_owned()],
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_build_menus(&layout, &single_ignored).unwrap();
    assert_eq!(report.mods_scanned, 1);
    assert_eq!(report.menu_patches_applied, 0);
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        ["1", "1400000001", "2", "3"]
    );

    // A full rebuild without an original snapshot fails with a structured error.
    let empty_temp = tempfile::TempDir::new().unwrap();
    let empty_layout = temp_layout(&empty_temp);
    assert!(update_build_menus(&empty_layout, &UpdateBuildMenusOptions::default()).is_err());
}

#[test]
fn refresh_global_build_menu_copy_copies_org_snapshot() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let org_dir = layout.build_menu_org_dir();
    assert_eq!(
        org_dir.as_path(),
        layout.build_menu_original_path().parent().unwrap()
    );
    let org = base_menu_xml();
    write_file(&layout.build_menu_original_path(), org);
    write_file(
        &org_dir.join("000000 BuildMenus.xml.old"),
        "older snapshot bytes",
    );
    write_file(&org_dir.join("nested").join("ignored.xml"), "<ignored/>");
    // A stale working database is replaced byte for byte, not appended to.
    write_file(&layout.build_menu_path(), "stale working copy");

    let refreshed = refresh_global_build_menu_copy(&layout).unwrap();
    assert_eq!(
        refreshed.as_deref(),
        Some(layout.build_menu_path().as_path())
    );
    assert_eq!(fs::read(layout.build_menu_path()).unwrap(), org.as_bytes());
    assert_eq!(
        read_file(
            &layout
                .global_build_menu_dir()
                .join("000000 BuildMenus.xml.old")
        ),
        "older snapshot bytes"
    );
    assert!(!layout.global_build_menu_dir().join("nested").exists());
    assert_modops_valid(&layout.build_menu_path());

    // Running it again is idempotent and reports the same working file.
    let again = refresh_global_build_menu_copy(&layout).unwrap();
    assert_eq!(again.as_deref(), Some(layout.build_menu_path().as_path()));
    assert_eq!(fs::read(layout.build_menu_path()).unwrap(), org.as_bytes());
}

#[test]
fn refresh_global_build_menu_copy_missing_snapshot_returns_none() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);

    // No snapshot directory at all: nothing is created or written.
    assert_eq!(refresh_global_build_menu_copy(&layout).unwrap(), None);
    assert!(!layout.global_build_menu_dir().exists());
    assert!(!layout.build_menu_path().exists());

    // Snapshot directory without the working database: other org files are
    // copied (AutoIt FileCopy org\*.*), but the working file is reported missing.
    let org_dir = layout.build_menu_org_dir();
    write_file(
        &org_dir.join("000000 BuildMenus.xml.old"),
        "only old snapshot",
    );
    assert_eq!(refresh_global_build_menu_copy(&layout).unwrap(), None);
    assert!(!layout.build_menu_path().exists());
    assert_eq!(
        read_file(
            &layout
                .global_build_menu_dir()
                .join("000000 BuildMenus.xml.old")
        ),
        "only old snapshot"
    );
}

#[test]
fn refresh_global_build_menu_copy_real_org_snapshot_leaves_shipped_tree_untouched() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let shipped_root = app.join("EditorFiles").join("_lGlobalBuildMenu");
    let shipped_org_dir = shipped_root.join("org");
    let shipped_org = shipped_org_dir.join("000000 BuildMenus.xml");
    if !shipped_org.is_file() {
        return;
    }
    let shipped_working = shipped_root.join("000000 BuildMenus.xml");
    let before_org = fs::read(&shipped_org).unwrap();
    let before_working = fs::read(&shipped_working).ok();
    let mut before_names: Vec<String> = fs::read_dir(&shipped_org_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    before_names.sort();

    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let org_destination = layout.build_menu_original_path();
    fs::create_dir_all(org_destination.parent().unwrap()).unwrap();
    fs::write(&org_destination, &before_org).unwrap();
    let refreshed = refresh_global_build_menu_copy(&layout).unwrap();
    assert_eq!(
        refreshed.as_deref(),
        Some(layout.build_menu_path().as_path())
    );
    assert_eq!(fs::read(layout.build_menu_path()).unwrap(), before_org);
    assert_modops_valid(&layout.build_menu_path());

    // The shipped read-only tree is untouched: identical bytes and file set.
    assert_eq!(fs::read(&shipped_org).unwrap(), before_org);
    assert_eq!(fs::read(&shipped_working).ok(), before_working);
    let mut after_names: Vec<String> = fs::read_dir(&shipped_org_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    after_names.sort();
    assert_eq!(after_names, before_names);
}

#[test]
fn fix_build_menus_collects_menu_modops_from_target() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(&layout.menu_summary_list_path(), "112790 [Base Menu]\n");
    write_file(
        &layout
            .target_dir()
            .join("ModA")
            .join("data/config/export/main/asset/assets.xml"),
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>New Menu</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="replace" GUID="1400000002" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>1400000002</GUID><Name>Unrelated</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]"><Item><Building>1400000001</Building></Item></ModOp>
</ModOps>"#,
    );
    write_file(
        &layout
            .target_dir()
            .join("ModC")
            .join("data/config/export/main/asset/assets.xml"),
        r#"<ModOps>
  <ModOp Type="replace" GUID="1400000005" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>112790</GUID><Name>Replaced Base</Name></Standard></Values></Asset></ModOp>
</ModOps>"#,
    );
    fs::create_dir_all(layout.target_dir().join("Empty")).unwrap();
    let output_path = temp.path().join("bm_fix.xml");
    let report = fix_build_menus(&layout, Some(&output_path)).unwrap();
    assert_eq!(report.menu_ids, 1);
    assert_eq!(report.mods_scanned, 3);
    assert_eq!(report.mods_skipped, 1);
    assert_eq!(report.modops_collected, 3);
    assert_eq!(report.output_path, output_path);
    let doc = parse_file(&output_path);
    assert_eq!(modops(&doc).len(), 3);
    assert!(output_path.exists());
}

// ---------------------------------------------------------------------------
// CHECKCUSTOMMENU
// ---------------------------------------------------------------------------

#[test]
fn custom_menu_command_dispatch() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let t_all = layout.t_all_dir();
    write_file(
        &t_all.join("1400000003 [Menu].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000003</GUID><Name>Menu</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &t_all.join("1400000004 [Chain].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000004</GUID><Name>Chain</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &t_all.join("1400000005 [Weird].xml"),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>Product</Template><Values><Standard><GUID>1400000005</GUID><Name>Weird</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let assets = AssetFiles::single(&t_all);

    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::AddSubMenu,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert_eq!(plan.kind, CustomAssetKind::Menu);
    assert_eq!(plan.host_menu, "112790");
    assert_eq!(plan.host_item, "1400000003");
    assert_eq!(plan.force_guid.as_deref(), Some("1400000099"));
    assert!(plan.new);
    assert!(!plan.exclusive);
    assert_eq!(plan.template_filter, "ConstructionCategory");
    assert_eq!(plan.current_object, "1400000099");
    assert!(!CustomMenuOutcome::Plan(plan.clone()).needs_refresh());

    // Existing custom menu flips NEW to false.
    write_file(
        &layout.custom_assets_path(CustomAssetKind::Menu),
        r#"<ModOps><ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>Existing</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::AddSubMenu,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert!(!plan.new);

    // AddProdChain: new chain dialog with the current object loaded.
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::AddProdChain,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert_eq!(plan.kind, CustomAssetKind::Chain);
    assert_eq!(plan.template_filter, "ProductionChain");
    assert!(plan.new);

    // EditMenu resolves the clicked object's template.
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::EditMenu,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert_eq!(plan.kind, CustomAssetKind::Menu);
    assert_eq!(plan.force_guid.as_deref(), Some("1400000003"));
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::EditMenu,
        "112790",
        "1400000004",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert_eq!(plan.kind, CustomAssetKind::Chain);
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::EditMenu,
        "112790",
        "1400000005",
        "1400000099",
    )
    .unwrap();
    assert_eq!(outcome, CustomMenuOutcome::Nothing);

    // SubMenus / ProdChains start from the current editor object.
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::SubMenus,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert_eq!(plan.kind, CustomAssetKind::Menu);
    assert!(plan.force_guid.is_none());
    assert_eq!(plan.host_item, "1400000003");
    assert!(!plan.new);
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::ProdChains,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Plan(plan) = outcome else {
        panic!("expected a dialog plan");
    };
    assert_eq!(plan.kind, CustomAssetKind::Chain);
    assert!(plan.force_guid.is_none());
    assert!(plan.new);

    // DeleteCustomMenu removes insertion items from the aggregate.
    write_file(
        &layout.custom_assets_path(CustomAssetKind::Menu),
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>1400000001</GUID><Name>Existing</Name></Standard></Values></Asset></ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2]"><Item><Building>1400000003</Building></Item></ModOp>
</ModOps>"#,
    );
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::DeleteCustomMenu,
        "112790",
        "1400000003",
        "1400000099",
    )
    .unwrap();
    let CustomMenuOutcome::Deleted(report) = &outcome else {
        panic!("expected a delete outcome");
    };
    assert!(report.menus_updated);
    assert_eq!(report.items_removed, 1);
    assert!(outcome.needs_refresh());
    // Empty selection yields Nothing for click-driven commands.
    let outcome = check_custom_menu_command(
        &layout,
        &assets,
        CustomMenuCommand::DeleteCustomMenu,
        "112790",
        "",
        "1400000099",
    )
    .unwrap();
    assert_eq!(outcome, CustomMenuOutcome::Nothing);
}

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
fn synthetic_prodchain_load_and_switch_mode() {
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

    // PRODCHAINSWITCHMODE clears every slot and switches the layout.
    let mut slots = binary.slots.clone();
    slots.switch_mode(ChainMode::Ternary);
    assert_eq!(slots.mode, ChainMode::Ternary);
    assert!(slots.tier0.is_empty());
    assert!(slots.tier1.iter().all(String::is_empty));
    assert!(slots.tier2.iter().all(String::is_empty));
    assert!(slots.tier3.iter().all(String::is_empty));
    slots.set_tier1(3, "x");
    slots.clear();
    assert_eq!(slots.mode, ChainMode::Ternary);
    assert!(slots.tier1.iter().all(String::is_empty));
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
fn decal_option_and_chain_based_menu_usage() {
    assert!(!decal_option_enabled(0));
    assert!(decal_option_enabled(1));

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
    let report = update_build_menus(&layout, &UpdateBuildMenusOptions::default()).unwrap();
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
    let icons = IconTable::from_pairs(expected.iter().map(|id| (*id, "icon.png")));
    let loaded = load_menu_from_db(&layout.build_menu_path(), "112790", &icons).unwrap();
    assert_eq!(loaded, expected);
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
    let report = update_build_menus(&layout, &UpdateBuildMenusOptions::default()).unwrap();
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
    // A DTD-bearing menu database is rejected with a structured error.
    let bad_menu = temp.path().join("bad_menu.xml");
    write_file(&bad_menu, r#"<!DOCTYPE ModOps [<!ENTITY x "y">]><ModOps/>"#);
    let error = load_menu_from_db(&bad_menu, "900", &IconTable::new()).unwrap_err();
    assert!(matches!(
        error,
        modtool_features::buildmenu::BuildMenuError::Xml { .. }
    ));
}
