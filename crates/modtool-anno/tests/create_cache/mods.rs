use super::*;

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
