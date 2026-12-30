//! Tests for `modtool_anno::typed`: synthetic inheritance/editing/diagnostics
//! plus real retail assets from `target/retail-sample2` (skipped gracefully when
//! the sample is absent).

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_anno::catalog::{
    AssetCatalog, AssetFamily, AssetRecord, asset_definition_nodes, build_catalog_from_document,
    family_for_template,
};
use modtool_anno::typed::{
    AssetEditor, AssetPath, AssetProjection, AssetView, BuildingFields, DiagnosticCode,
    FamilyFields, ItemFields, ProductFields, SectionView, Severity, ShipFields, TypedError, paths,
    workforce_region_for_product,
};
use modtool_core::asset_xml::{Document, NodeId};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn p(path: &str) -> AssetPath {
    AssetPath::parse(path).unwrap_or_else(|error| panic!("invalid test path {path:?}: {error}"))
}

fn parse_xml(xml: &str) -> Document {
    Document::parse(xml).unwrap_or_else(|error| panic!("test XML failed to parse: {error}"))
}

fn node_map(document: &Document) -> HashMap<String, NodeId> {
    asset_definition_nodes(document)
        .into_iter()
        .filter_map(|node| {
            let guid = document
                .path_text(node, &["Values", "Standard", "GUID"])
                .map(|text| text.trim().to_owned())?;
            Some((guid, node))
        })
        .collect()
}

fn as_product(projection: &AssetProjection) -> &ProductFields {
    match &projection.fields {
        FamilyFields::Product(fields) => fields,
        other => panic!("expected product fields, got {other:?}"),
    }
}

fn as_building(projection: &AssetProjection) -> &BuildingFields {
    match &projection.fields {
        FamilyFields::Farm(fields)
        | FamilyFields::Factory(fields)
        | FamilyFields::PublicBuilding(fields) => fields,
        other => panic!("expected building fields, got {other:?}"),
    }
}

fn as_item(projection: &AssetProjection) -> &ItemFields {
    match &projection.fields {
        FamilyFields::Item(fields) => fields,
        other => panic!("expected item fields, got {other:?}"),
    }
}

fn as_ship(projection: &AssetProjection) -> &ShipFields {
    match &projection.fields {
        FamilyFields::Ship(fields) => fields,
        other => panic!("expected ship fields, got {other:?}"),
    }
}

fn section_at<'a>(section: &'a SectionView, path: &[&str]) -> Option<&'a SectionView> {
    let mut current = section;
    for name in path {
        current = current.children.iter().find(|child| child.name == *name)?;
    }
    Some(current)
}

fn diagnostic_paths(report: &modtool_anno::typed::ValidationReport) -> BTreeSet<String> {
    report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.path.as_ref().map(ToString::to_string))
        .collect()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn rfind_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

/// Byte span of the `<Asset>...</Asset>` block whose Standard GUID matches.
/// Nesting-aware so scalar `<Asset>123</Asset>` references cannot confuse it.
fn asset_span(bytes: &[u8], guid: &str) -> (usize, usize) {
    let marker = format!("<GUID>{guid}</GUID>");
    let position = find_bytes(bytes, marker.as_bytes()).expect("GUID marker in assets.xml");
    let start = rfind_bytes(&bytes[..position], b"<Asset>").expect("opening <Asset>");
    let mut depth = 0usize;
    let mut cursor = start;
    loop {
        let open = find_bytes(&bytes[cursor..], b"<Asset>").map(|offset| cursor + offset);
        let close = find_bytes(&bytes[cursor..], b"</Asset>").map(|offset| cursor + offset);
        match (open, close) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                cursor = open + b"<Asset>".len();
            }
            (_, Some(close)) => {
                depth = depth.saturating_sub(1);
                cursor = close + b"</Asset>".len();
                if depth == 0 {
                    return (start, cursor);
                }
            }
            _ => panic!("unterminated asset block for GUID {guid}"),
        }
    }
}

fn between<'a>(bytes: &'a [u8], open: &[u8], close: &[u8]) -> &'a [u8] {
    let start = find_bytes(bytes, open).expect("opening marker");
    let end = find_bytes(&bytes[start..], close).expect("closing marker") + start + close.len();
    &bytes[start..end]
}

// ---------------------------------------------------------------------------
// Synthetic: editing, byte preservation, reparse
// ---------------------------------------------------------------------------

const EDIT_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- prefix marker: must survive byte-exact -->
<Assets>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>10</GUID>
        <Name>Timber</Name>
        <IconFilename>data/icons/timber.png</IconFilename>
      </Standard>
      <Custom>
        <Thing>abc</Thing>
      </Custom>
      <Product>
        <BasePrice>5</BasePrice>
        <CivLevel>1</CivLevel>
        <AssociatedRegion>Moderate;Colony01</AssociatedRegion>
        <IsAbstract>0</IsAbstract>
      </Product>
      <ExpeditionAttribute>
        <BaseMorale>0</BaseMorale>
        <ExpeditionAttributes>
          <Item>
            <Attribute>Crafting</Attribute>
            <Amount>20</Amount>
          </Item>
        </ExpeditionAttributes>
      </ExpeditionAttribute>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>11</GUID>
        <Name>Sibling</Name>
      </Standard>
    </Values>
  </Asset>
</Assets>
"#;

