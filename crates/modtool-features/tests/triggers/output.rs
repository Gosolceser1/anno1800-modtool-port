use super::*;

// ---------------------------------------------------------------------------
// Exact AutoIt XML output shapes
// ---------------------------------------------------------------------------

#[test]
fn output_trigger_true_matches_autoi_bytes_exactly() {
    let names = names_for(&[(15_000_002, "Artisans &amp; Co")]);
    let fragment = TriggerFragment::AlwaysTrue;
    let rendered = render_trigger_fragment(
        &fragment,
        g(15_000_002),
        g(1_400_000_100),
        &options(Some(500_447), Some(112_709)),
        &names,
    );
    let expected = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000100</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionAlwaysTrue</Template>
<Values>
<Condition/>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnhideAssets>
<Item>
<Asset>500447</Asset>
</Item>
<Item>
<Asset>15000002</Asset>
</Item>
<Item>
<Asset>112709</Asset>
</Item>
</UnhideAssets>
<UnlockAssets>
<Item>
<Asset>500447</Asset>
</Item>
<Item>
<Asset>15000002</Asset>
<!-- Artisans & Co -->
</Item>
<Item>
<Asset>112709</Asset>
<!-- Production Chain -->
</Item>
</UnlockAssets>
<AdditionalParticipants>Third_party_02_Blake;Third_party_03_Pirate_Harlow;Third_party_04_Pirate_LaFortune;Third_party_05_Sarmento;Third_party_07_Jailor_Bleakworth;Third_party_08_Kahina</AdditionalParticipants>
</ActionUnlockAsset>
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
    // The hard-coded participant list is part of the source-defined output.
    assert!(expected.contains(ADDITIONAL_PARTICIPANTS));
}

#[test]
fn output_trigger_object_matches_autoi_bytes_exactly() {
    let names = names_for(&[
        (118_940, "Research Institute"),
        (1_010_052, "Farmers home"),
        (1_010_115, "Workers home"),
    ]);
    let opts = options(Some(500_447), Some(112_709));
    let unhide = render_trigger_fragment(
        &TriggerFragment::Object {
            role: TriggerRole::Unhide,
            target: target(Some(1_010_052), Some(10)),
        },
        g(118_940),
        g(1_400_000_101),
        &opts,
        &names,
    );
    let expected_unhide = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000101</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionEvent</Template>
<Values>
<Condition/>
<ConditionEvent>
<ConditionEvent>ObjectBuilt</ConditionEvent>
<ContextAsset>1010052</ContextAsset>
<!-- Farmers home -->
<EventCount>10</EventCount>
</ConditionEvent>
<ConditionPropsNegatable/>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnhideAssets>
<Item>
<Asset>500447</Asset>
<!-- Passive trade list -->
</Item>
<Item>
<Asset>118940</Asset>
<!-- Research Institute -->
</Item>
<Item>
<Asset>112709</Asset>
<!-- Production Chain -->
</Item>
</UnhideAssets>
</ActionUnlockAsset>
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
    assert_eq!(unhide, expected_unhide);

    // Amount `0` falls back to 1 (legacy `If $OBJECTAMOUNT = 0 Then 1`).
    let unlock = render_trigger_fragment(
        &TriggerFragment::Object {
            role: TriggerRole::Unlock,
            target: target(Some(1_010_115), Some(0)),
        },
        g(118_940),
        g(1_400_000_102),
        &opts,
        &names,
    );
    let expected_unlock = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000102</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionEvent</Template>
<Values>
<Condition/>
<ConditionEvent>
<ConditionEvent>ObjectBuilt</ConditionEvent>
<ContextAsset>1010115</ContextAsset>
<!-- Workers home -->
<EventCount>1</EventCount>
</ConditionEvent>
<ConditionPropsNegatable/>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnlockAssets>
<Item>
<Asset>500447</Asset>
<!-- Passive trade list -->
</Item>
<Item>
<Asset>118940</Asset>
<!-- Research Institute -->
</Item>
<Item>
<Asset>112709</Asset>
<!-- Production Chain -->
</Item>
</UnlockAssets>
</ActionUnlockAsset>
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
    assert_eq!(unlock, expected_unlock);
}

