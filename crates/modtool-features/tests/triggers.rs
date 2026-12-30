//! Integration tests for the AutoIt trigger backend port.
//!
//! All tests are English-only and use synthetic trigger XML or the retail
//! fixtures under `target/` when they are present (tests that need real data
//! skip gracefully with a message). Scratch files live in `tempfile` temp
//! directories, never in the repository root.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::triggers::{
    ADDITIONAL_PARTICIPANTS, AssetPoolIndex, AssetPoolScope, DOCKLANDS_TRIGGER_ASSET_GUID,
    FirstCandidate, PARTICIPANTS, ParticipantRegion, RESEARCH_TRIGGER_ASSET_GUID, TriggerCacheSave,
    TriggerCacheStore, TriggerCreateOptions, TriggerError, TriggerFindOutcome, TriggerFragment,
    TriggerMode, TriggerNames, TriggerOutputKind, TriggerOutputOptions, TriggerParent,
    TriggerRadioControl, TriggerRole, TriggerSelectionEffect, TriggerState, TriggerStateUpdate,
    TriggerTarget, TriggerTargetUpdate, append_trigger_reset_to_file, append_trigger_reset_xml,
    collect_trigger_assets, create_trigger_document, create_trigger_file, generate_triggers,
    get_triggers_line, handle_trigger_radio, import_trigger_file, modtool_trigger_string,
    parse_modtool_trigger_string, participant_for_key, participant_num_for_name,
    participant_quick_update, read_trigger_state, read_trigger_state_file, render_trigger_fragment,
    render_trigger_reset_modop, select_trigger_object, select_trigger_population,
    set_triggers_line, trigger_asset_guids_in_document, trigger_footer_xml, trigger_guid_for_find,
    trigger_header_xml,
};
use modtool_mods::{
    CompileOptions, Guid, GuidRegistry, ModOpsDocument, ModOpsFragment, compile_fragments,
};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Build an expected XML string from a multi-line raw literal that starts
/// immediately after a newline. The trailing newline of the literal is kept.
fn xml(raw: &str) -> String {
    raw.strip_prefix('\n')
        .expect("raw XML literal must start with a newline")
        .to_owned()
}

fn g(value: u32) -> Guid {
    Guid::new(value)
}

fn names_for(pairs: &[(u32, &str)]) -> TriggerNames {
    let mut names = TriggerNames::new();
    for &(id, name) in pairs {
        names.insert(g(id), name);
    }
    names
}

fn options(passive: Option<u32>, chain: Option<u32>) -> TriggerOutputOptions {
    TriggerOutputOptions {
        anchor_guid: g(130_248),
        passive_guid: passive.map(g),
        chain_guid: chain.map(g),
    }
}

fn target(guid: Option<u32>, amount: Option<u32>) -> TriggerTarget {
    TriggerTarget {
        guid: guid.map(g),
        amount,
    }
}

/// Registry with every GUID in `base..base + reserved` already taken,
/// simulating a session that already allocated earlier GUIDs.
fn registry_reserving(base: u32, reserved: u32) -> GuidRegistry {
    let mut registry = GuidRegistry::new();
    for value in base..base + reserved {
        registry.insert(g(value), "test-reserved");
    }
    registry
}

fn editor_files() -> tempfile::TempDir {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("EditorFiles");
    fs::create_dir_all(root.join("_tTriggers")).expect("create _tTriggers");
    fs::create_dir_all(root.join("Trigger")).expect("create Trigger");
    temp
}

fn write_trigger_definition(editor_root: &Path, file_name: &str, asset_xml: &str) {
    fs::create_dir_all(editor_root.join("Trigger")).expect("create Trigger directory");
    fs::write(
        editor_root.join("Trigger").join(file_name),
        wrap_asset(asset_xml),
    )
    .expect("write trigger definition");
}

fn wrap_asset(asset_xml: &str) -> String {
    format!(
        "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID='130248'>\n{asset_xml}\n</ModOp>\n</ModOps>\n"
    )
}

/// Minimal trigger definition asset with a single action of the given kind.
fn trigger_definition_asset(
    trigger_guid: u32,
    name: &str,
    condition_xml: &str,
    action_container: &str,
    target_guid: u32,
) -> String {
    format!(
        "<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>{trigger_guid}</GUID>\n<Name>{name}</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n{condition_xml}\n</TriggerCondition>\n<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n<{action_container}>\n<Item>\n<Asset>{target_guid}</Asset>\n</Item>\n</{action_container}>\n</ActionUnlockAsset>\n</Values>\n</TriggerAction>\n</Item>\n</TriggerActions>\n</Trigger>\n<TriggerSetup/>\n</Values>\n</Asset>"
    )
}