#[test]
fn synthetic_edit_operations_preserve_untouched_bytes_and_survive_reparse() {
    let mut document = parse_xml(EDIT_XML);
    let original = document.to_bytes();
    assert_eq!(
        original,
        EDIT_XML.as_bytes(),
        "clean parse/serialize must round-trip byte-exact"
    );

    let view = AssetView::for_guid(&document, None, "10").unwrap();
    let projection = view.project();
    assert_eq!(projection.family, AssetFamily::Product);
    assert_eq!(projection.standard.guid, "10");
    assert_eq!(projection.standard.name, "Timber");
    assert_eq!(
        projection.standard.icon_filename.as_deref(),
        Some("data/icons/timber.png")
    );
    assert!(projection.standard.info_description.is_none());
    let fields = as_product(&projection);
    assert_eq!(fields.base_price, Some(5));
    assert_eq!(fields.civ_level, Some(1));
    assert_eq!(fields.associated_regions, vec!["Moderate", "Colony01"]);
    assert_eq!(fields.is_abstract, Some(false));
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 1);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(20));
    // Unknown section is exposed generically.
    assert_eq!(
        projection
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Custom"]
    );
    let custom = projection.section("Custom").expect("Custom section");
    assert_eq!(custom.value, None);
    assert_eq!(custom.children.len(), 1);
    assert_eq!(custom.children[0].path.to_string(), "Values/Custom/Thing");
    assert_eq!(custom.children[0].value.as_deref(), Some("abc"));

    // Read helpers.
    assert_eq!(
        view.read_text(&p("Values/Standard/Name")).as_deref(),
        Some("Timber")
    );
    assert_eq!(view.read_i64(&p("Values/Product/BasePrice")), Ok(Some(5)));
    assert_eq!(view.read_f64(&p("Values/Product/BasePrice")), Ok(Some(5.0)));
    assert_eq!(
        view.read_bool(&p("Values/Product/IsAbstract")),
        Ok(Some(false))
    );
    assert_eq!(view.read_i64(&p("Values/Product/Missing")), Ok(None));
    assert!(view.contains(&p("Values/Custom/Thing")));
    assert!(view.node_at(&p("Values/Custom/Thing")).is_some());
    let entries = view.read_list(
        &p("Values/ExpeditionAttribute/ExpeditionAttributes"),
        "Item",
    );
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].index, 0);
    assert_eq!(entries[0].get("Attribute"), Some("Crafting"));
    assert_eq!(entries[0].get("Amount"), Some("20"));
    assert!(view.read_list(&p("Values/Cost/Costs"), "Item").is_empty());

    let mut editor = AssetEditor::for_guid(&mut document, None, "10").unwrap();
    assert_eq!(editor.family(), AssetFamily::Product);
    assert!(!editor.inherited());

    // Editing a missing path without creating intermediates is a structured error.
    let error = editor
        .set_text(&p("Values/Cost/Costs/Item/Ingredient"), "1010017")
        .unwrap_err();
    assert!(
        matches!(error, TypedError::PathNotFound { .. }),
        "unexpected error: {error:?}"
    );
    assert_eq!(
        editor.view().document().to_bytes(),
        original,
        "failed edit must not change bytes"
    );

    // Setting a value on a container is rejected instead of clobbering children.
    let error = editor.set_text(&p("Values/Product"), "oops").unwrap_err();
    assert!(
        matches!(error, TypedError::NotScalar { .. }),
        "unexpected error: {error:?}"
    );
    assert_eq!(editor.view().document().to_bytes(), original);

    // An invalid field path in append_list_item must not partially modify the document.
    let error = editor
        .append_list_item(
            &p("Values/ExpeditionAttribute/ExpeditionAttributes"),
            "Item",
            &[("Amount[1]", "5")],
        )
        .unwrap_err();
    assert!(
        matches!(error, TypedError::CannotCreate { .. }),
        "unexpected error: {error:?}"
    );
    assert_eq!(editor.view().document().to_bytes(), original);

    // Existing scalar: exactly one byte changes ("5" -> "7"), nothing else.
    let outcome = editor
        .set_text(&p("Values/Product/BasePrice"), "7")
        .unwrap();
    assert!(!outcome.created);
    assert!(outcome.changed);
    assert_eq!(outcome.previous.as_deref(), Some("5"));
    assert_eq!(outcome.value, "7");
    assert_eq!(outcome.path.to_string(), "Values/Product/BasePrice");
    let after_price = editor.view().document().to_bytes();
    assert_eq!(after_price.len(), original.len());
    let differing: Vec<usize> = original
        .iter()
        .zip(&after_price)
        .enumerate()
        .filter(|(_, (before, after))| before != after)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(differing.len(), 1, "only the edited text byte may change");
    assert_eq!(original[differing[0]], b'5');
    assert_eq!(after_price[differing[0]], b'7');

    // Setting the same value again is a byte-preserving no-op.
    let noop = editor
        .set_text(&p("Values/Product/BasePrice"), "7")
        .unwrap();
    assert!(!noop.changed);
    assert!(!noop.created);
    assert_eq!(noop.previous.as_deref(), Some("7"));
    assert_eq!(editor.view().document().to_bytes(), after_price);

    // A scalar leaf is not a container: auto-creation below it is refused
    // rather than turning `<BasePrice>7</BasePrice>` into mixed content.
    let error = editor
        .set_text_creating(&p("Values/Product/BasePrice/Amount"), "1")
        .unwrap_err();
    assert!(
        matches!(error, TypedError::CannotCreate { .. }),
        "unexpected error: {error:?}"
    );
    let error = editor
        .append_child_element(&p("Values/Product/BasePrice"), "Amount")
        .unwrap_err();
    assert!(
        matches!(error, TypedError::CannotCreate { .. }),
        "unexpected error: {error:?}"
    );
    assert_eq!(editor.view().document().to_bytes(), after_price);

    // Create a leaf below an existing parent.
    let created = editor
        .set_text_creating(&p("Values/Product/PathLayer"), "Railway;Street")
        .unwrap();
    assert!(created.created);
    assert!(created.changed);
    assert!(created.previous.is_none());

    // Create missing intermediate elements below Values.
    let created = editor
        .set_text_creating(
            &p("Values/Product/ProductionRegions/Item/RegionType"),
            "Moderate",
        )
        .unwrap();
    assert!(created.created);
    assert_eq!(
        created.path.to_string(),
        "Values/Product/ProductionRegions/Item/RegionType"
    );

    // Append list items (one to the nested ProductionRegions list, one to a
    // completely missing Cost/Costs container).
    let second_region = editor
        .append_list_item(
            &p("Values/Product/ProductionRegions"),
            "Item",
            &[("RegionType", "Arctic")],
        )
        .unwrap();
    assert_eq!(
        second_region.to_string(),
        "Values/Product/ProductionRegions/Item[1]"
    );
    let first_cost = editor
        .append_list_item(
            &p("Values/Cost/Costs"),
            "Item",
            &[("Ingredient", "1010196"), ("Amount", "4")],
        )
        .unwrap();
    assert_eq!(first_cost.to_string(), "Values/Cost/Costs/Item");
    let second_cost = editor
        .append_list_item(
            &p("Values/Cost/Costs"),
            "Item",
            &[("Ingredient", "1010017"), ("Amount", "500")],
        )
        .unwrap();
    assert_eq!(second_cost.to_string(), "Values/Cost/Costs/Item[1]");
    let expedition_item = editor
        .append_list_item(
            &p("Values/ExpeditionAttribute/ExpeditionAttributes"),
            "Item",
            &[("Attribute", "Navigation"), ("Amount", "10")],
        )
        .unwrap();
    assert_eq!(
        expedition_item.to_string(),
        "Values/ExpeditionAttribute/ExpeditionAttributes/Item[1]"
    );
    // A nested field path can be supplied to append_list_item.
    let nested = editor
        .append_list_item(
            &p("Values/Cost/Costs"),
            "Item",
            &[
                ("Ingredient", "1010205"),
                ("VectorElement/InheritedIndex", "2"),
            ],
        )
        .unwrap();
    assert_eq!(nested.to_string(), "Values/Cost/Costs/Item[2]");
    assert_eq!(
        editor
            .read_text(&expedition_item.child("Attribute"))
            .as_deref(),
        Some("Navigation")
    );

    // Read back through the editor and validate.
    assert_eq!(editor.read_i64(&p("Values/Product/BasePrice")), Ok(Some(7)));
    let costs = editor.read_list(&p("Values/Cost/Costs"), "Item");
    assert_eq!(costs.len(), 3);
    assert_eq!(costs[0].get("Ingredient"), Some("1010196"));
    assert_eq!(costs[0].get("Amount"), Some("4"));
    assert_eq!(costs[2].get("Ingredient"), Some("1010205"));
    assert_eq!(costs[2].get("VectorElement/InheritedIndex"), Some("2"));
    let after_all = editor.project();
    let fields = as_product(&after_all);
    assert_eq!(fields.base_price, Some(7));
    assert_eq!(fields.path_layers, vec!["Railway", "Street"]);
    assert_eq!(fields.production_regions, vec!["Moderate", "Arctic"]);
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    let report = editor.validate();
    assert!(
        report.diagnostics.is_empty(),
        "edited synthetic product should validate cleanly: {report:?}"
    );

    // Remove a leaf and a list item; removing again reports false.
    assert!(editor.remove(&p("Values/Product/PathLayer")).unwrap());
    assert!(!editor.remove(&p("Values/Product/PathLayer")).unwrap());
    assert!(editor.remove(&p("Values/Cost/Costs/Item[1]")).unwrap());
    assert!(!editor.remove(&p("Values/Cost/Costs/Item[9]")).unwrap());
    let error = editor.remove(&p("/")).unwrap_err();
    assert!(
        matches!(error, TypedError::CannotRemove { .. }),
        "unexpected error: {error:?}"
    );
    // Removing a parent removes its subtree.
    assert!(editor.remove(&p("Values/Cost")).unwrap());
    assert!(!editor.contains(&p("Values/Cost/Costs/Item")));

    let edited = editor.view().document().to_bytes();

    // Prefix, sibling asset and suffix around the touched asset are byte-exact.
    let (before_start, before_end) = asset_span(&original, "10");
    let (after_start, after_end) = asset_span(&edited, "10");
    assert_eq!(&original[..before_start], &edited[..after_start]);
    assert_eq!(&original[before_end..], &edited[after_end..]);
    let before_asset = &original[before_start..before_end];
    let after_asset = &edited[after_start..after_end];
    assert_ne!(before_asset, after_asset);
    assert_eq!(
        between(before_asset, b"<Standard>", b"</Standard>"),
        between(after_asset, b"<Standard>", b"</Standard>")
    );
    assert_eq!(
        between(before_asset, b"<Custom>", b"</Custom>"),
        between(after_asset, b"<Custom>", b"</Custom>")
    );

    // Reparse the edited bytes and verify the changes survive. PathLayer and
    // Cost were removed above, so only the remaining edits must be present.
    let mut reparsed = Document::parse_bytes(&edited).unwrap();
    let view = AssetView::for_guid(&reparsed, None, "10").unwrap();
    let projection = view.project();
    let fields = as_product(&projection);
    assert_eq!(projection.standard.name, "Timber");
    assert_eq!(fields.base_price, Some(7));
    assert!(fields.path_layers.is_empty());
    assert_eq!(fields.production_regions, vec!["Moderate", "Arctic"]);
    assert!(
        !projection
            .sections
            .iter()
            .any(|section| section.name == "Cost")
    );
    assert_eq!(fields.expedition.attributes.len(), 2);
    let report = view.validate();
    assert!(
        report.diagnostics.is_empty(),
        "reparsed edited product should validate cleanly: {report:?}"
    );
    // Sibling asset still exists and is untouched.
    let sibling = AssetView::for_guid(&reparsed, None, "11").unwrap();
    assert_eq!(sibling.project().standard.name, "Sibling");

    // And the reparsed bytes still serialize identically.
    assert_eq!(reparsed.to_bytes(), edited);
    // Re-open an editor on the reparsed document: edits still work.
    let mut editor = AssetEditor::for_guid(&mut reparsed, None, "10").unwrap();
    let outcome = editor.set_text(&p("Values/Product/CivLevel"), "3").unwrap();
    assert!(outcome.changed);
    assert_eq!(editor.read_i64(&p("Values/Product/CivLevel")), Ok(Some(3)));
}

// ---------------------------------------------------------------------------
// Synthetic: inheritance and catalog resolution
// ---------------------------------------------------------------------------

const INHERIT_XML: &str = r#"<Assets>
  <Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Root Product</Name></Standard><Product><BasePrice>10</BasePrice></Product></Values></Asset>
  <Asset><BaseAssetGUID>1</BaseAssetGUID><Values><Standard><GUID>2</GUID><Name>Child Product</Name></Standard><Product><BasePrice>12</BasePrice></Product></Values></Asset>
  <Asset><BaseAssetGUID>2</BaseAssetGUID><Values><Standard><GUID>3</GUID><Name>Grandchild Product</Name></Standard></Values></Asset>
  <Asset><BaseAssetGUID>999</BaseAssetGUID><Values><Standard><GUID>4</GUID><Name>Orphan Asset</Name></Standard></Values></Asset>
</Assets>"#;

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

// ---------------------------------------------------------------------------
// Synthetic: every supported template/family and its main fields
// ---------------------------------------------------------------------------

