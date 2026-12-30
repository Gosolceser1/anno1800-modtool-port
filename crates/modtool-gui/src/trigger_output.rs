//! Reusable trigger output / create / import / find workflows for the native
//! editors (Wave 5C).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` 5.5; the data layer is
//! the tested `modtool_features::triggers` backend (49 backend tests). This
//! module is the GUI-side workflow layer that editors call instead of
//! re-implementing exports, cache files, `FILENAMEWILD` lookups or the
//! trigger-control mapping:
//!
//! | AutoIt function | Lines | Rust entry points |
//! |---|---|---|
//! | `OUTPUTTRIGGERS` | 54791–54812 | [`output_triggers`], [`trigger_output_xml`], [`append_output_triggers`], [`TriggerOutputReport`] |
//! | `OUTPUTTRIGGERHEADER` / `FOOTER` / `TRUE` / `OBJECT` / `UNLOCKED` / `POPULATION` | 54705–54997 | `triggers::generate_triggers` / `TriggerOutputOptions` / `TriggerFragment` (re-exported) |
//! | `XML_OUTPUTTRIGGERRESET` | 54668–54704 | [`apply_trigger_reset`], [`ResetTriggerMode`], `triggers::render_trigger_reset_modop` / `append_trigger_reset_xml` |
//! | `MODCREATETRIGGER` | 54782–54790 | [`create_mod_trigger`], [`create_mod_trigger_document`], [`create_mod_trigger_for_editor`], [`ModTriggerReport`] |
//! | `IMPORTTRIGGERS` | 63483–63519 | [`import_triggers`], [`import_triggers_by_id`], [`ImportTriggerOutcome`] |
//! | `FINDTRIGGERS` (cache + scan) | 63313–63482 | [`find_triggers`], [`resolve_triggers`], [`TriggerMatch`], [`TriggerFindReport`] |
//! | `FINDINASSETPOOL` / `SAVETRIGGERS` / `FILENAMEWILD` | 63131–63159 / 63261–63312 / 48414–48445 | [`load_asset_pools`], `TriggerCacheStore::{save_state, load_state, find_trigger_definition_file}` (re-exported) |
//! | `HANDLETRIGGERRADIO` / `FINDTRIGGERS` UI sync | 57322–57387 / 63335–63392 | [`trigger_ui_snapshot`], [`trigger_control_var`], [`trigger_radio_var`], [`trigger_target_vars`], [`trigger_target_controls`] |
//! | `CHECKTRIGGERRADIO` `$BTFINDTRIGGER` / `$BTIMPORTTRIGGER` target + source | 52201–52209, 52188–52324 | [`EditorTriggerSource`], [`should_output_triggers`] |
//!
//! # Export (`OUTPUTTRIGGERS`)
//!
//! Source appends the `OUTPUTTRIGGER*` fragments to the object's open ModOps
//! file (`FileWriteLine($OUTFILE, $TRIGGERTEXT)`), then the export code runs
//! `XML_OUTPUTTRIGGERRESET($APPTEMP & "tmp.xml")` on the completed document
//! and gates trigger output with `$GUID >= $G_BASEGUIDLOWEST`
//! (53490/54073/56041/56378/59426/60733):
//!
//! * [`output_triggers`] returns a complete `<ModOps>…</ModOps>` document
//!   containing the generated fragments (and optional reset register trigger)
//!   plus the report (trigger GUIDs, `$GGUIDCOLLECTOR`, fallbacks, lint).
//! * [`append_output_triggers`] splices the same fragments before the closing
//!   `</ModOps>` of an editor-built ModOps document, optionally appends the
//!   reset trigger and validates the final XML.
//! * [`trigger_output_xml`] is the XML-only shorthand.
//! * Every returned/final document is validated with
//!   [`crate::packaging::validate_export_modops`] (`ModOpsDocument::parse` +
//!   Anno 1800 lint); parse errors are returned as `Err(String)` and lint
//!   findings are exposed in [`TriggerOutputReport::lint_findings`].
//!
//! # Create (`MODCREATETRIGGER`)
//!
//! Source `MODCREATETRIGGER($OUTFILE, $GUID, $CHAINGUID)` writes
//! `<ModOps>`, `OUTPUTTRIGGERS(...)`, `</ModOps>`, runs
//! `XML_OUTPUTTRIGGERRESET($OUTFILE)`, then `BEAUTIFYXML($OUTFILE)`.
//! [`create_mod_trigger`] writes the validated document atomically (UTF-8,
//! LF; parent directories created), re-reads it through
//! `read_trigger_state_file` and returns [`ModTriggerReport`]. The reset
//! trigger is off by default (`$G_CREATE_RESET_TRIGGER = 0`, line 38492) and
//! can be enabled through [`CreateModTriggerOptions::create_reset_trigger`].
//!
//! [`EditorTriggerSource`] encodes how `CHECKTRIGGERRADIO` picks the target
//! (`$BTFINDTRIGGER` lines 52201–52209) and where the two workspace editors
//! write their trigger file:
//! * `Docklands` → fixed asset `601470`, `SAVEDOCKLANDS` line 69556 writes
//!   `Docklands/DocklandsTrigger.xml`;
//! * `Research` → fixed asset `118940`, `SAVERESEARCH` line 70252 writes
//!   `Research/ResearchInstituteTrigger.xml`;
//! * `Product` / `Farm` / `Factory` / `Item` / `Vehicle` / `Public` → the
//!   editor object GUID (`$IGUID`) and a caller-supplied output path.
//!
//! # Import (`IMPORTTRIGGERS`)
//!
//! [`import_triggers`] parses one trigger definition file through the
//! tolerant backend (`import_trigger_file` + `read_trigger_state_file` +
//! `collect_trigger_assets`): it returns the applied [`TriggerState`] (mode
//! and target halves; `TriggerRole::Unlock` = legacy mode 0 binds both halves,
//! `TriggerRole::Unhide` = mode 1 sets only the unhide half), the partial
//! `TriggerStateUpdate`, the condition template/mode, the trigger asset GUID,
//! every `Template=Trigger` GUID and the asset GUIDs listed in
//! `UnlockAssets`/`UnhideAssets`. Malformed XML, missing files and non-numeric
//! values return `Err` with the file path; no panic. A valid file with an
//! unsupported condition returns `Ok` with `update = None`, `mode = None`, the
//! original state and a warning (matching the legacy no-op switch).
//! [`import_triggers_by_id`] resolves the numeric ID through `FILENAMEWILD`
//! (`TriggerCacheStore::find_trigger_definition_file`) like the AutoIt
//! callers `IMPORTTRIGGERS(IDFROMFILENAME($RET), 0/1)`.
//!
//! # Find (`FINDTRIGGERS`)
//!
//! * [`find_triggers`] lists trigger candidates for a target GUID: if
//!   `_tTriggers/<guid>.xml` exists it returns one `Cache` match (restored
//!   state), otherwise it scans `EditorFiles/Trigger/*.xml` through
//!   `search_trigger_definitions` (asset pools + action `UnlockAssets` /
//!   `UnhideAssets`) and returns the merged definition matches with display
//!   names from `Standard/Name`, the text dictionary (`TEXTFORID`) or the
//!   file name.
//! * [`resolve_triggers`] is the full `FINDTRIGGERS(guid, force)` workflow:
//!   force-delete, cache restore or scan + chooser + import (unlock then
//!   unhide), cache write (`SAVETRIGGERS($GUID, 1)`), `AlwaysTrue` when
//!   nothing matched; it returns the backend [`TriggerFindOutcome`], the
//!   resulting state and the candidate matches. This is what an editor's
//!   `$BTFINDTRIGGER` should call (with `force = true` and
//!   `EditorTriggerSource::find_target_guid`).
//!
//! # Writable paths only
//!
//! None of these helpers derives a path from `Resources.modtool_dir` or any
//! shipped folder. Every write destination is caller-supplied or relative to
//! a caller-supplied `workspace_root` (use the editor's scratch workspace,
//! e.g. `target/tmp/...` or a test temp dir, never `ModTool_5.5/ModTool/Temp`).
//! Reads of the shipped `EditorFiles` caches are allowed.
//!
//! # Deviations / fixed defects (on top of the backend fixes)
//!
//! 1. **No external `BeautifyXML.exe`.** The trigger fragments are already
//!    newline-formatted by the backend; output is UTF-8/LF and validated
//!    before any write (the legacy code wrote the file first and beautified
//!    it afterwards).
//! 2. **Validation before write.** [`create_mod_trigger`] /
//!    [`create_mod_trigger_document`] / [`output_triggers`] /
//!    [`append_output_triggers`] run `validate_export_modops` and refuse to
//!    write an invalid document; lint findings are returned, never hidden.
//! 3. **`MODCREATETRIGGER` and the reset trigger.** The reset register
//!    trigger is optional ([`ResetTriggerMode`] /
//!    `create_reset_trigger`), default off like the 5.5 setting. In
//!    [`output_triggers`] the reset op can be appended to the returned
//!    document or rendered with an explicit GUID.
//! 4. **`FINDTRIGGERS` cache/scan separation.** The source returns early when
//!    a cache exists, and ignores skipped definition files. [`find_triggers`]
//!    reports the cache as a `Cache` match and definition scans as
//!    `TriggerDefinition` matches; skipped files are surfaced in
//!    [`TriggerFindReport::warnings`].
//! 5. **`FINDTRIGGERS` bug fixes** (unlock-only chooser list, unrelated
//!    `ProductionChain` early return, dropped cache targets, `_MOD`
//!    re-resolution) are inherited from the backend; `resolve_triggers`
//!    passes the resolver into `TriggerCacheStore::find_triggers`.
//! 6. **`IMPORTTRIGGERS` only imported `ConditionPlayerCounter`** in 5.5;
//!    [`import_triggers`] imports all four supported kinds (backend fix) and
//!    additionally exposes target asset GUIDs, all trigger asset GUIDs and
//!    the trigger name.
//! 7. **Names for XML comments.** `TriggerNames` needs explicit entries;
//!    [`trigger_names_for`] fills the object, passive/chain and target GUIDs
//!    from any [`TriggerTextSource`] (`GameTexts`, `GameTextDictionary`,
//!    `TriggerNames`). Names with `--`/trailing `-` are sanitized by the
//!    backend so comments cannot break XML.
//! 8. **UI sync** ([`trigger_ui_snapshot`]) returns the `HANDLETRIGGERRADIO`
//!    layout plus the button/amount/GUID texts for all four targets, so
//!    editors no longer duplicate the radio/label/target variable table.
//! 9. **Import mode values.** `TriggerRole::from_legacy_import_mode` /
//!    `legacy_import_mode` map `IMPORTTRIGGERS($GUID, $MODE)` (`> 0` =
//!    unhide, else unlock) and are re-exported.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_mods::{Guid, GuidRegistry};

