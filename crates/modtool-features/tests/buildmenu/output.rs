use super::*;

// ---------------------------------------------------------------------------
// Output generation (OUTPUTBUILDMENU / OUTPUTPOOLLISTS / OUTPUTPRODUCTIONCHAIN)
// ---------------------------------------------------------------------------

#[test]
fn output_build_menu_writes_modops_and_menu_string() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    let mut list = BuildMenuList::new();
    list.add_row(BuildMenuRow {
        menu_name: "Beta".to_owned(),
        position_label: "replace".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "1400000001".to_owned(),
        position_id: "1400000002".to_owned(),
        mode: InsertMode::Replace,
        emergency_position: 3,
    });
    list.add_row(BuildMenuRow {
        menu_name: "Alpha".to_owned(),
        position_label: "before".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "112790".to_owned(),
        position_id: "777".to_owned(),
        mode: InsertMode::Before,
        emergency_position: 2,
    });
    list.add_row(BuildMenuRow {
        menu_name: "Gamma".to_owned(),
        position_label: "after".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "112791".to_owned(),
        position_id: "778".to_owned(),
        mode: InsertMode::After,
        emergency_position: 0,
    });
    assert_eq!(
        list.rows
            .iter()
            .map(|row| row.menu_name.as_str())
            .collect::<Vec<_>>(),
        ["Alpha", "Beta", "Gamma"]
    );
    let output = output_build_menu(&list, "1400000005", Some("1400000009"), &layout).unwrap();
    assert_eq!(output.rows_written, 3);
    assert_eq!(
        output.menu_string,
        "prev;112790;777;2;replace;1400000001;1400000002;3;next;112791;778;1"
    );
    let wrapped_output = format!("<ModOps>{}</ModOps>", output.xml);
    let checked = modtool_mods::ModOpsDocument::parse(&wrapped_output).unwrap();
    assert!(
        !checked.has_errors(),
        "OUTPUTBUILDMENU fragment errors: {:?}",
        checked.issues()
    );
    let xml_doc = parse_text(&wrapped_output);
    let ops = modops(&xml_doc);
    assert_eq!(ops.len(), 5);
    // Row Alpha: original menu + chain GUID => chain GUID is inserted.
    assert_eq!(
        xml_doc.attr(ops[0], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(xml_doc.attr(ops[0], "GUID").as_deref(), Some("112790"));
    assert_eq!(
        xml_doc.attr(ops[0], "Path").as_deref(),
        Some(
            r#"/Values/ConstructionCategory/BuildingList/Item[Building='777' or (position()=2 and (not(../Item[Building='777'])))]"#
        )
    );
    assert_eq!(
        text_of(&xml_doc, ops[0], &["Item", "Building"]).as_deref(),
        Some("1400000009")
    );
    // Row Beta: mod menu => object GUID; replace emits the three-op sequence.
    assert_eq!(
        xml_doc.attr(ops[1], "Type").as_deref(),
        Some("addPrevSibling")
    );
    assert_eq!(xml_doc.attr(ops[1], "GUID").as_deref(), Some("1400000001"));
    assert_eq!(
        text_of(&xml_doc, ops[1], &["Item", "Building"]).as_deref(),
        Some("1400000005")
    );
    assert_eq!(
        xml_doc.attr(ops[2], "Path").as_deref(),
        Some("/Values/ConstructionCategory/BuildingList/Item[1]")
    );
    assert_eq!(
        text_of(&xml_doc, ops[2], &["Item", "Building"]).as_deref(),
        Some("1400000002")
    );
    assert_eq!(xml_doc.attr(ops[3], "Type").as_deref(), Some("remove"));
    assert_eq!(
        xml_doc.attr(ops[3], "Path").as_deref(),
        Some("/Values/ConstructionCategory/BuildingList/Item[Building='1400000002']")
    );
    // Row Gamma: emergency position 0 becomes 1; original menu => chain GUID.
    assert_eq!(
        xml_doc.attr(ops[4], "Type").as_deref(),
        Some("addNextSibling")
    );
    assert_eq!(xml_doc.attr(ops[4], "GUID").as_deref(), Some("112791"));
    assert_eq!(
        xml_doc.attr(ops[4], "Path").as_deref(),
        Some(
            r#"/Values/ConstructionCategory/BuildingList/Item[Building='778' or (position()=1 and (not(../Item[Building='778'])))]"#
        )
    );
    assert_eq!(
        text_of(&xml_doc, ops[4], &["Item", "Building"]).as_deref(),
        Some("1400000009")
    );
    assert!(output.xml.contains("<!-- Build Menu -->"));
    assert!(
        output
            .xml
            .contains("<!-- replace building: first add object BEFORE building")
    );

    // Replace row whose position equals the effective object emits nothing.
    let mut skipped = BuildMenuList::new();
    skipped.add_row(BuildMenuRow {
        menu_name: "Same".to_owned(),
        position_label: "replace".to_owned(),
        object_name: "Obj".to_owned(),
        menu_id: "1400000001".to_owned(),
        position_id: "1400000005".to_owned(),
        mode: InsertMode::Replace,
        emergency_position: 1,
    });
    let output = output_build_menu(&skipped, "1400000005", None, &layout).unwrap();
    assert_eq!(output.rows_written, 0);
    assert!(output.xml.is_empty());
    assert!(output.menu_string.is_empty());
}

#[test]
fn output_pool_lists_formats_targets() {
    let rows = vec![
        PoolListRow {
            name: "A".to_owned(),
            guid: "101".to_owned(),
        },
        PoolListRow {
            name: "B".to_owned(),
            guid: "102".to_owned(),
        },
    ];
    let output = output_pool_lists(&rows, "1400000001").unwrap();
    assert_eq!(
        output,
        "<ModOp Type=\"add\" GUID='101,102' Path=\"/Values/ItemEffectTargetPool/EffectTargetGUIDs\">\n<!-- Pool Lists -->\n<Item>\n<GUID>1400000001</GUID>\n</Item>\n</ModOp>\n"
    );
    assert!(output_pool_lists(&[], "1400000001").is_none());
    let blank = vec![PoolListRow {
        name: "A".to_owned(),
        guid: String::new(),
    }];
    assert!(output_pool_lists(&blank, "1400000001").is_none());
    assert!(output_pool_lists(&rows, "").is_none());
    let parsed = parse_text(&format!("<ModOps>{output}</ModOps>"));
    assert_eq!(modops(&parsed).len(), 1);
}

fn chain_template(add: bool) -> String {
    let header = if add {
        r#"<ModOp GUID="500029" Type="addNextSibling">"#
    } else {
        r#"<ModOp GUID="@guid" Type="replace" Path="/">"#
    };
    format!(
        r#"{header}
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard>
          <GUID>@guid</GUID>
          <Name>production chain</Name>
          <IconFilename>@icon</IconFilename>
        </Standard>
        <ProductionChain>
          <Building>@building</Building>
          @tiers
        </ProductionChain>
        <Text><LocaText><English><Text>chain</Text><Status>Exported</Status><ExportCount>2</ExportCount></English></LocaText><LineID>14906</LineID></Text>
      </Values>
    </Asset>
  </ModOp>"#
    )
}

fn tier_fixture() -> FactoryTierData {
    FactoryTierData {
        branches: vec![
            Tier1Branch {
                building: "10".to_owned(),
                tier2: vec![
                    Tier2Branch {
                        building: "20".to_owned(),
                        tier3: vec!["30".to_owned(), "31".to_owned()],
                    },
                    Tier2Branch {
                        building: "21".to_owned(),
                        tier3: vec![],
                    },
                ],
            },
            Tier1Branch {
                building: "11".to_owned(),
                tier2: vec![],
            },
            Tier1Branch {
                building: "12".to_owned(),
                tier2: vec![Tier2Branch {
                    building: "22".to_owned(),
                    tier3: vec!["32".to_owned()],
                }],
            },
        ],
    }
}

#[test]
fn a_chain_template_with_another_type_spelling_gives_the_documented_one() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(
        &layout.res_dir().join("chain_add.xml"),
        &chain_template(true).replace("addNextSibling", "AddNextSibling"),
    );
    let names = NameTable::from_pairs([("1400000002", "Goods")]);
    let tiers = FactoryTierData::default();
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "data/modgraphics/icons/icon_goods.png",
            object_guid: "1400000002",
            chain_guid: "1400000009",
            tiers: &tiers,
        },
        &names,
        &mut || Ok("1400000999".to_owned()),
    )
    .unwrap();
    assert!(
        outcome.modop_xml.contains(r#"Type="addNextSibling""#),
        "{}",
        outcome.modop_xml
    );
    let written = fs::read_to_string(&outcome.t_all_file).unwrap();
    assert!(written.contains(r#"Type="addNextSibling""#), "{written}");
    assert!(!written.contains("AddNextSibling"), "{written}");
}

#[test]
fn output_production_chain_templates_tiers_and_guid_allocation() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_layout(&temp);
    write_file(
        &layout.res_dir().join("chain_add.xml"),
        &chain_template(true),
    );
    write_file(
        &layout.res_dir().join("chain_replace.xml"),
        &chain_template(false),
    );
    let names = NameTable::from_pairs([
        ("1400000002", "Goods"),
        ("112700", "Old Goods"),
        ("10", "Wood"),
        ("20", "Planks"),
        ("30", "Logs"),
        ("31", "Timber"),
        ("11", "Iron"),
    ]);
    let tiers = tier_fixture();

    // New chain GUID (>= base) -> chain_add.xml, tiers rendered with comments.
    let mut allocated = 0usize;
    let mut allocator = || {
        allocated += 1;
        Ok("1400000999".to_owned())
    };
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "data/modgraphics/icons/icon_goods.png",
            object_guid: "1400000002",
            chain_guid: "1400000009",
            tiers: &tiers,
        },
        &names,
        &mut allocator,
    )
    .unwrap();
    assert_eq!(outcome.chain_guid, "1400000009");
    assert_eq!(outcome.template, "chain_add.xml");
    assert_eq!(allocated, 0);
    assert_modops_valid(&outcome.t_all_file);
    assert_eq!(
        outcome.t_all_file.file_name().unwrap().to_string_lossy(),
        "1400000009 [ PC Goods_MOD].xml"
    );
    assert!(outcome.t_all_file.exists());
    let wrapped = read_file(&outcome.t_all_file);
    assert!(wrapped.starts_with("<ModOps>"));
    let doc = parse_text(&wrapped);
    let ops = modops(&doc);
    assert_eq!(ops.len(), 1);
    assert_eq!(doc.attr(ops[0], "GUID").as_deref(), Some("500029"));
    assert_eq!(doc.attr(ops[0], "Type").as_deref(), Some("addNextSibling"));
    assert_eq!(
        text_of(&doc, ops[0], &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("1400000009")
    );
    assert_eq!(
        text_of(
            &doc,
            ops[0],
            &["Asset", "Values", "Standard", "IconFilename"]
        )
        .as_deref(),
        Some("data/modgraphics/icons/icon_goods.png")
    );
    let chain = doc
        .find_path(ops[0], &["Asset", "Values", "ProductionChain"])
        .unwrap();
    assert_eq!(
        text_of(&doc, chain, &["Building"]).as_deref(),
        Some("1400000002")
    );
    let tier1 = doc.find_path(chain, &["Tier1"]).unwrap();
    let t1_items = child_elements(&doc, tier1, "Item");
    assert_eq!(
        t1_items.len(),
        2,
        "only two branches fit the factory editor"
    );
    assert_eq!(
        text_of(&doc, t1_items[0], &["Building"]).as_deref(),
        Some("10")
    );
    assert_eq!(
        text_of(&doc, t1_items[1], &["Building"]).as_deref(),
        Some("11")
    );
    let comments: Vec<String> = doc
        .children(t1_items[0])
        .filter_map(|child| doc.comment(child).map(str::to_owned))
        .collect();
    assert_eq!(comments, vec!["Wood"]);
    let t2 = child_elements(&doc, t1_items[0], "Tier2");
    assert_eq!(t2.len(), 1);
    let t2_items = child_elements(&doc, t2[0], "Item");
    assert_eq!(t2_items.len(), 2);
    let t3 = child_elements(&doc, t2_items[0], "Tier3");
    assert_eq!(t3.len(), 1);
    let t3_items = child_elements(&doc, t3[0], "Item");
    assert_eq!(t3_items.len(), 2);
    assert_eq!(
        text_of(&doc, t3_items[0], &["Building"]).as_deref(),
        Some("30")
    );
    assert_eq!(
        text_of(&doc, t3_items[1], &["Building"]).as_deref(),
        Some("31")
    );
    let t3_comments: Vec<String> = doc
        .children(t3_items[0])
        .filter_map(|child| doc.comment(child).map(str::to_owned))
        .collect();
    assert_eq!(t3_comments, vec!["Logs"]);
    assert!(!outcome.modop_xml.contains("@icon"));
    assert!(!outcome.modop_xml.contains("@building"));
    assert!(!outcome.modop_xml.contains("@guid"));
    assert!(!outcome.modop_xml.contains("@tiers"));

    // Object GUID == chain GUID: allocate first, then choose chain_add (fix).
    let mut allocator = || {
        allocated += 1;
        Ok("1400000100".to_owned())
    };
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "icon.png",
            object_guid: "112700",
            chain_guid: "112700",
            tiers: &FactoryTierData::default(),
        },
        &names,
        &mut allocator,
    )
    .unwrap();
    assert_eq!(allocated, 1);
    assert_eq!(outcome.chain_guid, "1400000100");
    assert_eq!(outcome.template, "chain_add.xml");
    let doc = parse_text(&read_file(&outcome.t_all_file));
    assert_eq!(doc.attr(modops(&doc)[0], "GUID").as_deref(), Some("500029"));
    assert_eq!(
        outcome.t_all_file.file_name().unwrap().to_string_lossy(),
        "1400000100 [ PC Old Goods_MOD].xml"
    );
    // Empty tier data: the @tiers placeholder is removed and no Tier1 is emitted.
    assert!(doc.descendants_named(doc.root(), "Tier1").next().is_none());

    // Distinct original GUIDs: chain_replace.xml with Type=replace.
    let mut allocator = || -> Result<String, modtool_features::buildmenu::BuildMenuError> {
        panic!("allocator must not be called for distinct GUIDs")
    };
    let outcome = output_production_chain(
        &layout,
        &ProductionChainExport {
            icon: "data/icon.png",
            object_guid: "112700",
            chain_guid: "112701",
            tiers: &tiers,
        },
        &names,
        &mut allocator,
    )
    .unwrap();
    assert_eq!(outcome.template, "chain_replace.xml");
    let doc = parse_text(&read_file(&outcome.t_all_file));
    let op = modops(&doc)[0];
    assert_eq!(doc.attr(op, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(op, "Path").as_deref(), Some("/"));
    assert_eq!(doc.attr(op, "GUID").as_deref(), Some("112701"));
    assert_eq!(
        text_of(&doc, op, &["Asset", "Values", "Standard", "GUID"]).as_deref(),
        Some("112701")
    );

    // Missing template is reported as a structured error.
    let missing_layout = temp_layout(&tempfile::TempDir::new().unwrap());
    let error = output_production_chain(
        &missing_layout,
        &ProductionChainExport {
            icon: "i",
            object_guid: "112700",
            chain_guid: "112701",
            tiers: &tiers,
        },
        &names,
        &mut allocator,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        modtool_features::buildmenu::BuildMenuError::Missing(_)
    ));
}

#[test]
fn render_tier_data_sanitizes_comments() {
    let names = NameTable::from_pairs([("10", "A--B-"), ("20", "T2")]);
    let tiers = FactoryTierData {
        branches: vec![Tier1Branch {
            building: "10".to_owned(),
            tier2: vec![Tier2Branch {
                building: "20".to_owned(),
                tier3: vec![],
            }],
        }],
    };
    let xml = render_tier_data(&tiers, &names).unwrap();
    let doc = parse_text(&xml);
    let item = child_elements(&doc, doc.root_element().unwrap(), "Item")[0];
    let comments: Vec<String> = doc
        .children(item)
        .filter_map(|child| doc.comment(child).map(str::to_owned))
        .collect();
    assert_eq!(comments, vec!["A- -B- "]);
    assert!(xml.contains("<Tier1>"));
    assert!(xml.contains("<Tier2>"));
    assert!(xml.contains("<Building>10</Building>"));
    assert!(xml.contains("<Building>20</Building>"));
    assert!(!xml.contains("<Tier3>"));
}