const FAMILY_XML: &str = r#"<Assets>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard><GUID>100</GUID><Name>Synthetic Product</Name><IconFilename>data/icons/product.png</IconFilename><InfoDescription>11742</InfoDescription><ID>ProductSynthetic</ID></Standard>
      <Product>
        <StorageLevel>Building</StorageLevel>
        <ProductCategory>11707</ProductCategory>
        <BasePrice>7</BasePrice>
        <CivLevel>2</CivLevel>
        <AssociatedRegion>Moderate;Colony01</AssociatedRegion>
        <PathLayer>Railway;Street</PathLayer>
        <IsAbstract>1</IsAbstract>
        <IsStrategicResource>0</IsStrategicResource>
        <IsWorkforce>0</IsWorkforce>
        <CanBeNegative>0</CanBeNegative>
        <DeltaOnly>0</DeltaOnly>
        <ProductColor>#FFAA00</ProductColor>
        <ProductionRegions>
          <Item><RegionType>Moderate</RegionType></Item>
          <Item><RegionType>Arctic</RegionType></Item>
        </ProductionRegions>
      </Product>
      <ExpeditionAttribute>
        <BaseMorale>5</BaseMorale>
        <ExpeditionAttributes>
          <Item><Attribute>Crafting</Attribute><Amount>20</Amount></Item>
          <Item><Attribute>Navigation</Attribute><Amount>10</Amount></Item>
        </ExpeditionAttributes>
        <ItemDifficulties>Easy;Average</ItemDifficulties>
        <ItemRegions>NorthernEurope</ItemRegions>
        <FluffText>11742</FluffText>
      </ExpeditionAttribute>
      <Custom><Thing>abc</Thing></Custom>
    </Values>
    <ExtraAssetChild>z</ExtraAssetChild>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>200</GUID><Name>Synthetic Farm</Name></Standard>
      <Building><BuildModeRandomRotation>90</BuildModeRandomRotation><AssociatedRegions>Moderate</AssociatedRegions><TerrainType>Coast</TerrainType></Building>
      <Cost><Costs>
        <Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item>
        <Item><Ingredient>1010196</Ingredient></Item>
      </Costs><InfluenceCostType>Farm</InfluenceCostType><InfluenceCostPoints>3</InfluenceCostPoints></Cost>
      <Maintenance><Maintenances>
        <Item><Product>1010017</Product><Amount>20</Amount><InactiveAmount>10</InactiveAmount></Item>
        <Item><Product>1010052</Product><Amount>20</Amount></Item>
      </Maintenances></Maintenance>
      <FactoryBase>
        <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
        <CycleTime>60</CycleTime>
      </FactoryBase>
      <Factory7><NeededFertility>1010571</NeededFertility></Factory7>
      <Object><Variations><Item><Filename>data/graphics/buildings/farm.cfg</Filename></Item></Variations></Object>
      <SoundEmitter><ActiveSounds><Item><Sound>214800</Sound></Item></ActiveSounds></SoundEmitter>
    </Values>
  </Asset>
  <Asset>
    <Template>Farmfield</Template>
    <Values>
      <Standard><GUID>201</GUID><Name>Synthetic Field</Name></Standard>
      <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>
      <FactoryBase>
        <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>1</StorageAmount></Item></FactoryOutputs>
        <CycleTime>30</CycleTime>
      </FactoryBase>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>5</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>FactoryBuilding7</Template>
    <Values>
      <Standard><GUID>300</GUID><Name>Synthetic Factory</Name></Standard>
      <Building><BuildModeRandomRotation>180</BuildModeRandomRotation><AssociatedRegions>Moderate</AssociatedRegions><TerrainType>Land</TerrainType></Building>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>1000</Amount></Item></Costs></Cost>
      <Maintenance><Maintenances>
        <Item><Product>1010017</Product><Amount>100</Amount></Item>
        <Item><Product>1010115</Product><Amount>25</Amount></Item>
      </Maintenances></Maintenance>
      <FactoryBase>
        <FactoryInputs>
          <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
          <Item><Product>1010222</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item>
        </FactoryInputs>
        <FactoryOutputs><Item><Product>1010223</Product><Amount>1</Amount><StorageAmount>1</StorageAmount></Item></FactoryOutputs>
        <CycleTime>120</CycleTime>
        <IsMainFactory>1</IsMainFactory>
      </FactoryBase>
      <Factory7><NeededFertility>120017</NeededFertility></Factory7>
      <Object><Variations><Item><Filename>data/graphics/buildings/factory.cfg</Filename></Item></Variations></Object>
    </Values>
  </Asset>
  <Asset>
    <Template>SlotFactoryBuilding7</Template>
    <Values>
      <Standard><GUID>400</GUID><Name>Synthetic Mine</Name></Standard>
      <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <Slot><SlotType>Iron</SlotType><WorkArea>1010543</WorkArea></Slot>
      <FactoryBase>
        <FactoryOutputs><Item><Product>1010227</Product><Amount>1</Amount><StorageAmount>8</StorageAmount></Item></FactoryOutputs>
        <CycleTime>15</CycleTime>
      </FactoryBase>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>50</Amount></Item></Maintenances></Maintenance>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>250</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>HeavyFactoryBuilding</Template>
    <Values>
      <Standard><GUID>500</GUID><Name>Synthetic Heavy Factory</Name></Standard>
      <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <FactoryBase>
        <FactoryInputs>
          <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
          <Item><Product>1010222</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item>
        </FactoryInputs>
        <FactoryOutputs><Item><Product>1010223</Product><Amount>120</Amount><StorageAmount>1</StorageAmount></Item></FactoryOutputs>
        <CycleTime>120</CycleTime>
      </FactoryBase>
      <Maintenance><Maintenances><Item><Product>1010117</Product><Amount>250</Amount></Item></Maintenances></Maintenance>
      <Cost><Costs><Item><Ingredient>1010221</Ingredient><Amount>15</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>GuildhouseItem</Template>
    <Values>
      <Standard><GUID>600</GUID><Name>Synthetic Specialist</Name><IconFilename>data/icons/specialist.png</IconFilename><InfoDescription>12587</InfoDescription></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Legendary</Rarity><ItemType>Specialist</ItemType><TradePrice>750000</TradePrice><Allocation>Guildhouse</Allocation><ItemSet>191117</ItemSet><ExclusiveGroup>190000</ExclusiveGroup><Flotsam>100554</Flotsam><HasAction>1</HasAction></Item>
      <ItemEffect><EffectTargets><Item><GUID>1010296</GUID></Item><Item><GUID>1010299</GUID></Item></EffectTargets></ItemEffect>
      <ItemAction><ItemAction>Buff</ItemAction><ActionTarget>2001744</ActionTarget><ItemTarget>TargetA</ItemTarget><ItemScope>ScopeA</ItemScope><ActiveBuff>123</ActiveBuff><Charges>3</Charges><ActionDuration>30</ActionDuration><ActionCooldown>2000</ActionCooldown><ActionDistance>10</ActionDistance><ActionDescription>19180</ActionDescription><IsDestroyedAfterCooldown>1</IsDestroyedAfterCooldown><CanEndItemAction>0</CanEndItemAction><StopMovementOnInteraction>1</StopMovementOnInteraction><RepairSpeed>15</RepairSpeed></ItemAction>
      <ExpeditionAttribute><BaseMorale>0</BaseMorale><ExpeditionAttributes><Item><Attribute>Crafting</Attribute><Amount>50</Amount></Item></ExpeditionAttributes><ItemDifficulties>Hard</ItemDifficulties><FluffText>12587</FluffText></ExpeditionAttribute>
      <FactoryUpgrade><ProductivityUpgrade><Value>50</Value><Percental>1</Percental></ProductivityUpgrade></FactoryUpgrade>
      <BuildingUpgrade><MaintenanceUpgrade><Value>-75</Value><Percental>1</Percental></MaintenanceUpgrade></BuildingUpgrade>
      <CultureUpgrade><AttractivenessUpgrade><Value>-50</Value></AttractivenessUpgrade></CultureUpgrade>
      <Locked />
    </Values>
  </Asset>
  <Asset>
    <Template>TownhallItem</Template>
    <Values>
      <Standard><GUID>601</GUID><Name>Synthetic Townhall Item</Name></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Rare</Rarity><ItemType>Specialist</ItemType><TradePrice>123000</TradePrice></Item>
      <ItemEffect><EffectTargets><Item><GUID>190762</GUID></Item></EffectTargets></ItemEffect>
      <ResidenceUpgrade><WorkforceModifierInPercent>15</WorkforceModifierInPercent></ResidenceUpgrade>
    </Values>
  </Asset>
  <Asset>
    <Template>CultureItem</Template>
    <Values>
      <Standard><GUID>602</GUID><Name>Synthetic Culture Item</Name></Standard>
      <Item><Rarity>Rare</Rarity><ItemSet>191117</ItemSet><TradePrice>65000</TradePrice></Item>
      <CultureUpgrade><AttractivenessUpgrade><Value>30</Value></AttractivenessUpgrade></CultureUpgrade>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>10</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>HarborOfficeItem</Template>
    <Values>
      <Standard><GUID>603</GUID><Name>Synthetic Harbor Item</Name></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Legendary</Rarity><ItemType>Specialist</ItemType><TradePrice>990000</TradePrice></Item>
      <ShipyardUpgrade><ConstructionCostInPercent>-35</ConstructionCostInPercent></ShipyardUpgrade>
    </Values>
  </Asset>
  <Asset>
    <Template>QuestItem</Template>
    <Values>
      <Standard><GUID>604</GUID><Name>Synthetic Quest Item</Name></Standard>
      <Item><Flotsam>100554</Flotsam></Item>
      <ItemAction />
    </Values>
  </Asset>
  <Asset>
    <Template>VehicleItem</Template>
    <Values>
      <Standard><GUID>605</GUID><Name>Synthetic Vehicle Item</Name></Standard>
      <Item><MaxStackSize>1</MaxStackSize><Rarity>Rare</Rarity><TradePrice>87500</TradePrice></Item>
      <VehicleUpgrade><ForwardSpeedUpgrade><Value>-5</Value><Percental>1</Percental></ForwardSpeedUpgrade></VehicleUpgrade>
    </Values>
  </Asset>
  <Asset>
    <Template>FluffItem</Template>
    <Values>
      <Standard><GUID>606</GUID><Name>Synthetic Fluff Item</Name></Standard>
      <Item />
      <ExpeditionAttribute><BaseMorale>0</BaseMorale></ExpeditionAttribute>
    </Values>
  </Asset>
  <Asset>
    <Template>TradeShip</Template>
    <Values>
      <Standard><GUID>700</GUID><Name>Synthetic Trade Ship</Name><IconFilename>data/icons/ship.png</IconFilename><InfoDescription>1089</InfoDescription></Standard>
      <Object><Variations><Item><Filename>data/graphics/vehicle/trader/trader.cfg</Filename></Item></Variations></Object>
      <Mesh><MeshPlacement>Dynamic</MeshPlacement></Mesh>
      <Walking><ForwardSpeed>5.2</ForwardSpeed><Acceleration>0.5</Acceleration><Deceleration>1</Deceleration><TurnRadius>8</TurnRadius><TurnSpeed>20</TurnSpeed><TurnAroundRadius>8</TurnAroundRadius><TurnSpeedInPlace>20</TurnSpeedInPlace><ReservationLength>16</ReservationLength><ReservationWidth>6</ReservationWidth><LeaningMaxAngle>-10</LeaningMaxAngle><WindMinSlowdownFactor>1</WindMinSlowdownFactor><WindMaxSpeedupFactor>1</WindMaxSpeedupFactor><CargoFullFactor>0.8</CargoFullFactor><PathPlannerLayer>Water</PathPlannerLayer></Walking>
      <Attackable><MaximumHitPoints>5000</MaximumHitPoints><SelfHealPerHealTick>5</SelfHealPerHealTick><SelfHealPausedTimeIfAttacked>60000</SelfHealPausedTimeIfAttacked><HPBarOffset>4.5</HPBarOffset><AlertRange>150</AlertRange><ArmorType>Light</ArmorType></Attackable>
      <ItemContainer><SocketCount>3</SocketCount><SlotCount>6</SlotCount><SocketAllocation>Ship;SteamShip;Tradeship</SocketAllocation><StackLimit>100</StackLimit><FixedSlotContent>0</FixedSlotContent></ItemContainer>
      <ShipMaintenance><Maintenance>100</Maintenance></ShipMaintenance>
      <Cost><Costs><Item><Ingredient>1010218</Ingredient><Amount>20</Amount></Item><Item><Ingredient>1010224</Ingredient><Amount>20</Amount></Item></Costs><InfluenceCostType>TradeShip</InfluenceCostType><InfluenceCostPoints>12</InfluenceCostPoints></Cost>
      <ExpeditionAttribute><BaseMorale>70</BaseMorale></ExpeditionAttribute>
      <TradeRouteVehicle />
      <Stance />
    </Values>
  </Asset>
  <Asset>
    <Template>WarShip</Template>
    <Values>
      <Standard><GUID>800</GUID><Name>Synthetic War Ship</Name></Standard>
      <Object><Variations><Item><Filename>data/graphics/vehicle/frigate/frigate.cfg</Filename></Item></Variations></Object>
      <Walking><ForwardSpeed>5.2</ForwardSpeed></Walking>
      <Attackable><MaximumHitPoints>2000</MaximumHitPoints><SelfHealPerHealTick>1.389</SelfHealPerHealTick></Attackable>
      <Attacker><AttackRange>55</AttackRange><LineOfSightRange>100</LineOfSightRange><ReloadTime>50</ReloadTime><ProjectileAsset>102032</ProjectileAsset><ProjectileCount>14</ProjectileCount><BaseDamage>140</BaseDamage><AccuracyBase>3</AccuracyBase><AccuracyIncreaseOverDistance>90</AccuracyIncreaseOverDistance><AccuracySpeedDecay>20</AccuracySpeedDecay><TargetAngleVariation>50</TargetAngleVariation><FullVolleyTimeMin>0.4</FullVolleyTimeMin><FullVolleyTimeMax>1.2</FullVolleyTimeMax></Attacker>
      <ItemContainer><SocketCount>2</SocketCount><SlotCount>3</SlotCount></ItemContainer>
      <ShipMaintenance><Maintenance>100</Maintenance></ShipMaintenance>
      <Cost><Costs><Item><Ingredient>1010196</Ingredient><Amount>40</Amount></Item></Costs></Cost>
      <TradeRouteVehicle />
    </Values>
  </Asset>
  <Asset>
    <Template>WorldMapShip</Template>
    <Values>
      <Standard><GUID>900</GUID><Name>Synthetic World Map Ship</Name><ID>WorldMapSessionAsset</ID></Standard>
      <Object><Type>NotSerialized</Type></Object>
      <WorldMapSound><UIClickEvent>9818389</UIClickEvent></WorldMapSound>
    </Values>
  </Asset>
  <Asset>
    <Template>EventTradeShip</Template>
    <Values>
      <Standard><GUID>1000</GUID><Name>Synthetic Event Trader</Name></Standard>
      <ItemContainer><SocketCount>1</SocketCount><SlotCount>3</SlotCount></ItemContainer>
      <TradeRouteVehicle />
      <EventTrader />
      <Cost><Costs><Item><Ingredient>1010196</Ingredient><Amount>20</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>PublicServiceBuilding</Template>
    <Values>
      <Standard><GUID>1100</GUID><Name>Synthetic Public Building</Name></Standard>
      <Building><BuildModeRandomRotation>90</BuildModeRandomRotation><AssociatedRegions>Moderate</AssociatedRegions></Building>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>50000</Amount></Item></Costs></Cost>
      <Maintenance><Maintenances><Item><Product>1010017</Product><Amount>350</Amount><InactiveAmount>175</InactiveAmount></Item></Maintenances></Maintenance>
      <PublicService><FullSatisfactionDistance>35</FullSatisfactionDistance><NoSatisfactionDistance>70</NoSatisfactionDistance><PublicServiceOutputs><Item><Product>1010355</Product></Item></PublicServiceOutputs></PublicService>
      <Object><Variations><Item><Filename>data/graphics/buildings/public/club.cfg</Filename></Item></Variations></Object>
    </Values>
  </Asset>