use modtool_features::translation::GameTextDictionary;

pub use modtool_features::triggers::{
    ADDITIONAL_PARTICIPANTS, AssetPoolEntry, AssetPoolIndex, AssetPoolMatches, AssetPoolScope,
    DOCKLANDS_TRIGGER_ASSET_GUID, FirstCandidate, GeneratedTrigger, ImportedTriggerInfo,
    RESEARCH_TRIGGER_ASSET_GUID, TRIGGER_ACTION_UNHIDE, TRIGGER_ACTION_UNLOCK, TRIGGER_ANCHOR_GUID,
    TRIGGER_CACHE_DIR, TRIGGER_CACHE_LINE_COUNT, TRIGGER_DEFINITIONS_DIR,
    TRIGGER_RESET_ANCHOR_GUID, TriggerActionRecord, TriggerAssetRecord, TriggerCacheRestore,
    TriggerCacheSave, TriggerCacheStore, TriggerChoiceResolver, TriggerCondition,
    TriggerConditionRecord, TriggerCreateOptions, TriggerDefinitionFile, TriggerDocument,
    TriggerError, TriggerFileOutcome, TriggerFileRead, TriggerFindOutcome, TriggerFragment,
    TriggerGeneration, TriggerImport, TriggerMode, TriggerNames, TriggerOutputKind,
    TriggerOutputOptions, TriggerParent, TriggerRadioControl, TriggerRadioLayout,
    TriggerRadioUpdate, TriggerResetOutcome, TriggerRole, TriggerSearch, TriggerSearchProblem,
    TriggerState, TriggerStateUpdate, TriggerTarget, TriggerTargetUpdate, handle_trigger_radio,
    trigger_guid_for_find,
};

use modtool_features::triggers::{
    append_trigger_reset_xml, collect_trigger_assets, create_trigger_document, generate_triggers,
    import_trigger_file, read_trigger_state_file, render_trigger_reset_modop,
    trigger_asset_guids_in_document,
};

use crate::packaging::validate_export_modops;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Text lookup
// ---------------------------------------------------------------------------

/// Minimal `TEXTFORID(guid)` source accepted by the helpers.
///
/// Implemented for the GUI [`GameTexts`], the backend
/// [`GameTextDictionary`] and [`TriggerNames`]; callers may also implement it
/// for their own cached dictionary.
pub trait TriggerTextSource {
    /// `TEXTFORID($guid)`: translated text when known, otherwise the raw id
    /// (or `""` for `"0"`, matching the text sources).
    fn text_for_id(&self, guid: &str) -> String;
}

impl TriggerTextSource for GameTexts {
    fn text_for_id(&self, guid: &str) -> String {
        GameTexts::text_for_id(self, guid)
    }
}

impl TriggerTextSource for GameTextDictionary {
    fn text_for_id(&self, guid: &str) -> String {
        GameTextDictionary::text_for_id(self, guid)
    }
}

impl TriggerTextSource for TriggerNames {
    fn text_for_id(&self, guid: &str) -> String {
        TriggerNames::text_for_id(self, guid)
    }
}

