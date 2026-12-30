//! Models of the Item and Ship editors: loading an asset into typed fields
//! and writing the changed fields back.

pub use modtool_core::autoit::autoit_int;

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use serde::Serialize;

mod expedition;
mod fields;
mod item_load;
mod item_model;
mod item_save;
mod item_upgrades;
mod ship;
mod ship_save;
mod shipyard;

pub use expedition::*;
use fields::*;
pub use item_load::*;
pub use item_model::*;
pub use item_save::*;
use item_upgrades::*;
pub use ship::*;
use ship_save::*;
pub use shipyard::*;

/// `$G_BASEGUID` / `$G_BASEGUIDLOWEST` (38957–38958): first GUID the legacy
/// tool considers a mod GUID.
pub const BASE_GUID: u32 = 1_400_000_000;
/// Alias used in conditions (`$G_BASEGUIDLOWEST`).
pub const BASE_GUID_LOWEST: u32 = BASE_GUID;
/// Anchor used by `SAVEITEM` for a new (mod) item (`addNextSibling`).
pub const ITEM_ANCHOR_GUID: &str = "191388";
/// Anchor used by `SAVEVEHICLE` for a new (mod) vehicle.
pub const VEHICLE_ANCHOR_GUID: &str = "114341";
/// Anchor used when creating a new passive-trade `RewardPool` asset
/// (`addnextSibling`, 57135).
pub const REWARD_POOL_ANCHOR_GUID: &str = "193483";
/// `$G_ALLOCATIONS` (39103) without the trailing empty slot.
pub const ALLOCATIONS: [&str; 13] = [
    "GuildHouse",
    "TownHall",
    "Lodge",
    "HarborOffice",
    "Zoo",
    "Museum",
    "BotanicGarden",
    "Airship",
    "SailShip",
    "Ship",
    "SteamShip",
    "Warship",
    "DivingVessel",
];
/// `$VEHICLEPROPERTIESTAGS` (38825) — `Walking` properties edited by the ship
/// editor, in source order.
pub const WALKING_PROPERTY_TAGS: [&str; 9] = [
    "ForwardSpeed",
    "Acceleration",
    "Deceleration",
    "TurnRadius",
    "TurnSpeed",
    "TurnSpeedInPlace",
    "LeaningMaxAngle",
    "WindMinSlowdownFactor",
    "WindMaxSpeedupFactor",
];
/// `$ATTACKERPROPERTIESTAGS` (38833) — `Attacker` properties edited by the
/// ship editor, in source order.
pub const ATTACKER_PROPERTY_TAGS: [&str; 8] = [
    "AttackRange",
    "LineOfSightRange",
    "ReloadTime",
    "BaseDamage",
    "AccuracyBase",
    "AccuracyIncreaseOverDistance",
    "AccuracySpeedDecay",
    "ProjectileCount",
];
/// `$ATTACKABLEPROPERTIESTAGS` (38829) — `Attackable` properties edited by
/// the ship editor, in source order.
pub const ATTACKABLE_PROPERTY_TAGS: [&str; 6] = [
    "MaximumHitPoints",
    "SelfHealPerHealTick",
    "AccuracyWidth",
    "AlertRange",
    "SelfHealPausedTimeIfAttacked",
    "CanBeAttackedByPlayer",
];
/// `$SERVICETAGS` (60320, 60709): the five CityInstitution incident services.
pub const SERVICE_TAGS: [&str; 5] = ["Illness", "Fire", "Riot", "Explosion", "ArcticIllness"];
/// `$INFLUENCERNAMES` (39556) — order used by the item editor's list of
/// incident-influencer controls.
pub const INFLUENCER_NAMES: [&str; 4] = [
    "RiotInfluenceUpgrade",
    "FireInfluenceUpgrade",
    "IllnessInfluenceUpgrade",
    "SpecialUnitHappinessThresholdUpgrade",
];
/// `$INCREASERNAMES` (39557) — order used by the item editor's list of
/// incident-infectable controls.
pub const INCREASER_NAMES: [&str; 5] = [
    "IncidentRiotIncreaseUpgrade",
    "IncidentFireIncreaseUpgrade",
    "IncidentIllnessIncreaseUpgrade",
    "IncidentArcticIllnessIncreaseUpgrade",
    "IncidentExplosionIncreaseUpgrade",
];
/// `$INFLUENCER`/`$INCREASER` first three influencer fields are scaled ×10 on
/// load when `Percental != 1` (49989–50055, 57096–57113); the fourth
/// (`SpecialUnitHappinessThresholdUpgrade`) is not.
pub const INFLUENCER_SCALED: [bool; 4] = [true, true, true, false];
/// `$INCREASER` — all five are scaled ×10 on load when `Percental != 1`.
pub const INCREASER_SCALED: [bool; 5] = [true, true, true, true, true];
/// Ship templates handled by the original vehicle editor (`$__TEMPLATES_VEHICLES`,
/// 38233).
pub const VEHICLE_TEMPLATES: [&str; 6] = [
    "AirShip",
    "DivingBellShip",
    "TradeShip",
    "TradeShipPermit",
    "WarShip",
    "EventTradeShip",
];
/// Hard-coded shipyard IDs returned first by `LISTSHIPYARDMODS`
/// (73507–73511).
pub const SHIPYARD_MOD_IDS: [&str; 5] = ["1010520", "1010521", "101277", "635", "112689"];
/// `$WORKFORCE` lists of the `WorkforceConnector` special-case (60997–61015).
pub const WORKFORCE_COLONY01: [&str; 2] = ["1010366", "1010367"];
/// `$WORKFORCE` list of the Arctic region.
pub const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
/// `$WORKFORCE` list of Africa.
pub const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];

