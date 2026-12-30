//! English integration tests for the build-menu / production-chain backend.
//!
//! Synthetic fixtures cover every backend operation; tests that use the
//! shipped `ModTool_5.5/ModTool` data skip gracefully when the original
//! distribution (or a specific file) is absent.

mod builders;
mod custom;
mod editor;
mod names;
mod output;
mod patcher;
mod real;
mod synthetic;
mod update;
mod writers;

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_features::buildmenu::{
    AssetFiles, BuildMenuError, BuildMenuLayout, BuildMenuList, BuildMenuRow, ChainMode,
    CustomAssetEntry, CustomAssetKind, FactoryTierData, IconTable, InsertMode, NameTable,
    NewMenuPart, NewMenuWrite, NewProdChainPart, NewProdChainWrite, PoolListRow,
    ProductionChainExport, Tier1Branch, Tier2Branch, TierSlots, UpdateBuildMenusOptions,
    UpdateBuildMenusReport, append_new_menu_xml_part, append_new_prodchain_xml_part,
    apply_menu_modops, clean_string, custom_assets, delete_custom_asset, delete_custom_menu,
    get_prodchain_mode, host_menus, is_custom_menu, menus_using, merge_modops_fragment,
    new_menu_btn_delete, new_menu_btn_insert, new_menu_btn_load, new_menu_btn_move,
    new_menu_write_file, new_prodchain_load, new_prodchain_write_file, output_build_menu,
    output_pool_lists, output_production_chain, production_chains_for_building,
    remove_all_custom_assets, remove_empty_modops, render_tier_data, unhook_menu,
    update_build_menus_with_progress,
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

fn update_menus(
    layout: &BuildMenuLayout,
    options: &UpdateBuildMenusOptions<'_>,
) -> Result<UpdateBuildMenusReport, BuildMenuError> {
    update_build_menus_with_progress(layout, options, &mut |_, _, _| true)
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
