use super::*;

#[test]
fn build_mod_writes_load_after_for_other_mod_asset() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let new_mods = temp.path().join("new_mods");
    let other = new_mods.join("other-mod");
    write_file(
        &other.join("data/config/export/main/asset/assets.xml"),
        r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000450</GUID><Name>Other</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &other.join("modinfo.json"),
        r#"{"Anno":7,"Version":"1.0.0","ModID":"other-mod-creator","Category":{"English":"Items"},"ModName":{"English":"Other"}}"#,
    );
    let layout = layout_for(&app, &new_mods);
    let save = save_with_asset(
        "1400000401",
        &asset_body("1400000401", "FactoryBuilding7", "Own Mod", "0"),
    )
    .replace(
        "</ModOps>",
        r#"<ModOp GUID='1400000450' Type="replace" Path="/Values/Standard/Name"><Name>Changed</Name></ModOp></ModOps>"#,
    );
    let request = ExportRequest::new(layout, LegacyEditor::Factory, "Own Mod", "1400000401")
        .with_save_xml(save)
        .with_modinfo(ModInfoRequest::default());
    let result = build_mod(&request).expect("build");
    let info = &result.modinfo.as_ref().expect("modinfo written").info;
    assert_eq!(info.load_after_ids, vec!["other-mod-creator".to_owned()]);
    assert_eq!(
        info.mod_dependencies,
        Some(serde_json::json!(["other-mod-creator"]))
    );
    let json: serde_json::Value =
        serde_json::from_str(&read_text(&result.modinfo.as_ref().unwrap().path)).unwrap();
    assert_eq!(
        json["LoadAfterIds"],
        serde_json::json!(["other-mod-creator"])
    );
    assert_eq!(
        json["ModDependencies"],
        serde_json::json!(["other-mod-creator"])
    );
}

#[test]
fn build_mod_merges_explicit_dependencies_and_late_phase() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let new_mods = temp.path().join("new_mods");
    let other = new_mods.join("late-mod");
    write_file(
        &other.join("data/config/export/main/asset/assets.xml"),
        r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000460</GUID><Name>Late</Name></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    write_file(
        &other.join("modinfo.json"),
        r#"{"Anno":7,"Version":"1.0.0","ModID":"late-mod-creator","Category":{"English":"Items"},"ModName":{"English":"Late"},"LoadAfterIds":["*"]}"#,
    );
    let layout = layout_for(&app, &new_mods);
    let save = save_with_asset(
        "1400000402",
        &asset_body("1400000402", "FactoryBuilding7", "Own Mod", "0"),
    )
    .replace(
        "</ModOps>",
        r#"<ModOp GUID='1400000460' Type="replace" Path="/Values/Standard/Name"><Name>Changed</Name></ModOp></ModOps>"#,
    );
    let request = ExportRequest::new(layout, LegacyEditor::Factory, "Own Mod", "1400000402")
        .with_save_xml(save)
        .with_modinfo(ModInfoRequest {
            mod_id: Some("my-custom-id".to_owned()),
            load_after_ids: vec!["explicit-mod".to_owned()],
            mod_dependencies: vec!["explicit-dep".to_owned()],
            ..ModInfoRequest::default()
        });
    let result = build_mod(&request).expect("build");
    let info = &result.modinfo.as_ref().expect("modinfo written").info;
    assert_eq!(info.mod_id, "my-custom-id");
    assert_eq!(
        info.load_after_ids,
        vec![
            "*".to_owned(),
            "explicit-mod".to_owned(),
            "late-mod-creator".to_owned()
        ]
    );
    assert_eq!(
        info.mod_dependencies,
        Some(serde_json::json!(["explicit-dep", "late-mod-creator"]))
    );
}
