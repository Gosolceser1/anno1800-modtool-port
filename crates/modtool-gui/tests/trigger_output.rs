//! Tests for the reusable trigger output / create / import / find workflows
//! (`src/trigger_output.rs`): all four generated condition modes, fragments
//! and resets, atomic `MODCREATETRIGGER` output for every editor source,
//! `IMPORTTRIGGERS` round trips and error paths, `FINDTRIGGERS` cache/scan/
//! asset-pool resolution and the UI snapshot helpers. All writes go to temp
//! dirs; the shipped `ModTool_5.5` tree is only read for the untouched check.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::translation::GameTextDictionary;
use modtool_gui::packaging::validate_export_modops;
use modtool_gui::trigger_output::{
    AssetPoolIndex, AssetPoolScope, CreateModTriggerOptions, EditorTriggerSource, FirstCandidate,
    ImportTriggerOutcome, ModTriggerReport, OutputTriggersOptions, ResetTriggerMode,
    TriggerCacheStore, TriggerFindOutcome, TriggerMode, TriggerNames, TriggerOutputOptions,
    TriggerRadioControl, TriggerRole, TriggerState, TriggerTarget, TriggerTargetKind,
    TriggerTextSource, append_output_triggers, apply_trigger_reset, create_mod_trigger,
    create_mod_trigger_document, create_mod_trigger_for_editor, find_triggers, import_triggers,
    import_triggers_by_id, load_asset_pools, output_triggers, resolve_triggers,
    should_output_triggers, trigger_control_var, trigger_names_for, trigger_output_xml,
    trigger_radio_var, trigger_target_controls, trigger_target_vars, trigger_ui_snapshot,
};
use modtool_mods::{Guid, GuidRegistry, ModOpsDocument};
use tempfile::tempdir;

const BASE_GUID: u32 = 1_400_000_000;
const ASSET: u32 = 1_500_000_000;

fn g(value: u32) -> Guid {
    Guid::new(value)
}

fn target(guid: u32, amount: Option<u32>) -> TriggerTarget {
    TriggerTarget {
        guid: Some(g(guid)),
        amount,
    }
}

fn dictionary() -> GameTextDictionary {
    let mut dict = GameTextDictionary::new();
    for (guid, text) in [
        ("1500000000", "Test Object"),
        ("1010195", "Potatoes"),
        ("15000002", "Artisans"),
        ("1500000999", "Passive List"),
        ("1500000888", "Chain Object"),
        ("131819", "Taters"),
        ("1500000020", "Cached Object"),
    ] {
        dict.add_text(guid, text);
    }
    dict
}

fn names_for(asset: Guid, state: &TriggerState, output: &TriggerOutputOptions) -> TriggerNames {
    trigger_names_for(asset, state, output, &dictionary())
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, content).expect("write fixture");
}

fn assert_valid_modops(xml: &str) -> ModOpsDocument {
    let document = ModOpsDocument::parse(xml).expect("ModOps XML parses");
    assert!(
        !document.has_errors(),
        "ModOps errors: {:?}",
        document.errors().collect::<Vec<_>>()
    );
    validate_export_modops(xml).expect("validate_export_modops accepts the document");
    document
}

fn population_counter(context: &str, amount: &str) -> String {
    format!(
        "<ConditionPlayerCounter><PlayerCounter>PopulationByLevel</PlayerCounter><Context>{context}</Context><CounterAmount>{amount}</CounterAmount></ConditionPlayerCounter>"
    )
}

/// Minimal trigger definition file used by the `FINDTRIGGERS` scan tests.
fn definition_xml(
    trigger_guid: &str,
    name: Option<&str>,
    container: &str,
    target_asset: u32,
    condition_template: &str,
    condition_inner: &str,
) -> String {
    let name_xml = name
        .map(|name| format!("<Name>{name}</Name>"))
        .unwrap_or_default();
    format!(
        "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID=\"130248\">\n<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard><GUID>{trigger_guid}</GUID>{name_xml}</Standard>\n<Trigger>\n<TriggerCondition><Template>{condition_template}</Template><Values><Condition/>{condition_inner}</Values></TriggerCondition>\n<TriggerActions><Item><TriggerAction><Template>ActionUnlockAsset</Template><Values><Action/><ActionUnlockAsset><{container}><Item><Asset>{target_asset}</Asset></Item></{container}></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions>\n</Trigger>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n"
    )
}

fn pool_xml(pool_guid: u32, member: u32) -> String {
    format!(
        "<Asset><Template>AssetPool</Template><Values><Standard><GUID>{pool_guid}</GUID></Standard><AssetPool><AssetList><Item><Asset>{member}</Asset></Item></AssetList></AssetPool></Values></Asset>"
    )
}

/// Files under the shipped ModTool tree that must stay untouched.
fn shipped_snapshot() -> (bool, Vec<(String, u64)>, bool) {
    let modtool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    let temp_exists = modtool.join("Temp").exists();
    let mut cache_entries: Vec<(String, u64)> = Vec::new();
    if let Ok(read_dir) = fs::read_dir(modtool.join("EditorFiles/_tTriggers")) {
        for entry in read_dir.flatten() {
            let len = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            cache_entries.push((entry.file_name().to_string_lossy().into_owned(), len));
        }
    }
    cache_entries.sort();
    (
        temp_exists,
        cache_entries,
        modtool.join("new_mods").exists(),
    )
}

// ---------------------------------------------------------------------------
// OUTPUTTRIGGERS
// ---------------------------------------------------------------------------

