//! Tests for the direct port of the original `CreateCache.exe` cache builder.
//!
//! Synthetic fixtures build the original `EditorFiles/_tAll` + `source_xml` +
//! `res` + mod folder layout in a temporary directory. The real-data tests use
//! the live extraction under `target/retail-current` when present and skip
//! gracefully otherwise.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::cache::{
    ASSET_SPLIT_FIXLIST, BuildLog, CACHE_LANGUAGE_NAMES, CLEAN_LANGUAGE_HARDCODED_IDS,
    CacheBuilder, CacheLayout, CacheMode, EditorCache, IntegrateContext, OrderedPairs,
    WriteOptions, cache_language_name, complete_asset, copy_tree, editor_cache_file_names,
    find_all_nodes, fix_file, node_to_modops_xml, prepare_raw_editor_files, remove_invalid_chars,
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

// ---------------------------------------------------------------------------
// Synthetic: full build
// ---------------------------------------------------------------------------

#[test]
fn full_build_ports_all_caches_and_save_formats() {
    let fixture = setup_base_fixture();
    let root = fixture.path();
    let layout = CacheLayout::from_app_root(root);
    let build = CacheBuilder::new(layout.clone())
        .language("english")
        .build()
        .expect("full build");
    let cache = &build.cache;

    // initTemplates
    assert_eq!(cache.templates.product, ["Product"]);
    assert_eq!(cache.templates.farm, ["FarmBuilding"]);
    assert_eq!(cache.templates.factory, ["FactoryBuilding7"]);
    assert_eq!(cache.templates.item, ["GuildhouseItem", "QuestItem"]);
    assert_eq!(cache.templates.vehicle, ["TradeShip"]);
    assert_eq!(cache.templates.public, ["PublicServiceBuilding"]);
    assert_eq!(cache.templates.skin, ["Skin"]);
    assert_eq!(cache.unsupported, ["102", "900"]);
    assert_eq!(build.used_templates.len(), 9);
    assert_eq!(ASSET_SPLIT_FIXLIST.len(), 67);

    // guidsCache: only integrated assets (GUID + Template). The inherited
    // asset 110 has no Template and is not listed; the asset without a GUID is
    // skipped.
    assert_eq!(
        cache.guids_cache,
        [
            "100", "101", "102", "103", "104", "105", "106", "107", "108", "109", "112", "113"
        ]
    );

    // iconCache: noicon default, icon_list/icon_pool special templates,
    // modgraphics/<IconFilename>, and the ModToolProductionChain alias.
    let root_prefix = icon_prefix(root);
    let icons = &cache.icon_cache;
    assert_eq!(icons.len(), 13);
    assert_eq!(
        icons[0],
        format!("100->{root_prefix}\\modgraphics\\data\\ui\\icon_factory.png")
    );
    assert_eq!(icons[1], format!("101->{root_prefix}\\res\\noicon.png"));
    assert_eq!(
        icons[2],
        format!("102->{root_prefix}\\modgraphics\\data\\ui\\icon_three.png")
    );
    assert_eq!(icons[3], format!("103->{root_prefix}\\res\\icon_list.png"));
    assert_eq!(icons[4], format!("555->{root_prefix}\\res\\icon_list.png"));
    assert_eq!(icons[5], format!("104->{root_prefix}\\res\\icon_pool.png"));
    assert_eq!(
        icons[6],
        format!("105->{root_prefix}\\modgraphics\\data\\ui\\product.png")
    );
    assert_eq!(
        icons[7],
        format!("106->{root_prefix}\\modgraphics\\data\\ui\\item.png")
    );
    // 112 has an empty IconFilename: it falls back to res/noicon.png instead
    // of the bare modgraphics directory.
    assert_eq!(icons[11], format!("112->{root_prefix}\\res\\noicon.png"));
    // 110 has no Template and therefore no icon line.
    assert_eq!(
        icons[12],
        format!("113->{root_prefix}\\modgraphics\\data\\ui\\odd.png")
    );

    // textCache skin entries are added during integrate.
    // (Asserted in full below together with the filtered game texts.)

    // regionsCache: Building/AssociatedRegions and Product/AssociatedRegion.
    assert_eq!(
        cache.regions_cache,
        ["100->Moderate", "105->Moderate", "108->Arctic"]
    );

    // inCacheDict / outCacheDict: unsupported GUID 102 is excluded; the
    // substring Contains() deduplication is exercised separately.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            // 100: all inputs are read (not just the first two); "2" is kept
            // next to "20" (exact token dedupe) and unsupported 900 is
            // filtered out.
            ("100".to_owned(), "20;2;30".to_owned()),
            ("101".to_owned(), "20".to_owned()),
            // 109: the duplicate 20 is removed.
            ("109".to_owned(), "20;30;40".to_owned()),
        ]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("40".to_owned(), "100;101".to_owned()),
            ("30".to_owned(), "109".to_owned()),
        ]
    );

    // rarity and models from cleanLanguage.
    assert_eq!(cache.rarity, ["106->Rare"]);
    assert_eq!(cache.models_cache, ["106->Item One"]);
    assert_eq!(cache.models_cfg_cache, ["106->data/models/item_one.cfg"]);

    // cleanLanguage whitelist: InfoDescription 10, SkinName 30,
    // SkinDescription 2, ProductCategory 30, include_texts 11 and the
    // collection GUIDs. Texts 1, 3, 20 and 40 are dropped.
    assert_eq!(
        cache.text_original_cache,
        [
            "2->Coal & Coke",
            "10->Description Ten",
            "11->Included Text",
            "30->Product B",
            "100->Factory One",
            "101->Factory Two",
            "106->Item One",
            "109->Farm One",
            "110934->Hardcoded Keep",
        ]
    );
    assert_eq!(
        cache.text_cache,
        [
            "105->Product B",
            "2->Coal & Coke",
            "10->Description Ten",
            "11->Included Text",
            "30->Product B",
            "100->Factory One",
            "101->Factory Two",
            "106->Item One",
            "109->Farm One",
            "110934->Hardcoded Keep",
        ]
    );
    assert_eq!(
        cache.skins_cache,
        Vec::<String>::new(),
        "the original writes skins.cache but never fills skinsCache"
    );
    assert_eq!(cache.text_cache.len(), 10);

    // Clean human-readable lines: no dangling "; ", single space after the
    // German phrase, and every input/producer is listed.
    assert_eq!(
        cache.in_cache,
        [
            "100->20;2;30",
            "Factory One braucht Input One; Coal & Coke; Product B",
            "101->20",
            "Factory Two braucht Input One",
            "109->20;30;40",
            "Farm One braucht Input One; Product B; Product C",
        ]
    );
    assert_eq!(
        cache.out_cache,
        [
            "40->100;101",
            "Product C wird produziert von Factory One; Factory Two",
            "30->109",
            "Product B wird produziert von Farm One",
        ]
    );

    // Declared-only fields of the original executable stay empty.
    assert!(cache.product_ids.is_empty());
    assert!(cache.farm_ids.is_empty());
    assert!(cache.factory_ids.is_empty());
    assert!(cache.item_ids.is_empty());
    assert!(cache.ship_ids.is_empty());
    assert!(cache.public_ids.is_empty());
    assert!(cache.free_area_types.is_empty());
    assert!(cache.mods_modtool_cache.is_empty());
    assert!(cache.mods_active_cache.is_empty());
    assert!(cache.mods_prod_chains.is_empty());

    // FamilyIdLists is the explicit extension derived from collection.xml.
    let family = build.family_ids.as_ref().expect("family ids");
    assert_eq!(family.product, ["ProductAID"]);
    assert_eq!(family.farm, ["FarmOneID"]);
    assert_eq!(
        family.factory,
        ["FactoryOneID", "FactoryTwoID", "FactoryThreeID"]
    );
    assert_eq!(family.item, ["ItemOneID"]);
    assert_eq!(family.ship, ["ShipOneID"]);
    assert_eq!(family.public, ["PublicOneID"]);
    assert!(family.skin.is_empty());
    assert_eq!(family.free_area_types, ["Lumberjack"]);
    let legacy = family.legacy_file_contents();
    assert_eq!(legacy[0].0, "product_ids.cache");
    assert_eq!(legacy[0].1, ["-", "ProductAID"]);
    assert_eq!(legacy[6].0, "freeAreaTypes.cache");
    assert_eq!(legacy[6].1, ["-", "Lumberjack"]);

    // collection.xml and build-menu merge.
    let collection = build.collection.as_ref().expect("collection");
    assert_eq!(collection.modop_count, 14);
    assert_eq!(collection.menu_modop_count, 1);
    let collection_doc = Document::parse(&collection.collection_xml).unwrap();
    assert_eq!(count_template(&collection_doc, "ConstructionCategory"), 1);
    let menu_doc = Document::parse(&collection.menus_xml).unwrap();
    assert_eq!(count_template(&menu_doc, "ConstructionCategory"), 1);
    assert_eq!(count_template(&menu_doc, "FactoryBuilding7"), 0);
    let menu_root = menu_doc.root_element().unwrap();
    let menu_modops: Vec<_> = menu_doc.children_named(menu_root, "ModOp").collect();
    assert_eq!(menu_modops.len(), 1);

    // Diagnostics: the asset without a GUID is reported; the missing game mods
    // folder is optional and reported as info.
    assert!(
        build
            .log
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "asset_without_guid")
    );
    assert!(
        build
            .log
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "anno_dir_unset")
    );
    // The final statusOut("|OK;100;100") is recorded as the last progress event.
    assert_eq!(
        build.log.status.last().unwrap(),
        &modtool_anno::cache::StatusUpdate {
            owner: String::new(),
            message: "OK".to_owned(),
            current: 100,
            total: 100,
        }
    );

    // build() is pure: no cache, collection or menu files exist yet.
    assert!(!root.join("Temp/inputs.cache").exists());
    assert!(!root.join("bin/collection.xml").exists());
    assert!(
        !root
            .join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
            .exists()
    );

    // write() creates the original file names and contents. The text cache
    // uses the `$G_LANG_NAMES` casing observed in the original run.
    let report = build.write().expect("write");
    assert_eq!(report.cache_files.len(), 11);
    assert!(
        report.cache_files[0].ends_with("texts_English.cache"),
        "{:?}",
        report.cache_files[0]
    );
    for name in editor_cache_file_names("english") {
        assert!(root.join("Temp").join(&name).is_file(), "missing {name}");
    }
    let read_text = |name: &str| fs::read_to_string(root.join("Temp").join(name)).unwrap();
    assert_eq!(
        read_text("inputs.cache"),
        "100->20;2;30\r\nFactory One braucht Input One; Coal & Coke; Product B\r\n101->20\r\nFactory Two braucht Input One\r\n109->20;30;40\r\nFarm One braucht Input One; Product B; Product C\r\n"
    );
    assert_eq!(
        read_text("outputs.cache"),
        "40->100;101\r\nProduct C wird produziert von Factory One; Factory Two\r\n30->109\r\nProduct B wird produziert von Farm One\r\n"
    );
    assert_eq!(
        read_text("texts_English.cache"),
        "105->Product B\r\n2->Coal & Coke\r\n10->Description Ten\r\n11->Included Text\r\n30->Product B\r\n100->Factory One\r\n101->Factory Two\r\n106->Item One\r\n109->Farm One\r\n110934->Hardcoded Keep\r\n"
    );
    assert_eq!(
        read_text("texts_original.cache"),
        "2->Coal & Coke\r\n10->Description Ten\r\n11->Included Text\r\n30->Product B\r\n100->Factory One\r\n101->Factory Two\r\n106->Item One\r\n109->Farm One\r\n110934->Hardcoded Keep\r\n"
    );
    assert_eq!(read_text("rarity.cache"), "106->Rare\r\n");
    assert_eq!(read_text("models.cache"), "106->Item One\r\n");
    assert_eq!(
        read_text("modelsCFG.cache"),
        "106->data/models/item_one.cfg\r\n"
    );
    assert_eq!(
        read_text("regions.cache"),
        "100->Moderate\r\n105->Moderate\r\n108->Arctic\r\n"
    );
    assert_eq!(fs::read(root.join("Temp/skins.cache")).unwrap(), b"");
    let icons_bytes = fs::read(root.join("Temp/icons.cache")).unwrap();
    assert!(
        !icons_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "UTF-8 without BOM"
    );
    assert!(icons_bytes.ends_with(b"\r\n"));
    assert_eq!(
        read_text("guids.cache"),
        "100\r\n101\r\n102\r\n103\r\n104\r\n105\r\n106\r\n107\r\n108\r\n109\r\n112\r\n113\r\n"
    );
    assert!(root.join("bin/collection.xml").is_file());
    assert!(
        root.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
            .is_file()
    );
}

