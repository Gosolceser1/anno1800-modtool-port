use super::*;

// ---------------------------------------------------------------------------
// Selection, naming, BaseAssetGUID flow
// ---------------------------------------------------------------------------

#[test]
fn substring_template_matching_selects_template_and_base_assets() {
    let fixture = Fixture::new();
    let options = fixture.options(&["Guildhouse"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    // Guildhouse assets (6), GuildhouseItem (substring, 1), the BaseAssetGUID
    // asset (selected because any list entry exists), and the GUID-less
    // Guildhouse asset which matches but writes nothing.
    assert_eq!(summary.assets_matched, 9);
    assert_eq!(summary.extracted_top_level, 7);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 7);
    assert_eq!(summary.formatted_files, 7);
    assert_eq!(summary.fixed_dependencies, 0);
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("no Values/Standard/GUID")),
        "{:?}",
        summary.warnings
    );

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [guild_origin].xml".to_owned(),
            "1002 [Bad_Name_Test_].xml".to_owned(),
            "1003 [1003].xml".to_owned(),
            "1004 [Localized Building].xml".to_owned(),
            "1010 [africa].xml".to_owned(),
            "1020 [default_cost].xml".to_owned(),
            "4004 [guild_item].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // `Guild` alone is not selected by "Guildhouse" (Contains direction:
    // Template.Contains(value), not value.Contains(Template)). `Guild` *does*
    // select both "Guild" and "Guildhouse"/"GuildhouseItem".
    let guild_only = Fixture::new();
    let mut options = guild_only.options(&["Guild"]);
    options.fix = false;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 10);
    assert_eq!(summary.extracted_top_level, 8);
    assert_eq!(summary.extracted_base_asset, 1);
    let names = xml_files_in(&guild_only.out());
    assert!(
        names.contains(&"4005 [guild_short].xml".to_owned()),
        "{names:?}"
    );
    assert!(names.contains(&"4004 [guild_item].xml".to_owned()));
    assert_eq!(names.len(), 8);
}

#[test]
fn default_bundled_template_list_selects_difficulty_balancing_and_special_templates() {
    let fixture = Fixture::new();
    // Full run with TemplateList::default(): the BaseAssetGUID asset is
    // selected by every non-empty list, even though it has no Template.
    let mut options = LegacySplitOptions::new(fixture.source(), fixture.out());
    assert!(options.templates == TemplateList::Bundled);
    options.templates = TemplateList::default();
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 20);
    assert_eq!(summary.extracted_top_level, 18);
    assert_eq!(summary.extracted_base_asset, 1);
    let names = xml_files_in(&fixture.out());
    assert_eq!(names.len(), 18);
    for expected in [
        "6010 [difficulty].xml",
        "5001 [reward_pool].xml",
        "5004 [effect_pool].xml",
        "5006 [residence_colony].xml",
        "5008 [trigger_asset].xml",
        "5009 [feature_asset].xml",
        "6007 [product_list].xml",
    ] {
        assert!(
            names.contains(&expected.to_owned()),
            "missing {expected}: {names:?}"
        );
    }
    for missing in [
        "4005 [guild_short].xml",
        "5007 [region_asset].xml",
        "6006 [ser].xml",
        "6011 [unselected].xml",
        "7007 [template_less].xml",
    ] {
        assert!(!names.contains(&missing.to_owned()), "unexpected {missing}");
    }
    assert_eq!(
        xml_files_in(&fixture.out().join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );
}

#[test]
fn empty_template_list_selects_nothing_even_with_base_asset_guid() {
    // C# loops `foreach value in templates_used`; with zero entries the body
    // (and therefore the BaseAssetGUID shortcut) never runs.
    let fixture = Fixture::new();
    let mut options = fixture.options(&[]);
    options.templates = TemplateList::Lines(Vec::new());
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 0);
    assert_eq!(summary.extracted_top_level, 0);
    assert_eq!(summary.extracted_base_asset, 0);
    assert!(xml_files_in(&fixture.out()).is_empty());
    // Directory.CreateDirectory(BaseAssetGUID) runs before the loop in C#.
    assert!(fixture.out().join("BaseAssetGUID").is_dir());
    assert!(xml_files_in(&fixture.out().join("BaseAssetGUID")).is_empty());
}