#[test]
fn output_triggers_modes_fragments_and_validation() {
    let asset = g(ASSET);
    let dict = dictionary();

    // --- AlwaysTrue: one OUTPUTTRIGGERTRUE pair (unhide + unlock) ---
    let state_true = TriggerState::new(TriggerMode::AlwaysTrue);
    let options = OutputTriggersOptions::new();
    let names = names_for(asset, &state_true, &options.output);
    let mut registry = GuidRegistry::new();
    let report = output_triggers(&mut registry, asset, &state_true, &options, &names)
        .expect("AlwaysTrue output");
    assert_eq!(report.trigger_count, 1);
    assert_eq!(report.trigger_guids.len(), 1);
    assert_eq!(report.generation.asset_guid, asset);
    assert_eq!(report.generation.mode, TriggerMode::AlwaysTrue);
    assert_eq!(report.generation.triggers[0].role, TriggerRole::Unlock);
    assert_eq!(report.fallbacks, 0);
    assert_eq!(
        report.collector,
        format!("{} (trigger unlock);", report.trigger_guids[0])
    );
    let trigger_guid = report.trigger_guids[0];
    assert!(trigger_guid.value() >= BASE_GUID);
    assert!(report.fragments_xml.starts_with(
        "<ModOp Type=\"addnextSibling\" GUID='130248'>\n<Asset>\n<Template>Trigger</Template>"
    ));
    assert!(
        report
            .fragments_xml
            .contains(&format!("<GUID>{trigger_guid}</GUID>"))
    );
    assert!(report.fragments_xml.contains("<Name>MOD Trigger</Name>"));
    assert!(
        report
            .fragments_xml
            .contains("<Template>ConditionAlwaysTrue</Template>")
    );
    assert!(report.fragments_xml.contains("<UnhideAssets>"));
    assert!(report.fragments_xml.contains("<UnlockAssets>"));
    assert_eq!(
        report.fragments_xml.matches("<!-- Test Object -->").count(),
        1
    );
    assert!(report.fragments_xml.contains(
        "<AdditionalParticipants>Third_party_02_Blake;Third_party_03_Pirate_Harlow;Third_party_04_Pirate_LaFortune;Third_party_05_Sarmento;Third_party_07_Jailor_Bleakworth;Third_party_08_Kahina</AdditionalParticipants>"
    ));
    assert!(report.xml.starts_with("<ModOps>\n"));
    assert!(report.xml.ends_with("</ModOps>\n"));
    assert!(report.reset_guid.is_none());
    assert!(report.reset_xml.is_none());
    let parsed = assert_valid_modops(&report.xml);
    assert_eq!(parsed.errors().count(), 0);
    // XML-only shorthand is deterministic for the same fresh registry.
    let mut registry_xml = GuidRegistry::new();
    let xml = trigger_output_xml(&mut registry_xml, asset, &state_true, &options, &names).unwrap();
    assert_eq!(xml, report.xml);
    let _ = dict;

    // --- Objects: ConditionEvent unhide then unlock ---
    let mut state_objects = TriggerState::new(TriggerMode::Objects);
    state_objects.unhide_object = target(1_010_195, Some(3));
    state_objects.unlock_object = target(1_010_195, None); // 0/None → 1
    let names = names_for(
        asset,
        &state_objects,
        &OutputTriggersOptions::default().output,
    );
    let mut registry = GuidRegistry::new();
    let report = output_triggers(
        &mut registry,
        asset,
        &state_objects,
        &OutputTriggersOptions::default(),
        &names,
    )
    .unwrap();
    assert_eq!(report.trigger_count, 2);
    assert_eq!(report.fallbacks, 0);
    assert_eq!(report.generation.triggers[0].role, TriggerRole::Unhide);
    assert_eq!(
        report.generation.triggers[0].kind,
        modtool_gui::trigger_output::TriggerOutputKind::Event
    );
    assert_eq!(report.generation.triggers[1].role, TriggerRole::Unlock);
    let first = &report.generation.triggers[0].xml;
    let second = &report.generation.triggers[1].xml;
    assert!(first.contains("<Template>ConditionEvent</Template>"));
    assert!(first.contains("<ConditionEvent>ObjectBuilt</ConditionEvent>"));
    assert!(first.contains("<ContextAsset>1010195</ContextAsset>"));
    assert!(first.contains("<!-- Potatoes -->"));
    assert!(first.contains("<EventCount>3</EventCount>"));
    assert!(first.contains("<UnhideAssets>"));
    assert!(!first.contains("<UnlockAssets>"));
    assert!(second.contains("<EventCount>1</EventCount>"));
    assert!(second.contains("<UnlockAssets>"));
    assert!(!second.contains("<UnhideAssets>"));
    assert!(report.collector.contains("(trigger unhide);"));
    assert!(report.collector.contains("(trigger unlock);"));
    assert_valid_modops(&report.xml);

    // --- Unlock: ConditionUnlocked (no amount) ---
    let mut state_unlock = TriggerState::new(TriggerMode::Unlock);
    state_unlock.unhide_object = target(131_819, Some(2));
    state_unlock.unlock_object = target(131_819, Some(5));
    let names = names_for(
        asset,
        &state_unlock,
        &OutputTriggersOptions::default().output,
    );
    let mut registry = GuidRegistry::new();
    let report = output_triggers(
        &mut registry,
        asset,
        &state_unlock,
        &OutputTriggersOptions::default(),
        &names,
    )
    .unwrap();
    assert_eq!(report.trigger_count, 2);
    assert_eq!(
        report.generation.triggers[0].kind,
        modtool_gui::trigger_output::TriggerOutputKind::Unlocked
    );
    let first = &report.generation.triggers[0].xml;
    let second = &report.generation.triggers[1].xml;
    assert!(first.contains("<Template>ConditionUnlocked</Template>"));
    assert!(first.contains("<UnlockNeeded>131819</UnlockNeeded>"));
    assert!(first.contains("<!-- Taters -->"));
    assert!(!first.contains("EventCount"));
    assert!(first.contains("<UnhideAssets>"));
    assert!(second.contains("<UnlockAssets>"));
    assert_valid_modops(&report.xml);

    // --- Population: ConditionPlayerCounter ---
    let mut state_population = TriggerState::new(TriggerMode::Population);
    state_population.unhide_population = target(15_000_002, Some(1));
    state_population.unlock_population = target(15_000_002, Some(250));
    let names = names_for(
        asset,
        &state_population,
        &OutputTriggersOptions::default().output,
    );
    let mut registry = GuidRegistry::new();
    let report = output_triggers(
        &mut registry,
        asset,
        &state_population,
        &OutputTriggersOptions::default(),
        &names,
    )
    .unwrap();
    assert_eq!(report.trigger_count, 2);
    let first = &report.generation.triggers[0].xml;
    let second = &report.generation.triggers[1].xml;
    assert!(first.contains("<Template>ConditionPlayerCounter</Template>"));
    assert!(first.contains("<PlayerCounter>PopulationByLevel</PlayerCounter>"));
    assert!(first.contains("<Context>15000002</Context>"));
    assert!(first.contains("<CounterAmount>1</CounterAmount>"));
    assert!(second.contains("<CounterAmount>250</CounterAmount>"));
    assert!(first.contains("<UnhideAssets>"));
    assert!(second.contains("<UnlockAssets>"));
    assert_valid_modops(&report.xml);

    // --- Missing target → OUTPUTTRIGGERTRUE fallback flagged in the report ---
    let mut state_fallback = TriggerState::new(TriggerMode::Objects);
    state_fallback.unhide_object = target(1_010_195, Some(2));
    // unlock_object stays empty.
    let names = names_for(
        asset,
        &state_fallback,
        &OutputTriggersOptions::default().output,
    );
    let mut registry = GuidRegistry::new();
    let report = output_triggers(
        &mut registry,
        asset,
        &state_fallback,
        &OutputTriggersOptions::default(),
        &names,
    )
    .unwrap();
    assert_eq!(report.trigger_count, 2);
    assert_eq!(report.fallbacks, 1);
    assert!(!report.generation.triggers[0].fallback);
    assert!(report.generation.triggers[1].fallback);
    assert_eq!(
        report.generation.triggers[1].kind,
        modtool_gui::trigger_output::TriggerOutputKind::AlwaysTrue
    );
    assert!(
        report.generation.triggers[1]
            .xml
            .contains("<Template>ConditionAlwaysTrue</Template>")
    );

    // --- Passive GUID + production chain GUID in all action containers ---
    let output = TriggerOutputOptions {
        passive_guid: Some(g(1_500_000_999)),
        chain_guid: Some(g(1_500_000_888)),
        ..TriggerOutputOptions::default()
    };
    let options = OutputTriggersOptions {
        output: output.clone(),
        reset: ResetTriggerMode::None,
    };
    let names = names_for(asset, &state_objects, &output);
    let mut registry = GuidRegistry::new();
    let report = output_triggers(&mut registry, asset, &state_objects, &options, &names).unwrap();
    for trigger in &report.generation.triggers {
        let xml = &trigger.xml;
        assert!(xml.contains("<Asset>1500000999</Asset>"));
        assert!(xml.contains("<!-- Passive trade list -->"));
        assert!(xml.contains("<Asset>1500000888</Asset>"));
        assert!(xml.contains("<!-- Production Chain -->"));
        assert!(xml.contains("<!-- Test Object -->"));
    }
    let names_true = names_for(asset, &state_true, &output);
    let mut registry = GuidRegistry::new();
    let report_true =
        output_triggers(&mut registry, asset, &state_true, &options, &names_true).unwrap();
    assert!(report_true.xml.contains("<Asset>1500000999</Asset>"));
    assert!(report_true.xml.contains("<Asset>1500000888</Asset>"));
    assert!(report_true.xml.contains("<!-- Production Chain -->"));
    assert_valid_modops(&report_true.xml);

    // --- Export gate $GUID >= $G_BASEGUIDLOWEST ---
    assert!(should_output_triggers(g(1_400_000_000), BASE_GUID));
    assert!(should_output_triggers(g(1_500_000_000), BASE_GUID));
    assert!(!should_output_triggers(g(130_248), BASE_GUID));
    assert!(!should_output_triggers(g(1_399_999_999), BASE_GUID));
}