#[test]
fn editor_cache_file_names_match_original_lang_names_casing() {
    let fixed = [
        "texts_original.cache",
        "regions.cache",
        "skins.cache",
        "icons.cache",
        "guids.cache",
        "inputs.cache",
        "outputs.cache",
        "rarity.cache",
        "models.cache",
        "modelsCFG.cache",
    ];
    // Original `$G_LANG_NAMES` (AutoIt 38952) order and casing. The builder
    // receives the lower-case game-language name; the output text cache uses
    // the `$G_LANG_NAMES` spelling, like `CreateCache.exe German ...` did.
    for (lower, canonical) in [
        ("english", "English"),
        ("german", "German"),
        ("french", "French"),
        ("italian", "Italian"),
        ("chinese", "Chinese"),
        ("japanese", "Japanese"),
        ("korean", "Korean"),
        ("polish", "Polish"),
        ("russian", "Russian"),
        ("spanish", "Spanish"),
        ("taiwanese", "Taiwanese"),
    ] {
        let names = editor_cache_file_names(lower);
        assert_eq!(names.len(), 11);
        assert_eq!(names[0], format!("texts_{canonical}.cache"));
        assert_eq!(&names[1..], &fixed);
        // Capitalized (the original CLI argument) and upper-case inputs map
        // to the same canonical name.
        assert_eq!(editor_cache_file_names(canonical), names);
        assert_eq!(editor_cache_file_names(&canonical.to_uppercase()), names);
        assert_eq!(cache_language_name(lower), canonical);
    }
    // Evidence: the observed German run wrote `Temp/texts_German.cache`
    // (483,558 B); an English cache pass writes `Temp/texts_English.cache`.
    assert_eq!(editor_cache_file_names("german")[0], "texts_German.cache");
    assert_eq!(editor_cache_file_names("english")[0], "texts_English.cache");
    assert_eq!(CACHE_LANGUAGE_NAMES.len(), 11);
    // Unknown retail extras pass through verbatim like C# `g_lang = args[0]`.
    assert_eq!(
        editor_cache_file_names("brazilian")[0],
        "texts_brazilian.cache"
    );
    assert_eq!(
        editor_cache_file_names("Portuguese")[0],
        "texts_Portuguese.cache"
    );
    assert_eq!(cache_language_name(" brazilian "), "brazilian");
}

