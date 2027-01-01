use super::*;

// ---------------------------------------------------------------------------
// In-process ModOp patcher
// ---------------------------------------------------------------------------

#[test]
fn apply_menu_modops_inserts_new_assets_and_items() {
    let mut base = parse_text(base_menu_xml());
    let patch = parse_text(
        r#"<ModOps>
  <ModOp Type="addnextsibling" GUID="112790">
    <Asset><Template>ProductionChain</Template><Values><Standard><GUID>1400000001</GUID><Name>Chain</Name></Standard>
      <ProductionChain><Building>500</Building></ProductionChain></Values></Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2 or (position()=2 and (not(../Item[Building='2'])))]">
    <Item><Building>1400000001</Building></Item>
  </ModOp>
  <ModOp Type="addNextSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=3 or (position()=3 and (not(../Item[Building='3'])))]">
    <Item><Building>1400000002</Building></Item>
  </ModOp>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 3);
    assert_eq!(report.ops_applied, 3);
    assert_eq!(report.asset_ops_applied, 1);
    assert_eq!(report.path_ops_applied, 2);
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert_eq!(
        menu_items(&base, "112790"),
        ["1", "1400000001", "2", "3", "1400000002"]
    );
    let anchor = modops(&base)
        .into_iter()
        .find(|modop| base.attr(*modop, "GUID").as_deref() == Some("112790"))
        .unwrap();
    let assets: Vec<_> = base.descendants_named(anchor, "Asset").collect();
    assert_eq!(assets.len(), 2);
    assert_eq!(
        text_of(&base, assets[1], &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000001")
    );
}

