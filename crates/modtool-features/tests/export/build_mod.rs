use super::*;

// ---------------------------------------------------------------------------
// build_mod: full pipeline
// ---------------------------------------------------------------------------

#[test]
fn build_mod_factory_full_pipeline_creates_complete_folder() {
    let temp = tempfile::TempDir::new().unwrap();
    let request = factory_request(&temp);
    let layout = request.layout.clone();
    let plan = plan_export(&request).unwrap();
    assert!(!plan.exists);
    assert_eq!(plan.mod_dir, layout.new_mods_dir.join("_test_factory_aw"));

    let result = build_mod(&request).unwrap();
    assert!(result.created);
    assert_eq!(result.mod_name, "test_factory_aw");
    assert_eq!(result.folder_name, "_test_factory_aw");
    assert_eq!(result.mod_dir, layout.new_mods_dir.join("_test_factory_aw"));
    assert_eq!(result.plan.mod_dir, result.mod_dir);
    assert!(!result.replaced_existing);
    assert!(result.leftover_paths.is_empty());
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(result.duplicate_guids.is_empty());
    assert!(result.install_error.is_none());

    // --- modtool.tag -----------------------------------------------------
    assert_eq!(result.tag_contents, "[ModTool]\r\nFactory\r\n");
    assert_eq!(
        fs::read(result.mod_dir.join("modtool.tag")).unwrap(),
        result.tag_contents.as_bytes()
    );

    // --- file list -------------------------------------------------------
    for expected in [
        "data/config/export/main/asset/assets.xml",
        "modtool.tag",
        "modinfo.json",
        "data/modgraphics/icons/icon_test_factory.png",
        "data/graphics/test/model.cfg",
        "data/graphics/test/model.ifo",
        "data/graphics/test/texture.dds",
    ] {
        assert!(
            result.files.iter().any(|file| file == expected),
            "missing {expected} in {:?}",
            result.files
        );
        assert!(
            result.mod_dir.join(expected).is_file(),
            "missing on disk: {expected}"
        );
    }
    let expected_files = 1 + 1 + 1 + 11 + 1 + 3;
    for language in [
        "english",
        "german",
        "french",
        "italian",
        "chinese",
        "japanese",
        "korean",
        "polish",
        "russian",
        "spanish",
        "taiwanese",
    ] {
        let relative = format!("data/config/gui/texts_{language}.xml");
        assert!(result.files.contains(&relative), "missing {relative}");
        assert!(result.mod_dir.join(&relative).is_file());
    }
    // The game cannot show these two languages, so a mod gets no such file.
    for language in ["brazilian", "portuguese"] {
        let relative = format!("data/config/gui/texts_{language}.xml");
        assert!(!result.files.contains(&relative), "{relative}");
        assert!(!result.mod_dir.join(&relative).exists());
    }
    assert_eq!(result.files.len(), expected_files, "{:?}", result.files);
    // No staging leftovers in new_mods.
    let new_mods_entries: Vec<String> = fs::read_dir(&layout.new_mods_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(new_mods_entries, vec!["_test_factory_aw"]);

    // --- icon ------------------------------------------------------------
    let icon = result.icon.as_ref().expect("icon report");
    assert!(icon.copied && icon.mirrored);
    assert_eq!(
        icon.destination,
        Some(
            result
                .mod_dir
                .join("data/modgraphics/icons/icon_test_factory.png")
        )
    );
    assert_eq!(
        icon.mirror_destination,
        Some(
            layout
                .app_dir()
                .join("modgraphics/data/modgraphics/icons/icon_test_factory.png")
        )
    );
    assert_eq!(
        fs::read(icon.destination.as_ref().unwrap()).unwrap(),
        ICON_BYTES
    );
    assert_eq!(
        fs::read(icon.mirror_destination.as_ref().unwrap()).unwrap(),
        ICON_BYTES
    );

    // --- model (FIXMODEL) -------------------------------------------------
    let model = result.model.as_ref().expect("model report");
    assert!(model.copied_cfg && model.copied_ifo && model.copied_graphics_folder);
    assert_eq!(model.graphics_files_copied, 3);
    assert_eq!(model.terrain_height_zeroed, 1);
    assert!(model.build_blocker_added);
    assert_eq!(
        model.cfg_destination,
        Some(result.mod_dir.join("data/graphics/test/model.cfg"))
    );
    assert_eq!(
        model.ifo_destination,
        Some(result.mod_dir.join("data/graphics/test/model.ifo"))
    );
    let cfg = read_text(model.cfg_destination.as_ref().unwrap());
    assert!(cfg.contains("<ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>"));
    let ifo = read_text(model.ifo_destination.as_ref().unwrap());
    assert!(ifo.contains("<BuildBlocker>"));
    assert!(ifo.contains("      <xf>2</xf>\n      <zf>3</zf>"));
    assert!(ifo.contains("      <xf>-2</xf>\n      <zf>-3</zf>"));
    assert!(ifo.ends_with("</BuildBlocker>\n</Info>\n<Trailing>kept</Trailing>\n"));

    // --- SAVELANGUAGES ----------------------------------------------------
    assert_eq!(result.languages.files.len(), 11);
    assert_eq!(result.languages.entries_per_file, 3);
    for file in &result.languages.files {
        assert!(
            file.starts_with(&result.mod_dir),
            "{} not remapped",
            file.display()
        );
        assert!(file.is_file());
    }
    let english = result.mod_dir.join("data/config/gui/texts_english.xml");
    let document = parse_file(&english);
    let root = document.root_element().unwrap();
    assert_eq!(document.name(root), Some("ModOps"));
    let modop = document.child_elements(root).next().unwrap();
    assert_eq!(document.attr(modop, "Type").as_deref(), Some("add"));
    assert_eq!(
        document.attr(modop, "Path").as_deref(),
        Some("/TextExport/Texts")
    );
    assert_eq!(
        text_entries(&document),
        vec![
            ("1400001001".to_owned(), "Brick Chain".to_owned()),
            ("1400001000".to_owned(), "Test Factory".to_owned()),
            ("1400001002".to_owned(), "A test factory".to_owned()),
        ]
    );
    // All eleven files contain the same entries (SAVELANGUAGES contract).
    let baseline = fs::read(&english).unwrap();
    for file in &result.languages.files {
        assert_eq!(fs::read(file).unwrap(), baseline, "{}", file.display());
    }

    // --- assets.xml output order and content -----------------------------
    let assets_path = result.assets_xml_path();
    let assets = parse_file(&assets_path);
    let ops = modops_of(&assets);
    let templates: Vec<String> = ops
        .iter()
        .filter_map(|&op| path_text_of(&assets, op, &["Asset", "Template"]))
        .collect();
    // The pool-list and build-menu ModOps carry no <Asset>/<Template>; only the
    // asset, chain, two triggers and the reset register contribute templates.
    assert_eq!(
        templates,
        vec![
            "FactoryBuilding7",
            "ProductionChain",
            "Trigger",
            "Trigger",
            "Trigger"
        ]
    );
    assert_eq!(ops.len(), 7);

    // (0) editor asset + ModTool block
    assert_eq!(assets.attr(ops[0], "GUID").as_deref(), Some("100451"));
    assert_eq!(
        assets.attr(ops[0], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        asset_guid_of(&assets, ops[0]).as_deref(),
        Some("1400001000")
    );
    let modtool = {
        let asset = assets.find_path(ops[0], &["Asset"]).unwrap();
        let children: Vec<String> = assets
            .child_elements(asset)
            .filter_map(|child| assets.name(child).map(str::to_owned))
            .collect();
        assert_eq!(
            children.last().map(String::as_str),
            Some("ModTool"),
            "{children:?}"
        );
        assets.child(asset, "ModTool").unwrap()
    };
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolVersion"]).as_deref(),
        Some("24.10.2022")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolMenu"]).as_deref(),
        Some("prev;112790;1010207;1")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolTrigger"]).as_deref(),
        Some("1;1010266;1;1010266;1;;;;")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolRegions"]).as_deref(),
        Some("Moderate")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolAuthor"]).as_deref(),
        Some("Test Author")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolTiers"]).as_deref(),
        Some(vec!["0"; 14].join(";").as_str())
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolProductionChain"]).as_deref(),
        Some("1400001001")
    );
    assert_eq!(
        path_text_of(&assets, modtool, &["ModToolEffectList"]).as_deref(),
        Some("112790")
    );
    assert_ne!(
        path_text_of(&assets, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        None
    );

    // (1) OUTPUTPRODUCTIONCHAIN
    assert_eq!(assets.attr(ops[1], "GUID").as_deref(), Some("500029"));
    assert_eq!(
        assets.attr(ops[1], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        path_text_of(
            &assets,
            ops[1],
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("1400001000")
    );
    assert_eq!(
        path_text_of(&assets, ops[1], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400001001")
    );
    assert_eq!(
        path_text_of(
            &assets,
            ops[1],
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/modgraphics/icons/icon_test_factory.png")
    );
    let tier1 = assets
        .find_path(ops[1], &["Asset", "Values", "ProductionChain", "Tier1"])
        .expect("Tier1 element");
    let tier1_item = assets.child_elements(tier1).next().unwrap();
    assert_eq!(
        path_text_of(&assets, tier1_item, &["Building"]).as_deref(),
        Some("1010192")
    );
    let tier2 = assets.child(tier1_item, "Tier2").unwrap();
    let tier2_item = assets.child_elements(tier2).next().unwrap();
    assert_eq!(
        path_text_of(&assets, tier2_item, &["Building"]).as_deref(),
        Some("1010207")
    );
    let tier3 = assets.child(tier2_item, "Tier3").unwrap();
    let tier3_item = assets.child_elements(tier3).next().unwrap();
    assert_eq!(
        path_text_of(&assets, tier3_item, &["Building"]).as_deref(),
        Some("1010205")
    );

    // (2) OUTPUTPOOLLISTS
    assert_eq!(assets.attr(ops[2], "Type").as_deref(), Some("add"));
    assert_eq!(assets.attr(ops[2], "GUID").as_deref(), Some("112790"));
    assert_eq!(
        assets.attr(ops[2], "Path").as_deref(),
        Some("/Values/ItemEffectTargetPool/EffectTargetGUIDs")
    );
    assert_eq!(
        path_text_of(&assets, ops[2], &["Item", "GUID"]).as_deref(),
        Some("1400001000")
    );

    // (3) OUTPUTBUILDMENU: original menu (< base) receives the CHAIN GUID.
    assert_eq!(
        assets.attr(ops[3], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(assets.attr(ops[3], "GUID").as_deref(), Some("112790"));
    let menu_path = assets.attr(ops[3], "Path").unwrap().into_owned();
    assert!(
        menu_path.starts_with(
            "/Values/ConstructionCategory/BuildingList/Item[Building='1010207' or (position()=1 "
        ),
        "{menu_path}"
    );
    assert_eq!(
        path_text_of(&assets, ops[3], &["Item", "Building"]).as_deref(),
        Some("1400001001")
    );

    // (4)+(5) OUTPUTTRIGGERS: unhide then unlock, allocated 1400000000/1.
    let allocated: Vec<String> = result
        .allocated_guids()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(allocated, vec!["1400000000", "1400000001", "1400000002"]);
    for (index, expected_role) in [(4usize, "UnhideAssets"), (5usize, "UnlockAssets")] {
        let op = ops[index];
        assert_eq!(assets.attr(op, "Type").as_deref(), Some("addNextSibling"));
        assert_eq!(assets.attr(op, "GUID").as_deref(), Some("130248"));
        assert_eq!(
            path_text_of(&assets, op, &["Asset", "Template"]).as_deref(),
            Some("Trigger")
        );
        let expected_guid = if index == 4 {
            "1400000000"
        } else {
            "1400000001"
        };
        assert_eq!(
            path_text_of(&assets, op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
            Some(expected_guid)
        );
        assert_eq!(
            path_text_of(&assets, op, &["Asset", "Values", "Standard", "Name"]).as_deref(),
            Some("MOD Trigger")
        );
        assert_eq!(
            path_text_of(
                &assets,
                op,
                &["Asset", "Values", "Trigger", "TriggerCondition", "Template"]
            )
            .as_deref(),
            Some("ConditionEvent")
        );
        assert_eq!(
            path_text_of(
                &assets,
                op,
                &[
                    "Asset",
                    "Values",
                    "Trigger",
                    "TriggerCondition",
                    "Values",
                    "ConditionEvent",
                    "ConditionEvent"
                ]
            )
            .as_deref(),
            Some("ObjectBuilt")
        );
        assert_eq!(
            path_text_of(
                &assets,
                op,
                &[
                    "Asset",
                    "Values",
                    "Trigger",
                    "TriggerCondition",
                    "Values",
                    "ConditionEvent",
                    "ContextAsset"
                ]
            )
            .as_deref(),
            Some("1010266")
        );
        let action = assets
            .find_path(
                op,
                &[
                    "Asset",
                    "Values",
                    "Trigger",
                    "TriggerActions",
                    "Item",
                    "TriggerAction",
                    "Values",
                    "ActionUnlockAsset",
                    expected_role,
                ],
            )
            .unwrap_or_else(|| panic!("missing {expected_role} action block"));
        let items: Vec<String> = assets
            .children_named(action, "Item")
            .filter_map(|item| path_text_of(&assets, item, &["Asset"]))
            .collect();
        assert_eq!(items, vec!["1400001000".to_owned()]);
    }
    let generation = result
        .rendered
        .trigger_generation
        .as_ref()
        .expect("trigger generation");
    assert_eq!(generation.triggers.len(), 2);
    let menu = result.build_menu().expect("build-menu output");
    assert_eq!(menu.menu_string, "prev;112790;1010207;1");
    assert!(menu.xml.contains("addPrevSibling"));
    assert_eq!(result.rendered.registry.len(), factory_registry().len() + 3);
    assert!(
        result
            .rendered
            .registry
            .contains(Guid::parse("1400000000").unwrap())
    );
    assert!(
        result
            .rendered
            .registry
            .contains(Guid::parse("1400000002").unwrap())
    );

    // (6) XML_OUTPUTTRIGGERRESET: registers both trigger assets.
    let reset = ops[6];
    assert_eq!(
        assets.attr(reset, "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(assets.attr(reset, "GUID").as_deref(), Some("130248"));
    assert_eq!(
        path_text_of(&assets, reset, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000002")
    );
    assert_eq!(
        path_text_of(&assets, reset, &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Register")
    );
    let mut register_assets: Vec<String> = assets
        .descendants_named(reset, "TriggerAsset")
        .filter_map(|node| {
            assets
                .text_content(node)
                .map(|value| value.trim().to_owned())
        })
        .collect();
    register_assets.sort();
    assert_eq!(register_assets, vec!["1400000000", "1400000001"]);

    // --- production chain wrapper in EditorFiles/_tAll --------------------
    let chain_record = result.rendered.chain.as_ref().expect("chain outcome");
    assert_eq!(chain_record.chain_guid, "1400001001");
    assert_eq!(chain_record.template, "chain_add.xml");
    let wrapper = chain_record.t_all_file.clone();
    assert_eq!(
        wrapper.file_name().unwrap().to_string_lossy(),
        "1400001001 [ PC Test Factory_MOD].xml"
    );
    let wrapper_doc = parse_file(&wrapper);
    let wrapper_ops = modops_of(&wrapper_doc);
    assert_eq!(wrapper_ops.len(), 1);
    assert_eq!(
        wrapper_doc.attr(wrapper_ops[0], "GUID").as_deref(),
        Some("500029")
    );
    assert_eq!(
        path_text_of(
            &wrapper_doc,
            wrapper_ops[0],
            &["Asset", "Values", "ProductionChain", "Building"]
        )
        .as_deref(),
        Some("1400001000")
    );

    // --- MAKEJSON ---------------------------------------------------------
    let modinfo = result.modinfo.as_ref().expect("modinfo report");
    assert_eq!(modinfo.path, result.mod_dir.join("modinfo.json"));
    assert_eq!(modinfo.info.version, "1.0.0");
    assert_eq!(
        modinfo.info.mod_id,
        "modtool_test_factory_aw_1400001000_1400001001"
    );
    // OBJTOLANGDICT maps the chain GUID to the object name, so the description
    // of a chain-carrying mod lists the object name twice (legacy behavior).
    assert_eq!(
        modinfo.info.description.english.as_deref(),
        Some("Test Factory,Test Factory")
    );
    assert_eq!(
        modinfo.info.category.english.as_deref(),
        Some("FactoryBuilding7,ProductionChain,Trigger,Trigger,Trigger")
    );
    assert_eq!(modinfo.info.mod_name.english, "test_factory_aw");
    assert_eq!(modinfo.info.creator_name, "Test Author");
    let parsed_json: serde_json::Value = serde_json::from_str(&read_text(&modinfo.path))
        .expect("generated modinfo.json is valid JSON");
    assert_eq!(
        parsed_json["ModID"],
        "modtool_test_factory_aw_1400001000_1400001001"
    );
    assert_eq!(
        parsed_json["Category"]["German"],
        "FactoryBuilding7,ProductionChain,Trigger,Trigger,Trigger"
    );
    assert_eq!(
        parsed_json["Description"]["French"],
        "Test Factory,Test Factory"
    );

    // --- AUTOINSTALL ------------------------------------------------------
    let install = result.install.as_ref().expect("install outcome");
    assert_eq!(install.action, InstallAction::Install);
    assert!(!install.dry_run);
    assert_eq!(
        install.target,
        layout
            .new_mods_dir
            .parent()
            .unwrap()
            .join("game/mods/_test_factory_aw")
    );
    assert_eq!(
        fs::read(
            install
                .target
                .join("data/config/export/main/asset/assets.xml")
        )
        .unwrap(),
        fs::read(&assets_path).unwrap()
    );
    assert!(install.target.join("modinfo.json").is_file());
    assert!(
        install
            .target
            .join("data/modgraphics/icons/icon_test_factory.png")
            .is_file()
    );
}