/// Errors returned by the object-editor backend.
#[derive(Debug, thiserror::Error)]
pub enum EditorObjectError {
    /// Underlying asset XML DOM error.
    #[error("asset XML error: {0}")]
    Xml(#[from] XmlError),
    /// The requested GUID does not occur in the document.
    #[error("asset with GUID {0} was not found in the document")]
    AssetNotFound(String),
    /// The asset has no direct `<Template>` child.
    #[error("asset {0} has no <Template> element")]
    MissingTemplate(String),
    /// A GUID is required for an operation but was not supplied.
    #[error("missing GUID for {0}")]
    MissingGuid(&'static str),
    /// Invalid caller input / model state.
    #[error("invalid value: {0}")]
    InvalidValue(String),
    /// Shipyard operation error.
    #[error("shipyard error: {0}")]
    Shipyard(String),
    /// Build-menu operation error.
    #[error("build menu error: {0}")]
    BuildMenu(String),
}

/// Result alias for this module.
pub type EditorResult<T> = std::result::Result<T, EditorObjectError>;

/// `CLEANSTRING($NAME, $LOW)` (44131).
pub use crate::editors::clean_string;

/// AutoIt numeric conversion for arithmetic (`$VAL * 10`, `$VAL / 1000`,
/// `$VAL + -100`).  Returns `None` when the text is not numeric.
fn autoit_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0.0);
    }
    if let Ok(value) = text.parse::<f64>() {
        return Some(value);
    }
    // AutoIt also accepts a numeric prefix.
    let mut end = 0usize;
    let bytes = text.as_bytes();
    let mut seen_digit = false;
    let mut seen_dot = false;
    while end < bytes.len() {
        let ch = bytes[end] as char;
        if ch.is_ascii_digit() {
            seen_digit = true;
            end += 1;
        } else if ch == '-' && end == 0 {
            end += 1;
        } else if ch == '.' && !seen_dot {
            seen_dot = true;
            end += 1;
        } else {
            break;
        }
    }
    if seen_digit {
        text[..end].parse::<f64>().ok()
    } else {
        None
    }
}

/// Format a number like AutoIt's implicit string conversion: integers without
/// a fractional part, otherwise the shortest decimal representation.
pub fn format_autoit_number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value.fract() == 0.0 && value.abs() < 9e15 {
        return format!("{}", value as i64);
    }
    let text = format!("{value}");
    if text.contains('e') || text.contains('E') {
        format!("{value:.6}")
    } else {
        text
    }
}