#[test]
fn guid_lookup_extracts_single_asset_and_recurses_base_chain_with_fix() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["ThisListIsIgnoredInGuidMode"]);
    options.guid_only = Some("2002".to_owned());
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    // -g does not scan definitions; it found 2002 and recursively its base 1001.
    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.assets_matched, 2);
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.fixed_dependencies, 1);
    assert_eq!(summary.formatted_files, 2);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [guild_origin].xml".to_owned(),
            "2002 [derived].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // The BaseAssetGUID folder keeps the raw extracted derived asset.
    let raw = parse_path(&out.join("BaseAssetGUID").join("2002 [derived].xml"));
    let root = raw.root_element().unwrap();
    let modop = raw.child(root, "ModOp").unwrap();
    let asset = raw.child(modop, "Asset").unwrap();
    assert_eq!(
        text_at(&raw, asset, &["BaseAssetGUID"]).as_deref(),
        Some("1001")
    );
    assert_eq!(
        text_at(&raw, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("2002")
    );
    assert!(at(&raw, asset, &["Template"]).is_none());
    assert!(has_descendant_named(&raw, "VectorElement"));

    // The top-level fixed asset was merged onto the merged base 1001.
    let fixed = parse_path(&out.join("2002 [derived].xml"));
    assert_eq!(modop_guid(&fixed), "2002");
    let (_, values) = asset_values(&fixed);
    assert_eq!(
        text_at(&fixed, values, &["Standard", "GUID"]).as_deref(),
        Some("2002")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "Name"]).as_deref(),
        Some("derived")
    );
    assert_eq!(
        text_at(&fixed, values, &["Foo", "Bar"]).as_deref(),
        Some("derived-bar")
    );
    // Retained from the merged base: template property, default, and
    // InfoDescription that the derived asset did not override.
    assert_eq!(
        text_at(&fixed, values, &["OnlyTemplate"]).as_deref(),
        Some("from-template")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "BuildNumber"]).as_deref(),
        Some("99")
    );
    assert_eq!(
        text_at(&fixed, values, &["Standard", "InfoDescription"]).as_deref(),
        Some("900001")
    );
    assert_eq!(
        text_at(&fixed, values, &["Building", "AssociatedRegions"]).as_deref(),
        Some("Africa")
    );
    // BaseAssetGUID paths are skipped by FixFile and VectorElements are removed.
    assert!(!has_descendant_named(&fixed, "BaseAssetGUID"));
    assert!(!has_descendant_named(&fixed, "VectorElement"));
    // Foo/Bar kept its position and lost the source attribute during replacement.
    let foo = at(&fixed, values, &["Foo"]).unwrap();
    assert_eq!(element_names(&fixed, foo), vec!["Bar", "Empty", "Extra"]);
    let bar = fixed.child(foo, "Bar").unwrap();
    assert!(
        fixed.attrs(bar).is_empty(),
        "FixFile copies InnerText only, not attributes"
    );
    // FixFile replaces paths present in the derived asset but keeps children
    // of the base that the derived asset does not mention: the merged base
    // had two cost items, the derived asset only overrides the first.
    let fixed_costs = at(&fixed, values, &["Building", "Cost", "Costs"]).unwrap();
    let fixed_items: Vec<NodeId> = fixed.children_named(fixed_costs, "Item").collect();
    assert_eq!(fixed_items.len(), 2);
    assert_eq!(
        text_at(&fixed, fixed_items[0], &["Amount"]).as_deref(),
        Some("77")
    );
    assert_eq!(
        text_at(&fixed, fixed_items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        text_at(&fixed, fixed_items[1], &["Amount"]).as_deref(),
        Some("43")
    );
    // The derived asset sets AssociatedRegions=Africa, so the inherited
    // second base item receives the Africa table (index 2 = 114356).
    assert_eq!(
        text_at(&fixed, fixed_items[1], &["Ingredient"]).as_deref(),
        Some("114356")
    );

    // -g with a GUID that does not exist writes nothing, does not error, and
    // now reports a warning instead of silently doing nothing.
    let fixture2 = Fixture::new();
    let mut options = fixture2.options(&["Guildhouse"]);
    options.guid_only = Some("999999".to_owned());
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_matched, 0);
    assert!(xml_files_in(&fixture2.out()).is_empty());
    assert!(xml_files_in(&fixture2.out().join("BaseAssetGUID")).is_empty());
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("999999") && warning.contains("not found")),
        "{:?}",
        summary.warnings
    );
}