#[test]
fn apply_menu_modops_fallback_replace_remove_and_whole_asset() {
    let mut base = parse_text(base_menu_xml());
    // Fallback position is used when the position building is absent.
    let fallback = parse_text(
        r#"<ModOps><ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=99 or (position()=2 and (not(../Item[Building='99'])))]"><Item><Building>1400000009</Building></Item></ModOp></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &fallback);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["1", "1400000009", "2", "3"]);

    // Path replace swaps an Item node in place.
    let replace_item = parse_text(
        r#"<ModOps><ModOp Type="Replace" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2]"><Item><Building>77</Building></Item></ModOp></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &replace_item);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["1", "1400000009", "77", "3"]);

    // Path remove deletes the matched Item.
    let remove = parse_text(
        r#"<ModOps><ModOp Type="remove" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building='1']"/></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &remove);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["1400000009", "77", "3"]);

    // Whole-asset Replace by GUID.
    let replace_asset = parse_text(
        r#"<ModOps><ModOp GUID="112790" Type="replace" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>112790</GUID><Name>Replaced Menu</Name></Standard><ConstructionCategory><BuildingList><Item><Building>9</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp></ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &replace_asset);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(report.asset_ops_applied, 1);
    assert_eq!(menu_items(&base, "112790"), ["9"]);
    assert_eq!(
        text_of(
            &base,
            modops(&base)[0],
            &["Asset", "Values", "Standard", "Name"]
        )
        .as_deref(),
        Some("Replaced Menu")
    );
}

#[test]
fn apply_menu_modops_reports_unsupported_and_missing_targets() {
    let mut base = parse_text(base_menu_xml());
    let patch = parse_text(
        r#"<ModOps>
  <ModOp Type="merge" GUID="112790" Path="/"/>
  <ModOp Type="bogus" GUID="112790" Path="/"/>
  <ModOp Type="addPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[position()=last()]"><Item><Building>5</Building></Item></ModOp>
  <ModOp Type="replace" GUID="999" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>999</GUID></Standard></Values></Asset></ModOp>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 4);
    assert_eq!(report.ops_applied, 0);
    assert_eq!(report.ops_skipped_unsupported, 3);
    assert_eq!(report.ops_skipped_no_match, 1);
    assert_eq!(menu_items(&base, "112790"), ["1", "2", "3"]);
    assert!(report.warnings.len() >= 3);
}

#[test]
fn merge_modops_fragment_wrapped_and_bare() {
    let mut target = parse_text(
        r#"<ModOps><ModOp GUID="1" Type="replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    );
    let count = merge_modops_fragment(
        &mut target,
        r#"<ModOps><ModOp GUID="2" Type="replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>2</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    assert_eq!(count, 1);
    assert_eq!(modops(&target).len(), 2);
    let count = merge_modops_fragment(
        &mut target,
        r#"<ModOp GUID="3" Type="replace" Path="/"><Asset><Template>X</Template><Values><Standard><GUID>3</GUID></Standard></Values></Asset></ModOp>"#,
    )
    .unwrap();
    assert_eq!(count, 1);
    assert_eq!(modops(&target).len(), 3);
    assert_eq!(merge_modops_fragment(&mut target, "   ").unwrap(), 0);
    assert_eq!(modops(&target).len(), 3);
}

#[test]
fn apply_menu_modops_asset_replace_expands_guid_list() {
    let mut base = parse_text(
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
    let patch = parse_text(
        r#"<ModOps>
  <ModOp GUID="10,11" Type="replace" Path="/">
    <Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>999</GUID><Name>Replaced</Name></Standard>
      <ConstructionCategory><BuildingList><Item><Building>9</Building></Item></BuildingList></ConstructionCategory></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 1);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(report.asset_ops_applied, 1);
    assert_eq!(report.ops_skipped_no_match, 0);
    let names: Vec<String> = base
        .descendants_named(base.root(), "Name")
        .filter_map(|node| base.text_content(node))
        .map(|value| value.trim().to_owned())
        .collect();
    assert_eq!(names, ["Replaced", "Replaced"]);
}

#[test]
fn apply_menu_modops_asset_add_siblings_expand_guid_list() {
    let mut base = parse_text(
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
    let patch = parse_text(
        r#"<ModOps>
  <ModOp Type="addNextSibling" GUID="10,11">
    <Asset><Template>ProductionChain</Template><Values><Standard><GUID>998</GUID><Name>Added Next</Name></Standard>
      <ProductionChain><Building>500</Building></ProductionChain></Values></Asset>
  </ModOp>
  <ModOp Type="addPrevSibling" GUID="10,11">
    <Asset><Template>ProductionChain</Template><Values><Standard><GUID>999</GUID><Name>Added Prev</Name></Standard>
      <ProductionChain><Building>501</Building></ProductionChain></Values></Asset>
  </ModOp>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 2);
    assert_eq!(report.ops_applied, 2);
    assert_eq!(report.asset_ops_applied, 2);
    assert_eq!(report.ops_skipped_no_match, 0);
    let count_with_guid = |guid: &str| {
        base.descendants_named(base.root(), "Asset")
            .filter(|asset| {
                text_of(&base, *asset, &["Values", "Standard", "GUID"]).as_deref() == Some(guid)
            })
            .count()
    };
    assert_eq!(count_with_guid("998"), 2);
    assert_eq!(count_with_guid("999"), 2);
}

#[test]
fn old_type_spellings_patch_the_menu_like_canonical_ones() {
    let mut base = parse_text(base_menu_xml());
    let patch = parse_text(
        r#"<ModOps>
  <ModOp Type="Replace" GUID="112790" Path="/"><Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>112790</GUID><Name>Old Spelling</Name></Standard><ConstructionCategory><BuildingList><Item><Building>1</Building></Item><Item><Building>2</Building></Item><Item><Building>3</Building></Item></BuildingList></ConstructionCategory></Values></Asset></ModOp>
  <ModOp Type="AddNextSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=3]"><Item><Building>4</Building></Item></ModOp>
  <ModOp Type="AddPrevSibling" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=1]"><Item><Building>5</Building></Item></ModOp>
  <ModOp Type="Add" GUID="112790" Path="/Values/ConstructionCategory/BuildingList"><Item><Building>6</Building></Item></ModOp>
  <ModOp Type="Remove" GUID="112790" Path="/Values/ConstructionCategory/BuildingList/Item[Building=2]"/>
</ModOps>"#,
    );
    let report = apply_menu_modops(&mut base, &patch);
    assert_eq!(report.ops_seen, 5);
    assert_eq!(report.ops_applied, 5, "{:?}", report.warnings);
    assert_eq!(menu_items(&base, "112790"), ["5", "1", "3", "4", "6"]);
}
