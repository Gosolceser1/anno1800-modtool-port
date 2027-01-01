use super::*;

// ---------------------------------------------------------------------------
// Fertility editor — synthetic
// ---------------------------------------------------------------------------

fn region_modops(region_id: &str, fertilities: &[&str]) -> String {
    let mut xml = format!(
        "<ModOps><ModOp GUID=\"{region_id}\" Type=\"replace\" Path=\"//AllowedFertilities\"><AllowedFertilities>\n"
    );
    for fertility in fertilities {
        if *fertility == "1010569" {
            xml.push_str(&format!(
                "  <Item><Fertility>{fertility}</Fertility><!-- Potato --></Item>\n"
            ));
        } else {
            xml.push_str(&format!(
                "  <Item><Fertility>{fertility}</Fertility></Item>\n"
            ));
        }
    }
    xml.push_str("</AllowedFertilities></ModOp></ModOps>");
    xml
}

fn synthetic_fertility_docs() -> Vec<Document> {
    vec![
        parse(&region_modops("5000000", &["1010569", "1010571", "6252"])),
        parse(&region_modops("5000001", &["120040", "6250"])),
        parse(&region_modops("160001", &["114236", "115264"])),
        parse(&region_modops(
            "114327",
            &["114343", "114352", "114345", "118727"],
        )),
    ]
}

fn synthetic_farm_fix() -> Document {
    // 114490 (row 14 / flax) and 114488 (row 19 / hibiscus) require
    // irrigation; 1010273 (row 0) does not. A bogus GUID "28" mirrors the
    // original FERTFIELDS[0] probe for unknown fertilities.
    parse(
        "<ModOps>\
         <ModOp GUID=\"114490\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         <ModOp GUID=\"114488\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         <ModOp GUID=\"1010273\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>0</RequiresIrrigation></ModuleIrrigation></ModOp>\
         <ModOp GUID=\"28\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         </ModOps>",
    )
}

#[test]
fn fertility_tables() {
    assert_eq!(fert_get_check_pos("1010569"), Some(0));
    assert_eq!(fert_get_check_pos("1010571"), Some(2));
    assert_eq!(fert_get_check_pos("120017"), Some(27));
    assert_eq!(fert_get_check_pos("6250"), Some(28));
    assert_eq!(fert_get_check_pos("6251"), Some(29));
    assert_eq!(fert_get_check_pos("6252"), None);
    assert_eq!(
        fert_get_check_pos(" 1010273 "),
        None,
        "GUIDs are not field GUIDs"
    );
    assert_eq!(modtool_features::editors::FERTILITY_FIELDS[0], "1010273");
    assert_eq!(modtool_features::editors::FERTILITY_FIELDS[14], "114490");
    assert_eq!(modtool_features::editors::FERTILITY_FIELDS[21], "");
    assert_eq!(modtool_features::editors::FERTILITY_GUIDS[27], "120017");
    assert_eq!(
        FertilityCheck::from_autoit_state(0),
        FertilityCheck::Unchecked
    );
    assert_eq!(
        FertilityCheck::from_autoit_state(1),
        FertilityCheck::Checked
    );
    assert_eq!(
        FertilityCheck::from_autoit_state(2),
        FertilityCheck::Irrigation
    );
    assert_eq!(FertilityCheck::Irrigation.autoit_state(), 2);
}

