//! What the trigger buttons show, the participants, and the `ModToolTrigger` line.

use super::*;

/// One control of the trigger group (`HANDLETRIGGERRADIO`, lines 57322–57387).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerRadioControl {
    /// `$LBLTRIG1`.
    Label1,
    /// `$LBLTRIG2`.
    Label2,
    /// `$BTTRIGGERUNHIDEOBJECT`.
    UnhideObjectButton,
    /// `$BTTRIGGERUNLOCKOBJECT`.
    UnlockObjectButton,
    /// `$ITRIGGERUNHIDEOBJECT`.
    UnhideObjectAmount,
    /// `$ITRIGGERUNLOCKOBJECT`.
    UnlockObjectAmount,
    /// `$BTTRIGGERUNHIDEPOPULATION`.
    UnhidePopulationButton,
    /// `$BTTRIGGERUNLOCKPOPULATION`.
    UnlockPopulationButton,
    /// `$ITRIGGERUNHIDEPOPULATION`.
    UnhidePopulationAmount,
    /// `$ITRIGGERUNLOCKPOPULATION`.
    UnlockPopulationAmount,
}

/// One `GUICtrlSetState` effect of `HANDLETRIGGERRADIO`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerRadioUpdate {
    /// Control affected.
    pub control: TriggerRadioControl,
    /// `Some(true)` = enable, `Some(false)` = disable, `None` = untouched.
    pub enabled: Option<bool>,
    /// `Some(true)` = show, `Some(false)` = hide, `None` = untouched.
    pub visible: Option<bool>,
}

/// Pure description of `HANDLETRIGGERRADIO`: which radio becomes checked and
/// the exact enabled/visible control updates. Controls that are not listed
/// keep their previous state, matching the AutoIt `Select` branches (for
/// example `AlwaysTrue` only disables controls and never changes visibility).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerRadioLayout {
    /// Radio that becomes checked.
    pub checked: TriggerMode,
    /// Control updates in a deterministic order.
    pub updates: Vec<TriggerRadioUpdate>,
}

impl TriggerRadioLayout {
    /// Final `(enabled, visible)` for a control, applying the updates in order
    /// on top of an initially all-enabled, all-visible group.
    pub fn state_of(&self, control: TriggerRadioControl) -> (bool, bool) {
        let mut enabled = true;
        let mut visible = true;
        for update in self
            .updates
            .iter()
            .filter(|update| update.control == control)
        {
            if let Some(value) = update.enabled {
                enabled = value;
            }
            if let Some(value) = update.visible {
                visible = value;
            }
        }
        (enabled, visible)
    }
}

pub(super) fn radio_update(
    control: TriggerRadioControl,
    enabled: Option<bool>,
    visible: Option<bool>,
) -> TriggerRadioUpdate {
    TriggerRadioUpdate {
        control,
        enabled,
        visible,
    }
}

