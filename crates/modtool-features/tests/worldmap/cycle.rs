use super::*;

// ---------------------------------------------------------------------------
// Real editor: add / rename / delete session cycle
// ---------------------------------------------------------------------------

#[test]
fn real_editor_add_rename_delete_session_full_cycle() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real session cycle test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    let original_groups = 21usize;
    let original_keys = 85usize;
    assert_eq!(editor.sessions().len(), original_groups);
    assert_eq!(editor.model.splines.len(), original_keys);

    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Test Colony".to_owned(),
        region: SessionRegion::Moderate,
        traders: [true, false, true, false, false, false],
        keyboard_shortcut: "Keypad 9".to_owned(),
        layout: Some("Bermudas".to_owned()),
    };
    let added = editor
        .add_session(&mut registry, MapPixel::new(500, 400), &selection)
        .expect("add session");
    assert_eq!(added.guid, SESSION_GUID_BASE.to_string());
    assert_eq!(added.clean_name, "test_colony");
    assert_eq!(added.world_x, "4.705882");
    assert_eq!(added.world_z, "-4.000000");
    assert_eq!(added.world_map.groups_appended, 1);
    assert!(added.world_map.spline_clones_appended >= 1);
    assert!(added.world_map.reverse_pairs_added >= 2);
    assert_eq!(added.session.session_guid, added.guid);
    assert_eq!(
        editor.selected_session.as_deref(),
        Some(added.guid.as_str())
    );
    assert_eq!(registry.len(), 6, "session + five auxiliary GUIDs");

    let guid = added.guid.clone();
    let template_guid = "1999807001";
    let trading_bg = "1999807002";
    let trading_icon = "1999807003";
    let worldmap_bg = "1999807004";
    let keymap = "1999807005";

    // Files: selected layout (Bermudas), UI images.
    let session_dir = layout
        .session_mod_dir()
        .join("data/sessions/maps/test_colony");
    assert_eq!(
        fs::read(session_dir.join("test_colony.a7t")).expect("a7t"),
        fs::read(layout.res_sessions_dir().join("Moderate/Bermudas.a7t")).expect("src a7t")
    );
    assert_eq!(
        fs::read(session_dir.join("test_colony.a7te")).expect("a7te"),
        fs::read(layout.res_sessions_dir().join("Moderate/Bermudas.a7te")).expect("src a7te")
    );
    assert_eq!(
        fs::read(session_dir.join("test_colony.a7tinfo")).expect("a7tinfo"),
        fs::read(layout.res_sessions_dir().join("Moderate/Bermudas.a7tinfo")).expect("src a7tinfo")
    );
    for (source, destination) in [
        ("bg_worldcard.png", "bg_worldcard_test_colony.png"),
        ("icon.png", "test_colony.png"),
        ("session_btn.png", "session_btn_test_colony.png"),
    ] {
        assert_eq!(
            fs::read(
                layout
                    .session_mod_dir()
                    .join("data/modgraphics")
                    .join(destination)
            )
            .expect("icon"),
            fs::read(
                layout
                    .res_sessions_dir()
                    .join("Moderate_ui/modgraphics")
                    .join(source)
            )
            .expect("source icon")
        );
    }
    // The res folder must not be mutated by the layout selection.
    assert!(
        !layout
            .res_sessions_dir()
            .join("Moderate/Bermudas.a7tinfo")
            .starts_with(layout.res_sessions_dir().join("Moderate/Moderate"))
    );
    assert!(
        layout
            .res_sessions_dir()
            .join("Moderate/Bermudas.png")
            .is_file()
    );

    // Assets.
    let asset_path = layout.asset_path();
    let asset = read_xml(&asset_path);
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp/Asset/Values[Standard/GUID=\"{guid}\"]/Asset/../..")
        ),
        ""
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Template")
        ),
        "SessionModerate"
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Standard/Name")
        ),
        "session_name"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/MapTemplate"
            )
        ),
        template_guid
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/WorldMapAsset"
            )
        ),
        "data/graphics/ui/3d_objects/world_map/clickable_moderate_01.cfg"
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/ModTool/UsedGUIDs")
        ),
        format!("{template_guid};{trading_bg};{trading_icon};{worldmap_bg};{keymap}")
    );
    // TransferData of the new session: one item per known existing session
    // (base names = 5), with the legacy duration/direction.
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item"
            )
        ),
        5
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item[Session='180023']/Duration"
            )
        ),
        get_duration(-0.795_442, 4.705_882, -0.343_082, -4.0).to_string()
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item[Session='180023']/Direction"
            )
        ),
        get_direction(4.705_882, -0.795_442, -4.0, -0.343_082)
    );
    // Every known existing session got a forwarding TransferData item.
    for peer in ["180023", "180025", "180045", "112132", "110934"] {
        assert_eq!(
            select(
                &asset,
                &format!("//ModOp[@Type='add'][@GUID='{peer}']/Item/Session")
            ),
            guid,
            "peer {peer} should point at the new session"
        );
        assert_eq!(
            select(
                &asset,
                &format!("//ModOp[@Type='add'][@GUID='{peer}']/Item/Direction")
            ),
            get_direction(peer_x(peer), 4.705_882, peer_z(peer), -4.0),
            "peer {peer} forward direction"
        );
    }

    // Icons, lists, key binding, session switch.
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501683']/Asset/Values/Standard/GUID"
        ),
        trading_bg
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501683']/Asset/Values/Standard/Name"
        ),
        "Test Colony Background"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501683']/Asset/Values/Standard/IconFilename"
        ),
        "data/modgraphics/session_btn_test_colony.png"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501342']/Asset/Values/Standard/Name"
        ),
        "Test Colony Icon"
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='501680']/Item/Text"),
        keymap
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='180036']/Item/Session"),
        guid
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='500927']/Item/Icon"),
        "data/ui/2kimages/main/icons/icon_session_test_colony.png"
    );
    // MapTemplate asset.
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Template")
        ),
        "MapTemplate"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/TemplateFilename"
            )
        ),
        "mods/[Sessions] ModTool/data/sessions/maps/test_colony/test_colony.a7t"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/TemplateRegion"
            )
        ),
        "Moderate"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/TemplateMapType"
            )
        ),
        "Corners"
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/FixedPreplacedParticipants/Item/ParticipantID")
        )
        .expect("participants"),
        Some(vec![
            "Third_party_02_Blake".to_owned(),
            "Third_party_08_Kahina".to_owned()
        ])
    );
    // Key binding.
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='add'][@GUID='2001271']/Item/DefaultKey"
        ),
        "Keypad 9"
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='2001271']/Item/Command"),
        format!("TextSources.TextSourceRoots.Interface.JumpToSession({guid})")
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='add'][@GUID='2001271']/Item/Identifier"
        ),
        guid
    );
    // Session switch only includes custom sessions (the new one).
    assert_eq!(asset_modop_count(&asset, "//ModOp[@GUID=\"140011\"]"), 1);
    assert_eq!(
        select(&asset, "//ModOp[@GUID=\"140011\"]/Item/LeavingSession"),
        guid
    );
    assert_eq!(
        select(&asset, "//ModOp[@GUID=\"140011\"]/Item/LoadedGood"),
        "535"
    );
    assert_eq!(
        select(&asset, "//ModOp[@GUID=\"140011\"]/Item/UpgradedGood"),
        "2524"
    );

    // Texts in the eleven languages the game can show.
    for language in [
        "german",
        "english",
        "chinese",
        "french",
        "italian",
        "japanese",
        "korean",
        "polish",
        "spanish",
        "taiwanese",
        "russian",
    ] {
        let text_doc = read_xml(&layout.texts_path(language));
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{guid}']/Text")),
            "Test Colony",
            "session label in {language}"
        );
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{keymap}']/Text")),
            "\"Test Colony\" betreten",
            "key-binding label in {language}"
        );
    }
    // The game cannot show Brazilian or Portuguese, so there are no copies
    // for them (the original makes both: 77526, 77540).
    assert!(!layout.texts_path("brazilian").exists());
    assert!(!layout.texts_path("portuguese").exists());
    // A session mod made by the original already holds such a copy. It is
    // kept in step from now on: the GUID checks read every text file, and a
    // stale one would keep the numbers of a deleted session "in use".
    fs::copy(layout.texts_path("german"), layout.texts_path("brazilian")).expect("old copy");

    // World map: group, dummy, spline clones and reverse placeholders.
    let map = read_xml(&layout.xml_path());
    assert_eq!(
        asset_modop_count(&map, "//DummyRoot/Groups/i"),
        original_groups + 1
    );
    assert_eq!(
        select(
            &map,
            &format!("//DummyRoot/Groups/i[Name='{guid}']/Dummies/i/Name")
        ),
        format!("{guid}_0")
    );
    assert_eq!(
        select(
            &map,
            &format!("//DummyRoot/Groups/i[Name='{guid}']/Dummies/i/Position/x")
        ),
        "4.705882"
    );
    assert_eq!(
        select(
            &map,
            &format!("//DummyRoot/Groups/i[Name='{guid}']/Dummies/i/Position/z")
        ),
        "-4.000000"
    );
    let keys = modtool_features::research::xml_select_values(&map, "//SplineData/k")
        .expect("keys")
        .expect("some");
    assert!(keys.contains(&format!("{guid}_180023")));
    assert!(keys.contains(&format!("180023_{guid}")));
    assert!(keys.iter().any(|key| key == &format!("{guid}_800390")));
    assert!(keys.iter().any(|key| key == &format!("180023_{guid}")));
    // The cloned records are empty placeholders (C# strips <i> descendants).
    assert!(
        xml_select_value(
            &map,
            &format!("//SplineData/v[Name='{guid}_800390']/ApproximationPoints/i")
        )
        .expect("select")
        .is_none()
    );

    // Editor model and connections include the new custom session.
    assert_eq!(editor.sessions().len(), original_groups + 1);
    let row = editor
        .sessions()
        .iter()
        .find(|row| row.guid == guid)
        .expect("new row");
    assert_eq!(row.display_name, "Test Colony");
    assert!(row.known && row.custom);
    assert_eq!(
        editor.session_region(&guid).expect("region"),
        Some("Moderate".to_owned())
    );
    assert_eq!(editor.flag_icon(&guid), "flag_moderate.bmp");
    let rows = editor.connections();
    assert!(
        rows.iter()
            .any(|row| row.spline_name == format!("{guid}_180023")),
        "new session has a placeholder link to the Old World"
    );
    let placeholder = editor
        .select_connection(&guid, "180023")
        .expect("placeholder route");
    assert!(
        placeholder.points.is_empty(),
        "a new route has no points yet"
    );

    // Rename: both labels are updated in every language; file paths stay.
    let report = editor
        .rename_session(&guid, "Renamed Colony")
        .expect("rename");
    assert_eq!(report.old_name, "Test Colony");
    assert_eq!(report.new_name, "Renamed Colony");
    assert_eq!(report.clean_name, "renamed_colony");
    assert_eq!(report.keymap_guid.as_deref(), Some(keymap));
    for language in ["german", "english", "russian", "brazilian"] {
        let text_doc = read_xml(&layout.texts_path(language));
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{guid}']/Text")),
            "Renamed Colony"
        );
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{keymap}']/Text")),
            "\"Renamed Colony\" betreten"
        );
    }
    let renamed = editor
        .sessions()
        .iter()
        .find(|row| row.guid == guid)
        .expect("row");
    assert_eq!(renamed.display_name, "Renamed Colony");
    assert!(session_dir.join("test_colony.a7t").is_file());
    assert!(
        !layout
            .session_mod_dir()
            .join("data/sessions/maps/renamed_colony")
            .exists()
    );
    // Duplicate / blank / base-session names are rejected.
    assert!(matches!(
        editor.rename_session(&guid, "Old World"),
        Err(WorldMapError::DuplicateSessionName(_))
    ));
    assert!(matches!(
        editor.rename_session(&guid, "???"),
        Err(WorldMapError::Invalid(_))
    ));
    assert!(matches!(
        editor.rename_session("180023", "Nope"),
        Err(WorldMapError::NotCustomSession(_))
    ));

    // Delete the renamed session: files, ModOps and texts must all go.
    // The WORLDMAPPER handler also removes obsolete `mods/[Session] <clean>`
    // folders using the current display name.
    let legacy_mod = layout.mods_dir().join("[Session] renamed_colony");
    fs::create_dir_all(&legacy_mod).expect("legacy mod");
    fs::write(legacy_mod.join("modinfo.json"), b"{}").expect("legacy mod file");
    let deleted = editor.delete_session(&guid, false).expect("delete");
    assert!(deleted.world_map.groups_removed >= 1);
    assert!(deleted.world_map.splines_removed >= 2);
    assert!(deleted.session.removed_modops >= 10);
    assert_eq!(deleted.removed_legacy_mods, vec![legacy_mod.clone()]);
    assert!(!legacy_mod.exists());
    assert!(
        deleted
            .session
            .removed_files
            .iter()
            .any(|path| path.ends_with("test_colony.a7t"))
    );
    assert!(!session_dir.join("test_colony.a7t").exists());
    assert!(
        !layout
            .session_mod_dir()
            .join("data/modgraphics/test_colony.png")
            .exists()
    );
    let asset = read_xml(&asset_path);
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]")
        ),
        0
    );
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]")
        ),
        0
    );
    for related in [trading_bg, trading_icon, worldmap_bg] {
        assert_eq!(
            asset_modop_count(
                &asset,
                &format!("//ModOp[Asset/Values/Standard/GUID=\"{related}\"]")
            ),
            0
        );
    }
    assert!(
        xml_select_value(&asset, &format!("//ModOp[Item/Session='{guid}']"))
            .expect("select")
            .is_none()
    );
    assert!(
        xml_select_value(&asset, &format!("//ModOp[Item/Text='{keymap}']"))
            .expect("select")
            .is_none()
    );
    assert!(
        xml_select_value(&asset, "//ModOp[@GUID=\"140011\"]")
            .expect("select")
            .is_none()
    );
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]")
        ),
        0
    );
    for language in ["german", "english", "russian", "brazilian"] {
        let text_doc = read_xml(&layout.texts_path(language));
        assert!(
            xml_select_value(&text_doc, &format!("//ModOp/Text[GUID='{guid}']"))
                .expect("select")
                .is_none()
        );
        assert!(
            xml_select_value(&text_doc, &format!("//ModOp/Text[GUID='{keymap}']"))
                .expect("select")
                .is_none()
        );
    }
    assert_eq!(
        fs::read(layout.texts_path("brazilian")).expect("old copy"),
        fs::read(layout.texts_path("german")).expect("german"),
        "the old copy holds what the German file holds"
    );
    assert!(!layout.texts_path("portuguese").exists());
    let map = read_xml(&layout.xml_path());
    assert_eq!(
        asset_modop_count(&map, "//DummyRoot/Groups/i"),
        original_groups
    );
    assert_eq!(asset_modop_count(&map, "//SplineData/k"), original_keys);
    assert!(
        !keys_after_delete(&map)
            .iter()
            .any(|key| key.contains(&guid))
    );
    assert_eq!(editor.sessions().len(), original_groups);
    assert_eq!(editor.selected_session, None);
    assert!(editor.connections().is_empty());
    // Sessions of the game are only deleted with the Shift key.
    assert!(matches!(
        editor.delete_session("180023", false),
        Err(WorldMapError::NotCustomSession(_))
    ));

    // Close with save persists the deleted state into the .fc.
    let close = editor.close(true).expect("close");
    assert!(close.saved);
    let xml_again = fc_to_xml_bytes(&fs::read(layout.fc_path()).expect("fc")).expect("fc->xml");
    let doc_again = Document::parse_bytes(&xml_again).expect("parse");
    assert_eq!(
        asset_modop_count(&doc_again, "//DummyRoot/Groups/i"),
        original_groups
    );
    assert_eq!(
        asset_modop_count(&doc_again, "//SplineData/k"),
        original_keys
    );
}