fn population_condition(context: u32, amount: u32) -> String {
    format!(
        "<Template>ConditionPlayerCounter</Template>\n<Values>\n<Condition/>\n<ConditionPlayerCounter>\n<PlayerCounter>PopulationByLevel</PlayerCounter>\n<Context>{context}</Context>\n<CounterAmount>{amount}</CounterAmount>\n</ConditionPlayerCounter>\n</Values>"
    )
}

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
fn trigger_header_and_footer_match_autoi_bytes_exactly() {
    assert_eq!(
        trigger_header_xml(g(1_400_000_007)),
        xml(r#"
<Asset>
<Template>Trigger</Template>
<Values>
<Standard>
<GUID>1400000007</GUID>
<Name>MOD Trigger</Name>
</Standard>
<Trigger>
<TriggerCondition>
"#,)
    );
    assert_eq!(
        trigger_footer_xml(),
        xml(r#"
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
"#,)
    );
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

#[test]
fn missing_targets_fall_back_to_always_true_and_are_flagged() {
    let names = names_for(&[(118_940, "Research Institute")]);
    let mut registry = GuidRegistry::new();
    // Objects mode with no unlock target: the unlock half becomes AlwaysTrue,
    // logged at the unlock position, while the unhide half stays an event.
    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unhide_object = target(Some(1_010_052), Some(3));
    let generation = generate_triggers(
        &mut registry,
        g(118_940),
        &state,
        &options(None, None),
        &names,
    )
    .expect("generate");
    assert_eq!(generation.triggers.len(), 2);
    assert_eq!(generation.triggers[0].kind, TriggerOutputKind::Event);
    assert!(!generation.triggers[0].fallback);
    assert_eq!(generation.triggers[1].kind, TriggerOutputKind::AlwaysTrue);
    assert!(generation.triggers[1].fallback);
    assert_eq!(generation.triggers[1].role, TriggerRole::Unlock);
    assert_eq!(
        generation.collector,
        "1400000000 (trigger unhide);1400000001 (trigger unlock);"
    );
    // The fallback fragment is exactly OUTPUTTRIGGERTRUE for the asset.
    assert_eq!(
        generation.triggers[1].xml,
        render_trigger_fragment(
            &TriggerFragment::AlwaysTrue,
            g(118_940),
            g(1_400_000_001),
            &options(None, None),
            &names
        )
    );

    // Guid 0 and empty amount behave like the legacy numeric comparisons.
    let mut zero_state = TriggerState::new(TriggerMode::Population);
    zero_state.unhide_population = TriggerTarget {
        guid: Some(g(0)),
        amount: None,
    };
    zero_state.unlock_population = target(Some(15_000_000), Some(0));
    let generation = generate_triggers(
        &mut registry,
        g(118_940),
        &zero_state,
        &options(None, None),
        &names,
    )
    .expect("generate");
    assert!(generation.triggers[0].fallback);
    assert_eq!(generation.triggers[0].kind, TriggerOutputKind::AlwaysTrue);
    assert!(!generation.triggers[1].fallback);
    assert!(
        generation.triggers[1]
            .xml
            .contains("<CounterAmount>1</CounterAmount>")
    );
    assert_eq!(
        generation.triggers[1]
            .target
            .expect("effective target")
            .resolved_amount(),
        1
    );
}

#[test]
fn always_true_mode_emits_one_trigger_logged_as_unlock() {
    let mut registry = GuidRegistry::new();
    let state = TriggerState::new(TriggerMode::AlwaysTrue);
    let generation = generate_triggers(
        &mut registry,
        g(118_940),
        &state,
        &options(None, None),
        &TriggerNames::new(),
    )
    .expect("generate");
    assert_eq!(generation.triggers.len(), 1);
    let trigger = &generation.triggers[0];
    assert_eq!(trigger.guid, g(1_400_000_000));
    assert_eq!(trigger.role, TriggerRole::Unlock);
    assert_eq!(trigger.kind, TriggerOutputKind::AlwaysTrue);
    assert!(!trigger.fallback);
    assert_eq!(generation.collector, "1400000000 (trigger unlock);");
}

#[test]
fn trigger_names_follow_text_for_id_semantics_and_sanitize_comments() {
    let mut names = TriggerNames::new();
    names.insert(g(41), "Bad -- Name-");
    names.insert(g(42), "A &amp; B");
    assert_eq!(names.text_for_id("41"), "Bad -- Name-");
    assert_eq!(names.text_for_id("42"), "A & B");
    assert_eq!(names.text_for_id("99"), "99");
    assert_eq!(names.text_for_id("0"), "");
    assert!(names.text_for(g(41)).starts_with("Bad"));
    assert_eq!(names.len(), 2);
    assert!(!names.is_empty());

    // XML comments must stay well-formed even for hostile names.
    let rendered = render_trigger_fragment(
        &TriggerFragment::Object {
            role: TriggerRole::Unhide,
            target: target(Some(41), Some(1)),
        },
        g(42),
        g(1_400_000_009),
        &options(None, None),
        &names,
    );
    assert!(rendered.contains("<!-- Bad - Name -->"), "{rendered}");
    assert!(rendered.contains("<!-- A & B -->"), "{rendered}");
    let document = Document::parse(&wrap_asset(&strip_modop(&rendered))).expect("parse sanitized");
    assert!(document.is_well_formed());
    let parsed = ModOpsDocument::parse(&format!("<ModOps>\n{}\n</ModOps>\n", rendered.trim_end()))
        .expect("parse sanitized modops");
    assert!(
        parsed.is_valid(),
        "{}",
        modtool_mods::summarize_issues(parsed.issues())
    );
}

/// Strip the enclosing `<ModOp …>` / `</ModOp>` of a rendered fragment so it
/// can be wrapped as a standalone `<Asset>` for DOM assertions.
fn strip_modop(fragment: &str) -> String {
    let body = fragment
        .strip_prefix("<ModOp Type=\"addnextSibling\" GUID='130248'>\n")
        .expect("fragment start")
        .strip_suffix("</ModOp>\n")
        .expect("fragment end");
    body.to_owned()
}

#[test]
fn output_omits_zero_passive_and_chain_guids() {
    let names = TriggerNames::new();
    // Int($G_PASSIVEGUID) > 0 / Int($CHAINGUID) > 0: Guid 0 is treated as unset.
    let zero_options = TriggerOutputOptions {
        anchor_guid: g(130_248),
        passive_guid: Some(g(0)),
        chain_guid: Some(g(0)),
    };
    let rendered = render_trigger_fragment(
        &TriggerFragment::AlwaysTrue,
        g(118_940),
        g(1_400_000_001),
        &zero_options,
        &names,
    );
    assert!(!rendered.contains("Passive trade list"));
    assert!(!rendered.contains("Production Chain"));
    assert!(rendered.contains("<AdditionalParticipants>"));
    // One outer Item for the TriggerAction plus the unhide and unlock targets.
    assert_eq!(rendered.matches("<Item>").count(), 3);
    assert_eq!(rendered.matches("<Item>\n<Asset>").count(), 2);

    // Custom anchor is reflected in the ModOp attribute.
    let custom = TriggerOutputOptions {
        anchor_guid: g(123_456),
        passive_guid: None,
        chain_guid: None,
    };
    let rendered = render_trigger_fragment(
        &TriggerFragment::AlwaysTrue,
        g(118_940),
        g(1_400_000_001),
        &custom,
        &names,
    );
    assert!(rendered.starts_with("<ModOp Type=\"addnextSibling\" GUID='123456'>\n"));
}

// ---------------------------------------------------------------------------
// MODTRIGGERFROMFILE (reading trigger state) and fixes
// ---------------------------------------------------------------------------

#[test]
fn trigger_file_round_trips_every_mode_including_fixed_unlocked_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut registry = GuidRegistry::new();
    let names = names_for(&[(118_940, "Research Institute")]);

    // Objects: both targets and amounts round-trip.
    let mut objects = TriggerState::new(TriggerMode::Objects);
    objects.unhide_object = target(Some(1_010_052), Some(2));
    objects.unlock_object = target(Some(1_010_115), Some(3));
    let path = temp.path().join("objects.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &objects,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create objects file");
    let read = read_trigger_state_file(&path).expect("read objects file");
    assert_eq!(read.template.as_deref(), Some("ConditionEvent"));
    assert_eq!(read.explicit_template.as_deref(), Some("ConditionEvent"));
    assert_eq!(read.condition_count, 2);
    assert_eq!(read.trigger_guid, Some(g(1_400_000_000)));
    assert_eq!(read.trigger_guids.len(), 2);
    assert_eq!(read.update.expect("objects update").into_state(), objects);

    // Population: both targets and amounts round-trip.
    let mut population = TriggerState::new(TriggerMode::Population);
    population.unhide_population = target(Some(15_000_002), Some(50));
    population.unlock_population = target(Some(15_000_002), Some(750));
    let path = temp.path().join("population.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(601_470),
        &population,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create population file");
    let read = read_trigger_state_file(&path).expect("read population file");
    assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(read.condition_count, 2);
    assert_eq!(
        read.update.expect("population update").into_state(),
        population
    );

    // Unlock: the 5.5 reader looked for ConditionEvent/UnlockNeeded and lost
    // the targets. The port reads ConditionUnlocked/UnlockNeeded.
    let mut unlock = TriggerState::new(TriggerMode::Unlock);
    unlock.unhide_object = target(Some(1_010_520), None);
    unlock.unlock_object = target(Some(1_010_521), None);
    let path = temp.path().join("unlock.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &unlock,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create unlock file");
    let xml_text = fs::read_to_string(&path).expect("read unlock file");
    assert!(xml_text.contains("<ConditionUnlocked>\n<UnlockNeeded>1010520</UnlockNeeded>"));
    assert!(xml_text.contains("<ConditionUnlocked>\n<UnlockNeeded>1010521</UnlockNeeded>"));
    assert!(!xml_text.contains("<ConditionEvent>\n<UnlockNeeded>"));
    let read = read_trigger_state_file(&path).expect("read unlock file");
    assert_eq!(read.template.as_deref(), Some("ConditionUnlocked"));
    assert_eq!(read.condition_count, 2);
    assert_eq!(read.update.expect("unlock update").into_state(), unlock);

    // Always true: one condition, mode only.
    let always = TriggerState::new(TriggerMode::AlwaysTrue);
    let path = temp.path().join("always.xml");
    create_trigger_file(
        &path,
        &mut registry,
        g(118_940),
        &always,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("create always-true file");
    let read = read_trigger_state_file(&path).expect("read always-true file");
    assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
    assert_eq!(read.condition_count, 1);
    assert_eq!(read.update.expect("always update").into_state(), always);
}

#[test]
fn trigger_state_reader_accepts_legacy_unlocked_path_and_prefers_canonical() {
    let legacy = r#"
<Asset>
  <Template>Trigger</Template>
  <Values><Trigger><TriggerCondition>
    <Template>ConditionUnlocked</Template>
    <Values>
      <Condition/>
      <ConditionEvent><UnlockNeeded>1010520</UnlockNeeded></ConditionEvent>
    </Values>
  </TriggerCondition></Trigger></Values>
</Asset>
"#;
    let read = read_trigger_state(legacy).expect("legacy path still readable");
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::Unlock);
    assert_eq!(state.unhide_object.guid, Some(g(1_010_520)));

    // If both paths exist, the canonical ConditionUnlocked value wins.
    let both = r#"
<Asset>
  <Template>Trigger</Template>
  <Values><Trigger><TriggerCondition>
    <Template>ConditionUnlocked</Template>
    <Values>
      <Condition/>
      <ConditionUnlocked><UnlockNeeded>1010520</UnlockNeeded></ConditionUnlocked>
      <ConditionEvent><UnlockNeeded>999999</UnlockNeeded></ConditionEvent>
    </Values>
  </TriggerCondition></Trigger></Values>
</Asset>
"#;
    let read = read_trigger_state(both).expect("canonical path readable");
    let state = read.update.expect("update").into_state();
    assert_eq!(state.unhide_object.guid, Some(g(1_010_520)));
}

#[test]
fn trigger_state_reader_infers_implicit_always_true_and_no_ops_on_unknown() {
    // Retail auto-create form: no <Template> child, only the descriptor.
    let implicit = r#"
<Asset>
  <Template>Trigger</Template>
  <Values>
    <Trigger>
      <TriggerCondition>
        <IsBaseAutoCreateAsset>1</IsBaseAutoCreateAsset>
        <Values>
          <Condition/>
          <ConditionAlwaysTrue/>
        </Values>
      </TriggerCondition>
    </Trigger>
  </Values>
</Asset>
"#;
    let read = read_trigger_state(implicit).expect("implicit always true");
    assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
    assert_eq!(read.explicit_template, None);
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);

    let unknown = r#"
<Asset>
  <Template>Trigger</Template>
  <Values>
    <Trigger>
      <TriggerCondition>
        <Template>ConditionIsDLCActive</Template>
        <Values><Condition/><ConditionIsDLCActive><DLC>10</DLC></ConditionIsDLCActive></Values>
      </TriggerCondition>
    </Trigger>
  </Values>
</Asset>
"#;
    let read = read_trigger_state(unknown).expect("unknown template is a no-op");
    assert_eq!(read.template.as_deref(), Some("ConditionIsDLCActive"));
    assert_eq!(
        read.explicit_template.as_deref(),
        Some("ConditionIsDLCActive")
    );
    assert!(read.update.is_none());

    let no_condition = "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Trigger</Template></Asset></ModOp>\n</ModOps>";
    let read = read_trigger_state(no_condition).expect("no condition is a no-op");
    assert_eq!(read.template, None);
    assert_eq!(read.condition_count, 0);
    assert!(read.update.is_none());
}

#[test]
fn single_condition_event_and_partial_values_follow_the_legacy_assignments() {
    let single_condition = r#"
<Asset>
  <Template>Trigger</Template>
  <Values>
    <Trigger>
      <TriggerCondition>
        <Template>ConditionEvent</Template>
        <Values>
          <Condition/>
          <ConditionEvent>
            <ConditionEvent>ObjectBuilt</ConditionEvent>
            <ContextAsset>1010052</ContextAsset>
            <EventCount>4</EventCount>
          </ConditionEvent>
          <ConditionPropsNegatable/>
        </Values>
      </TriggerCondition>
    </Trigger>
  </Values>
</Asset>
"#;
    let read = read_trigger_state(single_condition).expect("single event condition");
    let update = read.update.expect("update");
    assert_eq!(update.mode, Some(TriggerMode::Objects));
    assert_eq!(update.unhide_object.guid, Some(g(1_010_052)));
    assert_eq!(update.unhide_object.amount, Some(4));
    assert!(update.unlock_object.is_empty());
    let state = update.into_state();
    assert_eq!(state.mode, TriggerMode::Objects);
    assert_eq!(state.unlock_object, TriggerTarget::EMPTY);

    // Only the fields present in the file are assigned: a missing EventCount
    // must not clear an existing amount.
    let partial = r#"
<Asset><Values><Trigger><TriggerCondition>
  <Template>ConditionEvent</Template>
  <Values><Condition/><ConditionEvent><ContextAsset>1010052</ContextAsset></ConditionEvent></Values>
</TriggerCondition></Trigger></Values></Asset>
"#;
    let read = read_trigger_state(partial).expect("partial event");
    let mut state = TriggerState::new(TriggerMode::AlwaysTrue);
    state.unhide_object = target(Some(1), Some(77));
    read.apply_to(&mut state);
    assert_eq!(state.mode, TriggerMode::Objects);
    assert_eq!(state.unhide_object.guid, Some(g(1_010_052)));
    assert_eq!(
        state.unhide_object.amount,
        Some(77),
        "missing EventCount must not clear the amount"
    );
    assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
}

#[test]
fn malformed_trigger_inputs_return_structured_errors() {
    assert!(matches!(
        read_trigger_state("<Asset><Template>Trigger</Template>"),
        Err(TriggerError::MalformedXml { .. })
    ));
    assert!(matches!(
        read_trigger_state(r#"<!DOCTYPE x [<!ENTITY e "boom">]><Asset/>"#),
        Err(TriggerError::Xml { .. })
    ));
    let bad_amount = r#"
<Asset><Values><Trigger><TriggerCondition>
  <Template>ConditionPlayerCounter</Template>
  <Values><Condition/><ConditionPlayerCounter><Context>15000000</Context><CounterAmount>many</CounterAmount></ConditionPlayerCounter></Values>
</TriggerCondition></Trigger></Values></Asset>
"#;
    match read_trigger_state(bad_amount) {
        Err(TriggerError::InvalidValue { field, value }) => {
            assert_eq!(field, "CounterAmount");
            assert_eq!(value, "many");
        }
        other => panic!("expected InvalidValue, got {other:?}"),
    }
    let bad_guid = r#"
<Asset><Values><Trigger><TriggerCondition>
  <Template>ConditionEvent</Template>
  <Values><Condition/><ConditionEvent><ContextAsset>not-a-guid</ContextAsset></ConditionEvent></Values>
</TriggerCondition></Trigger></Values></Asset>
"#;
    assert!(matches!(
        read_trigger_state(bad_guid),
        Err(TriggerError::InvalidValue { .. })
    ));
    let missing = std::env::temp_dir().join("modtool-triggers-definitely-missing.xml");
    assert!(matches!(
        read_trigger_state_file(&missing),
        Err(TriggerError::Read { .. })
    ));
}

#[test]
fn trigger_state_reader_normalizes_legacy_declaration_for_utf8_text() {
    let text = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<Asset><Values><Trigger><TriggerCondition><Template>ConditionAlwaysTrue</Template></TriggerCondition></Trigger></Values></Asset>";
    let read = read_trigger_state(text).expect("declared legacy encoding on UTF-8 text");
    assert_eq!(
        read.update.expect("update").into_state().mode,
        TriggerMode::AlwaysTrue
    );
}

// ---------------------------------------------------------------------------
// XML_OUTPUTTRIGGERRESET
// ---------------------------------------------------------------------------

#[test]
fn reset_modop_matches_autoi_element_shape_exactly() {
    let rendered =
        render_trigger_reset_modop(g(1_400_000_027), &[g(1_400_000_025), g(1_400_000_026)]);
    let expected = xml(r#"
<ModOp Type="addnextSibling" GUID="130248">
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

    let outcome = append_trigger_reset_to_file(&path, true, &mut registry).expect("append reset");
    let reset_guid = match &outcome {
        modtool_features::triggers::TriggerResetOutcome::Appended { reset_guid, xml } => {
            assert_eq!(*reset_guid, g(1_400_000_002));
            assert!(xml.starts_with(&original[..original.len() - "</ModOps>\n".len()]));
            *reset_guid
        }
        other => panic!("expected appended reset, got {other:?}"),
    };
    let updated = fs::read_to_string(&path).expect("read updated");
    assert_eq!(updated, outcome.xml().expect("updated xml"));
    assert!(updated.ends_with("</ModOp>\n</ModOps>\n"));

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
    let second = append_trigger_reset_to_file(&path, true, &mut registry).expect("second reset");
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
fn reset_trigger_respects_flag_absence_and_reports_bad_documents() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut registry = GuidRegistry::new();
    let path = temp.path().join("triggers.xml");
    fs::write(
        &path,
        "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp>\n</ModOps>\n",
    )
    .expect("write file");
    let before = fs::read(&path).expect("read before");

    // `$G_CREATE_RESET_TRIGGER = 0`: the file is not even opened.
    let disabled =
        append_trigger_reset_to_file(&temp.path().join("missing.xml"), false, &mut registry)
            .expect("disabled");
    assert!(matches!(
        disabled,
        modtool_features::triggers::TriggerResetOutcome::Disabled
    ));
    assert_eq!(registry.len(), 0);

    // No trigger assets: nothing allocated, nothing written.
    let empty_path = temp.path().join("empty.xml");
    fs::write(&empty_path, "<ModOps>\n</ModOps>\n").expect("write empty");
    let empty_before = fs::read(&empty_path).expect("read empty");
    let outcome = append_trigger_reset_to_file(&empty_path, true, &mut registry).expect("empty");
    assert!(matches!(
        outcome,
        modtool_features::triggers::TriggerResetOutcome::NoTriggerAssets
    ));
    assert_eq!(registry.len(), 0);
    assert_eq!(
        fs::read(&empty_path).expect("read empty after"),
        empty_before
    );

    // Valid file with one trigger: appended and old bytes preserved except
    // the inserted reset block.
    let outcome = append_trigger_reset_to_file(&path, true, &mut registry).expect("append");
    assert_eq!(outcome.reset_guid(), Some(g(1_400_000_000)));
    let after = fs::read(&path).expect("read after");
    assert_ne!(before, after);
    assert_eq!(registry.len(), 1);
    let document = Document::parse(&String::from_utf8(after.clone()).expect("utf8")).expect("dom");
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
    let latin = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<ModOps>\n<ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID></Standard></Values></Asset></ModOp>\n</ModOps>\n";
    let appended = append_trigger_reset_xml(latin, &mut registry).expect("latin declaration");
    let updated = appended.xml().expect("updated");
    assert!(updated.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ModOps>"));
    assert!(updated.ends_with("</ModOps>\n"));
}

// ---------------------------------------------------------------------------
// SAVETRIGGERS cache bytes and FINDTRIGGERS cache restore
// ---------------------------------------------------------------------------

#[test]
fn save_state_writes_exact_legacy_cache_bytes() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let store = TriggerCacheStore::new(&root);

    // Same values as the real EditorFiles/_tTriggers/100441.xml cache written
    // by AutoIt: CRLF, 12 lines, empty object fields.
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = target(Some(15_000_002), Some(750));
    state.unlock_population = target(Some(15_000_002), Some(750));
    let saved = store
        .save_state(g(1_400_000_001), &state, false)
        .expect("save state");
    let path = saved.saved_path().expect("saved path").to_path_buf();
    assert_eq!(path, root.join("_tTriggers").join("1400000001.xml"));
    let expected = b"1\r\n5\r\n750\r\n15000002\r\n1\r\n4\r\n750\r\n15000002\r\n\r\n\r\n\r\n\r\n";
    assert_eq!(fs::read(&path).expect("cache bytes"), expected);

    // Object fields are written as amount, GUID on lines 9-12.
    let mut objects = TriggerState::new(TriggerMode::Objects);
    objects.unhide_population = target(Some(15_000_002), Some(1));
    objects.unlock_population = target(Some(15_000_002), Some(1));
    objects.unhide_object = target(Some(100_780), Some(1));
    objects.unlock_object = target(Some(100_780), Some(1));
    let saved = store
        .save_state(g(1_800_000_306), &objects, false)
        .expect("save objects");
    let expected_objects =
        b"2\r\n5\r\n1\r\n15000002\r\n2\r\n4\r\n1\r\n15000002\r\n1\r\n100780\r\n1\r\n100780\r\n";
    assert_eq!(
        fs::read(saved.saved_path().expect("path")).expect("bytes"),
        expected_objects
    );

    // $GUID < $G_BASEGUID with FORCE = 0 is skipped; FORCE = 1 writes.
    let skipped = store
        .save_state(g(118_940), &state, false)
        .expect("skip retail");
    assert!(matches!(skipped, TriggerCacheSave::SkippedRetail));
    assert!(!root.join("_tTriggers").join("118940.xml").exists());
    let forced = store
        .save_state(g(118_940), &state, true)
        .expect("force retail");
    assert!(forced.saved_path().is_some_and(|path| path.is_file()));

    // $G_BASEGUID is configurable.
    let custom = TriggerCacheStore::new(&root).with_base_guid(100);
    assert!(matches!(
        custom
            .save_state(g(50), &state, false)
            .expect("custom skip"),
        TriggerCacheSave::SkippedRetail
    ));
    assert!(
        custom
            .save_state(g(150), &state, false)
            .expect("custom save")
            .saved_path()
            .is_some()
    );
}

#[test]
fn load_state_restores_all_fields_and_reports_corruption() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let store = TriggerCacheStore::new(&root);
    for mode in [
        TriggerMode::Objects,
        TriggerMode::Unlock,
        TriggerMode::Population,
    ] {
        let mut state = TriggerState::new(mode);
        state.unhide_object = target(Some(1_010_052), Some(2));
        state.unlock_object = target(Some(1_010_115), Some(3));
        state.unhide_population = target(Some(15_000_002), Some(50));
        state.unlock_population = target(Some(15_000_002), Some(750));
        let guid = g(1_500_000_000 + mode.cache_type() as u32);
        store.save_state(guid, &state, false).expect("save");
        let restore = store.load_state(guid).expect("load").expect("some");
        assert_eq!(
            restore.state, state,
            "mode {mode:?} must round-trip all fields"
        );
        assert!(
            restore.warnings.is_empty(),
            "warnings: {:?}",
            restore.warnings
        );
    }

    // Missing cache -> None; zero-byte cache -> warning + AlwaysTrue.
    assert!(
        store
            .load_state(g(1_500_000_099))
            .expect("missing")
            .is_none()
    );
    fs::write(store.cache_path(g(1_500_000_098)), b"").expect("write empty cache");
    let restore = store
        .load_state(g(1_500_000_098))
        .expect("empty")
        .expect("some");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert!(!restore.warnings.is_empty());

    // The real cache 1800000306.xml stores type 0 (always true) together with
    // pop and object values. The port restores every field (the 5.5 code
    // dropped them because the radio type did not match).
    fs::write(
        store.cache_path(g(1_800_000_306)),
        b"0\r\n5\r\n1\r\n15000002\r\n0\r\n4\r\n1\r\n15000002\r\n1\r\n100780\r\n1\r\n100780\r\n",
    )
    .expect("write always-true cache");
    let restore = store
        .load_state(g(1_800_000_306))
        .expect("load")
        .expect("some");
    assert!(restore.warnings.is_empty(), "{:?}", restore.warnings);
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(
        restore.state.unhide_population,
        TriggerTarget::with_amount(g(15_000_002), 1)
    );
    assert_eq!(
        restore.state.unlock_population,
        TriggerTarget::with_amount(g(15_000_002), 1)
    );
    assert_eq!(
        restore.state.unhide_object,
        TriggerTarget::with_amount(g(100_780), 1)
    );
    assert_eq!(
        restore.state.unlock_object,
        TriggerTarget::with_amount(g(100_780), 1)
    );

    // Corrupt fields produce warnings and fall back to empty/AlwaysTrue.
    fs::write(
        store.cache_path(g(1_500_000_097)),
        b"bogus\r\n9\r\nabc\r\nxyz\r\n7\r\n4\r\n1\r\n15000002\r\n0\r\n0\r\n0\r\n0\r\n",
    )
    .expect("write corrupt cache");
    let restore = store
        .load_state(g(1_500_000_097))
        .expect("load corrupt")
        .expect("some");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert!(restore.state.unhide_population.guid.is_none());
    assert!(restore.state.unhide_population.amount.is_none());
    assert!(restore.warnings.len() >= 5, "{:?}", restore.warnings);

    // Unlock type with a missing unlock object target falls back to always
    // true, as in the legacy StringLen checks.
    fs::write(
        store.cache_path(g(1_500_000_096)),
        b"2\r\n5\r\n\r\n\r\n2\r\n4\r\n\r\n\r\n\r\n100780\r\n\r\n\r\n",
    )
    .expect("write incomplete cache");
    let restore = store
        .load_state(g(1_500_000_096))
        .expect("load")
        .expect("some");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(
        restore.state.unhide_object.guid,
        Some(g(100_780)),
        "present fields are still restored"
    );
}

#[test]
fn real_legacy_trigger_caches_parse_as_written_by_autoi() {
    let cache_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("ModTool_5.5/ModTool/EditorFiles");
    if !cache_dir.join("_tTriggers").is_dir() {
        eprintln!(
            "skipping real legacy trigger caches: {} not present",
            cache_dir.display()
        );
        return;
    }
    let store = TriggerCacheStore::new(&cache_dir);

    // 100441: population 750 at 15000002 for both halves.
    let restore = store
        .load_state(g(100_441))
        .expect("read 100441")
        .expect("cache exists");
    assert!(restore.warnings.is_empty(), "{:?}", restore.warnings);
    assert_eq!(restore.state.mode, TriggerMode::Population);
    assert_eq!(
        restore.state.unhide_population,
        TriggerTarget::with_amount(g(15_000_002), 750)
    );
    assert_eq!(
        restore.state.unlock_population,
        TriggerTarget::with_amount(g(15_000_002), 750)
    );
    assert_eq!(
        store
            .load_state(g(100_441))
            .expect("load")
            .expect("some")
            .state
            .unhide_object,
        TriggerTarget::EMPTY
    );

    // 100415: population level 1.
    let restore = store
        .load_state(g(100_415))
        .expect("read 100415")
        .expect("cache exists");
    assert_eq!(restore.state.mode, TriggerMode::Population);
    assert_eq!(
        restore.state.unhide_population,
        TriggerTarget::with_amount(g(15_000_002), 1)
    );

    // 100514: always true with empty targets.
    let restore = store
        .load_state(g(100_514))
        .expect("read 100514")
        .expect("cache exists");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(restore.state, TriggerState::new(TriggerMode::AlwaysTrue));

    // Byte parity: saving the restored 100441 state for a mod GUID produces
    // exactly the AutoIt cache bytes.
    let original = fs::read(cache_dir.join("_tTriggers/100441.xml")).expect("read original bytes");
    let temp = editor_files();
    let fresh = TriggerCacheStore::new(temp.path().join("EditorFiles"));
    let saved = fresh
        .save_state(g(1_400_000_777), &restore_state_100441(), false)
        .expect("save");
    assert_eq!(
        fs::read(saved.saved_path().expect("path")).expect("bytes"),
        original
    );
}

fn restore_state_100441() -> TriggerState {
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = TriggerTarget::with_amount(g(15_000_002), 750);
    state.unlock_population = TriggerTarget::with_amount(g(15_000_002), 750);
    state
}

#[test]
fn modtool_trigger_string_round_trips_and_validates() {
    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unhide_object = target(Some(1_010_052), Some(2));
    state.unlock_object = target(Some(1_010_115), Some(3));
    state.unhide_population = target(Some(15_000_000), Some(50));
    state.unlock_population = target(Some(15_000_001), Some(750));
    let value = modtool_trigger_string(&state);
    assert_eq!(value, "1;1010052;2;1010115;3;15000000;50;15000001;750");
    assert_eq!(parse_modtool_trigger_string(&value).expect("parse"), state);

    // Legacy radio "0" and "3" both mean always true.
    let legacy = parse_modtool_trigger_string("0;1010052;2;1010115;3;15000000;50;15000001;750")
        .expect("legacy mode 0");
    assert_eq!(legacy.mode, TriggerMode::AlwaysTrue);
    assert_eq!(legacy.unhide_object, target(Some(1_010_052), Some(2)));
    assert_eq!(
        parse_modtool_trigger_string("3;;;;;;;")
            .expect("mode 3")
            .mode,
        TriggerMode::AlwaysTrue
    );
    assert!(matches!(
        parse_modtool_trigger_string("9;"),
        Err(TriggerError::InvalidValue { .. })
    ));
    assert!(matches!(
        parse_modtool_trigger_string("1;abc;;;;;;;;"),
        Err(TriggerError::InvalidValue { .. })
    ));
    // Missing trailing fields become empty, like the legacy StringSplit load.
    // Fields 1-4 are the object pairs; fields 5-6 are the unhide population.
    let short = parse_modtool_trigger_string("2;;;;;15000000;50").expect("short");
    assert_eq!(short.mode, TriggerMode::Population);
    assert_eq!(short.unhide_population, target(Some(15_000_000), Some(50)));
    assert_eq!(short.unlock_population, TriggerTarget::EMPTY);
}

// ---------------------------------------------------------------------------
// FINDTRIGGERS / IMPORTTRIGGERS
// ---------------------------------------------------------------------------

#[test]
fn find_triggers_imports_population_pair_and_then_uses_cache() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "130249 [Population Unhide].xml",
        &trigger_definition_asset(
            130_249,
            "Population Unhide",
            &population_condition(15_000_002, 250),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "130251 [Population Unlock].xml",
        &trigger_definition_asset(
            130_251,
            "Population Unlock",
            &population_condition(15_000_002, 750),
            "UnlockAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let pools = AssetPoolIndex::default();
    let mut chooser = FirstCandidate;
    let initial = TriggerState::default();
    let outcome = store
        .find_triggers(&pools, g(601_470), false, &initial, &mut chooser)
        .expect("find triggers");
    let (state, unlock, unhide, imports, cache_path, search) = match outcome {
        TriggerFindOutcome::Resolved {
            state,
            unlock,
            unhide,
            imports,
            cache_path,
            search,
        } => (state, unlock, unhide, imports, cache_path, search),
        other => panic!("expected Resolved, got {other:?}"),
    };
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(250)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(750)));
    assert_eq!(state.unhide_object, TriggerTarget::EMPTY);
    assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    assert_eq!(
        unlock.as_ref().expect("unlock").trigger_id,
        Some(g(130_251))
    );
    assert_eq!(
        unhide.as_ref().expect("unhide").trigger_id,
        Some(g(130_249))
    );
    assert_eq!(
        unlock.as_ref().expect("unlock").trigger_guid,
        Some(g(130_251))
    );
    assert_eq!(search.searched_files, 2);
    assert!(search.skipped.is_empty());
    assert_eq!(search.reachable_guids, vec![g(601_470)]);
    assert_eq!(cache_path, store.cache_path(g(601_470)));

    // Import order: unlock (mode 0) binds both halves to 750, then unhide
    // (mode 1) overrides only the unhide half to 250.
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0].role, TriggerRole::Unlock);
    assert_eq!(imports[1].role, TriggerRole::Unhide);
    let unlock_info = imports[0].info.expect("unlock info");
    assert_eq!(unlock_info.trigger_type, TriggerMode::Population);
    assert_eq!(unlock_info.action_code, 4);
    assert_eq!(unlock_info.amount, 750);
    assert_eq!(unlock_info.population_guid, g(15_000_002));
    let unhide_info = imports[1].info.expect("unhide info");
    assert_eq!(unhide_info.action_code, 5);
    assert_eq!(unhide_info.amount, 250);
    assert_eq!(
        imports[0].template.as_deref(),
        Some("ConditionPlayerCounter")
    );

    // Cache written with FORCE=1: 12 CRLF lines, binding/unhide values.
    assert_eq!(
        fs::read(&cache_path).expect("cache bytes"),
        b"1\r\n5\r\n250\r\n15000002\r\n1\r\n4\r\n750\r\n15000002\r\n\r\n\r\n\r\n\r\n"
    );

    // Second call: the cache is restored without scanning trigger definitions
    // (the directory is now gone).
    fs::remove_dir_all(root.join("Trigger")).expect("remove definitions");
    let mut chooser = FirstCandidate;
    let cached = store
        .find_triggers(&pools, g(601_470), false, &initial, &mut chooser)
        .expect("cached find");
    match cached {
        TriggerFindOutcome::Cached {
            state: restored,
            warnings,
        } => {
            assert_eq!(restored, state);
            assert!(warnings.is_empty());
        }
        other => panic!("expected Cached, got {other:?}"),
    }

    // Force deletes the cache and re-resolves. Recreate the definitions first.
    write_trigger_definition(
        &root,
        "130249 [Population Unhide].xml",
        &trigger_definition_asset(
            130_249,
            "Population Unhide",
            &population_condition(15_000_002, 250),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "130251 [Population Unlock].xml",
        &trigger_definition_asset(
            130_251,
            "Population Unlock",
            &population_condition(15_000_002, 750),
            "UnlockAssets",
            601_470,
        ),
    );
    let mut chooser = FirstCandidate;
    let forced = store
        .find_triggers(&pools, g(601_470), true, &initial, &mut chooser)
        .expect("forced find");
    let TriggerFindOutcome::Resolved {
        state: forced_state,
        ..
    } = forced
    else {
        panic!("expected Resolved after force");
    };
    assert_eq!(forced_state, state);
}

#[test]
fn find_triggers_binds_single_unlock_and_respects_unhide_only_imports() {
    // Only an unlock trigger -> mode 0 binds both halves to its value.
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "130240 [LockOnly].xml",
        &trigger_definition_asset(
            130_240,
            "LockOnly",
            &population_condition(15_000_002, 500),
            "UnlockAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find unlock only");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        unhide,
        imports,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert_eq!(
        unlock.expect("unlock candidate").trigger_id,
        Some(g(130_240))
    );
    assert!(unhide.is_none());
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(500)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(500)));
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].role, TriggerRole::Unlock);

    // Only an unhide trigger -> mode 1 overrides only the unhide half; the
    // previous unlock target stays untouched.
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "130241 [HideOnly].xml",
        &trigger_definition_asset(
            130_241,
            "HideOnly",
            &population_condition(15_000_002, 600),
            "UnhideAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut initial = TriggerState::new(TriggerMode::Population);
    initial.unhide_population = target(Some(15_000_002), Some(111));
    initial.unlock_population = target(Some(15_000_002), Some(999));
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("find unhide only");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        unhide,
        imports,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert!(unlock.is_none());
    assert_eq!(
        unhide.expect("unhide candidate").trigger_id,
        Some(g(130_241))
    );
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(600)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(999)));
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].role, TriggerRole::Unhide);
}

