use super::*;

// ---------------------------------------------------------------------------
// OUTPUTMODEL / XGETMODELSTRING
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// FIXMODEL
// ---------------------------------------------------------------------------

#[test]
fn fix_model_copies_cfg_ifo_and_builds_blocker() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let model_dir = app.join("modgraphics/data/graphics/test");
    write_file(
        &model_dir.join("model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>1</ADJUST_TO_TERRAIN_HEIGHT>\n  <X>1</X>\n</Model>\n",
    );
    write_file(
        &model_dir.join("model.ifo"),
        b"<Info>\n  <Foo>bar</Foo>\n</Info>\n<Trailing>kept</Trailing>\n",
    );
    write_file(&model_dir.join("texture.dds"), b"texture");

    let mod_dir = temp.path().join("mod");
    let request = ModelRequest {
        model_path: "data/graphics/test/model.cfg".to_owned(),
        dimensions: ModelDimensions::new(4.0, 6.0).unwrap(),
        zero_terrain_height: true,
        copy_graphics_folder: false,
        add_build_blocker: true,
    };
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(report.copied_cfg && report.copied_ifo);
    assert_eq!(report.terrain_height_zeroed, 1);
    assert!(report.build_blocker_added);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        report.cfg_destination,
        Some(mod_dir.join("data/graphics/test/model.cfg"))
    );
    assert_eq!(
        report.ifo_destination,
        Some(mod_dir.join("data/graphics/test/model.ifo"))
    );

    let cfg = read_text(&mod_dir.join("data/graphics/test/model.cfg"));
    assert_eq!(
        cfg,
        "<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>\n  <X>1</X>\n</Model>\n"
    );
    let ifo = read_text(&mod_dir.join("data/graphics/test/model.ifo"));
    assert!(ifo.contains("  <BuildBlocker>\n"));
    assert!(ifo.contains("      <xf>2</xf>\n      <zf>3</zf>"));
    assert!(ifo.contains("      <xf>-2</xf>\n      <zf>3</zf>"));
    assert!(ifo.contains("      <xf>-2</xf>\n      <zf>-3</zf>"));
    assert!(ifo.contains("      <xf>2</xf>\n      <zf>-3</zf>"));
    // Fix: everything after </Info> is preserved; the blocker goes before it.
    assert!(ifo.contains("</BuildBlocker>\n</Info>\n<Trailing>kept</Trailing>\n"));
    assert!(!mod_dir.join("data/graphics/test/texture.dds").exists());

    // Existing <BuildBlocker> is respected.
    write_file(
        &model_dir.join("model.ifo"),
        b"<Info>\n  <BuildBlocker>\n    <Position/>\n  </BuildBlocker>\n</Info>\n",
    );
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(!report.build_blocker_added);
    let ifo = read_text(&mod_dir.join("data/graphics/test/model.ifo"));
    assert_eq!(ifo.matches("<BuildBlocker>").count(), 1);

    // Vehicle never gets a generated BuildBlocker (53315–53354 rule).
    write_file(&model_dir.join("model.ifo"), b"<Info>\n  <Foo/>\n</Info>\n");
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Vehicle).unwrap();
    assert!(!report.build_blocker_added);
    assert!(!read_text(&mod_dir.join("data/graphics/test/model.ifo")).contains("BuildBlocker"));
}

