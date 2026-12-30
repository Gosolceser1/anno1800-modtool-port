use super::*;

// ---------------------------------------------------------------------------
// XML_OUTPUTTRIGGERRESET
// ---------------------------------------------------------------------------

#[test]
fn reset_modop_matches_autoi_element_shape_exactly() {
    let rendered =
        render_trigger_reset_modop(g(1_400_000_027), &[g(1_400_000_025), g(1_400_000_026)]);
    let expected = xml(r#"
<ModOp Type="addNextSibling" GUID="130248">
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000027</GUID>
<Name>Register</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionAlwaysTrue</Template>
<Values>
<Condition/>
<ConditionAlwaysTrue/>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionRegisterTrigger</Template>
<Values>
<Action/>
<ActionRegisterTrigger>
<TriggerAsset>1400000025</TriggerAsset>
</ActionRegisterTrigger>
</Values>
</TriggerAction>
</Item>
<Item>
<TriggerAction>
<Template>ActionRegisterTrigger</Template>
<Values>
<Action/>
<ActionRegisterTrigger>
<TriggerAsset>1400000026</TriggerAsset>
</ActionRegisterTrigger>
</Values>
</TriggerAction>
</Item>
</TriggerActions>
</Trigger>
<TriggerSetup/>
</Values>
</Asset>
</ModOp>
"#);
    assert_eq!(rendered, expected);
}

#[test]
fn reset_trigger_is_appended_to_generated_document_and_validated() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("triggers.xml");
    let mut registry = GuidRegistry::new();
    let names = TriggerNames::new();
    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unhide_object = target(Some(1_010_052), Some(2));
    state.unlock_object = target(Some(1_010_115), Some(3));
    let created = create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &state,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create trigger file");
    assert_eq!(created.document.reset_guid, None);
    let original = fs::read_to_string(&path).expect("read original");
    assert_eq!(original, created.document.xml);

    let outcome = append_trigger_reset_xml(&original, &mut registry).expect("append reset");
    let reset_guid = match &outcome {
        modtool_features::triggers::TriggerResetOutcome::Appended { reset_guid, xml } => {
            assert_eq!(*reset_guid, g(1_400_000_002));
            assert!(xml.starts_with(&original[..original.len() - "</ModOps>".len()]));
            *reset_guid
        }
        other => panic!("expected appended reset, got {other:?}"),
    };
    let updated = outcome.xml().expect("updated xml").to_owned();
    assert!(compact(&updated).ends_with("</ModOp></ModOps>"));

    let parsed = ModOpsDocument::parse(&updated).expect("parse updated");
    assert!(
        parsed.is_valid(),
        "{}",
        modtool_mods::summarize_issues(parsed.issues())
    );
    assert_eq!(parsed.ops().len(), 3);
    assert_eq!(parsed.ops()[2].asset_guid(), Some(reset_guid));
    let assets = collect_trigger_assets(&Document::parse(&updated).expect("dom"));
    assert_eq!(assets.len(), 3);
    let reset = assets
        .iter()
        .find(|asset| asset.guid == Some(reset_guid))
        .expect("reset asset");
    assert_eq!(reset.conditions.len(), 1);
    assert_eq!(
        reset.conditions[0].template.as_deref(),
        Some("ConditionAlwaysTrue")
    );
    // One TriggerAction item per registered trigger asset, as created by
    // XML_OUTPUTTRIGGERRESET's loop.
    assert_eq!(reset.actions.len(), 2);
    assert!(
        reset
            .actions
            .iter()
            .all(|action| action.template.as_deref() == Some("ActionRegisterTrigger"))
    );
    assert_eq!(
        reset.actions[0].register_trigger_assets,
        vec![g(1_400_000_000)]
    );
    assert_eq!(
        reset.actions[1].register_trigger_assets,
        vec![g(1_400_000_001)]
    );

    // A second append references all three trigger assets (the register
    // trigger is itself a Template=Trigger asset).
    let second = append_trigger_reset_xml(&updated, &mut registry).expect("second reset");
    let second_guid = second.reset_guid().expect("second reset guid");
    assert_eq!(second_guid, g(1_400_000_003));
    let assets = collect_trigger_assets(&Document::parse(second.xml().expect("xml")).expect("dom"));
    let second_reset = assets
        .iter()
        .find(|asset| asset.guid == Some(second_guid))
        .expect("second reset");
    let registered: Vec<Guid> = second_reset
        .actions
        .iter()
        .flat_map(|action| action.register_trigger_assets.iter().copied())
        .collect();
    assert_eq!(
        registered,
        vec![g(1_400_000_000), g(1_400_000_001), reset_guid]
    );
}

#[test]
fn reset_trigger_needs_a_trigger_and_reports_bad_documents() {
    let mut registry = GuidRegistry::new();
    // No trigger assets: nothing allocated.
    let outcome = append_trigger_reset_xml("<ModOps>\n</ModOps>\n", &mut registry).expect("empty");
    assert!(matches!(
        outcome,
        modtool_features::triggers::TriggerResetOutcome::NoTriggerAssets
    ));
    assert_eq!(registry.len(), 0);

    let one = "<ModOps>\n<ModOp Type=\"addNextSibling\" GUID='130248'><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp>\n</ModOps>\n";
    let outcome = append_trigger_reset_xml(one, &mut registry).expect("append");
    assert_eq!(outcome.reset_guid(), Some(g(1_400_000_000)));
    assert_eq!(registry.len(), 1);
    let after = outcome.xml().expect("updated xml");
    let document = Document::parse(after).expect("dom");
    assert_eq!(
        trigger_asset_guids_in_document(&document).expect("guids"),
        vec![g(1_400_000_001), g(1_400_000_000)]
    );

    // A non-ModOps root would have made the legacy function report success
    // without appending; the port reports the root problem.
    let bad_root = "<AssetList><Assets><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></Assets></AssetList>";
    assert!(matches!(
        append_trigger_reset_xml(bad_root, &mut registry),
        Err(TriggerError::UnsupportedRoot { .. })
    ));
    assert_eq!(registry.len(), 1, "failed append must not allocate a GUID");

    // Malformed XML is rejected.
    assert!(matches!(
        append_trigger_reset_xml("<ModOps><Asset>", &mut registry),
        Err(TriggerError::MalformedXml { .. })
    ));
    // Non-numeric trigger GUID is a structured error.
    let bad_guid = "<ModOps><Asset><Template>Trigger</Template><Values><Standard><GUID>oops</GUID></Standard></Values></Asset></ModOps>";
    assert!(matches!(
        append_trigger_reset_xml(bad_guid, &mut registry),
        Err(TriggerError::InvalidValue { .. })
    ));
    // Non-UTF-8 declaration is normalized when the result is UTF-8 text.
    let latin = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<ModOps>\n<ModOp Type=\"addNextSibling\" GUID='130248'><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp>\n</ModOps>\n";
    let appended = append_trigger_reset_xml(latin, &mut registry).expect("latin declaration");
    let updated = appended.xml().expect("updated");
    assert!(updated.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ModOps>"));
    assert!(updated.ends_with("</ModOps>\n"));
}