#[test]
fn find_triggers_sets_always_true_and_saves_cache_when_nothing_matches() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    // A valid trigger definition that references a different asset.
    write_trigger_definition(
        &root,
        "130250 [Other].xml",
        &trigger_definition_asset(
            130_250,
            "Other",
            &population_condition(15_000_002, 100),
            "UnlockAssets",
            999_999,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut initial = TriggerState::new(TriggerMode::Objects);
    initial.unhide_object = target(Some(1_010_052), Some(5));
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("find none");
    let TriggerFindOutcome::AlwaysTrue {
        state,
        cache_path,
        search,
    } = outcome
    else {
        panic!("expected AlwaysTrue, got {outcome:?}");
    };
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(
        state.unhide_object, initial.unhide_object,
        "other fields are preserved"
    );
    assert_eq!(search.unlock.len() + search.unhide.len(), 0);
    assert_eq!(search.searched_files, 1);
    assert_eq!(search.skipped.len(), 0);
    assert_eq!(cache_path, store.cache_path(g(601_470)));
    assert_eq!(
        fs::read(&cache_path).expect("cache"),
        b"0\r\n5\r\n\r\n\r\n0\r\n4\r\n\r\n\r\n5\r\n1010052\r\n\r\n\r\n"
    );
}

#[test]
fn find_triggers_reports_no_definitions_and_force_deletes_stale_cache() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let store = TriggerCacheStore::new(&root);
    let mut chooser = FirstCandidate;
    let initial = TriggerState::default();
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("empty definitions");
    assert!(matches!(outcome, TriggerFindOutcome::NoTriggerDefinitions));
    assert!(!store.cache_path(g(601_470)).exists());

    // Existing cache: force=false restores it; force=true deletes it and then
    // reports NoTriggerDefinitions because Trigger/ is still empty.
    store
        .save_state(g(601_470), &TriggerState::new(TriggerMode::Objects), true)
        .expect("seed cache");
    assert!(store.cache_path(g(601_470)).exists());
    let mut chooser = FirstCandidate;
    let cached = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &initial,
            &mut chooser,
        )
        .expect("cached");
    assert!(matches!(cached, TriggerFindOutcome::Cached { .. }));
    let mut chooser = FirstCandidate;
    let forced = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            true,
            &initial,
            &mut chooser,
        )
        .expect("forced no definitions");
    assert!(matches!(forced, TriggerFindOutcome::NoTriggerDefinitions));
    assert!(!store.cache_path(g(601_470)).exists());
}