/// `HANDLETRIGGERRADIO` (lines 57322–57387): compute the radio and
/// button/input state for a mode.
///
/// Applying the returned updates to Win32 controls is the native GUI's job.
///
/// * `AlwaysTrue` disables every label, button and amount input; visibility is
///   left unchanged.
/// * `Objects` enables/shows the object controls and hides population controls.
/// * `Population` enables/shows population controls and hides object controls.
/// * `Unlock` enables the object controls, shows the object buttons, hides the
///   object amount inputs and hides all population controls.
pub fn handle_trigger_radio(mode: TriggerMode) -> TriggerRadioLayout {
    use TriggerRadioControl::{
        Label1, Label2, UnhideObjectAmount, UnhideObjectButton, UnhidePopulationAmount,
        UnhidePopulationButton, UnlockObjectAmount, UnlockObjectButton, UnlockPopulationAmount,
        UnlockPopulationButton,
    };
    let updates = match mode {
        TriggerMode::AlwaysTrue | TriggerMode::Unset => vec![
            radio_update(Label1, Some(false), None),
            radio_update(Label2, Some(false), None),
            radio_update(UnhideObjectButton, Some(false), None),
            radio_update(UnlockObjectButton, Some(false), None),
            radio_update(UnhideObjectAmount, Some(false), None),
            radio_update(UnlockObjectAmount, Some(false), None),
            radio_update(UnhidePopulationAmount, Some(false), None),
            radio_update(UnlockPopulationAmount, Some(false), None),
            radio_update(UnhidePopulationButton, Some(false), None),
            radio_update(UnlockPopulationButton, Some(false), None),
        ],
        TriggerMode::Objects => vec![
            radio_update(Label1, Some(true), None),
            radio_update(Label2, Some(true), None),
            radio_update(UnhideObjectButton, Some(true), Some(true)),
            radio_update(UnlockObjectButton, Some(true), Some(true)),
            radio_update(UnhideObjectAmount, Some(true), Some(true)),
            radio_update(UnlockObjectAmount, Some(true), Some(true)),
            radio_update(UnhidePopulationAmount, None, Some(false)),
            radio_update(UnlockPopulationAmount, None, Some(false)),
            radio_update(UnhidePopulationButton, None, Some(false)),
            radio_update(UnlockPopulationButton, None, Some(false)),
        ],
        TriggerMode::Population => vec![
            radio_update(Label1, Some(true), None),
            radio_update(Label2, Some(true), None),
            radio_update(UnhideObjectButton, None, Some(false)),
            radio_update(UnlockObjectButton, None, Some(false)),
            radio_update(UnhideObjectAmount, None, Some(false)),
            radio_update(UnlockObjectAmount, None, Some(false)),
            radio_update(UnhidePopulationButton, Some(true), Some(true)),
            radio_update(UnlockPopulationButton, Some(true), Some(true)),
            radio_update(UnhidePopulationAmount, Some(true), Some(true)),
            radio_update(UnlockPopulationAmount, Some(true), Some(true)),
        ],
        TriggerMode::Unlock => vec![
            radio_update(Label1, Some(true), None),
            radio_update(Label2, Some(true), None),
            radio_update(UnhideObjectButton, Some(true), Some(true)),
            radio_update(UnlockObjectButton, Some(true), Some(true)),
            radio_update(UnhideObjectAmount, Some(true), Some(false)),
            radio_update(UnlockObjectAmount, Some(true), Some(false)),
            radio_update(UnhidePopulationAmount, None, Some(false)),
            radio_update(UnlockPopulationAmount, None, Some(false)),
            radio_update(UnhidePopulationButton, None, Some(false)),
            radio_update(UnlockPopulationButton, None, Some(false)),
        ],
    };
    TriggerRadioLayout {
        checked: mode,
        updates,
    }
}

/// Parent editor for `CHECKTRIGGERRADIO`'s `$BTFINDTRIGGER` handling
/// (lines 52201–52209).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerParent {
    /// Product/Farm/Factory/Item/Ship/Public editor: uses the current `$IGUID`.
    Generic,
    /// Research editor: fixed GUID `118940`, `FORCE = 1`.
    Research,
    /// Docklands editor: fixed GUID `601470`, `FORCE = 1`.
    Docklands,
}

/// `$BTFINDTRIGGER` target mapping (`CHECKTRIGGERRADIO` lines 52201–52209).
/// The legacy find button always calls `FINDTRIGGERS(..., 1)`; pass
/// `force = true` to [`TriggerCacheStore::find_triggers`].
pub fn trigger_guid_for_find(parent: TriggerParent, current_guid: Option<Guid>) -> Option<Guid> {
    match parent {
        TriggerParent::Research => Some(RESEARCH_TRIGGER_ASSET_GUID),
        TriggerParent::Docklands => Some(DOCKLANDS_TRIGGER_ASSET_GUID),
        TriggerParent::Generic => current_guid,
    }
}

// ---------------------------------------------------------------------------
// Participants (UPDATEPARTICIPANT / GETPARTICIPANTNUMFORNAME)
// ---------------------------------------------------------------------------

/// Region radio selected by the participant quick-list row (`UPDATEPARTICIPANT`
/// lines 48289–48302); the four regions are shared with the session editor.
pub use crate::worldmap::SessionRegion as ParticipantRegion;