</Assets>"#;

#[test]
fn synthetic_projections_cover_all_supported_templates_and_families() {
    let document = parse_xml(FAMILY_XML);
    let catalog = build_catalog_from_document(&document);
    assert!(catalog.duplicate_guids.is_empty());
    assert_eq!(catalog.asset_count, 18);
    let nodes = node_map(&document);

    let expectations = [
        ("100", "Product", AssetFamily::Product),
        ("200", "FarmBuilding", AssetFamily::Farm),
        ("201", "Farmfield", AssetFamily::Farm),
        ("300", "FactoryBuilding7", AssetFamily::Factory),
        ("400", "SlotFactoryBuilding7", AssetFamily::Factory),
        ("500", "HeavyFactoryBuilding", AssetFamily::Factory),
        ("600", "GuildhouseItem", AssetFamily::Item),
        ("601", "TownhallItem", AssetFamily::Item),
        ("602", "CultureItem", AssetFamily::Item),
        ("603", "HarborOfficeItem", AssetFamily::Item),
        ("604", "QuestItem", AssetFamily::Item),
        ("605", "VehicleItem", AssetFamily::Item),
        ("606", "FluffItem", AssetFamily::Item),
        ("700", "TradeShip", AssetFamily::Ship),
        ("800", "WarShip", AssetFamily::Ship),
        ("900", "WorldMapShip", AssetFamily::Ship),
        ("1000", "EventTradeShip", AssetFamily::Ship),
        ("1100", "PublicServiceBuilding", AssetFamily::PublicBuilding),
    ];
    // The catalog's family helper classifies every listed template as expected.
    for (_, template, family) in expectations {
        assert_eq!(family_for_template(template), family, "template {template}");
    }
    for (guid, template, family) in expectations {
        let node = *nodes.get(guid).unwrap_or_else(|| panic!("asset {guid}"));
        let view = AssetView::new(&document, node, Some(&catalog)).unwrap();
        assert_eq!(view.declared_template(), template, "guid {guid}");
        assert_eq!(view.effective_template(), template, "guid {guid}");
        assert_eq!(view.family(), family, "guid {guid}");
        assert!(!view.inherited(), "guid {guid}");
        let projection = view.project();
        assert_eq!(projection.family, family, "guid {guid}");
        assert_eq!(projection.effective_template, template, "guid {guid}");
        assert!(!projection.inherited, "guid {guid}");
        assert_eq!(projection.standard.guid, guid);
        assert_eq!(projection.declared_template, template);
        assert!(projection.section("Standard").is_some());
        let report = view.validate();
        assert!(
            report.diagnostics.is_empty(),
            "synthetic {template} ({guid}) should validate cleanly: {report:?}"
        );
        assert!(report.is_valid());
    }

    // ----- Product -----
    let product = AssetView::for_guid(&document, Some(&catalog), "100")
        .unwrap()
        .project();
    assert_eq!(product.standard.name, "Synthetic Product");
    assert_eq!(
        product.standard.icon_filename.as_deref(),
        Some("data/icons/product.png")
    );
    assert_eq!(product.standard.info_description.as_deref(), Some("11742"));
    assert_eq!(product.standard.id.as_deref(), Some("ProductSynthetic"));
    let fields = as_product(&product);
    assert_eq!(fields.base_price, Some(7));
    assert_eq!(fields.product_category.as_deref(), Some("11707"));
    assert_eq!(fields.civ_level, Some(2));
    assert_eq!(fields.associated_regions, vec!["Moderate", "Colony01"]);
    assert_eq!(fields.storage_level.as_deref(), Some("Building"));
    assert_eq!(fields.path_layers, vec!["Railway", "Street"]);
    assert_eq!(fields.is_abstract, Some(true));
    assert_eq!(fields.is_strategic_resource, Some(false));
    assert_eq!(fields.is_workforce, Some(false));
    assert_eq!(fields.can_be_negative, Some(false));
    assert_eq!(fields.delta_only, Some(false));
    assert_eq!(fields.product_color.as_deref(), Some("#FFAA00"));
    assert_eq!(fields.production_regions, vec!["Moderate", "Arctic"]);
    assert_eq!(fields.expedition.base_morale, Some(5));
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(20));
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(10));
    assert_eq!(
        fields.expedition.item_difficulties.as_deref(),
        Some("Easy;Average")
    );
    assert_eq!(
        fields.expedition.item_regions.as_deref(),
        Some("NorthernEurope")
    );
    assert_eq!(fields.expedition.fluff_text.as_deref(), Some("11742"));
    // Generic views: remaining sections and extra asset-level children.
    assert_eq!(
        product
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Custom"]
    );
    assert!(!product.is_mapped_section("Custom"));
    assert!(product.is_mapped_section("Product"));
    let custom = product.section("Custom").unwrap();
    assert_eq!(custom.path.to_string(), "Values/Custom");
    assert_eq!(custom.value, None);
    assert_eq!(
        section_at(custom, &["Thing"]).unwrap().value.as_deref(),
        Some("abc")
    );
    assert_eq!(
        product
            .asset_children
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ExtraAssetChild"]
    );
    assert_eq!(
        product.asset_children[0].path.to_string(),
        "ExtraAssetChild"
    );
    assert_eq!(product.asset_children[0].value.as_deref(), Some("z"));
    // JSON round-trip of a projection (serde support for CLI/GUI transport).
    let json = serde_json::to_string(&product).unwrap();
    let decoded: AssetProjection = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, product);

    // Product read helpers on the same synthetic view.
    let product_view = AssetView::for_guid(&document, Some(&catalog), "100").unwrap();
    assert_eq!(
        product_view.read_i64(&p(paths::PRODUCT_BASE_PRICE)),
        Ok(Some(7))
    );
    assert_eq!(
        product_view.read_f64(&p(paths::PRODUCT_CIV_LEVEL)),
        Ok(Some(2.0))
    );
    assert_eq!(
        product_view.read_bool(&p("Values/Product/IsAbstract")),
        Ok(Some(true))
    );
    assert_eq!(
        product_view.read_text(&p(paths::STANDARD_NAME)).as_deref(),
        Some("Synthetic Product")
    );
    let region_entries = product_view.read_list(&p("Values/Product/ProductionRegions"), "Item");
    assert_eq!(region_entries.len(), 2);
    assert_eq!(region_entries[0].get("RegionType"), Some("Moderate"));
    assert_eq!(region_entries[1].get("RegionType"), Some("Arctic"));

    // ----- FarmBuilding / Farmfield -----
    let farm = AssetView::for_guid(&document, Some(&catalog), "200")
        .unwrap()
        .project();
    let fields = as_building(&farm);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.build_mode_random_rotation, Some(90));
    assert_eq!(fields.terrain_type.as_deref(), Some("Coast"));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/farm.cfg"]
    );
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(500));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010196"));
    assert_eq!(fields.costs[1].amount, None);
    assert_eq!(fields.influence_cost_type.as_deref(), Some("Farm"));
    assert_eq!(fields.influence_cost_points, Some(3));
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(20));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(10));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010052"));
    assert_eq!(fields.maintenance[1].amount, Some(20));
    assert_eq!(fields.maintenance[1].inactive_amount, None);
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010192")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.factory_outputs[0].storage_amount, Some(2));
    assert!(fields.factory_inputs.is_empty());
    assert_eq!(fields.cycle_time, Some(60));
    assert_eq!(fields.needed_fertility.as_deref(), Some("1010571"));
    assert!(fields.public_service.is_none());
    assert!(fields.slot_type.is_none());
    // Shared building struct is reused across families; remaining sections still visible.
    assert!(farm.is_mapped_section("FactoryBase"));
    assert!(!farm.is_mapped_section("SoundEmitter"));
    assert_eq!(
        farm.remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["SoundEmitter"]
    );
    assert_eq!(
        section_at(
            farm.section("SoundEmitter").unwrap(),
            &["ActiveSounds", "Item", "Sound"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("214800")
    );

    let field = AssetView::for_guid(&document, Some(&catalog), "201")
        .unwrap()
        .project();
    let fields = as_building(&field);
    assert_eq!(fields.associated_regions, vec!["Colony01"]);
    assert_eq!(fields.cycle_time, Some(30));
    assert_eq!(fields.costs.len(), 1);
    assert_eq!(fields.costs[0].amount, Some(5));
    assert!(fields.maintenance.is_empty());
    assert!(fields.needed_fertility.is_none());

    // ----- Factory family -----
    let factory = AssetView::for_guid(&document, Some(&catalog), "300")
        .unwrap()
        .project();
    let fields = as_building(&factory);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.build_mode_random_rotation, Some(180));
    assert_eq!(fields.terrain_type.as_deref(), Some("Land"));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.is_main_factory, Some(true));
    assert_eq!(fields.needed_fertility.as_deref(), Some("120017"));
    assert_eq!(fields.factory_inputs.len(), 2);
    assert_eq!(fields.factory_inputs[0].product.as_deref(), Some("1010219"));
    assert_eq!(fields.factory_inputs[0].amount, Some(1));
    assert_eq!(fields.factory_inputs[0].storage_amount, Some(4));
    assert_eq!(fields.factory_inputs[1].product.as_deref(), Some("1010222"));
    assert_eq!(fields.factory_inputs[1].storage_amount, Some(2));
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010223")
    );
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010115"));

    let slot = AssetView::for_guid(&document, Some(&catalog), "400")
        .unwrap()
        .project();
    let fields = as_building(&slot);
    assert_eq!(fields.slot_type.as_deref(), Some("Iron"));
    assert_eq!(fields.work_area.as_deref(), Some("1010543"));
    assert_eq!(fields.cycle_time, Some(15));
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010227")
    );

    let heavy = AssetView::for_guid(&document, Some(&catalog), "500")
        .unwrap()
        .project();
    let fields = as_building(&heavy);
    assert_eq!(fields.factory_inputs.len(), 2);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010223")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(120));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010117"));

    // ----- Item family -----
    let guildhouse = AssetView::for_guid(&document, Some(&catalog), "600")
        .unwrap()
        .project();
    let fields = as_item(&guildhouse);
    assert_eq!(fields.max_stack_size, Some(1));
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(fields.trade_price, Some(750_000));
    assert_eq!(fields.allocation.as_deref(), Some("Guildhouse"));
    assert_eq!(fields.item_set.as_deref(), Some("191117"));
    assert_eq!(fields.exclusive_group.as_deref(), Some("190000"));
    assert_eq!(fields.flotsam.as_deref(), Some("100554"));
    assert_eq!(fields.has_action, Some(true));
    assert_eq!(fields.effect_targets, vec!["1010296", "1010299"]);
    let action = &fields.action;
    assert_eq!(action.item_action.as_deref(), Some("Buff"));
    assert_eq!(action.action_target.as_deref(), Some("2001744"));
    assert_eq!(action.item_target.as_deref(), Some("TargetA"));
    assert_eq!(action.item_scope.as_deref(), Some("ScopeA"));
    assert_eq!(action.active_buff.as_deref(), Some("123"));
    assert_eq!(action.charges, Some(3));
    assert_eq!(action.action_duration, Some(30));
    assert_eq!(action.action_cooldown, Some(2000));
    assert_eq!(action.action_distance, Some(10));
    assert_eq!(action.action_description.as_deref(), Some("19180"));
    assert_eq!(action.is_destroyed_after_cooldown, Some(true));
    assert_eq!(action.can_end_item_action, Some(false));
    assert_eq!(action.stop_movement_on_interaction, Some(true));
    assert_eq!(action.repair_speed, Some(15.0));
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 1);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(50));
    assert_eq!(fields.expedition.item_difficulties.as_deref(), Some("Hard"));
    assert_eq!(fields.expedition.fluff_text.as_deref(), Some("12587"));
    assert_eq!(
        fields
            .upgrades
            .iter()
            .map(|upgrade| upgrade.name.as_str())
            .collect::<Vec<_>>(),
        vec!["FactoryUpgrade", "BuildingUpgrade", "CultureUpgrade"]
    );
    assert!(guildhouse.is_mapped_section("FactoryUpgrade"));
    let factory_upgrade = guildhouse.section("FactoryUpgrade").unwrap();
    assert_eq!(factory_upgrade.path.to_string(), "Values/FactoryUpgrade");
    assert_eq!(
        section_at(factory_upgrade, &["ProductivityUpgrade", "Value"])
            .unwrap()
            .value
            .as_deref(),
        Some("50")
    );
    assert_eq!(
        section_at(
            guildhouse.section("BuildingUpgrade").unwrap(),
            &["MaintenanceUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-75")
    );
    assert_eq!(
        section_at(
            guildhouse.section("CultureUpgrade").unwrap(),
            &["AttractivenessUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-50")
    );
    assert_eq!(
        guildhouse
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Locked"]
    );

    let townhall = AssetView::for_guid(&document, Some(&catalog), "601")
        .unwrap()
        .project();
    let fields = as_item(&townhall);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(123_000));
    assert_eq!(fields.effect_targets, vec!["190762"]);
    assert_eq!(
        fields
            .upgrades
            .iter()
            .map(|upgrade| upgrade.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ResidenceUpgrade"]
    );

    let culture = AssetView::for_guid(&document, Some(&catalog), "602")
        .unwrap()
        .project();
    let fields = as_item(&culture);
    assert_eq!(fields.item_set.as_deref(), Some("191117"));
    assert_eq!(fields.trade_price, Some(65_000));
    assert_eq!(fields.upgrades.len(), 1);
    assert_eq!(fields.upgrades[0].name, "CultureUpgrade");
    // Cost on an item is preserved as a remaining section, not dropped.
    assert!(culture.section("Cost").is_some());
    assert!(
        culture
            .remaining_sections()
            .iter()
            .any(|section| section.name == "Cost")
    );

    let harbor = AssetView::for_guid(&document, Some(&catalog), "603")
        .unwrap()
        .project();
    let fields = as_item(&harbor);
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.trade_price, Some(990_000));
    assert_eq!(fields.upgrades[0].name, "ShipyardUpgrade");
    assert_eq!(
        section_at(&fields.upgrades[0], &["ConstructionCostInPercent"])
            .unwrap()
            .value
            .as_deref(),
        Some("-35")
    );

    let quest = AssetView::for_guid(&document, Some(&catalog), "604")
        .unwrap()
        .project();
    let fields = as_item(&quest);
    assert_eq!(fields.flotsam.as_deref(), Some("100554"));
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.action.item_action, None);

    let vehicle = AssetView::for_guid(&document, Some(&catalog), "605")
        .unwrap()
        .project();
    let fields = as_item(&vehicle);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(87_500));
    assert_eq!(fields.upgrades[0].name, "VehicleUpgrade");
    assert_eq!(
        section_at(&fields.upgrades[0], &["ForwardSpeedUpgrade", "Value"])
            .unwrap()
            .value
            .as_deref(),
        Some("-5")
    );

    let fluff = AssetView::for_guid(&document, Some(&catalog), "606")
        .unwrap()
        .project();
    let fields = as_item(&fluff);
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.expedition.base_morale, Some(0));

    // ----- Ship family -----
    let trade_ship = AssetView::for_guid(&document, Some(&catalog), "700")
        .unwrap()
        .project();
    let fields = as_ship(&trade_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/trader/trader.cfg"]
    );
    assert_eq!(fields.mesh_placement.as_deref(), Some("Dynamic"));
    assert_eq!(fields.walking.forward_speed, Some(5.2));
    assert_eq!(fields.walking.acceleration, Some(0.5));
    assert_eq!(fields.walking.deceleration, Some(1.0));
    assert_eq!(fields.walking.turn_radius, Some(8.0));
    assert_eq!(fields.walking.turn_speed, Some(20.0));
    assert_eq!(fields.walking.turn_around_radius, Some(8.0));
    assert_eq!(fields.walking.turn_speed_in_place, Some(20.0));
    assert_eq!(fields.walking.reservation_length, Some(16.0));
    assert_eq!(fields.walking.reservation_width, Some(6.0));
    assert_eq!(fields.walking.leaning_max_angle, Some(-10.0));
    assert_eq!(fields.walking.wind_min_slowdown_factor, Some(1.0));
    assert_eq!(fields.walking.wind_max_speedup_factor, Some(1.0));
    assert_eq!(fields.walking.cargo_full_factor, Some(0.8));
    assert_eq!(fields.walking.path_planner_layer.as_deref(), Some("Water"));
    assert_eq!(fields.attackable.maximum_hit_points, Some(5000));
    assert_eq!(fields.attackable.self_heal_per_heal_tick, Some(5.0));
    assert_eq!(
        fields.attackable.self_heal_paused_time_if_attacked,
        Some(60_000)
    );
    assert_eq!(fields.attackable.hp_bar_offset, Some(4.5));
    assert_eq!(fields.attackable.alert_range, Some(150.0));
    assert_eq!(fields.attackable.armor_type.as_deref(), Some("Light"));
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, Some(3));
    assert_eq!(fields.item_container.slot_count, Some(6));
    assert_eq!(
        fields.item_container.socket_allocation,
        vec!["Ship", "SteamShip", "Tradeship"]
    );
    assert_eq!(fields.item_container.stack_limit, Some(100));
    assert_eq!(
        fields.item_container.fixed_slot_content.as_deref(),
        Some("0")
    );
    assert_eq!(fields.ship_maintenance, Some(100));
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010218"));
    assert_eq!(fields.costs[0].amount, Some(20));
    assert_eq!(fields.influence_cost_type.as_deref(), Some("TradeShip"));
    assert_eq!(fields.influence_cost_points, Some(12));
    assert_eq!(fields.expedition.base_morale, Some(70));
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert!(trade_ship.is_mapped_section("Walking"));
    assert!(!trade_ship.is_mapped_section("Stance"));
    assert_eq!(
        trade_ship
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Stance"]
    );
    assert_eq!(
        trade_ship.section("Stance").unwrap().value.as_deref(),
        Some("")
    );
    let json = serde_json::to_string(&trade_ship).unwrap();
    assert_eq!(
        serde_json::from_str::<AssetProjection>(&json).unwrap(),
        trade_ship
    );

    let war_ship = AssetView::for_guid(&document, Some(&catalog), "800")
        .unwrap()
        .project();
    let fields = as_ship(&war_ship);
    let attacker = fields.attacker.as_ref().expect("warship attacker");
    assert_eq!(attacker.attack_range, Some(55.0));
    assert_eq!(attacker.line_of_sight_range, Some(100.0));
    assert_eq!(attacker.reload_time, Some(50.0));
    assert_eq!(attacker.projectile_asset.as_deref(), Some("102032"));
    assert_eq!(attacker.projectile_count, Some(14));
    assert_eq!(attacker.base_damage, Some(140.0));
    assert_eq!(attacker.accuracy_base, Some(3.0));
    assert_eq!(attacker.accuracy_increase_over_distance, Some(90.0));
    assert_eq!(attacker.accuracy_speed_decay, Some(20.0));
    assert_eq!(attacker.target_angle_variation, Some(50.0));
    assert_eq!(attacker.full_volley_time_min, Some(0.4));
    assert_eq!(attacker.full_volley_time_max, Some(1.2));
    assert_eq!(fields.attackable.maximum_hit_points, Some(2000));
    assert_eq!(fields.attackable.self_heal_per_heal_tick, Some(1.389));
    assert_eq!(fields.item_container.socket_count, Some(2));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.item_container.socket_allocation.is_empty());
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert!(!war_ship.is_mapped_section("Stance"));

    let world_ship = AssetView::for_guid(&document, Some(&catalog), "900")
        .unwrap()
        .project();
    let fields = as_ship(&world_ship);
    assert_eq!(fields.object_type.as_deref(), Some("NotSerialized"));
    assert_eq!(fields.walking.forward_speed, None);
    assert_eq!(fields.attackable.maximum_hit_points, None);
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, None);
    assert_eq!(fields.ship_maintenance, None);
    assert!(fields.costs.is_empty());
    assert!(!fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert_eq!(
        world_ship
            .remaining_sections()
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        vec!["WorldMapSound"]
    );

    let event_ship = AssetView::for_guid(&document, Some(&catalog), "1000")
        .unwrap()
        .project();
    let fields = as_ship(&event_ship);
    assert_eq!(fields.item_container.socket_count, Some(1));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.trade_route_vehicle);
    assert!(fields.event_trader);
    assert!(fields.model_filenames.is_empty());
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010196"));

    // ----- PublicServiceBuilding -----
    let public = AssetView::for_guid(&document, Some(&catalog), "1100")
        .unwrap()
        .project();
    let fields = as_building(&public);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.build_mode_random_rotation, Some(90));
    let service = fields
        .public_service
        .as_ref()
        .expect("public service block");
    assert_eq!(service.full_satisfaction_distance, Some(35));
    assert_eq!(service.no_satisfaction_distance, Some(70));
    assert_eq!(service.outputs, vec!["1010355"]);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(350));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(175));
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(50_000));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/public/club.cfg"]
    );
}