#[test]
fn fix_model_variants_and_missing_inputs() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let model_dir = app.join("modgraphics/data/graphics/test");
    write_file(
        &model_dir.join("model.cfg"),
        b"<Model>\n  <ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>\r\n</Model>\n",
    );
    write_file(
        &model_dir.join("model.ifo"),
        b"<Info>\r\n  <Foo/>\r\n</Info>\r\n",
    );
    write_file(&model_dir.join("texture.dds"), b"texture");

    // Half dimensions format as 1.5 / -1.5 and CRLF files get CRLF output.
    let mod_dir = temp.path().join("mod");
    let request = ModelRequest {
        model_path: "data\\graphics\\test\\model.cfg".to_owned(),
        dimensions: ModelDimensions::default(),
        zero_terrain_height: true,
        copy_graphics_folder: true,
        add_build_blocker: true,
    };
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(report.copied_graphics_folder);
    assert_eq!(report.graphics_files_copied, 3);
    assert!(mod_dir.join("data/graphics/test/texture.dds").is_file());
    assert_eq!(report.terrain_height_zeroed, 1);
    let ifo = read_text(&mod_dir.join("data/graphics/test/model.ifo"));
    assert!(ifo.contains("      <xf>1.5</xf>\r\n      <zf>1.5</zf>"));
    assert!(ifo.contains("      <xf>-1.5</xf>\r\n      <zf>-1.5</zf>"));

    // Missing source .cfg: a warning, no empty .cfg written (original wrote an
    // empty file from an empty FileReadToArray result).
    let missing_mod = temp.path().join("missing_mod");
    let mut missing = request.clone();
    missing.model_path = "data/graphics/nope/none.cfg".to_owned();
    let report = fix_model(&layout, &missing_mod, &missing, LegacyEditor::Factory).unwrap();
    assert!(!report.copied_cfg && !report.copied_ifo);
    assert!(!missing_mod.join("data/graphics/nope/none.cfg").exists());
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("missing"))
    );

    // Missing .ifo: .cfg is copied and a warning is returned.
    write_file(&model_dir.join("only.cfg"), b"<Model/>");
    let mut only_cfg = request.clone();
    only_cfg.model_path = "data/graphics/test/only.cfg".to_owned();
    only_cfg.copy_graphics_folder = false;
    let mod_only = temp.path().join("only_mod");
    let report = fix_model(&layout, &mod_only, &only_cfg, LegacyEditor::Factory).unwrap();
    assert!(report.copied_cfg && !report.copied_ifo);
    assert!(mod_only.join("data/graphics/test/only.cfg").is_file());
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains(".ifo"))
    );

    // .ifo without </Info>: no blocker, warning, file copied unchanged.
    write_file(&model_dir.join("model.ifo"), b"<Info>\n  <Foo/>\n");
    let report = fix_model(&layout, &mod_dir, &request, LegacyEditor::Factory).unwrap();
    assert!(!report.build_blocker_added);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("</Info>"))
    );

    // Unsafe model path escapes are rejected.
    let mut unsafe_model = request.clone();
    unsafe_model.model_path = "../../evil.cfg".to_owned();
    let error = fix_model(&layout, &mod_dir, &unsafe_model, LegacyEditor::Factory).unwrap_err();
    assert!(matches!(error, ExportError::UnsafePath { .. }));
}

// ---------------------------------------------------------------------------
// SAVEMODTOOLDATA
// ---------------------------------------------------------------------------

