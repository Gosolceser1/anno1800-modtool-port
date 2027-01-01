use super::*;

// ---------------------------------------------------------------------------
// Farm field clone / module ModOps
// ---------------------------------------------------------------------------

fn synthetic_field_wrapper() -> String {
    "<ModOps><ModOp GUID=\"1010273\" Type=\"replace\" Path=\"/\"><Asset>\
     <Template>Farmfield</Template><Values>\
     <Standard><GUID>1010273</GUID><Name>agriculture_04_field (Potato Field)</Name><ID>PotatoField</ID></Standard>\
     <Building><AssociatedRegions>Moderate;Colony01</AssociatedRegions></Building>\
     <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>1</Amount></Item></Costs></Cost>\
     <ModuleIrrigation></ModuleIrrigation>\
     <Locked><DefaultLockedState>1</DefaultLockedState></Locked>\
     <Custom>keep-clone</Custom>\
     </Values></Asset></ModOp></ModOps>"
        .to_owned()
}

#[test]
fn clone_farm_field_applies_modclone_and_field_patches() {
    let wrapper = synthetic_field_wrapper();
    let result = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000500",
        "My Field (ä!)",
        RegionSet {
            moderate: true,
            ..RegionSet::new()
        },
    )
    .expect("clone");
    assert_eq!(result.old_guid, "1010273");
    assert_eq!(result.new_guid, "1400000500");
    assert_eq!(result.mod_folder, "field_my_field__ae__");
    assert_eq!(result.display_name, "My Field (ä!)");
    let doc = Document::parse_bytes(&result.xml).expect("parse clone");
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("ModOps"));
    let modop = doc.child(root, "ModOp").unwrap();
    assert_eq!(attr(&doc, modop, "Type").as_deref(), Some("addNextSibling"));
    assert_eq!(attr(&doc, modop, "GUID").as_deref(), Some("130248"));
    assert_eq!(attr(&doc, modop, "Path"), None);
    let asset = first_asset(&doc).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000500")
    );
    // MODCLONE: Standard/ID removed, Locked rebuilt with DefaultLockedState=0.
    assert!(
        doc.find_path(asset, &["Values", "Standard", "ID"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Locked", "DefaultLockedState"]).as_deref(),
        Some("0")
    );
    // CLONEFARMFIELD patches.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleIrrigation", "RequiresIrrigation"]
        )
        .as_deref(),
        Some("0")
    );
    // Everything else preserved.
    assert_eq!(
        path_text(&doc, asset, &["Values", "Custom"]).as_deref(),
        Some("keep-clone")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "Cost", "Costs", "Item", "Ingredient"]
        )
        .as_deref(),
        Some("1010017")
    );

    // Current region Africa: the original skips the RequiresIrrigation patch.
    let africa = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000501",
        "Field Africa",
        RegionSet {
            africa: true,
            ..RegionSet::new()
        },
    )
    .expect("clone africa");
    let doc = Document::parse_bytes(&africa.xml).expect("parse clone");
    let asset = first_asset(&doc).unwrap();
    assert!(
        doc.find_path(asset, &["Values", "ModuleIrrigation", "RequiresIrrigation"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );

    // Errors: empty name, invalid GUID, same GUID, non-wrapper source.
    let empty_name =
        clone_farm_field_wrapper(wrapper.as_bytes(), "1400000502", "  ", RegionSet::new());
    assert!(matches!(empty_name, Err(EditorError::Invalid(_))));
    let bad_guid =
        clone_farm_field_wrapper(wrapper.as_bytes(), "not-a-guid", "Name", RegionSet::new());
    assert!(matches!(bad_guid, Err(EditorError::InvalidGuid(_))));
    let same = clone_farm_field_wrapper(wrapper.as_bytes(), "1010273", "Name", RegionSet::new());
    assert!(matches!(same, Err(EditorError::Clone(_))));
    let bad_source =
        clone_farm_field_wrapper(b"<NotModOps/>", "1400000503", "Name", RegionSet::new());
    assert!(matches!(bad_source, Err(EditorError::Clone(_))));
}

#[test]
fn modules_without_irrigation_get_none() {
    for template in ["FactoryModuleElectric", "BuffFactoryModule"] {
        let wrapper = format!(
            "<ModOps><ModOp GUID=\"8026\"><Asset><Template>{template}</Template><Values>\
             <Standard><GUID>8026</GUID><Name>Pasture</Name></Standard>\
             <Building><AssociatedRegions>Colony01</AssociatedRegions></Building>\
             </Values></Asset></ModOp></ModOps>"
        );
        let clone =
            clone_farm_field_wrapper(wrapper.as_bytes(), "1400000500", "New", RegionSet::new())
                .expect("clone");
        let text = String::from_utf8(clone.xml).expect("text");
        assert!(!text.contains("ModuleIrrigation"), "{template}: {text}");
        assert!(text.contains("Moderate;Colony01;Africa;Arctic"), "{text}");
    }
}