/// `$VAL * 10` when `Percental != 1` (49989–50055, 57096–57113).
fn scale_if_not_percental(value: &str, percental: Option<&str>) -> Option<String> {
    let number = autoit_number(value)?;
    if percental.map(str::trim) == Some("1") {
        Some(format_autoit_number(number))
    } else {
        Some(format_autoit_number(number * 10.0))
    }
}

/// `$VAL / 1000` as displayed by the ship editor (59056–59059).
fn divide_by_1000(value: &str) -> Option<String> {
    let number = autoit_number(value)?;
    Some(format_autoit_number(number / 1000.0))
}

/// `$VAL * 1000` for saving `CraftingTime` (59509–59510).
fn multiply_by_1000(value: &str) -> Option<String> {
    let number = autoit_number(value)?;
    Some(format_autoit_number(number * 1000.0))
}

/// `SECTOMIN($INPUT)` (69385–69390): `ms` → `"m:ss"`, empty for `<= 0`.
pub fn ms_to_minutes_seconds(ms: &str) -> Option<String> {
    let milliseconds = autoit_number(ms)?;
    let seconds = autoit_int(&format_autoit_number((milliseconds / 1000.0).trunc()));
    if seconds <= 0 {
        return None;
    }
    let sec = seconds % 60;
    let min = (seconds - sec) / 60;
    Some(format!("{min}:{sec:02}"))
}

/// `MINTOSEC($INPUT)` (69376–69384): `"m:ss"` (or bare `"seconds"`) → seconds.
/// Returns `None` for a non-positive result (the original returned `""`).
pub fn minutes_seconds_to_secs(text: &str) -> Option<i64> {
    let tokens: Vec<&str> = text
        .split([':', '.', ' ', '-', ',', ';'])
        .filter(|token| !token.trim().is_empty())
        .collect();
    let first = tokens.first().map(|t| autoit_int(t)).unwrap_or(0);
    let second = tokens.get(1).map(|t| autoit_int(t)).unwrap_or(0);
    let total = first * 60 + second;
    if total > 0 { Some(total) } else { None }
}

/// `MINTOSEC(...) * 1000` for the item action duration/cooldown
/// (56480–56487).
pub fn minutes_seconds_to_ms(text: &str) -> Option<i64> {
    minutes_seconds_to_secs(text).map(|secs| secs * 1000)
}

/// Origin-list row: `[display name, list GUID, optional weight]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OriginRow {
    /// Display name (`TEXTFORID` fallback) of the list.
    pub name: Option<String>,
    /// GUID of the list/pool asset.
    pub list_type: String,
    /// Reward weight for `RewardItemPool` rows.
    pub weight: Option<String>,
}

/// `ITEMHANDLECALC` (66764–66790): compute the residence `ResidentsUpgrade`
/// percentage.
///
/// * `stages` — number of ticked workforce stages (0–13 in the GUI).
/// * `supply` — `$ISUPPLYAMOUNT` (AdditionalSupply).
/// * `base` — `$IBASE` (workforce base input).
/// * `goods` — number of rows in `$LRESIDENTBONUS`.
///
/// If exactly one stage is ticked the formula is `Round(100 * goods * supply /
/// base)`; otherwise `Round(100 * supply / base)`.  A non-positive supply or
/// base yields `"0"` (the source guards the division, so no zero-division is
/// possible).
pub fn item_handle_calc(stages: usize, supply: &str, base: &str, goods: usize) -> String {
    let supply_value = autoit_int(supply);
    let base_value = autoit_int(base);
    if supply_value > 0 && base_value > 0 {
        let value = if stages == 1 {
            100.0 * goods as f64 * supply_value as f64 / base_value as f64
        } else {
            100.0 * supply_value as f64 / base_value as f64
        };
        // AutoIt `Round` rounds half away from zero.
        format!("{}", value.round() as i64)
    } else {
        "0".to_string()
    }
}