/// Collect the `TriggerNames` entries needed by `OUTPUTTRIGGER*` comments:
/// the object asset, optional passive/chain GUIDs and all four target GUIDs
/// of the state. `texts.text_for_id` supplies each name.
pub fn trigger_names_for(
    asset: Guid,
    state: &TriggerState,
    output: &TriggerOutputOptions,
    texts: &dyn TriggerTextSource,
) -> TriggerNames {
    let mut names = TriggerNames::new();
    let mut add = |guid: Guid| {
        if guid.value() == 0 {
            return;
        }
        let raw = guid.to_string();
        let text = texts.text_for_id(&raw);
        if !text.is_empty() {
            names.insert(guid, text);
        }
    };
    add(asset);
    if let Some(passive) = output.passive_guid {
        add(passive);
    }
    if let Some(chain) = output.chain_guid {
        add(chain);
    }
    for target in [
        state.unhide_object,
        state.unlock_object,
        state.unhide_population,
        state.unlock_population,
    ] {
        if let Some(guid) = target.guid {
            add(guid);
        }
    }
    names
}

// ---------------------------------------------------------------------------
// Editor trigger sources / gates
// ---------------------------------------------------------------------------

/// The editor whose trigger state is exported, imported or searched.
///
/// Mirrors `CHECKTRIGGERRADIO`'s `$BTFINDTRIGGER` target selection
/// (52201–52209) and `MODCREATETRIGGER` callers (69556 Docklands, 70252
/// Research).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorTriggerSource {
    /// Product editor (`$IGUID`, caller-supplied trigger output path).
    Product,
    /// Farm / Farm+Extras editor (`$IGUID`).
    Farm,
    /// Factory / Factory+Extras editor (`$IGUID`).
    Factory,
    /// Item editor (`$IGUID`).
    Item,
    /// Vehicle / ship editor (`$IGUID`).
    Vehicle,
    /// Public building editor (`$IGUID`).
    Public,
    /// Docklands editor: fixed target `601470`, workspace
    /// `Docklands/DocklandsTrigger.xml`.
    Docklands,
    /// Research/GODLIKE editor: fixed target `118940`, workspace
    /// `Research/ResearchInstituteTrigger.xml`.
    Research,
}

impl EditorTriggerSource {
    /// `TriggerParent` used by `trigger_guid_for_find` (52201–52209).
    pub const fn trigger_parent(self) -> TriggerParent {
        match self {
            Self::Docklands => TriggerParent::Docklands,
            Self::Research => TriggerParent::Research,
            _ => TriggerParent::Generic,
        }
    }

    /// Fixed trigger asset GUID of the workspace editors (`None` for the six
    /// object editors, which use the object GUID).
    pub const fn fixed_trigger_asset_guid(self) -> Option<Guid> {
        match self {
            Self::Docklands => Some(DOCKLANDS_TRIGGER_ASSET_GUID),
            Self::Research => Some(RESEARCH_TRIGGER_ASSET_GUID),
            _ => None,
        }
    }

    /// Trigger asset GUID used for `OUTPUTTRIGGERS` / `create_mod_trigger`:
    /// fixed for Docklands/Research, `object_guid` otherwise.
    pub fn trigger_asset_guid(self, object_guid: Option<Guid>) -> Option<Guid> {
        match self.fixed_trigger_asset_guid() {
            Some(guid) => Some(guid),
            None => object_guid,
        }
    }

    /// `$BTFINDTRIGGER` target GUID (`trigger_guid_for_find`): fixed for
    /// Docklands/Research, `current_guid` otherwise.
    pub fn find_target_guid(self, current_guid: Option<Guid>) -> Option<Guid> {
        trigger_guid_for_find(self.trigger_parent(), current_guid)
    }

    /// Workspace-relative trigger file written by `MODCREATETRIGGER` for the
    /// two workspace editors (`Docklands` 69556, `Research` 70252); `None`
    /// for the object editors (their triggers live in the exported ModOps
    /// document; pass an explicit path).
    pub const fn default_relative_path(self) -> Option<&'static str> {
        match self {
            Self::Docklands => Some("Docklands/DocklandsTrigger.xml"),
            Self::Research => Some("Research/ResearchInstituteTrigger.xml"),
            _ => None,
        }
    }

    /// [`Self::default_relative_path`] joined below a caller-supplied
    /// writable `workspace_root` (never the shipped read-only tree).
    pub fn default_path(self, workspace_root: &Path) -> Option<PathBuf> {
        self.default_relative_path()
            .map(|relative| workspace_root.join(relative))
    }
}

/// `$GUID >= $G_BASEGUIDLOWEST` export gate used by the editors before
/// `OUTPUTTRIGGERS` (53490, 54073, 56041, 56378, 59426, 60733): retail
/// replacements (`GUID < base`) do not get new trigger assets.
pub const fn should_output_triggers(asset: Guid, base_guid: u32) -> bool {
    asset.value() >= base_guid
}

fn trigger_error(context: &str, error: TriggerError) -> String {
    format!("{context}: {error}")
}

// ---------------------------------------------------------------------------
// XML_OUTPUTTRIGGERRESET
// ---------------------------------------------------------------------------

/// How [`output_triggers`] / [`append_output_triggers`] /
/// [`apply_trigger_reset`] handle the `XML_OUTPUTTRIGGERRESET` register
/// trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResetTriggerMode {
    /// `$G_CREATE_RESET_TRIGGER = 0`: no reset trigger (default).
    #[default]
    None,
    /// Append a register trigger whose GUID is allocated from the registry
    /// (`GETFREEGUID()`, line 54687).
    Append,
    /// Append a register trigger with an explicit non-zero reset GUID; the
    /// GUID is registered in the registry so later allocations skip it.
    AppendWithGuid(Guid),
}

/// Result of [`apply_trigger_reset`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerResetReport {
    /// Complete document after the optional reset op.
    pub xml: String,
    /// GUID of the appended register trigger, if any.
    pub reset_guid: Option<Guid>,
    /// The appended `ActionRegisterTrigger` ModOp text, if any.
    pub reset_xml: Option<String>,
    /// `Template=Trigger` asset GUIDs present before the reset op (the
    /// `ActionRegisterTrigger/TriggerAsset` entries).
    pub registered_assets: Vec<Guid>,
    /// Anno 1800 lint findings of the final document.
    pub lint_findings: Vec<String>,
}

