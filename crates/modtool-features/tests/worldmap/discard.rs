use super::*;

// ---------------------------------------------------------------------------
// Discard / backup semantics (BTSAVECLOSE without save)
// ---------------------------------------------------------------------------

#[test]
fn discard_restores_fc_asset_texts_and_session_files() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping discard test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    let fc_original = fs::read(layout.fc_path()).expect("fc");
    let asset_after_open = layout.asset_path().exists();
    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Throw Away".to_owned(),
        region: SessionRegion::Moderate,
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7".to_owned(),
        layout: Some("Caligula".to_owned()),
    };
    let added = editor
        .add_session(&mut registry, MapPixel::new(300, 500), &selection)
        .expect("add");
    let guid = added.guid.clone();
    let session_dir = layout
        .session_mod_dir()
        .join("data/sessions/maps/throw_away");
    assert!(session_dir.join("throw_away.a7t").is_file());
    assert!(layout.asset_path().is_file());
    assert!(layout.session_mod_dir().join("modtool.tag").is_file());
    let text_before = text(&layout.texts_path("german"));
    assert!(text_before.contains(&guid));

    // Discard: fc and asset (.last) are restored; with the port fix, created
    // session files and texts are rolled back as well.
    let close = editor.close(false).expect("discard");
    assert!(close.restored);
    assert!(close.xml_removed);
    assert_eq!(
        fs::read(layout.fc_path()).expect("fc after discard"),
        fc_original
    );
    assert_eq!(layout.asset_path().exists(), asset_after_open);
    assert!(
        !session_dir.join("throw_away.a7t").exists(),
        "files created by a discarded session must be removed"
    );
    assert!(
        !layout
            .session_mod_dir()
            .join("data/modgraphics/throw_away.png")
            .exists()
    );
    assert!(!layout.session_mod_dir().join("data/config").exists());
    assert!(!layout.texts_path("german").exists());
    assert!(!layout.xml_path().exists());

    // Now save a real session, reopen, delete it, and discard: the deleted
    // files must come back so the restored asset is not left dangling.
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open 2");
    let mut registry = GuidRegistry::new();
    let added = editor
        .add_session(&mut registry, MapPixel::new(300, 500), &selection)
        .expect("add 2");
    let guid = added.guid.clone();
    let session_dir = layout
        .session_mod_dir()
        .join("data/sessions/maps/throw_away");
    assert!(session_dir.join("throw_away.a7t").is_file());
    let close = editor.close(true).expect("save 2");
    assert!(close.saved);
    let fc_with_session = fs::read(layout.fc_path()).expect("fc with session");
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open 3");
    assert_eq!(editor.sessions().len(), 22);
    let deleted = editor.delete_session(&guid, false).expect("delete");
    assert!(!deleted.session.removed_files.is_empty());
    assert!(!session_dir.join("throw_away.a7t").exists());
    let close = editor.close(false).expect("discard delete");
    assert!(close.restored);
    assert_eq!(
        fs::read(layout.fc_path()).expect("fc restored"),
        fc_with_session
    );
    assert!(
        session_dir.join("throw_away.a7t").is_file(),
        "files deleted by a discarded delete must be restored"
    );
    assert!(
        layout
            .session_mod_dir()
            .join("data/modgraphics/throw_away.png")
            .is_file()
    );
    let asset = read_xml(&layout.asset_path());
    assert!(
        xml_select_value(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Template")
        )
        .expect("select")
        .is_some()
    );
    let german = read_xml(&layout.texts_path("german"));
    assert_eq!(
        select(&german, &format!("//ModOp/Text[GUID='{guid}']/Text")),
        "Throw Away"
    );
    // Reopening after the discard sees the session again.
    let mut reopened = WorldMapEditor::open(layout.clone(), base_names()).expect("open 4");
    assert_eq!(reopened.sessions().len(), 22);
    assert!(
        reopened
            .sessions()
            .iter()
            .any(|row| row.guid == guid && row.display_name == "Throw Away")
    );
    let _ = reopened.close(false);
}
