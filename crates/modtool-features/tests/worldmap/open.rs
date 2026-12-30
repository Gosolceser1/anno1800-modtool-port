use super::*;

// ---------------------------------------------------------------------------
// Real editor: open/model/connections
// ---------------------------------------------------------------------------

#[test]
fn real_editor_open_loads_dummies_splines_flags_and_connections() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real world-map editor test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    assert_eq!(editor.sessions().len(), 21);
    assert_eq!(editor.model.splines.len(), 85);
    assert_eq!(
        session_names(&editor).first().map(String::as_str),
        Some("180025")
    );
    assert_eq!(editor.sessions()[0].x, "16.128237");
    assert_eq!(editor.sessions()[0].z, "10.544896");
    assert!(editor.sessions()[0].known);
    assert!(!editor.sessions()[0].custom);
    let old = editor
        .sessions()
        .iter()
        .find(|row| row.guid == "180023")
        .expect("180023");
    assert_eq!(old.display_name, "Old World");
    assert_eq!((old.x.as_str(), old.z.as_str()), ("-0.795442", "-0.343082"));
    let other = editor
        .sessions()
        .iter()
        .find(|row| row.guid == "800384")
        .expect("800384");
    assert!(!other.known, "800384 has no name in the base dictionary");
    assert_eq!(other.display_name, "800384");

    // GETSESSIONREGION returns None for base sessions (no ModOp in the mod
    // asset); flag icons use the legacy fallback map.
    assert_eq!(editor.session_region("180023").expect("region"), None);
    assert_eq!(editor.flag_icon("180023"), "flag_moderate.bmp");
    assert_eq!(editor.flag_icon("180045"), "flag_arctic.bmp");
    assert_eq!(editor.flag_icon("180025"), "flag_colony01.bmp");
    assert_eq!(editor.flag_icon("112132"), "flag_africa.bmp");
    assert_eq!(editor.flag_icon("800384"), "flag.bmp");
    assert!(!editor.replace_trelawney);
    assert!(editor.auto_reverse && editor.reduce_splines);
    assert!(!editor.show_all && !editor.show_other);
    assert_eq!(editor.selected_session, None);
    assert!(editor.connections().is_empty());

    // REFRESHCONNECTS filters: selected 180023 with auto-reverse -> routes that
    // start there and whose endpoints are both named.
    let rows = editor.select_session(Some("180023"));
    let names: Vec<_> = rows.iter().map(|row| row.spline_name.clone()).collect();
    assert_eq!(
        names,
        vec![
            "180023_110934".to_owned(),
            "180023_112132".to_owned(),
            "180023_180025".to_owned(),
            "180023_180045".to_owned(),
        ],
        "only named destinations remain without Show other"
    );
    assert_eq!(rows[0].from_name, "Old World");
    assert_eq!(rows[0].to_name, "Cape Trelawney");

    // Turning auto-reverse off adds incoming routes; Show other adds the
    // unnamed base/expedition sessions; Show all lists every spline.
    editor.auto_reverse = false;
    let incoming = editor.connections();
    assert!(
        incoming
            .iter()
            .any(|row| row.spline_name == "110934_180023")
    );
    assert!(
        incoming
            .iter()
            .any(|row| row.spline_name == "180025_180023")
    );
    assert_eq!(incoming.len(), 8);
    editor.show_other = true;
    editor.auto_reverse = true;
    let with_other = editor.connections();
    assert_eq!(with_other.len(), 17, "17 outgoing routes from 180023");
    editor.show_all = true;
    let all = editor.connections();
    assert_eq!(all.len(), 85);
    assert!(all.iter().all(|row| row.from_guid != row.to_guid));

    editor.set_base_names(all_names(&editor));
    editor.reload_model().expect("reload names");
    assert_eq!(editor.model.splines.len(), 85);
    assert!(editor.reload_model().is_ok());

    // Selecting a connection loads its approximation points (no reduction for
    // a short route in the fixture is expected to be visible via the count).
    let loaded = editor
        .select_connection("180023", "180025")
        .expect("select connection");
    assert_eq!(loaded.spline_name, "180023_180025");
    assert!(!loaded.points.is_empty());
    assert_eq!(loaded.reduced, loaded.original_count > 64);
    assert_eq!(loaded.points.len(), editor.route.len());
    assert!(editor.route.len() <= 64);
    assert!(editor.select_connection("180023", "999999").is_err());
    // The working XML is removed by a clean close and the original .fc is
    // preserved byte-for-byte when there were no changes.
    let fc_before = fs::read(layout.fc_path()).expect("fc");
    let close = editor.close(false).expect("close");
    assert!(!close.saved && !close.restored);
    assert!(close.xml_removed);
    assert!(!layout.xml_path().exists());
    assert_eq!(fs::read(layout.fc_path()).expect("fc after"), fc_before);
    assert!(layout.fc_backup_path().is_file());
}