/// `Values/Standard` fields edited by all three editors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StandardFields {
    /// `Name` / display name (`$ONAME`).  On load this is the XML `Name`; the
    /// GUI can replace it with `TEXTFORID(guid)` when a translation table is
    /// available.  On save it is written only when changed.
    pub name: Option<String>,
    /// `IconFilename`.
    pub icon_filename: Option<String>,
    /// `InfoDescription` text GUID (`$GUID_D`).
    pub info_description: Option<String>,
}

impl StandardFields {
    /// Read `Values/Standard`.
    pub fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(standard) = doc.child(values, "Standard") else {
            return Self::default();
        };
        Self {
            name: leaf_value(doc, standard, "Name"),
            icon_filename: leaf_value(doc, standard, "IconFilename"),
            info_description: leaf_value(doc, standard, "InfoDescription"),
        }
    }
}

/// Patch `Values/Standard` with the editor-specific name/icon policy.
///
/// * `clean_name`: item editor writes `CLEANSTRING($ONAME)` (lower-case,
///   sanitised), vehicle/public editors write `$ONAME` verbatim.  This mirrors
///   56396–56400, 59438–59444 and 60745–60751.
/// * The icon is written only when the caller changed it: a new name alone
///   does not bring a new PNG.
fn patch_standard(
    doc: &mut Document,
    values: NodeId,
    current: &StandardFields,
    baseline: &StandardFields,
    clean_name: bool,
) -> EditorResult<bool> {
    let mut changed = false;
    if normalize_opt(&current.name) != normalize_opt(&baseline.name) {
        let desired = normalize_opt(&current.name).map(|name| {
            if clean_name {
                clean_string(&name, 1)
            } else {
                name
            }
        });
        changed |= patch_text(doc, values, &["Standard"], "Name", &desired, &baseline.name)?;
    }
    changed |= patch_text(
        doc,
        values,
        &["Standard"],
        "IconFilename",
        &current.icon_filename,
        &baseline.icon_filename,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["Standard"],
        "InfoDescription",
        &current.info_description,
        &baseline.info_description,
    )?;
    Ok(changed)
}

/// One companion `<ModOp>` emitted by a legacy save routine that could not be
/// expressed as a patch of the edited asset itself.
///
/// `op_type` keeps the exact legacy spelling/casing (`add`, `remove`,
/// `addnextSibling`, `addprevsibling`, `replace`, …) because mods in the
/// wild are written by that code.  `payload` is the already-serialized child
/// markup; `to_xml` wraps it exactly like the AutoIt line writers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModOpRequest {
    /// `Type` attribute (legacy spelling).
    pub op_type: String,
    /// `GUID` attribute (may be a comma-separated list for the legacy
    /// `EffectForward` fixes).
    pub guid: String,
    /// `Path` attribute.
    pub path: String,
    /// Child markup (empty for `remove`).
    pub payload: String,
}

impl ModOpRequest {
    /// Create a request.
    pub fn new(op_type: &str, guid: &str, path: &str, payload: impl Into<String>) -> Self {
        Self {
            op_type: op_type.to_string(),
            guid: guid.to_string(),
            path: path.to_string(),
            payload: payload.into(),
        }
    }

    /// Render the `<ModOp>` element (no XML declaration / `<ModOps>` wrapper).
    pub fn to_xml(&self) -> String {
        let mut xml = format!(
            "<ModOp Type=\"{}\" GUID=\"{}\" Path=\"{}\"",
            escape_xml_attr(&self.op_type),
            escape_xml_attr(&self.guid),
            escape_xml_attr(&self.path)
        );
        if self.payload.is_empty() && self.op_type.eq_ignore_ascii_case("remove") {
            xml.push_str(" />");
            return xml;
        }
        xml.push('>');
        xml.push_str(&self.payload);
        xml.push_str("</ModOp>");
        xml
    }
}

/// Render a `<ModOps>` document from requests.
pub fn modops_document(requests: &[ModOpRequest]) -> String {
    let mut out = String::from("<ModOps>\n");
    for request in requests {
        out.push_str(&request.to_xml());
        out.push('\n');
    }
    out.push_str("</ModOps>\n");
    out
}
