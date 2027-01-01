use super::*;

// ---------------------------------------------------------------------------
// UPDATEBUILDMENUS / FIXBUILDMENUS
// ---------------------------------------------------------------------------

#[test]
fn update_build_menus_rebuilds_menu_and_population() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = update_fixture(&temp);
    let ignore = vec!["_Ignored".to_owned()];
    let options = UpdateBuildMenusOptions {
        ignore_mods: &ignore,
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_menus(&layout, &options).unwrap();
    assert_eq!(report.mods_scanned, 3);
    assert_eq!(report.menu_patches_applied, 1);
    assert_eq!(report.population_patches_applied, 1);
    assert_eq!(report.menu_ops_applied, 2);
    assert_eq!(report.population_ops_applied, 1);
    // Unrelated product/population actions are filtered out before patching.
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert_modops_valid(&layout.build_menu_path());
    assert_modops_valid(&layout.working_demands_path());
    let menu_text = read_file(&layout.build_menu_path());
    assert!(!menu_text.contains("JUNK TRAILING"));
    let menu_doc = parse_file(&layout.build_menu_path());
    assert_eq!(
        menu_items(&menu_doc, "112790"),
        ["1", "1400000001", "2", "3"]
    );
    let anchor = modops(&menu_doc)
        .into_iter()
        .find(|modop| menu_doc.attr(*modop, "GUID").as_deref() == Some("112790"))
        .unwrap();
    let assets: Vec<_> = menu_doc.descendants_named(anchor, "Asset").collect();
    assert_eq!(assets.len(), 2);
    assert_eq!(
        text_of(&menu_doc, assets[1], &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
    assert_eq!(
        text_of(&menu_doc, assets[1], &["Template"]).as_deref(),
        Some("ProductionChain")
    );
    assert!(!std_guids(&menu_doc).contains(&"1400000002".to_owned()));
    assert!(!menu_items(&menu_doc, "112790").contains(&"1400000003".to_owned()));
    assert!(!menu_items(&menu_doc, "112790").contains(&"999".to_owned()));
    let pop_doc = parse_file(&layout.working_demands_path());
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Mod Pop")
    );
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &[
                "Asset",
                "Values",
                "Standard",
                "PopulationInputs",
                "Item",
                "Product"
            ]
        )
        .as_deref(),
        Some("7")
    );
}

#[test]
fn update_build_menus_only_pop_single_folder_and_ignore() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = update_fixture(&temp);
    let ignore = vec!["_Ignored".to_owned()];
    let options = UpdateBuildMenusOptions {
        ignore_mods: &ignore,
        ..UpdateBuildMenusOptions::default()
    };
    update_menus(&layout, &options).unwrap();
    assert!(
        !menu_items(&parse_file(&layout.build_menu_path()), "112790")
            .contains(&"1400000003".to_owned())
    );

    // ONLYPOP: menu restored from the org snapshot, population still patched.
    let only_pop = UpdateBuildMenusOptions {
        only_pop: true,
        ignore_mods: &ignore,
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_menus(&layout, &only_pop).unwrap();
    assert_eq!(report.menu_patches_applied, 0);
    assert_eq!(report.menu_ops_applied, 0);
    assert_eq!(report.population_ops_applied, 1);
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        base_menu_items()
    );
    let pop_doc = parse_file(&layout.working_demands_path());
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Mod Pop")
    );

    // Single-folder update applies only that mod on top of the existing menu.
    let single = UpdateBuildMenusOptions {
        folder: Some("_MyMod"),
        root_folder: Some(&layout.mods_root),
        ignore_mods: &[],
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_menus(&layout, &single).unwrap();
    assert_eq!(report.mods_scanned, 1);
    assert_eq!(report.menu_patches_applied, 1);
    assert_eq!(report.menu_ops_applied, 2);
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        ["1", "1400000001", "2", "3"]
    );

    // Ignoring the single folder leaves the existing menu untouched.
    let single_ignored = UpdateBuildMenusOptions {
        folder: Some("_MyMod"),
        root_folder: Some(&layout.mods_root),
        ignore_mods: &["_MyMod".to_owned()],
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_menus(&layout, &single_ignored).unwrap();
    assert_eq!(report.mods_scanned, 1);
    assert_eq!(report.menu_patches_applied, 0);
    assert_eq!(
        menu_items(&parse_file(&layout.build_menu_path()), "112790"),
        ["1", "1400000001", "2", "3"]
    );

    // A full rebuild without an original snapshot fails with a structured error.
    let empty_temp = tempfile::TempDir::new().unwrap();
    let empty_layout = temp_layout(&empty_temp);
    assert!(update_menus(&empty_layout, &UpdateBuildMenusOptions::default()).is_err());
}