/// `XML_OUTPUTTRIGGERRESET($FILE)` (54668–54704) on an in-memory ModOps
/// document.
///
/// * [`ResetTriggerMode::None`] returns the document unchanged.
/// * [`ResetTriggerMode::Append`] behaves like the backend
///   `append_trigger_reset_xml`: no trigger assets → no allocation/no change;
///   otherwise a reset GUID is allocated from `registry` and the register
///   ModOp is appended before the root closing tag.
/// * [`ResetTriggerMode::AppendWithGuid`] renders the register ModOp with the
///   given GUID (rejecting `0`), registers it in `registry` and splices it
///   before `</ModOps>`.
///
/// The final XML is validated with `validate_export_modops`.
pub fn apply_trigger_reset(
    xml: &str,
    registry: &mut GuidRegistry,
    mode: ResetTriggerMode,
) -> Result<TriggerResetReport, String> {
    let base_findings = validate_export_modops(xml)
        .map_err(|error| format!("Trigger ModOps XML is invalid: {error}"))?;
    if mode == ResetTriggerMode::None {
        return Ok(TriggerResetReport {
            xml: xml.to_owned(),
            reset_guid: None,
            reset_xml: None,
            registered_assets: Vec::new(),
            lint_findings: base_findings,
        });
    }
    let document = Document::parse(xml)
        .map_err(|error| format!("Trigger ModOps XML could not be parsed: {error}"))?;
    let registered_assets = trigger_asset_guids_in_document(&document)
        .map_err(|error| trigger_error("Could not read trigger assets", error))?;
    if registered_assets.is_empty() {
        return Ok(TriggerResetReport {
            xml: xml.to_owned(),
            reset_guid: None,
            reset_xml: None,
            registered_assets,
            lint_findings: base_findings,
        });
    }
    let (reset_guid, updated) = match mode {
        ResetTriggerMode::None => unreachable!("handled above"),
        ResetTriggerMode::Append => match append_trigger_reset_xml(xml, registry)
            .map_err(|error| trigger_error("Could not append the reset trigger", error))?
        {
            TriggerResetOutcome::Appended { reset_guid, xml } => (reset_guid, xml),
            TriggerResetOutcome::NoTriggerAssets | TriggerResetOutcome::Disabled => {
                return Ok(TriggerResetReport {
                    xml: xml.to_owned(),
                    reset_guid: None,
                    reset_xml: None,
                    registered_assets: Vec::new(),
                    lint_findings: base_findings,
                });
            }
        },
        ResetTriggerMode::AppendWithGuid(reset_guid) => {
            if reset_guid.value() == 0 {
                return Err("Reset trigger GUID must be a non-zero GUID".to_owned());
            }
            registry.insert(reset_guid, "trigger reset (explicit)");
            let reset_xml = render_trigger_reset_modop(reset_guid, &registered_assets);
            let root = document
                .root_element()
                .ok_or_else(|| "Trigger ModOps XML has no root element".to_owned())?;
            let root_name = document.name(root).unwrap_or("ModOps");
            let close_tag = format!("</{root_name}>");
            let Some(close_pos) = xml.rfind(&close_tag) else {
                return Err(format!("Trigger ModOps XML has no closing {close_tag} tag"));
            };
            let mut updated = String::with_capacity(xml.len() + reset_xml.len() + 1);
            updated.push_str(&xml[..close_pos]);
            if !updated.ends_with('\n') {
                updated.push('\n');
            }
            updated.push_str(&reset_xml);
            updated.push_str(&xml[close_pos..]);
            (reset_guid, updated)
        }
    };
    let reset_xml = render_trigger_reset_modop(reset_guid, &registered_assets);
    let lint_findings = validate_export_modops(&updated)
        .map_err(|error| format!("Trigger ModOps XML with reset trigger is invalid: {error}"))?;
    Ok(TriggerResetReport {
        xml: updated,
        reset_guid: Some(reset_guid),
        reset_xml: Some(reset_xml),
        registered_assets,
        lint_findings,
    })
}

// ---------------------------------------------------------------------------
// OUTPUTTRIGGERS
// ---------------------------------------------------------------------------

/// Options of [`output_triggers`] / [`append_output_triggers`] /
/// [`trigger_output_xml`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutputTriggersOptions {
    /// Anchor GUID, passive GUID (`$G_PASSIVEGUID`) and chain GUID
    /// (`$CHAINGUID`).
    pub output: TriggerOutputOptions,
    /// Optional `XML_OUTPUTTRIGGERRESET` register trigger.
    pub reset: ResetTriggerMode,
}

impl OutputTriggersOptions {
    /// Options with the default anchor (`130248`) and no reset trigger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the reset trigger mode.
    pub fn with_reset(mut self, reset: ResetTriggerMode) -> Self {
        self.reset = reset;
        self
    }
}

/// Result of [`output_triggers`] / [`append_output_triggers`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerOutputReport {
    /// Final complete `<ModOps>…</ModOps>` document (base content + generated
    /// fragments + optional reset trigger).
    pub xml: String,
    /// Concatenated `OUTPUTTRIGGER*` fragments only (what the legacy code
    /// wrote with `FileWriteLine`).
    pub fragments_xml: String,
    /// Generated trigger details (GUIDs, roles, kinds, fallbacks, collector).
    pub generation: TriggerGeneration,
    /// Number of generated trigger assets (`$GGUIDCOLLECTOR` segments).
    pub trigger_count: usize,
    /// Allocated trigger GUIDs in emission order.
    pub trigger_guids: Vec<Guid>,
    /// `$GGUIDCOLLECTOR` segment, e.g. `"1400000000 (trigger unlock);"`.
    pub collector: String,
    /// Number of triggers that fell back to `OUTPUTTRIGGERTRUE` because their
    /// target GUID was missing/zero.
    pub fallbacks: usize,
    /// Reset register trigger GUID, when appended.
    pub reset_guid: Option<Guid>,
    /// Reset register ModOp text, when appended.
    pub reset_xml: Option<String>,
    /// Anno 1800 lint findings of the final document.
    pub lint_findings: Vec<String>,
}

fn generation_fragments(generation: &TriggerGeneration) -> String {
    let mut fragments = String::new();
    for trigger in &generation.triggers {
        fragments.push_str(&trigger.xml);
    }
    fragments
}

fn build_output_report(
    generation: TriggerGeneration,
    fragments_xml: String,
    reset: TriggerResetReport,
) -> TriggerOutputReport {
    let trigger_count = generation.triggers.len();
    let trigger_guids: Vec<Guid> = generation.guids().collect();
    let collector = generation.collector.clone();
    let fallbacks = generation.triggers.iter().filter(|t| t.fallback).count();
    TriggerOutputReport {
        xml: reset.xml,
        fragments_xml,
        generation,
        trigger_count,
        trigger_guids,
        collector,
        fallbacks,
        reset_guid: reset.reset_guid,
        reset_xml: reset.reset_xml,
        lint_findings: reset.lint_findings,
    }
}

/// `OUTPUTTRIGGERS` (54791–54812) as a complete new `<ModOps>` document.
///
/// Generates the unhide/unlock trigger pair (or the single always-true
/// trigger) for `asset` and `state`, wraps it as `<ModOps>…</ModOps>`, then
/// applies `options.reset` ([`ResetTriggerMode`]) and validates the result
/// with `validate_export_modops`.
pub fn output_triggers(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &OutputTriggersOptions,
    names: &TriggerNames,
) -> Result<TriggerOutputReport, String> {
    let generation = generate_triggers(registry, asset, state, &options.output, names)
        .map_err(|error| trigger_error("Could not generate triggers", error))?;
    let fragments_xml = generation_fragments(&generation);
    let xml = format!("<ModOps>\n{fragments_xml}</ModOps>\n");
    let reset = apply_trigger_reset(&xml, registry, options.reset)?;
    Ok(build_output_report(generation, fragments_xml, reset))
}

/// XML-only shorthand of [`output_triggers`].
pub fn trigger_output_xml(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &OutputTriggersOptions,
    names: &TriggerNames,
) -> Result<String, String> {
    Ok(output_triggers(registry, asset, state, options, names)?.xml)
}