#[test]
fn output_trigger_unlocked_matches_autoi_bytes_exactly() {
    let names = names_for(&[
        (118_940, "Research Institute"),
        (1_010_520, "Segelschiffswerft"),
        (1_010_521, "Dampfschiffswerft"),
    ]);
    let opts = options(Some(500_447), Some(112_709));
    let unhide = render_trigger_fragment(
        &TriggerFragment::Unlocked {
            role: TriggerRole::Unhide,
            target: target(Some(1_010_520), None),
        },
        g(118_940),
        g(1_400_000_103),
        &opts,
        &names,
    );
    let expected_unhide = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000103</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionUnlocked</Template>
<Values>
<Condition/>
<ConditionUnlocked>
<UnlockNeeded>1010520</UnlockNeeded>
<!-- Segelschiffswerft -->
</ConditionUnlocked>
<ConditionPropsNegatable/>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnhideAssets>
<Item>
<Asset>500447</Asset>
<!-- Passive trade list -->
</Item>
<Item>
<Asset>118940</Asset>
<!-- Research Institute -->
</Item>
<Item>
<Asset>112709</Asset>
<!-- Production Chain -->
</Item>
</UnhideAssets>
</ActionUnlockAsset>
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
    assert_eq!(unhide, expected_unhide);

    // ConditionUnlocked never emits an amount even when one is present.
    let unlock = render_trigger_fragment(
        &TriggerFragment::Unlocked {
            role: TriggerRole::Unlock,
            target: target(Some(1_010_521), Some(7)),
        },
        g(118_940),
        g(1_400_000_104),
        &opts,
        &names,
    );
    let expected_unlock = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000104</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionUnlocked</Template>
<Values>
<Condition/>
<ConditionUnlocked>
<UnlockNeeded>1010521</UnlockNeeded>
<!-- Dampfschiffswerft -->
</ConditionUnlocked>
<ConditionPropsNegatable/>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnlockAssets>
<Item>
<Asset>500447</Asset>
<!-- Passive trade list -->
</Item>
<Item>
<Asset>118940</Asset>
<!-- Research Institute -->
</Item>
<Item>
<Asset>112709</Asset>
<!-- Production Chain -->
</Item>
</UnlockAssets>
</ActionUnlockAsset>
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
    assert_eq!(unlock, expected_unlock);
}

