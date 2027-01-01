use super::*;

// ---------------------------------------------------------------------------
// Template + properties merge and FixFile
// ---------------------------------------------------------------------------

#[test]
fn fixlist_merge_builds_complete_asset_from_template_defaults_and_values() {
    let fixture = Fixture::new();
    let options = fixture.options(&["Guildhouse"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.merged_template_assets, 7);
    assert_eq!(summary.comments_inserted, 0);
    assert_eq!(summary.vector_elements_removed, 0);
    // 1001 (2) + 1010 (2; the third item already has an Ingredient) +
    // 1020 (6) + the template-provided Cost Item of 1002, 1003 and 1004 (1 each).
    assert_eq!(summary.ingredients_added, 13);
    assert_eq!(summary.fixed_dependencies, 0);

    let out = fixture.out();
    let doc = parse_path(&out.join("1001 [guild_origin].xml"));
    assert_eq!(modop_guid(&doc), "1001");
    let (modop, values) = asset_values(&doc);
    // Wrapper shape from C# lines 704-708 / 376.
    assert_eq!(doc.attr(modop, "Type").as_deref(), Some("replace"));
    assert_eq!(doc.attr(modop, "Path").as_deref(), Some("/"));
    let asset = doc.child(modop, "Asset").unwrap();
    assert_eq!(element_names(&doc, asset), vec!["Template", "Values"]);
    assert_eq!(text_at(&doc, values, &["Template"]).as_deref(), None);
    assert_eq!(
        text_at(&doc, asset, &["Template"]).as_deref(),
        Some("Guildhouse")
    );

    // Template properties come first, then missing defaults, then replaced
    // values: Standard = Comments, InfoDescription(0->900001), Version(->custom),
    // BuildNumber(99), GUID(1001), Name(guild_origin).
    let standard = doc.child(values, "Standard").unwrap();
    assert_eq!(
        element_names(&doc, standard),
        vec![
            "Comments",
            "InfoDescription",
            "Version",
            "BuildNumber",
            "GUID",
            "Name"
        ]
    );
    assert_eq!(
        text_at(&doc, standard, &["InfoDescription"]).as_deref(),
        Some("900001")
    );
    assert_eq!(
        text_at(&doc, standard, &["Version"]).as_deref(),
        Some("custom")
    );
    assert_eq!(
        text_at(&doc, standard, &["BuildNumber"]).as_deref(),
        Some("99")
    );
    assert_eq!(text_at(&doc, standard, &["GUID"]).as_deref(), Some("1001"));
    assert_eq!(
        text_at(&doc, standard, &["Name"]).as_deref(),
        Some("guild_origin")
    );
    // Template <Comments /> stays an empty element.
    let comments_node = doc.child(standard, "Comments").unwrap();
    assert_eq!(doc.children(comments_node).count(), 0);

    // Foo: template Bar is replaced from the asset (attributes dropped), Empty
    // is retained from the template, Extra comes from properties defaults.
    let foo = doc.child(values, "Foo").unwrap();
    assert_eq!(element_names(&doc, foo), vec!["Bar", "Empty", "Extra"]);
    assert_eq!(
        text_at(&doc, foo, &["Bar"]).as_deref(),
        Some("original-bar")
    );
    assert!(doc.attrs(doc.child(foo, "Bar").unwrap()).is_empty());
    assert_eq!(
        text_at(&doc, foo, &["Extra"]).as_deref(),
        Some("extra-default")
    );
    assert_eq!(
        text_at(&doc, values, &["OnlyTemplate"]).as_deref(),
        Some("from-template")
    );

    // Building: template AssociatedRegions is replaced; Cost Items are created
    // from the asset, VectorElements removed by FixFile, Ingredients added by
    // formatXML (default table, no Africa region).
    let building = doc.child(values, "Building").unwrap();
    assert_eq!(
        element_names(&doc, building),
        vec!["AssociatedRegions", "Cost"]
    );
    assert_eq!(
        text_at(&doc, building, &["AssociatedRegions"]).as_deref(),
        Some("Colony01")
    );
    let costs = at(&doc, values, &["Building", "Cost", "Costs"]).unwrap();
    let items: Vec<NodeId> = doc.children_named(costs, "Item").collect();
    assert_eq!(items.len(), 2);
    assert_eq!(element_names(&doc, items[0]), vec!["Amount", "Ingredient"]);
    assert_eq!(element_names(&doc, items[1]), vec!["Amount", "Ingredient"]);
    assert_eq!(text_at(&doc, items[0], &["Amount"]).as_deref(), Some("42"));
    assert_eq!(text_at(&doc, items[1], &["Amount"]).as_deref(), Some("43"));
    assert_eq!(
        text_at(&doc, items[0], &["Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert_eq!(
        text_at(&doc, items[1], &["Ingredient"]).as_deref(),
        Some("1010196")
    );
    assert!(!has_descendant_named(&doc, "VectorElement"));
    assert!(!has_descendant_named(&doc, "BaseAssetGUID"));
    // No comments when -c is off.
    let root = doc.root_element().unwrap();
    assert!(
        doc.descendants(root)
            .all(|node| doc.node_kind(node) != Some(NodeKind::Comment))
    );

    // GuildhouseItem is in the fixlist too and uses its own template.
    let item_doc = parse_path(&out.join("4004 [guild_item].xml"));
    let (_, item_values) = asset_values(&item_doc);
    assert_eq!(
        text_at(&item_doc, item_values, &["Item", "Some"]).as_deref(),
        Some("asset-some")
    );
    // Template-only children from Guildhouse must not leak into GuildhouseItem.
    assert!(at(&item_doc, item_values, &["Foo"]).is_none());
    assert_eq!(
        text_at(&item_doc, item_values, &["Standard", "Version"]).as_deref(),
        Some("main")
    );

    // Product is a fixlist template as well.
    let product_doc = parse_path(&out.join("1020 [default_cost].xml"));
    let (_, product_values) = asset_values(&product_doc);
    assert_eq!(
        text_at(
            &product_doc,
            product_values,
            &["Building", "Cost", "Costs", "Item", "Amount"]
        )
        .as_deref(),
        Some("1")
    );
}

#[test]
fn non_fixlist_templates_are_extracted_but_not_merged() {
    let fixture = Fixture::new();
    let options = fixture.options(&["VectorOnly"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_matched, 2); // 6012 + BaseAssetGUID 2002
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 0);
    assert_eq!(summary.formatted_files, 1);
    // formatXML removes both VectorElements (one is outside any Item) and
    // adds the default Ingredient to the now-empty Cost Item.
    assert_eq!(summary.vector_elements_removed, 2);
    assert_eq!(summary.ingredients_added, 1);
    let doc = parse_path(&fixture.out().join("6012 [vector_only].xml"));
    let (_, values) = asset_values(&doc);
    assert!(!has_descendant_named(&doc, "VectorElement"));
    let empty_container = doc.child(values, "VectorContainer").unwrap();
    assert!(doc.children(empty_container).count() == 0);
    assert_eq!(
        text_at(&doc, values, &["Cost", "Costs", "Item", "Ingredient"]).as_deref(),
        Some("1010017")
    );
    assert!(at(&doc, values, &["Cost", "Costs", "Item", "Amount"]).is_none());
    // No template merge happened: only the original Standard fields exist.
    let standard = doc.child(values, "Standard").unwrap();
    assert_eq!(element_names(&doc, standard), vec!["GUID", "Name"]);
}

#[test]
fn format_inserts_africa_or_default_ingredients_and_preserves_existing_ones() {
    let fixture = Fixture::new();
    let options = fixture.options(&["Guildhouse"]);
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.ingredients_added, 13);
    let out = fixture.out();

    // 1010: Africa array; an existing Ingredient is kept and no duplicate is added.
    let africa = parse_path(&out.join("1010 [africa].xml"));
    let (_, values) = asset_values(&africa);
    assert_eq!(
        text_at(&africa, values, &["Building", "AssociatedRegions"]).as_deref(),
        Some("Africa")
    );
    let items: Vec<NodeId> = africa
        .children_named(
            at(&africa, values, &["Building", "Cost", "Costs"]).unwrap(),
            "Item",
        )
        .collect();
    assert_eq!(items.len(), 3);
    let ingredients: Vec<Option<String>> = items
        .iter()
        .map(|item| text_at(&africa, *item, &["Ingredient"]))
        .collect();
    assert_eq!(
        ingredients,
        vec![
            Some("1010017".to_owned()),
            Some("114356".to_owned()),
            Some("999".to_owned())
        ]
    );
    assert!(!has_descendant_named(&africa, "VectorElement"));

    // 1020: default array on Items 1..6; Item 7 gets no Ingredient.
    let default = parse_path(&out.join("1020 [default_cost].xml"));
    let (_, values) = asset_values(&default);
    let items: Vec<NodeId> = default
        .children_named(
            at(&default, values, &["Building", "Cost", "Costs"]).unwrap(),
            "Item",
        )
        .collect();
    assert_eq!(items.len(), 7);
    let ingredients: Vec<Option<String>> = items
        .iter()
        .map(|item| text_at(&default, *item, &["Ingredient"]))
        .collect();
    assert_eq!(
        ingredients,
        vec![
            Some("1010017".to_owned()),
            Some("1010196".to_owned()),
            Some("1010205".to_owned()),
            Some("1010218".to_owned()),
            Some("1010207".to_owned()),
            Some("1010202".to_owned()),
            None,
        ]
    );
    assert_eq!(
        text_at(&default, items[6], &["Amount"]).as_deref(),
        Some("7")
    );
    assert!(!has_descendant_named(&default, "VectorElement"));
}

#[test]
fn format_document_enforces_comment_gating_and_ignores_markup_elements() {
    let xml = r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Name>900001</Name>
      <InfoDescription>900001</InfoDescription>
      <InfoDescription><Nested>900001</Nested></InfoDescription>
      <Text>900002</Text>
      <Item><VectorElement>v</VectorElement><Ingredient>pre</Ingredient></Item>
    </Values></Asset></ModOp></ModOps>"#;
    let mut doc = Document::parse(xml).unwrap();
    let property_names: HashSet<String> = ["InfoDescription", "Text"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let translator: std::collections::HashMap<String, String> = [
        ("900001".to_owned(), "Hello -- World!".to_owned()),
        ("900002".to_owned(), "abc".to_owned()),
    ]
    .into_iter()
    .collect();
    let report = format_document(&mut doc, true, &property_names, &translator).unwrap();
    assert_eq!(report.vector_elements_removed, 1);
    assert_eq!(report.comments_inserted, 1);
    assert_eq!(report.ingredients_added, 0);
    assert_eq!(report.template.as_deref(), Some("T"));

    let (_, values) = asset_values(&doc);
    let info_nodes: Vec<NodeId> = doc.children_named(values, "InfoDescription").collect();
    assert_eq!(info_nodes.len(), 2);
    // First InfoDescription: translated, no markup -> comment inserted after it.
    let next = doc.next_sibling(info_nodes[0]).expect("comment sibling");
    assert_eq!(doc.node_kind(next), Some(NodeKind::Comment));
    assert_eq!(doc.comment(next), Some(" Hello - World "));
    // Second InfoDescription has child markup -> no comment after it.
    let second_next = doc.next_sibling(info_nodes[1]);
    assert!(second_next.is_none_or(|node| doc.node_kind(node) != Some(NodeKind::Comment)));
    // Name is not in the property-name list -> no comment even though translated.
    assert!(
        doc.node_kind(
            doc.next_sibling(doc.child(values, "Name").unwrap())
                .unwrap()
        ) != Some(NodeKind::Comment)
    );
    // Text translation has length 3 -> skipped by the `<= 3` rule.
    assert!(
        doc.node_kind(
            doc.next_sibling(doc.child(values, "Text").unwrap())
                .unwrap()
        ) != Some(NodeKind::Comment)
    );
    // Non-Item VectorElement removed; the pre-existing Ingredient is untouched.
    let item = doc.child(values, "Item").unwrap();
    assert_eq!(element_names(&doc, item), vec!["Ingredient"]);
    assert_eq!(text_at(&doc, item, &["Ingredient"]).as_deref(), Some("pre"));
}

#[test]
fn format_document_emits_comment_for_hyphen_runs() {
    // Fixed C# defect: "A --- B" left `--` after the single Replace pass, so
    // CreateComment threw and the comment was lost (with a stale-comment risk).
    let xml = r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>T</Template><Values><InfoDescription>900001</InfoDescription></Values></Asset></ModOp></ModOps>"#;
    let mut doc = Document::parse(xml).unwrap();
    let property_names: HashSet<String> = ["InfoDescription"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let translator: std::collections::HashMap<String, String> =
        [("900001".to_owned(), "A --- B".to_owned())]
            .into_iter()
            .collect();
    let report = format_document(&mut doc, true, &property_names, &translator).unwrap();
    assert_eq!(report.comments_inserted, 1);
    let (_, values) = asset_values(&doc);
    let info = doc.child(values, "InfoDescription").unwrap();
    let comment = doc.next_sibling(info).expect("comment after element");
    assert_eq!(doc.node_kind(comment), Some(NodeKind::Comment));
    assert_eq!(doc.comment(comment), Some(" A - B "));
}

#[test]
fn find_all_nodes_emits_unique_indexed_paths_and_ignores_whitespace() {
    let xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>9</GUID><Name>n</Name></Standard>
        <Items>
          <Item>
            <Value attr="x">one</Value>
            <VectorElement>v1</VectorElement>
          </Item>
          <Item>
            <Value>two</Value>
            <VectorElement>v2</VectorElement>
          </Item>
        </Items>
      </Values>
      <BaseAssetGUID>base-1</BaseAssetGUID>
    </Asset></ModOp></ModOps>"#;
    let doc = Document::parse(xml).unwrap();
    let root = doc.root_element().unwrap();
    let asset = doc
        .descendants(root)
        .find(|&node| doc.name(node) == Some("Asset"))
        .unwrap();
    let paths = find_all_nodes(&doc, asset);
    // Fixed C# defect: the original findAllNodes re-selected all same-name
    // siblings each recursion, so each of these paths was emitted twice. The
    // port emits every legitimate indexed path exactly once. Whitespace-only
    // text is ignored (the C# DOM had no whitespace nodes).
    let expected = vec![
        "Asset/Template",
        "Asset/Values/Standard/GUID",
        "Asset/Values/Standard/Name",
        "Asset/Values/Items/Item/Value",
        "Asset/Values/Items/Item/VectorElement",
        "Asset/Values/Items/Item[2]/Value",
        "Asset/Values/Items/Item[2]/VectorElement",
        "Asset/BaseAssetGUID",
    ];
    assert_eq!(paths, expected);

    // An asset with no children yields no paths.
    let empty_doc = Document::parse("<Asset></Asset>").unwrap();
    let empty_root = empty_doc.root_element().unwrap();
    assert!(find_all_nodes(&empty_doc, empty_root).is_empty());
}

#[test]
fn fix_file_creates_missing_paths_skips_base_asset_guid_and_removes_item_vectors() {
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>9</GUID><Name>n</Name></Standard>
        <Items>
          <Item>
            <Value attr="x">one</Value>
            <VectorElement>v1</VectorElement>
          </Item>
          <Item>
            <Value>two</Value>
            <VectorElement>v2</VectorElement>
          </Item>
        </Items>
      </Values>
      <BaseAssetGUID>base-1</BaseAssetGUID>
    </Asset></ModOp></ModOps>"#;
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset>
      <Template>Guildhouse</Template>
      <Values>
        <Standard><GUID>0</GUID><Name>old</Name></Standard>
        <Items>
          <Item><Value stale="1">stale</Value></Item>
        </Items>
      </Values>
    </Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    // Unique paths after the findAllNodes fix (the C# recursion would have
    // produced 12 entries here by repeating both Item groups).
    assert_eq!(report.paths, 8);
    assert_eq!(report.paths_skipped, 1); // BaseAssetGUID
    assert_eq!(report.paths_created, 3); // Item/VectorElement, Item[2], Item[2]/VectorElement
    assert_eq!(report.replacements, 7);
    assert_eq!(report.vector_elements_removed, 2);
    assert!(report.guid_attribute_updated);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    assert_eq!(modop_guid(&base), "9");
    let (_, values) = asset_values(&base);
    assert_eq!(
        text_at(&base, values, &["Standard", "GUID"]).as_deref(),
        Some("9")
    );
    assert_eq!(
        text_at(&base, values, &["Standard", "Name"]).as_deref(),
        Some("n")
    );
    let items: Vec<NodeId> = base
        .children_named(at(&base, values, &["Items"]).unwrap(), "Item")
        .collect();
    assert_eq!(items.len(), 2);
    assert_eq!(element_names(&base, items[0]), vec!["Value"]);
    assert_eq!(element_names(&base, items[1]), vec!["Value"]);
    assert_eq!(text_at(&base, items[0], &["Value"]).as_deref(), Some("one"));
    assert_eq!(text_at(&base, items[1], &["Value"]).as_deref(), Some("two"));
    assert!(
        base.attrs(base.child(items[0], "Value").unwrap())
            .is_empty()
    );
    assert!(!has_descendant_named(&base, "BaseAssetGUID"));
    assert!(!has_descendant_named(&base, "VectorElement"));

    // Structural mismatches are reported, never panicked.
    let mut empty_base = Document::parse("<ModOps></ModOps>").unwrap();
    let report = fix_file(&mut empty_base, &fix).unwrap();
    assert!(!report.warnings.is_empty());
    let mut base_without_modop = Document::parse("<ModOps><Other /></ModOps>").unwrap();
    let report = fix_file(&mut base_without_modop, &fix).unwrap();
    assert!(!report.warnings.is_empty());
}

#[test]
fn fix_file_drops_attributes_and_copies_only_inner_text() {
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Keep attr="a">text</Keep>
      <Gone><Child><Deep attr="x">final</Deep></Child></Gone>
    </Values></Asset></ModOp></ModOps>"#;
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Keep attr="old">old</Keep>
    </Values></Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    assert_eq!(report.paths, 3);
    assert_eq!(report.replacements, 3);
    let (_, values) = asset_values(&base);
    let keep = base.child(values, "Keep").unwrap();
    assert!(base.attrs(keep).is_empty());
    assert_eq!(base.text_content(keep).as_deref(), Some("text"));
    assert_eq!(
        text_at(&base, values, &["Gone", "Child", "Deep"]).as_deref(),
        Some("final")
    );
    let deep = at(&base, values, &["Gone", "Child", "Deep"]).unwrap();
    assert!(base.attrs(deep).is_empty());
}

#[test]
fn fix_file_materializes_indexed_siblings_behind_textless_earlier_siblings() {
    // Fixed C# defect: Item[3]/Value on a base with one Item used to create a
    // single new Item (selected by [last()]) and then fail to find Item[3], so
    // "three" was silently lost. The port creates siblings up to ordinal 3.
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Standard><GUID>9</GUID><Name>n</Name></Standard>
      <Items>
        <Item><Empty /></Item>
        <Item><Empty /></Item>
        <Item><Value>three</Value></Item>
      </Items>
    </Values></Asset></ModOp></ModOps>"#;
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Standard><GUID>0</GUID><Name>old_name</Name></Standard>
      <Items><Item><Value>old</Value></Item></Items>
    </Values></Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    // Only Template, Standard/GUID, Standard/Name and Item[3]/Value have text
    // leaves; the two earlier Items have none.
    assert_eq!(report.paths, 4);
    assert_eq!(report.paths_created, 1);
    assert_eq!(report.replacements, 4);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(modop_guid(&base), "9");

    let (_, values) = asset_values(&base);
    assert_eq!(
        text_at(&base, values, &["Standard", "GUID"]).as_deref(),
        Some("9")
    );
    let items: Vec<NodeId> = base
        .children_named(at(&base, values, &["Items"]).unwrap(), "Item")
        .collect();
    assert_eq!(items.len(), 3);
    assert_eq!(text_at(&base, items[0], &["Value"]).as_deref(), Some("old"));
    assert_eq!(base.children(items[1]).count(), 0);
    assert_eq!(
        text_at(&base, items[2], &["Value"]).as_deref(),
        Some("three")
    );
}

#[test]
fn fix_file_takes_modop_guid_from_direct_standard_not_nested_standard() {
    // Fixed C# defect: `//Standard/GUID` could hit the nested Standard first
    // and set the ModOp GUID to WRONG.
    let base_xml = r#"<ModOps><ModOp GUID="0" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Noise><Standard><GUID>WRONG</GUID></Standard></Noise>
      <Standard><GUID>0</GUID><Name>old</Name></Standard>
    </Values></Asset></ModOp></ModOps>"#;
    let fix_xml = r#"<ModOps><ModOp GUID="9" Type="Replace" Path="/"><Asset><Template>T</Template><Values>
      <Standard><GUID>9</GUID><Name>n</Name></Standard>
    </Values></Asset></ModOp></ModOps>"#;
    let mut base = Document::parse(base_xml).unwrap();
    let fix = Document::parse(fix_xml).unwrap();
    let report = fix_file(&mut base, &fix).unwrap();
    assert!(report.guid_attribute_updated);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(modop_guid(&base), "9");
    let (_, values) = asset_values(&base);
    assert_eq!(
        text_at(&base, values, &["Standard", "GUID"]).as_deref(),
        Some("9")
    );
    assert_eq!(
        text_at(&base, values, &["Noise", "Standard", "GUID"]).as_deref(),
        Some("WRONG")
    );
}