#[test]
fn find_triggers_skips_malformed_definitions_and_still_writes_cache() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    fs::write(
        root.join("Trigger").join("900 [broken].xml"),
        "<ModOps><ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Trigger</Template>",
    )
    .expect("write broken definition");
    fs::write(
        root.join("Trigger").join("901 [not-a-trigger].xml"),
        "<ModOps><ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Product</Template></Asset></ModOp></ModOps>",
    )
    .expect("write unrelated definition");
    let store = TriggerCacheStore::new(&root);
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find with broken definition");
    let TriggerFindOutcome::AlwaysTrue {
        state,
        search,
        cache_path,
    } = outcome
    else {
        panic!("expected AlwaysTrue");
    };
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(search.searched_files, 2);
    assert_eq!(
        search.skipped.len(),
        1,
        "malformed definition is reported: {:?}",
        search.skipped
    );
    assert!(search.skipped[0].message.contains("malformed"));
    assert!(cache_path.is_file());
}

#[test]
fn find_triggers_chooser_gets_independent_unlock_and_unhide_lists() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "140001 [Unlock A].xml",
        &trigger_definition_asset(
            140_001,
            "Unlock A",
            &population_condition(15_000_002, 100),
            "UnlockAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "140002 [Unlock B].xml",
        &trigger_definition_asset(
            140_002,
            "Unlock B",
            &population_condition(15_000_002, 200),
            "UnlockAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "140003 [Unhide C].xml",
        &trigger_definition_asset(
            140_003,
            "Unhide C",
            &population_condition(15_000_002, 300),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "140004 [Unhide D].xml",
        &trigger_definition_asset(
            140_004,
            "Unhide D",
            &population_condition(15_000_002, 400),
            "UnhideAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    // Choose the second candidate for each role: Unlock B, Unhide D.
    let mut seen = Vec::new();
    let mut closure =
        |role: TriggerRole, candidates: &[modtool_features::triggers::TriggerDefinitionFile]| {
            seen.push((
                role,
                candidates
                    .iter()
                    .map(|candidate| {
                        candidate
                            .path
                            .file_name()
                            .expect("file name")
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect::<Vec<_>>(),
            ));
            Some(1)
        };
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut closure,
        )
        .expect("find with chooser");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        unhide,
        imports,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].0, TriggerRole::Unlock);
    assert_eq!(
        seen[0].1,
        vec!["140001 [Unlock A].xml", "140002 [Unlock B].xml"]
    );
    assert_eq!(seen[1].0, TriggerRole::Unhide);
    // The 5.5 code passed the unlock list to the unhide chooser (bug fixed).
    assert_eq!(
        seen[1].1,
        vec!["140003 [Unhide C].xml", "140004 [Unhide D].xml"]
    );
    assert_eq!(unlock.expect("unlock").trigger_id, Some(g(140_002)));
    assert_eq!(unhide.expect("unhide").trigger_id, Some(g(140_004)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(200)));
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(400)));
    assert_eq!(imports.len(), 2);
    assert!(imports[0].file.ends_with("140002 [Unlock B].xml"));
    assert!(imports[1].file.ends_with("140004 [Unhide D].xml"));

    // An out-of-range chooser answer falls back to the first candidate.
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    write_trigger_definition(
        &root,
        "150001 [First].xml",
        &trigger_definition_asset(
            150_001,
            "First",
            &population_condition(15_000_002, 100),
            "UnhideAssets",
            601_470,
        ),
    );
    write_trigger_definition(
        &root,
        "150002 [Second].xml",
        &trigger_definition_asset(
            150_002,
            "Second",
            &population_condition(15_000_002, 200),
            "UnhideAssets",
            601_470,
        ),
    );
    let store = TriggerCacheStore::new(&root);
    let mut out_of_range =
        |_: TriggerRole, _: &[modtool_features::triggers::TriggerDefinitionFile]| Some(99);
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut out_of_range,
        )
        .expect("find out of range");
    let TriggerFindOutcome::Resolved { state, imports, .. } = outcome else {
        panic!("expected Resolved");
    };
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(100)));
    assert!(imports[0].file.ends_with("150001 [First].xml"));
}

#[test]
fn import_trigger_generalizes_to_object_unlock_and_always_true_conditions() {
    let temp = tempfile::tempdir().expect("tempdir");

    // ConditionEvent: first condition's ContextAsset/EventCount are imported.
    let event_condition = "<Template>ConditionEvent</Template>\n<Values>\n<Condition/>\n<ConditionEvent>\n<ConditionEvent>ObjectBuilt</ConditionEvent>\n<ContextAsset>1010052</ContextAsset>\n<EventCount>4</EventCount>\n</ConditionEvent>\n<ConditionPropsNegatable/>\n</Values>";
    let event_asset =
        trigger_definition_asset(160_001, "Event", event_condition, "UnlockAssets", 601_470);
    let event_path = temp.path().join("event.xml");
    fs::write(&event_path, wrap_asset(&event_asset)).expect("write event");
    let imported = import_trigger_file(&event_path, TriggerRole::Unlock).expect("import event");
    assert_eq!(imported.template.as_deref(), Some("ConditionEvent"));
    assert_eq!(imported.trigger_guid, Some(g(160_001)));
    let info = imported.update.expect("event update");
    assert_eq!(info.mode, Some(TriggerMode::Objects));
    assert_eq!(
        info.unhide_object,
        TriggerTargetUpdate {
            guid: Some(g(1_010_052)),
            amount: Some(4)
        }
    );
    assert_eq!(
        info.unlock_object, info.unhide_object,
        "mode 0 binds both halves"
    );
    assert!(imported.info.is_none());
    let mut state = TriggerState::new(TriggerMode::AlwaysTrue);
    imported.apply_to(&mut state);
    assert_eq!(state.mode, TriggerMode::Objects);
    assert_eq!(state.unhide_object, target(Some(1_010_052), Some(4)));
    assert_eq!(state.unlock_object, target(Some(1_010_052), Some(4)));

    // Mode 1 sets only the unhide half.
    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unlock_object = target(Some(1_010_115), Some(9));
    let imported = import_trigger_file(&event_path, TriggerRole::Unhide).expect("import unhide");
    imported.apply_to(&mut state);
    assert_eq!(state.unhide_object, target(Some(1_010_052), Some(4)));
    assert_eq!(state.unlock_object, target(Some(1_010_115), Some(9)));

    // ConditionUnlocked -> Unlock mode with the UnlockNeeded target.
    let unlocked_condition = "<Template>ConditionUnlocked</Template>\n<Values>\n<Condition/>\n<ConditionUnlocked>\n<UnlockNeeded>1010520</UnlockNeeded>\n</ConditionUnlocked>\n<ConditionPropsNegatable/>\n</Values>";
    let unlocked_asset = trigger_definition_asset(
        160_002,
        "Unlocked",
        unlocked_condition,
        "UnlockAssets",
        601_470,
    );
    let unlocked_path = temp.path().join("unlocked.xml");
    fs::write(&unlocked_path, wrap_asset(&unlocked_asset)).expect("write unlocked");
    let imported =
        import_trigger_file(&unlocked_path, TriggerRole::Unlock).expect("import unlocked");
    let update = imported.update.expect("unlocked update");
    assert_eq!(update.mode, Some(TriggerMode::Unlock));
    assert_eq!(update.unhide_object.guid, Some(g(1_010_520)));
    assert_eq!(update.unlock_object.guid, Some(g(1_010_520)));
    assert_eq!(update.unhide_object.amount, None);
    assert!(imported.info.is_none());

    // ConditionAlwaysTrue -> mode only.
    let always_asset = trigger_definition_asset(
        160_003,
        "Always",
        "<Template>ConditionAlwaysTrue</Template>\n<Values>\n<Condition/>\n</Values>",
        "UnlockAssets",
        601_470,
    );
    let always_path = temp.path().join("always.xml");
    fs::write(&always_path, wrap_asset(&always_asset)).expect("write always");
    let imported = import_trigger_file(&always_path, TriggerRole::Unlock).expect("import always");
    let update = imported.update.expect("always update");
    assert_eq!(update.mode, Some(TriggerMode::AlwaysTrue));
    assert!(update.unhide_object.is_empty());
    assert!(update.unhide_population.is_empty());

    // Population with a missing amount: radio is still set (legacy did
    // HANDLETRIGGERRADIO before checking values) but no legacy info is
    // produced because both values are required.
    let partial_pop = "<Template>ConditionPlayerCounter</Template>\n<Values>\n<Condition/>\n<ConditionPlayerCounter>\n<PlayerCounter>PopulationByLevel</PlayerCounter>\n<Context>15000002</Context>\n</ConditionPlayerCounter>\n</Values>";
    let partial_asset =
        trigger_definition_asset(160_004, "Partial", partial_pop, "UnlockAssets", 601_470);
    let partial_path = temp.path().join("partial.xml");
    fs::write(&partial_path, wrap_asset(&partial_asset)).expect("write partial");
    let imported = import_trigger_file(&partial_path, TriggerRole::Unlock).expect("import partial");
    let update = imported.update.expect("partial update");
    assert_eq!(update.mode, Some(TriggerMode::Population));
    assert_eq!(update.unhide_population.guid, Some(g(15_000_002)));
    assert_eq!(update.unhide_population.amount, None);
    assert_eq!(update.unlock_population.guid, Some(g(15_000_002)));
    assert!(imported.info.is_none());

    // Unknown template -> no update, but the template is reported.
    let unknown_condition = "<Template>ConditionIsDLCActive</Template>\n<Values><Condition/><ConditionIsDLCActive><DLC>10</DLC></ConditionIsDLCActive></Values>";
    let unknown_asset = trigger_definition_asset(
        160_005,
        "Unknown",
        unknown_condition,
        "UnlockAssets",
        601_470,
    );
    let unknown_path = temp.path().join("unknown.xml");
    fs::write(&unknown_path, wrap_asset(&unknown_asset)).expect("write unknown");
    let imported = import_trigger_file(&unknown_path, TriggerRole::Unlock).expect("import unknown");
    assert_eq!(imported.template.as_deref(), Some("ConditionIsDLCActive"));
    assert!(imported.update.is_none());
    assert!(imported.info.is_none());
}

