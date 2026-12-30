//! Triggers in the ModOps document of a mod: `OUTPUTTRIGGERS` (54791) and
//! `XML_OUTPUTTRIGGERRESET` (54668). The triggers themselves come from
//! `modtool_features::triggers`.

use std::path::Path;

pub use modtool_features::triggers::{
    AssetPoolIndex, AssetPoolScope, TriggerCacheStore, TriggerMode, TriggerState, TriggerTarget,
};
use modtool_features::triggers::{
    TriggerError, TriggerNames, TriggerOutputOptions, TriggerResetOutcome,
    append_trigger_reset_xml, generate_triggers,
};
use modtool_mods::{Guid, GuidRegistry};

use crate::data::packaging::validate_export_modops;
use crate::data::texts::GameTexts;

fn failed(what: &str) -> impl Fn(TriggerError) -> String {
    move |error| format!("{what}: {error}")
}

/// A document with its new triggers.
pub(crate) struct TriggerOutput {
    pub xml: String,
    /// `$GGUIDCOLLECTOR`, like `1400000000 (trigger unlock);`
    pub collector: String,
    pub notes: Vec<String>,
}

/// The names in the comments of the triggers.
fn names(
    asset: Guid,
    state: &TriggerState,
    chain: Option<Guid>,
    texts: &GameTexts,
) -> TriggerNames {
    let targets = [
        state.unhide_object,
        state.unlock_object,
        state.unhide_population,
        state.unlock_population,
    ];
    let guids = targets.into_iter().map(|target| target.guid);
    let mut names = TriggerNames::new();
    for guid in guids.chain([Some(asset), chain]).flatten() {
        let text = texts.text_for_id(&guid.to_string());
        if guid.value() > 0 && !text.is_empty() {
            names.insert(guid, text);
        }
    }
    names
}

/// `OUTPUTTRIGGERS`: write the triggers before `</ModOps>`. `chain` is
/// `$CHAINGUID`, unlocked together with the object.
pub(crate) fn append_output_triggers(
    base_xml: &str,
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    chain: Option<Guid>,
    texts: &GameTexts,
) -> Result<TriggerOutput, String> {
    let (start, end) = base_xml
        .rfind("</ModOps>")
        .map(|end| base_xml.split_at(end))
        .ok_or("the document has no </ModOps>")?;
    let options = TriggerOutputOptions {
        chain_guid: chain,
        ..TriggerOutputOptions::default()
    };
    let names = names(asset, state, chain, texts);
    let generated = generate_triggers(registry, asset, state, &options, &names)
        .map_err(failed("Could not generate triggers"))?;
    let mut xml = start.to_owned();
    if !xml.ends_with('\n') {
        xml.push('\n');
    }
    xml.extend(
        generated
            .triggers
            .iter()
            .map(|trigger| trigger.xml.as_str()),
    );
    xml.push_str(end);
    let notes = validate_export_modops(&xml)?;
    Ok(TriggerOutput {
        xml,
        collector: generated.collector,
        notes,
    })
}

/// `XML_OUTPUTTRIGGERRESET`: one more trigger that registers the others again.
/// A document without triggers stays as it is.
pub(crate) fn append_reset(xml: String, registry: &mut GuidRegistry) -> Result<String, String> {
    let outcome = append_trigger_reset_xml(&xml, registry)
        .map_err(failed("Could not append the reset trigger"))?;
    match outcome {
        TriggerResetOutcome::Appended { xml, .. } => {
            validate_export_modops(&xml)?;
            Ok(xml)
        }
        TriggerResetOutcome::NoTriggerAssets | TriggerResetOutcome::Disabled => Ok(xml),
    }
}

/// The lists of `FINDINASSETPOOL` (63131).
pub(crate) fn load_asset_pools(
    editor_files: &Path,
    scope: AssetPoolScope,
    progress: &mut dyn FnMut(usize, &str),
) -> Result<AssetPoolIndex, String> {
    AssetPoolIndex::from_legacy_cache_with(editor_files, scope, progress)
        .map_err(failed("Could not load the asset pool cache"))
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triggers_and_the_reset_are_added_to_the_document() {
        let texts = GameTexts::default();
        texts.insert("1500000000", "My Mill");
        texts.insert("1010195", "Potatoes");
        let state = TriggerState {
            mode: TriggerMode::Objects,
            unlock_object: TriggerTarget {
                guid: Some(Guid::new(1_010_195)),
                amount: Some(5),
            },
            ..TriggerState::default()
        };
        let mut registry = GuidRegistry::new();
        let asset = Guid::new(1_500_000_000);
        let base = "<ModOps>\n<!-- kept --></ModOps>";
        let mut append =
            |xml: &str| append_output_triggers(xml, &mut registry, asset, &state, None, &texts);
        assert!(append("<ModOps/>").is_err());
        let output = append(base).expect("triggers");
        assert!(output.xml.starts_with("<ModOps>\n<!-- kept -->\n"));
        for part in ["Potatoes", "My Mill", "<Template>Trigger</Template>"] {
            assert!(output.xml.contains(part), "{part}: {}", output.xml);
        }
        assert!(output.collector.contains("(trigger unhide);"));
        assert!(output.collector.ends_with("(trigger unlock);"));

        let count = |xml: &str| xml.matches("<Template>Trigger</Template>").count();
        let reset = append_reset(output.xml.clone(), &mut registry).expect("reset");
        assert!(count(&reset) > count(&output.xml), "{reset}");
        assert_eq!(
            append_reset(base.to_owned(), &mut registry).as_deref(),
            Ok(base)
        );
    }
}
