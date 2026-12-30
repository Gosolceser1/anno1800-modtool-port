use super::*;

// ---------------------------------------------------------------------------
// Modtool mode (-m)
// ---------------------------------------------------------------------------

fn modtool_fixture() -> (Fixture, ModToolTargets) {
    let fixture = Fixture::new();
    let targets = ModToolTargets {
        sibling_root: fixture._temp.path().join("EditorFiles"),
        collection_path: Some(fixture._temp.path().join("bin/collection.xml")),
    };
    (fixture, targets)
}

const MODTOOL_TEMPLATES: [&str; 10] = [
    "RewardPool",
    "ProductionChain",
    "RewardItemPool",
    "ItemEffectTargetPool",
    "PopulationLevel7",
    "ResidenceBuilding7_Colony",
    "Region",
    "Trigger",
    "FeatureUnlock",
    "Product",
];

#[test]
fn modtool_mode_copies_special_templates_and_accumulates_collection() {
    let (fixture, targets) = modtool_fixture();
    let mut options = fixture.options(&MODTOOL_TEMPLATES);
    options.modtool = Some(targets.clone());
    let summary = run_legacy_split(&options).unwrap();
    // 5001..5009 (9), Product 5010, ProductList 6007, BaseAssetGUID 2002.
    assert_eq!(summary.assets_matched, 12);
    assert_eq!(summary.extracted_top_level, 11);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.formatted_files, 11);
    assert_eq!(summary.template_folder_moves, 0);
    assert_eq!(summary.collection_modops, 11);
    assert_eq!(summary.sibling_folder_writes, 12);
    assert_eq!(summary.fixed_dependencies, 0);
    // Product 5010 (merged; its Item VectorElement is removed by FixFile) and
    // ItemEffectTargetPool 5004 (only formatXML removes its VectorElement).
    assert_eq!(summary.ingredients_added, 2);
    assert_eq!(summary.vector_elements_removed, 1);

    let editor = targets.sibling_root.clone();
    let expected_folders = [
        ("RewardPool", "5001 [reward_pool].xml"),
        ("ProductionChain", "5002 [production_chain].xml"),
        ("RewardItemPool", "5003 [reward_item_pool].xml"),
        ("_lEffects", "5004 [effect_pool].xml"),
        ("PopulationLevel7", "5005 [population_level].xml"),
        ("PopulationLevel7/org", "5005 [population_level].xml"),
        ("_lResidents", "5006 [residence_colony].xml"),
        ("_lResidents/org", "5006 [residence_colony].xml"),
        ("_lRegion", "5007 [region_asset].xml"),
        ("_lRegion/org", "5007 [region_asset].xml"),
        ("Trigger", "5008 [trigger_asset].xml"),
        ("FeatureUnlock", "5009 [feature_asset].xml"),
    ];
    for (folder, file) in expected_folders {
        let path = editor.join(folder).join(file);
        assert!(path.is_file(), "missing sibling copy {}", path.display());
    }
    // Ordinary templates and the BaseAssetGUID asset get no sibling copies.
    assert!(!editor.join("Product").exists());
    assert!(!editor.join("BaseAssetGUID").exists());
    assert!(
        !editor
            .join("RewardPool")
            .join("5002 [production_chain].xml")
            .exists()
    );

    // The sibling copy made during extraction is the pre-format document:
    // it still has the Item VectorElement and no Ingredient. The top-level
    // copy was formatted afterwards (VectorElement gone, Ingredient added).
    let sibling_raw = parse_path(&editor.join("_lEffects").join("5004 [effect_pool].xml"));
    let (_, sibling_values) = asset_values(&sibling_raw);
    assert!(has_descendant_named(&sibling_raw, "VectorElement"));
    assert!(
        at(
            &sibling_raw,
            sibling_values,
            &["Cost", "Costs", "Item", "Ingredient"]
        )
        .is_none()
    );

    let out = fixture.out();
    let top_formatted = parse_path(&out.join("5004 [effect_pool].xml"));
    let (_, top_values) = asset_values(&top_formatted);
    assert!(!has_descendant_named(&top_formatted, "VectorElement"));
    assert_eq!(
        text_at(
            &top_formatted,
            top_values,
            &["Cost", "Costs", "Item", "Ingredient"]
        )
        .as_deref(),
        Some("1010017")
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // collection.xml: one ModOp per formatted top-level file, imported after
    // formatting, in sorted filename order.
    let collection_path = targets.collection_path.clone().unwrap();
    assert!(collection_path.is_file());
    let collection_text = fs::read_to_string(&collection_path).unwrap();
    assert!(
        collection_text.starts_with("<ModOps>\r\n  <ModOp "),
        "{collection_text:.80}"
    );
    let collection = parse_path(&collection_path);
    let root = collection.root_element().unwrap();
    let modops: Vec<NodeId> = collection.children_named(root, "ModOp").collect();
    assert_eq!(modops.len(), 11);
    let guids: Vec<String> = modops
        .iter()
        .map(|modop| collection.attr(*modop, "GUID").unwrap().into_owned())
        .collect();
    assert_eq!(
        guids,
        [
            "5001", "5002", "5003", "5004", "5005", "5006", "5007", "5008", "5009", "5010", "6007"
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<String>>()
    );
    for modop in &modops {
        let guid = collection.attr(*modop, "GUID").unwrap().into_owned();
        let has_vector = {
            let mut stack = vec![*modop];
            let mut found = false;
            while let Some(node) = stack.pop() {
                if collection.name(node) == Some("VectorElement") {
                    found = true;
                }
                stack.extend(collection.children(node));
            }
            found
        };
        assert!(
            !has_vector,
            "collection ModOp {guid} still contains a VectorElement"
        );
    }
    // 5004 and 5010 gained Ingredients; the collection holds the formatted
    // ModOps, not the raw sibling copies.
    assert_eq!(
        collection_text
            .matches("<Ingredient>1010017</Ingredient>")
            .count(),
        2
    );
}

#[test]
fn guid_mode_collection_skips_sibling_copies_but_collects_the_formatted_modop() {
    let (fixture, targets) = modtool_fixture();
    let mut options = fixture.options(&["Guildhouse"]);
    options.guid_only = Some("5001".to_owned());
    options.modtool = Some(targets.clone());
    let summary = run_legacy_split(&options).unwrap();
    assert_eq!(summary.assets_scanned, 0);
    assert_eq!(summary.assets_matched, 1);
    assert_eq!(summary.extracted_top_level, 1);
    assert_eq!(summary.formatted_files, 1);
    assert_eq!(summary.collection_modops, 1);
    // -g never calls xmlSaveToFolders, even when -m is active.
    assert_eq!(summary.sibling_folder_writes, 0);
    assert!(!targets.sibling_root.join("RewardPool").exists());
    assert!(fixture.out().join("5001 [reward_pool].xml").is_file());
    let collection = parse_path(targets.collection_path.as_ref().unwrap());
    let root = collection.root_element().unwrap();
    assert_eq!(collection.children_named(root, "ModOp").count(), 1);
}

#[test]
fn modtool_mode_with_template_folders_still_accumulates_collection() {
    let (fixture, targets) = modtool_fixture();
    let mut options = fixture.options(&["RewardPool", "Product"]);
    options.modtool = Some(targets.clone());
    options.template_folders = true;
    let summary = run_legacy_split(&options).unwrap();
    // RewardPool 5001; Product 5010; ProductionChain 5002 and ProductList 6007
    // (both contain "Product"); BaseAssetGUID 2002 is selected but not
    // top-level.
    assert_eq!(summary.assets_matched, 5);
    assert_eq!(summary.extracted_top_level, 4);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1); // 5010 Product
    assert_eq!(summary.formatted_files, 4);
    assert_eq!(summary.template_folder_moves, 4);
    assert_eq!(summary.collection_modops, 4);
    assert_eq!(summary.sibling_folder_writes, 2); // 5001, 5002

    let out = fixture.out();
    // All formatted top-level files were moved after being collected.
    assert!(xml_files_in(&out).is_empty());
    assert_eq!(
        xml_files_in(&out.join("RewardPool")),
        vec!["5001 [reward_pool].xml".to_owned()]
    );
    assert_eq!(
        xml_files_in(&out.join("ProductionChain")),
        vec!["5002 [production_chain].xml".to_owned()]
    );
    assert_eq!(
        xml_files_in(&out.join("Product")),
        vec!["5010 [product].xml".to_owned()]
    );
    assert_eq!(
        xml_files_in(&out.join("ProductList")),
        vec!["6007 [product_list].xml".to_owned()]
    );
    // The sibling copies are separate (pre-format) files under sibling_root.
    assert!(
        targets
            .sibling_root
            .join("RewardPool")
            .join("5001 [reward_pool].xml")
            .is_file()
    );
    assert!(
        targets
            .sibling_root
            .join("ProductionChain")
            .join("5002 [production_chain].xml")
            .is_file()
    );
    assert_eq!(
        xml_files_in(&out.join("BaseAssetGUID")),
        vec!["2002 [derived].xml".to_owned()]
    );

    // Collection still holds the four formatted ModOps, including moved files,
    // and does not include the BaseAssetGUID-only asset.
    let collection = parse_path(targets.collection_path.as_ref().unwrap());
    let root = collection.root_element().unwrap();
    let guids: Vec<String> = collection
        .children_named(root, "ModOp")
        .map(|modop| collection.attr(modop, "GUID").unwrap().into_owned())
        .collect();
    assert_eq!(
        guids,
        vec!["5001", "5002", "5010", "6007"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<String>>()
    );
}

#[test]
fn modtool_mode_honors_custom_u_template_list() {
    // Fixed C# defect: -m used to ignore -u:file and always read the resource
    // list. from_legacy_args now keeps the custom list in modtool mode.
    let (fixture, targets) = modtool_fixture();
    let list_path = fixture._temp.path().join("custom_templates.txt");
    fs::write(&list_path, "RewardPool\nProduct\n").unwrap();
    let args: Vec<String> = [
        fixture.root.to_string_lossy().into_owned(),
        fixture.out().to_string_lossy().into_owned(),
        "english".to_owned(),
        "-m".to_owned(),
        format!("-u:{}", list_path.display()),
    ]
    .to_vec();
    let options = LegacySplitOptions::from_legacy_args(&args, Some(targets.clone())).unwrap();
    assert_eq!(options.templates, TemplateList::File(list_path));
    assert!(options.modtool.is_some());
    let summary = run_legacy_split(&options).unwrap();
    // RewardPool 5001; Product 5010; ProductionChain 5002 and ProductList 6007
    // (substring "Product"); BaseAssetGUID 2002.
    assert_eq!(summary.assets_matched, 5);
    assert_eq!(summary.extracted_top_level, 4);
    assert_eq!(summary.extracted_base_asset, 1);
    assert_eq!(summary.merged_template_assets, 1);
    assert_eq!(summary.formatted_files, 4);
    assert_eq!(summary.collection_modops, 4);
    assert_eq!(summary.sibling_folder_writes, 2); // 5001 RewardPool, 5002 ProductionChain
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    let collection = parse_path(targets.collection_path.as_ref().unwrap());
    let root = collection.root_element().unwrap();
    let guids: Vec<String> = collection
        .children_named(root, "ModOp")
        .map(|modop| collection.attr(modop, "GUID").unwrap().into_owned())
        .collect();
    assert_eq!(
        guids,
        vec!["5001", "5002", "5010", "6007"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<String>>()
    );
    assert!(
        targets
            .sibling_root
            .join("RewardPool")
            .join("5001 [reward_pool].xml")
            .is_file()
    );
    assert!(
        targets
            .sibling_root
            .join("ProductionChain")
            .join("5002 [production_chain].xml")
            .is_file()
    );
}

#[test]
fn modtool_target_validation_rejects_roots_and_non_files() {
    let fixture = Fixture::new();
    let mut options = fixture.options(&["Product"]);
    options.modtool = Some(ModToolTargets {
        sibling_root: PathBuf::from("/"),
        collection_path: Some(fixture._temp.path().join("collection.xml")),
    });
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafeOutputRoot(_)),
        "{error:?}"
    );

    let mut options = fixture.options(&["Product"]);
    options.modtool = Some(ModToolTargets {
        sibling_root: fixture._temp.path().join("EditorFiles"),
        collection_path: Some(fixture._temp.path().join("some-dir")),
    });
    fs::create_dir_all(fixture._temp.path().join("some-dir")).unwrap();
    let error = run_legacy_split(&options).unwrap_err();
    assert!(
        matches!(error, LegacySplitError::UnsafePath(_)),
        "{error:?}"
    );
}
