use super::*;

// ---------------------------------------------------------------------------
// Synthetic: editing, byte preservation, reparse
// ---------------------------------------------------------------------------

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