#[test]
fn dependency_fixing_skips_pamsy_and_resolves_sorted_base_chains() {
    // C# Main lines 410-443: iterate BaseAssetGUID files, skip any path
    // containing "PaMSy", find the matching `<base> [*.xml` top-level file and
    // write the fixed derived asset to the top level. All bases are already
    // selected here, so the -f base-completion pass adds nothing; the PaMSy
    // skip stays a deliberate compatibility exception.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Guildhouse</Template><Values><Standard><GUID>1001</GUID><Name>base</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>9001</GUID><Name>PaMSy_child</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>9002</GUID><Name>normal_child</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>9002</BaseAssetGUID><Values><Standard><GUID>9003</GUID><Name>chain_child</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 4);
    assert_eq!(summary.assets_matched, 4);
    assert_eq!(summary.extracted_top_level, 1); // 1001 base
    assert_eq!(summary.extracted_base_asset, 3);
    assert_eq!(summary.merged_template_assets, 1); // 1001
    assert_eq!(summary.fixed_dependencies, 2); // 9002 is fixed; 9001 is skipped for PaMSy
    assert_eq!(summary.formatted_files, 3); // 1001, 9002, 9003
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [base].xml".to_owned(),
            "9002 [normal_child].xml".to_owned(),
            "9003 [chain_child].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        sorted(vec![
            "9001 [PaMSy_child].xml".to_owned(),
            "9002 [normal_child].xml".to_owned(),
            "9003 [chain_child].xml".to_owned(),
        ])
    );
    // The PaMSy derived asset stays only in BaseAssetGUID/.
    assert!(!out.join("9001 [PaMSy_child].xml").exists());

    // 9003 was merged onto the fixed 9002 file, which inherited Guildhouse.
    let chain = parse_path(&out.join("9003 [chain_child].xml"));
    assert_eq!(modop_guid(&chain), "9003");
    let (_, values) = asset_values(&chain);
    assert_eq!(
        text_at(&chain, values, &["Standard", "GUID"]).as_deref(),
        Some("9003")
    );
    assert_eq!(
        text_at(&chain, values, &["Standard", "Name"]).as_deref(),
        Some("chain_child")
    );
    let root = chain.root_element().unwrap();
    let modop = chain.child(root, "ModOp").unwrap();
    let asset = chain.child(modop, "Asset").unwrap();
    assert_eq!(
        text_at(&chain, asset, &["Template"]).as_deref(),
        Some("Guildhouse")
    );
    assert!(!has_descendant_named(&chain, "BaseAssetGUID"));
}

#[test]
fn derived_assets_are_only_completed_when_their_base_was_exported() {
    // Like AssetSplit: BaseOnly is not in the template list, so its derived
    // asset stays in BaseAssetGUID.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>BaseOnly</Template><Values><Standard><GUID>1001</GUID><Name>hidden_base</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>6000</GUID><Name>child</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_matched, 1);
    assert_eq!(summary.fixed_dependencies, 0);
    let out = fixture.out();
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["6000 [child].xml".to_owned()]
    );
}

#[test]
fn fix_chains_resolve_regardless_of_sorted_filename_order() {
    // Fixed C# defect: the single -f pass followed directory (here sorted)
    // order. Leaf 7000 sorts before its base 8000, so the old single pass
    // would leave 7000 unfixed; the fixpoint resolves it on the second round.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><Template>Guildhouse</Template><Values><Standard><GUID>1001</GUID><Name>root</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>1001</BaseAssetGUID><Values><Standard><GUID>8000</GUID><Name>mid</Name></Standard></Values></Asset>
      <Asset><BaseAssetGUID>8000</BaseAssetGUID><Values><Standard><GUID>7000</GUID><Name>leaf</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 3);
    assert_eq!(summary.assets_matched, 3);
    assert_eq!(summary.extracted_top_level, 1); // 1001
    assert_eq!(summary.extracted_base_asset, 2); // 7000, 8000
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.fixed_dependencies, 2); // 7000 only resolves on round 2
    assert_eq!(summary.formatted_files, 3);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let out = fixture.out();
    assert_eq!(
        xml_files_in(&out),
        sorted(vec![
            "1001 [root].xml".to_owned(),
            "7000 [leaf].xml".to_owned(),
            "8000 [mid].xml".to_owned(),
        ])
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        sorted(vec![
            "7000 [leaf].xml".to_owned(),
            "8000 [mid].xml".to_owned(),
        ])
    );
    let leaf = parse_path(&out.join("7000 [leaf].xml"));
    assert_eq!(modop_guid(&leaf), "7000");
    let root = leaf.root_element().unwrap();
    let modop = leaf.child(root, "ModOp").unwrap();
    let asset = leaf.child(modop, "Asset").unwrap();
    let (_, values) = asset_values(&leaf);
    assert_eq!(
        text_at(&leaf, asset, &["Template"]).as_deref(),
        Some("Guildhouse")
    );
    assert_eq!(
        text_at(&leaf, values, &["Standard", "GUID"]).as_deref(),
        Some("7000")
    );
    assert_eq!(
        text_at(&leaf, values, &["Standard", "Name"]).as_deref(),
        Some("leaf")
    );
    assert!(!has_descendant_named(&leaf, "BaseAssetGUID"));
}

