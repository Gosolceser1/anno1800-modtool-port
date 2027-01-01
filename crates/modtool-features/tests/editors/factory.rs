use super::*;

// ---------------------------------------------------------------------------
// Factory index / GETOUTPUT / tiers
// ---------------------------------------------------------------------------

fn chain_selection(
    moderate: bool,
    colony: bool,
    arctic: bool,
    participants: usize,
) -> ChainSelection {
    ChainSelection {
        regions: RegionSet {
            moderate,
            colony01: colony,
            arctic,
            ..RegionSet::new()
        },
        participants,
    }
}

/// The game holds objects the tool does not support: test buildings such as 668
/// "TreePlanter_GGJ_TEST", which says it makes wood, and later additions such as 132777.
#[test]
fn an_unsupported_object_takes_no_part_in_a_chain() {
    let mut index = FactoryIndex::from_cache_text(
        "1010266->120008\n132777->1010232;133097\n500->120008;133185\n668->1\n501->133097;1\n",
        "120008->1010266;668\n133185->132777\n1010196->1010267\n133097->700\n",
        "",
    );
    index.keep_supported(|guid| !["668", "132777", "133097"].contains(&guid));
    // The test planter makes no wood any more; the lumberjack stays.
    assert_eq!(
        index.outputs.get("120008"),
        Some(&vec!["1010266".to_owned()])
    );
    // A good whose only maker is unsupported has none; an unsupported good has none.
    assert_eq!(index.outputs.get("133185"), None);
    assert_eq!(index.outputs.get("133097"), None);
    assert_eq!(
        index.outputs.get("1010196"),
        Some(&vec!["1010267".to_owned()])
    );
    // An unsupported building needs nothing, and a building that needs an unsupported
    // good is not followed (44455-44460, 44837-44841).
    assert_eq!(index.inputs.get("668"), None);
    assert_eq!(index.inputs.get("132777"), None);
    assert_eq!(index.inputs.get("501"), None);
    assert_eq!(
        index.inputs.get("1010266"),
        Some(&vec!["120008".to_owned()])
    );
    assert_eq!(
        index.inputs.get("500"),
        Some(&vec!["120008".to_owned(), "133185".to_owned()])
    );
}

#[test]
fn factory_index_from_cache_and_assets() {
    let index = FactoryIndex::from_cache_text(
        "100->1;2\n200->3\nbad-line\n",
        "1->10;20\n2->30\n10->40;40\n",
        "10->Moderate\n",
    );
    assert_eq!(
        index.inputs.get("100"),
        Some(&vec!["1".to_owned(), "2".to_owned()])
    );
    assert_eq!(index.inputs.get("200"), Some(&vec!["3".to_owned()]));
    assert_eq!(
        index.outputs.get("1"),
        Some(&vec!["10".to_owned(), "20".to_owned()])
    );
    assert_eq!(index.outputs.get("2"), Some(&vec!["30".to_owned()]));
    // Duplicate factories in one output list are de-duplicated like DOREFRESH.
    assert_eq!(index.outputs.get("10"), Some(&vec!["40".to_owned()]));

    let xml = format!("<AssetList>{}{}</AssetList>", SYNTH_FACTORY, SYNTH_SLOT);
    let doc = parse(&xml);
    let from_assets = FactoryIndex::from_document(&doc);
    assert_eq!(
        from_assets.outputs.get("120032"),
        Some(&vec!["1400000200".to_owned()])
    );
    assert_eq!(
        from_assets.outputs.get("1010226"),
        Some(&vec!["1400000300".to_owned()])
    );
    assert_eq!(
        from_assets.inputs.get("1400000200"),
        Some(&vec!["1010236".to_owned(), "1591".to_owned()])
    );
    assert_eq!(
        from_assets.inputs.get("1400000300"),
        Some(&vec!["1591".to_owned()])
    );
    assert_eq!(
        from_assets.regions.get("1400000200").map(String::as_str),
        Some("Moderate")
    );
}

