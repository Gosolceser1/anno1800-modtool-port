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
