use super::*;

// ---------------------------------------------------------------------------
// Embedded constants and lists
// ---------------------------------------------------------------------------

#[test]
fn bundled_and_builtin_template_lists_match_shipped_resources() {
    // The 67-entry fixlist (C# lines 140-149) plus WarAirShip.
    assert_eq!(FIXLIST.len(), 68);
    assert!(FIXLIST.contains(&"Guildhouse"));
    assert!(FIXLIST.contains(&"FreeAreaBuilding"));
    assert!(FIXLIST.contains(&"VisitorPierColony"));
    assert!(FIXLIST.contains(&"WarAirShip"));
    assert!(!FIXLIST.contains(&"ResidenceBuilding7"));
    assert_eq!(
        FIXLIST.iter().filter(|name| **name == "Guildhouse").count(),
        1
    );

    // 131 built-in templates (C# lines 151-167), including the original
    // duplicate FeatureUnlock entry.
    assert_eq!(TEMPLATES_USED.len(), 131);
    let builtin = builtin_used_templates();
    assert_eq!(builtin.len(), 131);
    assert_eq!(builtin.first().map(String::as_str), Some("Skin"));
    assert_eq!(builtin.last().map(String::as_str), Some("FeatureUnlock"));
    assert_eq!(
        builtin
            .iter()
            .filter(|name| *name == "FeatureUnlock")
            .count(),
        2
    );
    assert!(builtin.contains(&"ResidenceBuilding7_Colony".to_owned()));

    // The bundled res/used_templates.txt has 139 lines including the literal
    // `[eof]` marker and entries that are not in the 131-entry array.
    assert_eq!(BUNDLED_USED_TEMPLATES.lines().count(), 139);
    let bundled = bundled_used_templates();
    assert_eq!(bundled.len(), 139);
    assert_eq!(
        bundled.first().map(String::as_str),
        Some("DifficultyBalancing")
    );
    assert_eq!(bundled.last().map(String::as_str), Some("[eof]"));
    assert!(bundled.contains(&"Trigger".to_owned()));
    assert!(bundled.contains(&"Profile_3rdParty".to_owned()));
    assert!(!builtin.contains(&"DifficultyBalancing".to_owned()));
    assert_eq!(TemplateList::Bundled.load().unwrap(), bundled);
    assert_eq!(TemplateList::Builtin.load().unwrap(), builtin);

    // Both cost tables (C# lines 832-833).
    assert_eq!(
        COST_GUIDS_AFRICA,
        [
            "1010017", "114356", "114402", "1010207", "1010218", "1010196"
        ]
    );
    assert_eq!(
        COST_GUIDS_DEFAULT,
        [
            "1010017", "1010196", "1010205", "1010218", "1010207", "1010202"
        ]
    );

    // xmlSaveToFolders mapping (C# lines 724-790).
    assert_eq!(
        modtool_folders_for_template("RewardPool"),
        vec!["RewardPool"]
    );
    assert_eq!(
        modtool_folders_for_template("ProductionChain"),
        vec!["ProductionChain"]
    );
    assert_eq!(
        modtool_folders_for_template("RewardItemPool"),
        vec!["RewardItemPool"]
    );
    assert_eq!(
        modtool_folders_for_template("ItemEffectTargetPool"),
        vec!["_lEffects"]
    );
    assert_eq!(
        modtool_folders_for_template("PopulationLevel7"),
        vec!["PopulationLevel7", "PopulationLevel7/org"]
    );
    assert_eq!(
        modtool_folders_for_template("ResidenceBuilding7_Colony"),
        vec!["_lResidents", "_lResidents/org"]
    );
    assert_eq!(
        modtool_folders_for_template("ResidenceBuilding-Unique"),
        vec!["_lResidents", "_lResidents/org"]
    );
    assert_eq!(
        modtool_folders_for_template("Region"),
        vec!["_lRegion", "_lRegion/org"]
    );
    assert_eq!(modtool_folders_for_template("Trigger"), vec!["Trigger"]);
    assert_eq!(
        modtool_folders_for_template("FeatureUnlock"),
        vec!["FeatureUnlock"]
    );
    assert!(modtool_folders_for_template("Product").is_empty());
    assert!(modtool_folders_for_template("Guildhouse").is_empty());
}

#[test]
fn read_properties_and_translator_use_csharp_inner_text() {
    let fixture = Fixture::new();
    let properties = parse_path(&fixture.properties);
    let names = read_property_names(&properties);
    // C# ReadProperties: every element whose InnerText equals "0"; the
    // indented source must be treated as if whitespace-only nodes were gone.
    for expected in [
        "InfoDescription",
        "Text",
        "TextPool",
        "Amount",
        "Item",
        "Costs",
        "Cost",
    ] {
        assert!(
            names.contains(expected),
            "missing property name {expected}: {names:?}"
        );
    }
    for unexpected in [
        "Version",
        "Standard",
        "Foo",
        "Name",
        "Comments",
        "BuildNumber",
    ] {
        assert!(
            !names.contains(unexpected),
            "unexpected property name {unexpected}"
        );
    }
    assert!(!names.contains("GUID"));
    assert!(!names.contains("Properties"));

    let texts = parse_path(&fixture.texts);
    let translator = read_translator(&texts);
    assert_eq!(translator.len(), 4);
    assert_eq!(
        translator.get("1004").map(String::as_str),
        Some("Localized Building")
    );
    assert_eq!(
        translator.get("900001").map(String::as_str),
        Some("Hello -- World!")
    );
    assert_eq!(translator.get("900002").map(String::as_str), Some("abc"));
    assert_eq!(translator.get("900003").map(String::as_str), Some("abcd"));
}

#[test]
fn custom_template_file_honors_bom_and_crlf_like_read_all_lines() {
    // C# `File.ReadAllLines` strips a UTF-8 BOM and splits CRLF/LF/CR lines.
    // Without BOM stripping the first entry would silently fail to match.
    let fixture = Fixture::new();
    let list_path = fixture._temp.path().join("custom_templates.txt");
    fs::write(&list_path, "\u{feff}Guildhouse\r\nProduct\r\n").unwrap();
    let mut options = fixture.options(&["ignored"]);
    options.templates = TemplateList::File(list_path);
    let summary = run_legacy_split(&options).unwrap();
    // Guildhouse assets (6 + GuildhouseItem + no_guid), Product, ProductList
    // and ProductionChain (which contains "Product"), plus the BaseAssetGUID
    // asset.
    assert_eq!(summary.assets_scanned, 28);
    assert_eq!(summary.assets_matched, 12);
    assert_eq!(summary.extracted_top_level, 10);
    assert_eq!(summary.extracted_base_asset, 1);
    let names = xml_files_in(&fixture.out());
    assert!(
        names.contains(&"1001 [guild_origin].xml".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"5010 [product].xml".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"5002 [production_chain].xml".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"6007 [product_list].xml".to_owned()),
        "{names:?}"
    );
}