#[test]
fn missing_base_guid_is_reported_instead_of_silently_skipped() {
    // Fixed C# defect: an unresolvable base simply produced no top-level file.
    let fixture = Fixture::new();
    let assets_xml = r#"<AssetList><Groups><Group><Assets>
      <Asset><BaseAssetGUID>9999</BaseAssetGUID><Values><Standard><GUID>9100</GUID><Name>orphan</Name></Standard></Values></Asset>
    </Assets></Group></Groups></AssetList>"#;
    fs::write(&fixture.assets, assets_xml).unwrap();
    let mut options = fixture.options(&["Guildhouse"]);
    options.fix = true;
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 1);
    assert_eq!(summary.assets_matched, 1);
    assert_eq!(summary.extracted_top_level, 0);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.fixed_dependencies, 0);
    assert_eq!(summary.formatted_files, 0);
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("9100 [orphan].xml") && warning.contains("not fixed")),
        "{:?}",
        summary.warnings
    );
    let out = fixture.out();
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["9100 [orphan].xml".to_owned()]
    );
}

#[test]
fn output_names_follow_localization_fallback_truncation_and_sanitizing() {
    let translator: std::collections::HashMap<String, String> = [
        ("1004".to_owned(), "Localized Building".to_owned()),
        ("2000".to_owned(), "X".repeat(80)),
        ("2001".to_owned(), String::new()),
    ]
    .into_iter()
    .collect();
    // C# makeFileName: translation replaces Name only when non-empty.
    assert_eq!(
        make_file_name("1004", "Original", Some(&translator)),
        "1004 [Localized Building].xml"
    );
    assert_eq!(
        make_file_name("1005", "Original", Some(&translator)),
        "1005 [Original].xml"
    );
    assert_eq!(
        make_file_name("2001", "Fallback", Some(&translator)),
        "2001 [Fallback].xml"
    );
    // Name truncated to 64 characters, before replacing invalid characters.
    assert_eq!(
        make_file_name("1", &"x".repeat(70), None),
        format!("1 [{}].xml", "x".repeat(64))
    );
    assert_eq!(
        make_file_name("1", "a/b:c*d?e\"f<g>h|i\\j", None),
        "1 [a_b_c_d_e_f_g_h_i_j].xml"
    );
    // Safety fix: the GUID part is sanitized too, so it cannot escape <out>.
    let escaped = make_file_name("../evil", "name", None);
    assert_eq!(escaped, ".._evil [name].xml");
    assert!(!escaped.contains('/') && !escaped.contains('\\'));
    // Translation can be longer than 64 characters as well.
    assert_eq!(
        make_file_name("2000", "Original", Some(&translator)),
        format!("2000 [{}].xml", "X".repeat(64))
    );
}

/// The game's English text file holds a mark in the place of 1,013 texts that were never
/// written (`Â§--192423--Â§`, the owner's picture of 2027-01-01): it names no file.
#[test]
fn the_mark_for_a_text_never_written_names_no_file() {
    let texts = Document::parse_bytes(
        "<TextExport><Texts>\
         <Text><GUID>192423</GUID><Text>\u{c2}\u{a7}--192423--\u{c2}\u{a7}</Text></Text>\
         <Text><GUID>192424</GUID><Text>\u{a7}--192424--\u{a7}</Text></Text>\
         <Text><GUID>192425</GUID><Text>All Mills</Text></Text>\
         </Texts></TextExport>"
            .as_bytes(),
    )
    .unwrap();
    let translator = read_translator(&texts);
    assert_eq!(translator.len(), 1);
    assert_eq!(
        make_file_name("192423", "all engineer production", Some(&translator)),
        "192423 [all engineer production].xml"
    );
    assert_eq!(
        make_file_name("192425", "mills", Some(&translator)),
        "192425 [All Mills].xml"
    );
}
