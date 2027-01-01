use super::*;

// ---------------------------------------------------------------------------
// Standalone CREATESESSION: Africa/Enbesa mapping and validation errors
// ---------------------------------------------------------------------------

#[test]
fn create_session_africa_uses_south_america_template_and_validates_request() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping Enbesa template test: bundled data not present");
        return;
    };
    let mut registry = GuidRegistry::new();
    let guid = registry
        .allocate_from(modtool_mods::Guid::new(SESSION_GUID_BASE), "test")
        .expect("guid")
        .to_string();
    let transfer_peers = vec![TransferPeer {
        guid: "180023".to_owned(),
        name: "Old World".to_owned(),
        x: "-0.795442".to_owned(),
        z: "-0.343082".to_owned(),
    }];
    let custom_sessions = vec![SessionPeer {
        guid: guid.clone(),
        name: "Enbesa Test".to_owned(),
    }];
    let request = CreateSessionRequest {
        session_guid: &guid,
        session_name: "Enbesa Test",
        region: SessionRegion::Africa,
        layout: Some("Aghuna"),
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7",
        world_x: 1.0,
        world_z: 2.0,
        transfer_peers: &transfer_peers,
        custom_sessions: &custom_sessions,
        replace_trelawney: false,
    };
    let report = create_session(&layout, &request, &mut registry).expect("create africa session");
    assert_eq!(report.clean_name, "enbesa_test");
    let asset = read_xml(&layout.asset_path());
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Template")
        ),
        "SessionSouthAmerica",
        "Enbesa must use the SouthAmerica session template (fix)"
    );
    let template_guid = registry
        .guids()
        .map(|guid| guid.to_string())
        .collect::<Vec<_>>();
    let template = template_guid
        .iter()
        .find(|candidate| **candidate != guid)
        .expect("template guid");
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template}\"]/Asset/Values/MapTemplate/TemplateRegion"
            )
        ),
        "Africa"
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/Region")
        ),
        "114327"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/WorldMapAsset"
            )
        ),
        "data/graphics/ui/3d_objects/world_map/clickable_africa_01.cfg"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item[Session='180023']/Direction"
            )
        ),
        get_direction(1.0, -0.795_442, 2.0, -0.343_082)
    );
    // No traders checked => an empty FixedPreplacedParticipants element.
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template}\"]/Asset/Values/MapTemplate/FixedPreplacedParticipants/Item"
            )
        ),
        0
    );

    // Validation: missing layout / blank name / invalid GUID.
    let blank = CreateSessionRequest {
        session_name: "???",
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &blank, &mut registry),
        Err(WorldMapError::Invalid(_))
    ));
    let bad_layout = CreateSessionRequest {
        layout: Some("../Moderate"),
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &bad_layout, &mut registry),
        Err(WorldMapError::Invalid(_))
    ));
    let missing_layout = CreateSessionRequest {
        layout: Some("Does Not Exist"),
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &missing_layout, &mut registry),
        Err(WorldMapError::MissingFile(_))
    ));
    let base_guid = "180023";
    let not_custom = CreateSessionRequest {
        session_guid: base_guid,
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &not_custom, &mut registry),
        Err(WorldMapError::NotCustomSession(_))
    ));
}

// ---------------------------------------------------------------------------
// Every layout the window offers makes a session
// ---------------------------------------------------------------------------