fn keys_after_delete(doc: &Document) -> Vec<String> {
    modtool_features::research::xml_select_values(doc, "//SplineData/k")
        .expect("keys")
        .unwrap_or_default()
}

fn peer_x(guid: &str) -> f64 {
    match guid {
        "180023" => -0.795_442,
        "180025" => 16.128_237,
        "180045" => 14.212_831,
        "112132" => -8.238_844,
        "110934" => -6.076_108,
        other => panic!("unexpected peer {other}"),
    }
}

fn peer_z(guid: &str) -> f64 {
    match guid {
        "180023" => -0.343_082,
        "180025" => 10.544_896,
        "180045" => -17.091_898,
        "112132" => 14.513_391,
        "110934" => 3.003_687,
        other => panic!("unexpected peer {other}"),
    }
}

#[test]
fn remove_session_removes_joined_session_switch_modop() {
    let temp = tempfile::tempdir().expect("tempdir");
    let layout = WorldMapLayout::new(temp.path().join("Anno1800"), app_root());
    let asset_path = layout.asset_path();
    fs::create_dir_all(asset_path.parent().unwrap()).expect("asset dir");
    fs::write(
        &asset_path,
        "<?xml version=\"1.0\"?>\r\n<ModOps>\r\n  <ModOp Type=\"add\" GUID=\"140011,501680\" Path=\"//RouteAlchemy/SessionSwitch\">\r\n    <Item>\r\n      <LeavingSession>1999807000</LeavingSession>\r\n      <LoadedGood>535</LoadedGood>\r\n      <UpgradedGood>2524</UpgradedGood>\r\n    </Item>\r\n  </ModOp>\r\n  <ModOp Type=\"add\" GUID=\"140011\" Path=\"//RouteAlchemy/SessionSwitch\">\r\n    <Item>\r\n      <LeavingSession>1999807002</LeavingSession>\r\n      <LoadedGood>535</LoadedGood>\r\n      <UpgradedGood>2524</UpgradedGood>\r\n    </Item>\r\n  </ModOp>\r\n</ModOps>\r\n",
    )
    .expect("write fixture");
    let remaining = vec![SessionPeer {
        guid: "1999807001".to_owned(),
        name: "Other".to_owned(),
    }];
    modtool_features::worldmap::remove_session(
        &layout,
        "1999807000",
        &base_names(),
        Some(&remaining),
    )
    .expect("remove session");
    let saved = modtool_mods::ModOpsDocument::parse_bytes(
        &fs::read(&asset_path).expect("saved assets.xml"),
    )
    .expect("parse saved assets.xml");
    let switch_ops: Vec<_> = saved
        .ops()
        .iter()
        .filter(|op| op.guids.contains(&modtool_mods::Guid::new(140011)))
        .collect();
    assert_eq!(
        switch_ops.len(),
        1,
        "stale joined SessionSwitch survived: {}",
        saved.source()
    );
    assert_eq!(switch_ops[0].guid_raw.as_deref(), Some("140011"));
    assert!(saved.source().contains("1999807001"));
    assert!(
        !saved.source().contains("140011,501680"),
        "joined attribute must drop 140011: {}",
        saved.source()
    );
    assert!(
        !saved.source().contains("1999807002"),
        "only-token old op must be removed: {}",
        saved.source()
    );
    let other_ops: Vec<_> = saved
        .ops()
        .iter()
        .filter(|op| op.guids.contains(&modtool_mods::Guid::new(501680)))
        .collect();
    assert_eq!(other_ops.len(), 1, "{}", saved.source());
    assert_eq!(other_ops[0].guid_raw.as_deref(), Some("501680"));
    assert!(
        saved.source().contains("1999807000"),
        "other token keeps its content: {}",
        saved.source()
    );
}
