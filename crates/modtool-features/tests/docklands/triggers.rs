use super::*;

// ---------------------------------------------------------------------------
// Goods grid (GOODSINFOGET / GOODSINFOSET)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Trigger definition parsing (TRIGGERINFO / SETTRADETRIGGER data)
// ---------------------------------------------------------------------------

#[test]
fn trigger_info_reads_conditions_and_unknown_types() {
    let fixture = Fixture::new();
    let source = fixture.source();
    // AlwaysTrue (no ConditionPlayerCounter).
    let info = trade_trigger_info_from_file(
        &source.join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml"),
    )
    .unwrap();
    assert_eq!(info.type_name, "AlwaysTrue");
    assert_eq!(info.amount, "");
    assert_eq!(info.context, "");
    assert_eq!(info.kind(), TradeTriggerKind::AlwaysTrue);
    assert!(!info.kind().uses_amount());
    assert!(!info.kind().uses_context());

    // ImportedGoodAmount with Context.
    // TRIGGERINFO defaults to AlwaysTrue when no player counter exists, and a
    // missing file is a clear error for the free function.
    assert!(matches!(
        trade_trigger_info_from_file(&source.join("999 [ImportTrader_Missing].xml")),
        Err(DocklandsError::MissingFile(_))
    ));
    let info = TradeTriggerInfo::from_document(
        &Document::parse(
            "<ModOps><Trigger><TriggerCondition><Values/></TriggerCondition></Trigger></ModOps>",
        )
        .unwrap(),
    );
    assert_eq!(info, TradeTriggerInfo::default());
    assert_eq!(
        TradeTriggerInfo::from_document(
            &Document::parse("<Trigger><TriggerCondition><Values><ConditionPlayerCounter><CounterAmount>7</CounterAmount></ConditionPlayerCounter></Values></TriggerCondition></Trigger>")
                .unwrap()
        ),
        TradeTriggerInfo::default(),
        "CounterAmount without PlayerCounter is ignored like TRIGGERINFO"
    );
    let info = TradeTriggerInfo::from_document(
        &Document::parse(
            "<Trigger><TriggerCondition><Values><ConditionPlayerCounter><PlayerCounter>Mystery</PlayerCounter><CounterAmount>7</CounterAmount></ConditionPlayerCounter></Values></TriggerCondition></Trigger>",
        )
        .unwrap(),
    );
    assert_eq!(info.type_name, "Mystery");
    assert!(matches!(info.kind(), TradeTriggerKind::Other(_)));
    assert!(!info.kind().is_supported());
}

// ---------------------------------------------------------------------------
// SAVETRADETRIGGER / SAVENEWTRADETRIGGER / DELETETRIGGER / RESTORETRIGGERS
// ---------------------------------------------------------------------------