#[test]
fn get_output_region_participant_and_special_cases() {
    let mut index = FactoryIndex::new();
    index.outputs.insert(
        "P1".to_owned(),
        vec!["A1".to_owned(), "A2".to_owned(), "A3".to_owned()],
    );
    index.regions.insert("A1".to_owned(), "Moderate".to_owned());
    index.regions.insert("A2".to_owned(), "Arctic".to_owned());
    index
        .regions
        .insert("A3".to_owned(), "Moderate;Colony01".to_owned());
    index.outputs.insert(
        "P2".to_owned(),
        vec![
            "124737".to_owned(),
            "124738".to_owned(),
            "124739".to_owned(),
            "2000006000".to_owned(),
            "24652".to_owned(),
            "24657".to_owned(),
            "24658".to_owned(),
            "F1".to_owned(),
        ],
    );
    index.regions.insert("F1".to_owned(), "Arctic".to_owned());
    for permit in ["24652", "24657", "24658"] {
        index.regions.insert(permit.to_owned(), "Arctic".to_owned());
    }
    index
        .outputs
        .insert("P3".to_owned(), vec!["1010304".to_owned()]);
    index
        .regions
        .insert("1010304".to_owned(), "Moderate".to_owned());
    index
        .outputs
        .insert("P4".to_owned(), vec!["1010298".to_owned()]);
    index
        .regions
        .insert("1010298".to_owned(), "Moderate".to_owned());
    index.outputs.insert("EMPTY".to_owned(), Vec::new());

    assert_eq!(
        get_output(&index, "P1", &chain_selection(true, false, false, 0)).as_deref(),
        Some("A1")
    );
    assert_eq!(
        get_output(&index, "P1", &chain_selection(false, false, true, 0)).as_deref(),
        Some("A2")
    );
    assert_eq!(
        get_output(&index, "P1", &chain_selection(false, true, false, 0)).as_deref(),
        Some("A3")
    );
    // No region ticked: the first candidate is kept.
    assert_eq!(
        get_output(&index, "P1", &chain_selection(false, false, false, 0)).as_deref(),
        Some("A1")
    );
    // Special GUIDs are skipped when another candidate matches; without a
    // matching region the initial first candidate (124737) is returned.
    assert_eq!(
        get_output(&index, "P2", &chain_selection(false, false, true, 0)).as_deref(),
        Some("F1")
    );
    assert_eq!(
        get_output(&index, "P2", &chain_selection(false, false, false, 0)).as_deref(),
        Some("124737")
    );
    // Coal mine participant swap (48554-48558).
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 0)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 1)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 2)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 4)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P3", &chain_selection(true, false, false, 5)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P4", &chain_selection(true, false, false, 0)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "P4", &chain_selection(true, false, false, 2)).as_deref(),
        Some("1010304")
    );
    assert_eq!(
        get_output(&index, "P4", &chain_selection(true, false, false, 5)).as_deref(),
        Some("1010298")
    );
    assert_eq!(
        get_output(&index, "UNKNOWN", &chain_selection(true, false, false, 0)),
        None
    );
    assert_eq!(
        get_output(&index, "EMPTY", &chain_selection(true, false, false, 0)),
        None
    );
}

fn tier_index() -> FactoryIndex {
    let mut index = FactoryIndex::new();
    for (product, factory) in [
        ("1001", "2001"),
        ("1002", "2002"),
        ("1003", "2003"),
        ("1004", "2004"),
        ("1005", "2005"),
        ("1006", "2006"),
    ] {
        index
            .outputs
            .insert(product.to_owned(), vec![factory.to_owned()]);
        index
            .regions
            .insert(factory.to_owned(), "Moderate".to_owned());
    }
    index.inputs.insert(
        "2001".to_owned(),
        vec!["1002".to_owned(), "1004".to_owned()],
    );
    index
        .inputs
        .insert("2002".to_owned(), vec!["1003".to_owned()]);
    index
        .inputs
        .insert("2004".to_owned(), vec!["1005".to_owned()]);
    index
        .inputs
        .insert("2005".to_owned(), vec!["1006".to_owned()]);
    index
}