#[test]
fn import_trigger_resolves_by_id_with_mod_preference_and_validates_the_id() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let base = trigger_definition_asset(
        111,
        "Base",
        &population_condition(15_000_002, 100),
        "UnlockAssets",
        601_470,
    );
    let modified = trigger_definition_asset(
        111,
        "Modified",
        &population_condition(15_000_002, 200),
        "UnlockAssets",
        601_470,
    );
    fs::write(root.join("Trigger/111 [Name].xml"), wrap_asset(&base)).expect("write base");
    fs::write(
        root.join("Trigger/111 [Name_MOD].xml"),
        wrap_asset(&modified),
    )
    .expect("write mod");

    let plain = TriggerCacheStore::new(&root);
    let imported = plain
        .import_trigger("111", TriggerRole::Unlock)
        .expect("import by id")
        .expect("file found");
    assert!(imported.file.ends_with("111 [Name].xml"));
    assert_eq!(imported.info.expect("info").amount, 100);

    let prefer = TriggerCacheStore::new(&root).with_prefer_mods(true);
    let imported = prefer
        .import_trigger("111", TriggerRole::Unlock)
        .expect("import mod")
        .expect("file found");
    assert!(imported.file.ends_with("111 [Name_MOD].xml"));
    assert_eq!(imported.info.expect("info").amount, 200);

    // Invalid IDs (wildcards, traversal, letters) are rejected before any
    // filesystem globbing.
    assert!(matches!(
        plain.import_trigger("abc", TriggerRole::Unlock),
        Err(TriggerError::InvalidTriggerId(_))
    ));
    assert!(matches!(
        plain.find_trigger_definition_file("1*"),
        Err(TriggerError::InvalidTriggerId(_))
    ));
    assert!(matches!(
        plain.find_trigger_definition_file("../111"),
        Err(TriggerError::InvalidTriggerId(_))
    ));
    assert!(
        plain
            .import_trigger("999", TriggerRole::Unlock)
            .expect("missing id")
            .is_none()
    );
}

#[test]
fn find_triggers_imports_the_selected_file_not_the_mod_variant() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    // Both files match the same asset; the selected (first) one is the
    // non-_MOD file. With prefer_mods enabled, IMPORTTRIGGERS by ID would
    // re-resolve to the _MOD sibling, but FINDTRIGGERS must import the exact
    // candidate that was selected.
    fs::write(
        root.join("Trigger/222 [A].xml"),
        wrap_asset(&trigger_definition_asset(
            222,
            "A",
            &population_condition(15_000_002, 111),
            "UnhideAssets",
            601_470,
        )),
    )
    .expect("write A");
    fs::write(
        root.join("Trigger/222 [A_MOD].xml"),
        wrap_asset(&trigger_definition_asset(
            222,
            "A_MOD",
            &population_condition(15_000_002, 222),
            "UnhideAssets",
            601_470,
        )),
    )
    .expect("write A_MOD");
    let store = TriggerCacheStore::new(&root).with_prefer_mods(true);
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &AssetPoolIndex::default(),
            g(601_470),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find");
    let TriggerFindOutcome::Resolved {
        state,
        imports,
        unhide,
        ..
    } = outcome
    else {
        panic!("expected Resolved");
    };
    assert_eq!(
        unhide.expect("unhide").path.file_name().expect("name"),
        "222 [A].xml"
    );
    assert_eq!(imports.len(), 1);
    assert!(imports[0].file.ends_with("222 [A].xml"));
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(111)));

    // The standalone FILENAMEWILD-style import still honours prefer_mods.
    let imported = store
        .import_trigger("222", TriggerRole::Unhide)
        .expect("import")
        .expect("file");
    assert!(imported.file.ends_with("222 [A_MOD].xml"));
    assert_eq!(imported.info.expect("info").amount, 222);
}

// ---------------------------------------------------------------------------
// FINDINASSETPOOL (document and legacy cache)
// ---------------------------------------------------------------------------

fn pool_asset_xml(pool_guid: u32, name: &str, member_texts: &[&str]) -> String {
    let items: Vec<String> = member_texts
        .iter()
        .map(|member| format!("<Item>\n<Asset>{member}</Asset>\n</Item>"))
        .collect();
    format!(
        "<Asset>\n<Template>AssetPool</Template>\n<Values>\n<Standard>\n<GUID>{pool_guid}</GUID>\n<Name>{name}</Name>\n</Standard>\n<AssetPool>\n<AssetList>\n{}\n</AssetList>\n</AssetPool>\n</Values>\n</Asset>",
        items.join("\n")
    )
}

fn assets_document(pool_assets: &[String]) -> Document {
    let text = format!(
        "<AssetList>\n<Assets>\n{}\n</Assets>\n</AssetList>",
        pool_assets.join("\n")
    );
    Document::parse(&text).expect("assets document")
}

#[test]
fn asset_pool_index_from_document_matches_find_in_asset_pool_semantics() {
    let document = assets_document(&[
        pool_asset_xml(
            100_653,
            "asset pool imperial kontors",
            &["118940", "118941"],
        ),
        pool_asset_xml(100_654, "pool with umlaut", &["118940", "999999"]),
        pool_asset_xml(100_655, "pool with bad member", &["118940", "oops"]),
    ]);
    let index = AssetPoolIndex::from_document(&document);
    assert_eq!(index.pools().len(), 3);
    assert_eq!(
        index.pools()[0],
        modtool_features::triggers::AssetPoolEntry {
            id: g(100_653),
            name: Some("asset pool imperial kontors".to_owned()),
            source_file: None,
            members: vec![g(118_940), g(118_941)],
        }
    );
    assert_eq!(index.warnings().len(), 1, "{:?}", index.warnings());
    assert!(index.warnings()[0].contains("oops"));

    let matches = index.find_in_asset_pool(g(118_940));
    assert_eq!(matches.requested, g(118_940));
    assert_eq!(matches.pool_ids, vec![g(100_653), g(100_654), g(100_655)]);
    assert_eq!(
        matches.reachable_guids(),
        vec![g(118_940), g(100_653), g(100_654), g(100_655)]
    );
    let matches = index.find_in_asset_pool(g(118_941));
    assert_eq!(matches.pool_ids, vec![g(100_653)]);
    let none = index.find_in_asset_pool(g(123_456));
    assert!(none.pool_ids.is_empty());
    assert_eq!(none.reachable_guids(), vec![g(123_456)]);

    // Duplicate members are deduplicated in the legacy return array.
    let duplicate = AssetPoolIndex::from_document(&assets_document(&[pool_asset_xml(
        100_656,
        "duplicate",
        &["118940", "118940"],
    )]));
    let matches = duplicate.find_in_asset_pool(g(118_940));
    assert_eq!(matches.pool_ids, vec![g(100_656)]);
    assert_eq!(matches.reachable_guids(), vec![g(118_940), g(100_656)]);
}

#[test]
fn asset_pool_index_from_legacy_cache_handles_legacy_encoding_and_bad_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("EditorFiles");
    fs::create_dir_all(root.join("_lAssets")).expect("create _lAssets");
    fs::create_dir_all(root.join("_tAll")).expect("create _tAll");
    fs::create_dir_all(root.join("_lAssets_Items")).expect("create _lAssets_Items");

    // xml.list written as Windows-1252 with CRLF and a mixed-case name
    // ("Xml.List", no exact "xml.list" file).
    let mut list = Vec::new();
    list.extend_from_slice(b"100653 [asset pool imperial kontors].xml\r\n");
    list.extend_from_slice("100654 [pool umlaut ".as_bytes());
    list.push(0xE4); // Windows-1252 'ä'
    list.extend_from_slice(b"].xml\r\n");
    list.extend_from_slice(b"100655 [missing].xml\r\n");
    list.extend_from_slice(b"100656 [malformed].xml\r\n");
    list.extend_from_slice(b"badname [x].xml\r\n");
    list.extend_from_slice(b"../evil.xml\r\n");
    fs::write(root.join("_lAssets/Xml.List"), &list).expect("write list");
    fs::write(
        root.join("_tAll/100653 [asset pool imperial kontors].xml"),
        wrap_asset(&pool_asset_xml(
            100_653,
            "Imperial Kontors",
            &["118940", "118941"],
        )),
    )
    .expect("write pool 100653");
    fs::write(
        root.join("_tAll/100654 [pool umlaut ä].xml"),
        wrap_asset(&pool_asset_xml(100_654, "Umlaut Pool", &["118940"])),
    )
    .expect("write pool 100654");
    fs::write(
        root.join("_tAll/100656 [malformed].xml"),
        "<Asset><AssetPool>",
    )
    .expect("write malformed pool");

    let index = AssetPoolIndex::from_legacy_cache(&root, AssetPoolScope::Default)
        .expect("legacy asset pool index");
    assert_eq!(index.pools().len(), 2);
    assert_eq!(index.pools()[0].id, g(100_653));
    assert_eq!(index.pools()[0].name.as_deref(), Some("Imperial Kontors"));
    assert_eq!(
        index.pools()[0].source_file.as_deref(),
        Some("100653 [asset pool imperial kontors].xml")
    );
    assert_eq!(index.pools()[0].members, vec![g(118_940), g(118_941)]);
    assert_eq!(
        index.pools()[1].id,
        g(100_654),
        "Windows-1252 list name resolved"
    );
    assert_eq!(index.pools()[1].members, vec![g(118_940)]);
    assert!(
        index.warnings().len() >= 4,
        "warnings: {:?}",
        index.warnings()
    );
    let joined = index.warnings().join("\n");
    assert!(
        joined.contains("100655"),
        "missing pool file is reported: {joined}"
    );
    assert!(
        joined.contains("100656"),
        "malformed pool file is reported: {joined}"
    );
    assert!(
        joined.contains("badname"),
        "non-numeric prefix is reported: {joined}"
    );
    assert!(
        joined.contains("unsafe"),
        "path traversal is reported: {joined}"
    );

    let matches = index.find_in_asset_pool(g(118_940));
    assert_eq!(matches.pool_ids, vec![g(100_653), g(100_654)]);
    assert_eq!(
        matches.reachable_guids(),
        vec![g(118_940), g(100_653), g(100_654)]
    );
    assert_eq!(
        index.find_in_asset_pool(g(118_941)).pool_ids,
        vec![g(100_653)]
    );

    // Item scope uses _lAssets_Items.
    fs::write(
        root.join("_lAssets_Items/xml.list"),
        "100700 [item pool].xml\n",
    )
    .expect("write item list");
    fs::write(
        root.join("_tAll/100700 [item pool].xml"),
        "<Asset><AssetPool><AssetList><Item><Asset>191388</Asset></Item></AssetList></AssetPool></Asset>",
    )
    .expect("write item pool");
    let items =
        AssetPoolIndex::from_legacy_cache(&root, AssetPoolScope::Items).expect("item index");
    assert_eq!(items.pools().len(), 1);
    assert_eq!(
        items.find_in_asset_pool(g(191_388)).pool_ids,
        vec![g(100_700)]
    );

    // A missing xml.list in an existing scope directory is a structured error.
    fs::create_dir_all(root.join("empty/_lAssets")).expect("create empty scope");
    assert!(matches!(
        AssetPoolIndex::from_legacy_cache(&root.join("empty"), AssetPoolScope::Default),
        Err(TriggerError::MissingFile(_))
    ));
}