#[test]
fn output_triggers_reset_and_append_to_existing_modops() {
    let asset = g(ASSET);
    let state = TriggerState::new(TriggerMode::AlwaysTrue);
    let dict = dictionary();
    let output = TriggerOutputOptions::default();

    // --- ResetTriggerMode::Append allocates a reset GUID and registers all triggers ---
    let options = OutputTriggersOptions::new().with_reset(ResetTriggerMode::Append);
    let names = names_for(asset, &state, &output);
    let mut registry = GuidRegistry::new();
    let report = output_triggers(&mut registry, asset, &state, &options, &names).unwrap();
    let trigger_guid = report.trigger_guids[0];
    let reset_guid = report.reset_guid.expect("reset guid allocated");
    assert_ne!(reset_guid, trigger_guid);
    assert!(reset_guid.value() >= BASE_GUID);
    assert!(registry.contains(reset_guid));
    assert!(registry.contains(trigger_guid));
    let reset_xml = report.reset_xml.expect("reset xml");
    assert!(reset_xml.contains("<ModOp Type=\"addNextSibling\" GUID=\"130248\">"));
    assert!(reset_xml.contains("<Name>Register</Name>"));
    assert!(reset_xml.contains(&format!("<GUID>{reset_guid}</GUID>")));
    assert!(reset_xml.contains("<Template>ConditionAlwaysTrue</Template>"));
    assert!(reset_xml.contains("<ConditionAlwaysTrue/>"));
    assert!(reset_xml.contains("<Template>ActionRegisterTrigger</Template>"));
    assert!(reset_xml.contains(&format!("<TriggerAsset>{trigger_guid}</TriggerAsset>")));
    assert!(report.xml.contains(&format!("<GUID>{reset_guid}</GUID>")));
    assert!(report.xml.ends_with("</ModOps>\n"));
    assert_valid_modops(&report.xml);

    // --- Explicit reset GUID: rendered, registered, trigger GUIDs unaffected ---
    let explicit_reset = g(1_490_000_000);
    let options =
        OutputTriggersOptions::new().with_reset(ResetTriggerMode::AppendWithGuid(explicit_reset));
    let names = names_for(asset, &state, &output);
    let mut registry = GuidRegistry::new();
    let report = output_triggers(&mut registry, asset, &state, &options, &names).unwrap();
    assert_eq!(report.reset_guid, Some(explicit_reset));
    assert_eq!(registry.len(), 2);
    assert!(registry.contains(explicit_reset));
    assert!(
        report
            .reset_xml
            .unwrap()
            .contains(&format!("<GUID>{explicit_reset}</GUID>"))
    );
    assert_valid_modops(&report.xml);

    // --- Append to an editor-built ModOps document (source writes before </ModOps>) ---
    let base_doc = "<ModOps>\n<ModOp GUID='191388' Type=\"addNextSibling\">\n<Asset>\n<Template>GuildhouseItem</Template>\n<Values>\n<Standard>\n<GUID>1500000010</GUID>\n<Name>Item</Name>\n</Standard>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n";
    let options = OutputTriggersOptions::new().with_reset(ResetTriggerMode::Append);
    let names = names_for(asset, &state, &output);
    let mut registry = GuidRegistry::new();
    let report =
        append_output_triggers(base_doc, &mut registry, asset, &state, &options, &names).unwrap();
    let base_prefix = &base_doc[..base_doc.rfind("</ModOps>").unwrap()];
    assert!(
        report.xml.starts_with(base_prefix),
        "base content preserved"
    );
    assert!(report.xml.contains("<GUID>1500000010</GUID>"));
    assert!(report.xml.contains("<Name>MOD Trigger</Name>"));
    assert!(report.xml.contains("<Name>Register</Name>"));
    assert_eq!(report.trigger_count, 1);
    assert_eq!(report.trigger_guids.len(), 1);
    assert!(report.reset_guid.is_some());
    assert_valid_modops(&report.xml);
    // The caller's base string is untouched.
    assert_eq!(base_doc.matches("<Name>MOD Trigger</Name>").count(), 0);
    // Malformed / root-less base documents are rejected before any output.
    let mut registry = GuidRegistry::new();
    assert!(
        append_output_triggers("<ModOps>", &mut registry, asset, &state, &options, &names).is_err()
    );
    assert!(
        append_output_triggers(
            "<ModOps><ModOp",
            &mut registry,
            asset,
            &state,
            &options,
            &names
        )
        .is_err()
    );

    // --- apply_trigger_reset on an existing document ---
    let mut registry = GuidRegistry::new();
    let untouched = apply_trigger_reset(base_doc, &mut registry, ResetTriggerMode::Append).unwrap();
    assert_eq!(
        untouched.xml, base_doc,
        "no Template=Trigger assets → no reset"
    );
    assert!(untouched.reset_guid.is_none());
    assert!(untouched.reset_xml.is_none());
    assert!(untouched.registered_assets.is_empty());

    let mut registry = GuidRegistry::new();
    let appended =
        apply_trigger_reset(report.xml.as_str(), &mut registry, ResetTriggerMode::Append).unwrap();
    let second_reset = appended.reset_guid.expect("second reset allocated");
    assert_ne!(Some(second_reset), report.reset_guid);
    assert_eq!(
        appended.registered_assets.len(),
        2,
        "trigger + first register trigger"
    );
    assert!(appended.reset_xml.unwrap().contains(&format!(
        "<TriggerAsset>{}</TriggerAsset>",
        report.trigger_guids[0]
    )));
    assert_valid_modops(&appended.xml);

    // Explicit zero GUID is rejected when there are trigger assets; malformed
    // XML is rejected for every mode.
    let mut registry = GuidRegistry::new();
    let err = apply_trigger_reset(
        report.xml.as_str(),
        &mut registry,
        ResetTriggerMode::AppendWithGuid(g(0)),
    )
    .unwrap_err();
    assert!(err.contains("non-zero"), "{err}");
    assert!(apply_trigger_reset("<ModOps>", &mut registry, ResetTriggerMode::None).is_err());
    let _ = dict;
}

// ---------------------------------------------------------------------------
// MODCREATETRIGGER
// ---------------------------------------------------------------------------

fn assert_single_no_temp_files(dir: &Path) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(
            !name.contains(".tmp-"),
            "temporary file left behind: {name}"
        );
    }
}