#[test]
fn recurse_tiers_builds_depth_limited_tree_and_marks_overflow() {
    let index = tier_index();
    let selection = chain_selection(true, false, false, 0);
    // Depth 2 over 2001's inputs 1002;1004:
    //   1002 -> 2002 -> inputs 1003 -> 2003 (no further inputs)
    //   1004 -> 2004 -> inputs 1005 -> 2005 -> inputs 1006 -> 2006 would be
    //   depth 4: overflow.
    let outcome = recurse_tiers(&index, "1002;1004", 2, &selection);
    assert!(outcome.overflow, "depth 4 must set $FLCHAINOVERFLOW");
    let level = outcome.level.expect("depth 2 level");
    assert_eq!(level.depth, 2);
    assert_eq!(level.items.len(), 2);
    assert_eq!(level.items[0].building, "2002");
    let child = level.items[0].children.as_ref().expect("2002 child level");
    assert_eq!(child.depth, 3);
    assert_eq!(child.items.len(), 1);
    assert_eq!(child.items[0].building, "2003");
    // 2003 has no ODICTINPUTS entry: no Tier4 is attempted.
    assert!(child.items[0].children.is_none());
    assert_eq!(level.items[1].building, "2004");
    let child = level.items[1].children.as_ref().expect("2004 child level");
    assert_eq!(child.items.len(), 1);
    assert_eq!(child.items[0].building, "2005");
    assert!(child.items[0].children.is_none());
    // Depth > 3 emits nothing and flags overflow.
    let overflow = recurse_tiers(&index, "1005", 4, &selection);
    assert!(overflow.level.is_none());
    assert!(overflow.overflow);
    // Non-positive/non-numeric producers are skipped (Int($DICTOUT) > 0).
    let mut weird = FactoryIndex::new();
    weird.outputs.insert(
        "p".to_owned(),
        vec!["abc".to_owned(), "0".to_owned(), "55".to_owned()],
    );
    weird.regions.insert("55".to_owned(), "Moderate".to_owned());
    let level = recurse_tiers(&weird, "p", 2, &selection);
    assert!(!level.overflow);
    let items = level.level.unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].building, "55");
}

#[test]
fn create_tiers_follows_the_producers() {
    let index = tier_index();
    let selection = chain_selection(true, false, false, 0);
    // Input 1002 -> producer 2002 -> inputs 1003 -> 2003 (no further inputs).
    let outcome = create_tiers(&index, "1002", "", &selection);
    assert!(!outcome.overflow);
    assert_eq!(outcome.recipe.branches.len(), 1);
    let branch = &outcome.recipe.branches[0];
    assert_eq!(branch.building, "2002");
    assert!(branch.tier2_emitted);
    assert_eq!(
        branch.tier2,
        vec![Tier2Branch {
            building: "2003".to_owned(),
            tier3: Vec::new(),
            tier3_emitted: false,
        }]
    );
    // Empty inputs / unknown inputs yield an empty recipe.
    let empty = create_tiers(&index, "", "", &selection);
    assert!(empty.recipe.branches.is_empty());
}

#[test]
fn fix_main_factory_compares_whole_guids() {
    let mut index = FactoryIndex::new();
    index
        .outputs
        .insert("P".to_owned(), vec!["F1".to_owned(), "F2".to_owned()]);
    index.outputs.insert(
        "LONG".to_owned(),
        vec!["1400000001".to_owned(), "1400000002".to_owned()],
    );
    assert_eq!(fix_main_factory("P", "F1", &index, true), None);
    assert_eq!(fix_main_factory("P", "F2", &index, true), None);
    assert_eq!(fix_main_factory("P", "F3", &index, true), Some(false));
    assert_eq!(fix_main_factory("NEW", "F1", &index, true), Some(true));
    assert_eq!(fix_main_factory("P", "F3", &index, false), None);
    assert_eq!(fix_main_factory("", "F3", &index, true), None);
    // Exact token membership, not StringInStr substring.
    assert_eq!(
        fix_main_factory("LONG", "140000000", &index, true),
        Some(false)
    );
}

#[test]
fn refresh_tab_residents_guards_division_and_rounds() {
    assert_eq!(refresh_tab_residents(5, "2", "10"), Some(100));
    assert_eq!(refresh_tab_residents(1, "1", "3"), Some(33));
    assert_eq!(refresh_tab_residents(1, "1", "8"), Some(13)); // 12.5 -> 13
    assert_eq!(refresh_tab_residents(0, "1", "10"), Some(0));
    assert_eq!(refresh_tab_residents(5, "0", "10"), None);
    assert_eq!(refresh_tab_residents(5, "-2", "10"), None);
    assert_eq!(refresh_tab_residents(5, "2", "0"), None);
    assert_eq!(refresh_tab_residents(5, "", ""), None);
    // Int() semantics on text controls.
    assert_eq!(refresh_tab_residents(5, "2.9", "10"), Some(100));
}