/// One row of the legacy participant tables (`$ARRPARTICIPANTS*` lines
/// 39253–39258, plus the `UPDATEPARTICIPANT` quick-list constants at lines
/// 48285–48302).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Participant {
    /// `$ARRPARTICIPANTS` key (saved as `ParticipantMessageArchetype`; the
    /// combo shows `friendly` / `friendly_german`).
    pub key: &'static str,
    /// English friendly name (`$ARRPARTICIPANTSFRIENDLY`).
    pub friendly: &'static str,
    /// German friendly name (`$ARRPARTICIPANTSFRIENDLY_GER`).
    pub friendly_german: &'static str,
    /// `$ARRPARTICIPANTSWORKFORCE` maintenance GUID.
    pub workforce: Guid,
    /// `$ARRPARTICIPANTSRESIDENTS` population GUID written to the trigger.
    pub residents: Guid,
    /// Picture in `res` (`$ARRPARTICIPANTSGIF` + `.jpg`), or an icon of the game.
    pub image: &'static str,
    /// The Portrait asset of the game that shows them alive: `Profile/Portrait`
    /// of the profile whose `ParticipantID` is `key` (the tourists' profile is
    /// `Resident_Tourist`).
    pub portrait: Guid,
    /// `$MARR[$C]`: build-menu GUID placed in the quick-list row.
    pub quick_build_menu: Guid,
    /// `$PARR[$C]`: product GUID placed in the quick-list row.
    pub quick_product: Guid,
    /// Region radio set for this participant (`$CMODERATE`, `$CCOLONY01`,
    /// `$CARCTIC`, `$CAFRICA`).
    pub quick_region: ParticipantRegion,
}