#[test]
fn find_triggers_matches_assets_through_pool_membership_only() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let pools = AssetPoolIndex::from_document(&assets_document(&[pool_asset_xml(
        100_653,
        "pool",
        &["118940"],
    )]));
    // Trigger unlocks pool 100653 (not the asset itself).
    write_trigger_definition(
        &root,
        "150001 [PoolUnlock].xml",
        &trigger_definition_asset(
            150_001,
            "PoolUnlock",
            &population_condition(15_000_002, 100),
            "UnlockAssets",
            100_653,
        ),
    );
    // Trigger only references an UnlockGroups entry: legacy XPath only reads
    // UnlockAssets/UnhideAssets item assets, so it must not match.
    let group_only = "<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>150002</GUID>\n<Name>GroupOnly</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n<Template>ConditionAlwaysTrue</Template>\n</TriggerCondition>\n<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n<UnlockGroups>\n<Item>\n<Group>100653</Group>\n</Item>\n</UnlockGroups>\n</ActionUnlockAsset>\n</Values>\n</TriggerAction>\n</Item>\n</TriggerActions>\n</Trigger>\n</Values>\n</Asset>";
    fs::write(
        root.join("Trigger/150002 [GroupOnly].xml"),
        wrap_asset(group_only),
    )
    .expect("write group-only trigger");
    let store = TriggerCacheStore::new(&root);

    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &pools,
            g(118_940),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find by pool");
    let TriggerFindOutcome::Resolved {
        state,
        unlock,
        search,
        ..
    } = outcome
    else {
        panic!("expected Resolved through pool membership");
    };
    assert_eq!(search.reachable_guids, vec![g(118_940), g(100_653)]);
    assert_eq!(search.unlock.len(), 1);
    assert_eq!(unlock.expect("unlock").trigger_id, Some(g(150_001)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(100)));
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(100)));

    // A different asset is not matched by the pool or by the group entry.
    let mut chooser = FirstCandidate;
    let outcome = store
        .find_triggers(
            &pools,
            g(118_941),
            false,
            &TriggerState::default(),
            &mut chooser,
        )
        .expect("find other asset");
    let TriggerFindOutcome::AlwaysTrue { search, .. } = outcome else {
        panic!("expected AlwaysTrue for an unrelated asset");
    };
    assert!(search.unlock.is_empty());
    assert!(search.unhide.is_empty());
}

// ---------------------------------------------------------------------------
// Participants (UPDATEPARTICIPANT / GETPARTICIPANTNUMFORNAME)
// ---------------------------------------------------------------------------

#[test]
fn participant_tables_match_autoi_constants() {
    assert_eq!(PARTICIPANTS.len(), 12);
    assert_eq!(PARTICIPANTS[0].key, "Resident_tier01_atWork");
    assert_eq!(PARTICIPANTS[0].friendly, "Farmer");
    assert_eq!(PARTICIPANTS[0].friendly_german, "Bauer");
    assert_eq!(PARTICIPANTS[0].workforce, g(1_010_052));
    assert_eq!(PARTICIPANTS[0].residents, g(15_000_000));
    assert_eq!(PARTICIPANTS[0].image, "Resident_tier01_atWork.jpg");
    assert_eq!(PARTICIPANTS[0].quick_build_menu, g(25_000_189));
    assert_eq!(PARTICIPANTS[0].quick_product, g(1_000_178));
    assert_eq!(PARTICIPANTS[0].quick_region, ParticipantRegion::Moderate);

    let expected_regions = [
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Moderate,
        ParticipantRegion::Colony01,
        ParticipantRegion::Colony01,
        ParticipantRegion::Arctic,
        ParticipantRegion::Arctic,
        ParticipantRegion::Africa,
        ParticipantRegion::Africa,
        ParticipantRegion::Moderate,
    ];
    for (index, region) in expected_regions.into_iter().enumerate() {
        assert_eq!(
            PARTICIPANTS[index].quick_region, region,
            "participant {index}"
        );
    }
    // Africa's third tier (Scholar) uses the Moderate research menu 502107 and
    // research center 118938; this is intentional, not an off-by-one.
    assert_eq!(PARTICIPANTS[11].key, "Africa_Resident_tier03");
    assert_eq!(PARTICIPANTS[11].friendly, "Scholar");
    assert_eq!(PARTICIPANTS[11].quick_build_menu, g(502_107));
    assert_eq!(PARTICIPANTS[11].quick_product, g(118_938));
    assert_eq!(PARTICIPANTS[4].quick_build_menu, g(500_447));
    assert_eq!(PARTICIPANTS[5].quick_build_menu, g(25_000_193));
    assert_eq!(PARTICIPANTS[6].quick_build_menu, g(25_000_194));
    assert_eq!(PARTICIPANTS[7].quick_build_menu, g(112_790));
    assert_eq!(PARTICIPANTS[8].quick_build_menu, g(112_791));
    assert_eq!(PARTICIPANTS[9].quick_build_menu, g(114_553));
    assert_eq!(PARTICIPANTS[10].quick_build_menu, g(114_554));
    assert_eq!(PARTICIPANTS[11].workforce, g(124_478));
    assert_eq!(PARTICIPANTS[11].residents, g(118_745));

    // No duplicate keys, workforce or resident GUIDs.
    let mut keys: Vec<&str> = PARTICIPANTS.iter().map(|p| p.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 12);
    let mut residents: Vec<u32> = PARTICIPANTS.iter().map(|p| p.residents.value()).collect();
    residents.sort_unstable();
    residents.dedup();
    assert_eq!(residents.len(), 12);
}

#[test]
fn participant_num_for_name_is_case_insensitive_substring_lookup() {
    assert_eq!(participant_num_for_name("Resident_tier02"), Some(1));
    assert_eq!(participant_num_for_name("resident_tier02"), Some(1));
    assert_eq!(participant_num_for_name("SA_Resident_tier01"), Some(5));
    assert_eq!(
        participant_num_for_name("sa_resident_tier02_atwork"),
        Some(6)
    );
    assert_eq!(participant_num_for_name("Arctic_Resident_tier01"), Some(7));
    assert_eq!(participant_num_for_name("Africa_Resident_tier03"), Some(11));
    assert_eq!(participant_num_for_name("tier01"), Some(0));
    assert_eq!(participant_num_for_name("Resident"), Some(0));
    assert_eq!(participant_num_for_name("Void_Trader"), None);
    assert_eq!(participant_num_for_name(""), None);
    // Exact participant lookup used by UPDATEPARTICIPANT is case-insensitive.
    assert_eq!(
        participant_for_key("resident_tier01_atwork").map(|p| p.friendly),
        Some("Farmer")
    );
    assert!(participant_for_key("Void_Trader").is_none());
}

#[test]
fn participant_quick_update_matches_autoi_state_and_build_menu_row() {
    let names = names_for(&[
        (25_000_192, "moderate construction menu 4 (tier)"),
        (500_016, "residence tier04"),
        (502_107, "moderate construction menu Scholars (tier)"),
        (118_938, "ResearchCenter_01"),
    ]);
    let update = participant_quick_update("Resident_tier04_atWork", &names);
    let participant = update.participant.expect("matched participant");
    assert_eq!(participant.friendly, "Engineer");
    assert_eq!(update.mode, TriggerMode::Population);
    assert_eq!(update.region, Some(ParticipantRegion::Moderate));
    assert_eq!(update.maintenance_guid, Some(g(1_010_117)));
    assert_eq!(update.update.mode, Some(TriggerMode::Population));
    assert_eq!(
        update.update.unhide_population,
        TriggerTargetUpdate {
            guid: Some(g(15_000_003)),
            amount: Some(1),
        }
    );
    assert_eq!(
        update.update.unlock_population,
        update.update.unhide_population
    );
    assert!(update.update.unhide_object.is_empty());
    assert!(update.update.unlock_object.is_empty());
    assert_eq!(
        update.build_menu.maintenance_name,
        "moderate construction menu 4 (tier)"
    );
    assert_eq!(update.build_menu.position, "before");
    assert_eq!(update.build_menu.product_name, "residence tier04");
    assert_eq!(update.build_menu.maintenance_guid, Some(g(25_000_192)));
    assert_eq!(update.build_menu.product_guid, Some(g(500_016)));
    assert_eq!(update.build_menu.flag, 0);
    assert_eq!(update.build_menu.default_pos, 1);
    assert_eq!(
        update.build_menu.pipe_line(),
        "moderate construction menu 4 (tier)|before|residence tier04|25000192|500016|0|1"
    );
    assert_eq!(update.build_menu.columns().len(), 7);

    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unhide_object = target(Some(1_010_052), Some(9));
    update.apply_to(&mut state);
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_003), Some(1)));
    assert_eq!(state.unlock_population, target(Some(15_000_003), Some(1)));
    assert_eq!(
        state.unhide_object,
        target(Some(1_010_052), Some(9)),
        "object fields are untouched"
    );

    // Scholar row (index 11) uses the Moderate region and research menu.
    let scholar = participant_quick_update("africa_resident_tier03", &names);
    assert_eq!(scholar.participant.expect("scholar").friendly, "Scholar");
    assert_eq!(scholar.region, Some(ParticipantRegion::Moderate));
    assert_eq!(scholar.maintenance_guid, Some(g(124_478)));
    assert_eq!(scholar.build_menu.maintenance_guid, Some(g(502_107)));
    assert_eq!(scholar.build_menu.product_guid, Some(g(118_938)));
    assert_eq!(
        scholar.build_menu.pipe_line(),
        "moderate construction menu Scholars (tier)|before|ResearchCenter_01|502107|118938|0|1"
    );
    assert_eq!(scholar.update.unhide_population.guid, Some(g(118_745)));

    // Unknown participant: blank row, Population radio, no target changes.
    let unknown = participant_quick_update("Void_Trader", &names);
    assert!(unknown.participant.is_none());
    assert_eq!(unknown.region, None);
    assert_eq!(unknown.maintenance_guid, None);
    assert_eq!(unknown.mode, TriggerMode::Population);
    assert_eq!(unknown.update.mode, Some(TriggerMode::Population));
    assert!(unknown.update.unhide_population.is_empty());
    assert!(unknown.update.unlock_population.is_empty());
    assert_eq!(unknown.build_menu.pipe_line(), "|before||||0|1");
    let mut state = TriggerState::new(TriggerMode::AlwaysTrue);
    unknown.apply_to(&mut state);
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, TriggerTarget::EMPTY);
}

// ---------------------------------------------------------------------------
// HANDLETRIGGERRADIO / CHECKTRIGGERRADIO state logic
// ---------------------------------------------------------------------------

#[test]
fn radio_layouts_match_handletriggerradio_for_all_four_modes() {
    use TriggerRadioControl::{
        Label1, Label2, UnhideObjectAmount, UnhideObjectButton, UnhidePopulationAmount,
        UnhidePopulationButton, UnlockObjectAmount, UnlockObjectButton, UnlockPopulationAmount,
        UnlockPopulationButton,
    };
    const ALL: [TriggerRadioControl; 10] = [
        Label1,
        Label2,
        UnhideObjectButton,
        UnlockObjectButton,
        UnhideObjectAmount,
        UnlockObjectAmount,
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ];

    let always = handle_trigger_radio(TriggerMode::AlwaysTrue);
    assert_eq!(always.checked, TriggerMode::AlwaysTrue);
    assert_eq!(always.updates.len(), 10);
    assert!(
        always.updates.iter().all(|update| update.visible.is_none()),
        "AlwaysTrue never changes visibility"
    );
    for control in ALL {
        assert_eq!(
            always.state_of(control),
            (false, true),
            "AlwaysTrue disables {control:?}"
        );
    }

    let objects = handle_trigger_radio(TriggerMode::Objects);
    assert_eq!(objects.checked, TriggerMode::Objects);
    assert_eq!(objects.updates.len(), 10);
    assert_eq!(objects.state_of(Label1), (true, true));
    assert_eq!(objects.state_of(Label2), (true, true));
    for control in [
        UnhideObjectButton,
        UnlockObjectButton,
        UnhideObjectAmount,
        UnlockObjectAmount,
    ] {
        assert_eq!(
            objects.state_of(control),
            (true, true),
            "Objects shows/enables {control:?}"
        );
    }
    for control in [
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ] {
        assert_eq!(
            objects.state_of(control),
            (true, false),
            "Objects hides {control:?}"
        );
    }

    let population = handle_trigger_radio(TriggerMode::Population);
    assert_eq!(population.checked, TriggerMode::Population);
    assert_eq!(population.state_of(Label1), (true, true));
    assert_eq!(population.state_of(Label2), (true, true));
    for control in [
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ] {
        assert_eq!(
            population.state_of(control),
            (true, true),
            "Population shows/enables {control:?}"
        );
    }
    for control in [
        UnhideObjectButton,
        UnlockObjectButton,
        UnhideObjectAmount,
        UnlockObjectAmount,
    ] {
        assert_eq!(
            population.state_of(control),
            (true, false),
            "Population hides {control:?}"
        );
    }

    let unlock = handle_trigger_radio(TriggerMode::Unlock);
    assert_eq!(unlock.checked, TriggerMode::Unlock);
    assert_eq!(unlock.state_of(Label1), (true, true));
    assert_eq!(unlock.state_of(Label2), (true, true));
    assert_eq!(unlock.state_of(UnhideObjectButton), (true, true));
    assert_eq!(unlock.state_of(UnlockObjectButton), (true, true));
    // Unlock mode keeps the object amount inputs enabled but hides them
    // (lines 57374-57379); it keeps the selection buttons visible.
    assert_eq!(unlock.state_of(UnhideObjectAmount), (true, false));
    assert_eq!(unlock.state_of(UnlockObjectAmount), (true, false));
    for control in [
        UnhidePopulationButton,
        UnlockPopulationButton,
        UnhidePopulationAmount,
        UnlockPopulationAmount,
    ] {
        assert_eq!(
            unlock.state_of(control),
            (true, false),
            "Unlock hides {control:?}"
        );
    }
}