#[test]
fn modtool_xml_covers_editor_modes() {
    let data = ModToolData {
        version: Some("24.10.2022".to_owned()),
        menu_string: Some("prev;112790;1010207;1".to_owned()),
        trigger_state: Some(begin_trigger_state()),
        regions: Some("Moderate;Arctic".to_owned()),
        author: Some("Test Author".to_owned()),
        product_lists: vec![("112790".to_owned(), "1".to_owned())],
        effect_lists: vec!["112790".to_owned(), "112791".to_owned()],
        tiers: Some(vec!["1010207".to_owned(), String::new()]),
        production_chain: Some("1400001001".to_owned()),
        item_harbour_activity: vec!["500001".to_owned()],
        item_origins: vec![("123536".to_owned(), "50".to_owned())],
        item_craftable: Some((true, false)),
    };
    let product = modtool_xml(LegacyEditor::Product, &data, "Fallback");
    assert!(product.starts_with("<ModTool>\n"));
    assert!(product.ends_with("</ModTool>"));
    assert!(product.contains("<ModToolVersion>24.10.2022</ModToolVersion>"));
    assert!(product.contains("<ModToolMenu>prev;112790;1010207;1</ModToolMenu>"));
    assert!(product.contains("<ModToolTrigger>1;1010266;1;1010266;1;;;;</ModToolTrigger>"));
    assert!(product.contains("<ModToolRegions>Moderate;Arctic</ModToolRegions>"));
    assert!(product.contains("<ModToolAuthor>Test Author</ModToolAuthor>"));
    assert!(product.contains("<ModToolProductList>112790;1</ModToolProductList>"));
    assert!(!product.contains("ModToolEffectList"));
    assert!(!product.contains("ModToolTiers"));

    let factory = modtool_xml(LegacyEditor::Factory, &data, "Fallback");
    assert!(factory.contains("<ModToolTiers>1010207;0</ModToolTiers>"));
    assert!(factory.contains("<ModToolProductionChain>1400001001</ModToolProductionChain>"));
    assert!(factory.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));
    assert!(!factory.contains("ModToolProductList"));

    let farm = modtool_xml(LegacyEditor::Farm, &data, "Fallback");
    assert!(farm.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));
    assert!(!farm.contains("ModToolTiers"));
    let public = modtool_xml(LegacyEditor::Public, &data, "Fallback");
    assert!(public.contains("<ModToolEffectList>112790;112791</ModToolEffectList>"));

    let item = modtool_xml(LegacyEditor::Item, &data, "Fallback");
    assert!(item.contains("<ModToolItemHarbourActivity>500001</ModToolItemHarbourActivity>"));
    assert!(item.contains("<ModToolItemOrigin>123536;50</ModToolItemOrigin>"));
    assert!(item.contains("<ModToolItemCraftable>1;0</ModToolItemCraftable>"));

    let vehicle = modtool_xml(LegacyEditor::Vehicle, &data, "Fallback");
    assert!(vehicle.contains("<ModToolMenu>prev;112790;1010207;1</ModToolMenu>"));
    assert!(!vehicle.contains("ModToolEffectList"));

    // Defaults: 14 zero tiers for a factory, 0;0 craftable for an item, author
    // fallback and the default always-true trigger string.
    let empty = ModToolData::default();
    let factory = modtool_xml(LegacyEditor::Factory, &empty, "Fallback Author");
    let expected_tiers = vec!["0"; 14].join(";");
    assert!(factory.contains(&format!("<ModToolTiers>{expected_tiers}</ModToolTiers>")));
    assert!(factory.contains("<ModToolAuthor>Fallback Author</ModToolAuthor>"));
    assert!(factory.contains("<ModToolTrigger>3;;;;;;;;</ModToolTrigger>"));
    let item = modtool_xml(LegacyEditor::Item, &empty, "Fallback Author");
    assert!(item.contains("<ModToolItemCraftable>0;0</ModToolItemCraftable>"));
    // No menu/version/regions when empty.
    assert!(!item.contains("ModToolMenu"));
    assert!(!item.contains("ModToolVersion"));
    assert!(!item.contains("ModToolRegions"));

    // XML escaping in values.
    let escaped = modtool_xml(
        LegacyEditor::Product,
        &ModToolData {
            author: Some("A & B <C>".to_owned()),
            ..ModToolData::default()
        },
        "",
    );
    assert!(escaped.contains("<ModToolAuthor>A &amp; B &lt;C&gt;</ModToolAuthor>"));
    assert!(parse_text(&escaped).root_element().is_some());
}