/// Append the `OUTPUTTRIGGERS` fragments to an editor-built ModOps document
/// (the legacy code wrote them into the open `$OUTFILE` before `</ModOps>`),
/// optionally append the reset trigger and validate the final document.
///
/// `base_xml` must be a valid `<ModOps>` document (validated first); its
/// bytes are preserved and the fragments are inserted before the closing
/// `</ModOps>` tag.
pub fn append_output_triggers(
    base_xml: &str,
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &OutputTriggersOptions,
    names: &TriggerNames,
) -> Result<TriggerOutputReport, String> {
    validate_export_modops(base_xml)
        .map_err(|error| format!("Base ModOps XML is invalid: {error}"))?;
    let Some(close_pos) = base_xml.rfind("</ModOps>") else {
        return Err("Base ModOps XML has no closing </ModOps> tag".to_owned());
    };
    let generation = generate_triggers(registry, asset, state, &options.output, names)
        .map_err(|error| trigger_error("Could not generate triggers", error))?;
    let fragments_xml = generation_fragments(&generation);
    let mut xml = String::with_capacity(base_xml.len() + fragments_xml.len() + 1);
    xml.push_str(&base_xml[..close_pos]);
    if !xml.ends_with('\n') {
        xml.push('\n');
    }
    xml.push_str(&fragments_xml);
    xml.push_str(&base_xml[close_pos..]);
    let reset = apply_trigger_reset(&xml, registry, options.reset)?;
    Ok(build_output_report(generation, fragments_xml, reset))
}

// ---------------------------------------------------------------------------
// MODCREATETRIGGER
// ---------------------------------------------------------------------------

/// Options of [`create_mod_trigger`] / [`create_mod_trigger_document`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateModTriggerOptions {
    /// Per-fragment output options (anchor, passive/chain GUIDs).
    pub output: TriggerOutputOptions,
    /// Append the `XML_OUTPUTTRIGGERRESET` register trigger
    /// (`$G_CREATE_RESET_TRIGGER`, default off).
    pub create_reset_trigger: bool,
}

impl CreateModTriggerOptions {
    /// Enable/disable the reset register trigger.
    pub fn with_reset_trigger(mut self, create: bool) -> Self {
        self.create_reset_trigger = create;
        self
    }
}

/// A fully composed, validated `MODCREATETRIGGER` document (not yet written).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTriggerDocument {
    /// Complete `<ModOps>…</ModOps>` XML.
    pub xml: String,
    /// Generated trigger details.
    pub generation: TriggerGeneration,
    /// Number of generated triggers.
    pub trigger_count: usize,
    /// Generated trigger GUIDs in emission order (the reset trigger GUID, when
    /// enabled, is separate in [`Self::reset_guid`]).
    pub trigger_guids: Vec<Guid>,
    /// `$GGUIDCOLLECTOR` segment.
    pub collector: String,
    /// Number of fallback always-true triggers.
    pub fallbacks: usize,
    /// Appended reset register GUID, when enabled.
    pub reset_guid: Option<Guid>,
    /// Appended reset register ModOp text, when enabled.
    pub reset_xml: Option<String>,
    /// Anno 1800 lint findings.
    pub lint_findings: Vec<String>,
}

/// Result of [`create_mod_trigger`] / [`create_mod_trigger_for_editor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTriggerReport {
    /// Written document details.
    pub document: ModTriggerDocument,
    /// File that was written atomically.
    pub path: PathBuf,
    /// Bytes written (UTF-8 XML length).
    pub bytes_written: usize,
    /// Re-read of the written file through `read_trigger_state_file`.
    pub readback: TriggerFileRead,
}

/// Build and validate the `MODCREATETRIGGER` document in memory
/// (`create_trigger_document` + `validate_export_modops`).
pub fn create_mod_trigger_document(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &CreateModTriggerOptions,
    names: &TriggerNames,
) -> Result<ModTriggerDocument, String> {
    let backend_options = TriggerCreateOptions {
        output: options.output.clone(),
        create_reset_trigger: options.create_reset_trigger,
    };
    let document = create_trigger_document(registry, asset, state, &backend_options, names)
        .map_err(|error| trigger_error("Could not create the trigger document", error))?;
    let lint_findings = validate_export_modops(&document.xml)
        .map_err(|error| format!("Generated trigger ModOps XML is invalid: {error}"))?;
    let trigger_guids: Vec<Guid> = document.generation.guids().collect();
    let collector = document.generation.collector.clone();
    let trigger_count = document.generation.triggers.len();
    let fallbacks = document
        .generation
        .triggers
        .iter()
        .filter(|trigger| trigger.fallback)
        .count();
    let reset_xml = document
        .reset_guid
        .map(|reset_guid| render_trigger_reset_modop(reset_guid, &trigger_guids));
    Ok(ModTriggerDocument {
        xml: document.xml,
        generation: document.generation,
        trigger_count,
        trigger_guids,
        collector,
        fallbacks,
        reset_guid: document.reset_guid,
        reset_xml,
        lint_findings,
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    if path.is_dir() {
        return Err(format!("{} is a directory", path.display()));
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "trigger".to_owned());
    let pid = std::process::id();
    let mut temp = path.with_file_name(format!(".{file_name}.tmp-{pid}"));
    let mut attempt = 0u32;
    while temp.exists() {
        attempt += 1;
        temp = path.with_file_name(format!(".{file_name}.tmp-{pid}-{attempt}"));
    }
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(format!("Could not write {}: {error}", temp.display()));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("Could not replace {}: {error}", path.display()));
    }
    Ok(())
}

/// `MODCREATETRIGGER($OUTFILE, $GUID, $CHAINGUID)` (54782–54790): build the
/// trigger document, validate it with `validate_export_modops`, write it
/// atomically to `path` (caller-supplied writable path; parent directories
/// are created) and re-read it through `read_trigger_state_file`.
///
/// The legacy external `BEAUTIFYXML` step is not run; the backend fragments
/// are already newline-formatted UTF-8/LF.
pub fn create_mod_trigger(
    path: &Path,
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &CreateModTriggerOptions,
    names: &TriggerNames,
) -> Result<ModTriggerReport, String> {
    let document = create_mod_trigger_document(registry, asset, state, options, names)?;
    write_atomic(path, document.xml.as_bytes())?;
    let readback = read_trigger_state_file(path)
        .map_err(|error| trigger_error(&format!("Could not re-read {}", path.display()), error))?;
    let bytes_written = document.xml.len();
    Ok(ModTriggerReport {
        document,
        path: path.to_path_buf(),
        bytes_written,
        readback,
    })
}

/// [`create_mod_trigger`] for an editor source.
///
/// * `Docklands` / `Research`: fixed asset GUID (`601470` / `118940`) and the
///   source workspace path below `workspace_root` (`Docklands/DocklandsTrigger.xml`
///   / `Research/ResearchInstituteTrigger.xml`), unless `path_override` is
///   given.
/// * `Product` / `Farm` / `Factory` / `Item` / `Vehicle` / `Public`: requires
///   `object_guid` (the editor's `$GUID`) and an explicit `path_override`.
///
/// `workspace_root` must be a writable scratch workspace (never the shipped
/// read-only `ModTool_5.5/ModTool` tree).
#[allow(clippy::too_many_arguments)]
pub fn create_mod_trigger_for_editor(
    source: EditorTriggerSource,
    workspace_root: &Path,
    object_guid: Option<Guid>,
    path_override: Option<&Path>,
    registry: &mut GuidRegistry,
    state: &TriggerState,
    options: &CreateModTriggerOptions,
    names: &TriggerNames,
) -> Result<ModTriggerReport, String> {
    let asset = source
        .trigger_asset_guid(object_guid)
        .ok_or_else(|| format!("{source:?} trigger output requires the object GUID"))?;
    let path = match path_override {
        Some(path) => path.to_path_buf(),
        None => source.default_path(workspace_root).ok_or_else(|| {
            format!("{source:?} has no fixed trigger workspace path; pass an explicit output path")
        })?,
    };
    create_mod_trigger(&path, registry, asset, state, options, names)
}

