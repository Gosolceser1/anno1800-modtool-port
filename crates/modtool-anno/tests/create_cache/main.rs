//! Tests for the direct port of the original `CreateCache.exe` cache builder.
//!
//! Synthetic fixtures build the original `EditorFiles/_tAll` + `source_xml` +
//! `res` + mod folder layout in a temporary directory. The real-data tests use
//! the live extraction under `target/retail-current` when present and skip
//! gracefully otherwise.

mod defects;
mod full_build;
mod helpers;
mod modes;
mod mods;
mod real;

use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::cache::{
    BuildLog, CACHE_LANGUAGE_NAMES, CLEAN_LANGUAGE_HARDCODED_IDS, CacheBuilder, CacheLayout,
    CacheMode, EditorCache, IntegrateContext, OrderedPairs, cache_language_name, copy_tree,
    editor_cache_file_names, remove_invalid_chars,
};
use modtool_core::asset_xml::{Document, NodeKind};
use tempfile::TempDir;

const MOD_FOLDERS: [&str; 11] = [
    "_pProductsMODs",
    "_tFarmsMODs",
    "_tFactoriesMODs",
    "_iItemsMODs",
    "_sShipsMODs",
    "_tPublicMODs",
    "_lSkinsMODs",
    "_lProdChainMODs",
    "_lMenuMODs",
    "_lEffectsMODs",
    "_tFarmfieldsMODs",
];

const BASE_TEMPLATE_GROUPS: &str = r#"<Templates>
  <Product><Item>Product</Item></Product>
  <Farm><Item>FarmBuilding</Item></Farm>
  <Factory><Item>FactoryBuilding7</Item></Factory>
  <Item><Item>GuildhouseItem</Item><Item>QuestItem</Item></Item>
  <Vehicle><Item>TradeShip</Item></Vehicle>
  <Public><Item>PublicServiceBuilding</Item></Public>
  <Skin><Item>Skin</Item></Skin>
</Templates>"#;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn dist_root() -> PathBuf {
    workspace_root().join("ModTool_5.5").join("ModTool")
}

fn write_bytes(root: &Path, relative: &str, contents: &[u8]) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn write_str(root: &Path, relative: &str, contents: &str) {
    write_bytes(root, relative, contents.as_bytes());
}

fn write_wrapper(root: &Path, filename: &str, guid: &str, asset_xml: &str) {
    write_str(
        root,
        &format!("EditorFiles/_tAll/{filename}"),
        &format!(
            "<ModOps><ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">{asset_xml}</ModOp></ModOps>"
        ),
    );
}

fn write_asset(root: &Path, filename: &str, guid: &str, asset_xml: &str) {
    write_wrapper(root, filename, guid, asset_xml);
}

fn create_app_tree(root: &Path) {
    for relative in [
        "res",
        "source_xml",
        "EditorFiles/_tAll",
        "EditorFiles/_lGlobalBuildMenu/org",
        "modgraphics",
        "Temp",
        "new_mods",
        "bin",
    ] {
        fs::create_dir_all(root.join(relative)).unwrap();
    }
    for folder in MOD_FOLDERS {
        fs::create_dir_all(root.join("EditorFiles").join(folder)).unwrap();
    }
}

fn write_base_res(root: &Path, unsupported: &str, used_templates: &str) {
    write_str(root, "res/templateGroups.xml", BASE_TEMPLATE_GROUPS);
    write_str(root, "res/unsupported.guid", unsupported);
    write_str(root, "res/used_templates.txt", used_templates);
    write_str(root, "bin/include_texts.txt", "11\n");
}

const BASE_GAME_TEXTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>1</GUID><Text>Timber&lt;br/&gt; Planks&lt;br&gt;!</Text></Text>
    <Text><GUID>2</GUID><Text>Coal &amp; Coke</Text></Text>
    <Text><GUID>3</GUID><Text>Unused text</Text></Text>
    <Text><GUID>10</GUID><Text>Description Ten</Text></Text>
    <Text><GUID>11</GUID><Text>Included Text</Text></Text>
    <Text><GUID>20</GUID><Text>Input One</Text></Text>
    <Text><GUID>30</GUID><Text>Product B</Text></Text>
    <Text><GUID>40</GUID><Text>Product C</Text></Text>
    <Text><GUID>100</GUID><Text>Factory One</Text></Text>
    <Text><GUID>101</GUID><Text>Factory Two</Text></Text>
    <Text><GUID>106</GUID><Text>Item One</Text></Text>
    <Text><GUID>109</GUID><Text>Farm One</Text></Text>
    <Text><GUID>110934</GUID><Text>Hardcoded Keep</Text></Text>
  </Texts>
</TextExport>"#;

