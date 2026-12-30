use super::*;

// ---------------------------------------------------------------------------
// FC <-> XML (FileDBReader fctohex / hextofc)
// ---------------------------------------------------------------------------

#[test]
fn real_fc_to_xml_round_trip_preserves_structure_and_binary_blocks() {
    let fc_path = fc_path();
    if !fc_path.is_file() {
        eprintln!("skipping real FC test: {} not present", fc_path.display());
        return;
    }
    let original_fc = fs::read(&fc_path).expect("read fc");
    let xml = fc_to_xml_bytes(&original_fc).expect("fctohex");
    let xml_text = String::from_utf8(xml.clone()).expect("XML is UTF-8");
    assert!(xml_text.starts_with("<Content>"));
    assert!(xml_text.ends_with("</Content>"));
    assert!(
        !xml_text.contains("CDATA[  "),
        "raw binary CDATA blocks must be converted to hex text"
    );

    let doc = Document::parse_bytes(&xml).expect("parse converted XML");
    assert_eq!(asset_modop_count(&doc, "//DummyRoot/Groups/i"), 21);
    assert_eq!(asset_modop_count(&doc, "//Dummies/i"), 21);
    assert_eq!(select(&doc, "//IdCounter"), "216");
    assert_eq!(asset_modop_count(&doc, "//SplineData/k"), 85);
    assert_eq!(asset_modop_count(&doc, "//SplineData/v"), 85);
    // The first ApproximationMapping block starts with int32 32 then 0, 36, ...
    assert_eq!(
        select(
            &doc,
            "//SplineData/v[Name='110934_103943']/ApproximationMapping"
        ),
        "CDATA[00000000240000003C0000006C00000084000000900000009C000000A8000000]"
    );
    assert_eq!(
        select(&doc, "//SplineData/v[Name='110934_103943']/Name"),
        "110934_103943"
    );

    // hextofc: back to FC, then fctohex again -> identical XML content.
    let fc_again = xml_to_fc_bytes(&xml).expect("hextofc");
    assert!(!fc_again.starts_with(b"<Content>"));
    assert!(fc_again.len() > 600_000);
    let xml_again = fc_to_xml_bytes(&fc_again).expect("fctohex 2");
    let doc_again = Document::parse_bytes(&xml_again).expect("parse 2");
    for xpath in [
        "//SplineData/k",
        "//Dummies/i/Name",
        "//DummyRoot/Groups/i/Name",
        "//IdCounter",
        "//SplineData/v/Name",
        "//SplineData/v[Name='110934_103943']/ApproximationMapping",
        "//SplineData/v[Name='110934_103943']/ControlPoints/i/x",
        "//SplineData/v[Name='110934_103943']/ApproximationPoints/i/z",
    ] {
        assert_eq!(
            modtool_features::research::xml_select_values(&doc, xpath).expect("first"),
            modtool_features::research::xml_select_values(&doc_again, xpath).expect("second"),
            "round-trip changed {xpath}"
        );
    }

    // Malformed FC data is reported, not panicked on.
    assert!(matches!(
        fc_to_xml_bytes(b"<DummyRoot>CDATA[\x01"),
        Err(WorldMapError::MalformedFc(_))
    ));
    assert!(matches!(
        fc_to_xml_bytes(b"CDATA[\xFF\xFF\xFF\x7Fabc]"),
        Err(WorldMapError::MalformedFc(_))
    ));
    assert!(matches!(
        xml_to_fc_bytes(b"<Content><A>CDATA[XYZ]</A></Content>"),
        Err(WorldMapError::MalformedFc(_))
    ));
    // Short closing tags are expanded (FileDBReader CorrectEmptyClosingTag).
    let expanded = fc_to_xml_bytes(b"<R><A></></R>").expect("short close");
    let expanded_text = String::from_utf8(expanded).expect("utf8");
    assert!(expanded_text.contains("<A></A>"));
}
