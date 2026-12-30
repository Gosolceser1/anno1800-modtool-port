use super::*;

// ---------------------------------------------------------------------------
// Real editor: Crown Falls replacement and reset
// ---------------------------------------------------------------------------

#[test]
fn real_editor_trelawney_toggle_and_reset_all_custom_sessions() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping trelawney/reset test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    assert!(!editor.replace_trelawney);
    let enabled = editor.set_replace_trelawney(true).expect("enable");
    assert!(enabled.enabled && enabled.modop_appended);
    assert_eq!(enabled.copied_files.len(), 3);
    let asset = read_xml(&layout.asset_path());
    assert_eq!(
        select(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Template"
        ),
        "MapTemplate"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Values/MapTemplate/TemplateRegion"
        ),
        "Moderate"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Values/MapTemplate/TemplateFilename"
        ),
        "mods/[Sessions] ModTool/data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/moderate_c_01.a7t"
    );
    let trelawney_dir = layout
        .session_mod_dir()
        .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01");
    assert!(trelawney_dir.join("moderate_c_01.a7t").is_file());
    assert!(editor.replace_trelawney);

    // Disabling removes the dlc01 tree and the ModOp.
    let disabled = editor.set_replace_trelawney(false).expect("disable");
    assert!(!disabled.enabled);
    assert!(!trelawney_dir.exists());
    let asset = read_xml(&layout.asset_path());
    assert!(
        xml_select_value(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Template"
        )
        .expect("select")
        .is_none()
    );

    // Create a custom session, then reset everything.
    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Reset Me".to_owned(),
        region: SessionRegion::Colony01,
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7".to_owned(),
        layout: Some("Cuba Libre".to_owned()),
    };
    let added = editor
        .add_session(&mut registry, MapPixel::new(700, 200), &selection)
        .expect("add");
    let guid = added.guid.clone();
    assert_eq!(
        editor.session_region(&guid).expect("region"),
        Some("Colony01".to_owned())
    );
    assert_eq!(editor.flag_icon(&guid), "flag_colony01.bmp");
    assert!(layout.session_mod_dir().join("data/config").exists());
    assert!(
        !layout.asset_path().exists() || read_xml(&layout.asset_path()).root_element().is_some()
    );

    // Restore a second editor from disk to confirm the session is persisted
    // in the asset/texts before reset.
    let close = editor.close(true).expect("close");
    assert!(close.saved);
    let mut reopened = WorldMapEditor::open(layout.clone(), base_names()).expect("reopen");
    assert_eq!(reopened.sessions().len(), 22);
    assert_eq!(
        reopened
            .sessions()
            .iter()
            .find(|row| row.guid == guid)
            .map(|row| row.display_name.as_str()),
        Some("Reset Me")
    );

    let ok_bytes = fs::read(layout.ok_path()).expect("ok");
    let report = reopened.reset_all_custom_sessions().expect("reset");
    assert_eq!(report.removed_custom_sessions, vec![guid.clone()]);
    assert!(report.restored_fc);
    assert_eq!(
        fs::read(layout.fc_path()).expect("fc"),
        ok_bytes,
        "BTRESET copies world_map_01.ok over world_map_01.fc"
    );
    for relative in ["data/config", "data/modgraphics", "data/sessions"] {
        assert!(
            !layout.session_mod_dir().join(relative).exists(),
            "{relative} must be removed by reset"
        );
        assert!(
            report
                .removed_paths
                .iter()
                .any(|path| path.ends_with(Path::new(relative)))
        );
    }
    assert!(!layout.asset_path().exists());
    assert_eq!(reopened.sessions().len(), 21);
    assert!(reopened.sessions().iter().all(|row| row.guid != guid));
    assert!(!reopened.changed);
    assert!(reopened.connections().is_empty());
    assert_eq!(reopened.session_region(&guid).expect("region"), None);
    let close = reopened.close(false).expect("close after reset");
    assert!(!close.restored);
    assert!(!layout.xml_path().exists());
    // The reset fc was already written from .ok; bytes still match.
    assert_eq!(fs::read(layout.fc_path()).expect("fc"), ok_bytes);
}