// ---------------------------------------------------------------------------
// Synthetic: validation diagnostics and structured read errors
// ---------------------------------------------------------------------------

const DIAGNOSTIC_XML: &str = r#"<Assets>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>10</GUID><Name>Valid Product</Name></Standard><Product><BasePrice>5</BasePrice><CivLevel>1</CivLevel></Product></Values>
  </Asset>
  <Asset>
    <Values><Standard><Name>No Guid Or Template</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template></Template>
    <Values><Standard><GUID></GUID><Name>   </Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>12x</GUID><Name>Bad Guid</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>MysteryTemplate</Template>
    <Values><Standard><GUID>20</GUID><Name>Mystery Asset</Name></Standard><Custom><Thing>1</Thing></Custom></Values>
  </Asset>
  <Asset>
    <BaseAssetGUID>999</BaseAssetGUID>
    <Values><Standard><GUID>30</GUID><Name>Orphan Asset</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard><GUID>40</GUID><Name>Bad Numbers</Name></Standard>
      <Product><BasePrice>abc</BasePrice><CivLevel>2</CivLevel></Product>
      <ExpeditionAttribute><BaseMorale>many</BaseMorale></ExpeditionAttribute>
      <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>5</Amount></Item><Item><Ingredient>1010196</Ingredient><Amount>oops</Amount></Item></Costs></Cost>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>50</GUID><Name>Duplicate A</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>50</GUID><Name>Duplicate B</Name></Standard></Values>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>60</GUID><Name>Wrong Region Farm</Name></Standard>
      <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>61</GUID><Name>Right Region Farm</Name></Standard>
      <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>FarmBuilding</Template>
    <Values>
      <Standard><GUID>62</GUID><Name>Regionless Farm</Name></Standard>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>FactoryBuilding7</Template>
    <Values>
      <Standard><GUID>63</GUID><Name>Arctic Factory</Name></Standard>
      <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010017</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>PublicServiceBuilding</Template>
    <Values>
      <Standard><GUID>64</GUID><Name>Public Colony</Name></Standard>
      <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>
      <Maintenance><Maintenances><Item><Product>1010115</Product><Amount>20</Amount></Item></Maintenances></Maintenance>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values><Standard><GUID>70</GUID><Name>Empty Numeric</Name></Standard><Product><BasePrice /></Product></Values>
  </Asset>
  <Asset />