#[test]
fn create_mod_trigger_all_editor_sources_round_trip() {
    let shipped_before = shipped_snapshot();
    let dir = tempdir().expect("tempdir");
    let root = dir.path();
    let dict = dictionary();

    // --- Generic object editors: object GUID + explicit output path ---
    let generic_sources = [
        (EditorTriggerSource::Product, "product.xml"),
        (EditorTriggerSource::Farm, "farm.xml"),
        (EditorTriggerSource::Factory, "factory.xml"),
        (EditorTriggerSource::Item, "item.xml"),
        (EditorTriggerSource::Vehicle, "vehicle.xml"),
        (EditorTriggerSource::Public, "public.xml"),
    ];
    let object_guid = g(1_500_000_005);
    let mut generic_state = TriggerState::new(TriggerMode::Objects);
    generic_state.unhide_object = target(1_010_195, Some(1));
    generic_state.unlock_object = target(1_010_195, Some(2));
    for (source, file_name) in generic_sources {
        assert_eq!(
            source.trigger_parent(),
            modtool_gui::trigger_output::TriggerParent::Generic
        );
        assert_eq!(
            source.find_target_guid(Some(object_guid)),
            Some(object_guid)
        );
        assert!(source.default_relative_path().is_none());
        let path = root.join(file_name);
        let options = CreateModTriggerOptions::default();
        let names = names_for(object_guid, &generic_state, &options.output);
        let mut registry = GuidRegistry::new();
        let report: ModTriggerReport = create_mod_trigger_for_editor(
            source,
            root,
            Some(object_guid),
            Some(&path),
            &mut registry,
            &generic_state,
            &options,
            &names,
        )
        .unwrap_or_else(|error| panic!("{source:?}: {error}"));
        assert_eq!(report.path, path);
        assert_eq!(report.document.generation.asset_guid, object_guid);
        assert_eq!(report.document.trigger_count, 2);
        assert_eq!(report.document.trigger_guids.len(), 2);
        assert!(report.document.reset_guid.is_none());
        assert_eq!(report.bytes_written, report.document.xml.len());
        assert_eq!(fs::read_to_string(&path).unwrap(), report.document.xml);
        assert_eq!(report.readback.template.as_deref(), Some("ConditionEvent"));
        assert_eq!(
            report
                .readback
                .update
                .as_ref()
                .and_then(|update| update.mode),
            Some(TriggerMode::Objects)
        );
        let parsed = assert_valid_modops(&report.document.xml);
        assert_eq!(parsed.errors().count(), 0);
        assert_single_no_temp_files(root);
        // Round trip through IMPORTTRIGGERS (mode 0 binds both halves to the
        // first condition = unhide target with amount 1).
        let imported =
            import_triggers(&path, TriggerRole::Unlock, &TriggerState::default()).unwrap();
        assert_eq!(imported.template.as_deref(), Some("ConditionEvent"));
        assert_eq!(imported.mode, Some(TriggerMode::Objects));
        assert_eq!(imported.state.mode, TriggerMode::Objects);
        assert_eq!(imported.state.unhide_object, target(1_010_195, Some(1)));
        assert_eq!(imported.state.unlock_object, target(1_010_195, Some(1)));
        assert_eq!(imported.trigger_name.as_deref(), Some("MOD Trigger"));
        assert_eq!(
            imported.trigger_guid,
            Some(report.document.trigger_guids[0])
        );
        assert_eq!(imported.trigger_guids, report.document.trigger_guids);
        assert_eq!(imported.asset_guids, vec![object_guid]);
    }

    // Generic editors require the object GUID and an explicit output path.
    let mut registry = GuidRegistry::new();
    let names = TriggerNames::new();
    let err = create_mod_trigger_for_editor(
        EditorTriggerSource::Product,
        root,
        None,
        Some(&root.join("x.xml")),
        &mut registry,
        &generic_state,
        &CreateModTriggerOptions::default(),
        &names,
    )
    .unwrap_err();
    assert!(err.contains("object GUID"), "{err}");
    let err = create_mod_trigger_for_editor(
        EditorTriggerSource::Item,
        root,
        Some(object_guid),
        None,
        &mut registry,
        &generic_state,
        &CreateModTriggerOptions::default(),
        &names,
    )
    .unwrap_err();
    assert!(err.contains("explicit output path"), "{err}");

    // --- Docklands: fixed target 601470, workspace Docklands/DocklandsTrigger.xml ---
    let docklands = EditorTriggerSource::Docklands;
    assert_eq!(
        docklands.trigger_parent(),
        modtool_gui::trigger_output::TriggerParent::Docklands
    );
    assert_eq!(docklands.find_target_guid(None), Some(g(601_470)));
    assert_eq!(
        docklands.default_relative_path(),
        Some("Docklands/DocklandsTrigger.xml")
    );
    let mut docklands_state = TriggerState::new(TriggerMode::Population);
    docklands_state.unhide_population = target(15_000_002, Some(1));
    docklands_state.unlock_population = target(15_000_002, Some(250));
    let options = CreateModTriggerOptions::default();
    let names = names_for(g(601_470), &docklands_state, &options.output);
    let mut registry = GuidRegistry::new();
    let report = create_mod_trigger_for_editor(
        docklands,
        root,
        None,
        None,
        &mut registry,
        &docklands_state,
        &options,
        &names,
    )
    .unwrap();
    assert_eq!(report.path, root.join("Docklands/DocklandsTrigger.xml"));
    assert_eq!(report.document.generation.asset_guid, g(601_470));
    assert_eq!(
        report.readback.template.as_deref(),
        Some("ConditionPlayerCounter")
    );
    assert_eq!(
        report
            .readback
            .update
            .as_ref()
            .and_then(|update| update.mode),
        Some(TriggerMode::Population)
    );
    assert_valid_modops(&report.document.xml);
    // Path override wins over the workspace default.
    let override_path = root.join("custom_docklands_trigger.xml");
    let mut registry = GuidRegistry::new();
    let names = names_for(g(601_470), &docklands_state, &options.output);
    let report_override = create_mod_trigger_for_editor(
        docklands,
        root,
        None,
        Some(&override_path),
        &mut registry,
        &docklands_state,
        &options,
        &names,
    )
    .unwrap();
    assert_eq!(report_override.path, override_path);
    assert!(override_path.is_file());
    // The explicit create_mod_trigger path matches the editor helper.
    let direct_path = root.join("direct_docklands.xml");
    let mut registry = GuidRegistry::new();
    let names = names_for(g(601_470), &docklands_state, &options.output);
    let direct = create_mod_trigger(
        &direct_path,
        &mut registry,
        g(601_470),
        &docklands_state,
        &options,
        &names,
    )
    .unwrap();
    assert_eq!(
        direct.readback.template.as_deref(),
        Some("ConditionPlayerCounter")
    );
    assert_single_no_temp_files(root);

    // --- Research: fixed target 118940, reset trigger enabled ---
    let research = EditorTriggerSource::Research;
    assert_eq!(
        research.trigger_parent(),
        modtool_gui::trigger_output::TriggerParent::Research
    );
    assert_eq!(research.find_target_guid(None), Some(g(118_940)));
    assert_eq!(
        research.default_path(root),
        Some(root.join("Research/ResearchInstituteTrigger.xml"))
    );
    let mut research_state = TriggerState::new(TriggerMode::Objects);
    research_state.unhide_object = target(1_010_195, Some(1));
    research_state.unlock_object = target(1_010_195, Some(1));
    let options = CreateModTriggerOptions::default().with_reset_trigger(true);
    let names = names_for(g(118_940), &research_state, &options.output);
    let mut registry = GuidRegistry::new();
    let report = create_mod_trigger_for_editor(
        research,
        root,
        None,
        None,
        &mut registry,
        &research_state,
        &options,
        &names,
    )
    .unwrap();
    assert_eq!(
        report.path,
        root.join("Research/ResearchInstituteTrigger.xml")
    );
    assert_eq!(report.document.generation.asset_guid, g(118_940));
    assert_eq!(report.document.trigger_count, 2);
    let reset_guid = report.document.reset_guid.expect("reset trigger");
    assert!(
        report
            .document
            .trigger_guids
            .iter()
            .all(|guid| *guid != reset_guid)
    );
    let reset_xml = report.document.reset_xml.expect("reset xml");
    assert!(reset_xml.contains("<Name>Register</Name>"));
    assert!(report.document.xml.contains("<Name>Register</Name>"));
    assert!(report.readback.trigger_guids.contains(&reset_guid));
    assert_eq!(report.readback.template.as_deref(), Some("ConditionEvent"));
    assert_valid_modops(&report.document.xml);
    assert_single_no_temp_files(root);

    // --- Document-only creation touches no file; overwrite replaces old content ---
    let mut registry = GuidRegistry::new();
    let names = names_for(object_guid, &generic_state, &options.output);
    let document = create_mod_trigger_document(
        &mut registry,
        object_guid,
        &generic_state,
        &CreateModTriggerOptions::default(),
        &names,
    )
    .unwrap();
    assert_eq!(document.trigger_count, 2);
    assert_valid_modops(&document.xml);
    let overwrite_path = root.join("overwrite.xml");
    write_file(&overwrite_path, "old content");
    let mut registry = GuidRegistry::new();
    let names = names_for(
        object_guid,
        &generic_state,
        &CreateModTriggerOptions::default().output,
    );
    let overwritten = create_mod_trigger(
        &overwrite_path,
        &mut registry,
        object_guid,
        &generic_state,
        &CreateModTriggerOptions::default(),
        &names,
    )
    .unwrap();
    assert!(overwritten.document.xml.starts_with("<ModOps>"));
    assert_eq!(
        fs::read_to_string(&overwrite_path).unwrap(),
        overwritten.document.xml
    );
    assert_single_no_temp_files(root);
    let _ = dict;

    // --- Shipped tree untouched: only temp dirs were written ---
    assert_eq!(shipped_snapshot(), shipped_before);
    let _ = PathBuf::new();
}