/// The 12 participants of the original (39253-39258), the artistas and the
/// tourists, whom it does not know.
pub const PARTICIPANTS: [Participant; 14] = [
    Participant {
        key: "Resident_tier01_atWork",
        friendly: "Farmer",
        friendly_german: "Bauer",
        workforce: Guid::new(1_010_052),
        residents: Guid::new(15_000_000),
        image: "Resident_tier01_atWork.jpg",
        portrait: Guid::new(101_825),
        quick_build_menu: Guid::new(25_000_189),
        quick_product: Guid::new(1_000_178),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier02_atWork",
        friendly: "Worker",
        friendly_german: "Arbeiter",
        workforce: Guid::new(1_010_115),
        residents: Guid::new(15_000_001),
        image: "Resident_tier02_atWork.jpg",
        portrait: Guid::new(101_826),
        quick_build_menu: Guid::new(25_000_190),
        quick_product: Guid::new(1_010_035),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier03_atWork",
        friendly: "Artisan",
        friendly_german: "Handwerker",
        workforce: Guid::new(1_010_116),
        residents: Guid::new(15_000_002),
        image: "Resident_tier03_atWork.jpg",
        portrait: Guid::new(101_827),
        quick_build_menu: Guid::new(25_000_191),
        quick_product: Guid::new(500_010),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier04_atWork",
        friendly: "Engineer",
        friendly_german: "Ingenieur",
        workforce: Guid::new(1_010_117),
        residents: Guid::new(15_000_003),
        image: "Resident_tier04_atWork.jpg",
        portrait: Guid::new(101_828),
        quick_build_menu: Guid::new(25_000_192),
        quick_product: Guid::new(500_016),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "Resident_tier05_atWork",
        friendly: "Investor",
        friendly_german: "Investor",
        workforce: Guid::new(1_010_128),
        residents: Guid::new(15_000_004),
        image: "Resident_tier05_atWork.jpg",
        portrait: Guid::new(101_829),
        quick_build_menu: Guid::new(500_447),
        quick_product: Guid::new(1_010_489),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "SA_Resident_tier01_atWork",
        friendly: "Jornalero",
        friendly_german: "Jornalero",
        workforce: Guid::new(1_010_366),
        residents: Guid::new(15_000_005),
        image: "SA_Resident_tier01_atWork.jpg",
        portrait: Guid::new(101_822),
        quick_build_menu: Guid::new(25_000_193),
        quick_product: Guid::new(101_308),
        quick_region: ParticipantRegion::Colony01,
    },
    Participant {
        key: "SA_Resident_tier02_atWork",
        friendly: "Obrero",
        friendly_german: "Obrero",
        workforce: Guid::new(1_010_367),
        residents: Guid::new(15_000_006),
        image: "SA_Resident_tier02_atWork.jpg",
        portrait: Guid::new(101_823),
        quick_build_menu: Guid::new(25_000_194),
        quick_product: Guid::new(101_309),
        quick_region: ParticipantRegion::Colony01,
    },
    Participant {
        key: "Arctic_Resident_tier01_atWork",
        friendly: "Explorer",
        friendly_german: "Entdecker",
        workforce: Guid::new(112_653),
        residents: Guid::new(112_642),
        image: "Arctic_Resident_tier01_atWork.jpg",
        portrait: Guid::new(112_795),
        quick_build_menu: Guid::new(112_790),
        quick_product: Guid::new(112_113),
        quick_region: ParticipantRegion::Arctic,
    },
    Participant {
        key: "Arctic_Resident_tier02_atWork",
        friendly: "Technician",
        friendly_german: "Techniker",
        workforce: Guid::new(112_654),
        residents: Guid::new(112_643),
        image: "Arctic_Resident_tier02_atWork.jpg",
        portrait: Guid::new(112_797),
        quick_build_menu: Guid::new(112_791),
        quick_product: Guid::new(112_685),
        quick_region: ParticipantRegion::Arctic,
    },
    Participant {
        key: "Africa_Resident_tier01",
        friendly: "Shepherd",
        friendly_german: "Hirte",
        workforce: Guid::new(114_340),
        residents: Guid::new(114_329),
        image: "Africa_Resident_tier01.jpg",
        portrait: Guid::new(114_620),
        quick_build_menu: Guid::new(114_553),
        quick_product: Guid::new(114_523),
        quick_region: ParticipantRegion::Africa,
    },
    Participant {
        key: "Africa_Resident_tier02",
        friendly: "Elder",
        friendly_german: "Älteste",
        workforce: Guid::new(114_341),
        residents: Guid::new(114_330),
        image: "Africa_Resident_tier02.jpg",
        portrait: Guid::new(114_622),
        quick_build_menu: Guid::new(114_554),
        quick_product: Guid::new(119_029),
        quick_region: ParticipantRegion::Africa,
    },
    Participant {
        // Africa's third tier is the Scholar; its special building is the
        // Research Center in the Moderate region and 502107 is the
        // "moderate construction menu Scholars (tier)" (verified against
        // retail assets.xml). The `Case 0, 1, 2, 3, 4, 11` grouping in
        // UPDATEPARTICIPANT is therefore intentional, not an off-by-one.
        key: "Africa_Resident_tier03",
        friendly: "Scholar",
        friendly_german: "Gelehrte",
        workforce: Guid::new(124_478),
        residents: Guid::new(118_745),
        image: "Africa_Resident_tier03.jpg",
        portrait: Guid::new(118_732),
        quick_build_menu: Guid::new(502_107),
        quick_product: Guid::new(118_938),
        quick_region: ParticipantRegion::Moderate,
    },
    Participant {
        key: "SA_Resident_tier03_atWork",
        friendly: "Artista",
        friendly_german: "Artista",
        workforce: Guid::new(5_406),
        residents: Guid::new(5_403),
        image: "data/ui/2kimages/main/3dicons/resident/icon_resident_artista.png",
        portrait: Guid::new(5_797),
        quick_build_menu: Guid::new(5_466),
        quick_product: Guid::new(6_623),
        quick_region: ParticipantRegion::Colony01,
    },
    Participant {
        key: "Resident_Tourist_atWork",
        friendly: "Tourist",
        friendly_german: "Tourist",
        workforce: Guid::new(132_723),
        residents: Guid::new(601_379),
        image: "data/ui/2kimages/main/3dicons/resident/icon_resident_tourist.png",
        portrait: Guid::new(132_764),
        quick_build_menu: Guid::new(132_779),
        quick_product: Guid::new(100_429),
        quick_region: ParticipantRegion::Moderate,
    },
];

/// `GETPARTICIPANTNUMFORNAME` (lines 50083–50092): first participant whose key
/// contains `name`, case-insensitively (`StringInStr` default). Returns `None`
/// for the legacy `-1` and for an empty name (the legacy empty-string match
/// would have selected the first row, which is never intended).
pub fn participant_num_for_name(name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let needle = name.to_lowercase();
    PARTICIPANTS
        .iter()
        .position(|participant| participant.key.to_lowercase().contains(&needle))
}