#[test]
fn write_modtool_data_replaces_existing_block() {
    let save = factory_save();
    let data = ModToolData {
        version: Some("24.10.2022".to_owned()),
        author: Some("Test Author".to_owned()),
        regions: Some("Moderate".to_owned()),
        production_chain: Some("1400001001".to_owned()),
        ..ModToolData::default()
    };
    let updated =
        write_modtool_data(&save, LegacyEditor::Factory, &data, "Default Author").unwrap();
    let document = parse_text(&updated);
    let ops = modops_of(&document);
    assert_eq!(ops.len(), 1);
    let asset = document
        .find_path(ops[0], &["Asset"])
        .expect("asset element");
    let modtool = document.child(asset, "ModTool").expect("ModTool child");
    assert_eq!(
        path_text_of(&document, modtool, &["ModToolAuthor"]).as_deref(),
        Some("Test Author")
    );
    assert_eq!(
        path_text_of(&document, modtool, &["ModToolProductionChain"]).as_deref(),
        Some("1400001001")
    );
    assert_eq!(
        path_text_of(&document, modtool, &["ModToolTrigger"]).as_deref(),
        Some("3;;;;;;;;")
    );
    // Running it again replaces instead of duplicating the block.
    let again =
        write_modtool_data(&updated, LegacyEditor::Factory, &data, "Default Author").unwrap();
    let document = parse_text(&again);
    let asset = document
        .find_path(modops_of(&document)[0], &["Asset"])
        .unwrap();
    assert_eq!(document.children_named(asset, "ModTool").count(), 1);
    // The rest of the asset is preserved (defect: the original only touched
    // the ModTool child).
    let value = path_text_of(
        &document,
        modops_of(&document)[0],
        &["Asset", "Values", "Standard", "Name"],
    );
    assert_eq!(value.as_deref(), Some("Test Factory"));
    // Missing ModOp/Asset is a structured error.
    assert!(matches!(
        write_modtool_data("<ModOps/>", LegacyEditor::Product, &data, "A"),
        Err(ExportError::InvalidInput(_))
    ));
}

// ---------------------------------------------------------------------------
// XMLADDFILE
// ---------------------------------------------------------------------------

fn modop_xml(guid: &str, name: &str) -> String {
    format!(
        "<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\"><Asset><Template>Item</Template><Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard></Values></Asset></ModOp>"
    )
}

#[test]
fn add_file_replaces_guids_and_appends_patch() {
    let base = format!(
        "<ModOps>\n  <!-- keep me -->\n  {}\n  {}\n</ModOps>\n",
        modop_xml("100", "Original B"),
        modop_xml("101", "Original C"),
    );
    let patch = format!(
        "<ModOps>\n  <!-- patch comment -->\n  {}\n  {}\n</ModOps>\n",
        modop_xml("100", "Replaced B"),
        modop_xml("200", "New D"),
    );
    let mut base_doc = parse_text(&base);
    let patch_doc = parse_text(&patch);
    let report = add_file_documents(&mut base_doc, &patch_doc).unwrap();
    assert!(!report.created_base);
    assert_eq!(report.removed_modops, 1);
    assert_eq!(report.appended_modops, 2);
    assert_eq!(report.appended_comments, 1);
    assert_eq!(report.patched_guids, vec!["100", "200"]);
    let document = parse_text(&report.base_xml);
    let ops = modops_of(&document);
    let guids: Vec<String> = ops
        .iter()
        .filter_map(|&op| asset_guid_of(&document, op))
        .collect();
    assert_eq!(guids, vec!["101", "100", "200"]);
    let names: Vec<String> = ops
        .iter()
        .filter_map(|&op| path_text_of(&document, op, &["Asset", "Values", "Standard", "Name"]))
        .collect();
    assert_eq!(names, vec!["Original C", "Replaced B", "New D"]);
    let xml = &report.base_xml;
    assert!(xml.contains("<!-- keep me -->"));
    assert!(xml.contains("<!-- patch comment -->"));
}

