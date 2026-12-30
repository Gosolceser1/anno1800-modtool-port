use super::*;

// ---------------------------------------------------------------------------
// Real retail: diagnostics on representative assets
// ---------------------------------------------------------------------------

#[test]
fn real_retail_validation_is_clean_for_supported_families() {
    let Some(retail) = retail() else {
        return;
    };

    let supported = [
        ("1010196", AssetFamily::Product, "timber"),
        ("1010017", AssetFamily::Product, "Money"),
        ("1010262", AssetFamily::Farm, "agriculture_01 (Grain Farm)"),
        (
            "1010310",
            AssetFamily::Factory,
            "coastal_02 (Niter Coast Building)",
        ),
        ("1010305", AssetFamily::Factory, "mining_02 (Iron Mine)"),
        (
            "1010301",
            AssetFamily::Factory,
            "heavy_06 (Advanced Weapons Heavy Industry)",
        ),
        ("190705", AssetFamily::Item, "Henri Zanchi, Man of Steel"),
        ("190677", AssetFamily::Item, "Lecturer"),
        ("190449", AssetFamily::Item, "common dolphin"),
        (
            "190698",
            AssetFamily::Item,
            "Rohit Bhargava, the Naval Architect",
        ),
        ("100712", AssetFamily::Item, "CQO_Prisoner_Item"),
        ("191849", AssetFamily::Item, "Steel Plating"),
        (
            "192214",
            AssetFamily::Item,
            "Blueprints for an enormous cruiser liner",
        ),
        ("102455", AssetFamily::Ship, "Anno Union Ship - For Sale"),
        ("100439", AssetFamily::Ship, "Frigate (Military)"),
        ("101211", AssetFamily::Ship, "WorldMapSessionAsset"),
        ("100828", AssetFamily::Ship, "CQO_Schooner (EventTrader)"),
        (
            "1010364",
            AssetFamily::PublicBuilding,
            "service_09 (Club House)",
        ),
        (
            "101269",
            AssetFamily::Farm,
            "agriculture_colony01_09 (Cattle Farm)",
        ),
        (
            "101303",
            AssetFamily::Factory,
            "coastal_colony01_02 (Niter Coast Building)",
        ),
        ("102430", AssetFamily::Ship, "Pirate Frigate"),
        (
            "101258",
            AssetFamily::PublicBuilding,
            "service_colony01_02 (Chapel)",
        ),
    ];
    for (guid, family, name) in supported {
        let view = retail_view(retail, guid);
        let report = view.validate();
        assert_eq!(report.guid, guid);
        assert_eq!(report.name, name, "guid {guid}");
        assert_eq!(report.family, family, "guid {guid}");
        assert!(
            report.diagnostics.is_empty(),
            "retail {family} {guid} ({name}) should validate cleanly, got {report:?}"
        );
        assert!(report.is_valid(), "guid {guid}");
        assert!(!report.has_warnings(), "guid {guid}");
    }

    // A real non-editor template: valid, but flagged as having no typed family.
    let text = retail_view(retail, "999272");
    assert_eq!(text.declared_template(), "Text");
    assert_eq!(text.family(), AssetFamily::Other);
    assert_eq!(text.project().family, AssetFamily::Other);
    let report = text.validate();
    assert!(report.is_valid());
    assert_eq!(report.count(DiagnosticCode::UnknownTemplate), 1);
    let diagnostic = report.find(DiagnosticCode::UnknownTemplate).unwrap();
    assert_eq!(diagnostic.severity, Severity::Warning);
    assert!(diagnostic.message.contains("Text"));
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("Template")
    );

    // Inherited non-editor templates resolve through the catalog and are only
    // warned about (never treated as missing Template).
    let residence = retail_view(retail, "101254");
    assert_eq!(residence.declared_template(), "");
    assert_eq!(residence.effective_template(), "ResidenceBuilding7");
    assert_eq!(residence.family(), AssetFamily::Other);
    assert!(residence.inherited());
    let report = residence.validate();
    assert!(report.is_valid());
    assert_eq!(report.count(DiagnosticCode::UnknownTemplate), 1);
    let diagnostic = report.find(DiagnosticCode::UnknownTemplate).unwrap();
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("BaseAssetGUID")
    );
    assert!(diagnostic.message.contains("1010343"), "{diagnostic:?}");

    // Retail-wide invariant that backs the conservative region/workforce rule:
    // every farm/factory asset with recognised workforce maintenance has an
    // AssociatedRegions value that includes the corresponding region.
    let nodes = asset_definition_nodes(&retail.document);
    let mut checked = 0usize;
    for node in &nodes {
        let view = AssetView::new(&retail.document, *node, Some(&retail.catalog)).unwrap();
        let family = view.family();
        if !matches!(family, AssetFamily::Farm | AssetFamily::Factory) {
            continue;
        }
        let projection = view.project();
        let fields = as_building(&projection);
        let required: BTreeSet<&'static str> = fields
            .maintenance
            .iter()
            .filter_map(|entry| entry.product.as_deref())
            .filter_map(workforce_region_for_product)
            .collect();
        if required.is_empty() {
            continue;
        }
        // Some newly classified templateGroups entries (for example free-area
        // buildings) carry workforce maintenance but no explicit
        // Building/AssociatedRegions; the recovered CHECKCONSISTENCY rule only
        // compares when regions are present. They still must validate cleanly.
        if fields.associated_regions.is_empty() {
            assert!(
                !view.validate().has_errors(),
                "workforce building {} has errors: {:?}",
                projection.standard.guid,
                view.validate().diagnostics
            );
            continue;
        }
        checked += 1;
        for region in required {
            assert!(
                fields
                    .associated_regions
                    .iter()
                    .any(|declared| declared == region),
                "workforce region {region} missing on {} ({:?})",
                projection.standard.guid,
                fields.associated_regions
            );
        }
        assert!(
            !view.validate().has_errors(),
            "retail workforce building {} has errors: {:?}",
            projection.standard.guid,
            view.validate().diagnostics
        );
    }
    assert!(
        checked >= 70,
        "expected the retail sample's workforce buildings, checked {checked}"
    );

    // Full sweep: every retail asset in a supported family must pass validation
    // without errors or warnings. This exercises the identity, numeric and
    // region/workforce rules against all ~1.4k family assets in the sample, not
    // just the representatives above.
    let mut family_assets = 0usize;
    let mut seen_families: BTreeSet<&'static str> = BTreeSet::new();
    for node in &nodes {
        let view = AssetView::new(&retail.document, *node, Some(&retail.catalog)).unwrap();
        let family = view.family();
        if family == AssetFamily::Other {
            continue;
        }
        family_assets += 1;
        seen_families.insert(family.as_str());
        let report = view.validate();
        assert!(
            report.diagnostics.is_empty(),
            "retail {family} {} ({:?}) produced diagnostics: {:?}",
            report.guid,
            report.name,
            report.diagnostics
        );
        assert!(report.is_valid());
    }
    assert!(
        family_assets >= 1_400,
        "expected all supported-family assets to be swept, saw {family_assets}"
    );
    assert_eq!(
        seen_families,
        BTreeSet::from([
            "product",
            "farm",
            "factory",
            "item",
            "ship",
            "public_building",
        ])
    );
}
