use super::*;

// ---------------------------------------------------------------------------
// SAVEPRODUCT warehouse list ModOps + original export parity (56135–56175)
// ---------------------------------------------------------------------------

fn original_beweis_getreide_assets() -> Option<PathBuf> {
    let path = workspace_root()?
        .join("_research/original-run/restart/state/mod_beweis_getreide_aw")
        .join("_beweis_getreide_aw/data/config/export/main/asset/assets.xml");
    path.is_file().then_some(path)
}

fn product_list_op_tuples(xml: &str) -> Vec<(String, String, String, Option<String>)> {
    let wrapped = format!("<ModOps>{xml}</ModOps>");
    let document = parse_text(&wrapped);
    modops_of(&document)
        .into_iter()
        .map(|op| {
            (
                document.attr(op, "Type").unwrap_or_default().into_owned(),
                document.attr(op, "GUID").unwrap_or_default().into_owned(),
                document.attr(op, "Path").unwrap_or_default().into_owned(),
                path_text_of(&document, op, &["Item", "Product"]),
            )
        })
        .collect()
}

/// Every ModOp emitted by `product_list_modops` matches the original
/// `_beweis_getreide_aw` export (the warehouse `ProductList` triple per list row
/// + the fixed `120055` `ProductStorageList` triple).
#[test]
fn product_list_modops_matches_original_beweis_getreide_export() {
    let Some(sample_path) = original_beweis_getreide_assets() else {
        eprintln!("skipping: original _beweis_getreide_aw export sample not found");
        return;
    };
    let sample = parse_file(&sample_path);
    let ops = modops_of(&sample);
    let first = ops[0];
    let list_value = path_text_of(&sample, first, &["Asset", "ModTool", "ModToolProductList"])
        .expect("ModToolProductList in original export");
    let parts: Vec<&str> = list_value.split(';').collect();
    let mut rows: Vec<(String, String)> = Vec::new();
    for pair in parts.chunks(2) {
        let Some(list) = pair
            .first()
            .map(|value| value.trim())
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let position = pair.get(1).map(|value| value.trim()).unwrap_or("");
        rows.push((list.to_owned(), position.to_owned()));
    }
    assert_eq!(
        rows.iter()
            .map(|(list, _)| list.as_str())
            .collect::<Vec<_>>(),
        vec!["502037", "501959", "502004", "502023", "502233", "502018"]
    );

    let guid = path_text_of(&sample, first, &["Asset", "Values", "Standard", "GUID"])
        .expect("GUID in original export");
    assert_eq!(guid, "1400000000");
    assert_eq!(PRODUCT_STORAGE_LIST_GUID, "120055");

    let original_ops: Vec<_> = ops
        .iter()
        .filter(|&&op| {
            let guid_attr = sample.attr(op, "GUID").unwrap_or_default();
            let path = sample.attr(op, "Path").unwrap_or_default();
            guid_attr == "120055" || path.starts_with("/Values/ProductList/List")
        })
        .map(|&op| {
            (
                sample.attr(op, "Type").unwrap_or_default().into_owned(),
                sample.attr(op, "GUID").unwrap_or_default().into_owned(),
                sample.attr(op, "Path").unwrap_or_default().into_owned(),
                path_text_of(&sample, op, &["Item", "Product"]),
            )
        })
        .collect();
    let generated = product_list_modops(&guid, &rows);
    let generated_tuples = product_list_op_tuples(&generated);
    assert_eq!(generated_tuples.len(), 21, "6 lists x 3 + 3 for 120055");
    assert_eq!(generated_tuples, original_ops);
    // Valid ModOps XML with the exact 2-space indentation of the source writer.
    assert!(generated.starts_with(
        "  <ModOp Type=\"add\" GUID=\"502037\" Path=\"/Values/ProductList/List\">\n    <Item>\n      <Product>1400000000</Product>\n    </Item>\n  </ModOp>\n"
    ));
    assert!(generated.contains(
        "  <ModOp Type=\"remove\" GUID=\"502037\" Path=\"/Values/ProductList/List/Item[Product=1400000000]\" />\n"
    ));
    assert!(generated.ends_with(
        "  <ModOp Type=\"add\" GUID=\"120055\" Path=\"/Values/ProductStorageList/ProductList\">\n    <Item>\n      <Product>1400000000</Product>\n    </Item>\n  </ModOp>\n"
    ));
}

#[test]
fn product_list_modops_position_uses_addprevsibling_and_empty_guid_is_empty() {
    assert_eq!(
        product_list_modops("", &[("501959".to_owned(), String::new())]),
        ""
    );
    let generated =
        product_list_modops("1400000000", &[("501959".to_owned(), "502037".to_owned())]);
    let tuples = product_list_op_tuples(&generated);
    assert_eq!(
        tuples,
        vec![
            (
                "add".to_owned(),
                "501959".to_owned(),
                "/Values/ProductList/List".to_owned(),
                Some("1400000000".to_owned()),
            ),
            (
                "remove".to_owned(),
                "501959".to_owned(),
                "/Values/ProductList/List/Item[Product=1400000000]".to_owned(),
                None,
            ),
            (
                "addPrevSibling".to_owned(),
                "501959".to_owned(),
                "/Values/ProductList/List/Item[Product='502037']".to_owned(),
                Some("1400000000".to_owned()),
            ),
            (
                "add".to_owned(),
                "120055".to_owned(),
                "/Values/ProductStorageList/ProductList".to_owned(),
                Some("1400000000".to_owned()),
            ),
            (
                "remove".to_owned(),
                "120055".to_owned(),
                "/Values/ProductStorageList/ProductList/Item[Product=1400000000]".to_owned(),
                None,
            ),
            (
                "add".to_owned(),
                "120055".to_owned(),
                "/Values/ProductStorageList/ProductList".to_owned(),
                Some("1400000000".to_owned()),
            ),
        ]
    );
}

#[test]
fn product_icon_filename_matches_saveproduct_clean_name() {
    assert_eq!(
        product_icon_filename("Beweis Getreide"),
        "data/modgraphics/icons/icon_beweis_getreide.png"
    );
    // CLEANSTRING: umlauts transliterated, spaces -> `_`, lower-case (56050–56056).
    assert_eq!(
        product_icon_filename("Äpfel & Öl"),
        "data/modgraphics/icons/icon_aepfel___oel.png"
    );
}