#[test]
fn fertility_update_and_save_patch_regions_and_build_farm_fix() {
    let mut docs = synthetic_fertility_docs();
    let farm_fix = synthetic_farm_fix();
    let checks = fert_update(&docs, Some(&farm_fix)).expect("fert_update");
    assert_eq!(checks.get(0, 0), FertilityCheck::Checked);
    assert_eq!(checks.get(0, 2), FertilityCheck::Checked);
    assert_eq!(checks.get(0, 1), FertilityCheck::Unchecked);
    assert_eq!(checks.get(1, 26), FertilityCheck::Checked);
    assert_eq!(checks.get(2, 13), FertilityCheck::Checked);
    assert_eq!(checks.get(2, 20), FertilityCheck::Checked);
    assert_eq!(checks.get(3, 14), FertilityCheck::Irrigation);
    assert_eq!(checks.get(3, 19), FertilityCheck::Irrigation);
    assert_eq!(checks.get(3, 15), FertilityCheck::Checked);
    assert_eq!(checks.get(3, 21), FertilityCheck::Checked);
    assert_eq!(checks.get(1, 28), FertilityCheck::Checked);
    // Missing docs are skipped.
    let partial = fert_update(&docs[..2], None).expect("partial update");
    assert_eq!(partial.get(2, 13), FertilityCheck::Unchecked);
    assert_eq!(partial.get(3, 14), FertilityCheck::Unchecked);
    assert_eq!(partial.get(0, 0), FertilityCheck::Checked);

    let names = real_names();
    let ordered: Vec<_> = docs.iter().map(list_after_save).collect();
    let outcome = fert_save(&checks, &mut docs, &names).expect("fert_save");
    assert_eq!(outcome.patched_regions, 4);
    for (doc, ordered) in docs.iter().zip(&ordered) {
        assert_eq!(&allowed_list(doc), ordered);
    }
    assert_eq!(outcome.region_strings[0], "Moderate");
    assert_eq!(outcome.region_strings[2], "Moderate");
    assert_eq!(outcome.region_strings[13], "Arctic");
    assert_eq!(outcome.region_strings[14], "Africa");
    assert_eq!(outcome.region_strings[15], "Africa");
    assert_eq!(outcome.region_strings[19], "Africa");
    assert_eq!(outcome.region_strings[20], "Arctic");
    assert_eq!(outcome.region_strings[21], "Africa");
    assert_eq!(outcome.region_strings[21], "Africa");
    assert_eq!(outcome.region_strings[26], "Colony01");
    assert!(outcome.irrigation[14] && outcome.irrigation[19]);
    assert!(!outcome.irrigation[15] && !outcome.irrigation[21]);
    let emitted: Vec<&str> = outcome
        .region_strings
        .iter()
        .enumerate()
        .filter(|(row, value)| {
            !value.is_empty() && !modtool_features::editors::FERTILITY_FIELDS[*row].is_empty()
        })
        .map(|(row, _)| modtool_features::editors::FERTILITY_FIELDS[row])
        .collect();
    assert_eq!(
        emitted,
        vec![
            "1010273", "1010270", "1010274", "114490", "114492", "114488", "101280", "5464"
        ]
    );
    let fix = &parse(&outcome.farm_fix);
    let root = fix.root_element().unwrap();
    assert_eq!(fix.name(root), Some("ModOps"));
    assert!(
        fix.xml_declaration().is_some(),
        "farm-fix keeps the XML declaration"
    );
    let modops: Vec<NodeId> = fix.children_named(root, "ModOp").collect();
    assert_eq!(modops.len(), 8 * 4);
    let signature = farm_fix_signature(fix);
    // First field: 1010273, no irrigation, FARM_FIELD_REGIONS constant.
    assert_eq!(signature[0].0, "1010273");
    assert_eq!(signature[0].1, "replace");
    assert_eq!(signature[0].2, "//AssociatedRegions");
    assert_eq!(
        signature[0].3,
        vec![(
            "AssociatedRegions".to_owned(),
            "Moderate;Colony01;Africa;Arctic".to_owned()
        )]
    );
    assert_eq!(signature[1].1, "add");
    assert!(signature[1].3.is_empty(), "empty ModuleIrrigation add");
    assert_eq!(signature[2].1, "remove");
    assert_eq!(signature[3].1, "add");
    assert_eq!(
        signature[3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "0".to_owned()),
            ("RequiresIrrigation".to_owned(), "0".to_owned()),
        ]
    );
    // 114490's full add has 1/1.
    let flax_index = signature
        .iter()
        .position(|entry| entry.0 == "114490")
        .unwrap();
    assert_eq!(
        signature[flax_index + 3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "1".to_owned()),
            ("RequiresIrrigation".to_owned(), "1".to_owned()),
        ]
    );
    // Comments carry the cleaned display names of the fields.
    let comment_texts: Vec<String> = fix
        .children(root)
        .filter_map(|child| fix.comment(child).map(|text| text.trim().to_owned()))
        .collect();
    assert!(
        comment_texts.iter().any(|text| text == "Linen Field"),
        "{comment_texts:?}"
    );
    assert!(comment_texts.iter().any(|text| text == "Potato Field"));
    assert_eq!(comment_texts.len(), 8);
    assert!(
        outcome.farm_fix.starts_with(
            "<?xml version=\"1.0\"?>\r\n<ModOps>\r\n<!-- Potato Field -->\r\n  <ModOp GUID="
        ),
        "{}",
        outcome.farm_fix
    );
    assert!(outcome.farm_fix.ends_with("  </ModOp>\r\n</ModOps>\r\n"));

    // Now modify: uncheck potato in Moderate, add flax to Moderate, change
    // Africa flax from irrigation to plain, remove Africa seafood, add potato
    // to Colony01.
    let mut docs = synthetic_fertility_docs();
    let mut changed_checks = checks.clone();
    changed_checks.set(0, 0, FertilityCheck::Unchecked);
    changed_checks.set(0, 14, FertilityCheck::Checked);
    changed_checks.set(1, 0, FertilityCheck::Checked);
    changed_checks.set(3, 14, FertilityCheck::Checked);
    changed_checks.set(3, 21, FertilityCheck::Unchecked);
    let outcome = fert_save(&changed_checks, &mut docs, &names).expect("fert_save changed");
    assert_eq!(allowed_list(&docs[0]), vec!["6252", "1010571", "114343"]);
    assert_eq!(allowed_list(&docs[1]), vec!["1010569", "120040", "6250"]);
    assert_eq!(allowed_list(&docs[2]), vec!["114236", "115264"]);
    assert_eq!(allowed_list(&docs[3]), vec!["114343", "114345", "114352"]);
    // Region strings and irrigation for the modified state.
    assert_eq!(outcome.region_strings[0], "Colony01");
    assert_eq!(outcome.region_strings[14], "Moderate;Africa");
    assert!(
        !outcome.irrigation[14],
        "Africa flax is no longer irrigation"
    );
    assert_eq!(outcome.region_strings[21], "");
    let signature = farm_fix_signature(&parse(&outcome.farm_fix));
    let flax_index = signature
        .iter()
        .position(|entry| entry.0 == "114490")
        .unwrap();
    assert_eq!(
        signature[flax_index + 3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "0".to_owned()),
            ("RequiresIrrigation".to_owned(), "0".to_owned()),
        ]
    );
    // 1010273 still emitted (now Colony01).
    assert!(signature.iter().any(|entry| entry.0 == "1010273"));

    // Missing region documents are skipped like the original ContinueLoop.
    let mut partial_docs = synthetic_fertility_docs();
    partial_docs.truncate(2);
    let partial_outcome = fert_save(&checks, &mut partial_docs, &names).expect("partial save");
    assert_eq!(partial_outcome.patched_regions, 2);
    assert_eq!(partial_outcome.region_strings[13], "");
    assert_eq!(partial_outcome.region_strings[14], "");
    assert!(!partial_outcome.irrigation[14]);
    assert_eq!(
        allowed_list(&partial_docs[0]),
        vec!["6252", "1010569", "1010571"]
    );

    // A region document without AllowedFertilities errors only when it would
    // have to add one.
    let mut no_container = vec![parse("<ModOps><ModOp GUID=\"5000000\"></ModOp></ModOps>")];
    let err = fert_save(&checks, &mut no_container, &names).unwrap_err();
    assert!(matches!(err, EditorError::MissingAllowedFertilities));
    let mut empty_checks = FertilityChecks::new();
    empty_checks.set(0, 0, FertilityCheck::Checked);
    let mut no_container = vec![parse("<ModOps><ModOp GUID=\"5000000\"></ModOp></ModOps>")];
    assert!(fert_save(&empty_checks, &mut no_container, &names).is_err());
    let all_unchecked = FertilityChecks::new();
    assert!(fert_save(&all_unchecked, &mut no_container, &names).is_ok());
}

#[test]
fn farm_fix_guid_list_still_requires_irrigation() {
    let docs = synthetic_fertility_docs();
    let farm_fix = parse(
        "<ModOps>\
         <ModOp GUID=\"114490,114488\" Type=\"add\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp>\
         </ModOps>",
    );
    let checks = fert_update(&docs, Some(&farm_fix)).expect("fert_update");
    assert_eq!(checks.get(3, 14), FertilityCheck::Irrigation);
    assert_eq!(checks.get(3, 19), FertilityCheck::Irrigation);
}

#[test]
fn farm_fix_reads_old_type_spellings_case_insensitively() {
    let docs = synthetic_fertility_docs();
    for spelling in ["add", "Add", "ADD"] {
        let farm_fix = parse(&format!(
            "<ModOps><ModOp GUID=\"114490\" Type=\"{spelling}\" Path=\"/Values\"><ModuleIrrigation><RequiresIrrigation>1</RequiresIrrigation></ModuleIrrigation></ModOp></ModOps>"
        ));
        let checks = fert_update(&docs, Some(&farm_fix)).expect("fert_update");
        assert_eq!(
            checks.get(3, 14),
            FertilityCheck::Irrigation,
            "Type={spelling} must be read like add"
        );
    }
}