// ---------------------------------------------------------------------------
// IMPORTTRIGGERS
// ---------------------------------------------------------------------------

#[test]
fn import_triggers_modes_roles_errors_and_by_id() {
    let dir = tempdir().expect("tempdir");
    let root = dir.path();
    let dict = dictionary();

    // Create source trigger files with MODCREATETRIGGER.
    let make_file = |name: &str, state: &TriggerState, asset: u32, registry: &mut GuidRegistry| {
        let path = root.join(name);
        let options = CreateModTriggerOptions::default();
        let names = names_for(g(asset), state, &options.output);
        create_mod_trigger(&path, registry, g(asset), state, &options, &names).unwrap()
    };

    // --- Population ---
    let mut population = TriggerState::new(TriggerMode::Population);
    population.unhide_population = target(15_000_002, Some(250));
    population.unlock_population = target(15_000_002, Some(750));
    let mut registry = GuidRegistry::new();
    let population_report = make_file("population.xml", &population, 1_500_000_020, &mut registry);
    let initial = TriggerState::default();
    let outcome: ImportTriggerOutcome =
        import_triggers(&population_report.path, TriggerRole::Unlock, &initial).unwrap();
    assert_eq!(outcome.role, TriggerRole::Unlock);
    assert_eq!(outcome.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(outcome.mode, Some(TriggerMode::Population));
    assert_eq!(outcome.state.mode, TriggerMode::Population);
    // Mode 0 binds both halves to the first condition (250).
    assert_eq!(
        outcome.state.unhide_population,
        target(15_000_002, Some(250))
    );
    assert_eq!(
        outcome.state.unlock_population,
        target(15_000_002, Some(250))
    );
    let info = outcome.info.expect("legacy population info");
    assert_eq!(info.trigger_type, TriggerMode::Population);
    assert_eq!(info.action_code, 4);
    assert_eq!(info.amount, 250);
    assert_eq!(info.population_guid, g(15_000_002));
    assert_eq!(
        outcome.trigger_guid,
        Some(population_report.document.trigger_guids[0])
    );
    assert_eq!(outcome.trigger_name.as_deref(), Some("MOD Trigger"));
    assert_eq!(
        outcome.trigger_guids,
        population_report.document.trigger_guids
    );
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_020)]);
    assert!(outcome.warnings.is_empty());
    assert!(outcome.update.is_some());

    // Mode 1 (Unhide) sets only the unhide half; unlock keeps the initial value.
    let initial_unhide = TriggerState {
        unlock_population: target(15_000_002, Some(999)),
        ..TriggerState::default()
    };
    let outcome = import_triggers(
        &population_report.path,
        TriggerRole::Unhide,
        &initial_unhide,
    )
    .unwrap();
    assert_eq!(outcome.state.mode, TriggerMode::Population);
    assert_eq!(
        outcome.state.unhide_population,
        target(15_000_002, Some(250))
    );
    assert_eq!(
        outcome.state.unlock_population,
        target(15_000_002, Some(999))
    );
    let info = outcome.info.expect("population info");
    assert_eq!(info.action_code, 5);
    assert_eq!(info.amount, 250);

    // --- Objects ---
    let mut objects = TriggerState::new(TriggerMode::Objects);
    objects.unhide_object = target(1_010_195, Some(2));
    objects.unlock_object = target(1_010_195, Some(1));
    let mut registry = GuidRegistry::new();
    let objects_report = make_file("objects.xml", &objects, 1_500_000_021, &mut registry);
    let outcome = import_triggers(
        &objects_report.path,
        TriggerRole::Unlock,
        &TriggerState::default(),
    )
    .unwrap();
    assert_eq!(outcome.template.as_deref(), Some("ConditionEvent"));
    assert_eq!(outcome.mode, Some(TriggerMode::Objects));
    assert_eq!(outcome.state.mode, TriggerMode::Objects);
    assert_eq!(outcome.state.unhide_object, target(1_010_195, Some(2)));
    assert_eq!(outcome.state.unlock_object, target(1_010_195, Some(2)));
    assert!(outcome.info.is_none());
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_021)]);
    let initial_unhide = TriggerState {
        unlock_object: target(1_010_195, Some(77)),
        ..TriggerState::default()
    };
    let outcome =
        import_triggers(&objects_report.path, TriggerRole::Unhide, &initial_unhide).unwrap();
    assert_eq!(outcome.state.unhide_object, target(1_010_195, Some(2)));
    assert_eq!(outcome.state.unlock_object, target(1_010_195, Some(77)));

    // --- Unlock (ConditionUnlocked has no amount) ---
    let mut unlock = TriggerState::new(TriggerMode::Unlock);
    unlock.unhide_object = target(131_819, None);
    unlock.unlock_object = target(131_819, Some(5));
    let mut registry = GuidRegistry::new();
    let unlock_report = make_file("unlock.xml", &unlock, 1_500_000_022, &mut registry);
    let outcome = import_triggers(
        &unlock_report.path,
        TriggerRole::Unlock,
        &TriggerState::default(),
    )
    .unwrap();
    assert_eq!(outcome.template.as_deref(), Some("ConditionUnlocked"));
    assert_eq!(outcome.mode, Some(TriggerMode::Unlock));
    assert_eq!(outcome.state.mode, TriggerMode::Unlock);
    assert_eq!(outcome.state.unhide_object.guid, Some(g(131_819)));
    assert_eq!(outcome.state.unhide_object.amount, None);
    assert_eq!(outcome.state.unlock_object.guid, Some(g(131_819)));
    assert_eq!(
        outcome.state.unlock_object.amount, None,
        "first condition has no amount"
    );
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_022)]);

    // --- AlwaysTrue ---
    let always = TriggerState::new(TriggerMode::AlwaysTrue);
    let mut registry = GuidRegistry::new();
    let always_report = make_file("always.xml", &always, 1_500_000_023, &mut registry);
    let outcome = import_triggers(
        &always_report.path,
        TriggerRole::Unhide,
        &TriggerState::default(),
    )
    .unwrap();
    assert_eq!(outcome.template.as_deref(), Some("ConditionAlwaysTrue"));
    assert_eq!(outcome.mode, Some(TriggerMode::AlwaysTrue));
    assert_eq!(outcome.state, TriggerState::new(TriggerMode::AlwaysTrue));
    assert_eq!(outcome.asset_guids, vec![g(1_500_000_023)]);
    assert!(outcome.warnings.is_empty());

    // --- Unsupported condition template: valid XML, honest no-op + warning ---
    let unsupported_xml = definition_xml(
        "1600000001",
        Some("Weird Trigger"),
        "UnlockAssets",
        1_010_195,
        "ConditionSomethingElse",
        "",
    );
    let unsupported_path = root.join("unsupported.xml");
    write_file(&unsupported_path, &unsupported_xml);
    let before = TriggerState::new(TriggerMode::Objects);
    let outcome = import_triggers(&unsupported_path, TriggerRole::Unlock, &before).unwrap();
    assert_eq!(outcome.template.as_deref(), Some("ConditionSomethingElse"));
    assert_eq!(outcome.mode, None);
    assert!(outcome.update.is_none());
    assert_eq!(outcome.state, before);
    assert_eq!(outcome.trigger_guid, Some(g(1_600_000_001)));
    assert_eq!(outcome.trigger_name.as_deref(), Some("Weird Trigger"));
    assert_eq!(outcome.asset_guids, vec![g(1_010_195)]);
    assert_eq!(outcome.warnings.len(), 1);
    assert!(
        outcome.warnings[0].contains("not supported"),
        "{:?}",
        outcome.warnings
    );

    // --- Malformed XML and bad numeric values are honest errors ---
    let malformed_path = root.join("malformed.xml");
    write_file(
        &malformed_path,
        "<ModOps><ModOp><Asset><Template>Trigger</Template>",
    );
    let err = import_triggers(
        &malformed_path,
        TriggerRole::Unlock,
        &TriggerState::default(),
    )
    .unwrap_err();
    assert!(err.contains("malformed.xml"), "{err}");
    let missing_path = root.join("missing.xml");
    let err =
        import_triggers(&missing_path, TriggerRole::Unlock, &TriggerState::default()).unwrap_err();
    assert!(err.contains("missing.xml"), "{err}");
    let bad_amount_path = root.join("bad_amount.xml");
    let bad_amount = fs::read_to_string(&population_report.path)
        .unwrap()
        .replacen(
            "<CounterAmount>250</CounterAmount>",
            "<CounterAmount>abc</CounterAmount>",
            1,
        );
    write_file(&bad_amount_path, &bad_amount);
    let err = import_triggers(
        &bad_amount_path,
        TriggerRole::Unlock,
        &TriggerState::default(),
    )
    .unwrap_err();
    assert!(err.contains("bad_amount.xml"), "{err}");
    assert!(
        err.contains("CounterAmount") || err.to_lowercase().contains("invalid"),
        "{err}"
    );

    // --- import_triggers_by_id: FILENAMEWILD lookup in EditorFiles/Trigger ---
    let editor_files = root.join("EditorFiles");
    let trigger_dir = editor_files.join("Trigger");
    fs::create_dir_all(&trigger_dir).unwrap();
    fs::copy(
        &population_report.path,
        trigger_dir.join("130249 [Population Unhide].xml"),
    )
    .unwrap();
    // `_MOD` variant is ignored while the normal file exists (prefer_mods off).
    let mut registry = GuidRegistry::new();
    let mod_population = TriggerState::new(TriggerMode::Population);
    let mut mod_state = mod_population;
    mod_state.unhide_population = target(15_000_002, Some(999));
    mod_state.unlock_population = target(15_000_002, Some(999));
    let options = CreateModTriggerOptions::default();
    let names = names_for(g(1_500_000_020), &mod_state, &options.output);
    let mod_report = create_mod_trigger(
        &trigger_dir.join("130249 [Population Unhide_MOD].xml"),
        &mut registry,
        g(1_500_000_020),
        &mod_state,
        &options,
        &names,
    )
    .unwrap();
    assert!(mod_report.path.is_file());
    let by_id = import_triggers_by_id(
        &editor_files,
        "130249",
        TriggerRole::Unlock,
        &TriggerState::default(),
    )
    .unwrap()
    .expect("resolved by numeric ID");
    assert_eq!(
        by_id.file,
        trigger_dir.join("130249 [Population Unhide].xml")
    );
    assert_eq!(by_id.template.as_deref(), Some("ConditionPlayerCounter"));
    assert_eq!(by_id.state.unhide_population, target(15_000_002, Some(250)));
    assert!(
        import_triggers_by_id(
            &editor_files,
            "999999",
            TriggerRole::Unlock,
            &TriggerState::default()
        )
        .unwrap()
        .is_none()
    );
    let err = import_triggers_by_id(
        &editor_files,
        "not-a-number",
        TriggerRole::Unlock,
        &TriggerState::default(),
    )
    .unwrap_err();
    assert!(err.contains("resolve") || err.contains("Invalid"), "{err}");
    let _ = dict;
    let _ = PathBuf::new();
}