#[test]
fn radio_line_helpers_match_gettriggers_and_settriggers() {
    assert_eq!(get_triggers_line(Some(TriggerMode::Objects)), "1");
    assert_eq!(get_triggers_line(Some(TriggerMode::Population)), "2");
    assert_eq!(get_triggers_line(Some(TriggerMode::AlwaysTrue)), "3");
    assert_eq!(get_triggers_line(Some(TriggerMode::Unlock)), "4");
    assert_eq!(get_triggers_line(None), "0");
    assert_eq!(set_triggers_line("1"), Some(TriggerMode::Objects));
    assert_eq!(set_triggers_line("2"), Some(TriggerMode::Population));
    assert_eq!(set_triggers_line("3"), Some(TriggerMode::AlwaysTrue));
    assert_eq!(set_triggers_line("4"), Some(TriggerMode::Unlock));
    assert_eq!(set_triggers_line("0"), None);
    assert_eq!(set_triggers_line(""), None);
    assert_eq!(set_triggers_line("5"), None);
    let state = TriggerState::new(TriggerMode::Unlock);
    assert_eq!(state.radio_line(), "4");
}

#[test]
fn role_and_target_helper_semantics_match_the_legacy_constants() {
    assert_eq!(TriggerRole::from_legacy_import_mode(0), TriggerRole::Unlock);
    assert_eq!(TriggerRole::from_legacy_import_mode(1), TriggerRole::Unhide);
    assert_eq!(TriggerRole::from_legacy_import_mode(9), TriggerRole::Unhide);
    assert_eq!(TriggerRole::Unlock.legacy_import_mode(), 0);
    assert_eq!(TriggerRole::Unhide.legacy_import_mode(), 1);
    assert_eq!(TriggerRole::Unlock.cache_action_code(), 4);
    assert_eq!(TriggerRole::Unhide.cache_action_code(), 5);
    assert_eq!(TriggerRole::Unhide.collector_label(), "trigger unhide");
    assert_eq!(TriggerRole::Unlock.collector_label(), "trigger unlock");
    assert_eq!(TriggerRole::Unhide.to_string(), "unhide");
    assert_eq!(TriggerRole::Unlock.to_string(), "unlock");

    let empty = TriggerTarget::EMPTY;
    assert_eq!(empty.effective_guid(), None);
    assert_eq!(empty.resolved_amount(), 1);
    assert_eq!(target(None, Some(0)).resolved_amount(), 1);
    assert_eq!(target(None, Some(5)).resolved_amount(), 5);
    assert_eq!(target(Some(0), Some(1)).effective_guid(), None);
    assert_eq!(target(Some(42), Some(1)).effective_guid(), Some(g(42)));
    let update = TriggerTargetUpdate {
        guid: Some(g(1)),
        amount: None,
    };
    let mut applied = TriggerTarget::with_amount(g(9), 9);
    update.apply_to(&mut applied);
    assert_eq!(applied, target(Some(1), Some(9)));
    assert!(TriggerTargetUpdate::default().is_empty());
    assert!(TriggerStateUpdate::default().is_empty());
    assert_eq!(
        TriggerStateUpdate {
            mode: Some(TriggerMode::Objects),
            ..TriggerStateUpdate::default()
        }
        .into_state()
        .mode,
        TriggerMode::Objects
    );

    // Fragment resolution / fallback flags.
    let ok = TriggerFragment::Object {
        role: TriggerRole::Unhide,
        target: target(Some(1), None),
    };
    assert_eq!(ok.output_kind(), TriggerOutputKind::Event);
    assert!(!ok.is_fallback());
    let missing = TriggerFragment::Object {
        role: TriggerRole::Unhide,
        target: TriggerTarget::EMPTY,
    };
    assert_eq!(missing.output_kind(), TriggerOutputKind::AlwaysTrue);
    assert!(missing.is_fallback());
    assert_eq!(missing.effective_target(), None);
    assert_eq!(TriggerOutputOptions::default().anchor_guid, g(130_248));
    assert!(!TriggerCreateOptions::default().create_reset_trigger);
    assert!(
        TriggerCreateOptions::default()
            .with_reset_trigger(true)
            .create_reset_trigger
    );
}

#[test]
fn object_and_population_selection_binding_matches_checktriggerradio() {
    // Object selection auto-binds when the other half is empty.
    let mut state = TriggerState::new(TriggerMode::Objects);
    let effect = select_trigger_object(&mut state, TriggerRole::Unhide, g(1_010_052), false);
    assert_eq!(
        effect,
        TriggerSelectionEffect {
            role: TriggerRole::Unhide,
            asset: g(1_010_052),
            bound_other: true
        }
    );
    assert_eq!(state.unhide_object, target(Some(1_010_052), Some(1)));
    assert_eq!(state.unlock_object, target(Some(1_010_052), Some(1)));
    assert_eq!(state.mode, TriggerMode::Objects);

    // Once the other half is set, bind=false changes only the clicked half.
    let effect = select_trigger_object(&mut state, TriggerRole::Unlock, g(1_010_115), false);
    assert!(!effect.bound_other);
    assert_eq!(state.unhide_object, target(Some(1_010_052), Some(1)));
    assert_eq!(state.unlock_object, target(Some(1_010_115), Some(1)));

    // bind=true mirrors the selection even when the other half is set.
    let effect = select_trigger_object(&mut state, TriggerRole::Unhide, g(1_010_116), true);
    assert!(effect.bound_other);
    assert_eq!(state.unhide_object, target(Some(1_010_116), Some(1)));
    assert_eq!(state.unlock_object, target(Some(1_010_116), Some(1)));

    // Selecting unlock first with an empty unhide half auto-binds both.
    let mut state = TriggerState::new(TriggerMode::Unlock);
    let effect = select_trigger_object(&mut state, TriggerRole::Unlock, g(1_010_520), false);
    assert!(effect.bound_other);
    assert_eq!(state.unhide_object, target(Some(1_010_520), Some(1)));
    assert_eq!(state.unlock_object, target(Some(1_010_520), Some(1)));
    assert_eq!(
        state.mode,
        TriggerMode::Unlock,
        "selection does not change the radio"
    );

    // Population selection only mirrors with bind=true, even when empty.
    let mut state = TriggerState::new(TriggerMode::Population);
    let effect = select_trigger_population(&mut state, TriggerRole::Unhide, g(15_000_002), false);
    assert!(!effect.bound_other);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(1)));
    assert_eq!(state.unlock_population, TriggerTarget::EMPTY);
    let effect = select_trigger_population(&mut state, TriggerRole::Unlock, g(15_000_001), false);
    assert!(!effect.bound_other);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(1)));
    assert_eq!(state.unlock_population, target(Some(15_000_001), Some(1)));
    let effect = select_trigger_population(&mut state, TriggerRole::Unhide, g(15_000_000), true);
    assert!(effect.bound_other);
    assert_eq!(state.unhide_population, target(Some(15_000_000), Some(1)));
    assert_eq!(state.unlock_population, target(Some(15_000_000), Some(1)));
}

#[test]
fn checktriggerradio_find_target_mapping_is_preserved() {
    assert_eq!(RESEARCH_TRIGGER_ASSET_GUID, g(118_940));
    assert_eq!(DOCKLANDS_TRIGGER_ASSET_GUID, g(601_470));
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Research, None),
        Some(g(118_940))
    );
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Research, Some(g(999))),
        Some(g(118_940))
    );
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Docklands, None),
        Some(g(601_470))
    );
    assert_eq!(
        trigger_guid_for_find(TriggerParent::Generic, Some(g(42))),
        Some(g(42))
    );
    assert_eq!(trigger_guid_for_find(TriggerParent::Generic, None), None);
}

// ---------------------------------------------------------------------------
// Compiler integration (new engine)
// ---------------------------------------------------------------------------

#[test]
fn trigger_document_compiles_as_a_mod_fragment_with_the_new_compiler() {
    let mut registry = GuidRegistry::new();
    let names = names_for(&[(118_940, "Research Institute")]);
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = target(Some(114_330), Some(200));
    state.unlock_population = target(Some(114_330), Some(300));
    let document = create_trigger_document(
        &mut registry,
        g(118_940),
        &state,
        &TriggerCreateOptions::default().with_reset_trigger(true),
        &names,
    )
    .expect("create trigger document");
    assert_eq!(document.reset_guid, Some(g(1_400_000_002)));

    let compiled = compile_fragments(
        &[ModOpsFragment::new("triggers.xml", document.xml.clone())],
        &CompileOptions::default().without_markers(),
    )
    .expect("compile trigger fragment");
    assert_eq!(compiled.fragments.len(), 1);
    assert_eq!(compiled.fragments[0].op_count, 3);
    assert_eq!(
        compiled.guids_used,
        vec![g(1_400_000_000), g(1_400_000_001), g(1_400_000_002)]
    );
    assert!(compiled.issues.is_empty(), "{:?}", compiled.issues);
    let parsed = ModOpsDocument::parse(&compiled.assets_xml).expect("parse compiled assets.xml");
    assert!(
        parsed.is_valid(),
        "{}",
        modtool_mods::summarize_issues(parsed.issues())
    );
    assert_eq!(parsed.ops().len(), 3);
    assert!(
        compiled
            .assets_xml
            .contains("<TriggerAsset>1400000000</TriggerAsset>")
    );
    assert!(
        compiled
            .assets_xml
            .contains("<TriggerAsset>1400000001</TriggerAsset>")
    );
    assert!(compiled.assets_xml.contains("<Name>MOD Trigger</Name>"));
    // The compiled output contains the exact AutoIt trigger body (only the
    // outer compiled wrapper/whitespace around it is the compiler's).
    let first = &document.generation.triggers[0].xml;
    assert!(compiled.assets_xml.contains(first.trim_end()));
}