#[test]
fn existing_working_demands_are_renewed_when_original_menu_is_missing() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let old = r#"<ModOps>
  <ModOp GUID="15000000" Type="Replace" Path="/">
    <Asset>
      <Template>PopulationLevel7</Template>
      <Values>
        <Standard>
          <GUID>15000000</GUID>
          <Name>Old</Name>
          <PopulationInputs>
            <Item><Product>1010200</Product><SupplyWeight>1</SupplyWeight></Item>
          </PopulationInputs>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;
    let population = |guid: &str, product: &str, weight: &str| {
        format!(
            r#"<ModOps>
  <ModOp GUID="{guid}" Type="Replace" Path="/">
    <Asset>
      <Template>PopulationLevel7</Template>
      <Values>
        <Standard>
          <GUID>{guid}</GUID>
          <Name>Game</Name>
          <PopulationInputs>
            <Item><Product>{product}</Product><SupplyWeight>{weight}</SupplyWeight></Item>
          </PopulationInputs>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#
        )
    };
    write_file(&layout.demands_original_path(), old);
    write_file(&layout.working_demands_path(), old);
    let org = layout.editor_files().join("PopulationLevel7/org");
    write_file(
        &org.join("15000000 [Bauern].xml"),
        &population("15000000", "1010200", "4"),
    );
    write_file(
        &org.join("5403 [Artista].xml"),
        &population("5403", "120035", "2"),
    );
    write_file(
        &layout
            .mods_root
            .join("_MyMod")
            .join("data/config/export/main/asset/assets.xml"),
        &population("15000000", "1010200", "7"),
    );

    let result = update_menus(&layout, &UpdateBuildMenusOptions::default());
    assert!(
        result.is_err(),
        "missing original build menu is still reported"
    );
    let text = read_file(&layout.working_demands_path());
    assert!(text.contains("<GUID>5403</GUID>"), "{text}");
    assert!(text.contains("<SupplyWeight>7</SupplyWeight>"), "{text}");
    assert!(!text.contains("<SupplyWeight>4</SupplyWeight>"), "{text}");
    assert!(!text.contains("<SupplyWeight>1</SupplyWeight>"), "{text}");
    let guids = std_guids(&parse_file(&layout.working_demands_path()));
    assert!(guids.contains(&"5403".to_owned()), "{guids:?}");
    assert!(guids.contains(&"15000000".to_owned()), "{guids:?}");
}

#[test]
fn menu_patch_relevant_expands_guid_list_against_base_guids() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(
        &layout.build_menu_path(),
        r#"<ModOps>
  <ModOp GUID="10" Type="Replace" Path="/">
    <Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>10</GUID><Name>Menu 10</Name></Standard>
      <ConstructionCategory><BuildingList><Item><Building>1</Building></Item></BuildingList></ConstructionCategory></Values></Asset>
  </ModOp>
  <ModOp GUID="11" Type="Replace" Path="/">
    <Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>11</GUID><Name>Menu 11</Name></Standard>
      <ConstructionCategory><BuildingList><Item><Building>2</Building></Item></BuildingList></ConstructionCategory></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    write_file(
        &layout
            .mods_root
            .join("_MyMod")
            .join("data/config/export/main/asset/assets.xml"),
        r#"<ModOps>
  <ModOp Type="remove" GUID="999" Path="/Values/ConstructionCategory/BuildingList/Item[Building='1']"/>
  <ModOp Type="replace" GUID="10,11" Path="/Values/Standard/Name"><Name>Renamed Menu</Name></ModOp>
</ModOps>"#,
    );
    let options = UpdateBuildMenusOptions {
        folder: Some("_MyMod"),
        root_folder: Some(&layout.mods_root),
        ignore_mods: &[],
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_menus(&layout, &options).unwrap();
    assert_eq!(report.menu_patches_applied, 1);
    assert_eq!(report.menu_ops_applied, 1);
    assert_eq!(report.ops_skipped_no_match, 1);
    let menu_doc = parse_file(&layout.build_menu_path());
    let names: Vec<String> = menu_doc
        .descendants_named(menu_doc.root(), "Name")
        .filter_map(|node| menu_doc.text_content(node))
        .map(|value| value.trim().to_owned())
        .collect();
    assert_eq!(
        names.iter().filter(|name| *name == "Renamed Menu").count(),
        2
    );
}

#[test]
fn population_patch_relevant_expands_guid_list_against_base_guids() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(
        &layout.working_demands_path(),
        r#"<ModOps>
  <ModOp GUID="5405" Type="Replace" Path="/">
    <Asset><Template>PopulationLevel7</Template><Values><Standard><GUID>5405</GUID><Name>Pop Original</Name>
      <PopulationInputs><Item><Product>1</Product></Item></PopulationInputs></Standard></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    write_file(
        &layout
            .mods_root
            .join("_MyMod")
            .join("data/config/export/main/asset/assets.xml"),
        r#"<ModOps>
  <ModOp Type="remove" GUID="999" Path="/Values/Standard/PopulationInputs/Item[Product='1']"/>
  <ModOp Type="replace" GUID="5405,5406" Path="/Values/Standard/Name"><Name>Renamed Pop</Name></ModOp>
</ModOps>"#,
    );
    let options = UpdateBuildMenusOptions {
        folder: Some("_MyMod"),
        root_folder: Some(&layout.mods_root),
        ignore_mods: &[],
        ..UpdateBuildMenusOptions::default()
    };
    let report = update_menus(&layout, &options).unwrap();
    assert_eq!(report.population_patches_applied, 1);
    assert_eq!(report.population_ops_applied, 1);
    assert_eq!(report.ops_skipped_no_match, 1);
    let pop_doc = parse_file(&layout.working_demands_path());
    assert_eq!(
        text_of(
            &pop_doc,
            modops(&pop_doc)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Renamed Pop")
    );
}
