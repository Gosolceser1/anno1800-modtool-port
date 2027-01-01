use super::*;

// ---------------------------------------------------------------------------
// Real retail full export
// ---------------------------------------------------------------------------

fn retag_real_asset(block: &str, new_guid: &str, new_desc: &str, new_name: &str) -> String {
    let standard = block.find("<Standard>").expect("<Standard> in real asset");
    let guid_start = block[standard..].find("<GUID>").unwrap() + standard + "<GUID>".len();
    let guid_end = block[guid_start..].find("</GUID>").unwrap() + guid_start;
    let original_guid = block[guid_start..guid_end].to_owned();
    let mut output = block.replacen(
        &format!("<GUID>{original_guid}</GUID>"),
        &format!("<GUID>{new_guid}</GUID>"),
        1,
    );
    let desc_start = output.find("<InfoDescription>").unwrap() + "<InfoDescription>".len();
    let desc_end = output[desc_start..].find("</InfoDescription>").unwrap() + desc_start;
    let original_desc = output[desc_start..desc_end].to_owned();
    output = output.replacen(
        &format!("<InfoDescription>{original_desc}</InfoDescription>"),
        &format!("<InfoDescription>{new_desc}</InfoDescription>"),
        1,
    );
    let name_start = output.find("<Name>").unwrap() + "<Name>".len();
    let name_end = output[name_start..].find("</Name>").unwrap() + name_start;
    let original_name = output[name_start..name_end].to_owned();
    output = output.replacen(
        &format!("<Name>{original_name}</Name>"),
        &format!("<Name>{new_name}</Name>"),
        1,
    );
    output
}