#[test]
fn german_full_build_writes_capitalized_texts_cache_and_collection_only_writes_no_caches() {
    let fixture = setup_base_fixture();
    let root = fixture.path();
    fs::rename(
        root.join("source_xml/texts_english.xml"),
        root.join("source_xml/texts_german.xml"),
    )
    .unwrap();
    let build = CacheBuilder::new(CacheLayout::from_app_root(root))
        .language("german")
        .build()
        .expect("german full build");
    let report = build.write().expect("write german caches");
    assert_eq!(report.cache_files.len(), 11);
    assert!(
        report.cache_files[0].ends_with("texts_German.cache"),
        "{:?}",
        report.cache_files[0]
    );
    // Check the actual on-disk spelling, not `Path::exists` (NTFS is
    // case-insensitive and would hide a wrong casing on Windows).
    let mut temp_names: Vec<String> = fs::read_dir(root.join("Temp"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    temp_names.sort();
    let mut expected_names = editor_cache_file_names("german");
    expected_names.sort();
    assert_eq!(temp_names, expected_names);
    assert!(temp_names.iter().any(|name| name == "texts_German.cache"));
    assert!(
        !temp_names
            .iter()
            .any(|name| name == "texts_german.cache" || name == "texts_english.cache")
    );
    // collection.xml and the build menu keep the observed original names.
    assert!(root.join("bin/collection.xml").is_file());
    let menu_names: Vec<String> = fs::read_dir(root.join("EditorFiles/_lGlobalBuildMenu/org"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(menu_names, vec!["000000 BuildMenus.xml".to_owned()]);

    // CollectionOnly (`-c`) exits before saveCache in the original: it writes
    // collection.xml and the build menu only, never any Temp cache file.
    let temp = tempfile::tempdir().unwrap();
    let root2 = temp.path();
    create_app_tree(root2);
    write_asset(
        root2,
        "900 [Menu].xml",
        "900",
        r#"<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>900</GUID><Name>Menu</Name></Standard></Values></Asset>"#,
    );
    let build = CacheBuilder::new(CacheLayout::from_app_root(root2))
        .language("german")
        .mode(CacheMode::CollectionOnly)
        .build()
        .expect("collection-only build");
    let report = build.write().expect("write collection only");
    assert!(report.cache_files.is_empty());
    assert_eq!(
        report.collection.as_deref(),
        Some(root2.join("bin/collection.xml").as_path())
    );
    assert_eq!(
        report.menus.as_deref(),
        Some(
            root2
                .join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
                .as_path()
        )
    );
    assert!(root2.join("bin/collection.xml").is_file());
    assert!(
        root2
            .join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
            .is_file()
    );
    assert_eq!(fs::read_dir(root2.join("Temp")).unwrap().count(), 0);
}

#[test]
fn ordered_pairs_uses_exact_token_dedupe_and_supports_removal() {
    let mut inputs = OrderedPairs::new();
    inputs.add_piece("building", "20");
    inputs.add_piece("building", "2");
    // The C# substring check would have dropped "2" because "20" contains it.
    assert_eq!(inputs.get("building"), Some("20;2"));
    inputs.add_piece("building", "20");
    assert_eq!(inputs.get("building"), Some("20;2"));
    inputs.add_piece("building", "30");
    assert_eq!(inputs.get("building"), Some("20;2;30"));
    inputs.add_piece("other", "10");
    assert_eq!(inputs.entries().len(), 2);
    assert_eq!(inputs.remove("other"), Some("10".to_owned()));
    assert_eq!(inputs.get("other"), None);
    assert_eq!(
        inputs.entries(),
        &[("building".to_owned(), "20;2;30".to_owned())]
    );

    let mut outputs = OrderedPairs::new();
    outputs.add_piece("product", "101");
    outputs.add_piece("product", "10");
    outputs.add_piece("product", "101");
    outputs.add_piece("product", "103");
    assert_eq!(outputs.get("product"), Some("101;10;103"));
    // Removing one token keeps the other producers and the key.
    outputs.remove_value_token("101");
    assert_eq!(outputs.get("product"), Some("10;103"));
    outputs.remove_value_token("103");
    assert_eq!(outputs.get("product"), Some("10"));
    // The last token removal drops the now-empty entry.
    outputs.remove_value_token("10");
    assert!(!outputs.contains_key("product"));
    assert!(outputs.is_empty());
}

// ---------------------------------------------------------------------------
// Synthetic: mod scanning, language, modtool tag and generated files
// ---------------------------------------------------------------------------

const MOD_GAME_TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>20</GUID><Text>Description Twenty</Text></Text>
  <Text><GUID>30</GUID><Text>Product B</Text></Text>
  <Text><GUID>40</GUID><Text>Product C</Text></Text>
  <Text><GUID>200</GUID><Text>Existing Factory</Text></Text>
  <Text><GUID>400</GUID><Text>Original Four Hundred</Text></Text>
  <Text><GUID>600</GUID><Text>Original Public</Text></Text>
</Texts></TextExport>"#;

fn write_mod_asset(root: &Path, mod_folder: &str, asset_xml: &str) {
    write_str(
        root,
        &format!("{mod_folder}/data/config/export/main/asset/assets.xml"),
        &format!(
            "<ModOps><ModOp GUID=\"0\" Type=\"Replace\" Path=\"/\">{asset_xml}</ModOp></ModOps>"
        ),
    );
}

fn setup_mods_fixture() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    write_base_res(
        root,
        "900\n",
        "FactoryBuilding7\nGuildhouseItem\nPublicServiceBuilding\nTradeShip\nProduct\n",
    );
    write_str(root, "source_xml/texts_english.xml", MOD_GAME_TEXTS);
    write_str(root, "bin/include_texts.txt", "");
    write_asset(
        root,
        "200 [Existing].xml",
        "200",
        r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard><GUID>200</GUID><Name>Existing Factory</Name><IconFilename>data/ui/existing.png</IconFilename><InfoDescription>20</InfoDescription><ID>ExistingFactoryID</ID></Standard>
    <FactoryBase>
      <FactoryInputs><Item><Product>20</Product></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>"#,
    );

    // Scanned from ../Temp.
    write_mod_asset(
        root,
        "Temp/temp_mod",
        r#"<Asset>
  <Template>Product</Template>
  <Values><Standard><GUID>500</GUID><Name>Temp Product</Name><IconFilename>data/ui/temp.png</IconFilename><ID>TempProductID</ID></Standard></Values>
</Asset>"#,
    );
    write_str(
        root,
        "Temp/temp_mod/modinfo.json",
        r#"{"CreatorName": "Temp Author"}"#,
    );

    // new_mods: non-ModTool mod with language and a region.
    write_mod_asset(
        root,
        "new_mods/anno_like_mod",
        r#"<Asset>
  <Template>PublicServiceBuilding</Template>
  <Values>
    <Standard><GUID>600</GUID><Name>Public From Mod</Name><IconFilename>data/ui/public.png</IconFilename></Standard>
    <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
  </Values>
</Asset>"#,
    );
    write_str(
        root,
        "new_mods/anno_like_mod/modinfo.json",
        r#"{"CreatorName": "Carol"}"#,
    );
    write_str(
        root,
        "new_mods/anno_like_mod/data/config/gui/texts_english.xml",
        r#"<ModOps><ModOp><Text><GUID>600</GUID><Text>Anno Public Mod</Text></Text></ModOp></ModOps>"#,
    );

    // new_mods: malformed assets.xml -> skipped.
    write_str(
        root,
        "new_mods/bad_assets_mod/data/config/export/main/asset/assets.xml",
        "<ModOps><ModOp><Asset>",
    );

    // new_mods: valid assets, malformed language file -> has_language = false.
    write_mod_asset(
        root,
        "new_mods/bad_texts_mod",
        r#"<Asset>
  <Template>TradeShip</Template>
  <Values><Standard><GUID>701</GUID><Name>Bad Texts Ship</Name><ID>BadTextsShipID</ID></Standard></Values>
</Asset>"#,
    );
    write_str(
        root,
        "new_mods/bad_texts_mod/data/config/gui/texts_english.xml",
        "<ModOps><ModOp><Text>",
    );

    // new_mods: empty folder -> skipped.
    fs::create_dir_all(root.join("new_mods/empty_mod")).unwrap();

    // new_mods: ModTool mod with comment author override (containing a colon),
    // modtool.desc and generated _tAll + _iItemsMODs files. The comments around
    // the Asset verify that generated ModOps keep the original child order.
    write_str(
        root,
        "new_mods/modtool_mod/data/config/export/main/asset/assets.xml",
        r#"<ModOps><ModOp GUID="400" Type="Replace" Path="/"><!-- pre-asset --><Asset>
  <Template>GuildhouseItem</Template>
  <Values>
    <Standard><GUID>400</GUID><Name>Mod Item</Name><ID>ModItemID</ID></Standard>
    <Item><Rarity>Legendary</Rarity></Item>
  </Values>
  <!-- Author: Bob: The Builder -->
</Asset><!-- post-asset --></ModOp></ModOps>"#,
    );
    write_str(
        root,
        "new_mods/modtool_mod/modinfo.json",
        r#"{"CreatorName": "Alice"}"#,
    );
    write_str(
        root,
        "new_mods/modtool_mod/modtool.tag",
        "[ModTool]\nItem\n",
    );
    write_str(
        root,
        "new_mods/modtool_mod/modtool.desc",
        "A ModTool item mod\n",
    );
    write_str(
        root,
        "new_mods/modtool_mod/data/config/gui/texts_english.xml",
        r#"<ModOps><ModOp><Text><GUID>400</GUID><Text>Mod Item&lt;br/&gt; Name</Text></Text></ModOp></ModOps>"#,
    );
    write_str(
        root,
        "new_mods/modtool_mod/data/modgraphics/overlay.txt",
        "overlay",
    );

    // new_mods: no modinfo -> author "unknown".
    write_mod_asset(
        root,
        "new_mods/no_modinfo",
        r#"<Asset>
  <Template>Product</Template>
  <Values><Standard><GUID>702</GUID><Name>No Info Product</Name><ID>NoInfoProductID</ID></Standard></Values>
</Asset>"#,
    );

    // new_mods: plain mod without language file.
    write_mod_asset(
        root,
        "new_mods/plain_mod",
        r#"<Asset>
  <Template>Product</Template>
  <Values><Standard><GUID>700</GUID><Name>Plain Product</Name><ID>PlainProductID</ID></Standard></Values>
</Asset>"#,
    );
    write_str(
        root,
        "new_mods/plain_mod/modinfo.json",
        r#"{"CreatorName": "Dave"}"#,
    );

    // new_mods: hidden and disabled folders are ignored by addExternalMods.
    write_str(root, "new_mods/.hidden/marker.txt", "hidden");
    write_str(root, "new_mods/-disabled/marker.txt", "disabled");

    // <Anno>/mods: ModTool factory mod.
    write_mod_asset(
        root,
        "anno/mods/anno_mod",
        r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard><GUID>800</GUID><Name>Anno Factory</Name><IconFilename>data/ui/anno_factory.png</IconFilename><ID>AnnoFactoryID</ID></Standard>
    <FactoryBase>
      <FactoryInputs><Item><Product>20</Product></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>"#,
    );
    write_str(
        root,
        "anno/mods/anno_mod/modinfo.json",
        r#"{"CreatorName": "Frank"}"#,
    );
    write_str(
        root,
        "anno/mods/anno_mod/modtool.tag",
        "[ModTool]\nFactory\n",
    );
    write_str(
        root,
        "anno/mods/anno_mod/data/config/gui/texts_english.xml",
        r#"<ModOps><ModOp><Text><GUID>800</GUID><Text>Anno Factory</Text></Text></ModOp></ModOps>"#,
    );
    write_str(root, "anno/mods/anno_mod/data/modgraphics/anno.txt", "anno");

    // <Anno>/mods: non-ModTool mod, not part of collection.xml.
    write_mod_asset(
        root,
        "anno/mods/disabled_mod",
        r#"<Asset>
  <Template>Product</Template>
  <Values><Standard><GUID>801</GUID><Name>Anno Product</Name><ID>AnnoProductID</ID></Standard></Values>
</Asset>"#,
    );
    write_str(
        root,
        "anno/mods/disabled_mod/modinfo.json",
        r#"{"CreatorName": "Grace"}"#,
    );

    temp
}

#[test]
fn full_build_scans_mods_and_emits_modtool_files() {
    let fixture = setup_mods_fixture();
    let root = fixture.path();
    let layout = CacheLayout::from_app_root(root).with_anno_dir(root.join("anno"));
    let build = CacheBuilder::new(layout.clone())
        .language("english")
        .build()
        .expect("full build with mods");
    let cache = &build.cache;

    // Mods scanned and integrated (bad_assets_mod and empty_mod are skipped).
    let names: Vec<&str> = build.log.mods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "temp_mod",
            "anno_like_mod",
            "bad_texts_mod",
            "modtool_mod",
            "no_modinfo",
            "plain_mod",
            "anno_mod",
            "disabled_mod",
        ]
    );
    let mods: std::collections::HashMap<&str, &modtool_anno::cache::ModScan> = build
        .log
        .mods
        .iter()
        .map(|scan| (scan.name.as_str(), scan))
        .collect();
    assert_eq!(mods["temp_mod"].author, "Temp Author");
    assert!(!mods["temp_mod"].has_language);
    assert_eq!(mods["anno_like_mod"].author, "Carol");
    assert!(mods["anno_like_mod"].has_language);
    assert_eq!(mods["anno_like_mod"].language_entries, 1);
    assert_eq!(mods["bad_texts_mod"].author, "unknown");
    assert!(!mods["bad_texts_mod"].has_language);
    // this_author comes from modinfo.Json; the <!-- Author: Bob --> comment
    // only overrides the author written into the generated ModOp file.
    assert_eq!(mods["modtool_mod"].author, "Alice");
    assert!(mods["modtool_mod"].is_modtool);
    assert_eq!(
        mods["modtool_mod"].modtool_desc.as_deref(),
        Some("A ModTool item mod")
    );
    assert_eq!(mods["modtool_mod"].generated_files, 1);
    assert_eq!(mods["modtool_mod"].graphics_dirs, ["modgraphics"]);
    assert_eq!(mods["no_modinfo"].author, "unknown");
    assert_eq!(mods["plain_mod"].author, "Dave");
    assert!(!mods["plain_mod"].has_language);
    assert_eq!(mods["anno_mod"].author, "Frank");
    assert!(mods["anno_mod"].has_language);
    assert_eq!(mods["anno_mod"].generated_files, 1);
    assert_eq!(mods["disabled_mod"].author, "Grace");
    assert!(!mods["disabled_mod"].is_modtool);

    // Diagnostics for the skipped folders and the malformed language file.
    assert!(
        build
            .log
            .diagnostics
            .iter()
            .any(|d| d.code == "mod_assets_unreadable" && d.message.contains("bad_assets_mod"))
    );
    assert!(
        build
            .log
            .diagnostics
            .iter()
            .any(|d| d.code == "mod_without_assets" && d.message.contains("empty_mod"))
    );
    assert!(
        build
            .log
            .diagnostics
            .iter()
            .any(|d| d.code == "mod_texts_unreadable" && d.message.contains("bad_texts_mod"))
    );

    // Cache ordering: internal asset first, then Temp, new_mods, anno/mods.
    assert_eq!(
        cache.guids_cache,
        [
            "200", "500", "600", "701", "400", "702", "700", "800", "801"
        ]
    );
    let root_prefix = icon_prefix(root);
    assert_eq!(
        cache.icon_cache[0],
        format!("200->{root_prefix}\\modgraphics\\data\\ui\\existing.png")
    );
    assert_eq!(
        cache.icon_cache[1],
        format!("500->{root_prefix}\\modgraphics\\data\\ui\\temp.png")
    );
    assert_eq!(
        cache.icon_cache[3],
        format!("701->{root_prefix}\\res\\noicon.png")
    );
    assert_eq!(
        cache.icon_cache[8],
        format!("801->{root_prefix}\\res\\noicon.png")
    );

    // Inputs/outputs merge across internal and mod assets.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            ("200".to_owned(), "20".to_owned()),
            ("800".to_owned(), "20".to_owned()),
        ]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[("40".to_owned(), "200;800".to_owned())]
    );
    assert_eq!(
        cache.in_cache,
        [
            "200->20",
            "Existing Factory braucht Description Twenty",
            "800->20",
            "Anno Factory braucht Description Twenty",
        ]
    );
    assert_eq!(
        cache.out_cache,
        [
            "40->200;800",
            "Product C wird produziert von Existing Factory; Anno Factory",
        ]
    );

    // Language: mod texts come first, game texts are filtered with the
    // collection whitelist (20 via InfoDescription; 200/400 via GUIDs). The
    // original text for 400 is kept in texts_original.cache but does not
    // duplicate the mod override in texts_<lang>.cache.
    assert_eq!(
        cache.text_original_cache,
        [
            "20->Description Twenty",
            "200->Existing Factory",
            "400->Original Four Hundred",
        ]
    );
    assert_eq!(
        cache.text_cache,
        [
            "600->Anno Public Mod",
            "400->Mod Item Name",
            "800->Anno Factory",
            "20->Description Twenty",
            "200->Existing Factory",
        ]
    );
    assert_eq!(cache.rarity, ["400->Legendary"]);
    assert_eq!(cache.regions_cache, ["600->Arctic"]);
    assert!(cache.models_cache.is_empty());
    let clean = build.clean.as_ref().expect("cleanLanguage report");
    assert_eq!(clean.kept_texts, 3);
    assert_eq!(clean.dropped_texts, 3);
    assert_eq!(clean.whitelist_entries, 51);

    // Generated ModTool files (one item, one factory).
    let generated: Vec<&modtool_anno::cache::GeneratedModFile> =
        build.log.generated_mod_files.iter().collect();
    assert_eq!(generated.len(), 2);
    assert_eq!(generated[0].filename, "400 [Mod Item Name_MOD].xml");
    assert_eq!(generated[0].mod_folder.as_deref(), Some("_iItemsMODs"));
    assert_eq!(generated[0].author, "Bob: The Builder");
    assert_eq!(generated[0].guid, "400");
    assert_eq!(generated[0].template, "GuildhouseItem");
    assert_eq!(generated[1].filename, "800 [Anno Factory_MOD].xml");
    assert_eq!(generated[1].mod_folder.as_deref(), Some("_tFactoriesMODs"));
    assert_eq!(generated[1].author, "Frank");

    // The generated XML carries the author and keeps the original asset.
    let generated_doc = Document::parse(&generated[0].xml).unwrap();
    let generated_root = generated_doc.root_element().unwrap();
    let generated_asset = generated_doc
        .descendants_named(generated_root, "Asset")
        .next()
        .unwrap();
    assert_eq!(
        generated_doc
            .find_path(generated_asset, &["Values", "Standard", "GUID"])
            .map(|n| generated_doc.text_content(n).unwrap().into_owned()),
        Some("400".to_owned())
    );
    assert_eq!(
        generated_doc
            .find_path(generated_asset, &["ModTool", "ModToolAuthor"])
            .map(|n| generated_doc.text_content(n).unwrap().into_owned()),
        Some("Bob: The Builder".to_owned())
    );
    let comments: Vec<String> = generated_doc
        .descendants(generated_root)
        .filter(|&node| generated_doc.node_kind(node) == Some(NodeKind::Comment))
        .filter_map(|node| generated_doc.comment(node).map(str::to_owned))
        .collect();
    assert!(
        comments
            .iter()
            .any(|comment| comment.contains("Author: Bob: The Builder"))
    );
    let pre_comment = generated[0].xml.find("<!-- pre-asset -->").unwrap();
    let asset_position = generated[0].xml.find("<Asset>").unwrap();
    let post_comment = generated[0].xml.find("<!-- post-asset -->").unwrap();
    assert!(
        pre_comment < asset_position && asset_position < post_comment,
        "generated ModOp must preserve the original child order"
    );

    // collection.xml merges the internal file plus the generated mod files.
    let collection = build.collection.as_ref().unwrap();
    assert_eq!(collection.modop_count, 3);
    assert_eq!(collection.menu_modop_count, 0);
    let family = build.family_ids.as_ref().unwrap();
    assert_eq!(family.factory, ["ExistingFactoryID", "AnnoFactoryID"]);
    assert_eq!(family.item, ["ModItemID"]);
    assert_eq!(family.product, Vec::<String>::new());

    // The build is pure: no generated file, collection, cache or copy exists.
    assert!(
        !root
            .join("EditorFiles/_tAll/400 [Mod Item Name_MOD].xml")
            .exists()
    );
    assert!(
        !root
            .join("EditorFiles/_iItemsMODs/400 [Mod Item Name_MOD].xml")
            .exists()
    );
    assert!(!root.join("bin/collection.xml").exists());
    assert!(!root.join("Temp/guids.cache").exists());
    assert!(!root.join("modgraphics/data").exists());

    // write(): files, caches, collection, menu and graphics copies.
    let report = build.write().expect("write");
    assert_eq!(report.mod_files.len(), 4);
    assert_eq!(report.copied_files, 2);
    assert!(
        root.join("EditorFiles/_tAll/400 [Mod Item Name_MOD].xml")
            .is_file()
    );
    assert!(
        root.join("EditorFiles/_iItemsMODs/400 [Mod Item Name_MOD].xml")
            .is_file()
    );
    assert!(
        root.join("EditorFiles/_tAll/800 [Anno Factory_MOD].xml")
            .is_file()
    );
    assert!(
        root.join("EditorFiles/_tFactoriesMODs/800 [Anno Factory_MOD].xml")
            .is_file()
    );
    assert!(
        root.join("modgraphics/data/modgraphics/overlay.txt")
            .is_file()
    );
    assert!(root.join("modgraphics/data/modgraphics/anno.txt").is_file());
    assert!(root.join("bin/collection.xml").is_file());
    assert!(
        root.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
            .is_file()
    );
    let written = fs::read_to_string(root.join("Temp/guids.cache")).unwrap();
    assert_eq!(
        written,
        "200\r\n500\r\n600\r\n701\r\n400\r\n702\r\n700\r\n800\r\n801\r\n"
    );
    let collection_written = fs::read_to_string(root.join("bin/collection.xml")).unwrap();
    let collection_doc = Document::parse(&collection_written).unwrap();
    let collection_root = collection_doc.root_element().unwrap();
    assert_eq!(
        collection_doc
            .children_named(collection_root, "ModOp")
            .count(),
        3
    );
}

