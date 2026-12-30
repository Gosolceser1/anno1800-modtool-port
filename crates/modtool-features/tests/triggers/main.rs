//! Integration tests for the AutoIt trigger backend port.
//!
//! All tests are English-only and use synthetic trigger XML or the retail
//! fixtures under `target/` when they are present (tests that need real data
//! skip gracefully with a message). Scratch files live in `tempfile` temp
//! directories, never in the repository root.

mod asset_pool;
mod cache;
mod compiler;
mod find;
mod import;
mod legacy;
mod output;
mod output_edges;
mod participants;
mod radio;
mod reading;
mod real_retail;
mod reset;

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::triggers::{
    ADDITIONAL_PARTICIPANTS, AssetPoolIndex, AssetPoolScope, DOCKLANDS_TRIGGER_ASSET_GUID,
    FirstCandidate, PARTICIPANTS, ParticipantRegion, RESEARCH_TRIGGER_ASSET_GUID, TriggerCacheSave,
    TriggerCacheStore, TriggerCreateOptions, TriggerError, TriggerFileRead, TriggerFindOutcome,
    TriggerFragment, TriggerMode, TriggerNames, TriggerOutputKind, TriggerOutputOptions,
    TriggerParent, TriggerRadioControl, TriggerRole, TriggerState, TriggerStateUpdate,
    TriggerTarget, TriggerTargetUpdate, append_trigger_reset_xml, collect_trigger_assets,
    create_trigger_document, create_trigger_file, generate_triggers, get_triggers_line,
    handle_trigger_radio, import_trigger_file, modtool_trigger_string,
    parse_modtool_trigger_string, participant_for_key, participant_num_for_name,
    read_trigger_state_file, render_trigger_fragment, render_trigger_reset_modop,
    trigger_asset_guids_in_document, trigger_guid_for_find,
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

/// The text without line breaks and indentation.
fn compact(xml: &str) -> String {
    xml.lines().map(str::trim).collect()
}

/// Read a trigger file with this text.
fn read_trigger_state(text: &str) -> Result<TriggerFileRead, TriggerError> {
    let file = tempfile::NamedTempFile::new().expect("temporary file");
    fs::write(file.path(), text).expect("write trigger");
    read_trigger_state_file(file.path())
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