// ---------------------------------------------------------------------------
// IMPORTTRIGGERS
// ---------------------------------------------------------------------------

/// Result of [`import_triggers`] / [`import_triggers_by_id`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportTriggerOutcome {
    /// Trigger definition file that was imported.
    pub file: PathBuf,
    /// Role (`Unlock` = legacy mode 0 sets both halves, `Unhide` = mode 1 sets
    /// only the unhide half).
    pub role: TriggerRole,
    /// Effective template of the first condition (`ConditionEvent`,
    /// `ConditionUnlocked`, `ConditionPlayerCounter`, `ConditionAlwaysTrue`).
    pub template: Option<String>,
    /// Radio mode applied to the state, when the condition is supported.
    pub mode: Option<TriggerMode>,
    /// `Standard/GUID` of the first trigger asset, when present.
    pub trigger_guid: Option<Guid>,
    /// `Standard/Name` of the first trigger asset, when present.
    pub trigger_name: Option<String>,
    /// All `Template=Trigger` asset GUIDs in the file.
    pub trigger_guids: Vec<Guid>,
    /// Asset GUIDs listed in `ActionUnlockAsset/UnlockAssets` and
    /// `UnhideAssets` (document order, deduplicated).
    pub asset_guids: Vec<Guid>,
    /// Partial state update (`import_trigger_file`); `None` for unsupported
    /// conditions.
    pub update: Option<TriggerStateUpdate>,
    /// `initial_state` with the imported update applied.
    pub state: TriggerState,
    /// Legacy four-field population info (`$TRIGGERINFO`), when applicable.
    pub info: Option<ImportedTriggerInfo>,
    /// Non-fatal diagnostics (unsupported condition, partial targets, …).
    pub warnings: Vec<String>,
}

fn trigger_asset_summary(path: &Path) -> (Vec<Guid>, Option<Guid>, Option<String>, Vec<Guid>) {
    let Ok(bytes) = fs::read(path) else {
        return (Vec::new(), None, None, Vec::new());
    };
    let Ok(document) = Document::parse_bytes(&bytes) else {
        return (Vec::new(), None, None, Vec::new());
    };
    let assets = collect_trigger_assets(&document);
    let trigger_guids: Vec<Guid> = assets.iter().filter_map(|asset| asset.guid).collect();
    let trigger_guid = trigger_guids.first().copied();
    let trigger_name = assets
        .iter()
        .find_map(|asset| asset.name.clone())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let mut asset_guids: Vec<Guid> = Vec::new();
    for asset in &assets {
        for action in &asset.actions {
            for guid in action
                .unlock_assets
                .iter()
                .chain(action.unhide_assets.iter())
            {
                if !asset_guids.contains(guid) {
                    asset_guids.push(*guid);
                }
            }
        }
    }
    (trigger_guids, trigger_guid, trigger_name, asset_guids)
}

/// `IMPORTTRIGGERS($GUID, $MODE)` (63483–63519) for an explicit definition
/// file: `import_trigger_file` (all four condition kinds, tolerant DOM) plus
/// the exported asset/trigger GUID lists and the applied state.
///
/// `initial_state` is the editor's current trigger state; the returned
/// [`ImportTriggerOutcome::state`] is the state with the import applied.
/// Malformed XML, missing files and non-numeric GUID/amount values are
/// returned as `Err(String)`; nothing panics.
pub fn import_triggers(
    path: &Path,
    role: TriggerRole,
    initial_state: &TriggerState,
) -> Result<ImportTriggerOutcome, String> {
    let import = import_trigger_file(path, role).map_err(|error| {
        trigger_error(
            &format!("Could not import trigger {}", path.display()),
            error,
        )
    })?;
    let read = read_trigger_state_file(path).map_err(|error| {
        trigger_error(&format!("Could not read trigger {}", path.display()), error)
    })?;
    let (trigger_guids, trigger_guid, trigger_name, asset_guids) = trigger_asset_summary(path);
    let mut state = *initial_state;
    import.apply_to(&mut state);
    let update = import.update;
    let mode = update.as_ref().and_then(|update| update.mode);
    let mut warnings = Vec::new();
    if update.is_none() {
        warnings.push(format!(
            "trigger template {:?} is not supported; the editor state was left unchanged",
            import.template
        ));
    }
    Ok(ImportTriggerOutcome {
        file: path.to_path_buf(),
        role,
        template: import.template,
        mode,
        trigger_guid: import.trigger_guid.or(trigger_guid),
        trigger_name,
        trigger_guids: if read.trigger_guids.is_empty() {
            trigger_guids
        } else {
            read.trigger_guids
        },
        asset_guids,
        update,
        state,
        info: import.info,
        warnings,
    })
}

/// `IMPORTTRIGGERS($GUID, $MODE)` by numeric trigger ID (`FILENAMEWILD`),
/// resolving the file through
/// `TriggerCacheStore::find_trigger_definition_file` (searches
/// `EditorFiles/Trigger/<ID>*`, `_tAll`, `_MOD` preference). Returns
/// `Ok(None)` when no file matches.
pub fn import_triggers_by_id(
    editor_files: &Path,
    trigger_id: &str,
    role: TriggerRole,
    initial_state: &TriggerState,
) -> Result<Option<ImportTriggerOutcome>, String> {
    let store = TriggerCacheStore::new(editor_files);
    let Some(path) = store
        .find_trigger_definition_file(trigger_id)
        .map_err(|error| trigger_error("Could not resolve the trigger definition file", error))?
    else {
        return Ok(None);
    };
    import_triggers(&path, role, initial_state).map(Some)
}

// ---------------------------------------------------------------------------
// FINDTRIGGERS
// ---------------------------------------------------------------------------

/// Where a [`TriggerMatch`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TriggerMatchSource {
    /// Restored `EditorFiles/_tTriggers/<guid>.xml` cache (`FINDTRIGGERS`
    /// cache branch, 63336–63392).
    Cache,
    /// Trigger definition file found by the `EditorFiles/Trigger` scan
    /// (63396–63443).
    TriggerDefinition,
}

/// One trigger candidate for a target GUID (`$BTFINDTRIGGER` / chooser /
/// `$BTIMPORTTRIGGER` list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerMatch {
    /// Trigger asset GUID for definition matches (first `Template=Trigger`
    /// `Standard/GUID`, else the numeric file ID); for [`TriggerMatchSource::Cache`]
    /// this is the requested target GUID (cache key).
    pub guid: Guid,
    /// Numeric `IDFROMFILENAME` of the definition file, when numeric.
    pub trigger_id: Option<Guid>,
    /// Display name: `Standard/Name`, else `TEXTFORID(guid)` when the text
    /// source translates it, else the file stem / cache key.
    pub name: String,
    /// Definition or cache file.
    pub path: PathBuf,
    /// Cache restore vs definition scan.
    pub source: TriggerMatchSource,
    /// Definition unlocks (or caches an unlock state for) the target.
    pub unlock: bool,
    /// Definition unhides (or caches an unhide state for) the target.
    pub unhide: bool,
}