// ---------------------------------------------------------------------------
// Synthetic: -c / -m modes and append behaviour
// ---------------------------------------------------------------------------

#[test]
fn collection_only_mode_needs_no_resources_and_writes_only_modops() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    // No res/ files and no source_xml/texts_english.xml: -c exits before
    // initTemplates() and never reads the language.
    fs::remove_dir(root.join("res")).unwrap();
    write_asset(
        root,
        "900 [Menu].xml",
        "900",
        r#"<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>900</GUID><Name>Menu</Name></Standard></Values></Asset>"#,
    );
    write_asset(
        root,
        "901 [Product].xml",
        "901",
        r#"<Asset><Template>Product</Template><Values><Standard><GUID>901</GUID><Name>Product</Name></Standard></Values></Asset>"#,
    );
    // One file with two ModOps: both must be merged, and the menu
    // classification is per ModOp (the C# imported only the first one).
    write_str(
        root,
        "EditorFiles/_tAll/902 [Double].xml",
        r#"<ModOps>
  <ModOp GUID="902" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>902</GUID><Name>Second Product</Name></Standard></Values></Asset></ModOp>
  <ModOp GUID="903" Type="Replace" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>903</GUID><Name>Second Menu</Name></Standard></Values></Asset></ModOp>
</ModOps>"#,
    );
    let layout = CacheLayout::from_app_root(root);
    let build = CacheBuilder::new(layout)
        .mode(CacheMode::CollectionOnly)
        .build()
        .expect("collection-only build");
    assert_eq!(build.mode, CacheMode::CollectionOnly);
    assert_eq!(build.collection.as_ref().unwrap().modop_count, 4);
    assert_eq!(build.collection.as_ref().unwrap().menu_modop_count, 2);
    assert!(build.family_ids.is_none());
    assert!(build.cache.guids_cache.is_empty());
    assert!(build.clean.is_none());
    assert!(
        build.log.status.is_empty(),
        "-c uses CreateCollection(verbose=false)"
    );

    // write() for collection-only writes collection.xml + the menu only.
    let report = build.write().expect("write collection only");
    assert!(report.cache_files.is_empty());
    assert!(root.join("bin/collection.xml").is_file());
    assert!(
        root.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml")
            .is_file()
    );
    assert!(!root.join("Temp/inputs.cache").exists());
    let menu_doc = Document::parse(
        &fs::read_to_string(root.join("EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml"))
            .unwrap(),
    )
    .unwrap();
    let menu_root = menu_doc.root_element().unwrap();
    assert_eq!(menu_doc.children_named(menu_root, "ModOp").count(), 2);
    let collection_doc =
        Document::parse(&fs::read_to_string(root.join("bin/collection.xml")).unwrap()).unwrap();
    let collection_root = collection_doc.root_element().unwrap();
    assert_eq!(
        collection_doc
            .children_named(collection_root, "ModOp")
            .count(),
        4
    );
}

#[test]
fn mods_only_mode_appends_cache_files_and_rebuilds_collection() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    write_base_res(root, "900\n", "");
    write_asset(
        root,
        "200 [Existing].xml",
        "200",
        r#"<Asset>
  <Template>FactoryBuilding7</Template>
  <Values><Standard><GUID>200</GUID><Name>Existing Factory</Name><IconFilename>data/ui/existing.png</IconFilename><ID>ExistingFactoryID</ID></Standard></Values>
</Asset>"#,
    );
    // Pre-existing cache files that saveCache(1) appends to.
    write_str(root, "Temp/texts_English.cache", "existing->kept\r\n");
    write_str(root, "Temp/guids.cache", "oldguid\r\n");

    let source = tempfile::tempdir().unwrap();
    write_str(
        source.path(),
        "staging_mod/modtool.tag",
        "[ModTool]\nProduct\n",
    );
    write_str(
        source.path(),
        "staging_mod/modinfo.json",
        r#"{"CreatorName": "Zed"}"#,
    );
    write_str(
        source.path(),
        "staging_mod/data/config/export/main/asset/assets.xml",
        r#"<ModOps><ModOp GUID="300" Type="Replace" Path="/"><Asset>
  <Template>Product</Template>
  <Values><Standard><GUID>300</GUID><Name>Staged Product</Name><IconFilename>data/ui/staged.png</IconFilename><ID>StagedProductID</ID></Standard></Values>
</Asset></ModOp></ModOps>"#,
    );
    write_str(
        source.path(),
        "staging_mod/data/modgraphics/staged.txt",
        "staged",
    );

    let layout = CacheLayout::from_app_root(root);
    let build = CacheBuilder::new(layout)
        .language("english")
        .mode(CacheMode::ModsOnly {
            mods_dir: source.path().to_path_buf(),
        })
        .build()
        .expect("mods-only build");
    assert!(matches!(build.mode, CacheMode::ModsOnly { .. }));
    // No integrateAnnoLang / cleanLanguage in this mode.
    assert!(build.cache.text_original_cache.is_empty());
    assert_eq!(build.cache.guids_cache, ["300"]);
    assert_eq!(
        build.cache.icon_cache[0],
        format!(
            "300->{}\\modgraphics\\data\\ui\\staged.png",
            icon_prefix(root)
        )
    );
    // Display name falls back to the GUID because globalLang is empty.
    assert_eq!(build.log.generated_mod_files.len(), 1);
    assert_eq!(
        build.log.generated_mod_files[0].filename,
        "300 [300_MOD].xml"
    );
    assert_eq!(
        build.log.generated_mod_files[0].mod_folder.as_deref(),
        Some("_pProductsMODs")
    );
    assert_eq!(build.collection.as_ref().unwrap().modop_count, 2);
    assert!(build.clean.is_none());
    assert_eq!(
        build.family_ids.as_ref().unwrap().product,
        ["StagedProductID"]
    );
    assert_eq!(
        build.family_ids.as_ref().unwrap().factory,
        ["ExistingFactoryID"]
    );

    // Pure build: caches and generated files untouched until write().
    assert_eq!(
        fs::read_to_string(root.join("Temp/texts_English.cache")).unwrap(),
        "existing->kept\r\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("Temp/guids.cache")).unwrap(),
        "oldguid\r\n"
    );
    assert!(!root.join("EditorFiles/_tAll/300 [300_MOD].xml").exists());

    // write() appends the cache delta and writes the collection + generated file.
    let report = build.write().expect("write mods only");
    assert!(
        report
            .cache_files
            .iter()
            .any(|path| path.ends_with("icons.cache"))
    );
    assert_eq!(
        fs::read_to_string(root.join("Temp/guids.cache")).unwrap(),
        "oldguid\r\n300\r\n"
    );
    // No text delta in this mode: the pre-existing file is unchanged.
    assert_eq!(
        fs::read_to_string(root.join("Temp/texts_English.cache")).unwrap(),
        "existing->kept\r\n"
    );
    let icons = fs::read_to_string(root.join("Temp/icons.cache")).unwrap();
    assert_eq!(
        icons,
        format!(
            "300->{}\\modgraphics\\data\\ui\\staged.png\r\n",
            icon_prefix(root)
        )
    );
    // Empty deltas still create the file (AppendAllLines semantics).
    assert_eq!(fs::read(root.join("Temp/inputs.cache")).unwrap(), b"");
    assert!(root.join("EditorFiles/_tAll/300 [300_MOD].xml").is_file());
    assert!(
        root.join("EditorFiles/_pProductsMODs/300 [300_MOD].xml")
            .is_file()
    );
    assert!(
        root.join("modgraphics/data/modgraphics/staged.txt")
            .is_file()
    );
    assert!(root.join("bin/collection.xml").is_file());
}

#[test]
fn extreme_write_options_can_disable_generated_outputs() {
    let fixture = setup_mods_fixture();
    let root = fixture.path();
    let layout = CacheLayout::from_app_root(root).with_anno_dir(root.join("anno"));
    let build = CacheBuilder::new(layout)
        .language("english")
        .build()
        .expect("full build with mods");
    let report = build
        .write_with(&WriteOptions {
            cache_files: false,
            append_cache_files: false,
            collection: false,
            menus: false,
            mod_files: false,
            mod_graphics: false,
            force_model_copy: None,
        })
        .expect("empty write");
    assert!(report.cache_files.is_empty());
    assert!(report.mod_files.is_empty());
    assert!(report.collection.is_none());
    assert!(report.menus.is_none());
    assert!(!root.join("Temp/guids.cache").exists());
    assert!(
        !root
            .join("EditorFiles/_tAll/400 [Mod Item Name_MOD].xml")
            .exists()
    );
    assert!(!root.join("bin/collection.xml").exists());
}

#[test]
fn invalid_language_and_missing_required_inputs_are_structured_errors() {
    let fixture = setup_base_fixture();
    let root = fixture.path();
    let layout = CacheLayout::from_app_root(root);
    let error = CacheBuilder::new(layout.clone())
        .language("../evil")
        .build()
        .unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::UnsafePath(_)
    ));

    // Missing _tAll is a structured error for the _tAll-based modes.
    fs::rename(
        root.join("EditorFiles/_tAll"),
        root.join("EditorFiles/_tAll_moved"),
    )
    .unwrap();
    let error = CacheBuilder::new(layout.clone()).build().unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::MissingInput(_)
    ));
    let error = CacheBuilder::new(layout.clone())
        .mode(CacheMode::CollectionOnly)
        .build()
        .unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::MissingInput(_)
    ));
}

// ---------------------------------------------------------------------------
// Synthetic: raw assets/templates/properties pipeline (AssetSplit -m -f)
// ---------------------------------------------------------------------------

const RAW_ASSETS: &str = r#"<Assets>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard><GUID>1001</GUID><Name>Raw Product</Name><ID>RawProductID</ID><IconFilename>data/ui/raw_product.png</IconFilename></Standard>
      <Product>
        <ProductCategory>10</ProductCategory>
        <ProductionRegions><Item>Moderate</Item><Item>Colony01</Item></ProductionRegions>
      </Product>
    </Values>
  </Asset>
  <Asset>
    <Template>FactoryBuilding7</Template>
    <Values>
      <Standard><GUID>1002</GUID><Name>Raw Factory</Name><ID>RawFactoryID</ID><IconFilename>data/ui/raw_factory.png</IconFilename></Standard>
      <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <FactoryBase>
        <FactoryInputs><Item><Product>1001</Product></Item></FactoryInputs>
        <FactoryOutputs><Item><Product>1001</Product></Item></FactoryOutputs>
      </FactoryBase>
    </Values>
  </Asset>
  <Asset>
    <Template>GuildhouseItem</Template>
    <Values>
      <Standard><GUID>1003</GUID><Name>Raw Item</Name><ID>RawItemID</ID></Standard>
    </Values>
  </Asset>
  <Asset>
    <BaseAssetGUID>1003</BaseAssetGUID>
    <Template>QuestItem</Template>
    <Values>
      <Standard><GUID>1004</GUID><Name>Raw Quest Item</Name><ID>RawQuestID</ID></Standard>
    </Values>
  </Asset>
  <Asset>
    <Template>RareTemplate</Template>
    <Values><Standard><GUID>1005</GUID><Name>Not Selected</Name></Standard></Values>
  </Asset>
  <Asset>
    <BaseAssetGUID>1002</BaseAssetGUID>
    <Template>FactoryBuilding7</Template>
    <Values>
      <Standard><GUID>1006</GUID><Name>Raw Derived Factory</Name></Standard>
      <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
    </Values>
  </Asset>