#[test]
fn save_trade_trigger_rewrites_only_the_condition() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let trigger_path =
        fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let template_before = read_text(
        &fixture
            .source()
            .join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml"),
    );
    let source_131849 = fixture
        .source()
        .join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let source_before = fs::read(&source_131849).unwrap();

    controller
        .select_trigger(first_trader(131849), false)
        .unwrap();
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "ImportedGoodAmount".to_owned();
        editor.amount = "2500".to_owned();
        editor.context = String::new();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.guid, first_trader(131849));
    assert_eq!(outcome.info.type_name, "ImportedGoodAmount");
    assert_eq!(outcome.info.amount, "2500");
    assert_eq!(
        outcome.info.context, "120008",
        "empty ImportedGoodAmount context defaults to 120008"
    );
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.type_name, "ImportedGoodAmount");
    assert_eq!(editor.amount, "2500");
    assert_eq!(editor.context, "120008");
    assert_eq!(editor.context_text, "Hop");
    assert!(editor.amount_enabled && editor.context_enabled && editor.good_label_enabled);
    assert_eq!(controller.state().selected_trigger, Some(3));

    let doc = parse_file(&trigger_path);
    let trigger = doc
        .descendants_named(doc.root_element().unwrap(), "Trigger")
        .next()
        .unwrap();
    let conditions: Vec<NodeId> = doc.children_named(trigger, "TriggerCondition").collect();
    assert_eq!(
        conditions.len(),
        1,
        "existing conditions are replaced, never duplicated"
    );
    let condition = conditions[0];
    assert_eq!(
        doc.child_text(condition, "Template").unwrap().trim(),
        "ConditionPlayerCounter"
    );
    let values = doc.child(condition, "Values").unwrap();
    assert!(doc.child(values, "Condition").is_some());
    let counter = doc.child(values, "ConditionPlayerCounter").unwrap();
    assert_eq!(
        doc.child_text(counter, "PlayerCounter").unwrap().trim(),
        "ImportedGoodAmount"
    );
    assert_eq!(
        doc.child_text(counter, "CounterAmount").unwrap().trim(),
        "2500"
    );
    assert_eq!(doc.child_text(counter, "Context").unwrap().trim(), "120008");
    // Siblings outside TriggerCondition survive.
    let values_of_asset = doc
        .child(
            doc.child(
                doc.descendants_named(doc.root_element().unwrap(), "Asset")
                    .next()
                    .unwrap(),
                "Values",
            )
            .unwrap(),
            "Standard",
        )
        .unwrap();
    assert_eq!(
        doc.child_text(values_of_asset, "GUID").unwrap().trim(),
        "131849"
    );
    let trigger_parent = doc.parent(trigger).unwrap();
    assert!(
        doc.child(trigger_parent, "TriggerSetup").is_some(),
        "TriggerSetup is preserved"
    );
    // File is still well-formed and the source was untouched.
    let _ = doc;
    assert_eq!(fs::read(&source_131849).unwrap(), source_before);
    assert_eq!(
        read_text(
            &fixture
                .source()
                .join("131852 [ImportTrader_Tattershire_Farms_Unlock3].xml")
        ),
        template_before
    );

    // ActiveTradeContracts: no Context, even if a stale one sits in the editor.
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "ActiveTradeContracts".to_owned();
        editor.amount = "44".to_owned();
        editor.context = "120008".to_owned();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.info.type_name, "ActiveTradeContracts");
    assert_eq!(outcome.info.amount, "44");
    assert_eq!(outcome.info.context, "");
    assert_eq!(controller.state().trigger_editor.context_text, "");
    assert!(!controller.state().trigger_editor.context_enabled);
    let doc = parse_file(&trigger_path);
    let counter = doc
        .descendants_named(doc.root_element().unwrap(), "ConditionPlayerCounter")
        .next()
        .unwrap();
    assert_eq!(doc.child(counter, "Context"), None);
    assert_eq!(
        doc.child_text(counter, "CounterAmount").unwrap().trim(),
        "44"
    );

    // ExportedGoodAmount.
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "ExportedGoodAmount".to_owned();
        editor.amount = "500".to_owned();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.info.type_name, "ExportedGoodAmount");
    let doc = parse_file(&trigger_path);
    let condition = doc
        .descendants_named(doc.root_element().unwrap(), "TriggerCondition")
        .next()
        .unwrap();
    assert_eq!(doc.children_named(condition, "Template").count(), 1);
    assert!(doc.child(condition, "Values").is_some());

    // AlwaysTrue: IsBaseAutoCreateAsset + ConditionAlwaysTrue, no Template.
    {
        let editor = &mut controller.state_mut().trigger_editor;
        editor.type_name = "AlwaysTrue".to_owned();
        editor.amount = "999".to_owned();
        editor.context = "120008".to_owned();
    }
    let outcome = controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_eq!(outcome.info.type_name, "AlwaysTrue");
    assert_eq!(outcome.info.amount, "");
    assert_eq!(outcome.info.context, "");
    let editor = &controller.state().trigger_editor;
    assert_eq!(editor.amount, "");
    assert_eq!(editor.context, "");
    assert!(!editor.amount_enabled && !editor.context_enabled && !editor.good_label_enabled);
    let doc = parse_file(&trigger_path);
    let trigger = doc
        .descendants_named(doc.root_element().unwrap(), "Trigger")
        .next()
        .unwrap();
    let condition = doc.child(trigger, "TriggerCondition").unwrap();
    assert_eq!(
        doc.child_text(condition, "IsBaseAutoCreateAsset")
            .unwrap()
            .trim(),
        "1"
    );
    assert_eq!(doc.child(condition, "Template"), None);
    let values = doc.child(condition, "Values").unwrap();
    assert!(doc.child(values, "Condition").is_some());
    assert!(doc.child(values, "ConditionAlwaysTrue").is_some());
    assert_eq!(doc.child(values, "ConditionPlayerCounter"), None);
    assert!(
        doc.child(doc.parent(trigger).unwrap(), "TriggerSetup")
            .is_some()
    );
    assert_eq!(
        doc.children_named(trigger, "TriggerCondition").count(),
        1,
        "repeated saves never duplicate TriggerCondition"
    );

    // Reload from disk through SELECTTRIGGER: the saved condition round-trips.
    controller
        .select_trigger(first_trader(131849), false)
        .unwrap();
    assert_eq!(
        controller.state().trigger_editor,
        TradeTriggerEditor {
            type_name: "AlwaysTrue".to_owned(),
            amount: String::new(),
            context: String::new(),
            context_text: String::new(),
            amount_enabled: false,
            context_enabled: false,
            good_label_enabled: false,
        }
    );
}