/// Result of [`resolve_triggers`] (full `FINDTRIGGERS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerFindReport {
    /// Backend outcome (`Cached` / `Resolved` / `AlwaysTrue` /
    /// `NoTriggerDefinitions`).
    pub outcome: TriggerFindOutcome,
    /// Resulting trigger state, when the outcome has one.
    pub state: Option<TriggerState>,
    /// Candidate matches (cache row or merged definition matches from the
    /// scan).
    pub matches: Vec<TriggerMatch>,
    /// Diagnostics: cache warnings or skipped definition files.
    pub warnings: Vec<String>,
    /// Cache file written/restored, when any.
    pub cache_path: Option<PathBuf>,
}

/// Load the legacy `EditorFiles` asset-pool cache (`_lAssets` / `_lAssets_Items`
/// `xml.list` + `_tAll`) for `FINDINASSETPOOL` (63131–63159).
pub fn load_asset_pools(
    editor_files: &Path,
    scope: AssetPoolScope,
) -> Result<AssetPoolIndex, String> {
    AssetPoolIndex::from_legacy_cache(editor_files, scope)
        .map_err(|error| trigger_error("Could not load the asset pool cache", error))
}

fn text_name(texts: &dyn TriggerTextSource, guid: Guid) -> Option<String> {
    if guid.value() == 0 {
        return None;
    }
    let raw = guid.to_string();
    let text = texts.text_for_id(&raw);
    if text.is_empty() || text == raw {
        None
    } else {
        Some(text)
    }
}

fn definition_match(def: &TriggerDefinitionFile, texts: &dyn TriggerTextSource) -> TriggerMatch {
    let guid = def
        .trigger_guid
        .or(def.trigger_id)
        .unwrap_or_else(|| Guid::new(0));
    let file_stem = def
        .path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let name = def
        .name
        .clone()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .or_else(|| text_name(texts, guid))
        .unwrap_or_else(|| {
            if file_stem.is_empty() {
                guid.to_string()
            } else {
                file_stem
            }
        });
    TriggerMatch {
        guid,
        trigger_id: def.trigger_id,
        name,
        path: def.path.clone(),
        source: TriggerMatchSource::TriggerDefinition,
        unlock: false,
        unhide: false,
    }
}

fn matches_from_search(search: &TriggerSearch, texts: &dyn TriggerTextSource) -> Vec<TriggerMatch> {
    let mut matches: Vec<TriggerMatch> = Vec::new();
    let mut merge = |def: &TriggerDefinitionFile, unlock: bool, unhide: bool| {
        if let Some(existing) = matches.iter_mut().find(|item| item.path == def.path) {
            existing.unlock |= unlock;
            existing.unhide |= unhide;
            return;
        }
        let mut item = definition_match(def, texts);
        item.unlock = unlock;
        item.unhide = unhide;
        matches.push(item);
    };
    for def in &search.unlock {
        merge(def, true, false);
    }
    for def in &search.unhide {
        merge(def, false, true);
    }
    matches
}

fn cache_match(
    store: &TriggerCacheStore,
    target: Guid,
    state: &TriggerState,
    texts: &dyn TriggerTextSource,
) -> TriggerMatch {
    let name = text_name(texts, target).unwrap_or_else(|| target.to_string());
    let unlock = state.mode == TriggerMode::AlwaysTrue
        || state.unlock_object.guid.is_some()
        || state.unlock_population.guid.is_some();
    let unhide = state.mode == TriggerMode::AlwaysTrue
        || state.unhide_object.guid.is_some()
        || state.unhide_population.guid.is_some();
    TriggerMatch {
        guid: target,
        trigger_id: None,
        name,
        path: store.cache_path(target),
        source: TriggerMatchSource::Cache,
        unlock,
        unhide,
    }
}

/// `FINDTRIGGERS` candidate list (63313–63482): if a trigger cache exists for
/// `target` it is restored and returned as one [`TriggerMatchSource::Cache`]
/// match; otherwise `EditorFiles/Trigger/*.xml` is scanned through
/// `search_trigger_definitions` and the unlock/unhide candidates are merged by
/// file. `texts` supplies `TEXTFORID` display names for definitions without a
/// `Standard/Name`.
pub fn find_triggers(
    store: &TriggerCacheStore,
    pools: &AssetPoolIndex,
    target: Guid,
    texts: &dyn TriggerTextSource,
) -> Result<Vec<TriggerMatch>, String> {
    let cache_path = store.cache_path(target);
    if cache_path.is_file()
        && let Some(restored) = store
            .load_state(target)
            .map_err(|error| trigger_error("Could not restore the trigger cache", error))?
    {
        return Ok(vec![cache_match(store, target, &restored.state, texts)]);
    }
    let search = store
        .search_trigger_definitions(pools, target)
        .map_err(|error| trigger_error("Could not scan the trigger definitions", error))?;
    Ok(matches_from_search(&search, texts))
}

/// Full `FINDTRIGGERS($GUID, $FORCE)` workflow (63313–63482): force-delete
/// the cache when `force` is set, restore an existing cache, or scan
/// `EditorFiles/Trigger` (with asset pools), let `chooser` pick unlock/unhide
/// candidates, import them into `initial_state`, save the state cache
/// (`SAVETRIGGERS($GUID, 1)`) and return the outcome, resulting state and
/// candidate matches. Nothing matched → `AlwaysTrue`, like
/// `HANDLETRIGGERRADIO($CTRIGGERTRUE)`.
pub fn resolve_triggers(
    store: &TriggerCacheStore,
    pools: &AssetPoolIndex,
    target: Guid,
    force: bool,
    initial_state: &TriggerState,
    chooser: &mut dyn TriggerChoiceResolver,
    texts: &dyn TriggerTextSource,
) -> Result<TriggerFindReport, String> {
    let outcome = store
        .find_triggers(pools, target, force, initial_state, chooser)
        .map_err(|error| trigger_error("Could not find triggers", error))?;
    let state = outcome.state().copied();
    let cache_path = outcome.cache_path().map(Path::to_path_buf);
    let (matches, warnings) = match &outcome {
        TriggerFindOutcome::Cached { state, warnings } => (
            vec![cache_match(store, target, state, texts)],
            warnings.clone(),
        ),
        TriggerFindOutcome::NoTriggerDefinitions => (Vec::new(), Vec::new()),
        TriggerFindOutcome::Resolved { search, .. }
        | TriggerFindOutcome::AlwaysTrue { search, .. } => (
            matches_from_search(search, texts),
            search
                .skipped
                .iter()
                .map(|problem| format!("{}: {}", problem.path.display(), problem.message))
                .collect(),
        ),
    };
    Ok(TriggerFindReport {
        outcome,
        state,
        matches,
        warnings,
        cache_path,
    })
}

