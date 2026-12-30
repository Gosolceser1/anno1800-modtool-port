use super::*;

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