/// Case-insensitive exact lookup used by `UPDATEPARTICIPANT`'s
/// `$LINE = $ARRPARTICIPANTS[$C]` loop (AutoIt `=` is case-insensitive).
pub fn participant_for_key(name: &str) -> Option<&'static Participant> {
    PARTICIPANTS
        .iter()
        .find(|participant| participant.key.eq_ignore_ascii_case(name))
}

// ---------------------------------------------------------------------------
// ModToolTrigger persistence (GETTRIGGERS call site)
// ---------------------------------------------------------------------------

/// Serialize the trigger part of a `ModToolTrigger` element
/// (`SAVEMODTOOLDATA`, lines 48756–48766): `GETTRIGGERS()` followed by the
/// eight fields in the order unhide-object GUI/amount, unlock-object GUI/
/// amount, unhide-population GUI/amount, unlock-population GUI/amount, joined
/// with `;` and without the trailing separator.
pub fn modtool_trigger_string(state: &TriggerState) -> String {
    [
        get_triggers_line(Some(state.mode)).to_owned(),
        option_guid_text(state.unhide_object.guid),
        option_amount_text(state.unhide_object.amount),
        option_guid_text(state.unlock_object.guid),
        option_amount_text(state.unlock_object.amount),
        option_guid_text(state.unhide_population.guid),
        option_amount_text(state.unhide_population.amount),
        option_guid_text(state.unlock_population.guid),
        option_amount_text(state.unlock_population.amount),
    ]
    .join(";")
}

/// Parse a `ModToolTrigger` element value back into a [`TriggerState`].
///
/// Mirrors the load code at lines 48920–48947 (radio `"0"`/`"3"` → always
/// true, `"1"` → objects, `"2"` → population, `"4"` → unlock; missing trailing
/// fields become empty). Unlike the legacy code, an unknown mode or a
/// non-numeric field is a structured error instead of silently leaving stale
/// UI state.
pub fn parse_modtool_trigger_string(value: &str) -> Result<TriggerState, TriggerError> {
    let fields: Vec<&str> = value.split(';').collect();
    let field = |index: usize| fields.get(index).map(|text| text.trim()).unwrap_or("");
    let mode = match field(0) {
        "0" | "3" => TriggerMode::AlwaysTrue,
        "1" => TriggerMode::Objects,
        "2" => TriggerMode::Population,
        "4" => TriggerMode::Unlock,
        other => {
            return Err(TriggerError::InvalidValue {
                field: "trigger mode".to_owned(),
                value: other.to_owned(),
            });
        }
    };
    let parse_guid = |index: usize, name: &str| -> Result<Option<Guid>, TriggerError> {
        let raw = field(index);
        if raw.is_empty() {
            return Ok(None);
        }
        parse_guid_text(raw)
            .map(Some)
            .ok_or_else(|| TriggerError::InvalidValue {
                field: name.to_owned(),
                value: raw.to_owned(),
            })
    };
    let parse_amount = |index: usize, name: &str| -> Result<Option<u32>, TriggerError> {
        let raw = field(index);
        if raw.is_empty() {
            return Ok(None);
        }
        parse_u32_text(raw)
            .map(Some)
            .ok_or_else(|| TriggerError::InvalidValue {
                field: name.to_owned(),
                value: raw.to_owned(),
            })
    };
    Ok(TriggerState {
        mode,
        unhide_object: TriggerTarget {
            guid: parse_guid(1, "unhide object GUID")?,
            amount: parse_amount(2, "unhide object amount")?,
        },
        unlock_object: TriggerTarget {
            guid: parse_guid(3, "unlock object GUID")?,
            amount: parse_amount(4, "unlock object amount")?,
        },
        unhide_population: TriggerTarget {
            guid: parse_guid(5, "unhide population GUID")?,
            amount: parse_amount(6, "unhide population amount")?,
        },
        unlock_population: TriggerTarget {
            guid: parse_guid(7, "unlock population GUID")?,
            amount: parse_amount(8, "unlock population amount")?,
        },
    })
}