</Assets>"#;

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

// ---------------------------------------------------------------------------
// Real retail sample helpers
// ---------------------------------------------------------------------------

struct Retail {
    document: Document,
    catalog: AssetCatalog,
}

static RETAIL: OnceLock<Option<Retail>> = OnceLock::new();

fn retail_assets_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/retail-sample2/data/config/export/main/asset/assets.xml")
}

fn retail() -> Option<&'static Retail> {
    RETAIL
        .get_or_init(|| {
            let path = retail_assets_path();
            if !path.is_file() {
                eprintln!(
                    "skipping real retail asset tests: {} is absent",
                    path.display()
                );
                return None;
            }
            let bytes = fs::read(&path).expect("read retail assets.xml");
            let document = Document::parse_bytes(&bytes).expect("parse retail assets.xml");
            let catalog = build_catalog_from_document(&document);
            Some(Retail { document, catalog })
        })
        .as_ref()
}

fn retail_view<'a>(retail: &'a Retail, guid: &str) -> AssetView<'a> {
    AssetView::for_guid(&retail.document, Some(&retail.catalog), guid)
        .unwrap_or_else(|error| panic!("retail GUID {guid}: {error}"))
}

fn retail_projection(retail: &Retail, guid: &str) -> AssetProjection {
    retail_view(retail, guid).project()
}

// ---------------------------------------------------------------------------
// Real retail: family classification and field reads
// ---------------------------------------------------------------------------