</Assets>"#;

const RAW_TEMPLATES: &str = r#"<Templates>
  <Template><Name>Product</Name><Properties><Standard/><Product/></Properties></Template>
  <Template><Name>FactoryBuilding7</Name><Properties><Standard/><Building><BuildingType>Factory</BuildingType></Building><FactoryBase/></Properties></Template>
  <Template><Name>GuildhouseItem</Name><Properties><Item><Allocation>GuildHouse</Allocation></Item></Properties></Template>
  <Template><Name>QuestItem</Name><Properties><Item><Rarity>Quest</Rarity></Item></Properties></Template>
</Templates>"#;

const RAW_PROPERTIES: &str = r#"<Properties><Groups><Group><DefaultValues>
  <Standard><InfoDescription>0</InfoDescription></Standard>
  <Item><Rarity>Common</Rarity></Item>
  <Building><AssociatedRegions>Meta;Moderate;Colony01;Arctic</AssociatedRegions></Building>
  <FactoryBase><FactoryInputs/><FactoryOutputs/></FactoryBase>
  <Product><ProductCategory>0</ProductCategory><AssociatedRegion/></Product>
</DefaultValues></Group></Groups></Properties>"#;

const RAW_GAME_TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>0</GUID><Text>Zero Text</Text></Text>
  <Text><GUID>5</GUID><Text>Unused</Text></Text>
  <Text><GUID>10</GUID><Text>Category Ten</Text></Text>
  <Text><GUID>1001</GUID><Text>Raw Product Name</Text></Text>
  <Text><GUID>1002</GUID><Text>Raw Factory Name</Text></Text>
  <Text><GUID>1003</GUID><Text>Raw Item Name</Text></Text>
  <Text><GUID>1004</GUID><Text>Raw Quest Name</Text></Text>
  <Text><GUID>1006</GUID><Text>Raw Derived Factory Name</Text></Text>
</Texts></TextExport>"#;

#[test]
fn raw_asset_pipeline_reads_assets_templates_properties_and_fixes_inheritance() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    write_base_res(
        root,
        "900\n",
        "Product\nFactoryBuilding7\nGuildhouseItem\nQuestItem\n",
    );
    write_str(root, "source_xml/texts_english.xml", RAW_GAME_TEXTS);
    write_str(root, "bin/include_texts.txt", "");
    write_str(root, "source_xml/assets.xml", RAW_ASSETS);
    write_str(root, "source_xml/templates.xml", RAW_TEMPLATES);
    write_str(root, "source_xml/properties.xml", RAW_PROPERTIES);
    let layout = CacheLayout::from_app_root(root).with_raw_game_xml(
        root.join("source_xml/assets.xml"),
        root.join("source_xml/templates.xml"),
        root.join("source_xml/properties.xml"),
    );

    let prepared = prepare_raw_editor_files(&layout, &mut Default::default()).expect("raw prep");
    assert_eq!(
        prepared.summary,
        modtool_anno::cache::RawAssetSummary {
            assets_total: 6,
            selected: 5,
            root_assets: 3,
            derived_assets: 2,
            derived_merged: 2,
            derived_unresolved: 0,
            template_merged: 3,
            wrappers: 5,
        }
    );
    assert_eq!(
        prepared
            .files
            .iter()
            .map(|file| file.filename.as_str())
            .collect::<Vec<_>>(),
        [
            "1001 [raw].xml",
            "1002 [raw].xml",
            "1003 [raw].xml",
            "1004 [raw].xml",
            "1006 [raw].xml",
        ]
    );
    // Repeated text elements with different values survive the template merge:
    // the old FixFile replaced the first <Item> twice and lost the second
    // ProductionRegions value.
    let prepared_product = prepared
        .files
        .iter()
        .find(|file| file.filename == "1001 [raw].xml")
        .expect("prepared product wrapper");
    let prepared_doc = Document::parse(&prepared_product.xml).unwrap();
    let prepared_asset = prepared_doc
        .descendants_named(prepared_doc.root_element().unwrap(), "Asset")
        .next()
        .unwrap();
    let production_regions = prepared_doc
        .find_path(prepared_asset, &["Values", "Product", "ProductionRegions"])
        .expect("ProductionRegions after template merge");
    let region_values: Vec<String> = prepared_doc
        .children_named(production_regions, "Item")
        .map(|node| prepared_doc.text_content(node).unwrap().into_owned())
        .collect();
    assert_eq!(region_values, ["Moderate", "Colony01"]);

    let build = CacheBuilder::new(layout)
        .language("english")
        .build()
        .expect("raw build");
    assert_eq!(build.raw_assets, Some(prepared.summary));
    let cache = &build.cache;

    // 1005 was not selected because RareTemplate is not in used_templates.txt.
    assert_eq!(cache.guids_cache, ["1001", "1002", "1003", "1004", "1006"]);

    // Defaults from properties.xml add an empty AssociatedRegion to Product
    // assets; the empty value is no longer written as a bogus "1001->" line.
    assert_eq!(cache.regions_cache, ["1002->Moderate", "1006->Arctic"]);
    // GuildhouseItem default Rarity Common is applied; the derived 1004 keeps
    // the base's merged defaults (its own template value Quest is not merged).
    assert_eq!(cache.rarity, ["1003->Common", "1004->Common"]);
    // Inheritance: 1006 receives the base's FactoryInputs/Outputs.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            ("1002".to_owned(), "1001".to_owned()),
            ("1006".to_owned(), "1001".to_owned()),
        ]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[("1001".to_owned(), "1002;1006".to_owned())]
    );

    // The asset's own ProductCategory 10 overrides the default ProductCategory 0.
    let whitelist_keys: Vec<&str> = cache
        .text_original_cache
        .iter()
        .filter_map(|line| line.split('-').next())
        .collect();
    assert!(whitelist_keys.contains(&"1001"));
    assert!(whitelist_keys.contains(&"1004"));
    assert!(whitelist_keys.contains(&"0"));
    assert!(whitelist_keys.contains(&"10"));
    assert!(!whitelist_keys.contains(&"5"));
    assert!(
        cache
            .text_original_cache
            .contains(&"1001->Raw Product Name".to_owned())
    );
    assert!(
        cache
            .text_original_cache
            .contains(&"1006->Raw Derived Factory Name".to_owned())
    );
    assert!(!cache.text_original_cache.contains(&"5->Unused".to_owned()));

    // Family lists from the merged collection.
    let family = build.family_ids.as_ref().unwrap();
    assert_eq!(family.product, ["RawProductID"]);
    assert_eq!(family.factory, ["RawFactoryID"]);
    assert_eq!(family.item, ["RawItemID", "RawQuestID"]);
    assert!(family.farm.is_empty());
}

#[test]
fn raw_pipeline_requires_templates_and_properties() {
    let fixture = setup_base_fixture();
    let root = fixture.path();
    let mut layout = CacheLayout::from_app_root(root);
    layout.raw_assets_xml = Some(root.join("source_xml/assets.xml"));
    // templates/properties missing -> structured error, not a panic.
    let error = CacheBuilder::new(layout).build().unwrap_err();
    assert!(matches!(
        error,
        modtool_anno::cache::CacheError::Config(_)
            | modtool_anno::cache::CacheError::MissingInput(_)
    ));
}

// ---------------------------------------------------------------------------
// Synthetic: FixFile / findAllNodes / completeAsset / NodeToFile / helpers
// ---------------------------------------------------------------------------

const BASE_ASSET_FOR_FIX: &str = r#"<ModOps><ModOp GUID="500" Type="Replace" Path="/"><Asset>
  <Template>FactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>500</GUID>
      <Name>Base Asset</Name>
      <InfoDescription>0</InfoDescription>
      <ID>BaseID</ID>
    </Standard>
    <Building><AssociatedRegions>Meta;Moderate</AssociatedRegions></Building>
    <FactoryBase>
      <FactoryInputs>
        <Item><Product>1</Product></Item>
        <Item><Product>2</Product></Item>
      </FactoryInputs>
      <FactoryOutputs>
        <Item>
          <Product>3</Product>
          <VectorElement><InheritedIndex>0</InheritedIndex></VectorElement>
        </Item>
      </FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset></ModOp></ModOps>"#;

const FIX_ASSET_FOR_COMPLETE: &str = r#"<ModOps><ModOp GUID="501" Type="Replace" Path="/"><Asset>
  <BaseAssetGUID>500</BaseAssetGUID>
  <Values>
    <Standard>
      <GUID>501</GUID>
      <Name>Derived Asset</Name>
    </Standard>
    <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
    <FactoryBase>
      <FactoryInputs>
        <Item><Product>1</Product></Item>
        <Item><Product>9</Product></Item>
      </FactoryInputs>
    </FactoryBase>
  </Values>
</Asset></ModOp></ModOps>"#;

#[test]
fn find_all_nodes_fix_file_complete_asset_and_node_to_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    write_str(
        root,
        "EditorFiles/_tAll/500 [Base Asset].xml",
        BASE_ASSET_FOR_FIX,
    );
    let fix_doc = Document::parse(FIX_ASSET_FOR_COMPLETE).unwrap();
    let fix_root = fix_doc.root_element().unwrap();
    let fix_asset = fix_doc.descendants_named(fix_root, "Asset").next().unwrap();

    // findAllNodes: paths to every element with direct text, with [2] suffixes
    // for repeated siblings; whitespace-only text and BaseAssetGUID handling.
    let paths = find_all_nodes(&fix_doc, fix_asset);
    assert_eq!(
        paths,
        [
            "Asset/BaseAssetGUID",
            "Asset/Values/Standard/GUID",
            "Asset/Values/Standard/Name",
            "Asset/Values/Building/AssociatedRegions",
            "Asset/Values/FactoryBase/FactoryInputs/Item/Product",
            "Asset/Values/FactoryBase/FactoryInputs/Item[2]/Product",
        ]
    );

    let mut log = Default::default();
    let merged = complete_asset(
        root.join("EditorFiles").as_path(),
        &fix_doc,
        fix_asset,
        &mut log,
    )
    .expect("completeAsset")
    .expect("base file found");
    let merged_root = merged.root_element().unwrap();
    let modop = merged.children_named(merged_root, "ModOp").next().unwrap();
    assert_eq!(merged.attr(modop, "GUID").as_deref(), Some("501"));
    let asset = merged
        .descendants_named(merged_root, "Asset")
        .next()
        .unwrap();
    let text = |path: &[&str]| {
        merged
            .find_path(asset, path)
            .and_then(|node| merged.text_content(node))
            .map(|value| value.into_owned())
    };
    assert_eq!(text(&["Template"]), Some("FactoryBuilding7".to_owned()));
    assert_eq!(
        text(&["Values", "Standard", "GUID"]),
        Some("501".to_owned())
    );
    assert_eq!(
        text(&["Values", "Standard", "Name"]),
        Some("Derived Asset".to_owned())
    );
    assert_eq!(
        text(&["Values", "Standard", "InfoDescription"]),
        Some("0".to_owned())
    );
    assert_eq!(
        text(&["Values", "Standard", "ID"]),
        Some("BaseID".to_owned())
    );
    assert_eq!(
        text(&["Values", "Building", "AssociatedRegions"]),
        Some("Arctic".to_owned())
    );
    let inputs = merged
        .find_path(asset, &["Values", "FactoryBase", "FactoryInputs"])
        .unwrap();
    let items: Vec<_> = merged.children_named(inputs, "Item").collect();
    assert_eq!(items.len(), 2);
    assert_eq!(merged.child_text(items[0], "Product").as_deref(), Some("1"));
    assert_eq!(merged.child_text(items[1], "Product").as_deref(), Some("9"));
    let product = merged
        .find_path(
            asset,
            &["Values", "FactoryBase", "FactoryOutputs", "Item", "Product"],
        )
        .unwrap();
    assert_eq!(merged.text_content(product).as_deref(), Some("3"));
    // FixFile removed //Item/VectorElement and did not copy BaseAssetGUID.
    assert!(
        merged
            .descendants_named(merged_root, "VectorElement")
            .next()
            .is_none()
    );
    assert!(merged.child(asset, "BaseAssetGUID").is_none());

    // No base file: the C# returns null; the port returns Ok(None) + info.
    let mut missing_doc = fix_doc.clone();
    let missing_asset = missing_doc
        .descendants_named(missing_doc.root_element().unwrap(), "Asset")
        .next()
        .unwrap();
    missing_doc
        .set_text_content(
            missing_doc.child(missing_asset, "BaseAssetGUID").unwrap(),
            "999",
        )
        .unwrap();
    let none = complete_asset(
        root.join("EditorFiles").as_path(),
        &missing_doc,
        missing_asset,
        &mut log,
    )
    .unwrap();
    assert!(none.is_none());

    // NodeToFile: wrap the merged asset into a fresh ModOps document.
    let wrapped = node_to_modops_xml(&merged, asset).unwrap();
    let wrapped_doc = Document::parse(&wrapped).unwrap();
    let wrapped_root = wrapped_doc.root_element().unwrap();
    assert_eq!(wrapped_doc.name(wrapped_root), Some("ModOps"));
    let wrapped_modop = wrapped_doc
        .children_named(wrapped_root, "ModOp")
        .next()
        .unwrap();
    let wrapped_asset = wrapped_doc
        .children_named(wrapped_modop, "Asset")
        .next()
        .unwrap();
    assert_eq!(
        wrapped_doc
            .find_path(wrapped_asset, &["Values", "Standard", "GUID"])
            .and_then(|node| wrapped_doc.text_content(node))
            .as_deref(),
        Some("501")
    );
}

