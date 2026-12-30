use super::*;

// ---------------------------------------------------------------------------
// GET2VAL / names / ASSETTYPE / ISASSETVALID
// ---------------------------------------------------------------------------

#[test]
fn model_dimensions_defaults_and_validation() {
    assert_eq!(
        ModelDimensions::default(),
        ModelDimensions {
            width: 3.0,
            height: 3.0
        }
    );
    assert!(ModelDimensions::new(0.0, 3.0).is_err());
    assert!(ModelDimensions::new(3.0, f64::INFINITY).is_err());
}

#[test]
fn region_and_name_derivation_matches_createmod() {
    assert_eq!(region_string(true, false, true, false), "Moderate;Arctic");
    assert_eq!(region_string(false, false, false, false), "");
    assert_eq!(
        region_string(true, true, true, true),
        "Moderate;Colony01;Arctic;Africa"
    );
    assert_eq!(
        region_suffix("Moderate;Colony01;Arctic;Africa"),
        "_aw_nw_ar_en"
    );
    assert_eq!(region_suffix(""), "");
    assert_eq!(sorter_prefix(true), "_");
    assert_eq!(sorter_prefix(false), "");

    let layout = ExportLayout::new("C:/modtool");
    // Factory: cleaned name + region suffix; icon name without suffix.
    let names = derive_export_names(
        &layout,
        LegacyEditor::Factory,
        "Grüne Bäckerei!",
        None,
        "Moderate;Arctic",
    )
    .unwrap();
    assert_eq!(names.icon_name, "gruene_baeckerei_");
    assert_eq!(names.default_mod_name, "gruene_baeckerei__aw_ar");
    assert_eq!(names.folder_name, "_gruene_baeckerei__aw_ar");

    // Item and Vehicle do not get a region suffix (53169–53174).
    let names =
        derive_export_names(&layout, LegacyEditor::Item, "Angler", None, "Moderate").unwrap();
    assert_eq!(names.default_mod_name, "angler");
    assert_eq!(names.folder_name, "_angler");
    let names =
        derive_export_names(&layout, LegacyEditor::Vehicle, "Ship 01", None, "Arctic").unwrap();
    assert_eq!(names.default_mod_name, "ship_01");

    // Dialog override is cleaned verbatim (no suffix appended).
    let names = derive_export_names(
        &layout,
        LegacyEditor::Factory,
        "Test Factory",
        Some("My/Mod Name"),
        "Moderate",
    )
    .unwrap();
    assert_eq!(names.mod_name, "my_mod_name");
    assert_eq!(names.folder_name, "_my_mod_name");
    // Path traversal characters are removed/replaced by CLEANSTRING.
    let names = derive_export_names(
        &layout,
        LegacyEditor::Product,
        "..\\evil/path",
        Some("..\\..\\escape"),
        "",
    )
    .unwrap();
    assert_eq!(names.mod_name, "____escape");
    // The folder name carries the default "_" sorter prefix (SORTER()).
    assert_eq!(names.folder_name, "_____escape");
    assert!(!names.mod_name.contains('/') && !names.mod_name.contains('\\'));

    // Empty cleaned names are rejected instead of producing icon_.png.
    assert!(matches!(
        derive_export_names(&layout, LegacyEditor::Product, "", None, ""),
        Err(ExportError::InvalidInput(_))
    ));
    assert!(matches!(
        derive_export_names(&layout, LegacyEditor::Product, "ok", Some("??\\"), ""),
        Err(ExportError::InvalidInput(_))
    ));

    // SORTER(): modtool_first = 0 removes the prefix.
    let no_prefix = layout.clone().with_modtool_first(false);
    let names = derive_export_names(&no_prefix, LegacyEditor::Product, "Hello", None, "").unwrap();
    assert_eq!(names.folder_name, "hello");
}

#[test]
fn asset_type_classifies_original_modified_and_mod_assets() {
    let temp = tempfile::TempDir::new().unwrap();
    let t_all = temp.path().join("_tAll");
    write_file(&t_all.join("1001 [Original].xml"), "<ModOps/>");
    write_file(&t_all.join("1002 [Original].xml"), "<ModOps/>");
    write_file(&t_all.join("1002 [zz_MOD].xml"), "<ModOps/>");

    assert_eq!(asset_type("1001", Some(&t_all)), AssetType::Original);
    assert_eq!(
        asset_type("1002", Some(&t_all)),
        AssetType::ModifiedOriginal
    );
    assert_eq!(asset_type("1400000001", Some(&t_all)), AssetType::ModAsset);
    assert_eq!(asset_type("1400000001", None), AssetType::ModAsset);
    // Missing cache cannot know about _MOD wrappers: original.
    assert_eq!(asset_type("1002", None), AssetType::Original);
    // Existing file paths are handled like FILENAMEFROMID's FileExists shortcut.
    assert_eq!(
        asset_type(&t_all.join("1002 [zz_MOD].xml").to_string_lossy(), None),
        AssetType::ModifiedOriginal
    );
    assert_eq!(
        asset_type(&t_all.join("1001 [Original].xml").to_string_lossy(), None),
        AssetType::Original
    );
    assert_eq!(AssetType::Original.code(), 0);
    assert_eq!(AssetType::ModifiedOriginal.code(), 1);
    assert_eq!(AssetType::ModAsset.code(), 2);

    // FILENAMEFROMID/PREFER_MOD: the _MOD wrapper wins when requested, the
    // sorted first wrapper otherwise.
    let preferred = find_t_all_wrapper(&t_all, "1002", true).unwrap();
    assert!(preferred.to_string_lossy().contains("zz_MOD"));
    let plain = find_t_all_wrapper(&t_all, "1002", false).unwrap();
    assert!(plain.to_string_lossy().contains("[Original]"));
    assert!(find_t_all_wrapper(&t_all, "9999", true).is_none());
    // Zero-byte wrappers are ignored.
    write_file(&t_all.join("1003 [Empty].xml"), b"");
    assert!(find_t_all_wrapper(&t_all, "1003", true).is_none());
}