#[test]
fn output_trigger_population_matches_autoi_bytes_exactly() {
    let names = names_for(&[(118_940, "Forschungsinstitut")]);
    // No passive GUID and no production chain, like the real saved
    // ResearchInstituteTrigger.xml (EditorFiles/Godlike).
    let opts = options(None, None);
    let unhide = render_trigger_fragment(
        &TriggerFragment::Population {
            role: TriggerRole::Unhide,
            target: target(Some(114_330), Some(200)),
        },
        g(118_940),
        g(1_400_000_025),
        &opts,
        &names,
    );
    let expected_unhide = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000025</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionPlayerCounter</Template>
<Values>
<Condition/>
<ConditionPlayerCounter>
<PlayerCounter>PopulationByLevel</PlayerCounter>
<Context>114330</Context>
<CounterAmount>200</CounterAmount>
</ConditionPlayerCounter>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnhideAssets>
<Item>
<Asset>118940</Asset>
<!-- Forschungsinstitut -->
</Item>
</UnhideAssets>
</ActionUnlockAsset>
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
    assert_eq!(unhide, expected_unhide);

    let unlock = render_trigger_fragment(
        &TriggerFragment::Population {
            role: TriggerRole::Unlock,
            target: target(Some(114_330), Some(300)),
        },
        g(118_940),
        g(1_400_000_026),
        &opts,
        &names,
    );
    let expected_unlock = xml(r#"
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000026</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionPlayerCounter</Template>
<Values>
<Condition/>
<ConditionPlayerCounter>
<PlayerCounter>PopulationByLevel</PlayerCounter>
<Context>114330</Context>
<CounterAmount>300</CounterAmount>
</ConditionPlayerCounter>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnlockAssets>
<Item>
<Asset>118940</Asset>
<!-- Forschungsinstitut -->
</Item>
</UnlockAssets>
</ActionUnlockAsset>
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
    assert_eq!(unlock, expected_unlock);
}

#[test]
fn modcreate_trigger_document_matches_real_population_case_exactly() {
    // Reproduces EditorFiles/Godlike/ResearchInstituteTrigger.xml (AutoIt
    // 2022) at the element/attribute level: two population triggers for
    // 118940, context 114330, amounts 200/300, GUIDs 1400000025/26 after the
    // first 25 GUIDs were used. The old file's `Autor:` comments and XML
    // declaration are artifacts of an older beautifier, not 5.5 OUTPUTTRIGGER*.
    let mut registry = registry_reserving(1_400_000_000, 25);
    let names = names_for(&[(118_940, "Forschungsinstitut")]);
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = target(Some(114_330), Some(200));
    state.unlock_population = target(Some(114_330), Some(300));
    let document = create_trigger_document(
        &mut registry,
        g(118_940),
        &state,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create trigger document");
    let expected = xml(r#"
<ModOps>
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000025</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionPlayerCounter</Template>
<Values>
<Condition/>
<ConditionPlayerCounter>
<PlayerCounter>PopulationByLevel</PlayerCounter>
<Context>114330</Context>
<CounterAmount>200</CounterAmount>
</ConditionPlayerCounter>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnhideAssets>
<Item>
<Asset>118940</Asset>
<!-- Forschungsinstitut -->
</Item>
</UnhideAssets>
</ActionUnlockAsset>
</Values>
</TriggerAction>
</Item>
</TriggerActions>
</Trigger>
<TriggerSetup/>
</Values>
</Asset>
</ModOp>
<ModOp Type="addnextSibling" GUID='130248'>
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000026</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
<Template>ConditionPlayerCounter</Template>
<Values>
<Condition/>
<ConditionPlayerCounter>
<PlayerCounter>PopulationByLevel</PlayerCounter>
<Context>114330</Context>
<CounterAmount>300</CounterAmount>
</ConditionPlayerCounter>
</Values>
</TriggerCondition>
<TriggerActions>
<Item>
<TriggerAction>
<Template>ActionUnlockAsset</Template>
<Values>
<Action/>
<ActionUnlockAsset>
<UnlockAssets>
<Item>
<Asset>118940</Asset>
<!-- Forschungsinstitut -->
</Item>
</UnlockAssets>
</ActionUnlockAsset>
</Values>
</TriggerAction>
</Item>
</TriggerActions>
</Trigger>
<TriggerSetup/>
</Values>
</Asset>
</ModOp>
</ModOps>
"#);
    assert_eq!(document.xml, expected);
    assert_eq!(
        document.generation.collector,
        "1400000025 (trigger unhide);1400000026 (trigger unlock);"
    );
    assert_eq!(
        document.generation.guids().collect::<Vec<_>>(),
        vec![g(1_400_000_025), g(1_400_000_026)]
    );
    assert_eq!(document.reset_guid, None);

    // The composed document is valid ModOps XML according to the new engine.
    let parsed = ModOpsDocument::parse(&document.xml).expect("parse generated ModOps");
    assert!(
        parsed.is_valid(),
        "issues: {}",
        modtool_mods::summarize_issues(parsed.issues())
    );
    assert_eq!(parsed.ops().len(), 2);
    assert_eq!(
        parsed.standard_guids(),
        &[g(1_400_000_025), g(1_400_000_026)]
    );
    assert_eq!(parsed.ops()[0].asset_guid(), Some(g(1_400_000_025)));
    assert_eq!(parsed.ops()[1].asset_guid(), Some(g(1_400_000_026)));
    assert!(parsed.ops().iter().all(|op| op.is_type("addnextsibling")));
    // ModOp/@GUID anchors and Standard/GUID values are collected as references.
    assert!(parsed.referenced_guids().contains(&g(130_248)));
    assert!(parsed.referenced_guids().contains(&g(1_400_000_025)));
    assert!(parsed.referenced_guids().contains(&g(1_400_000_026)));
}