#[test]
fn remove_invalid_chars_matches_windows_invalid_filename_chars() {
    assert_eq!(
        remove_invalid_chars("a<b>c:d\"e|f?g*h/i\\j\u{1}k.xml"),
        "abcdefghijk.xml"
    );
    assert_eq!(
        remove_invalid_chars("100 [Name_MOD].xml"),
        "100 [Name_MOD].xml"
    );
    assert_eq!(remove_invalid_chars("a\tb\nc"), "abc");
}

#[test]
fn copy_tree_matches_copy_all_overwrite_rules() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");
    fs::create_dir_all(source.join("nested")).unwrap();
    write_str(&source, "top.txt", "top v1");
    write_str(&source, "nested/inner.txt", "inner v1");

    let mut diagnostics = Vec::new();
    let first = copy_tree(&source, &target, false, &mut diagnostics);
    assert_eq!(first.files_copied, 2);
    assert_eq!(first.files_skipped_existing, 0);
    assert_eq!(
        fs::read_to_string(target.join("top.txt")).unwrap(),
        "top v1"
    );
    assert_eq!(
        fs::read_to_string(target.join("nested/inner.txt")).unwrap(),
        "inner v1"
    );

    // Modify the source and copy again without force: nothing is overwritten.
    write_str(&source, "top.txt", "top v2");
    write_str(&source, "nested/inner.txt", "inner v2");
    let second = copy_tree(&source, &target, false, &mut diagnostics);
    assert_eq!(second.files_copied, 0);
    assert_eq!(second.files_skipped_existing, 2);
    assert_eq!(
        fs::read_to_string(target.join("top.txt")).unwrap(),
        "top v1"
    );
    assert_eq!(
        fs::read_to_string(target.join("nested/inner.txt")).unwrap(),
        "inner v1"
    );

    // With -f (force_model_copy) every level is overwritten, including
    // top-level files (the C# passed force_model_copy only to recursion).
    write_str(&source, "top.txt", "top v3");
    write_str(&source, "nested/inner.txt", "inner v3");
    let third = copy_tree(&source, &target, true, &mut diagnostics);
    assert_eq!(third.files_copied, 2);
    assert_eq!(third.files_skipped_existing, 0);
    assert_eq!(
        fs::read_to_string(target.join("top.txt")).unwrap(),
        "top v3"
    );
    assert_eq!(
        fs::read_to_string(target.join("nested/inner.txt")).unwrap(),
        "inner v3"
    );
}

#[test]
fn editor_cache_type_can_be_used_directly() {
    // The ported functions are public and usable without CacheBuilder: verify
    // init_templates + integrate_anno_lang + translate + clean_language.
    let fixture = setup_base_fixture();
    let root = fixture.path();
    let mut cache = EditorCache::new("english");
    let mut log = Default::default();
    let report = cache.init_templates(&root.join("res")).unwrap();
    assert_eq!(report.unsupported, 2);
    assert_eq!(report.product, 1);

    let texts = root.join("source_xml/texts_english.xml");
    let count = cache.integrate_anno_lang(&texts, &mut log).unwrap();
    assert_eq!(count, 13);
    assert_eq!(cache.translate("1"), "Timber Planks!");
    assert_eq!(cache.translate("2"), "Coal & Coke");
    assert_eq!(cache.translate("missing"), "");
    assert_eq!(cache.text_original_cache.len(), 13);

    // The whitelist filter keeps only whitelisted GUIDs and appends them to
    // textCache in original order.
    let collection = Document::parse(
        r#"<ModOps><ModOp><Asset><Template>Product</Template><Values><Standard><GUID>100</GUID><InfoDescription>10</InfoDescription></Standard><Product><ProductCategory>30</ProductCategory></Product></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let clean = cache.clean_language(&collection, &["11".to_owned()], &mut log);
    assert_eq!(clean.kept_texts, 5);
    assert_eq!(clean.dropped_texts, 8);
    assert_eq!(
        cache.text_original_cache,
        [
            "10->Description Ten",
            "11->Included Text",
            "30->Product B",
            "100->Factory One",
            "110934->Hardcoded Keep",
        ]
    );
    assert_eq!(cache.text_cache.len(), 5);
    assert_eq!(CLEAN_LANGUAGE_HARDCODED_IDS.len(), 47);
}

// ---------------------------------------------------------------------------
// Real data: live retail extraction under target/retail-current
// ---------------------------------------------------------------------------

fn retail_current_root() -> Option<PathBuf> {
    let root = workspace_root().join("target").join("retail-current");
    let assets = root.join("data33/data/config/export/main/asset/assets.xml");
    let texts = root.join("data33/data/config/gui/texts_english.xml");
    (assets.is_file() && texts.is_file()).then_some(root)
}

/// Extract one `<Asset>...</Asset>` definition from the raw assets.xml text.
/// Nested scalar `<Asset>guid</Asset>` references are handled by depth counting.
fn extract_asset_definition(xml: &str, guid: &str) -> Option<String> {
    let marker = format!("<GUID>{guid}</GUID>");
    let guid_pos = xml.find(&marker)?;
    let start = xml[..guid_pos].rfind("<Asset>")?;
    let mut depth = 0usize;
    let mut pos = start;
    loop {
        let open = xml[pos..].find("<Asset>").map(|offset| pos + offset);
        let close = xml[pos..].find("</Asset>").map(|offset| pos + offset);
        match (open, close) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                pos = open + "<Asset>".len();
            }
            (_, Some(close)) => {
                depth = depth.checked_sub(1)?;
                pos = close + "</Asset>".len();
                if depth == 0 {
                    return Some(xml[start..pos].to_owned());
                }
            }
            _ => return None,
        }
    }
}

/// A small real-data slice of the live retail extraction (12 assets across the
/// Product, Farm, Factory, Item, Ship, Public, Skin and ConstructionCategory
/// families).
const REAL_SLICE_GUIDS: [&str; 12] = [
    "1010017", // Product Money (Standard/ID ProductMoney)
    "1010192", // Product Grain
    "1010196", // Product Timber (Standard/ID ProductTimber)
    "1010231", // Product Cement (input of the concrete factory)
    "1010232", // Product Saltpetre
    "1010262", // FarmBuilding Grain Farm (outputs Grain)
    "1010280", // FactoryBuilding7 Concrete Factory (inputs Cement + Steel)
    "1010358", // PublicServiceBuilding Pub
    "101321",  // TradeShip Tourism Ship
    "190705",  // GuildhouseItem Henri Zanchi (Rarity Legendary)
    "500952",  // ConstructionCategory (goes to the build menu)
    "5226",    // Skin (SkinName 5232 / SkinDescription 5233)
];

#[test]
fn real_retail_slice_builds_caches_from_live_assets_and_texts() {
    let Some(retail) = retail_current_root() else {
        eprintln!("skipping real retail slice test: target/retail-current not present");
        return;
    };
    let dist = dist_root();
    if !dist.join("res/templateGroups.xml").is_file() {
        eprintln!("skipping real retail slice test: bundled ModTool_5.5/ModTool/res not present");
        return;
    }
    let assets_path = retail.join("data33/data/config/export/main/asset/assets.xml");
    let gui_dir = retail.join("data33/data/config/gui");
    let assets_xml = fs::read_to_string(&assets_path).expect("read live assets.xml");

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    for relative in [
        "res/templateGroups.xml",
        "res/unsupported.guid",
        "res/used_templates.txt",
        "bin/include_texts.txt",
    ] {
        let source = dist.join(relative);
        if source.is_file() {
            let destination = root.join(relative);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::copy(&source, destination).unwrap();
        }
    }
    for guid in REAL_SLICE_GUIDS {
        let block = extract_asset_definition(&assets_xml, guid)
            .unwrap_or_else(|| panic!("live asset {guid} not found"));
        write_wrapper(root, &format!("{guid} [Real].xml"), guid, &block);
    }
    let mut layout = CacheLayout::from_app_root(root);
    layout.source_xml_dir = gui_dir;
    layout.include_texts_path = Some(root.join("bin/include_texts.txt"));
    let build = CacheBuilder::new(layout)
        .language("english")
        .build()
        .expect("real slice build");
    let cache = &build.cache;

    let sorted_guids: Vec<&str> = {
        let mut guids: Vec<&str> = REAL_SLICE_GUIDS.to_vec();
        guids.sort_unstable();
        guids
    };
    assert_eq!(cache.guids_cache, sorted_guids);
    assert!(build.raw_assets.is_none());

    // Factory inputs/outputs from the real Concrete Factory and Grain Farm.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[("1010280".to_owned(), "1010231;1010219".to_owned())]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("1010192".to_owned(), "1010262".to_owned()),
            ("1010202".to_owned(), "1010280".to_owned()),
        ]
    );
    assert_eq!(
        cache.in_cache,
        [
            "1010280->1010231;1010219",
            "Concrete Factory braucht Cement; Steel",
        ]
    );
    assert_eq!(
        cache.out_cache,
        [
            "1010192->1010262",
            "Grain wird produziert von Grain Farm",
            "1010202->1010280",
            "Reinforced Concrete wird produziert von Concrete Factory",
        ]
    );

    // AssociatedRegions / AssociatedRegion lines.
    assert_eq!(
        cache.regions_cache,
        [
            "1010192->Moderate",
            "1010196->Moderate;Colony01;Arctic",
            "1010231->Moderate",
            "1010232->Moderate",
            "1010262->Moderate",
            "1010280->Moderate",
            "1010358->Moderate",
        ]
    );

    // Rarity and the Object/Variations/Item/Filename model cache.
    assert_eq!(cache.rarity, ["190705->Legendary"]);
    assert_eq!(
        cache.models_cache,
        [
            "1010262->Grain Farm",
            "1010280->Concrete Factory",
            "1010358->Pub",
            "101321->Tourism Ship",
        ]
    );
    assert_eq!(
        cache.models_cfg_cache,
        [
            "1010262->data/graphics/buildings/production/agriculture_01/agriculture_01.cfg",
            "1010280->data/graphics/buildings/production/factory_01/factory_01.cfg",
            "1010358->data/graphics/buildings/public/service_01/service_01.cfg",
            "101321->data/graphics/vehicle/tourism_ship_02/tourism_ship_02.cfg",
        ]
    );

    // Icon paths use the caller's app root and the modgraphics directory.
    assert_eq!(cache.icon_cache.len(), REAL_SLICE_GUIDS.len());
    assert!(cache.icon_cache[0].starts_with("1010017->"));
    assert!(cache.icon_cache[0].ends_with("icon_resource_money_4.png"));
    assert!(
        cache
            .icon_cache
            .iter()
            .any(|line| line.starts_with("1010280->")
                && line.contains("\\modgraphics\\")
                && line.ends_with(".png"))
    );

    // Skin text lines are added during integrate, before the filtered game
    // texts appended by cleanLanguage.
    assert_eq!(cache.text_cache[0], "5226->Old Trade Union");
    assert_eq!(
        cache.text_cache[1],
        "5233->Home to the early forerunner of a labour movement now far more widespread."
    );
    let kept = &cache.text_original_cache;
    for expected in [
        "1010017->Coins",
        "1010196->Timber",
        "1010280->Concrete Factory",
        "190705->Henri Zanchi, Man of Steel",
        "5232->Old Trade Union",
        "5233->Home to the early forerunner of a labour movement now far more widespread.",
        "12587->Zanchi invented the steel process, so perhaps he has every right to be as ruthless and proud as he appears.",
        "11742->Sliced tree.",
        "11707->Construction Material",
        "11702->Resource",
    ] {
        assert!(
            kept.iter().any(|line| line == expected),
            "expected kept text line {expected:?}"
        );
    }
    // The first game text (GUID 24921) is unrelated to the collection and the
    // include list, so cleanLanguage drops it.
    assert!(!kept.iter().any(|line| line.starts_with("24921->")));

    // Collection + build menu and the extension family lists.
    let collection = build.collection.as_ref().unwrap();
    assert_eq!(collection.modop_count, REAL_SLICE_GUIDS.len());
    assert_eq!(collection.menu_modop_count, 1);
    let family = build.family_ids.as_ref().unwrap();
    assert_eq!(family.product, ["ProductMoney", "ProductTimber"]);
    assert!(family.factory.is_empty());
    assert!(family.item.is_empty());
    assert!(family.ship.is_empty());
    assert!(family.public.is_empty());
    assert!(family.skin.is_empty());
    assert!(family.free_area_types.is_empty());
    assert!(
        !build
            .log
            .diagnostics
            .iter()
            .any(|d| d.level != modtool_anno::cache::DiagnosticLevel::Info),
        "unexpected warnings: {:?}",
        build.log.diagnostics
    );
}

