use super::*;

// ---------------------------------------------------------------------------
// Real editor: route edit / save / auto-reverse fix
// ---------------------------------------------------------------------------

#[test]
fn real_editor_route_save_creates_missing_reverse_spline_and_round_trips() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real route-save test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    editor.set_base_names(all_names(&editor));
    editor.reload_model().expect("reload");
    let spline_names: BTreeSet<String> = editor
        .model
        .splines
        .iter()
        .map(|spline| spline.name.clone())
        .collect();
    // Pick a one-directional route from 180023.
    let asymmetric = editor
        .model
        .splines
        .iter()
        .find(|spline| {
            spline.from_guid == "180023"
                && !spline_names.contains(&format!("{}_{}", spline.to_guid, spline.from_guid))
        })
        .expect("a one-directional route exists");
    let from = "180023".to_owned();
    let to = asymmetric.to_guid.clone();
    assert!(!spline_names.contains(&format!("{to}_180023")));
    let id_before = select(&read_xml(&layout.xml_path()), "//IdCounter");
    let mapping_before = select(
        &read_xml(&layout.xml_path()),
        &format!("//SplineData/v[Name='180023_{to}']/ApproximationMapping"),
    );

    // Load the route, replace its points, and save with auto-reverse on.
    let loaded = editor.select_connection(&from, &to).expect("load route");
    assert!(!loaded.points.is_empty());
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("1.000000", "2.000000"),
        modtool_features::worldmap::RoutePoint::new("3.500000", "-4.250000"),
        modtool_features::worldmap::RoutePoint::new("-5.000000", "6.000000"),
    ];
    let report = editor.save_route(&from, &to).expect("save route");
    assert!(report.auto_reverse);
    assert!(
        report.reverse_created,
        "the missing reverse spline is created"
    );
    assert!(report.forward_updated && report.reverse_updated);
    assert_eq!(report.points_written, 3);
    assert_eq!(report.control_points_appended, 6);
    assert_eq!(report.approximation_points_appended, 3 + 3);
    assert_eq!(report.forward_name, format!("180023_{to}"));
    assert_eq!(report.reverse_name, format!("{to}_180023"));

    let doc = read_xml(&layout.xml_path());
    assert_eq!(
        modtool_features::research::xml_select_values(&doc, "//SplineData/k")
            .expect("keys")
            .expect("some"),
        editor
            .model
            .splines
            .iter()
            .map(|spline| spline.name.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc,
            &format!("//SplineData/v[Name='180023_{to}']/ApproximationPoints/i/x")
        )
        .expect("forward x"),
        Some(vec![
            "1.000000".to_owned(),
            "3.500000".to_owned(),
            "-5.000000".to_owned()
        ])
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc,
            &format!("//SplineData/v[Name='{to}_180023']/ApproximationPoints/i/x")
        )
        .expect("reverse x"),
        Some(vec![
            "-5.000000".to_owned(),
            "3.500000".to_owned(),
            "1.000000".to_owned()
        ])
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc,
            &format!("//SplineData/v[Name='{to}_180023']/ControlPoints/i/x")
        )
        .expect("reverse control x"),
        Some(vec![
            "-5.000000".to_owned(),
            "3.500000".to_owned(),
            "1.000000".to_owned()
        ])
    );
    let reverse_y = modtool_features::research::xml_select_values(
        &doc,
        &format!("//SplineData/v[Name='{to}_180023']/ApproximationPoints/i/y"),
    )
    .expect("reverse y")
    .expect("some");
    assert!(
        reverse_y.iter().all(|value| value == "-0.181641"),
        "BTSAVE hard-codes the spline y"
    );
    // The new reverse record got the next Id and IdCounter was advanced.
    let id_after = select(&doc, "//IdCounter");
    assert_eq!(
        id_after.parse::<i64>().unwrap(),
        id_before.parse::<i64>().unwrap() + 1
    );
    assert_eq!(
        select(&doc, &format!("//SplineData/v[Name='{to}_180023']/Id")),
        id_after
    );
    // The reverse k/v pair is appended after the existing records.
    let keys = modtool_features::research::xml_select_values(&doc, "//SplineData/k")
        .expect("keys")
        .expect("some");
    assert_eq!(
        keys.last().map(String::as_str),
        Some(format!("{to}_180023").as_str())
    );
    // ApproximationMapping of the forward spline is preserved verbatim.
    assert_eq!(
        select(
            &doc,
            &format!("//SplineData/v[Name='180023_{to}']/ApproximationMapping")
        ),
        mapping_before
    );

    // A symmetric route does not create a reverse record.
    let symmetric = editor
        .model
        .splines
        .iter()
        .find(|spline| spline.from_guid == "180023" && spline_names.contains("180025_180023"))
        .map(|spline| spline.to_guid.clone())
        .unwrap_or_else(|| "180025".to_owned());
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("0.000000", "0.000000"),
        modtool_features::worldmap::RoutePoint::new("2.000000", "3.000000"),
    ];
    let symmetric_report = editor
        .save_route("180023", &symmetric)
        .expect("symmetric save");
    assert!(!symmetric_report.reverse_created);
    assert!(symmetric_report.forward_updated && symmetric_report.reverse_updated);
    assert_eq!(symmetric_report.reverse_name, format!("{symmetric}_180023"));

    // Auto-reverse off updates only the forward spline and creates nothing.
    let another_asymmetric =
        editor
            .model
            .splines
            .iter()
            .filter(|spline| {
                spline.from_guid == "180023"
                    && spline.to_guid != symmetric
                    && spline.to_guid != to
                    && !spline_names.contains(&format!("{}_{}", spline.to_guid, spline.from_guid))
                    && !editor.model.splines.iter().any(|other| {
                        other.name == format!("{}_{}", spline.to_guid, spline.from_guid)
                    })
            })
            .map(|spline| spline.to_guid.clone())
            .next()
            .expect("another asymmetric route");
    editor.auto_reverse = false;
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("0.5", "0.5"),
        modtool_features::worldmap::RoutePoint::new("1.5", "1.5"),
    ];
    let forward_only = editor
        .save_route("180023", &another_asymmetric)
        .expect("forward-only save");
    assert!(!forward_only.auto_reverse);
    assert!(!forward_only.reverse_created);
    assert!(forward_only.forward_updated);
    assert!(!forward_only.reverse_updated);
    let doc = read_xml(&layout.xml_path());
    assert!(
        xml_select_value(
            &doc,
            &format!("//SplineData/v[Name='{another_asymmetric}_180023']")
        )
        .expect("select")
        .is_none()
    );

    // Save errors: empty route, missing spline, self route, malformed point.
    editor.route.clear();
    assert!(matches!(
        editor.save_route("180023", &symmetric),
        Err(WorldMapError::Invalid(_))
    ));
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("0", "0"),
        modtool_features::worldmap::RoutePoint::new("1", "1"),
    ];
    assert!(matches!(
        editor.save_route("180023", "999999"),
        Err(WorldMapError::SplineNotFound(_))
    ));
    assert!(matches!(
        editor.save_route("180023", "180023"),
        Err(WorldMapError::Invalid(_))
    ));
    editor.route = vec![modtool_features::worldmap::RoutePoint::new("NaN", "0")];
    assert!(matches!(
        editor.save_route("180023", &symmetric),
        Err(WorldMapError::InvalidCoordinate { .. })
    ));

    // Close with save converts the XML back to .fc; re-converting it shows the
    // edited forward/reverse splines persisted.
    editor.auto_reverse = true;
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("1.000000", "2.000000"),
        modtool_features::worldmap::RoutePoint::new("3.500000", "-4.250000"),
        modtool_features::worldmap::RoutePoint::new("-5.000000", "6.000000"),
    ];
    editor.save_route("180023", &to).expect("save before close");
    let close = editor.close(true).expect("close save");
    assert!(close.saved);
    assert!(close.xml_removed);
    assert!(!layout.xml_path().exists());
    let fc_bytes = fs::read(layout.fc_path()).expect("fc");
    let xml_again = fc_to_xml_bytes(&fc_bytes).expect("fc -> xml");
    let doc_again = Document::parse_bytes(&xml_again).expect("parse");
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc_again,
            &format!("//SplineData/v[Name='{to}_180023']/ApproximationPoints/i/x")
        )
        .expect("reverse x"),
        Some(vec![
            "-5.000000".to_owned(),
            "3.500000".to_owned(),
            "1.000000".to_owned()
        ])
    );
    let keys_again = modtool_features::research::xml_select_values(&doc_again, "//SplineData/k")
        .expect("keys")
        .expect("some");
    assert!(keys_again.contains(&format!("{to}_180023")));
}