// ---------------------------------------------------------------------------
// FINDTRIGGERS
// ---------------------------------------------------------------------------

fn copy_definition(dir: &Path, name: &str, xml: &str) -> PathBuf {
    let path = dir.join(name);
    write_file(&path, xml);
    path
}

#[test]
fn find_and_resolve_triggers_cache_definitions_and_pools() {
    let dir = tempdir().expect("tempdir");
    let editor_files = dir.path().join("EditorFiles");
    let trigger_dir = editor_files.join("Trigger");
    fs::create_dir_all(&trigger_dir).unwrap();

    // Two population definitions targeting 601470: unlock-only and unhide-only.
    let unlock_path = copy_definition(
        &trigger_dir,
        "130251 [Unlock Def].xml",
        &definition_xml(
            "1600000101",
            Some("Unlock Def"),
            "UnlockAssets",
            601_470,
            "ConditionPlayerCounter",
            &population_counter("15000002", "750"),
        ),
    );
    let unhide_path = copy_definition(
        &trigger_dir,
        "130249 [Unhide Def].xml",
        &definition_xml(
            "1600000102",
            None,
            "UnhideAssets",
            601_470,
            "ConditionPlayerCounter",
            &population_counter("15000002", "250"),
        ),
    );
    // Broken file: reported as skipped by the scan, never panics.
    copy_definition(&trigger_dir, "130255 [Broken].xml", "<ModOps><broken");
    // Pool-only definition: targets pool 1600000999 which lists 601470.
    copy_definition(
        &trigger_dir,
        "130253 [Pool Unlock].xml",
        &definition_xml(
            "1600000103",
            Some("Pool Unlock"),
            "UnlockAssets",
            1_600_000_999,
            "ConditionAlwaysTrue",
            "",
        ),
    );

    let mut dict = dictionary();
    dict.add_text("1600000102", "Translated Unhide");

    let store = TriggerCacheStore::new(&editor_files);
    let target_guid = g(601_470);
    let empty_pools = AssetPoolIndex::default();
    let matches = find_triggers(&store, &empty_pools, target_guid, &dict).unwrap();
    assert_eq!(matches.len(), 2, "{matches:?}");
    // Unlock candidates come first, then unhide candidates.
    assert_eq!(
        matches[0].source,
        modtool_gui::trigger_output::TriggerMatchSource::TriggerDefinition
    );
    assert_eq!(matches[0].guid, g(1_600_000_101));
    assert_eq!(matches[0].trigger_id, Some(g(130_251)));
    assert_eq!(matches[0].name, "Unlock Def");
    assert_eq!(matches[0].path, unlock_path);
    assert!(matches[0].unlock && !matches[0].unhide);
    // Definition without Standard/Name uses the text dictionary.
    assert_eq!(matches[1].guid, g(1_600_000_102));
    assert_eq!(matches[1].trigger_id, Some(g(130_249)));
    assert_eq!(matches[1].name, "Translated Unhide");
    assert_eq!(matches[1].path, unhide_path);
    assert!(!matches[1].unlock && matches[1].unhide);
    // A file matching both lists is merged with both flags.
    let both_path = copy_definition(
        &trigger_dir,
        "130254 [Both Def].xml",
        "<ModOps>\n<ModOp Type=\"addnextSibling\" GUID=\"130248\">\n<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard><GUID>1600000104</GUID><Name>Both Def</Name></Standard>\n<Trigger><TriggerCondition><Template>ConditionAlwaysTrue</Template><Values><Condition/></Values></TriggerCondition><TriggerActions><Item><TriggerAction><Template>ActionUnlockAsset</Template><Values><Action/><ActionUnlockAsset><UnhideAssets><Item><Asset>601470</Asset></Item></UnhideAssets><UnlockAssets><Item><Asset>601470</Asset></Item></UnlockAssets></ActionUnlockAsset></Values></TriggerAction></Item></TriggerActions></Trigger>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n",
    );
    let matches = find_triggers(&store, &empty_pools, target_guid, &dict).unwrap();
    let both = matches
        .iter()
        .find(|item| item.path == both_path)
        .expect("both definition");
    assert!(both.unlock && both.unhide);
    assert_eq!(
        matches.iter().filter(|item| item.path == both_path).count(),
        1
    );
    assert_eq!(matches.len(), 3);
    // Unrelated target: no matches (broken file skipped silently in this list).
    assert!(
        find_triggers(&store, &empty_pools, g(999_999_999), &dict)
            .unwrap()
            .is_empty()
    );

    // --- Asset pool reachability (FINDINASSETPOOL) ---
    write_file(
        &editor_files.join("_lAssets/xml.list"),
        "1600000999 [Pool].xml\n",
    );
    write_file(
        &editor_files.join("_tAll/1600000999 [Pool].xml"),
        &pool_xml(1_600_000_999, 601_470),
    );
    let pools = load_asset_pools(&editor_files, AssetPoolScope::Default, &mut |_, _| {}).unwrap();
    assert_eq!(pools.pools().len(), 1);
    assert!(pools.warnings().is_empty(), "{:?}", pools.warnings());
    let reachable = pools.find_in_asset_pool(target_guid);
    assert_eq!(reachable.pool_ids, vec![g(1_600_000_999)]);
    let matches = find_triggers(&store, &pools, target_guid, &dict).unwrap();
    let pool_match = matches
        .iter()
        .find(|item| item.name == "Pool Unlock")
        .expect("pool definition reachable through the asset pool");
    assert_eq!(pool_match.guid, g(1_600_000_103));
    assert_eq!(pool_match.trigger_id, Some(g(130_253)));
    assert!(pool_match.unlock && !pool_match.unhide);
    assert!(matches.len() >= 4);
    // Missing legacy pool cache is an honest error.
    let missing_editor_files = dir.path().join("NoPools");
    fs::create_dir_all(&missing_editor_files).unwrap();
    let err = load_asset_pools(
        &missing_editor_files,
        AssetPoolScope::Default,
        &mut |_, _| {},
    )
    .unwrap_err();
    assert!(err.contains("asset pool cache"), "{err}");

    // --- Cache rows ---
    let cached_target = g(1_500_000_020);
    let mut cached_state = TriggerState::new(TriggerMode::Population);
    cached_state.unhide_population = target(15_000_002, Some(1));
    cached_state.unlock_population = target(15_000_002, Some(250));
    let saved = store
        .save_state(cached_target, &cached_state, true)
        .unwrap();
    let cache_path = saved.saved_path().expect("saved cache").to_path_buf();
    assert_eq!(cache_path, store.cache_path(cached_target));
    // The definition scan is not consulted while a cache exists.
    let matches = find_triggers(&store, &empty_pools, cached_target, &dict).unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(
        matches[0].source,
        modtool_gui::trigger_output::TriggerMatchSource::Cache
    );
    assert_eq!(matches[0].guid, cached_target);
    assert_eq!(matches[0].name, "Cached Object");
    assert_eq!(matches[0].path, cache_path);
    assert!(matches[0].unlock && matches[0].unhide);
    // Cache without a translation uses the target GUID text.
    let untranslated = g(1_500_000_021);
    store
        .save_state(
            untranslated,
            &TriggerState::new(TriggerMode::AlwaysTrue),
            true,
        )
        .unwrap();
    let matches = find_triggers(&store, &empty_pools, untranslated, &dict).unwrap();
    assert_eq!(matches[0].name, "1500000021");
    assert!(matches[0].unlock && matches[0].unhide);
    // Objects cache with only the unlock half filled.
    let mut half = TriggerState::new(TriggerMode::Objects);
    half.unlock_object = target(1_010_195, Some(4));
    let half_guid = g(1_500_000_022);
    store.save_state(half_guid, &half, true).unwrap();
    let matches = find_triggers(&store, &empty_pools, half_guid, &dict).unwrap();
    assert!(matches[0].unlock && !matches[0].unhide);

    // --- resolve_triggers: full FINDTRIGGERS(force = true) over the scan ---
    let mut chooser = FirstCandidate;
    let resolved = resolve_triggers(
        &store,
        &pools,
        target_guid,
        true,
        &TriggerState::default(),
        &mut chooser,
        &dict,
    )
    .unwrap();
    assert!(matches!(
        resolved.outcome,
        TriggerFindOutcome::Resolved { .. }
    ));
    assert_eq!(resolved.cache_path, Some(store.cache_path(target_guid)));
    assert!(store.cache_path(target_guid).is_file());
    assert_eq!(
        resolved.state.map(|state| state.mode),
        Some(TriggerMode::Population)
    );
    let state = resolved.state.unwrap();
    // Two unlock triggers: the chosen one counts for both conditions (63456).
    assert_eq!(state.unhide_population, target(15_000_002, Some(750)));
    assert_eq!(state.unlock_population, target(15_000_002, Some(750)));
    assert!(
        resolved
            .matches
            .iter()
            .any(|item| item.name == "Unlock Def")
    );
    assert!(
        resolved
            .matches
            .iter()
            .any(|item| item.name == "Translated Unhide")
    );
    assert!(
        resolved
            .warnings
            .iter()
            .any(|warning| warning.contains("130255 [Broken].xml")),
        "{:?}",
        resolved.warnings
    );
    // A second find without force now restores the cache instead of scanning.
    let cached = resolve_triggers(
        &store,
        &pools,
        target_guid,
        false,
        &TriggerState::default(),
        &mut chooser,
        &dict,
    )
    .unwrap();
    assert!(matches!(cached.outcome, TriggerFindOutcome::Cached { .. }));
    assert_eq!(cached.state, Some(state));
    assert_eq!(cached.cache_path, None);
    assert_eq!(cached.matches.len(), 1);
    assert_eq!(
        cached.matches[0].source,
        modtool_gui::trigger_output::TriggerMatchSource::Cache
    );
    assert_eq!(cached.matches[0].guid, target_guid);
    assert!(cached.warnings.is_empty());
    // find_triggers now also reports the restored cache row.
    let matches = find_triggers(&store, &pools, target_guid, &dict).unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].path, store.cache_path(target_guid));

    // --- Definitions exist, nothing matches → AlwaysTrue + cache write ---
    let unmatched = g(999_999_999);
    let resolved = resolve_triggers(
        &store,
        &pools,
        unmatched,
        true,
        &TriggerState::default(),
        &mut chooser,
        &dict,
    )
    .unwrap();
    assert!(matches!(
        resolved.outcome,
        TriggerFindOutcome::AlwaysTrue { .. }
    ));
    assert_eq!(
        resolved.state.map(|state| state.mode),
        Some(TriggerMode::AlwaysTrue)
    );
    assert!(resolved.matches.is_empty());
    assert!(store.cache_path(unmatched).is_file());
    assert!(resolved.cache_path.is_some());

    // --- No trigger definitions at all → NoTriggerDefinitions, no cache ---
    let empty_dir = tempdir().unwrap();
    let empty_files = empty_dir.path().join("EditorFiles");
    fs::create_dir_all(&empty_files).unwrap();
    let empty_store = TriggerCacheStore::new(&empty_files);
    let resolved = resolve_triggers(
        &empty_store,
        &empty_pools,
        target_guid,
        true,
        &TriggerState::default(),
        &mut chooser,
        &dict,
    )
    .unwrap();
    assert!(matches!(
        resolved.outcome,
        TriggerFindOutcome::NoTriggerDefinitions
    ));
    assert!(resolved.state.is_none());
    assert!(resolved.matches.is_empty());
    assert!(resolved.cache_path.is_none());
    assert!(!empty_store.cache_path(target_guid).exists());
    assert!(resolved.warnings.is_empty());
    let _ = PathBuf::new();
}