#[test]
#[ignore = "heavy: builds all caches from the live 96k-asset retail assets.xml (~290 MB)"]
fn real_retail_full_raw_build_ignored_heavy() {
    let Some(retail) = retail_current_root() else {
        eprintln!("skipping heavy real retail test: target/retail-current not present");
        return;
    };
    let dist = dist_root();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    let mut layout = CacheLayout::from_app_root(root).with_raw_game_xml(
        retail.join("data33/data/config/export/main/asset/assets.xml"),
        retail.join("data27/data/config/export/main/asset/templates.xml"),
        retail.join("data31/data/config/export/main/asset/properties.xml"),
    );
    layout.res_dir = dist.join("res");
    layout.source_xml_dir = retail.join("data33/data/config/gui");
    layout.include_texts_path = Some(dist.join("bin/include_texts.txt"));
    layout.used_templates_path = Some(dist.join("res/used_templates.txt"));

    let start = std::time::Instant::now();
    let build = CacheBuilder::new(layout)
        .language("english")
        .build()
        .expect("full raw retail build");
    let elapsed = start.elapsed();
    let cache = &build.cache;
    let raw = build.raw_assets.as_ref().expect("raw summary");
    eprintln!(
        "heavy retail build: elapsed={elapsed:?} raw={raw:?} guids={} icons={} regions={} rarity={} models={} models_cfg={} texts={} texts_original={} in_dict={} out_dict={} collection_modops={} menu_modops={}",
        cache.guids_cache.len(),
        cache.icon_cache.len(),
        cache.regions_cache.len(),
        cache.rarity.len(),
        cache.models_cache.len(),
        cache.models_cfg_cache.len(),
        cache.text_cache.len(),
        cache.text_original_cache.len(),
        cache.in_cache_dict.len(),
        cache.out_cache_dict.len(),
        build
            .collection
            .as_ref()
            .map(|c| c.modop_count)
            .unwrap_or(0),
        build
            .collection
            .as_ref()
            .map(|c| c.menu_modop_count)
            .unwrap_or(0),
    );

    // Every selected wrapper is integrated exactly once.
    assert_eq!(raw.wrappers, raw.root_assets + raw.derived_merged);
    assert_eq!(cache.guids_cache.len(), raw.wrappers);
    let unique: std::collections::HashSet<&String> = cache.guids_cache.iter().collect();
    assert_eq!(unique.len(), raw.wrappers, "guidsCache has duplicates");
    assert_eq!(build.collection.as_ref().unwrap().modop_count, raw.wrappers);
    // Counts verified against an independent Python reference of the
    // cache-relevant AssetSplit -m -f + CreateCache pipeline run on the same
    // live extraction (target/retail-current; 96,102 asset definitions).
    assert_eq!(raw.assets_total, 96_102);
    assert_eq!(raw.selected, 11_684);
    assert_eq!(raw.root_assets, 11_128);
    assert_eq!(raw.derived_assets, 556);
    assert_eq!(raw.derived_merged, 291);
    assert_eq!(raw.derived_unresolved, 265);
    assert_eq!(raw.template_merged, 2_799);
    assert_eq!(raw.wrappers, 11_419);
    assert_eq!(cache.guids_cache.len(), 11_419);
    assert_eq!(cache.icon_cache.len(), 11_419);
    // Defect fixes: -24 region lines (empty default AssociatedRegion values
    // are skipped and each GUID keeps exactly one region line).
    assert_eq!(cache.regions_cache.len(), 2_061);
    assert_eq!(cache.rarity.len(), 1_778);
    assert_eq!(cache.models_cache.len(), 3_980);
    assert_eq!(cache.models_cfg_cache.len(), 3_980);
    assert_eq!(cache.in_cache_dict.len(), 224);
    assert_eq!(cache.out_cache_dict.len(), 163);
    assert_eq!(cache.text_original_cache.len(), 8_307);
    assert_eq!(cache.text_cache.len(), 8_408);
    // 131 selected Skin assets attempt two skin text lines each (262), but only
    // 204 unique skin keys remain (58 keys are shared between skin entries).
    // 103 of those 204 keys are also kept game texts, so cleanLanguage adds
    // 8307 - 103 = 8204 originals and textCache has 204 + 8204 = 8408 lines
    // (101 skin-only keys plus all 8307 kept originals).
    assert_eq!(
        cache.text_cache.len() - cache.text_original_cache.len(),
        101
    );
    let clean = build.clean.as_ref().expect("cleanLanguage report");
    assert_eq!(clean.kept_texts, 8_307);
    assert_eq!(clean.dropped_texts, 50_375);
    assert_eq!(clean.whitelist_unique, 13_878);
    // The C# whitelist is a List (duplicates kept); its length includes every
    // //Product/ProductCategory node and the duplicated hard-coded IDs.
    assert_eq!(clean.whitelist_entries, 16_816);
    assert_eq!(build.collection.as_ref().unwrap().menu_modop_count, 210);

    // Defect-fix invariants: no duplicate text/region keys, no empty values,
    // no malformed human-readable lines.
    let unique_keys = |lines: &[String]| -> usize {
        lines
            .iter()
            .filter_map(|line| line.split_once("->").map(|(key, _)| key))
            .collect::<std::collections::HashSet<_>>()
            .len()
    };
    assert_eq!(unique_keys(&cache.text_cache), cache.text_cache.len());
    assert_eq!(
        unique_keys(&cache.text_original_cache),
        cache.text_original_cache.len()
    );
    assert_eq!(unique_keys(&cache.regions_cache), cache.regions_cache.len());
    assert!(cache.regions_cache.iter().all(|line| {
        line.split_once("->")
            .is_some_and(|(_, value)| !value.is_empty())
    }));
    assert!(cache.rarity.iter().all(|line| {
        line.split_once("->")
            .is_some_and(|(_, value)| !value.is_empty())
    }));
    assert!(cache.models_cfg_cache.iter().all(|line| {
        line.split_once("->")
            .is_some_and(|(_, value)| !value.is_empty())
    }));
    assert!(cache.in_cache.iter().all(|line| !line.ends_with("; ")));
    assert!(cache.out_cache.iter().all(|line| !line.ends_with("; ")));
    assert!(!cache.out_cache.iter().any(|line| line.contains("von  ")));
    // At least one real multi-input building now lists more than two inputs.
    assert!(
        cache
            .in_cache_dict
            .entries()
            .iter()
            .any(|(_, value)| value.split(';').count() >= 3)
    );
    // Unsupported GUIDs are filtered from both sides of the production links.
    let unsupported: std::collections::HashSet<String> =
        fs::read_to_string(dist.join("res/unsupported.guid"))
            .expect("read unsupported.guid")
            .lines()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
    for (building, products) in cache.in_cache_dict.entries() {
        assert!(!unsupported.contains(building));
        assert!(
            products
                .split(';')
                .all(|product| !unsupported.contains(product))
        );
    }
    for (product, producers) in cache.out_cache_dict.entries() {
        assert!(!unsupported.contains(product));
        assert!(
            producers
                .split(';')
                .all(|producer| !unsupported.contains(producer))
        );
    }
    // The real Concrete Factory / Grain Farm chains survive the full build.
    assert_eq!(cache.in_cache_dict.get("1010280"), Some("1010231;1010219"));
    // In the full data set other buildings also produce Reinforced Concrete
    // and Grain, so the producer lists contain more than one GUID.
    assert!(
        cache
            .out_cache_dict
            .get("1010202")
            .is_some_and(|value| value.split(';').any(|producer| producer == "1010280"))
    );
    assert!(
        cache
            .out_cache_dict
            .get("1010192")
            .is_some_and(|value| value.split(';').any(|producer| producer == "1010262"))
    );
    assert!(cache.rarity.iter().any(|line| line == "190705->Legendary"));
    assert!(cache.models_cfg_cache.iter().any(
        |line| line == "1010280->data/graphics/buildings/production/factory_01/factory_01.cfg"
    ));
    assert!(
        cache
            .text_cache
            .iter()
            .any(|line| line == "5226->Old Trade Union")
    );

    // The eleven cache files can be written from the real build.
    let report = build
        .write_cache_dir(&root.join("Temp"), false)
        .expect("write real caches");
    assert_eq!(report.files.len(), 11);
    assert!(root.join("Temp/inputs.cache").is_file());
    assert!(root.join("Temp/modelsCFG.cache").is_file());
}

// ---------------------------------------------------------------------------
// Defect fixes over the original CreateCache.exe behaviour
// ---------------------------------------------------------------------------