// ---------------------------------------------------------------------------
// Real retail trigger assets
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn find_retail_assets() -> Option<PathBuf> {
    let root = repo_root();
    [
        root.join("target/retail-live/data/config/export/main/asset/assets.xml"),
        root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml"),
        root.join("target/retail-sample2/data/config/export/main/asset/assets.xml"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

fn leading_whitespace(line: &str) -> &str {
    let end = line.len() - line.trim_start().len();
    &line[..end]
}

/// Stream a retail `assets.xml` and collect every `<Asset>` whose direct
/// child is `<Template>Trigger</Template>`, preserving its original text.
fn extract_trigger_blocks(path: &Path) -> Vec<String> {
    let content = fs::read_to_string(path).expect("read retail assets.xml");
    let mut blocks = Vec::new();
    let mut pending: Option<(String, String)> = None;
    let mut collecting: Option<(String, Vec<String>)> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((indent, buffer)) = collecting.as_mut() {
            buffer.push(line.to_owned());
            if trimmed == "</Asset>" && leading_whitespace(line) == indent {
                let (_, buffer) = collecting.take().expect("collecting state");
                blocks.push(buffer.join("\n"));
            }
            continue;
        }
        if let Some((indent, first)) = pending.take() {
            if trimmed == "<Template>Trigger</Template>" {
                collecting = Some((indent, vec![first, line.to_owned()]));
                continue;
            }
            if trimmed == "<Asset>" {
                pending = Some((leading_whitespace(line).to_owned(), line.to_owned()));
                continue;
            }
        }
        if trimmed == "<Asset>" {
            pending = Some((leading_whitespace(line).to_owned(), line.to_owned()));
        }
    }
    blocks
}

#[test]
fn real_retail_trigger_assets_parse_and_import() {
    use modtool_features::triggers::TriggerCondition;

    let Some(path) = find_retail_assets() else {
        eprintln!("skipping retail trigger test: no retail assets.xml under target/");
        return;
    };
    let blocks = extract_trigger_blocks(&path);
    assert!(
        blocks.len() >= 100,
        "expected retail trigger assets in {}, found {}",
        path.display(),
        blocks.len()
    );

    let mut parsed: Vec<(String, modtool_features::triggers::TriggerAssetRecord)> = Vec::new();
    for block in &blocks {
        let document = Document::parse(block).expect("parse extracted trigger block");
        assert!(document.is_well_formed());
        let assets = collect_trigger_assets(&document);
        assert_eq!(assets.len(), 1, "each extracted block is one trigger asset");
        let asset = assets.into_iter().next().expect("asset");
        assert!(
            asset.guid.is_some(),
            "retail trigger without GUID: {:?}",
            asset.name
        );
        assert!(
            !asset.conditions.is_empty(),
            "retail trigger {:?} has no TriggerCondition",
            asset.guid
        );
        // Some retail triggers are marked UNUSED and carry no TriggerAction
        // (for example GUID 25060 in retail-live); conditions are still read.
        parsed.push((block.clone(), asset));
    }
    assert!(
        parsed.iter().any(|(_, asset)| !asset.actions.is_empty()),
        "expected at least one retail trigger action"
    );

    let count_kind = |predicate: &dyn Fn(&TriggerCondition) -> bool| -> usize {
        parsed
            .iter()
            .filter(|(_, asset)| {
                asset
                    .primary_condition()
                    .is_some_and(|condition| predicate(&condition.condition))
            })
            .count()
    };
    let always_true = count_kind(&|condition| matches!(condition, TriggerCondition::AlwaysTrue));
    let population =
        count_kind(&|condition| matches!(condition, TriggerCondition::PlayerCounter { .. }));
    let unlocked = count_kind(&|condition| matches!(condition, TriggerCondition::Unlocked { .. }));
    let events = count_kind(&|condition| matches!(condition, TriggerCondition::Event { .. }));
    assert!(always_true >= 1, "no always-true retail triggers found");
    assert!(population >= 1, "no population retail triggers found");
    eprintln!(
        "retail triggers in {}: {} total (always_true={}, population={}, unlocked={}, event={})",
        path.display(),
        parsed.len(),
        always_true,
        population,
        unlocked,
        events
    );

    let find = |guid: u32| -> Option<&(String, modtool_features::triggers::TriggerAssetRecord)> {
        parsed.iter().find(|(_, asset)| asset.guid == Some(g(guid)))
    };

    if let Some((_, asset)) = find(130_248) {
        assert_eq!(asset.name.as_deref(), Some("intermediate moderate 1.0"));
        assert!(asset.has_reset_trigger);
        assert!(asset.has_trigger_setup);
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(
            primary.template, None,
            "retail 130248 uses auto-create without <Template>"
        );
        assert!(matches!(primary.condition, TriggerCondition::AlwaysTrue));
        assert_eq!(
            asset.unlock_assets(),
            vec![
                g(1_000_178),
                g(130_057),
                g(1_010_343),
                g(140_029),
                g(130_040),
                g(130_161)
            ]
        );
        assert_eq!(asset.unhide_assets(), vec![g(130_056)]);
        assert_eq!(
            asset.actions[0].template.as_deref(),
            Some("ActionUnlockAsset")
        );
        assert_eq!(
            asset.actions[0].unlock_groups,
            vec!["-1709803380".to_owned()]
        );
    }
    if let Some((_, asset)) = find(130_249) {
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(primary.template.as_deref(), Some("ConditionPlayerCounter"));
        match &primary.condition {
            TriggerCondition::PlayerCounter {
                player_counter,
                context,
                counter_amount,
            } => {
                assert_eq!(player_counter.as_deref(), Some("PopulationByLevel"));
                assert_eq!(*context, Some(g(15_000_000)));
                assert_eq!(*counter_amount, Some(50));
            }
            other => panic!("unexpected condition for 130249: {other:?}"),
        }
        assert_eq!(asset.unlock_assets(), vec![g(130_056), g(130_162)]);
        assert_eq!(
            asset.unhide_assets(),
            vec![g(140_028), g(130_060), g(1_010_344)]
        );
    }
    if let Some((_, asset)) = find(111_799) {
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(primary.template.as_deref(), Some("ConditionEvent"));
        match &primary.condition {
            TriggerCondition::Event {
                event,
                context_asset,
                event_count,
            } => {
                assert_eq!(event.as_deref(), Some("NewspaperMinIntervalEnded"));
                assert_eq!(*context_asset, None);
                assert_eq!(*event_count, None);
            }
            other => panic!("unexpected condition for 111799: {other:?}"),
        }
        assert!(
            asset
                .actions
                .iter()
                .any(|action| action.template.as_deref() == Some("ActionExecuteActionByChance"))
        );
    }
    if let Some((_, asset)) = find(141_003) {
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(primary.template.as_deref(), Some("ConditionUnlocked"));
        assert!(matches!(
            primary.condition,
            TriggerCondition::Unlocked { unlock_needed: Some(guid) } if guid == g(1_010_520)
        ));
        assert_eq!(asset.unlock_assets(), vec![g(100_438), g(100_437)]);
        assert!(asset.unhide_assets().is_empty());
    } else {
        eprintln!("retail fixture does not contain trigger 141003; skipping that assertion block");
    }

    // Wrap real retail trigger assets as ModOps and feed them to
    // MODTRIGGERFROMFILE. 130248 exercises implicit-template inference;
    // 130249 / 141003 exercise population and unlock reading.
    let wrap = |block: &str| -> String {
        format!(
            "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID='130248'>\n{block}\n</ModOp>\n</ModOps>\n"
        )
    };
    if let Some((block, _)) = find(130_248) {
        let read = read_trigger_state(&wrap(block)).expect("read real 130248 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
        assert_eq!(read.explicit_template, None);
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::AlwaysTrue);
        assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    }
    if let Some((block, _)) = find(130_249) {
        let read = read_trigger_state(&wrap(block)).expect("read real 130249 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::Population);
        assert_eq!(state.unhide_population, target(Some(15_000_000), Some(50)));
        assert_eq!(state.unlock_population, TriggerTarget::EMPTY);
    }
    if let Some((block, _)) = find(141_003) {
        let read = read_trigger_state(&wrap(block)).expect("read real 141003 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionUnlocked"));
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::Unlock);
        assert_eq!(state.unhide_object, target(Some(1_010_520), None));
        // The canonical ConditionUnlocked path is what restored this target.
        assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    }
    if let Some((block, _)) = find(111_799) {
        let read = read_trigger_state(&wrap(block)).expect("read real 111799 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionEvent"));
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::Objects);
        assert_eq!(state.unhide_object, TriggerTarget::EMPTY);
        assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    }
}

// ---------------------------------------------------------------------------
// Encoding, FILENAMEWILD fallback and dictionary integration
// ---------------------------------------------------------------------------

#[test]
fn legacy_windows1252_trigger_file_reads_and_reset_normalizes_to_utf8() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("legacy-trigger.xml");
    // Declared ISO-8859-1, CRLF, 'ä' as byte 0xE4, no XML declaration BOM.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\r\n<ModOps>\r\n<ModOp Type=\"addnextSibling\" GUID='130248'><Asset><Template>Trigger</Template><Values><Standard><GUID>1400000001</GUID><Name>Forschungsinstitut ");
    bytes.push(0xE4);
    bytes.extend_from_slice(b"</Name></Standard><Trigger><TriggerCondition><Template>ConditionAlwaysTrue</Template></TriggerCondition></Trigger></Values></Asset></ModOp>\r\n</ModOps>\r\n");
    fs::write(&path, &bytes).expect("write legacy file");

    let read = read_trigger_state_file(&path).expect("read Windows-1252 trigger file");
    assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::AlwaysTrue);

    let mut registry = GuidRegistry::new();
    let outcome = append_trigger_reset_to_file(&path, true, &mut registry).expect("append reset");
    let updated = outcome.xml().expect("updated xml");
    assert!(updated.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
    assert!(
        updated.contains("Forschungsinstitut ä"),
        "umlaut preserved as UTF-8"
    );
    assert!(!updated.contains('\u{FFFD}'));
    let parsed = ModOpsDocument::parse(updated).expect("parse UTF-8 result");
    assert!(
        parsed.is_valid(),
        "{}",
        modtool_mods::summarize_issues(parsed.issues())
    );
    assert_eq!(parsed.ops().len(), 2);
    let assets = collect_trigger_assets(&Document::parse(updated).expect("dom"));
    assert_eq!(assets.len(), 2);
    assert!(
        assets
            .iter()
            .any(|asset| asset.name.as_deref() == Some("Forschungsinstitut ä"))
    );
    // The file on disk is the same UTF-8 text.
    assert_eq!(fs::read_to_string(&path).expect("read back"), updated);
}

#[test]
fn trigger_names_use_editor_cache_global_lang() {
    use modtool_features::triggers::TriggerNames;

    let mut cache = modtool_anno::cache::EditorCache::new("english");
    cache
        .global_lang
        .insert("118940".to_owned(), "Research &amp; Institute".to_owned());
    cache.global_lang.insert("0".to_owned(), "Zero".to_owned());
    cache
        .global_lang
        .insert("not-a-guid".to_owned(), "Ignored".to_owned());
    let names = TriggerNames::from_editor_cache(&cache);
    assert_eq!(names.len(), 2);
    assert!(!names.is_empty());
    assert_eq!(names.text_for(g(118_940)), "Research & Institute");
    assert_eq!(names.text_for_id("0"), "Zero");
    assert_eq!(names.text_for_id("777"), "777");

    // Same construction from a raw global_lang map.
    let mut map = std::collections::HashMap::new();
    map.insert("118940".to_owned(), "Research Institute".to_owned());
    let from_map = TriggerNames::from_global_lang(&map);
    assert_eq!(from_map.text_for(g(118_940)), "Research Institute");
}

#[test]
fn import_trigger_falls_back_to_t_all_when_trigger_file_is_missing_or_empty() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    fs::create_dir_all(root.join("_tAll")).expect("create _tAll");
    let all_asset = trigger_definition_asset(
        333,
        "FromAll",
        &population_condition(15_000_002, 333),
        "UnlockAssets",
        601_470,
    );
    fs::write(root.join("_tAll/333 [FromAll].xml"), wrap_asset(&all_asset))
        .expect("write _tAll asset");
    // An empty file in Trigger/ triggers the _tAll fallback (legacy
    // `FileGetSize($RET) = 0` check).
    fs::write(root.join("Trigger/333 [FromAll].xml"), b"").expect("write empty trigger file");
    let store = TriggerCacheStore::new(&root);
    let imported = store
        .import_trigger("333", TriggerRole::Unlock)
        .expect("fallback import")
        .expect("found in _tAll");
    assert!(imported.file.ends_with("_tAll/333 [FromAll].xml"));
    assert_eq!(imported.info.expect("info").amount, 333);
    assert!(
        store
            .find_trigger_definition_file("333")
            .expect("find")
            .is_some()
    );

    // No Trigger/*.xml file at all, only _tAll: FILENAMEWILD's second
    // FileFindFirstFile searches _tAll/<GUID>* and finds it there.
    fs::write(
        root.join("_tAll/444 [OnlyAll].xml"),
        wrap_asset(&trigger_definition_asset(
            444,
            "OnlyAll",
            &population_condition(15_000_002, 444),
            "UnlockAssets",
            601_470,
        )),
    )
    .expect("write only _tAll");
    let only_all = store
        .find_trigger_definition_file("444")
        .expect("find")
        .expect("found in _tAll");
    assert!(only_all.ends_with("_tAll/444 [OnlyAll].xml"));
    let imported = store
        .import_trigger("444", TriggerRole::Unlock)
        .expect("import from _tAll")
        .expect("found");
    assert_eq!(imported.info.expect("info").amount, 444);
}

#[test]
fn bundled_autoi_saved_trigger_files_round_trip_through_modtriggerfromfile() {
    let editor_files = repo_root().join("ModTool_5.5/ModTool/EditorFiles");
    let research = editor_files.join("Godlike/ResearchInstituteTrigger.xml");
    let docklands = editor_files.join("TradeContractFeature/DocklandsTrigger.xml");
    if !research.is_file() || !docklands.is_file() {
        eprintln!(
            "skipping bundled AutoIt-saved trigger files: not present under ModTool_5.5/ModTool/EditorFiles"
        );
        return;
    }

    // ResearchInstituteTrigger.xml: two population triggers for 118940,
    // context 114330, amounts 200 (unhide) and 300 (unlock).
    let read = read_trigger_state_file(&research).expect("read ResearchInstituteTrigger.xml");
    assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(read.condition_count, 2);
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(114_330), Some(200)));
    assert_eq!(state.unlock_population, target(Some(114_330), Some(300)));
    // The header GUIDs were allocated by AutoIt (1400000025/26).
    assert_eq!(read.trigger_guids, vec![g(1_400_000_025), g(1_400_000_026)]);

    // DocklandsTrigger.xml: population 1 and 250 at 15000002.
    let read = read_trigger_state_file(&docklands).expect("read DocklandsTrigger.xml");
    assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
    let state = read.update.expect("update").into_state();
    assert_eq!(state.mode, TriggerMode::Population);
    assert_eq!(state.unhide_population, target(Some(15_000_002), Some(1)));
    assert_eq!(state.unlock_population, target(Some(15_000_002), Some(250)));
    assert_eq!(read.trigger_guids, vec![g(1_400_000_023), g(1_400_000_024)]);

    // Regenerating from the parsed state yields the same trigger elements
    // (GUIDs/names/template/condition/actions) as the AutoIt-saved file. The
    // old file additionally has an XML declaration and per-ModOp `Autor:`
    // comments from an older beautifier; the 5.5 OUTPUTTRIGGER* bytes do not
    // contain those, so compare parsed trigger assets instead of raw bytes.
    let mut registry = registry_reserving(1_400_000_000, 23);
    let names = names_for(&[(118_940, "Forschungsinstitut")]);
    let mut docklands_state = TriggerState::new(TriggerMode::Population);
    docklands_state.unhide_population = target(Some(15_000_002), Some(1));
    docklands_state.unlock_population = target(Some(15_000_002), Some(250));
    let generated = create_trigger_document(
        &mut registry,
        g(601_470),
        &docklands_state,
        &TriggerCreateOptions::default(),
        &names,
    )
    .expect("regenerate docklands trigger");
    let generated_doc = Document::parse(&generated.xml).expect("parse generated");
    let old_doc =
        Document::parse(&fs::read_to_string(&docklands).expect("read old")).expect("parse old");
    let generated_assets = collect_trigger_assets(&generated_doc);
    let old_assets = collect_trigger_assets(&old_doc);
    assert_eq!(generated_assets.len(), old_assets.len());
    for (new_asset, old_asset) in generated_assets.iter().zip(old_assets.iter()) {
        assert_eq!(new_asset.guid, old_asset.guid);
        assert_eq!(new_asset.name.as_deref(), Some("MOD Trigger"));
        assert_eq!(new_asset.conditions, old_asset.conditions);
        assert_eq!(new_asset.actions, old_asset.actions);
        assert_eq!(new_asset.has_reset_trigger, old_asset.has_reset_trigger);
        assert_eq!(new_asset.has_trigger_setup, old_asset.has_trigger_setup);
    }
}