/// The download holds the map of the Arctic layout "Drönland" under a damaged
/// name (`Dr├Ânland.a7t`, `Dr├Ânland.a7te`; its `.a7tinfo` and `.png` are named
/// rightly). The original copies the chosen layout's files over the region's
/// and builds the session from the region's (78086-78088, 77557-77559): a copy
/// that finds no file leaves the region's map, which is the same file for
/// every layout of the Arctic. So the layout works there, and has to here.
#[test]
fn every_offered_layout_makes_a_session() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping the layouts test: bundled data not present");
        return;
    };
    let mut offered = 0;
    for region in SessionRegion::ALL {
        for name in new_session_fill(&layout, region).expect("layouts") {
            offered += 1;
            let preview = layout_preview(&layout, region, Some(&name)).expect("preview");
            for file in [&preview.a7t, &preview.a7te, &preview.a7tinfo] {
                assert!(
                    file.is_file(),
                    "{region:?} {name}: {} is not there",
                    file.display()
                );
            }
            // The facts of the layout are its own, never the region's.
            assert!(preview.a7tinfo.ends_with(format!("{name}.a7tinfo")));
        }
    }
    assert!(offered >= 15, "only {offered} layouts offered");

    let mut registry = GuidRegistry::new();
    let guid = registry
        .allocate_from(modtool_mods::Guid::new(SESSION_GUID_BASE), "test")
        .expect("guid")
        .to_string();
    let custom_sessions = vec![SessionPeer {
        guid: guid.clone(),
        name: "Ice Test".to_owned(),
    }];
    let request = CreateSessionRequest {
        session_guid: &guid,
        session_name: "Ice Test",
        region: SessionRegion::Arctic,
        layout: Some("Drönland"),
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7",
        world_x: 1.0,
        world_z: 2.0,
        transfer_peers: &[],
        custom_sessions: &custom_sessions,
        replace_trelawney: false,
    };
    let report = create_session(&layout, &request, &mut registry).expect("create Drönland");
    let arctic = layout.res_sessions_dir().join("Arctic");
    let made = |extension: &str| {
        fs::read(report.session_dir.join(format!("ice_test.{extension}"))).expect("made")
    };
    assert_eq!(
        made("a7tinfo"),
        fs::read(arctic.join("Drönland.a7tinfo")).expect("info"),
        "the layout's own facts"
    );
    assert_eq!(
        made("a7t"),
        fs::read(arctic.join("Arctic.a7t")).expect("map"),
        "the region's map"
    );
    assert_eq!(
        made("a7te"),
        fs::read(arctic.join("Arctic.a7te")).expect("header"),
        "the region's header"
    );
}

#[test]
fn create_session_removes_joined_session_switch_modop() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping joined SessionSwitch test: bundled data not present");
        return;
    };
    fs::create_dir_all(layout.asset_path().parent().unwrap()).expect("asset dir");
    fs::write(
        layout.asset_path(),
        "<?xml version=\"1.0\"?>\r\n<ModOps>\r\n  <ModOp Type=\"add\" GUID=\"140011,501680\" Path=\"//RouteAlchemy/SessionSwitch\">\r\n    <Item>\r\n      <LeavingSession>1999800000</LeavingSession>\r\n      <LoadedGood>535</LoadedGood>\r\n      <UpgradedGood>2524</UpgradedGood>\r\n    </Item>\r\n  </ModOp>\r\n  <ModOp Type=\"add\" GUID=\"140011\" Path=\"//RouteAlchemy/SessionSwitch\">\r\n    <Item>\r\n      <LeavingSession>1999800002</LeavingSession>\r\n      <LoadedGood>535</LoadedGood>\r\n      <UpgradedGood>2524</UpgradedGood>\r\n    </Item>\r\n  </ModOp>\r\n</ModOps>\r\n",
    )
    .expect("write fixture");
    let mut registry = GuidRegistry::new();
    let guid = registry
        .allocate_from(modtool_mods::Guid::new(SESSION_GUID_BASE), "test")
        .expect("guid")
        .to_string();
    let custom_sessions = vec![SessionPeer {
        guid: guid.clone(),
        name: "Joined Test".to_owned(),
    }];
    let request = CreateSessionRequest {
        session_guid: &guid,
        session_name: "Joined Test",
        region: SessionRegion::Africa,
        layout: Some("Aghuna"),
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7",
        world_x: 1.0,
        world_z: 2.0,
        transfer_peers: &[],
        custom_sessions: &custom_sessions,
        replace_trelawney: false,
    };
    create_session(&layout, &request, &mut registry).expect("create session");
    let saved = modtool_mods::ModOpsDocument::parse_bytes(
        &fs::read(layout.asset_path()).expect("saved assets.xml"),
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
    assert!(saved.source().contains("1999807001") || saved.source().contains(&guid));
    assert!(
        !saved.source().contains("1999800002"),
        "only-token old op must be removed: {}",
        saved.source()
    );
    assert!(
        !saved.source().contains("140011,501680"),
        "joined attribute must drop 140011: {}",
        saved.source()
    );
    let other_ops: Vec<_> = saved
        .ops()
        .iter()
        .filter(|op| {
            op.guids.contains(&modtool_mods::Guid::new(501680))
                && op
                    .path
                    .as_deref()
                    .is_some_and(|path| path.contains("SessionSwitch"))
        })
        .collect();
    assert_eq!(other_ops.len(), 1, "{}", saved.source());
    assert_eq!(other_ops[0].guid_raw.as_deref(), Some("501680"));
    assert!(
        saved.source().contains("1999800000"),
        "other token keeps its content: {}",
        saved.source()
    );
}