// ---------------------------------------------------------------------------
// UI sync helpers
// ---------------------------------------------------------------------------

#[test]
fn trigger_ui_snapshot_helpers() {
    let dict = dictionary();
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = target(15_000_002, Some(1));
    state.unlock_population = target(15_000_002, Some(250));
    let snapshot = trigger_ui_snapshot(&state, &dict);
    assert_eq!(snapshot.mode, TriggerMode::Population);
    assert_eq!(snapshot.checked_radio, "$CTRIGGERPOPULATION");
    assert_eq!(
        snapshot.layout,
        modtool_gui::trigger_output::handle_trigger_radio(TriggerMode::Population)
    );
    // HANDLETRIGGERRADIO Population: labels enabled, population rows shown and
    // enabled, object rows hidden.
    assert_eq!(
        snapshot.layout.state_of(TriggerRadioControl::Label1),
        (true, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhidePopulationButton),
        (true, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnlockPopulationAmount),
        (true, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhideObjectButton),
        (true, false)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnlockObjectAmount),
        (true, false)
    );
    assert_eq!(snapshot.unhide_population.button_text, "Artisans");
    assert_eq!(snapshot.unhide_population.amount, "1");
    assert_eq!(snapshot.unhide_population.guid, "15000002");
    assert_eq!(snapshot.unlock_population.button_text, "Artisans");
    assert_eq!(snapshot.unlock_population.amount, "250");
    assert_eq!(snapshot.unlock_population.guid, "15000002");
    assert_eq!(snapshot.unhide_object, Default::default());
    assert_eq!(snapshot.unlock_object, Default::default());

    // AlwaysTrue: radio checked, controls disabled but not hidden.
    let true_state = TriggerState::new(TriggerMode::AlwaysTrue);
    let snapshot = trigger_ui_snapshot(&true_state, &dict);
    assert_eq!(snapshot.checked_radio, "$CTRIGGERTRUE");
    assert_eq!(
        snapshot.layout.state_of(TriggerRadioControl::Label1),
        (false, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnlockObjectButton),
        (false, true)
    );

    // Objects: object rows visible/enabled and filled from the dictionary.
    let mut objects = TriggerState::new(TriggerMode::Objects);
    objects.unhide_object = target(1_010_195, Some(2));
    objects.unlock_object = target(1_010_195, None);
    let snapshot = trigger_ui_snapshot(&objects, &dict);
    assert_eq!(snapshot.checked_radio, "$CTRIGGEROBJECT");
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhideObjectButton),
        (true, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhideObjectAmount),
        (true, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhidePopulationButton),
        (true, false)
    );
    assert_eq!(snapshot.unhide_object.button_text, "Potatoes");
    assert_eq!(snapshot.unhide_object.amount, "2");
    assert_eq!(snapshot.unhide_object.guid, "1010195");
    assert_eq!(snapshot.unlock_object.button_text, "Potatoes");
    assert_eq!(snapshot.unlock_object.amount, "");
    assert_eq!(snapshot.unlock_object.guid, "1010195");
    assert_eq!(snapshot.unhide_population, Default::default());

    // Unlock mode: object buttons visible, amount inputs hidden (enabled).
    let mut unlock = TriggerState::new(TriggerMode::Unlock);
    unlock.unhide_object = target(131_819, Some(1));
    let snapshot = trigger_ui_snapshot(&unlock, &dict);
    assert_eq!(snapshot.checked_radio, "$CTRIGGERUNLOCK");
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhideObjectButton),
        (true, true)
    );
    assert_eq!(
        snapshot
            .layout
            .state_of(TriggerRadioControl::UnhideObjectAmount),
        (true, false)
    );
    assert_eq!(snapshot.unhide_object.button_text, "Taters");

    // Variable tables.
    assert_eq!(trigger_radio_var(TriggerMode::AlwaysTrue), "$CTRIGGERTRUE");
    assert_eq!(
        trigger_radio_var(TriggerMode::Population),
        "$CTRIGGERPOPULATION"
    );
    assert_eq!(trigger_radio_var(TriggerMode::Objects), "$CTRIGGEROBJECT");
    assert_eq!(trigger_radio_var(TriggerMode::Unlock), "$CTRIGGERUNLOCK");
    for (control, var) in [
        (TriggerRadioControl::Label1, "$LBLTRIG1"),
        (TriggerRadioControl::Label2, "$LBLTRIG2"),
        (
            TriggerRadioControl::UnhideObjectButton,
            "$BTTRIGGERUNHIDEOBJECT",
        ),
        (
            TriggerRadioControl::UnlockObjectButton,
            "$BTTRIGGERUNLOCKOBJECT",
        ),
        (
            TriggerRadioControl::UnhideObjectAmount,
            "$ITRIGGERUNHIDEOBJECT",
        ),
        (
            TriggerRadioControl::UnlockObjectAmount,
            "$ITRIGGERUNLOCKOBJECT",
        ),
        (
            TriggerRadioControl::UnhidePopulationButton,
            "$BTTRIGGERUNHIDEPOPULATION",
        ),
        (
            TriggerRadioControl::UnlockPopulationButton,
            "$BTTRIGGERUNLOCKPOPULATION",
        ),
        (
            TriggerRadioControl::UnhidePopulationAmount,
            "$ITRIGGERUNHIDEPOPULATION",
        ),
        (
            TriggerRadioControl::UnlockPopulationAmount,
            "$ITRIGGERUNLOCKPOPULATION",
        ),
    ] {
        assert_eq!(trigger_control_var(control), var);
    }
    let vars = trigger_target_vars(TriggerTargetKind::UnhidePopulation);
    assert_eq!(vars.button, "$BTTRIGGERUNHIDEPOPULATION");
    assert_eq!(vars.amount, "$ITRIGGERUNHIDEPOPULATION");
    assert_eq!(vars.guid, "$ITRIGGERUNHIDEPOPULATIONGUID");
    let vars = trigger_target_vars(TriggerTargetKind::UnlockPopulation);
    assert_eq!(vars.button, "$BTTRIGGERUNLOCKPOPULATION");
    assert_eq!(vars.amount, "$ITRIGGERUNLOCKPOPULATION");
    assert_eq!(vars.guid, "$ITRIGGERUNLOCKPOPULATIONGUID");
    let vars = trigger_target_vars(TriggerTargetKind::UnhideObject);
    assert_eq!(vars.button, "$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(vars.amount, "$ITRIGGERUNHIDEOBJECT");
    assert_eq!(vars.guid, "$ITRIGGERUNHIDEOBJECTGUID");
    let vars = trigger_target_vars(TriggerTargetKind::UnlockObject);
    assert_eq!(vars.button, "$BTTRIGGERUNLOCKOBJECT");
    assert_eq!(vars.amount, "$ITRIGGERUNLOCKOBJECT");
    assert_eq!(vars.guid, "$ITRIGGERUNLOCKOBJECTGUID");

    // TriggerTargetControls: empty target and unknown GUID fallbacks.
    let empty = trigger_target_controls(TriggerTarget::EMPTY, &dict);
    assert_eq!(empty, Default::default());
    let unknown = trigger_target_controls(target(424_242, Some(7)), &dict);
    assert_eq!(unknown.button_text, "424242");
    assert_eq!(unknown.amount, "7");
    assert_eq!(unknown.guid, "424242");

    // trigger_names_for inserts every GUID referenced by OUTPUTTRIGGER* and
    // lets TriggerNames fall back to raw IDs for unknown ones.
    let output = TriggerOutputOptions {
        passive_guid: Some(g(1_500_000_999)),
        chain_guid: Some(g(1_500_000_888)),
        ..TriggerOutputOptions::default()
    };
    let names = trigger_names_for(g(ASSET), &objects, &output, &dict);
    assert_eq!(names.text_for(g(ASSET)), "Test Object");
    assert_eq!(names.text_for(g(1_010_195)), "Potatoes");
    assert_eq!(names.text_for(g(1_500_000_999)), "Passive List");
    assert_eq!(names.text_for(g(1_500_000_888)), "Chain Object");
    assert_eq!(names.text_for(g(777_777)), "777777");
    // GameTextDictionary and TriggerNames both implement TriggerTextSource.
    assert_eq!(TriggerTextSource::text_for_id(&dict, "1010195"), "Potatoes");
    assert_eq!(
        TriggerTextSource::text_for_id(&names, "1500000000"),
        "Test Object"
    );
}
