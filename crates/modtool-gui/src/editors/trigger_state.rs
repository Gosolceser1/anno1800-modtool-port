//! The trigger of the object in an editor, as the trigger panel shows it, and
//! its cache `EditorFiles/_tTriggers` (`FINDTRIGGERS` 63313).

use std::path::Path;

use crate::data::texts::GameTexts;

pub const TRIGGER_TYPE_POPULATION: &str = "1";

pub const TRIGGER_TYPE_OBJECTS: &str = "2";

pub const TRIGGER_TYPE_UNLOCK: &str = "3";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TriggerTarget {
    pub label: String,
    pub amount: String,
    pub guid: String,
}

/// Radio mode of CREATETRIGGERGUI (66624-66746) / HANDLETRIGGERRADIO (57322-57387).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TriggerMode {
    #[default]
    Always,
    Population,
    Objects,
    Unlock,
    /// No radio button is checked, see `triggers::TriggerMode::Unset`.
    Unset,
}

/// Trigger mode for the four radio buttons (`HANDLETRIGGERRADIO`, 57322-57387).
impl TriggerMode {
    pub const ALL: [TriggerMode; 4] = [
        TriggerMode::Always,
        TriggerMode::Population,
        TriggerMode::Objects,
        TriggerMode::Unlock,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TriggerState {
    pub mode: TriggerMode,
    pub unhide_population: TriggerTarget,
    pub unlock_population: TriggerTarget,
    pub unhide_object: TriggerTarget,
    pub unlock_object: TriggerTarget,
    pub bind: bool,
}

/// Read the original trigger cache for `guid` (written by SAVETRIGGERS). The
/// file is 12 lines: unhide-population (mode, ?, amount, population GUID),
/// unlock-population (mode, ?, amount, GUID), unhide-object (amount, GUID),
/// unlock-object (amount, GUID). Missing cache => "Always active".
pub fn load_trigger_state(
    editor_files: Option<&Path>,
    guid: &str,
    texts: &GameTexts,
) -> TriggerState {
    let Some(editor_files) = editor_files else {
        return TriggerState::default();
    };
    let path = editor_files.join("_tTriggers").join(format!("{guid}.xml"));
    let Ok(contents) = modtool_core::autoit::read_text(&path) else {
        return TriggerState::default();
    };
    let lines: Vec<&str> = contents.lines().collect();
    let line = |index: usize| -> String {
        lines
            .get(index)
            .map(|value| value.trim().to_owned())
            .unwrap_or_default()
    };
    let pop_target = |mode: String, amount: String, pop_guid: String| -> TriggerTarget {
        let valid = !pop_guid.is_empty() && !amount.is_empty() && mode == TRIGGER_TYPE_POPULATION;
        TriggerTarget {
            label: if valid {
                texts.text_for_id(&pop_guid)
            } else {
                String::new()
            },
            amount: if valid { amount } else { String::new() },
            guid: if valid { pop_guid } else { String::new() },
        }
    };
    let object_target = |mode: String, amount: String, object_guid: String| -> TriggerTarget {
        let valid = !object_guid.is_empty()
            && !amount.is_empty()
            && (mode == TRIGGER_TYPE_OBJECTS || mode == TRIGGER_TYPE_UNLOCK);
        TriggerTarget {
            label: if valid {
                texts.text_for_id(&object_guid)
            } else {
                String::new()
            },
            amount: if valid { amount } else { String::new() },
            guid: if valid { object_guid } else { String::new() },
        }
    };
    let unhide_population = pop_target(line(0), line(2), line(3));
    let unlock_population = pop_target(line(4), line(6), line(7));
    let unhide_object = object_target(line(4), line(8), line(9));
    let unlock_object = object_target(line(4), line(10), line(11));

    let unlock_mode = line(4);
    let mut mode = TriggerMode::Always;
    let mut resolved_unlock_population = unlock_population.clone();
    let mut resolved_unhide_population = unhide_population.clone();
    let mut resolved_unlock_object = unlock_object.clone();
    let mut resolved_unhide_object = unhide_object.clone();

    if !unlock_population.guid.is_empty() && !unlock_population.amount.is_empty() {
        mode = TriggerMode::Population;
    } else if !unlock_object.guid.is_empty() && !unlock_object.amount.is_empty() {
        mode = if unlock_mode == TRIGGER_TYPE_OBJECTS {
            TriggerMode::Objects
        } else {
            TriggerMode::Unlock
        };
    }
    // FINDTRIGGERS fallbacks (63378-63410): propagate the unlock target to
    // unhide when no separate unhide trigger exists.
    if resolved_unhide_population.guid.is_empty() && !unlock_population.guid.is_empty() {
        resolved_unhide_population = unlock_population.clone();
    }
    if resolved_unhide_object.guid.is_empty() && !unlock_object.guid.is_empty() {
        resolved_unhide_object = unlock_object.clone();
    }
    let _ = &mut resolved_unlock_population;
    let _ = &mut resolved_unlock_object;
    if mode == TriggerMode::Always {
        resolved_unhide_population = TriggerTarget::default();
        resolved_unlock_population = TriggerTarget::default();
        resolved_unhide_object = TriggerTarget::default();
        resolved_unlock_object = TriggerTarget::default();
    }
    TriggerState {
        mode,
        unhide_population: resolved_unhide_population,
        unlock_population: resolved_unlock_population,
        unhide_object: resolved_unhide_object,
        unlock_object: resolved_unlock_object,
        bind: false,
    }
}