#[test]
fn real_retail_family_projections_and_fields() {
    let Some(retail) = retail() else {
        return;
    };
    let catalog = &retail.catalog;

    // Every supported template is present and classifies into its family; the
    // projection agrees with the catalog's effective template.
    for (template, family) in [
        ("Product", AssetFamily::Product),
        ("FarmBuilding", AssetFamily::Farm),
        ("Farmfield", AssetFamily::Farm),
        ("FactoryBuilding7", AssetFamily::Factory),
        ("SlotFactoryBuilding7", AssetFamily::Factory),
        ("HeavyFactoryBuilding", AssetFamily::Factory),
        ("GuildhouseItem", AssetFamily::Item),
        ("TownhallItem", AssetFamily::Item),
        ("CultureItem", AssetFamily::Item),
        ("HarborOfficeItem", AssetFamily::Item),
        ("QuestItem", AssetFamily::Item),
        ("VehicleItem", AssetFamily::Item),
        ("FluffItem", AssetFamily::Item),
        ("TradeShip", AssetFamily::Ship),
        ("WarShip", AssetFamily::Ship),
        ("WorldMapShip", AssetFamily::Ship),
        ("EventTradeShip", AssetFamily::Ship),
        ("PublicServiceBuilding", AssetFamily::PublicBuilding),
    ] {
        let record = catalog
            .by_template(template)
            .next()
            .unwrap_or_else(|| panic!("retail template {template} missing from catalog"));
        let view = retail_view(retail, &record.guid);
        assert_eq!(view.declared_template(), template);
        assert_eq!(view.effective_template(), template);
        assert_eq!(view.family(), family, "template {template}");
        assert!(!view.inherited());
        let projection = view.project();
        assert_eq!(projection.family, family, "template {template}");
        assert_eq!(projection.effective_template, template);
        assert!(!projection.inherited);
        assert_eq!(projection.standard.guid, record.guid);
        assert_eq!(projection.declared_template, template);
        assert!(projection.section("Standard").is_some());
        assert!(!projection.sections.is_empty());
    }

    // ----- Product: 1010196 timber -----
    let timber = retail_projection(retail, "1010196");
    assert_eq!(timber.family, AssetFamily::Product);
    assert_eq!(timber.declared_template, "Product");
    assert_eq!(timber.effective_template, "Product");
    assert!(!timber.inherited);
    assert_eq!(timber.standard.guid, "1010196");
    assert_eq!(timber.standard.name, "timber");
    assert_eq!(
        timber.standard.icon_filename.as_deref(),
        Some("data/ui/2kimages/main/3dicons/icon_wooden_planks.png")
    );
    assert_eq!(timber.standard.info_description.as_deref(), Some("11742"));
    assert_eq!(timber.standard.id.as_deref(), Some("ProductTimber"));
    let fields = as_product(&timber);
    assert_eq!(fields.base_price, Some(5));
    assert_eq!(fields.product_category.as_deref(), Some("11707"));
    assert_eq!(fields.civ_level, Some(1));
    assert_eq!(fields.associated_regions, vec!["Moderate", "Colony01"]);
    assert_eq!(fields.storage_level.as_deref(), Some("Building"));
    assert!(fields.path_layers.is_empty());
    assert!(fields.production_regions.is_empty());
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 1);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(20));
    assert!(timber.is_mapped_section("Product"));
    assert!(timber.is_mapped_section("ExpeditionAttribute"));
    // Text is intentionally left generic; Locked is generic as well.
    assert!(timber.remaining_sections().iter().any(|s| s.name == "Text"));
    assert!(
        timber
            .remaining_sections()
            .iter()
            .any(|s| s.name == "Locked")
    );
    assert!(timber.section("Text").is_some());

    // Money is a Product without price/category; fields must stay optional.
    let money = retail_projection(retail, "1010017");
    let fields = as_product(&money);
    assert_eq!(money.standard.name, "Money");
    assert_eq!(fields.base_price, None);
    assert_eq!(fields.civ_level, None);
    assert_eq!(fields.associated_regions, Vec::<String>::new());

    // ----- FarmBuilding: 1010262 Grain Farm -----
    let grain = retail_projection(retail, "1010262");
    assert_eq!(grain.family, AssetFamily::Farm);
    assert_eq!(grain.standard.name, "agriculture_01 (Grain Farm)");
    let fields = as_building(&grain);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.costs.len(), 6);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(500));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010196"));
    assert_eq!(fields.costs[1].amount, Some(4));
    assert_eq!(fields.costs[2].ingredient.as_deref(), Some("1010205"));
    assert_eq!(fields.costs[2].amount, None);
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(20));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(10));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010052"));
    assert_eq!(fields.maintenance[1].amount, Some(20));
    assert_eq!(fields.maintenance[1].inactive_amount, None);
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010192")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.factory_outputs[0].storage_amount, Some(2));
    assert_eq!(fields.cycle_time, Some(60));
    assert_eq!(fields.needed_fertility.as_deref(), Some("1010571"));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/production/agriculture_01/agriculture_01.cfg"]
    );
    assert!(fields.factory_inputs.is_empty());
    assert!(fields.public_service.is_none());

    // ----- FactoryBuilding7: 1010310 Niter Coast Building -----
    let niter = retail_projection(retail, "1010310");
    assert_eq!(niter.family, AssetFamily::Factory);
    let fields = as_building(&niter);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.terrain_type.as_deref(), Some("Coast"));
    assert_eq!(fields.build_mode_random_rotation, None);
    assert_eq!(fields.costs.len(), 6);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(12_500));
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(500));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(250));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010115"));
    assert_eq!(fields.maintenance[1].amount, Some(25));
    assert_eq!(fields.factory_outputs.len(), 1);
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010232")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.factory_outputs[0].storage_amount, Some(1));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.needed_fertility.as_deref(), Some("120017"));

    // ----- SlotFactoryBuilding7: 1010305 Iron Mine -----
    let mine = retail_projection(retail, "1010305");
    assert_eq!(mine.family, AssetFamily::Factory);
    assert_eq!(mine.standard.name, "mining_02 (Iron Mine)");
    let fields = as_building(&mine);
    assert_eq!(fields.slot_type.as_deref(), Some("Iron"));
    assert_eq!(fields.work_area.as_deref(), Some("1010543"));
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.cycle_time, Some(15));
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010227")
    );
    assert_eq!(fields.maintenance.len(), 2);

    // ----- HeavyFactoryBuilding: 1010301 Advanced Weapons -----
    let heavy = retail_projection(retail, "1010301");
    assert_eq!(heavy.family, AssetFamily::Factory);
    assert_eq!(
        heavy.standard.name,
        "heavy_06 (Advanced Weapons Heavy Industry)"
    );
    let fields = as_building(&heavy);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    assert_eq!(fields.factory_inputs.len(), 2);
    assert_eq!(fields.factory_inputs[0].product.as_deref(), Some("1010219"));
    assert_eq!(fields.factory_inputs[0].amount, Some(1));
    assert_eq!(fields.factory_inputs[0].storage_amount, Some(4));
    assert_eq!(fields.factory_inputs[1].product.as_deref(), Some("1010222"));
    assert_eq!(fields.factory_inputs[1].storage_amount, Some(2));
    assert_eq!(
        fields.factory_outputs[0].product.as_deref(),
        Some("1010223")
    );
    assert_eq!(fields.factory_outputs[0].amount, Some(1));
    assert_eq!(fields.cycle_time, Some(120));
    assert_eq!(fields.maintenance.len(), 2);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(2200));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(1100));
    assert_eq!(fields.maintenance[1].product.as_deref(), Some("1010117"));
    assert_eq!(fields.maintenance[1].amount, Some(250));
    assert!(fields.slot_type.is_none());

    // ----- Items -----
    let guildhouse = retail_projection(retail, "190705");
    assert_eq!(guildhouse.family, AssetFamily::Item);
    assert_eq!(guildhouse.standard.name, "Henri Zanchi, Man of Steel");
    let fields = as_item(&guildhouse);
    assert_eq!(fields.max_stack_size, Some(1));
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(fields.trade_price, Some(750_000));
    assert_eq!(fields.effect_targets, vec!["1010296", "1010299", "1010301"]);
    assert_eq!(fields.expedition.base_morale, Some(0));
    assert_eq!(fields.expedition.attributes.len(), 4);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("PerkMale")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(1));
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Crafting")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(50));
    assert_eq!(fields.expedition.item_difficulties.as_deref(), Some("Hard"));
    assert_eq!(fields.expedition.fluff_text.as_deref(), Some("12587"));
    for upgrade in [
        "FactoryUpgrade",
        "CultureUpgrade",
        "BuildingUpgrade",
        "ModuleOwnerUpgrade",
        "IncidentInfluencerUpgrade",
        "IncidentInfectableUpgrade",
        "ResidenceUpgrade",
        "PopulationUpgrade",
        "ElectricUpgrade",
        "ItemGeneratorUpgrade",
    ] {
        assert!(
            fields
                .upgrades
                .iter()
                .any(|section| section.name == upgrade),
            "missing upgrade {upgrade}"
        );
        assert!(guildhouse.is_mapped_section(upgrade));
    }
    assert_eq!(
        section_at(
            guildhouse.section("FactoryUpgrade").unwrap(),
            &["ProductivityUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("50")
    );
    assert_eq!(
        section_at(
            guildhouse.section("CultureUpgrade").unwrap(),
            &["AttractivenessUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-50")
    );
    assert_eq!(
        section_at(
            guildhouse.section("BuildingUpgrade").unwrap(),
            &["MaintenanceUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-75")
    );

    let townhall = retail_projection(retail, "190677");
    assert_eq!(townhall.family, AssetFamily::Item);
    assert_eq!(townhall.standard.name, "Lecturer");
    let fields = as_item(&townhall);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(123_000));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(fields.max_stack_size, Some(1));
    assert_eq!(fields.effect_targets, vec!["190762"]);
    assert!(
        fields
            .upgrades
            .iter()
            .any(|section| section.name == "ResidenceUpgrade")
    );
    assert_eq!(
        section_at(
            townhall.section("ResidenceUpgrade").unwrap(),
            &["WorkforceModifierInPercent"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("15")
    );

    let culture = retail_projection(retail, "190449");
    assert_eq!(culture.family, AssetFamily::Item);
    assert_eq!(culture.standard.name, "common dolphin");
    let fields = as_item(&culture);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(65_000));
    assert_eq!(fields.item_set.as_deref(), Some("191117"));
    assert_eq!(fields.expedition.attributes.len(), 2);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[0].amount, Some(15));
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Faith")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(5));
    assert_eq!(
        section_at(
            culture.section("CultureUpgrade").unwrap(),
            &["AttractivenessUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("30")
    );

    let harbor = retail_projection(retail, "190698");
    assert_eq!(harbor.family, AssetFamily::Item);
    assert_eq!(harbor.standard.name, "Rohit Bhargava, the Naval Architect");
    let fields = as_item(&harbor);
    assert_eq!(fields.rarity.as_deref(), Some("Legendary"));
    assert_eq!(fields.trade_price, Some(990_000));
    assert_eq!(fields.item_type.as_deref(), Some("Specialist"));
    assert_eq!(
        section_at(
            harbor.section("ShipyardUpgrade").unwrap(),
            &["ConstructionCostInPercent"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-35")
    );
    assert_eq!(
        section_at(
            harbor.section("BuildingUpgrade").unwrap(),
            &["WorkforceAmountUpgrade", "Value"]
        )
        .unwrap()
        .value
        .as_deref(),
        Some("-50")
    );

    let quest = retail_projection(retail, "100712");
    assert_eq!(quest.family, AssetFamily::Item);
    assert_eq!(quest.standard.name, "CQO_Prisoner_Item");
    let fields = as_item(&quest);
    assert_eq!(fields.flotsam.as_deref(), Some("100554"));
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.action.item_action, None);

    let vehicle = retail_projection(retail, "191849");
    assert_eq!(vehicle.family, AssetFamily::Item);
    assert_eq!(vehicle.standard.name, "Steel Plating");
    let fields = as_item(&vehicle);
    assert_eq!(fields.rarity.as_deref(), Some("Rare"));
    assert_eq!(fields.trade_price, Some(87_500));
    assert_eq!(fields.upgrades[0].name, "VehicleUpgrade");
    assert_eq!(
        section_at(&fields.upgrades[0], &["ForwardSpeedUpgrade", "Value"])
            .unwrap()
            .value
            .as_deref(),
        Some("-5")
    );

    let fluff = retail_projection(retail, "192214");
    assert_eq!(fluff.family, AssetFamily::Item);
    assert_eq!(
        fluff.standard.name,
        "Blueprints for an enormous cruiser liner"
    );
    let fields = as_item(&fluff);
    assert_eq!(fields.rarity, None);
    assert_eq!(fields.trade_price, None);
    assert!(fields.effect_targets.is_empty());
    assert!(fields.upgrades.is_empty());
    assert_eq!(fields.expedition.base_morale, Some(0));

    // ----- Ships -----
    let trade_ship = retail_projection(retail, "102455");
    assert_eq!(trade_ship.family, AssetFamily::Ship);
    assert_eq!(trade_ship.standard.name, "Anno Union Ship - For Sale");
    let fields = as_ship(&trade_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/anno_union_ship/anno_union_ship.cfg"]
    );
    assert_eq!(fields.walking.forward_speed, Some(5.2));
    assert_eq!(fields.attackable.maximum_hit_points, Some(5000));
    assert_eq!(fields.attackable.self_heal_per_heal_tick, Some(5.0));
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, Some(3));
    assert_eq!(fields.item_container.slot_count, Some(6));
    assert_eq!(
        fields.item_container.socket_allocation,
        vec!["Ship", "SteamShip", "Tradeship"]
    );
    assert_eq!(fields.ship_maintenance, Some(100));
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010218"));
    assert_eq!(fields.costs[0].amount, Some(20));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010224"));
    assert_eq!(fields.costs[1].amount, Some(20));
    assert_eq!(fields.influence_cost_type.as_deref(), Some("TradeShip"));
    assert_eq!(fields.influence_cost_points, Some(12));
    assert_eq!(fields.expedition.base_morale, Some(70));
    assert_eq!(fields.expedition.attributes.len(), 4);
    assert_eq!(
        fields.expedition.attributes[0].attribute.as_deref(),
        Some("Might")
    );
    assert_eq!(fields.expedition.attributes[0].amount, None);
    assert_eq!(
        fields.expedition.attributes[1].attribute.as_deref(),
        Some("Navigation")
    );
    assert_eq!(fields.expedition.attributes[1].amount, Some(20));
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);
    assert!(trade_ship.is_mapped_section("Walking"));
    assert!(
        trade_ship
            .remaining_sections()
            .iter()
            .any(|s| s.name == "SoundEmitter")
    );

    let war_ship = retail_projection(retail, "100439");
    assert_eq!(war_ship.family, AssetFamily::Ship);
    assert_eq!(war_ship.standard.name, "Frigate (Military)");
    let fields = as_ship(&war_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/frigate/frigate.cfg"]
    );
    assert_eq!(fields.walking.forward_speed, Some(5.2));
    assert_eq!(fields.attackable.maximum_hit_points, Some(2000));
    let attacker = fields.attacker.as_ref().expect("Frigate attacker stats");
    assert_eq!(attacker.attack_range, Some(55.0));
    assert_eq!(attacker.line_of_sight_range, Some(100.0));
    assert_eq!(attacker.reload_time, Some(50.0));
    assert_eq!(attacker.projectile_asset.as_deref(), Some("102032"));
    assert_eq!(attacker.projectile_count, Some(14));
    assert_eq!(attacker.base_damage, Some(140.0));
    assert_eq!(attacker.accuracy_base, Some(3.0));
    assert_eq!(attacker.accuracy_increase_over_distance, Some(90.0));
    assert_eq!(attacker.accuracy_speed_decay, Some(20.0));
    assert_eq!(attacker.target_angle_variation, Some(50.0));
    assert_eq!(attacker.full_volley_time_min, Some(0.4));
    assert_eq!(fields.item_container.socket_count, Some(2));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.item_container.socket_allocation.is_empty());
    assert_eq!(fields.ship_maintenance, Some(100));
    assert!(fields.trade_route_vehicle);
    assert!(!fields.event_trader);

    let world_ship = retail_projection(retail, "101211");
    assert_eq!(world_ship.family, AssetFamily::Ship);
    assert_eq!(world_ship.standard.name, "WorldMapSessionAsset");
    let fields = as_ship(&world_ship);
    assert_eq!(fields.object_type.as_deref(), Some("NotSerialized"));
    assert_eq!(fields.walking.forward_speed, None);
    assert_eq!(fields.attackable.maximum_hit_points, None);
    assert!(fields.attacker.is_none());
    assert_eq!(fields.item_container.socket_count, None);
    assert_eq!(fields.ship_maintenance, None);
    assert!(fields.costs.is_empty());
    assert!(!fields.trade_route_vehicle);
    assert!(!fields.event_trader);

    let event_ship = retail_projection(retail, "100828");
    assert_eq!(event_ship.family, AssetFamily::Ship);
    assert_eq!(event_ship.standard.name, "CQO_Schooner (EventTrader)");
    let fields = as_ship(&event_ship);
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/vehicle/schooner/schooner.cfg"]
    );
    assert_eq!(fields.item_container.socket_count, Some(1));
    assert_eq!(fields.item_container.slot_count, Some(3));
    assert!(fields.trade_route_vehicle);
    assert!(fields.event_trader);
    assert_eq!(fields.costs.len(), 2);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010196"));
    assert_eq!(fields.costs[0].amount, Some(20));
    assert_eq!(fields.costs[1].ingredient.as_deref(), Some("1010210"));
    assert_eq!(fields.costs[1].amount, Some(15));
    assert_eq!(fields.ship_maintenance, None);

    // ----- PublicServiceBuilding: 1010364 Club House -----
    let public = retail_projection(retail, "1010364");
    assert_eq!(public.family, AssetFamily::PublicBuilding);
    assert_eq!(public.standard.name, "service_09 (Club House)");
    let fields = as_building(&public);
    assert_eq!(fields.associated_regions, vec!["Moderate"]);
    let service = fields
        .public_service
        .as_ref()
        .expect("Club House public service");
    assert_eq!(service.full_satisfaction_distance, Some(35));
    assert_eq!(service.no_satisfaction_distance, Some(70));
    assert_eq!(service.outputs, vec!["1010355"]);
    assert_eq!(fields.maintenance.len(), 1);
    assert_eq!(fields.maintenance[0].product.as_deref(), Some("1010017"));
    assert_eq!(fields.maintenance[0].amount, Some(350));
    assert_eq!(fields.maintenance[0].inactive_amount, Some(175));
    assert_eq!(fields.costs.len(), 6);
    assert_eq!(fields.costs[0].ingredient.as_deref(), Some("1010017"));
    assert_eq!(fields.costs[0].amount, Some(50_000));
    assert_eq!(
        fields.model_filenames,
        vec!["data/graphics/buildings/public/service_09/service_09.cfg"]
    );

    // ----- Inherited assets: resolved via catalog, classified by effective template -----
    let cattle = retail_projection(retail, "101269");
    assert_eq!(cattle.declared_template, "");
    assert_eq!(cattle.base_asset_guid.as_deref(), Some("1010263"));
    assert_eq!(cattle.effective_template, "FarmBuilding");
    assert_eq!(cattle.family, AssetFamily::Farm);
    assert!(cattle.inherited);
    assert_eq!(
        cattle.standard.name,
        "agriculture_colony01_09 (Cattle Farm)"
    );
    let fields = as_building(&cattle);
    assert_eq!(fields.associated_regions, vec!["Colony01"]);
    assert!(
        fields
            .model_filenames
            .iter()
            .any(|filename| filename.contains("agriculture_colony01_09")),
        "inherited farm model: {:?}",
        fields.model_filenames
    );
    // Inherited cost entries may be placeholders with no Ingredient but an
    // InheritedIndex; the typed list keeps them instead of treating them as corrupt.
    assert!(!fields.costs.is_empty());
    assert!(
        fields
            .costs
            .iter()
            .any(|cost| cost.inherited_index.is_some()),
        "expected inheriting cost placeholders, got {:?}",
        fields.costs
    );

    let niter_colony = retail_projection(retail, "101303");
    assert_eq!(niter_colony.declared_template, "");
    assert_eq!(niter_colony.base_asset_guid.as_deref(), Some("1010310"));
    assert_eq!(niter_colony.effective_template, "FactoryBuilding7");
    assert_eq!(niter_colony.family, AssetFamily::Factory);
    assert!(niter_colony.inherited);
    assert_eq!(
        as_building(&niter_colony).associated_regions,
        vec!["Colony01"]
    );

    let pirate = retail_projection(retail, "102430");
    assert_eq!(pirate.declared_template, "");
    assert_eq!(pirate.base_asset_guid.as_deref(), Some("100439"));
    assert_eq!(pirate.effective_template, "WarShip");
    assert_eq!(pirate.family, AssetFamily::Ship);
    assert!(pirate.inherited);
    assert_eq!(pirate.standard.name, "Pirate Frigate");
    let fields = as_ship(&pirate);
    assert!(
        fields
            .model_filenames
            .iter()
            .any(|filename| filename.contains("pirate_frigate.cfg")),
        "model: {:?}",
        fields.model_filenames
    );
    assert_eq!(fields.walking.cargo_full_factor, Some(1.0));
    // Empty inherited sections stay empty rather than fabricating values: the
    // inherited `<Attacker />` marker is present, but it carries no stats.
    assert_eq!(fields.attackable.maximum_hit_points, None);
    let attacker = fields
        .attacker
        .as_ref()
        .expect("inherited empty Attacker section");
    assert_eq!(attacker.attack_range, None);
    assert_eq!(attacker.base_damage, None);
    assert_eq!(attacker.projectile_count, None);
    assert_eq!(fields.ship_maintenance, None);

    let chapel = retail_projection(retail, "101258");
    assert_eq!(chapel.declared_template, "");
    assert_eq!(chapel.base_asset_guid.as_deref(), Some("1010359"));
    assert_eq!(chapel.effective_template, "PublicServiceBuilding");
    assert_eq!(chapel.family, AssetFamily::PublicBuilding);
    assert!(chapel.inherited);
    assert_eq!(as_building(&chapel).associated_regions, vec!["Colony01"]);
}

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
