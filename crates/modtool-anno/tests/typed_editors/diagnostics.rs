use super::*;

// ---------------------------------------------------------------------------
// Synthetic: validation diagnostics and structured read errors
// ---------------------------------------------------------------------------

#[test]
fn synthetic_validation_reports_structured_diagnostics() {
    let document = parse_xml(DIAGNOSTIC_XML);
    let catalog = build_catalog_from_document(&document);
    assert_eq!(catalog.duplicate_guids, vec!["50".to_owned()]);

    let view = |guid: &str| AssetView::for_guid(&document, Some(&catalog), guid).unwrap();

    // Valid asset: no diagnostics at all.
    let valid = view("10").validate();
    assert_eq!(valid.guid, "10");
    assert_eq!(valid.name, "Valid Product");
    assert_eq!(valid.declared_template, "Product");
    assert_eq!(valid.effective_template, "Product");
    assert_eq!(valid.family, AssetFamily::Product);
    assert!(!valid.inherited);
    assert!(valid.diagnostics.is_empty(), "{valid:?}");
    assert!(valid.is_valid());
    assert!(!valid.has_warnings());

    // Missing GUID / Name / Template. The asset has no GUID, so resolve it by
    // node position.
    let nodes = asset_definition_nodes(&document);
    let missing_node = nodes[1];
    let missing = AssetView::new(&document, missing_node, Some(&catalog))
        .unwrap()
        .validate();
    assert!(missing.find(DiagnosticCode::MissingGuid).is_some());
    assert!(missing.find(DiagnosticCode::MissingName).is_none());
    assert!(missing.find(DiagnosticCode::MissingTemplate).is_some());
    assert_eq!(missing.family, AssetFamily::Other);
    assert!(!missing.is_valid());
    assert_eq!(missing.count(DiagnosticCode::UnknownTemplate), 0);

    // Empty GUID / Name / Template.
    let empty = AssetView::new(&document, nodes[2], Some(&catalog))
        .unwrap()
        .validate();
    assert_eq!(empty.count(DiagnosticCode::EmptyGuid), 1);
    assert_eq!(empty.count(DiagnosticCode::EmptyName), 1);
    assert_eq!(empty.count(DiagnosticCode::EmptyTemplate), 1);
    assert_eq!(
        diagnostic_paths(&empty),
        BTreeSet::from([
            "Template".to_owned(),
            "Values/Standard/GUID".to_owned(),
            "Values/Standard/Name".to_owned(),
        ])
    );
    assert!(!empty.is_valid());

    // Invalid GUID.
    let invalid = view("12x").validate();
    let diagnostic = invalid.find(DiagnosticCode::InvalidGuid).unwrap();
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("Values/Standard/GUID")
    );
    assert!(diagnostic.message.contains("12x"));
    assert!(invalid.find(DiagnosticCode::DuplicateGuid).is_none());
    assert!(!invalid.is_valid());

    // Unknown template/family: warning only, asset is still valid.
    let mystery = view("20").validate();
    assert_eq!(mystery.family, AssetFamily::Other);
    assert_eq!(mystery.diagnostics.len(), 1, "{mystery:?}");
    let diagnostic = mystery.find(DiagnosticCode::UnknownTemplate).unwrap();
    assert_eq!(diagnostic.severity, Severity::Warning);
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("Template")
    );
    assert!(diagnostic.message.contains("MysteryTemplate"));
    assert!(diagnostic.message.contains("other"));
    assert!(mystery.is_valid());
    assert!(mystery.has_warnings());
    let mystery_projection = view("20").project();
    assert_eq!(
        mystery_projection
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Standard", "Custom"]
    );

    // Unresolved base asset.
    let orphan = view("30").validate();
    assert_eq!(orphan.count(DiagnosticCode::UnresolvedBaseAsset), 1);
    assert!(!orphan.is_valid());

    // Non-numeric values, including the second list item and an empty numeric.
    let bad = view("40").validate();
    assert_eq!(bad.count(DiagnosticCode::NonNumericValue), 3);
    assert_eq!(
        diagnostic_paths(&bad),
        BTreeSet::from([
            "Values/Cost/Costs/Item[1]/Amount".to_owned(),
            "Values/ExpeditionAttribute/BaseMorale".to_owned(),
            "Values/Product/BasePrice".to_owned(),
        ])
    );
    for diagnostic in bad.errors() {
        assert_eq!(diagnostic.code, DiagnosticCode::NonNumericValue);
        assert_eq!(diagnostic.severity, Severity::Error);
        assert!(
            diagnostic.message.contains("expected an integer"),
            "{diagnostic:?}"
        );
    }
    let base_price = bad
        .errors()
        .find(|diagnostic| {
            diagnostic
                .path
                .as_ref()
                .is_some_and(|path| path.to_string() == "Values/Product/BasePrice")
        })
        .unwrap();
    assert!(base_price.message.contains("\"abc\""));
    let second_amount = bad
        .errors()
        .find(|diagnostic| {
            diagnostic
                .path
                .as_ref()
                .is_some_and(|path| path.to_string() == "Values/Cost/Costs/Item[1]/Amount")
        })
        .unwrap();
    assert!(second_amount.message.contains("\"oops\""));
    assert!(!bad.is_valid());

    let empty_numeric = view("70").validate();
    let diagnostic = empty_numeric.find(DiagnosticCode::NonNumericValue).unwrap();
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("Values/Product/BasePrice")
    );
    assert!(diagnostic.message.contains("empty value"), "{diagnostic:?}");

    // Duplicate GUID: only reported when the catalog is supplied.
    let duplicate_a = AssetView::for_guid(&document, Some(&catalog), "50").unwrap();
    let report = duplicate_a.validate();
    let diagnostic = report.find(DiagnosticCode::DuplicateGuid).unwrap();
    assert_eq!(diagnostic.severity, Severity::Error);
    assert!(
        diagnostic.message.contains("occurs 2 times"),
        "{diagnostic:?}"
    );
    assert_eq!(
        diagnostic_paths(&report),
        BTreeSet::from(["Values/Standard/GUID".to_owned()])
    );
    assert!(!report.is_valid());
    let duplicate_without_catalog = AssetView::for_guid(&document, None, "50").unwrap();
    assert!(duplicate_without_catalog.validate().diagnostics.is_empty());

    // Region/workforce checks: warning, conservative, farms/factories only.
    let wrong_region = view("60").validate();
    let diagnostic = wrong_region
        .find(DiagnosticCode::RegionWorkforceMismatch)
        .unwrap();
    assert_eq!(diagnostic.severity, Severity::Warning);
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("Values/Building/AssociatedRegions")
    );
    assert!(diagnostic.message.contains("Moderate"), "{diagnostic:?}");
    assert!(diagnostic.message.contains("1010115"), "{diagnostic:?}");
    assert!(diagnostic.message.contains("Colony01"), "{diagnostic:?}");
    assert!(wrong_region.is_valid());
    assert!(wrong_region.has_warnings());

    for guid in ["61", "62", "63", "64"] {
        let report = view(guid).validate();
        assert!(
            report
                .find(DiagnosticCode::RegionWorkforceMismatch)
                .is_none(),
            "guid {guid} should not warn: {report:?}"
        );
        assert!(report.diagnostics.is_empty(), "guid {guid}: {report:?}");
    }

    // An asset with no children at all still produces structured diagnostics.
    let last = *nodes.last().unwrap();
    let blank = AssetView::new(&document, last, Some(&catalog))
        .unwrap()
        .validate();
    assert_eq!(blank.count(DiagnosticCode::MissingGuid), 1);
    assert_eq!(blank.count(DiagnosticCode::MissingName), 1);
    assert_eq!(blank.count(DiagnosticCode::MissingTemplate), 1);
    assert_eq!(blank.family, AssetFamily::Other);
    assert!(!blank.is_valid());

    // Recovered workforce mapping.
    for (guid, region) in [
        ("1010052", "Moderate"),
        ("1010115", "Moderate"),
        ("1010116", "Moderate"),
        ("1010117", "Moderate"),
        ("1010128", "Moderate"),
        ("124478", "Moderate"),
        ("1010366", "Colony01"),
        ("1010367", "Colony01"),
        ("112653", "Arctic"),
        ("112654", "Arctic"),
        ("114340", "Africa"),
        ("114341", "Africa"),
    ] {
        assert_eq!(
            workforce_region_for_product(guid),
            Some(region),
            "guid {guid}"
        );
    }
    assert_eq!(workforce_region_for_product("1010017"), None);
    assert_eq!(workforce_region_for_product(""), None);

    // Structured read errors never panic.
    let bad_numbers = AssetView::for_guid(&document, Some(&catalog), "40").unwrap();
    let error = bad_numbers
        .read_i64(&p("Values/Product/BasePrice"))
        .unwrap_err();
    match error {
        TypedError::InvalidValue {
            path,
            value,
            expected,
        } => {
            assert_eq!(path, "Values/Product/BasePrice");
            assert_eq!(value, "abc");
            assert_eq!(expected, "integer");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let error = bad_numbers.read_i64(&p("Values/Product")).unwrap_err();
    assert!(matches!(error, TypedError::NotScalar { .. }), "{error:?}");
    assert_eq!(bad_numbers.read_i64(&p("Values/Product/Missing")), Ok(None));
    assert_eq!(
        bad_numbers.read_bool(&p("Values/Product/IsAbstract")),
        Ok(None)
    );
    let error = bad_numbers
        .read_bool(&p("Values/Product/BasePrice"))
        .unwrap_err();
    assert!(
        matches!(
            error,
            TypedError::InvalidValue {
                expected: "boolean (0/1 or true/false)",
                ..
            }
        ),
        "{error:?}"
    );
    let error = AssetView::for_guid(&document, None, "99999").unwrap_err();
    assert!(
        matches!(error, TypedError::AssetNotFound { .. }),
        "{error:?}"
    );
    let error = AssetView::new(&document, document.root_element().unwrap(), None).unwrap_err();
    assert!(matches!(error, TypedError::NotAnAsset { .. }), "{error:?}");
}
