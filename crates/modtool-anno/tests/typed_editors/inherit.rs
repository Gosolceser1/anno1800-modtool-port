use super::*;

// ---------------------------------------------------------------------------
// Synthetic: inheritance and catalog resolution
// ---------------------------------------------------------------------------

#[test]
fn synthetic_inheritance_resolves_with_catalog_precedence_and_dom_fallback() {
    let mut document = parse_xml(INHERIT_XML);
    let catalog = build_catalog_from_document(&document);
    assert_eq!(catalog.inherited_template_count, 2);
    assert_eq!(catalog.unresolved_template_count, 1);

    // Declared template wins; inherited chain resolves through the catalog.
    let root = AssetView::for_guid(&document, Some(&catalog), "1").unwrap();
    assert_eq!(root.declared_template(), "Product");
    assert_eq!(root.effective_template(), "Product");
    assert_eq!(root.family(), AssetFamily::Product);
    assert!(!root.inherited());
    assert_eq!(root.base_asset_guid(), None);

    let child = AssetView::for_guid(&document, Some(&catalog), "2").unwrap();
    assert_eq!(child.declared_template(), "");
    assert_eq!(child.base_asset_guid().as_deref(), Some("1"));
    assert_eq!(child.effective_template(), "Product");
    assert_eq!(child.family(), AssetFamily::Product);
    assert!(child.inherited());
    let projection = child.project();
    assert_eq!(projection.declared_template, "");
    assert_eq!(projection.base_asset_guid.as_deref(), Some("1"));
    assert_eq!(projection.effective_template, "Product");
    assert!(projection.inherited);
    assert_eq!(projection.standard.name, "Child Product");
    assert_eq!(as_product(&projection).base_price, Some(12));

    // Multi-hop chain: resolved via catalog; only overrides are present.
    let grandchild = AssetView::for_guid(&document, Some(&catalog), "3").unwrap();
    assert_eq!(grandchild.effective_template(), "Product");
    assert_eq!(grandchild.family(), AssetFamily::Product);
    assert!(grandchild.inherited());
    let projection = grandchild.project();
    assert_eq!(as_product(&projection).base_price, None);
    assert_eq!(projection.standard.name, "Grandchild Product");
    assert!(
        projection
            .sections
            .iter()
            .all(|section| section.name == "Standard")
    );

    // Same chain resolves without a catalog through a DOM-local BaseAssetGUID walk.
    let local = AssetView::for_guid(&document, None, "3").unwrap();
    assert_eq!(local.effective_template(), "Product");
    assert_eq!(local.family(), AssetFamily::Product);
    assert!(local.inherited());

    // Unresolved base: no effective template, Other family, structured diagnostic.
    let orphan = AssetView::for_guid(&document, Some(&catalog), "4").unwrap();
    assert_eq!(orphan.effective_template(), "");
    assert_eq!(orphan.family(), AssetFamily::Other);
    assert!(!orphan.inherited());
    let report = orphan.validate();
    let diagnostic = report
        .find(DiagnosticCode::UnresolvedBaseAsset)
        .unwrap_or_else(|| panic!("missing UnresolvedBaseAsset in {report:?}"));
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(
        diagnostic.path.as_ref().map(ToString::to_string).as_deref(),
        Some("BaseAssetGUID")
    );
    assert!(diagnostic.message.contains("999"));
    assert!(!report.is_valid());
    assert!(
        !orphan
            .project()
            .sections
            .iter()
            .any(|s| s.name == "Product")
    );

    // The catalog is authoritative for inherited assets even when the DOM
    // chain resolves to something else.
    let mut override_catalog = catalog.clone();
    override_catalog
        .assets
        .iter_mut()
        .find(|record| record.guid == "2")
        .expect("catalog record for GUID 2")
        .effective_template = "FarmBuilding".to_owned();
    let overridden = AssetView::for_guid(&document, Some(&override_catalog), "2").unwrap();
    assert_eq!(overridden.effective_template(), "FarmBuilding");
    assert_eq!(overridden.family(), AssetFamily::Farm);
    assert!(matches!(overridden.project().fields, FamilyFields::Farm(_)));
    // The edited catalog copy does not leak into the original.
    assert_eq!(
        AssetView::for_guid(&document, Some(&catalog), "2")
            .unwrap()
            .effective_template(),
        "Product"
    );

    // If the base asset is not in the document, the catalog can still supply
    // the effective template; without the catalog the base is unresolved.
    let external_xml = r#"<Assets>
      <Asset><BaseAssetGUID>4242</BaseAssetGUID><Values><Standard><GUID>50</GUID><Name>Catalog Child</Name></Standard></Values></Asset>
    </Assets>"#;
    let external_document = parse_xml(external_xml);
    let manual_catalog = AssetCatalog {
        assets: vec![AssetRecord {
            guid: "50".to_owned(),
            template: String::new(),
            effective_template: "FactoryBuilding7".to_owned(),
            name: "Catalog Child".to_owned(),
            base_asset_guid: Some("4242".to_owned()),
        }],
        ..AssetCatalog::default()
    };
    let from_catalog =
        AssetView::for_guid(&external_document, Some(&manual_catalog), "50").unwrap();
    assert_eq!(from_catalog.effective_template(), "FactoryBuilding7");
    assert_eq!(from_catalog.family(), AssetFamily::Factory);
    assert!(from_catalog.inherited());
    let projection = from_catalog.project();
    assert!(matches!(projection.fields, FamilyFields::Factory(_)));
    assert_eq!(projection.base_asset_guid.as_deref(), Some("4242"));
    assert!(from_catalog.validate().diagnostics.is_empty());
    let without_catalog = AssetView::for_guid(&external_document, None, "50").unwrap();
    assert_eq!(without_catalog.effective_template(), "");
    assert_eq!(without_catalog.family(), AssetFamily::Other);
    assert!(
        without_catalog
            .validate()
            .find(DiagnosticCode::UnresolvedBaseAsset)
            .is_some()
    );

    // Editing an inherited asset only overrides what the caller sets.
    let mut editor = AssetEditor::for_guid(&mut document, Some(&catalog), "3").unwrap();
    assert!(editor.inherited());
    let outcome = editor
        .set_text_creating(&p("Values/Product/BasePrice"), "11")
        .unwrap();
    assert!(outcome.created);
    assert_eq!(outcome.path.to_string(), "Values/Product/BasePrice");
    let projection = editor.project();
    assert_eq!(projection.effective_template, "Product");
    assert!(projection.inherited);
    assert_eq!(as_product(&projection).base_price, Some(11));
    assert!(editor.validate().is_valid());
    let bytes = document.to_bytes();
    let reparsed = Document::parse_bytes(&bytes).unwrap();
    let reparsed_view = AssetView::for_guid(&reparsed, Some(&catalog), "3").unwrap();
    assert_eq!(as_product(&reparsed_view.project()).base_price, Some(11));
}