#[test]
fn fix_file_handles_indexed_siblings_and_gap_creation() {
    let mut base = Document::parse(
        r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset>
  <Template>T</Template>
  <Values>
    <Standard><GUID>1</GUID><Name>Base</Name></Standard>
    <Repeated><Item>old-one</Item><Item>old-two</Item></Repeated>
  </Values>
</Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let fix = Document::parse(
        r#"<ModOps><ModOp GUID="2" Type="Replace" Path="/"><Asset>
  <Template>T</Template>
  <Values>
    <Standard><GUID>2</GUID><Name>Fix</Name></Standard>
    <Repeated><Item>new-one</Item><Item>new-two</Item></Repeated>
    <Gap><Slot>first</Slot><Slot>second</Slot></Gap>
  </Values>
</Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let fix_asset = fix
        .descendants_named(fix.root_element().unwrap(), "Asset")
        .next()
        .unwrap();
    assert_eq!(
        find_all_nodes(&fix, fix_asset),
        [
            "Asset/Template",
            "Asset/Values/Standard/GUID",
            "Asset/Values/Standard/Name",
            "Asset/Values/Repeated/Item",
            "Asset/Values/Repeated/Item[2]",
            "Asset/Values/Gap/Slot",
            "Asset/Values/Gap/Slot[2]",
        ]
    );
    let report = fix_file(&mut base, &fix).unwrap();
    assert_eq!(report.paths_seen, 7);
    assert_eq!(report.paths_replaced, 7);
    let root = base.root_element().unwrap();
    let modop = base.children_named(root, "ModOp").next().unwrap();
    assert_eq!(base.attr(modop, "GUID").as_deref(), Some("2"));
    let asset = base.descendants_named(root, "Asset").next().unwrap();
    let text = |path: &[&str]| {
        base.find_path(asset, path)
            .and_then(|node| base.text_content(node))
            .map(|value| value.into_owned())
    };
    assert_eq!(text(&["Values", "Standard", "GUID"]), Some("2".to_owned()));
    assert_eq!(
        text(&["Values", "Standard", "Name"]),
        Some("Fix".to_owned())
    );
    let repeated = base.find_path(asset, &["Values", "Repeated"]).unwrap();
    let repeated_values: Vec<String> = base
        .children_named(repeated, "Item")
        .map(|node| base.text_content(node).unwrap().into_owned())
        .collect();
    assert_eq!(repeated_values, ["new-one", "new-two"]);
    // Gap/Slot did not exist in the base: the empty chain (including the
    // second indexed sibling) is created and then filled with both values.
    let gap = base.find_path(asset, &["Values", "Gap"]).unwrap();
    let slots: Vec<String> = base
        .children_named(gap, "Slot")
        .map(|node| base.text_content(node).unwrap().into_owned())
        .collect();
    assert_eq!(slots, ["first", "second"]);
}

#[test]
fn text_cache_deduplicates_keys_and_mod_texts_override_game_texts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write_str(
        root,
        "texts_english.xml",
        r#"<TextExport><Texts>
  <Text><GUID>11</GUID><Text>Old Eleven</Text></Text>
  <Text><GUID>11</GUID><Text>New Eleven</Text></Text>
  <Text><GUID>500</GUID><Text>Game Five Hundred</Text></Text>
  <Text><GUID>20</GUID><Text>Game Twenty</Text></Text>
</Texts></TextExport>"#,
    );
    write_str(
        root,
        "mod_texts.xml",
        r#"<ModOps><ModOp>
  <Text><GUID>500</GUID><Text>Mod Five Hundred First</Text></Text>
  <Text><GUID>500</GUID><Text>Mod Five Hundred</Text></Text>
  <Text><GUID>600</GUID><Text>Mod Six Hundred</Text></Text>
</ModOp></ModOps>"#,
    );
    let mut cache = EditorCache::new("english");
    let mut log = BuildLog::default();

    // Duplicate game GUIDs keep one line (last value wins, first position).
    let unique = cache
        .integrate_anno_lang(&root.join("texts_english.xml"), &mut log)
        .unwrap();
    assert_eq!(unique, 3);
    assert_eq!(
        cache.text_original_cache,
        [
            "11->New Eleven",
            "500->Game Five Hundred",
            "20->Game Twenty",
        ]
    );
    assert_eq!(cache.translate("11"), "New Eleven");

    // Duplicate mod GUIDs replace the earlier mod line (last mod wins).
    cache.integrate_language(&root.join("mod_texts.xml"), &mut log);
    assert_eq!(
        cache.text_cache,
        ["500->Mod Five Hundred", "600->Mod Six Hundred"]
    );
    assert_eq!(cache.translate("500"), "Mod Five Hundred");

    // cleanLanguage keeps the original 500 line in texts_original.cache but
    // does not duplicate or override the mod text in texts_<lang>.cache.
    let collection = Document::parse("<ModOps></ModOps>").unwrap();
    let include = ["11".to_owned(), "500".to_owned(), "20".to_owned()];
    let clean = cache.clean_language(&collection, &include, &mut log);
    assert_eq!(clean.kept_texts, 3);
    assert_eq!(clean.dropped_texts, 0);
    assert_eq!(
        cache.text_original_cache,
        [
            "11->New Eleven",
            "500->Game Five Hundred",
            "20->Game Twenty",
        ]
    );
    assert_eq!(
        cache.text_cache,
        [
            "500->Mod Five Hundred",
            "600->Mod Six Hundred",
            "11->New Eleven",
            "20->Game Twenty",
        ]
    );

    // Running cleanLanguage again neither duplicates textCache lines nor
    // changes the filtered original cache.
    let clean_again = cache.clean_language(&collection, &include, &mut log);
    assert_eq!(clean_again.kept_texts, 3);
    assert_eq!(
        cache.text_cache,
        [
            "500->Mod Five Hundred",
            "600->Mod Six Hundred",
            "11->New Eleven",
            "20->Game Twenty",
        ]
    );
}

#[test]
fn integrate_fixes_io_filters_empty_fields_and_override_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut cache = EditorCache::new("english");
    for (key, value) in [
        ("100", "Hundred"),
        ("20", "Twenty"),
        ("2", "Two"),
        ("30", "Thirty"),
        ("10", "Ten"),
        ("40", "Forty"),
        ("200", "Two Hundred"),
        ("50", "Fifty"),
        ("60", "Sixty"),
    ] {
        cache.global_lang.insert(key.to_owned(), value.to_owned());
    }
    cache.unsupported = vec!["102".to_owned(), "900".to_owned()];
    let doc = Document::parse(
        r#"<ModOps>
<ModOp GUID="100"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>100</GUID><IconFilename>data/ui/factory.png</IconFilename></Standard>
  <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
  <FactoryBase>
    <FactoryInputs>
      <Item><Product>20</Product></Item>
      <Item><Product>2</Product></Item>
      <Item><Product>900</Product></Item>
      <Item><Product>30</Product></Item>
      <Item><Product>20</Product></Item>
    </FactoryInputs>
    <FactoryOutputs>
      <Item><Product>40</Product></Item>
      <Item><Product>900</Product></Item>
      <Item><Product>40</Product></Item>
    </FactoryOutputs>
  </FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="10"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>10</GUID></Standard>
  <FactoryBase><FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs></FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="102"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>102</GUID></Standard>
  <FactoryBase><FactoryInputs><Item><Product>20</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs></FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="200"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>200</GUID><IconFilename></IconFilename></Standard>
  <Product><AssociatedRegion/></Product>
  <Skin><SkinName/><SkinDescription/></Skin>
  <FactoryBase>
    <FactoryInputs><Item><Product>2</Product></Item></FactoryInputs>
    <FactoryOutputs><Item><Product>50</Product></Item></FactoryOutputs>
  </FactoryBase>
</Values><ModTool><ModToolProductionChain/></ModTool></Asset></ModOp>
<ModOp GUID="300"><Asset><Values><Standard><GUID>300</GUID></Standard></Values></Asset></ModOp>
<ModOp GUID="301"><Asset><Template>Product</Template><Values><Standard><GUID> </GUID></Standard></Values></Asset></ModOp>
</ModOps>"#,
    )
    .unwrap();
    let context = IntegrateContext {
        is_mod_tool: false,
        author: "",
        layout: &CacheLayout::from_app_root(root),
    };
    let mut log = BuildLog::default();
    let report = cache.integrate(&doc, &context, &mut log);
    assert_eq!(report.assets_seen, 6);
    assert_eq!(report.assets_integrated, 4);
    assert_eq!(report.assets_without_guid, 1);
    assert_eq!(report.assets_without_template, 1);

    // The template-less asset 300 is not in guids.cache; the empty-GUID asset
    // 301 was skipped.
    assert_eq!(cache.guids_cache, ["100", "10", "102", "200"]);

    let root_prefix = icon_prefix(root);
    assert_eq!(cache.icon_cache.len(), 4);
    assert_eq!(
        cache.icon_cache[0],
        format!("100->{root_prefix}\\modgraphics\\data\\ui\\factory.png")
    );
    // Empty IconFilename -> noicon (not the bare modgraphics directory); the
    // empty ModToolProductionChain adds no icon alias.
    assert_eq!(
        cache.icon_cache[3],
        format!("200->{root_prefix}\\res\\noicon.png")
    );
    assert!(cache.icon_cache.iter().all(|line| !line.starts_with("->")));

    // Empty region and skin values are skipped.
    assert_eq!(cache.regions_cache, ["100->Moderate"]);
    assert!(cache.text_cache.is_empty());

    // All inputs/outputs are read; unsupported 900/102 are filtered; "2" is
    // kept next to "20"; duplicates are removed by exact token.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            ("100".to_owned(), "20;2;30".to_owned()),
            ("200".to_owned(), "2".to_owned()),
        ]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("40".to_owned(), "100;10".to_owned()),
            ("50".to_owned(), "200".to_owned()),
        ]
    );
    cache.prepare_save_lines();
    assert_eq!(
        cache.in_cache,
        [
            "100->20;2;30",
            "Hundred braucht Twenty; Two; Thirty",
            "200->2",
            "Two Hundred braucht Two",
        ]
    );
    assert_eq!(
        cache.out_cache,
        [
            "40->100;10",
            "Forty wird produziert von Hundred; Ten",
            "50->200",
            "Fifty wird produziert von Two Hundred",
        ]
    );

    // Re-integrating assets 100, 200 and unsupported 102 replaces the old
    // caches instead of accumulating stale entries.
    let override_doc = Document::parse(
        r#"<ModOps>
<ModOp GUID="100"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>100</GUID><IconFilename>data/ui/new.png</IconFilename></Standard>
  <FactoryBase>
    <FactoryInputs><Item><Product>30</Product></Item></FactoryInputs>
    <FactoryOutputs><Item><Product>60</Product></Item></FactoryOutputs>
  </FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="200"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>200</GUID></Standard>
  <FactoryBase><FactoryInputs><Item><Product>2</Product></Item></FactoryInputs></FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="102"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>102</GUID></Standard>
  <FactoryBase><FactoryInputs><Item><Product>20</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs></FactoryBase>
</Values></Asset></ModOp>
</ModOps>"#,
    )
    .unwrap();
    cache.integrate(&override_doc, &context, &mut log);
    assert_eq!(cache.guids_cache, ["100", "10", "102", "200"]);
    assert_eq!(cache.icon_cache.len(), 4);
    assert_eq!(
        cache.icon_cache[0],
        format!("100->{root_prefix}\\modgraphics\\data\\ui\\new.png")
    );
    assert!(cache.regions_cache.is_empty());
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            ("100".to_owned(), "30".to_owned()),
            ("200".to_owned(), "2".to_owned()),
        ]
    );
    // 100 is no longer a producer of 40; 200 no longer produces 50; the new
    // product 60 is appended.
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("40".to_owned(), "10".to_owned()),
            ("60".to_owned(), "100".to_owned()),
        ]
    );
    cache.prepare_save_lines();
    let expected_in = [
        "100->30",
        "Hundred braucht Thirty",
        "200->2",
        "Two Hundred braucht Two",
    ];
    let expected_out = [
        "40->10",
        "Forty wird produziert von Ten",
        "60->100",
        "Sixty wird produziert von Hundred",
    ];
    assert_eq!(cache.in_cache, expected_in);
    assert_eq!(cache.out_cache, expected_out);
    // prepare_save_lines rebuilds instead of appending duplicate lines.
    cache.prepare_save_lines();
    assert_eq!(cache.in_cache, expected_in);
    assert_eq!(cache.out_cache, expected_out);
    assert_eq!(cache.in_cache.len(), 4);
    assert_eq!(cache.out_cache.len(), 4);
}
