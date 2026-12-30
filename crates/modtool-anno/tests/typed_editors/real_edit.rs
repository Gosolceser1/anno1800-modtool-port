use super::*;

// ---------------------------------------------------------------------------
// Real retail: edit + byte preservation + reparse
// ---------------------------------------------------------------------------

#[test]
fn real_retail_edit_preserves_untouched_bytes_and_survives_reparse() {
    let Some(retail) = retail() else {
        return;
    };
    let path = retail_assets_path();
    let original = fs::read(&path).expect("read retail assets.xml bytes");

    // A clone lets us edit while the shared read-only snapshot stays intact.
    let mut document = retail.document.clone();
    assert_eq!(
        document.to_bytes(),
        original,
        "retail assets.xml must round-trip byte-exact before editing"
    );

    let mut editor =
        AssetEditor::for_guid(&mut document, Some(&retail.catalog), "1010196").unwrap();
    assert_eq!(editor.family(), AssetFamily::Product);
    assert_eq!(editor.read_i64(&p(paths::PRODUCT_BASE_PRICE)), Ok(Some(5)));

    // 1. Existing scalar: 5 -> 7.
    let outcome = editor.set_text(&p(paths::PRODUCT_BASE_PRICE), "7").unwrap();
    assert!(!outcome.created);
    assert!(outcome.changed);
    assert_eq!(outcome.previous.as_deref(), Some("5"));

    // Idempotent set is a no-op.
    let noop = editor.set_text(&p(paths::PRODUCT_BASE_PRICE), "7").unwrap();
    assert!(!noop.changed);
    assert!(!noop.created);

    // 2. Add a missing leaf below the existing <Product> element.
    let created = editor
        .set_text_creating(&p(paths::PRODUCT_PATH_LAYER), "Railway;Street")
        .unwrap();
    assert!(created.created);
    assert!(created.changed);
    assert!(created.previous.is_none());

    // 3. Add a missing list container and its first item.
    let region_path = editor
        .append_list_item(
            &p(paths::PRODUCT_PRODUCTION_REGIONS),
            "Item",
            &[("RegionType", "Moderate")],
        )
        .unwrap();
    assert_eq!(
        region_path.to_string(),
        "Values/Product/ProductionRegions/Item"
    );
    let region_path = editor
        .append_list_item(
            &p(paths::PRODUCT_PRODUCTION_REGIONS),
            "Item",
            &[("RegionType", "Arctic")],
        )
        .unwrap();
    assert_eq!(
        region_path.to_string(),
        "Values/Product/ProductionRegions/Item[1]"
    );

    // 4. Append to an existing list (expedition attributes).
    let expedition_path = editor
        .append_list_item(
            &p("Values/ExpeditionAttribute/ExpeditionAttributes"),
            "Item",
            &[("Attribute", "Navigation"), ("Amount", "10")],
        )
        .unwrap();
    assert_eq!(
        expedition_path.to_string(),
        "Values/ExpeditionAttribute/ExpeditionAttributes/Item[1]"
    );

    // In-memory projection/validation reflect the edits.
    let projection = editor.project();
    let fields = as_product(&projection);
    assert_eq!(fields.base_price, Some(7));
    assert_eq!(fields.path_layers, vec!["Railway", "Street"]);
    assert_eq!(fields.production_regions, vec!["Moderate", "Arctic"]);
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(10));
    let report = editor.validate();
    assert!(
        report.diagnostics.is_empty(),
        "edited timber should validate cleanly: {report:?}"
    );

    let edited = editor.view().document().to_bytes();

    // Untouched prefix before the edited asset, untouched suffix after it, and
    // its sibling assets/directives are byte-exact.
    let (before_start, before_end) = asset_span(&original, "1010196");
    let (after_start, after_end) = asset_span(&edited, "1010196");
    assert_eq!(
        &original[..before_start],
        &edited[..after_start],
        "prefix before the edited asset changed"
    );
    assert_eq!(
        &original[before_end..],
        &edited[after_end..],
        "suffix after the edited asset changed"
    );
    let before_asset = &original[before_start..before_end];
    let after_asset = &edited[after_start..after_end];
    assert_ne!(before_asset, after_asset);
    assert_eq!(
        between(before_asset, b"<Standard>", b"</Standard>"),
        between(after_asset, b"<Standard>", b"</Standard>"),
        "Standard block inside the edited asset changed"
    );
    assert_eq!(
        between(before_asset, b"<Text>", b"</Text>"),
        between(after_asset, b"<Text>", b"</Text>"),
        "Text block inside the edited asset changed"
    );
    // Edits report only the intended additions in the asset body.
    assert!(edited.len() > original.len());
    let added_bytes = edited.len() - original.len();
    assert!(after_asset.len() > before_asset.len());
    assert!(after_asset.len() - before_asset.len() <= added_bytes);

    // Reparse the edited bytes: changes survive and untouched assets still parse.
    let reparsed = Document::parse_bytes(&edited).expect("reparse edited retail assets.xml");
    let view = AssetView::for_guid(&reparsed, Some(&retail.catalog), "1010196").unwrap();
    let projection = view.project();
    assert_eq!(projection.declared_template, "Product");
    assert_eq!(projection.family, AssetFamily::Product);
    assert_eq!(projection.standard.guid, "1010196");
    assert_eq!(projection.standard.name, "timber");
    assert_eq!(
        projection.standard.icon_filename.as_deref(),
        Some("data/ui/2kimages/main/3dicons/icon_wooden_planks.png")
    );
    let fields = as_product(&projection);
    assert_eq!(fields.base_price, Some(7));
    assert_eq!(fields.civ_level, Some(1));
    assert_eq!(fields.associated_regions, vec!["Moderate", "Colony01"]);
    assert_eq!(fields.path_layers, vec!["Railway", "Street"]);
    assert_eq!(fields.production_regions, vec!["Moderate", "Arctic"]);
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(10));
    let report = view.validate();
    assert!(
        report.diagnostics.is_empty(),
        "reparsed edited timber should validate cleanly: {report:?}"
    );
    // A sibling asset is untouched and still readable.
    let money = AssetView::for_guid(&reparsed, Some(&retail.catalog), "1010017").unwrap();
    let money_projection = money.project();
    assert_eq!(money_projection.standard.name, "Money");
    assert_eq!(as_product(&money_projection).base_price, None);
    // The rest of the file still parses to the same asset/node structure: the
    // catalog count derived from the reparsed document matches the original.
    let reparsed_catalog = build_catalog_from_document(&reparsed);
    assert_eq!(reparsed_catalog.asset_count, retail.catalog.asset_count);
    assert_eq!(
        reparsed_catalog.duplicate_guids,
        retail.catalog.duplicate_guids
    );
    assert_eq!(reparsed_catalog.duplicate_guids.len(), 0);
}