// ---------------------------------------------------------------------------
// UI sync helpers (HANDLETRIGGERRADIO / target controls)
// ---------------------------------------------------------------------------

/// One of the four trigger target rows in the editors' trigger panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TriggerTargetKind {
    /// `$BTTRIGGERUNHIDEPOPULATION` / `$ITRIGGERUNHIDEPOPULATION` /
    /// `$ITRIGGERUNHIDEPOPULATIONGUID`.
    UnhidePopulation,
    /// `$BTTRIGGERUNLOCKPOPULATION` / `$ITRIGGERUNLOCKPOPULATION` /
    /// `$ITRIGGERUNLOCKPOPULATIONGUID`.
    UnlockPopulation,
    /// `$BTTRIGGERUNHIDEOBJECT` / `$ITRIGGERUNHIDEOBJECT` /
    /// `$ITRIGGERUNHIDEOBJECTGUID`.
    UnhideObject,
    /// `$BTTRIGGERUNLOCKOBJECT` / `$ITRIGGERUNLOCKOBJECT` /
    /// `$ITRIGGERUNLOCKOBJECTGUID`.
    UnlockObject,
}

/// AutoIt control variable names of one trigger target row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerTargetVars {
    /// Text/button control showing `TEXTFORID(target GUID)`.
    pub button: &'static str,
    /// Amount input (`EventCount` / `CounterAmount`).
    pub amount: &'static str,
    /// Hidden GUID input.
    pub guid: &'static str,
}

/// Variable names of one trigger target row (the names shared by the F33,
/// F24, F36/F37, F32, F31, F51 and F52 trigger panels).
pub const fn trigger_target_vars(kind: TriggerTargetKind) -> TriggerTargetVars {
    match kind {
        TriggerTargetKind::UnhidePopulation => TriggerTargetVars {
            button: "$BTTRIGGERUNHIDEPOPULATION",
            amount: "$ITRIGGERUNHIDEPOPULATION",
            guid: "$ITRIGGERUNHIDEPOPULATIONGUID",
        },
        TriggerTargetKind::UnlockPopulation => TriggerTargetVars {
            button: "$BTTRIGGERUNLOCKPOPULATION",
            amount: "$ITRIGGERUNLOCKPOPULATION",
            guid: "$ITRIGGERUNLOCKPOPULATIONGUID",
        },
        TriggerTargetKind::UnhideObject => TriggerTargetVars {
            button: "$BTTRIGGERUNHIDEOBJECT",
            amount: "$ITRIGGERUNHIDEOBJECT",
            guid: "$ITRIGGERUNHIDEOBJECTGUID",
        },
        TriggerTargetKind::UnlockObject => TriggerTargetVars {
            button: "$BTTRIGGERUNLOCKOBJECT",
            amount: "$ITRIGGERUNLOCKOBJECT",
            guid: "$ITRIGGERUNLOCKOBJECTGUID",
        },
    }
}

/// Control values of one trigger target row (`GUICtrlSetData` texts).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriggerTargetControls {
    /// Button text: `TEXTFORID(target GUID)` or `""` when no GUID is set.
    pub button_text: String,
    /// Amount input text (`""` when no amount is set).
    pub amount: String,
    /// Hidden GUID input text (`""` when no GUID is set).
    pub guid: String,
}

/// Build the three control texts for a [`TriggerTarget`].
pub fn trigger_target_controls(
    target: TriggerTarget,
    texts: &dyn TriggerTextSource,
) -> TriggerTargetControls {
    let guid = target.guid.map(|guid| guid.to_string()).unwrap_or_default();
    let button_text = if guid.is_empty() {
        String::new()
    } else {
        texts.text_for_id(&guid)
    };
    let amount = target
        .amount
        .map(|amount| amount.to_string())
        .unwrap_or_default();
    TriggerTargetControls {
        button_text,
        amount,
        guid,
    }
}

/// Radio control variable of a trigger mode (`$CTRIGGERTRUE` /
/// `$CTRIGGERPOPULATION` / `$CTRIGGEROBJECT` / `$CTRIGGERUNLOCK`).
pub const fn trigger_radio_var(mode: TriggerMode) -> &'static str {
    match mode {
        TriggerMode::AlwaysTrue => "$CTRIGGERTRUE",
        TriggerMode::Population => "$CTRIGGERPOPULATION",
        TriggerMode::Objects => "$CTRIGGEROBJECT",
        TriggerMode::Unlock => "$CTRIGGERUNLOCK",
    }
}

/// AutoIt control variable of a [`TriggerRadioControl`] layout row.
pub const fn trigger_control_var(control: TriggerRadioControl) -> &'static str {
    match control {
        TriggerRadioControl::Label1 => "$LBLTRIG1",
        TriggerRadioControl::Label2 => "$LBLTRIG2",
        TriggerRadioControl::UnhideObjectButton => "$BTTRIGGERUNHIDEOBJECT",
        TriggerRadioControl::UnlockObjectButton => "$BTTRIGGERUNLOCKOBJECT",
        TriggerRadioControl::UnhideObjectAmount => "$ITRIGGERUNHIDEOBJECT",
        TriggerRadioControl::UnlockObjectAmount => "$ITRIGGERUNLOCKOBJECT",
        TriggerRadioControl::UnhidePopulationButton => "$BTTRIGGERUNHIDEPOPULATION",
        TriggerRadioControl::UnlockPopulationButton => "$BTTRIGGERUNLOCKPOPULATION",
        TriggerRadioControl::UnhidePopulationAmount => "$ITRIGGERUNHIDEPOPULATION",
        TriggerRadioControl::UnlockPopulationAmount => "$ITRIGGERUNLOCKPOPULATION",
    }
}

/// Complete snapshot for synchronising an editor trigger panel from a
/// [`TriggerState`]: checked radio, `HANDLETRIGGERRADIO` layout and the
/// button/amount/GUID texts of all four target rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerUiSnapshot {
    /// Mode to select (radio variable [`Self::checked_radio`]).
    pub mode: TriggerMode,
    /// Variable of the checked radio (`trigger_radio_var(mode)`).
    pub checked_radio: &'static str,
    /// `HANDLETRIGGERRADIO` enabled/visible updates + variable names via
    /// [`trigger_control_var`].
    pub layout: TriggerRadioLayout,
    /// Population unhide row.
    pub unhide_population: TriggerTargetControls,
    /// Population unlock row.
    pub unlock_population: TriggerTargetControls,
    /// Object unhide row.
    pub unhide_object: TriggerTargetControls,
    /// Object unlock row.
    pub unlock_object: TriggerTargetControls,
}

/// Build the complete trigger-panel control snapshot for `state`.
pub fn trigger_ui_snapshot(
    state: &TriggerState,
    texts: &dyn TriggerTextSource,
) -> TriggerUiSnapshot {
    TriggerUiSnapshot {
        mode: state.mode,
        checked_radio: trigger_radio_var(state.mode),
        layout: handle_trigger_radio(state.mode),
        unhide_population: trigger_target_controls(state.unhide_population, texts),
        unlock_population: trigger_target_controls(state.unlock_population, texts),
        unhide_object: trigger_target_controls(state.unhide_object, texts),
        unlock_object: trigger_target_controls(state.unlock_object, texts),
    }
}