/// `SAVEITEM` 57235-57248: the item's mod contains the effect lists it uses.
#[test]
fn an_item_takes_its_own_effect_lists_along() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    write_file(
        &app.join("EditorFiles/_lEffectsMODs/1400000077 [my_list_MOD].xml"),
        "<ModOps>\r\n  <ModOp GUID=\"6000018\" Type=\"AddNextSibling\">\r\n    <Asset>\r\n      <Template>ItemEffectTargetPool</Template>\r\n      <Values>\r\n        <Standard>\r\n          <GUID>1400000077</GUID>\r\n          <Name>my_list</Name>\r\n        </Standard>\r\n      </Values>\r\n    </Asset>\r\n  </ModOp>\r\n</ModOps>",
    );
    let save = "<ModOps><ModOp GUID='191388' Type=\"addNextSibling\"><Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>1400001600</GUID><Name>Item</Name></Standard><ItemEffect><EffectTargets><Item><GUID>190677</GUID></Item><Item><GUID>1400000077</GUID></Item><Item><GUID>1400000088</GUID></Item></EffectTargets></ItemEffect></Values></Asset></ModOp></ModOps>";
    let request = |editor| {
        ExportRequest::new(layout.clone(), editor, "Item", "1400001600")
            .with_save_xml(save)
            .with_overwrite(OverwritePolicy::Replace)
    };
    let result = build_mod(&request(LegacyEditor::Item)).unwrap();
    let xml = read_text(&result.assets_xml_path());
    assert!(xml.ends_with(
        "    </Asset>\r\n  </ModOp>\r\n  <ModOp GUID=\"6000018\" Type=\"AddNextSibling\">\r\n    <Asset>\r\n      <Template>ItemEffectTargetPool</Template>\r\n      <Values>\r\n        <Standard>\r\n          <GUID>1400000077</GUID>\r\n          <Name>my_list</Name>\r\n        </Standard>\r\n      </Values>\r\n    </Asset>\r\n  </ModOp>\r\n</ModOps>\r\n"
    ), "{xml}");
    let texts = read_text(&result.mod_dir.join("data/config/gui/texts_german.xml"));
    assert!(texts.contains("<GUID>1400000077</GUID>") && texts.contains("<Text>my_list</Text>"));
    // Other editors have no such step.
    let result = build_mod(&request(LegacyEditor::Vehicle)).unwrap();
    assert!(!read_text(&result.assets_xml_path()).contains("6000018"));
}

#[test]
fn add_file_ignores_nested_standard_guids() {
    // Defect test: a base ModOp whose *nested* Standard/GUID equals the patch
    // asset GUID (e.g. a trigger asset inside another ModOp) must not be
    // deleted; the original `//ModOp[//Standard/GUID=...]` XPath did that.
    let base_xml = format!(
        "<ModOps>\n{}\n<ModOp GUID='500' Type=\"Replace\" Path=\"/\"><Asset><Values><Standard><GUID>500</GUID></Standard><Trigger><Standard><GUID>300</GUID></Standard></Trigger></Values></Asset></ModOp>\n</ModOps>\n",
        modop_xml("400", "Unrelated"),
    );
    let mut base_doc = parse_text(&base_xml);
    let patch_doc = parse_text(&format!("<ModOps>{}</ModOps>", modop_xml("300", "Patched")));
    let report = add_file_documents(&mut base_doc, &patch_doc).unwrap();
    assert_eq!(
        report.removed_modops, 0,
        "nested Standard/GUID must not delete ModOp 500"
    );
    assert_eq!(report.appended_modops, 1);
    let document = parse_text(&report.base_xml);
    let guids: Vec<String> = modops_of(&document)
        .iter()
        .filter_map(|&op| asset_guid_of(&document, op))
        .collect();
    assert_eq!(guids, vec!["400", "500", "300"]);

    // A patch without a <ModOps> root is rejected instead of looping forever.
    let mut fresh = parse_text("<ModOps/>");
    let bad_patch = parse_text("<Asset><Template>X</Template></Asset>");
    let error = add_file_documents(&mut fresh, &bad_patch).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)));
}