#[test]
fn real_retail_item_build_mod_end_to_end() {
    let Some(retail) = retail_live() else {
        return;
    };
    let assets_xml = retail.join("data/config/export/main/asset/assets.xml");
    let Some(block) = extract_real_assets(&assets_xml, "GuildhouseItem", 1) else {
        return;
    };
    // xtract_real_assets wraps the blocks in <Assets> for the splitter; the
    // export needs the bare <Asset> subtree.
    let inner_start = block.find("<Asset>").unwrap();
    let inner_end = block.rfind("</Asset>").unwrap() + "</Asset>".len();
    let real_item = retag_real_asset(
        &block[inner_start..inner_end],
        "1400001900",
        "1400001901",
        "Real Retail Item",
    );
    assert!(real_item.contains("<Template>GuildhouseItem</Template>"));
    assert!(real_item.contains("<GUID>1400001900</GUID>"));
    assert!(real_item.contains("<InfoDescription>1400001901</InfoDescription>"));
    assert!(real_item.contains("<Allocation>HarborOffice</Allocation>"));

    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    write_file(
        &app.join("modgraphics/data/graphics/test/model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>1</ADJUST_TO_TERRAIN_HEIGHT>\n</Model>\n",
    );
    write_file(
        &app.join("modgraphics/data/graphics/test/model.ifo"),
        b"<Info>\n  <Foo>bar</Foo>\n</Info>\n",
    );
    let icon = temp.path().join("icon.png");
    write_file(&icon, ICON_BYTES);

    let mut registry = GuidRegistry::with_legacy_reservations();
    for guid in ["1400001900", "1400001901"] {
        registry.insert_str(guid, "test fixture").unwrap();
    }
    // SAVEITEM uses the item anchor 191388 for new assets (56365-56369).
    let save = save_with_asset_anchor("1400001900", &real_item, "191388");
    let mut request = ExportRequest::new(
        layout.clone(),
        LegacyEditor::Item,
        "Real Retail Item",
        "1400001900",
    )
    .with_description("Real retail item description", "1400001901")
    .with_region("Moderate")
    .with_save_xml(save)
    .with_names(NameTable::from_pairs([("1400001900", "Real Retail Item")]))
    .with_guid_registry(registry)
    .with_icon(&icon)
    .with_model(ModelRequest::new("data/graphics/test/model.cfg"))
    .with_languages(LanguagesRequest::new(dictionary(&[
        ("1400001900", "Real Retail Item"),
        ("1400001901", "Real retail item description"),
    ])))
    .with_modinfo(ModInfoRequest::default());
    request.outputs = ExportOutputs {
        build_menu: Some(BuildMenuList {
            rows: vec![BuildMenuRow {
                menu_name: "Harbour".to_owned(),
                position_label: "before".to_owned(),
                object_name: "Anchor".to_owned(),
                menu_id: "112790".to_owned(),
                position_id: "192450".to_owned(),
                mode: InsertMode::Before,
                emergency_position: 1,
            }],
        }),
        triggers: Some(TriggerExportRequest {
            state: TriggerState::default(),
            options: TriggerOutputOptions::default(),
            names: trigger_names(&[("1400001900", "Real Retail Item")]),
        }),
        create_reset_trigger: true,
        ..ExportOutputs::default()
    };

    let result = build_mod(&request).unwrap();
    assert_eq!(result.folder_name, "_real_retail_item");
    assert_eq!(
        result.mod_dir,
        layout.new_mods_dir.join("_real_retail_item")
    );
    assert!(result.install.is_none());
    // Allocated: always-true trigger 1400000000, reset trigger 1400000001.
    assert_eq!(
        result
            .allocated_guids()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["1400000000", "1400000001"]
    );

    // --- assets.xml: real fields + build menu + trigger + reset + ModTool ---
    let assets = parse_file(&result.assets_xml_path());
    let ops = modops_of(&assets);
    assert_eq!(ops.len(), 4, "{:?}", ops.len());
    assert_eq!(assets.attr(ops[0], "GUID").as_deref(), Some("191388"));
    assert_eq!(
        assets.attr(ops[0], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "Template"]).as_deref(),
        Some("GuildhouseItem")
    );
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400001900")
    );
    assert_eq!(
        path_text_of(&assets, ops[0], &["Asset", "Values", "Standard", "Name"]).as_deref(),
        Some("Real Retail Item")
    );
    assert_eq!(
        path_text_of(
            &assets,
            ops[0],
            &["Asset", "Values", "Standard", "InfoDescription"]
        )
        .as_deref(),
        Some("1400001901")
    );
    // Genuine retail fields survived the export pipeline.
    let raw = result.assets_xml();
    assert!(raw.contains("<Allocation>HarborOffice</Allocation>"));
    assert!(raw.contains("<FactoryUpgrade>"));
    assert!(raw.contains("<ItemEffect>"));
    assert!(raw.contains("<ExpeditionAttribute>"));
    assert!(raw.contains("<ModTool>"));

    // Build-menu ModOp for an original menu without chain -> object GUID.
    assert_eq!(assets.attr(ops[1], "GUID").as_deref(), Some("112790"));
    assert_eq!(
        assets.attr(ops[1], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(
        path_text_of(&assets, ops[1], &["Item", "Building"]).as_deref(),
        Some("1400001900")
    );

    // Always-true trigger + its reset register.
    assert_eq!(
        path_text_of(
            &assets,
            ops[2],
            &["Asset", "Values", "Trigger", "TriggerCondition", "Template"]
        )
        .as_deref(),
        Some("ConditionAlwaysTrue")
    );
    assert_eq!(
        path_text_of(&assets, ops[2], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000000")
    );
    assert_eq!(
        path_text_of(&assets, ops[3], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
    let reset_assets: Vec<String> = assets
        .descendants_named(ops[3], "TriggerAsset")
        .filter_map(|node| {
            assets
                .text_content(node)
                .map(|value| value.trim().to_owned())
        })
        .collect();
    assert_eq!(reset_assets, vec!["1400000000"]);

    // --- modinfo.json: category pattern matches the shipped trigger mod -----
    let modinfo = result.modinfo.as_ref().expect("modinfo written");
    assert_eq!(modinfo.info.mod_id, "modtool_real_retail_item_1400001900");
    assert_eq!(
        modinfo.info.description.english.as_deref(),
        Some("Real Retail Item")
    );
    assert_eq!(
        modinfo.info.category.english.as_deref(),
        Some("GuildhouseItem,Trigger,Trigger")
    );
    assert_eq!(modinfo.info.mod_name.english, "real_retail_item");
    let json: serde_json::Value = serde_json::from_str(&read_text(&modinfo.path)).unwrap();
    assert_eq!(json["ModID"], "modtool_real_retail_item_1400001900");
    assert_eq!(
        json["Category"]["English"],
        "GuildhouseItem,Trigger,Trigger"
    );

    // --- translations, tag, icon, model, chain wrapper ----------------------
    let english = parse_file(&result.mod_dir.join("data/config/gui/texts_english.xml"));
    assert_eq!(
        text_entries(&english),
        vec![
            ("1400001900".to_owned(), "Real Retail Item".to_owned()),
            (
                "1400001901".to_owned(),
                "Real retail item description".to_owned()
            ),
        ]
    );
    assert_eq!(result.tag_contents, "[ModTool]\r\nItem\r\n");
    assert!(
        result
            .mod_dir
            .join("data/modgraphics/icons/icon_real_retail_item.png")
            .is_file()
    );
    let model = result.model.as_ref().expect("model report");
    assert!(model.build_blocker_added);
    assert!(read_text(model.ifo_destination.as_ref().unwrap()).contains("<BuildBlocker>"));
    // No production chain was requested: no _tAll chain wrapper.
    let t_all_entries: Vec<String> = fs::read_dir(app.join("EditorFiles/_tAll"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(t_all_entries.is_empty(), "{t_all_entries:?}");
    // The generated folder is a valid legacy mod folder for the installer.
    let store = modtool_mods::ModStore::new(temp.path().join("check/mods"));
    let outcome = store
        .install(&modtool_mods::InstallRequest::new(&result.mod_dir))
        .unwrap();
    assert_eq!(outcome.action, InstallAction::Install);
}