/// Full synthetic fixture covering every cache list of CreateCache.exe.
fn setup_base_fixture() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    write_base_res(
        root,
        "102\n900\n",
        "FactoryBuilding7\nProduct\nGuildhouseItem\nTradeShip\nPublicServiceBuilding\nFarmBuilding\nItemEffectTargetPool\nAssetPool\nConstructionCategory\n",
    );
    write_str(root, "source_xml/texts_english.xml", BASE_GAME_TEXTS);

    write_asset(
        root,
        "100 [Factory One].xml",
        "100",
        r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard><GUID>100</GUID><Name>Factory One</Name><IconFilename>data/ui/icon_factory.png</IconFilename><InfoDescription>10</InfoDescription><ID>FactoryOneID</ID></Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <FactoryBase>
      <FactoryInputs><Item><Product>20</Product></Item><Item><Product>2</Product></Item><Item><Product>900</Product></Item><Item><Product>30</Product></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>40</Product></Item><Item><Product>900</Product></Item></FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "101 [Factory Two].xml",
        "101",
        r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard><GUID>101</GUID><Name>Factory Two</Name><ID>FactoryTwoID</ID></Standard>
    <FactoryBase>
      <FactoryInputs><Item><Product>20</Product></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "102 [Factory Three].xml",
        "102",
        r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard><GUID>102</GUID><Name>Factory Three</Name><IconFilename>data/ui/icon_three.png</IconFilename><ID>FactoryThreeID</ID></Standard>
    <FactoryBase>
      <FactoryInputs><Item><Product>20</Product></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>30</Product></Item></FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "103 [Effect Pool].xml",
        "103",
        r#"<Asset>
  <Template>ItemEffectTargetPool</Template>
  <Values><Standard><GUID>103</GUID><Name>Effect Pool</Name></Standard></Values>
  <ModTool><ModToolProductionChain>555</ModToolProductionChain></ModTool>
</Asset>"#,
    );
    write_asset(
        root,
        "104 [Asset Pool].xml",
        "104",
        r#"<Asset>
  <Template>AssetPool</Template>
  <Values><Standard><GUID>104</GUID><Name>Asset Pool</Name></Standard><Product><AssociatedRegion/></Product></Values>
</Asset>"#,
    );
    write_asset(
        root,
        "105 [Product A].xml",
        "105",
        r#"<Asset>
  <Template>Product</Template>
  <Values>
    <Standard><GUID>105</GUID><Name>Product A</Name><IconFilename>data/ui/product.png</IconFilename><ID>ProductAID</ID></Standard>
    <Product><ProductCategory>30</ProductCategory><AssociatedRegion>Moderate</AssociatedRegion></Product>
    <Skin><SkinName>30</SkinName><SkinDescription>2</SkinDescription></Skin>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "106 [Item One].xml",
        "106",
        r#"<Asset>
  <Template>GuildhouseItem</Template>
  <Values>
    <Standard><GUID>106</GUID><Name>Item One</Name><IconFilename>data/ui/item.png</IconFilename><InfoDescription>10</InfoDescription><ID>ItemOneID</ID></Standard>
    <Item><Rarity>Rare</Rarity></Item>
    <Object><Variations><Item><Filename>data/models/item_one.cfg</Filename></Item></Variations></Object>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "107 [Ship One].xml",
        "107",
        r#"<Asset>
  <Template>TradeShip</Template>
  <Values><Standard><GUID>107</GUID><Name>Ship One</Name><IconFilename>data/ui/ship.png</IconFilename><ID>ShipOneID</ID></Standard></Values>
</Asset>"#,
    );
    write_asset(
        root,
        "108 [Public One].xml",
        "108",
        r#"<Asset>
  <Template>PublicServiceBuilding</Template>
  <Values>
    <Standard><GUID>108</GUID><Name>Public One</Name><IconFilename>data/ui/public.png</IconFilename><ID>PublicOneID</ID></Standard>
    <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "109 [Farm One].xml",
        "109",
        r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard><GUID>109</GUID><Name>Farm One</Name><IconFilename>data/ui/farm.png</IconFilename><ID>FarmOneID</ID></Standard>
    <FactoryBase>
      <FactoryInputs><Item><Product>20</Product></Item><Item><Product>30</Product></Item><Item><Product>40</Product></Item><Item><Product>20</Product></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>30</Product></Item></FactoryOutputs>
    </FactoryBase>
    <FreeAreaProductivity><FreeAreaType>Lumberjack</FreeAreaType></FreeAreaProductivity>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "110 [Inherited].xml",
        "110",
        r#"<Asset>
  <BaseAssetGUID>105</BaseAssetGUID>
  <Values><Standard><GUID>110</GUID><Name>Inherited</Name></Standard></Values>
</Asset>"#,
    );
    write_asset(
        root,
        "111 [No Guid].xml",
        "111",
        r#"<Asset>
  <Template>Product</Template>
  <Values><Standard><Name>No Guid</Name></Standard></Values>
</Asset>"#,
    );
    write_asset(
        root,
        "112 [Menu].xml",
        "112",
        r#"<Asset>
  <Template>ConstructionCategory</Template>
  <Values>
    <Standard><GUID>112</GUID><Name>Menu</Name><IconFilename></IconFilename></Standard>
  </Values>
</Asset>"#,
    );
    write_asset(
        root,
        "113 [Odd].xml",
        "113",
        r#"<Asset>
  <Template>OddCustomTemplate</Template>
  <Values><Standard><GUID>113</GUID><Name>Odd</Name><IconFilename>data/ui/odd.png</IconFilename><ID>OddID</ID></Standard></Values>
</Asset>"#,
    );
    temp
}

fn icon_prefix(root: &Path) -> String {
    std::path::absolute(root)
        .unwrap()
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_owned()
}

fn count_template(document: &Document, template: &str) -> usize {
    let root = document.root_element().unwrap();
    document
        .descendants_named(root, "Asset")
        .filter(|&node| {
            document
                .child_text(node, "Template")
                .map(|text| text == template)
                .unwrap_or(false)
        })
        .count()
}