#[test]
fn save_trade_trigger_validates_editor_values_without_writing() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let path = fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    controller
        .select_trigger(first_trader(131849), false)
        .unwrap();
    let before = fs::read(&path).unwrap();

    // Unsupported condition type.
    controller.state_mut().trigger_editor.type_name = "PopulationByLevel".to_owned();
    assert!(matches!(
        controller.save_trade_trigger(first_trader(131849)),
        Err(DocklandsError::UnsupportedTriggerType { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);

    // Invalid amounts for non-AlwaysTrue types.
    for value in ["", "abc", "-5", "1.5", "12 34"] {
        {
            let editor = &mut controller.state_mut().trigger_editor;
            editor.type_name = "ActiveTradeContracts".to_owned();
            editor.amount = value.to_owned();
        }
        assert!(
            matches!(
                controller.save_trade_trigger(first_trader(131849)),
                Err(DocklandsError::InvalidTriggerAmount { .. })
            ),
            "amount {value:?} must be rejected"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    // Invalid context for ImportedGoodAmount.
    for value in ["abc", "-1", "0", "12.5"] {
        {
            let editor = &mut controller.state_mut().trigger_editor;
            editor.type_name = "ImportedGoodAmount".to_owned();
            editor.amount = "10".to_owned();
            editor.context = value.to_owned();
        }
        assert!(
            matches!(
                controller.save_trade_trigger(first_trader(131849)),
                Err(DocklandsError::InvalidTriggerContext { .. })
            ),
            "context {value:?} must be rejected"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    // AlwaysTrue ignores amount/context entirely and succeeds.
    controller.set_trade_trigger_type("AlwaysTrue");
    controller.state_mut().trigger_editor.amount = "junk".to_owned();
    controller.state_mut().trigger_editor.context = "junk".to_owned();
    controller.save_trade_trigger(first_trader(131849)).unwrap();
    assert_ne!(fs::read(&path).unwrap(), before);

    // Unknown trigger GUID.
    assert!(matches!(
        controller.save_trade_trigger(first_trader(999_999)),
        Err(DocklandsError::TriggerNotFound { .. })
    ));
}

#[test]
fn new_trade_trigger_copies_template_with_new_guid_and_cleans_name() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let template_path = fixture.workspace_file("1620000105 [ImportTrader_Trigger_Unlock0].xml");
    let template_before = fs::read(&template_path).unwrap();
    let source_template = fs::read(
        fixture
            .source()
            .join("1620000105 [ImportTrader_Trigger_Unlock0].xml"),
    )
    .unwrap();

    let creation = controller.new_trade_trigger("My New Trigger").unwrap();
    let clean = clean_string("My New Trigger", CleanStringMode::Lower);
    assert_eq!(clean, "my_new_trigger");
    assert_eq!(creation.name, clean);
    assert_eq!(creation.guid, Guid::new(1_400_000_000));
    let expected_file = format!("1400000000 [ImportTrader_{clean}].xml");
    assert_eq!(creation.path, fixture.workspace_file(&expected_file));
    assert!(creation.path.is_file());
    // Template untouched (in workspace and source).
    assert_eq!(fs::read(&template_path).unwrap(), template_before);
    assert_eq!(
        fs::read(
            fixture
                .source()
                .join("1620000105 [ImportTrader_Trigger_Unlock0].xml")
        )
        .unwrap(),
        source_template
    );

    let new_doc = parse_file(&creation.path);
    let root = new_doc.root_element().unwrap();
    let asset = new_doc.descendants_named(root, "Asset").next().unwrap();
    let values = new_doc.child(asset, "Values").unwrap();
    let standard = new_doc.child(values, "Standard").unwrap();
    assert_eq!(
        new_doc.child_text(standard, "GUID").unwrap().trim(),
        "1400000000"
    );
    // Only the GUID changed; the legacy template metadata is preserved.
    assert_eq!(
        new_doc.child_text(standard, "Name").unwrap().trim(),
        "ImportTrader_Trigger_Unlock0"
    );
    assert_eq!(
        new_doc.child_text(standard, "Version").unwrap().trim(),
        "dlc07"
    );
    let modop = new_doc.descendants_named(root, "ModOp").next().unwrap();
    assert_eq!(new_doc.attr(modop, "GUID").unwrap(), "131853");
    // Standard children order is preserved (GUID stays first; the original
    // deleted and re-appended it at the end).
    let standard_children: Vec<&str> = new_doc
        .child_elements(standard)
        .filter_map(|node| new_doc.name(node))
        .collect();
    assert_eq!(
        standard_children,
        vec!["GUID", "Name", "IconFilename", "Version"]
    );

    // Trigger list refreshed (12 rows), new trigger selected and loaded.
    assert_eq!(controller.state().triggers.len(), 12);
    let row = controller
        .state()
        .triggers
        .iter()
        .find(|row| row.guid == creation.guid)
        .expect("new trigger row");
    assert_eq!(row.name, clean);
    assert_eq!(row.path, creation.path);
    let selected = controller
        .state()
        .selected_trigger
        .expect("new trigger selected");
    assert_eq!(controller.state().triggers[selected].guid, creation.guid);
    assert_eq!(controller.state().trigger_editor.type_name, "AlwaysTrue");

    // New trigger is usable by a trader's goods grid and survives refresh.
    controller.select_trader(first_trader(131820)).unwrap();
    controller.state_mut().goods.slots[2]
        .as_mut()
        .unwrap()
        .unlock = creation.guid;
    controller.save_trade_trader().unwrap();
    controller.refresh().unwrap();
    controller.select_trader(first_trader(131820)).unwrap();
    assert_eq!(
        info(&controller.state().goods, 2, GoodsField::Unlock),
        creation.guid.to_string()
    );
    let xml = read_text(&fixture.workspace_file(TRADE_CONTRACT_FILE));
    assert!(xml.contains("<!--AlwaysTrue-->"));

    // Second trigger allocates the next free GUID.
    let second = controller.new_trade_trigger("Second Trigger").unwrap();
    assert_eq!(second.guid, Guid::new(1_400_000_001));
    assert_eq!(second.name, "second_trigger");
    assert!(second.path.is_file());
    assert_eq!(controller.state().triggers.len(), 13);

    // Errors: empty names and missing template.
    for name in ["", "   ", "|||"] {
        assert!(matches!(
            controller.new_trade_trigger(name),
            Err(DocklandsError::InvalidName { .. })
        ));
    }
    fs::remove_file(&template_path).unwrap();
    assert!(matches!(
        controller.new_trade_trigger("Needs Template"),
        Err(DocklandsError::MissingFile(_))
    ));
    assert!(
        !fixture
            .workspace_file("1400000002 [ImportTrader_needs_template].xml")
            .exists()
    );
}

#[test]
fn delete_and_restore_triggers_resolve_by_exact_guid_and_never_touch_other_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let target = fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let source_target = fixture
        .source()
        .join("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml");
    let source_bytes = fs::read(&source_target).unwrap();

    // A file whose GUID merely starts with 131849 must not match it.
    write_text(
        &fixture.workspace_file("1318499 [ImportTrader_Prefix_Trap].xml"),
        &trigger_definition(
            1_318_499,
            "ImportTrader_Prefix_Trap",
            &always_true_condition(),
        ),
    );
    controller.update_trigger_list().unwrap();
    assert_eq!(controller.state().triggers.len(), 12);

    // Deleting by exact GUID removes only the exact file.
    let editor = controller.state().trigger_editor.clone();
    controller.delete_trigger(first_trader(131849)).unwrap();
    assert!(!target.exists());
    assert!(
        fixture
            .workspace_file("1318499 [ImportTrader_Prefix_Trap].xml")
            .is_file()
    );
    assert_eq!(controller.state().triggers.len(), 11);
    assert_eq!(controller.state().selected_trigger, None);
    // The fields keep the values, like in the original (69909).
    assert_eq!(controller.state().trigger_editor, editor);
    assert!(matches!(
        controller.delete_trigger(first_trader(131849)),
        Err(DocklandsError::TriggerNotFound { .. })
    ));
    // An empty/zero or non-trigger GUID can no longer delete the first XML
    // file in the folder (the original `*.xml` fallback).
    for bogus in [0u32, 601_470, 131_764, 999_999] {
        assert!(matches!(
            controller.delete_trigger(Guid::new(bogus)),
            Err(DocklandsError::TriggerNotFound { .. })
        ));
    }
    for name in [
        DOCKLAND_MAIN_FILE,
        TRADE_CONTRACT_FILE,
        DOCKLANDS_TRIGGER_FILE,
    ] {
        assert!(
            fixture.workspace_file(name).is_file(),
            "{name} must survive"
        );
    }
    let prefix_trap = fixture.workspace_file("1318499 [ImportTrader_Prefix_Trap].xml");
    assert!(prefix_trap.is_file(), "prefix-extended GUID must not match");

    // Restore the single trigger from source; its bytes are the source bytes.
    let restored = controller.restore_trigger(first_trader(131849)).unwrap();
    assert_eq!(restored.files, vec![target.clone()]);
    assert_eq!(fs::read(&target).unwrap(), source_bytes);
    assert_eq!(controller.state().triggers.len(), 12);
    assert_eq!(controller.state().selected_trigger, None);
    // Modify the workspace file and restore again: source wins.
    fs::write(&target, b"broken").unwrap();
    controller.restore_trigger(first_trader(131849)).unwrap();
    assert_eq!(fs::read(&target).unwrap(), source_bytes);
    assert!(matches!(
        controller.restore_trigger(first_trader(999_999)),
        Err(DocklandsError::TriggerNotFound { .. })
    ));

    // Restore all: deletes every *ImportTrader*.xml (including user-created
    // and prefix-trap files) and copies the source definitions back.
    let custom = controller.new_trade_trigger("Custom User Trigger").unwrap();
    assert!(custom.path.is_file());
    fs::remove_file(fixture.workspace_file("131769 [ImportTrader_Chanteuse_Unlock0].xml")).unwrap();
    let outcome = controller.restore_triggers().unwrap();
    assert!(
        outcome.note.contains("restored definitions"),
        "note: {}",
        outcome.note
    );
    assert!(
        !custom.path.exists(),
        "user-created trigger removed by RESTORETRIGGERS(-1)"
    );
    assert!(!prefix_trap.exists());
    assert!(
        fixture
            .workspace_file("131769 [ImportTrader_Chanteuse_Unlock0].xml")
            .is_file()
    );
    assert!(target.is_file());
    assert_eq!(controller.state().triggers.len(), 11);
    assert!(
        controller
            .state()
            .triggers
            .iter()
            .all(|row| row.guid != custom.guid)
    );
}

#[test]
fn duplicate_trigger_guids_are_reported_not_silently_picked() {
    let fixture = Fixture::new();
    let mut controller = fixture.open_controller();
    let duplicate_path =
        fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0_Duplicate].xml");
    fs::copy(
        fixture.workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml"),
        &duplicate_path,
    )
    .unwrap();
    controller.update_trigger_list().unwrap();
    assert_eq!(controller.state().triggers.len(), 12);
    assert!(
        controller
            .state()
            .warnings
            .iter()
            .any(|warning| warning.contains("multiple definition files")),
        "warnings: {:?}",
        controller.state().warnings
    );
    assert!(matches!(
        controller.trigger_info(first_trader(131849)),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    assert!(matches!(
        controller.select_trigger(first_trader(131849), false),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    assert!(matches!(
        controller.delete_trigger(first_trader(131849)),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    assert!(matches!(
        controller.save_trade_trader(),
        Err(DocklandsError::DuplicateTrigger { .. })
    ));
    // Both files and the unrelated critical files survive the failed delete.
    assert!(duplicate_path.is_file());
    assert!(
        fixture
            .workspace_file("131849 [ImportTrader_Tattershire_Farms_Unlock0].xml")
            .is_file()
    );
    assert!(fixture.workspace_file(TRADE_CONTRACT_FILE).is_file());
    assert!(fixture.workspace_file(DOCKLAND_MAIN_FILE).is_file());
}
