//! Data of the Item editor: reading an item (`LOADITEMXML_INTERNAL`, 49437),
//! writing it back (`SAVEITEM`, 56331) and the entries it needs in other
//! assets, such as traders and passive trade pools.

pub use modtool_core::autoit::autoit_int;
use std::collections::BTreeMap;

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use serde::Serialize;

// ---------------------------------------------------------------------------
// Constants from the AutoIt globals
// ---------------------------------------------------------------------------

/// `$G_BASEGUID` / `$G_BASEGUIDLOWEST` (38957–38958): first GUID the legacy
/// tool considers a mod GUID.
pub const BASE_GUID: u32 = 1_400_000_000;
/// Alias used in conditions (`$G_BASEGUIDLOWEST`).
pub const BASE_GUID_LOWEST: u32 = BASE_GUID;
/// Anchor used by `SAVEITEM` for a new (mod) item (`addNextSibling`).
pub const ITEM_ANCHOR_GUID: &str = "191388";
/// Anchor used when creating a new passive-trade `RewardPool` asset
/// (`addnextSibling`, 57135).
pub const REWARD_POOL_ANCHOR_GUID: &str = "193483";
/// `$ARRRARITIES` (39319).
pub const RARITIES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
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
/// Item templates handled by the original item editor (`$__TEMPLATES_ITEMS`,
/// 38232).
pub const ITEM_TEMPLATES: [&str; 13] = [
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
    "CultureBuff",
    "GuildhouseBuff",
    "VehicleBuff",
    "TownhallBuff",
    "HarbourOfficeBuff",
];
/// `$WORKFORCE` lists of the `WorkforceConnector` special-case (60997–61015).
pub const WORKFORCE_COLONY01: [&str; 2] = ["1010366", "1010367"];
/// `$WORKFORCE` list of the Arctic region.
pub const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
/// `$WORKFORCE` list of Africa.
pub const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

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
    /// Build-menu operation error.
    #[error("build menu error: {0}")]
    BuildMenu(String),
}

/// Result alias for this module.
pub type EditorResult<T> = std::result::Result<T, EditorObjectError>;

// ---------------------------------------------------------------------------
// Small pure helpers
// ---------------------------------------------------------------------------

/// `CLEANSTRING($NAME, $LOW)` (44131).
pub use crate::editors::clean_string;

/// `TEXTFORID($ID)` fallback (44854–44868) without the editor's translation
/// dictionary: a known display name is returned, otherwise the ID itself
/// (and `"0"` becomes the empty string).
pub fn display_name<'a>(names: &'a BTreeMap<String, String>, id: &'a str) -> &'a str {
    if id.is_empty() {
        return "";
    }
    if let Some(name) = names.get(id) {
        return name;
    }
    if id == "0" { "" } else { id }
}

/// Build the legacy icon path `data/modgraphics/icons/icon_<clean>.png`
/// (56396–56401, 59438–59444, 60745–60751).
pub fn mod_icon_filename(display_name: &str) -> String {
    format!(
        "data/modgraphics/icons/icon_{}.png",
        clean_string(display_name, 1)
    )
}

/// `StringLower(CLEANSTRING($ONAME))` as used for item `Name` and icons.
pub fn cleaned_asset_name(display_name: &str) -> String {
    clean_string(display_name, 1)
}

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

/// `StringSplit($LINE, ";")` with the list-view clean-ups of
/// `SCOLONSTRINGTOLISTVIEW` (49348–49370): every `].xml` suffix is removed.
pub fn split_semicolon_rows(line: &str) -> Vec<String> {
    line.split(';')
        .map(|part| part.replace("].xml", ""))
        .filter(|part| !part.is_empty())
        .collect()
}

/// One parsed row of `SCOLONSTRINGTOLISTVIEW` in raw/`->` mode.
///
/// The legacy list-view columns are:
///
/// * target list: `display name | GUID` (and `| 50` for reward pools);
/// * origin list: `display name | list GUID [| weight]`;
/// * passive list: `display name | GUID`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SemicolonRow {
    /// Columns of the row.
    pub columns: Vec<String>,
    /// Raw token as returned by the legacy helper.
    pub raw: String,
}

/// Result of `SCOLONSTRINGTOLISTVIEW($LINE, $LISTVIEW, $RESET, $RAW)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SemicolonRows {
    /// Whether the original would have reset the list view first.
    pub reset: bool,
    /// Parsed rows.  Empty when the input contained no rows (the legacy
    /// function returned without resetting the list in that case).
    pub rows: Vec<SemicolonRow>,
}

/// Name resolver used by the list-view helpers.  `template_of(guid)` returns
/// the asset template if known (used to append `|50` for `RewardItemPool`
/// rows); `name_of(guid)` returns `TEXTFORID(guid)`.
pub type GuidLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Parse a semicolon-separated `QUICKLOAD` result the way
/// `SCOLONSTRINGTOLISTVIEW` does.
///
/// * `raw = true`: `name->guid` becomes columns `[name, guid]`; when the
///   second column resolves to template `RewardItemPool` (or when the row
///   already carries a `#weight`/third column) a `50` weight column is
///   appended.
/// * `raw = false`: produces `[TEXTFORID(guid), guid, ...]`; template-derived
///   `|50` is appended after the GUID for reward pools, matching the caller
///   convention used for target lists.
///
/// Unlike the original, this parser accepts both `name->guid` and
/// `name->guid#weight` (the shape `GETUSAGELISTS` produces), strips
/// whitespace and never panics on malformed tokens.
pub fn parse_semicolon_rows(
    line: &str,
    reset: bool,
    raw: bool,
    template_of: GuidLookup<'_>,
    name_of: GuidLookup<'_>,
) -> SemicolonRows {
    let mut rows = Vec::new();
    for token in split_semicolon_rows(line) {
        let token = token.trim().to_string();
        if token.is_empty() {
            continue;
        }
        let mut weight: Option<String> = None;
        let mut base = token.clone();
        // `GETUSAGELISTS` puts the ItemLink weight after `#`.
        if let Some((head, tail)) = base.split_once('#') {
            let tail = tail.trim();
            if !tail.is_empty() && tail.chars().all(|ch| ch.is_ascii_digit()) {
                weight = Some(tail.to_string());
                base = head.to_string();
            }
        }
        let (name, guid) = if let Some((name, guid)) = base.split_once("->") {
            (name.trim().to_string(), guid.trim().to_string())
        } else if let Some((name, guid)) = base.split_once('|') {
            (name.trim().to_string(), guid.trim().to_string())
        } else {
            // A bare GUID (QUICKLOAD can return just IDs).
            let name = name_of(&base).unwrap_or_else(|| base.clone());
            (name, base.clone())
        };
        let mut extra: Vec<String> = Vec::new();
        // A `name|guid|weight` style row (used for origin rows).
        if let Some((guid_part, weight_part)) = guid.split_once('|') {
            let guid_part = guid_part.trim().to_string();
            let weight_part = weight_part.trim().to_string();
            if raw {
                rows.push(SemicolonRow {
                    columns: vec![name, guid_part, weight_part],
                    raw: token,
                });
                continue;
            }
            let columns = vec![
                name_of(&guid).unwrap_or_else(|| guid.clone()),
                guid,
                weight_part,
            ];
            rows.push(SemicolonRow {
                columns,
                raw: token,
            });
            continue;
        }
        let is_reward_pool = template_of(&guid).as_deref() == Some("RewardItemPool");
        if raw {
            if let Some(w) = weight {
                extra.push(w);
            } else if is_reward_pool {
                extra.push("50".to_string());
            }
            let mut columns = vec![name, guid];
            columns.extend(extra);
            rows.push(SemicolonRow {
                columns,
                raw: token,
            });
        } else {
            let mut columns = vec![name_of(&guid).unwrap_or_else(|| guid.clone()), guid];
            if let Some(w) = weight {
                columns.push(w);
            } else if is_reward_pool {
                columns.push("50".to_string());
            }
            rows.push(SemicolonRow {
                columns,
                raw: token,
            });
        }
    }
    SemicolonRows { reset, rows }
}

/// Convenience wrapper for target-list rows (`SCOLONSTRINGTOLISTVIEW(...,
/// 0, 0)` callers at 73439, 73440): `[name, GUID, optional weight]`.
pub fn parse_target_rows(
    line: &str,
    template_of: GuidLookup<'_>,
    name_of: GuidLookup<'_>,
) -> SemicolonRows {
    parse_semicolon_rows(line, false, false, template_of, name_of)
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

/// Parse the `QUICKLOAD`/`GETUSAGELISTS` origin string used by the item
/// editor's `LORIGINSLIST` (498... / 73431; `GETUSAGELISTS` 47483–47528).
///
/// Supported token shapes: `name->guid`, `name->guid#weight`,
/// `name|guid|weight`, `name|guid`, bare `guid`.  `].xml` is stripped like
/// the original.  Rows with an empty GUID are dropped.
pub fn parse_origin_rows(line: &str) -> Vec<OriginRow> {
    let mut rows = Vec::new();
    for token in split_semicolon_rows(line) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let mut weight = None;
        let mut base = token.to_string();
        if let Some((head, tail)) = base.split_once('#') {
            let tail = tail.trim();
            if !tail.is_empty() && tail.chars().all(|ch| ch.is_ascii_digit()) {
                weight = Some(tail.to_string());
                base = head.to_string();
            }
        }
        let (name, guid) = if let Some((name, guid)) = base.split_once("->") {
            (Some(name.trim().to_string()), guid.trim().to_string())
        } else if let Some((name, rest)) = base.split_once('|') {
            let mut parts = rest.split('|');
            let guid = parts.next().unwrap_or("").trim().to_string();
            if weight.is_none() {
                weight = parts
                    .next()
                    .map(|w| w.trim().to_string())
                    .filter(|w| !w.is_empty());
            }
            (Some(name.trim().to_string()), guid)
        } else {
            (None, base.clone())
        };
        if let Some((guid, w)) = guid.split_once('|') {
            let guid = guid.trim().to_string();
            let w = w.trim().to_string();
            if !w.is_empty() {
                weight = Some(w);
            }
            rows.push(OriginRow {
                name,
                list_type: guid,
                weight,
            });
        } else if !guid.is_empty() {
            rows.push(OriginRow {
                name,
                list_type: guid,
                weight,
            });
        }
    }
    rows
}

/// `PASSIVETRADESTRINGTOLISTVIEW($LINE, $LISTVIEW)` (49371–49378): splits a
/// semicolon list of product GUIDs into `name | GUID` rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PassiveTradeRow {
    /// `TEXTFORID(guid)` (falls back to the GUID).
    pub name: String,
    /// Product GUID.
    pub guid: String,
}

/// Parse the passive-trade list string into rows.
pub fn passive_trade_rows(line: &str, names: GuidLookup<'_>) -> Vec<PassiveTradeRow> {
    line.split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|guid| PassiveTradeRow {
            name: names(guid).unwrap_or_else(|| guid.to_string()),
            guid: guid.to_string(),
        })
        .collect()
}

/// `ITEMFILLDICT` (72670–72689): parse `res/item_dict.txt`.
///
/// Only lines containing `->` are read.  `key#value` maps the whole key to
/// the value; a line without `#` maps the key to itself.  The real file uses
/// entries like `percent->//FactoryUpgrade/ProductivityUpgrade/Value#Productivity`.
pub fn parse_item_dict(text: &str) -> BTreeMap<String, String> {
    let mut dict = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if !line.contains("->") {
            continue;
        }
        let mut parts = line.splitn(2, '#');
        let key = parts.next().unwrap_or("").trim().to_string();
        let value = parts
            .next()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(&key)
            .to_string();
        if !key.is_empty() {
            dict.insert(key, value);
        }
    }
    dict
}

/// `HANDLENATECONTROL` (72697–72711): the NATE crafting controls are enabled
/// when either native-region checkbox is ticked.
pub fn nate_controls_enabled(trelawney: bool, arctic: bool) -> bool {
    trelawney || arctic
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

/// `GETOBJECTPERCENT`/`GETOBJECTREPLACE` dialog state.  The native dialogs are
/// GUI-only; this models their `ByRef` result variables.
///
/// `GETOBJECTPERCENT($XTEXT, $PARENT, ByRef $DEFOBJ, ByRef $DEFPERCENT,
/// $SHOW_PERCENT)` (55646–55711) returns the selected object GUID (empty on
/// cancel) and leaves the percent input in `DEFPERCENT`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ObjectPercent {
    /// Selected object GUID (`$DID`).
    pub object: String,
    /// Percent/value text (`$DPERCENT`).
    pub percent: String,
    /// Whether the dialog shows the `%` suffix (`$SHOW_PERCENT`).
    pub show_percent: bool,
}

impl ObjectPercent {
    /// Construct dialog state from the two `ByRef` values.
    pub fn new(object: impl Into<String>, percent: impl Into<String>, show_percent: bool) -> Self {
        Self {
            object: object.into(),
            percent: percent.into(),
            show_percent,
        }
    }

    /// `OK` button handler: updates both `ByRef` values and returns the
    /// selected object (`$RET`); an empty object is a cancelled result.
    pub fn confirm(&self) -> Option<Self> {
        if self.object.trim().is_empty() {
            None
        } else {
            Some(self.clone())
        }
    }

    /// Apply the `GETOBJECTPERCENT` result to a `craftable_item`-style row:
    /// the GUID column is replaced by `object` and the amount column by
    /// `percent`.
    pub fn apply_to_craft_row(&self, row: &mut CraftableCost) {
        row.product = Some(self.object.clone());
        row.amount = Some(self.percent.clone());
    }

    /// Apply the `GETOBJECTPERCENT` result to a `GoodConsumptionUpgrade` row
    /// (`LNEEDBONUS`): product GUID and percent.
    pub fn apply_to_good_consumption_row(&self, row: &mut GoodConsumption) {
        row.provided_need = Some(self.object.clone());
        row.amount_in_percent = Some(self.percent.clone());
    }
}

/// `GETOBJECTREPLACE($XTEXT, $PARENT, ByRef $DEFSRC, ByRef $DEFDST)`
/// (55712–55785) dialog state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ObjectReplace {
    /// `$DEFSRC` / `$DID1` — the object being replaced.
    pub source: String,
    /// `$DEFDST` / `$DID2` — the replacement object.
    pub target: String,
}

impl ObjectReplace {
    /// Construct dialog state.
    pub fn new(source: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
        }
    }

    /// `OK` button handler: returns `$DID1 & ";" & $DID2` when `$DID1` is
    /// non-empty, otherwise `None` (the original returned `""` on cancel and
    /// `$RET` was checked with `<> ""` by callers).
    pub fn confirm(&self) -> Option<Self> {
        if self.source.trim().is_empty() {
            None
        } else {
            Some(self.clone())
        }
    }

    /// `$RET = $DID1 & ";" & $DID2`.
    pub fn to_semicolon_string(&self) -> String {
        format!("{};{}", self.source, self.target)
    }

    /// Parse a `"src;dst"` return value produced by [`Self::to_semicolon_string`].
    pub fn parse(value: &str) -> Option<Self> {
        let (source, target) = value.split_once(';')?;
        if source.trim().is_empty() {
            return None;
        }
        Some(Self::new(source.trim(), target.trim()))
    }

    /// Apply the dialog result to a `FactoryUpgrade/ReplaceInputs` row.
    pub fn apply_to_replace_input(&self, row: &mut ReplaceInput) {
        row.old_input = Some(self.source.clone());
        row.new_input = Some(self.target.clone());
    }
}

/// One `ExpeditionAttributes/Item` entry (61446–61470).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExpeditionAttribute {
    /// `Attribute` text (e.g. `Might`, `PerkMale`); `None` for an incomplete
    /// trailing `<Item/>`.
    pub attribute: Option<String>,
    /// `Amount` text; `None` when the source item had no `<Amount>` (e.g.
    /// TradeShip 100438 `Might`).  Kept missing instead of being shifted.
    pub amount: Option<String>,
}

/// `ExpeditionAttribute` section shared by Item and Vehicle editors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExpeditionFields {
    /// `BaseMorale`.
    pub base_morale: Option<String>,
    /// `ExpeditionAttributes/Item` list in document order.
    pub attributes: Vec<ExpeditionAttribute>,
    /// `ItemDifficulties` (e.g. `Easy;Average`).  Legacy save always wrote
    /// `Hard`; the port preserves and only writes when changed.
    pub item_difficulties: Option<String>,
    /// `FluffText` GUID.  Legacy save always wrote the description GUID.
    pub fluff_text: Option<String>,
}

impl ExpeditionFields {
    /// Read the standard `Values/ExpeditionAttribute` section.
    pub fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "ExpeditionAttribute") else {
            return out;
        };
        out.base_morale = leaf_value(doc, section, "BaseMorale");
        out.item_difficulties = leaf_value(doc, section, "ItemDifficulties");
        out.fluff_text = leaf_value(doc, section, "FluffText");
        if let Some(list) = doc.child(section, "ExpeditionAttributes") {
            for item in doc.children_named(list, "Item") {
                let attribute = leaf_value(doc, item, "Attribute");
                let amount = leaf_value(doc, item, "Amount");
                if attribute.is_none() && amount.is_none() {
                    // Empty trailing `<Item/>` placeholders are not data.
                    continue;
                }
                out.attributes
                    .push(ExpeditionAttribute { attribute, amount });
            }
        }
        out
    }

    /// Display text for each attribute (`XMLREADEXPEDITION` 61463–61467):
    /// known attributes map to their display name, unknown ones render as
    /// `<<GUID>>`.
    pub fn display_attributes<F: Fn(&str) -> Option<String>>(
        &self,
        name_of: F,
    ) -> Vec<(String, String)> {
        self.attributes
            .iter()
            .filter_map(|entry| {
                let attribute = entry.attribute.as_deref()?;
                let display = match name_of(attribute) {
                    Some(name) if !name.is_empty() => name,
                    _ => format!("<<{attribute}>>"),
                };
                Some((display, entry.amount.clone().unwrap_or_default()))
            })
            .collect()
    }

    /// Return the first six attribute slots in the GUI's fixed six-row form
    /// (values beyond six are preserved in the model but are not editable).
    pub fn six_slots(&self) -> Vec<Option<ExpeditionAttribute>> {
        (0..6)
            .map(|idx| self.attributes.get(idx).cloned())
            .collect()
    }

    fn is_empty(&self) -> bool {
        self.base_morale.is_none()
            && self.attributes.is_empty()
            && self.item_difficulties.is_none()
            && self.fluff_text.is_none()
    }

    fn patch(
        &self,
        baseline: &Self,
        doc: &mut Document,
        values: NodeId,
        is_new: bool,
    ) -> EditorResult<bool> {
        let mut changed = false;
        if self == baseline {
            return Ok(false);
        }
        // BaseMorale
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "BaseMorale",
            &self.base_morale,
            &baseline.base_morale,
        )?;
        // Attribute list
        if self.attributes != baseline.attributes {
            // Slots without an amount are not written (56645, 59535).
            let list: Vec<(Option<&str>, Option<&str>)> = self
                .attributes
                .iter()
                .filter(|a| a.amount.as_deref().map_or(0, autoit_int) != 0)
                .map(|a| (a.attribute.as_deref(), a.amount.as_deref()))
                .collect();
            rebuild_item_list(
                doc,
                values,
                &["ExpeditionAttribute", "ExpeditionAttributes"],
                list.is_empty(),
                |doc, parent| {
                    for (attribute, amount) in &list {
                        let item = append_child(doc, parent, "Item")?;
                        if let Some(attribute) = attribute {
                            append_leaf(doc, item, "Attribute", attribute)?;
                        }
                        if let Some(amount) = amount {
                            append_leaf(doc, item, "Amount", amount)?;
                        }
                    }
                    Ok(())
                },
            )?;
            changed = true;
        }
        // ItemDifficulties / FluffText: preserve existing values.  On new
        // assets the legacy defaults (Hard, description GUID) are written by
        // the caller setting them in the model or by `new()`; absent values
        // are not injected into existing assets.
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "ItemDifficulties",
            &self.item_difficulties,
            &baseline.item_difficulties,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "FluffText",
            &self.fluff_text,
            &baseline.fluff_text,
        )?;
        if is_new && self.is_empty() && baseline.is_empty() {
            return Ok(changed);
        }
        Ok(changed)
    }
}

/// `SETEXPEDITION` result: the chosen attribute key and its default amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExpeditionSelection {
    /// Attribute key stored in `ExpeditionAttributes/Item/Attribute`.
    pub attribute: String,
    /// `1` when the key contains `perk`, otherwise `15` (49328–49332).
    pub amount: String,
}

/// Resolve a `SETEXPEDITION` dialog choice (49320–49334).
///
/// `reverse` maps the dialog's display/GUID text to the XML attribute key
/// (the original `$ODICTEXP`).  The amount is `1` for keys containing `perk`
/// (case-insensitive, as AutoIt `StringInStr` defaults to case-insensitive)
/// and `15` otherwise.
pub fn resolve_expedition_selection(
    selected: &str,
    reverse: &BTreeMap<String, String>,
) -> Option<ExpeditionSelection> {
    let selected = selected.trim();
    if selected.is_empty() {
        return None;
    }
    let attribute = reverse
        .get(selected)
        .cloned()
        .unwrap_or_else(|| selected.to_string());
    let amount = if attribute.to_lowercase().contains("perk") {
        "1"
    } else {
        "15"
    };
    Some(ExpeditionSelection {
        attribute,
        amount: amount.to_string(),
    })
}

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

/// Build a new child element with optional text and append it.
fn append_child(doc: &mut Document, parent: NodeId, name: &str) -> EditorResult<NodeId> {
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

/// Build a new child element with text (if non-empty) and append it.
fn append_leaf(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> EditorResult<NodeId> {
    let node = append_child(doc, parent, name)?;
    if !value.is_empty() {
        doc.set_text_content(node, value)?;
    }
    Ok(node)
}

/// Find or create the direct child `name`.
fn ensure_child(doc: &mut Document, parent: NodeId, name: &str) -> EditorResult<NodeId> {
    if let Some(node) = doc.child(parent, name) {
        return Ok(node);
    }
    append_child(doc, parent, name)
}

/// Walk direct children by name.
fn walk_path(doc: &Document, mut node: NodeId, path: &[&str]) -> Option<NodeId> {
    for segment in path {
        node = doc.child(node, segment)?;
    }
    Some(node)
}

/// Find or create a nested path below `root`.
fn ensure_path(doc: &mut Document, root: NodeId, path: &[&str]) -> EditorResult<NodeId> {
    let mut node = root;
    for segment in path {
        node = ensure_child(doc, node, segment)?;
    }
    Ok(node)
}

/// Trimmed text of the first direct child `name`, treating empty as absent.
fn leaf_value(doc: &Document, parent: NodeId, name: &str) -> Option<String> {
    let node = doc.child(parent, name)?;
    let text = doc.text_content(node)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Trimmed text at a nested path, treating empty as absent.
fn path_value(doc: &Document, root: NodeId, path: &[&str]) -> Option<String> {
    let node = walk_path(doc, root, path)?;
    let text = doc.text_content(node)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Find the `<Values>` child of an asset.
fn values_of(doc: &Document, asset: NodeId) -> Option<NodeId> {
    doc.child(asset, "Values")
}

/// Find an `<Asset>` by its `Values/Standard/GUID`.
fn find_asset_node(doc: &Document, guid: &str) -> Option<NodeId> {
    for root in doc.root_elements() {
        if doc.name(root) == Some("Asset") && asset_guid(doc, root).as_deref() == Some(guid) {
            return Some(root);
        }
        for node in doc.descendants_named(root, "Asset") {
            if asset_guid(doc, node).as_deref() == Some(guid) {
                return Some(node);
            }
        }
    }
    None
}

/// Public lookup of an `<Asset>` node by its `Values/Standard/GUID`.
pub fn find_asset(doc: &Document, guid: &str) -> Option<NodeId> {
    find_asset_node(doc, guid)
}

/// Template name of an `<Asset>` node.
pub fn asset_template_name(doc: &Document, asset: NodeId) -> Option<String> {
    asset_template(doc, asset)
}

/// `Values/Standard/GUID` of an `<Asset>` node.
pub fn asset_guid_value(doc: &Document, asset: NodeId) -> Option<String> {
    asset_guid(doc, asset)
}

/// `<Values>` child of an `<Asset>` node.
pub fn values_node(doc: &Document, asset: NodeId) -> Option<NodeId> {
    values_of(doc, asset)
}

/// GUID of an asset node.
fn asset_guid(doc: &Document, asset: NodeId) -> Option<String> {
    path_value(doc, asset, &["Values", "Standard", "GUID"])
}

/// Template of an asset node.
fn asset_template(doc: &Document, asset: NodeId) -> Option<String> {
    leaf_value(doc, asset, "Template")
}

/// Create a detached minimal `<Asset>` document shell.
fn asset_shell(guid: &str, template: &str, standard: &StandardFields) -> EditorResult<Document> {
    let mut xml = String::from("<Asset><Template>");
    xml.push_str(&escape_xml_text(template));
    xml.push_str("</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    if let Some(name) = &standard.name {
        xml.push_str(&format!("<Name>{}</Name>", escape_xml_text(name)));
    }
    if let Some(icon) = &standard.icon_filename {
        xml.push_str(&format!(
            "<IconFilename>{}</IconFilename>",
            escape_xml_text(icon)
        ));
    }
    if let Some(info) = &standard.info_description {
        xml.push_str(&format!(
            "<InfoDescription>{}</InfoDescription>",
            escape_xml_text(info)
        ));
    }
    xml.push_str("</Standard></Values></Asset>");
    Document::parse(&xml).map_err(EditorObjectError::from)
}

/// Escape XML text for the few places where we build small fragments.
fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape an XML attribute value.
fn escape_xml_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Remove every direct child element named `name` from `parent`.
fn remove_children_named(doc: &mut Document, parent: NodeId, name: &str) {
    let ids: Vec<NodeId> = doc.children_named(parent, name).collect();
    for id in ids {
        let _ = doc.remove(id);
    }
}

/// Whether an element can be pruned: no attributes, no element/comment/PI/CDATA
/// children and only whitespace text.
fn is_prunable_wrapper(doc: &Document, node: NodeId) -> bool {
    if doc.node_kind(node) != Some(NodeKind::Element) {
        return false;
    }
    if !doc.attrs(node).is_empty() {
        return false;
    }
    for child in doc.children(node) {
        match doc.node_kind(child) {
            Some(NodeKind::Text) => {
                if !doc
                    .text_content(child)
                    .map(|t| t.trim().is_empty())
                    .unwrap_or(true)
                {
                    return false;
                }
            }
            Some(NodeKind::Comment) | Some(NodeKind::ProcessingInstruction) => return false,
            Some(NodeKind::Element) | Some(NodeKind::CData) => return false,
            _ => return false,
        }
    }
    true
}

/// Remove empty wrapper elements that became empty after a leaf was deleted.
/// Stops before the section root (a direct child of `Values`) so empty
/// top-level sections such as `<DivingBellUpgrade/>` stay in place like the
/// real data.
fn prune_empty_wrappers(doc: &mut Document, values: NodeId, start: Option<NodeId>) {
    let mut current = start;
    while let Some(node) = current {
        if node == values || doc.parent(node) == Some(values) {
            break;
        }
        if !is_prunable_wrapper(doc, node) {
            break;
        }
        let parent = doc.parent(node);
        if doc.remove(node).is_err() {
            break;
        }
        current = parent;
    }
}

/// Find the existing container at `path` below `values`.
fn existing_container(doc: &Document, values: NodeId, path: &[&str]) -> Option<NodeId> {
    walk_path(doc, values, path)
}

/// Remove the container at `path` if present and prune now-empty wrappers.
fn remove_container(doc: &mut Document, values: NodeId, path: &[&str]) {
    if let Some(node) = existing_container(doc, values, path) {
        let parent = doc.parent(node);
        let _ = doc.remove(node);
        prune_empty_wrappers(doc, values, parent);
    }
}

/// Set or clear a plain leaf field under `path` below `values` (relative to
/// `Values`).  Returns `true` when the DOM changed.
fn patch_text(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: &Option<String>,
    baseline: &Option<String>,
) -> EditorResult<bool> {
    let normalized_current = normalize_opt(current);
    let normalized_base = normalize_opt(baseline);
    if normalized_current == normalized_base {
        return Ok(false);
    }
    match normalized_current {
        None => {
            if let Some(parent) = existing_container(doc, values, path) {
                let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
                for target in targets {
                    doc.remove(target)?;
                }
                prune_empty_wrappers(doc, values, Some(parent));
            }
            Ok(true)
        }
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            let node = if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, &value)?;
                existing
            } else {
                let node = append_child(doc, parent, field)?;
                doc.set_text_content(node, &value)?;
                node
            };
            let _ = node;
            Ok(true)
        }
    }
}

/// Normalize an optional field: empty/whitespace-only becomes `None`.
fn normalize_opt(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Set or clear a `Value`/`Percental` pair under `path` below `values`.
///
/// `ensure_percental`: when the field is written, also ensure
/// `<Percental>1</Percental>` (the legacy save code for this field).  When the
/// field is cleared, the sibling `Percental` is removed as well and the empty
/// wrapper pruned.
fn patch_percental(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: &Option<String>,
    baseline: &Option<String>,
    ensure_percental: bool,
) -> EditorResult<bool> {
    let normalized_current = normalize_opt(current);
    let normalized_base = normalize_opt(baseline);
    if normalized_current == normalized_base {
        return Ok(false);
    }
    match normalized_current {
        None => {
            if let Some(parent) = existing_container(doc, values, path) {
                let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
                for target in targets {
                    doc.remove(target)?;
                }
                if ensure_percental {
                    let percentals: Vec<NodeId> = doc.children_named(parent, "Percental").collect();
                    for target in percentals {
                        doc.remove(target)?;
                    }
                }
                prune_empty_wrappers(doc, values, Some(parent));
            }
            Ok(true)
        }
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, &value)?;
            } else {
                let node = append_child(doc, parent, field)?;
                doc.set_text_content(node, &value)?;
            }
            if ensure_percental {
                if let Some(existing) = doc.child(parent, "Percental") {
                    doc.set_text_content(existing, "1")?;
                } else {
                    append_leaf(doc, parent, "Percental", "1")?;
                }
            }
            Ok(true)
        }
    }
}

/// Boolean leaf field written as `1`/`0` (or with a custom true value).
#[allow(clippy::too_many_arguments)]
fn patch_bool(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: bool,
    baseline: bool,
    true_value: &str,
    false_is_removal: bool,
) -> EditorResult<bool> {
    if current == baseline {
        return Ok(false);
    }
    if current {
        let parent = ensure_path(doc, values, path)?;
        if let Some(existing) = doc.child(parent, field) {
            doc.set_text_content(existing, true_value)?;
        } else {
            append_leaf(doc, parent, field, true_value)?;
        }
    } else if false_is_removal {
        if let Some(parent) = existing_container(doc, values, path) {
            let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
            for target in targets {
                doc.remove(target)?;
            }
            prune_empty_wrappers(doc, values, Some(parent));
        }
    } else {
        let parent = ensure_path(doc, values, path)?;
        if let Some(existing) = doc.child(parent, field) {
            doc.set_text_content(existing, "0")?;
        } else {
            append_leaf(doc, parent, field, "0")?;
        }
    }
    Ok(true)
}

/// Rebuild the `<Item>` list under `path` when the typed list changed.
///
/// Existing `<Item>` children are removed and the closure appends new ones
/// into the (reused, if present) container.  Other children/comments of the
/// container are left alone.  When `list_is_empty` and the container existed,
/// the container itself is removed unless `keep_container` is set.
fn rebuild_item_list<F>(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    list_is_empty: bool,
    build: F,
) -> EditorResult<()>
where
    F: FnOnce(&mut Document, NodeId) -> EditorResult<()>,
{
    let existing = existing_container(doc, values, path);
    if list_is_empty {
        if existing.is_some() {
            remove_container(doc, values, path);
        }
        return Ok(());
    }
    let container = match existing {
        Some(node) => node,
        None => ensure_path(doc, values, path)?,
    };
    remove_children_named(doc, container, "Item");
    build(doc, container)?;
    Ok(())
}

/// Rebuild a container with a custom child name (`CraftingCosts`/`AssemblyOptions`
/// both use `Item`, `PublicServiceOutputs` too).
fn rebuild_named_list<F>(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    child_name: &str,
    list_is_empty: bool,
    build: F,
) -> EditorResult<()>
where
    F: FnOnce(&mut Document, NodeId) -> EditorResult<()>,
{
    let existing = existing_container(doc, values, path);
    if list_is_empty {
        if existing.is_some() {
            remove_container(doc, values, path);
        }
        return Ok(());
    }
    let container = match existing {
        Some(node) => node,
        None => ensure_path(doc, values, path)?,
    };
    remove_children_named(doc, container, child_name);
    build(doc, container)?;
    Ok(())
}

/// Ensure a section container exists (used when writing a leaf into it).
fn ensure_section(doc: &mut Document, values: NodeId, name: &str) -> EditorResult<NodeId> {
    ensure_child(doc, values, name)
}

/// Read an item list (`<Item>` children) with a closure extracting its fields.
fn read_item_list<T, F>(doc: &Document, values: NodeId, path: &[&str], mut extract: F) -> Vec<T>
where
    F: FnMut(&Document, NodeId) -> Option<T>,
{
    let Some(container) = walk_path(doc, values, path) else {
        return Vec::new();
    };
    doc.children_named(container, "Item")
        .filter_map(|item| extract(doc, item))
        .collect()
}

/// Read a `Value` leaf inside `path`, optionally scaling when `Percental != 1`.
fn read_value_with_percental(
    doc: &Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    scale: bool,
) -> Option<String> {
    let node = walk_path(doc, values, path)?;
    let value = leaf_value(doc, node, field)?;
    if scale {
        let percental = leaf_value(doc, node, "Percental");
        scale_if_not_percental(&value, percental.as_deref())
    } else {
        Some(value)
    }
}

// ---------------------------------------------------------------------------
// Standard fields
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// ModOp request plan
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Item editor
// ---------------------------------------------------------------------------

/// `Values/Item` fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemFields {
    /// `MaxStackSize`.
    pub max_stack_size: Option<String>,
    /// `Rarity` (`Common`/`Uncommon`/`Rare`/`Epic`/`Legendary`).
    pub rarity: Option<String>,
    /// `ItemType` (e.g. `Specialist`, `Normal`).
    pub item_type: Option<String>,
    /// `Allocation` (e.g. `GuildHouse`, `Ship`, `TownHall`).
    pub allocation: Option<String>,
    /// `TradePrice`.
    pub trade_price: Option<String>,
}

/// Effective default allocation chosen by `LOADITEMXML_INTERNAL` (49477–49490)
/// before `Item/Allocation` overrides it.
pub fn default_allocation_for_template(template: &str) -> Option<&'static str> {
    match template {
        "ItemSpecialAction" | "ShipSpecialist" | "VehicleItem" => Some("Ship"),
        "GuildhouseItem" => Some("Guildhouse"),
        "HarborOfficeItem" => Some("HarborOffice"),
        "TownhallItem" => Some("Townhall"),
        _ => None,
    }
}

/// `Values/ItemAction` fields (only saved for `ItemSpecialAction`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemActionFields {
    /// `ActiveBuff` GUID.
    pub active_buff: Option<String>,
    /// `ItemAction` (e.g. `SHIELD`).
    pub item_action: Option<String>,
    /// `ActionTarget` GUID (legacy saver wrongly wrote `ItemTarget`).
    pub action_target: Option<String>,
    /// `ActionScope` (legacy saver wrongly wrote `ItemScope`).
    pub action_scope: Option<String>,
    /// `IsDestroyedAfterCooldown` (`1`/`0`).
    pub is_destroyed_after_cooldown: bool,
    /// `CanEndItemAction` (`1`/`0`).
    pub can_end_item_action: bool,
    /// `StopMovementOnInteraction` (`1`/`0`).
    pub stop_movement_on_interaction: bool,
    /// `Charges`.
    pub charges: Option<String>,
    /// `ActionDuration` in the GUI's `m:ss` form (`SECTOMIN(ms/1000)`).
    pub action_duration: Option<String>,
    /// `ActionCooldown` in the GUI's `m:ss` form.
    pub action_cooldown: Option<String>,
    /// `ActionDistance`.
    pub action_distance: Option<String>,
}

impl ItemActionFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(section) = doc.child(values, "ItemAction") else {
            return Self::default();
        };
        let bool_of = |name: &str| {
            leaf_value(doc, section, name)
                .map(|value| autoit_int(&value) != 0)
                .unwrap_or(false)
        };
        Self {
            active_buff: leaf_value(doc, section, "ActiveBuff"),
            item_action: leaf_value(doc, section, "ItemAction"),
            action_target: leaf_value(doc, section, "ActionTarget"),
            action_scope: leaf_value(doc, section, "ActionScope"),
            is_destroyed_after_cooldown: bool_of("IsDestroyedAfterCooldown"),
            can_end_item_action: bool_of("CanEndItemAction"),
            stop_movement_on_interaction: bool_of("StopMovementOnInteraction"),
            charges: leaf_value(doc, section, "Charges"),
            action_duration: leaf_value(doc, section, "ActionDuration")
                .and_then(|ms| ms_to_minutes_seconds(&ms)),
            action_cooldown: leaf_value(doc, section, "ActionCooldown")
                .and_then(|ms| ms_to_minutes_seconds(&ms)),
            action_distance: leaf_value(doc, section, "ActionDistance"),
        }
    }
}

/// `Values/FactoryUpgrade/AdditionalOutput/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AdditionalOutput {
    /// `Product` (empty for the boost entry that uses
    /// `ForceProductSameAsFactoryOutput`).
    pub product: Option<String>,
    /// `ForceProductSameAsFactoryOutput` presence (`"1"`).
    pub force_same_as_factory_output: bool,
    /// `AdditionalOutputCycle`.
    pub additional_output_cycle: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
}

impl AdditionalOutput {
    /// Whether this is the "boost output" entry bound to the GUI's
    /// amount/ratio fields (56435–56440).
    pub fn is_boost(&self) -> bool {
        self.force_same_as_factory_output
    }
}

/// `Values/FactoryUpgrade/ReplaceInputs/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReplaceInput {
    /// `OldInput`.
    pub old_input: Option<String>,
    /// `NewInput`.
    pub new_input: Option<String>,
}

/// `Values/FactoryUpgrade/InputAmountUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InputAmount {
    /// `Product`.
    pub product: Option<String>,
    /// `Amount` (negative means removal, 56588–56594 / 49696–49705).
    pub amount: Option<String>,
}

/// `Values/FactoryUpgrade` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryUpgrade {
    /// `ProductivityUpgrade/Value` (percent).
    pub productivity: Option<String>,
    /// `ReplaceInputs/Item`.
    pub replace_inputs: Vec<ReplaceInput>,
    /// `InputAmountUpgrade/Item`.
    pub input_amounts: Vec<InputAmount>,
    /// `AdditionalOutput/Item`, in document order (boost + regular).
    pub additional_outputs: Vec<AdditionalOutput>,
    /// `NeededAreaPercentUpgrade/Value` (no `Percental` sibling).
    pub needed_area_percent: Option<String>,
    /// `AddedFertility` GUID.
    pub added_fertility: Option<String>,
}

impl FactoryUpgrade {
    /// First boost output entry (`ForceProductSameAsFactoryOutput`).
    pub fn boost_output(&self) -> Option<&AdditionalOutput> {
        self.additional_outputs
            .iter()
            .find(|entry| entry.is_boost())
    }

    /// Set or replace the boost output entry, keeping regular outputs.  This
    /// mirrors the GUI's amount/ratio pair (56431–56440).
    pub fn set_boost_output(&mut self, amount: Option<String>, cycle: Option<String>) {
        self.additional_outputs.retain(|entry| !entry.is_boost());
        if let (Some(amount), Some(cycle)) = (amount, cycle) {
            self.additional_outputs.insert(
                0,
                AdditionalOutput {
                    product: None,
                    force_same_as_factory_output: true,
                    additional_output_cycle: Some(cycle),
                    amount: Some(amount),
                },
            );
        }
    }

    /// Regular (product-bearing) additional outputs.
    pub fn regular_outputs(&self) -> impl Iterator<Item = &AdditionalOutput> {
        self.additional_outputs
            .iter()
            .filter(|entry| !entry.is_boost())
    }
}

/// `Values/DivingBellUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DivingBellUpgrade {
    /// `RarityWeightUpgrade/{Uncommon,Rare,Epic,Legendary}/AdditionalWeight`.
    pub rarity_uncommon: Option<String>,
    /// Rare rarity weight.
    pub rarity_rare: Option<String>,
    /// Epic rarity weight.
    pub rarity_epic: Option<String>,
    /// Legendary rarity weight.
    pub rarity_legendary: Option<String>,
    /// `AllocationWeightUpgrade/GuildHouse/AdditionalWeight`.
    pub allocation_guild_house: Option<String>,
    /// TownHall allocation weight.
    pub allocation_town_hall: Option<String>,
    /// HarborOffice allocation weight.
    pub allocation_harbor_office: Option<String>,
    /// Ship allocation weight.
    pub allocation_ship: Option<String>,
    /// SailShip allocation weight.
    pub allocation_sail_ship: Option<String>,
    /// SteamShip allocation weight.
    pub allocation_steam_ship: Option<String>,
    /// Warship allocation weight.
    pub allocation_warship: Option<String>,
    /// Tradeship allocation weight.
    pub allocation_tradeship: Option<String>,
    /// Museum allocation weight.
    pub allocation_museum: Option<String>,
    /// Zoo allocation weight.
    pub allocation_zoo: Option<String>,
    /// `ScrapAmountLevelUpgrade/Value`.
    pub scrap_amount_level: Option<String>,
}

impl DivingBellUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "DivingBellUpgrade") else {
            return out;
        };
        let read = |path: &[&str], field: &str| -> Option<String> {
            let node = walk_path(doc, section, path)?;
            leaf_value(doc, node, field)
        };
        out.rarity_uncommon = read(&["RarityWeightUpgrade", "Uncommon"], "AdditionalWeight");
        out.rarity_rare = read(&["RarityWeightUpgrade", "Rare"], "AdditionalWeight");
        out.rarity_epic = read(&["RarityWeightUpgrade", "Epic"], "AdditionalWeight");
        out.rarity_legendary = read(&["RarityWeightUpgrade", "Legendary"], "AdditionalWeight");
        out.allocation_guild_house = read(
            &["AllocationWeightUpgrade", "GuildHouse"],
            "AdditionalWeight",
        );
        out.allocation_town_hall =
            read(&["AllocationWeightUpgrade", "TownHall"], "AdditionalWeight");
        out.allocation_harbor_office = read(
            &["AllocationWeightUpgrade", "HarborOffice"],
            "AdditionalWeight",
        );
        out.allocation_ship = read(&["AllocationWeightUpgrade", "Ship"], "AdditionalWeight");
        out.allocation_sail_ship =
            read(&["AllocationWeightUpgrade", "SailShip"], "AdditionalWeight");
        out.allocation_steam_ship = read(
            &["AllocationWeightUpgrade", "SteamShip"],
            "AdditionalWeight",
        );
        out.allocation_warship = read(&["AllocationWeightUpgrade", "Warship"], "AdditionalWeight");
        out.allocation_tradeship = read(
            &["AllocationWeightUpgrade", "Tradeship"],
            "AdditionalWeight",
        );
        out.allocation_museum = read(&["AllocationWeightUpgrade", "Museum"], "AdditionalWeight");
        out.allocation_zoo = read(&["AllocationWeightUpgrade", "Zoo"], "AdditionalWeight");
        out.scrap_amount_level = read(&["ScrapAmountLevelUpgrade"], "Value");
        out
    }
}

/// `Values/ResidenceUpgrade/NeedProvideNeedUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NeedProvideNeed {
    /// `ProvidedNeed` GUID.
    pub provided_need: Option<String>,
    /// `SubstituteNeed` GUID.
    pub substitute_need: Option<String>,
}

/// `Values/ResidenceUpgrade/GoodConsumptionUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GoodConsumption {
    /// `ProvidedNeed` GUID.
    pub provided_need: Option<String>,
    /// `AmountInPercent`.
    pub amount_in_percent: Option<String>,
}

/// `Values/ResidenceUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResidenceUpgrade {
    /// `AdditionalHappiness`.
    pub additional_happiness: Option<String>,
    /// `WorkforceModifierInPercent`.
    pub workforce_modifier_in_percent: Option<String>,
    /// `TaxModifierInPercent`.
    pub tax_modifier_in_percent: Option<String>,
    /// `NeedProvideNeedUpgrade/Item` list (all pairs are preserved; the old
    /// loader kept only the last pair in two scalar controls).
    pub need_provides: Vec<NeedProvideNeed>,
    /// `GoodConsumptionUpgrade/Item`.
    pub good_consumptions: Vec<GoodConsumption>,
}

/// `Values/PopulationUpgrade/InputBenefitModifier/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InputBenefit {
    /// `Product`.
    pub product: Option<String>,
    /// `AdditionalSupply`.
    pub additional_supply: Option<String>,
    /// `AdditionalHappiness`.
    pub additional_happiness: Option<String>,
    /// `AdditionalMoney`.
    pub additional_money: Option<String>,
    /// `AdditionalResearch`.
    pub additional_research: Option<String>,
}

/// `Values/PopulationUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PopulationUpgrade {
    /// `ResidentsUpgrade/Value` (real shape is one level, `Percental=1`).
    pub residents_upgrade: Option<String>,
    /// `StressUpgrade/Value` (`Percental=1` on save).
    pub stress_upgrade: Option<String>,
    /// `InputBenefitModifier/Item`.
    pub input_benefits: Vec<InputBenefit>,
}

/// `Values/CraftableItem/CraftingCosts/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CraftableCost {
    /// `Product`.
    pub product: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
}

/// `Values/TradeShipUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TradeShipUpgrade {
    /// `ActiveTradePriceInPercent` as displayed by the GUI: XML value minus
    /// 100 (`-15` for an XML value of `85`).  The legacy saver wrote this
    /// nested; the port writes the scalar leaf.
    pub active_trade_price_in_percent: Option<String>,
    /// `LoadingSpeedUpgrade/Value` (percent).
    pub loading_speed: Option<String>,
}

/// `Values/VehicleUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleUpgradeFields {
    /// `MaintainanceUpgrade/Value` (source spelling `Maintainance`).
    pub maintainance: Option<String>,
    /// `IgnoreDamageFactorUpgrade/Value`.
    pub ignore_damage_factor: Option<String>,
    /// `IgnoreWeightFactorUpgrade/Value`.
    pub ignore_weight_factor: Option<String>,
    /// `ForwardSpeedUpgrade/Value`.
    pub forward_speed: Option<String>,
}

/// `Values/AttackerUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AttackerUpgradeFields {
    /// `UseProjectile == "111134"` (the flame-thrower checkbox).  Other
    /// projectile values are preserved untouched.
    pub flamethrower: bool,
    /// `DamageFactor/Building/Factor`.
    pub damage_building: Option<String>,
    /// `DamageFactor/SailShip/Factor`.
    pub damage_sail_ship: Option<String>,
    /// `DamageFactor/SteamShip/Factor` (legacy saver wrote `DamageSteamShip`).
    pub damage_steam_ship: Option<String>,
    /// `AccuracyUpgrade/Value`.
    pub accuracy: Option<String>,
    /// `AttackRangeUpgrade/Value`.
    pub attack_range: Option<String>,
    /// `LineOfSightRangeUpgrade/Value`.
    pub line_of_sight_range: Option<String>,
    /// `BaseDamageUpgrade/Value`.
    pub base_damage: Option<String>,
}

/// `Values/AttackableUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AttackableUpgradeFields {
    /// `SelfHealPausedTimeIfAttackedUpgrade` present (the "Active Healing"
    /// checkbox; save writes `Value=-100`, `Percental=1`).
    pub active_healing: bool,
    /// `MaxHitpointsUpgrade/Value`.
    pub max_hitpoints: Option<String>,
    /// `SelfHealUpgrade/Value`.
    pub self_heal: Option<String>,
    /// `DamageReceiveFactor/Normal/Factor`.
    pub resist_ships: Option<String>,
    /// `DamageReceiveFactor/Torpedo/Factor`.
    pub resist_torpedo: Option<String>,
    /// `DamageReceiveFactor/Cannon/Factor`.
    pub resist_cannon: Option<String>,
    /// `DamageReceiveFactor/BigBertha/Factor`.
    pub resist_big_bertha: Option<String>,
}

/// `Values/BuildingUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildingUpgradeFields {
    /// `MaintenanceUpgrade/Value`.
    pub maintenance: Option<String>,
    /// `ResolverUnitCountUpgrade/Value` (no `Percental`).
    pub resolver_unit_count: Option<String>,
    /// `ResolverUnitDecreaseUpgrade/Value`.
    pub resolver_unit_decrease: Option<String>,
    /// `ReplacingWorkforce` GUID.
    pub replacing_workforce: Option<String>,
    /// `WorkforceAmountUpgrade/Value`.
    pub workforce_amount: Option<String>,
    /// `PublicServiceFullSatisfactionDistance/Value`.
    pub public_service_full_satisfaction_distance: Option<String>,
    /// `PublicServiceNoSatisfactionDistance/Value` (loaded separately; the
    /// legacy saver wrote the full-satisfaction value here).
    pub public_service_no_satisfaction_distance: Option<String>,
}

/// `Values/RepairCraneUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RepairCraneUpgrade {
    /// `HealRadiusUpgrade/Value`.
    pub heal_radius: Option<String>,
    /// `HealPerMinuteUpgrade/Value`.
    pub heal_per_minute: Option<String>,
    /// `HealBuildingsPerMinuteUpgrade/Value` (legacy save mirrored
    /// `heal_per_minute`; the port loads it separately and mirrors only a
    /// changed `heal_per_minute`).
    pub heal_buildings_per_minute: Option<String>,
}

/// `Values/IncidentInfluencerUpgrade` (item editor's `$INFLUENCER` array).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentInfluencerUpgrade {
    /// `RiotInfluenceUpgrade/Value` (display value; legacy load scales ×10
    /// when `Percental != 1`).
    pub riot: Option<String>,
    /// `FireInfluenceUpgrade/Value`.
    pub fire: Option<String>,
    /// `IllnessInfluenceUpgrade/Value`.
    pub illness: Option<String>,
    /// `SpecialUnitHappinessThresholdUpgrade/Value` (not scaled).
    pub special_unit_happiness_threshold: Option<String>,
}

/// `Values/IncidentInfectableUpgrade` (item editor's `$INCREASER` array).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentInfectableUpgrade {
    /// `IncidentRiotIncreaseUpgrade/Value` (display value; scaled ×10 on load
    /// when `Percental != 1`).
    pub riot: Option<String>,
    /// `IncidentFireIncreaseUpgrade/Value`.
    pub fire: Option<String>,
    /// `IncidentIllnessIncreaseUpgrade/Value`.
    pub illness: Option<String>,
    /// `IncidentArcticIllnessIncreaseUpgrade/Value`.
    pub arctic_illness: Option<String>,
    /// `IncidentExplosionIncreaseUpgrade/Value`.
    pub explosion: Option<String>,
}

/// `Values/KontorUpgrade` booleans.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct KontorUpgrade {
    /// `HappinessIgnoresMorale`.
    pub happiness_ignores_morale: bool,
    /// `BlockBuyShare`.
    pub block_buy_share: bool,
    /// `BlockHostileTakeover`.
    pub block_hostile_takeover: bool,
}

/// One entry of `RewardPool/ItemsPool` (the passive-trade pool asset).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RewardPoolItem {
    /// `ItemLink` GUID.
    pub item_link: Option<String>,
    /// `MinAmount`.
    pub min_amount: Option<String>,
    /// `MaxAmount`.
    pub max_amount: Option<String>,
    /// `Weight`.
    pub weight: Option<String>,
}

/// `Values/PassiveTradeGoodGenUpgrade` plus the referenced `RewardPool`
/// contents when loaded with [`ItemEditor::load_with_pools`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PassiveTradeGen {
    /// `GenProbability`.
    pub probability: Option<String>,
    /// `GenPool` GUID.
    pub gen_pool: Option<String>,
    /// `RewardPool/ItemsPool/Item` entries (empty unless loaded with a pool
    /// lookup or filled by the GUI).
    pub pool_items: Vec<RewardPoolItem>,
}

/// `Item`/`Vehicle` editor `ItemEffect` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemEffectFields {
    /// `EffectTargets/Item/GUID` values in document order.
    pub targets: Vec<String>,
}

/// Full typed item editor model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemModel {
    /// Assembly GUID (`Values/Standard/GUID`).
    pub guid: String,
    /// Template name (`Asset/Template`).
    pub template: String,
    /// `Standard`.
    pub standard: StandardFields,
    /// `Values/Item`.
    pub item: ItemFields,
    /// `Values/ItemAction` (saved only for `ItemSpecialAction`).
    pub item_action: ItemActionFields,
    /// `Values/DivingBellUpgrade`.
    pub diving_bell: DivingBellUpgrade,
    /// `Values/FactoryUpgrade`.
    pub factory: FactoryUpgrade,
    /// `Values/ItemEffect`.
    pub item_effect: ItemEffectFields,
    /// `Values/ExpeditionAttribute`.
    pub expedition: ExpeditionFields,
    /// `Values/ResidenceUpgrade`.
    pub residence: ResidenceUpgrade,
    /// `Values/PopulationUpgrade`.
    pub population: PopulationUpgrade,
    /// `Values/CraftableItem/CraftingCosts/Item`.
    pub crafting_costs: Vec<CraftableCost>,
    /// `Values/TradeShipUpgrade`.
    pub trade_ship: TradeShipUpgrade,
    /// `Values/VehicleUpgrade`.
    pub vehicle: VehicleUpgradeFields,
    /// `Values/AttackerUpgrade`.
    pub attacker: AttackerUpgradeFields,
    /// `Values/AttackableUpgrade`.
    pub attackable: AttackableUpgradeFields,
    /// `Values/BuildingUpgrade`.
    pub building: BuildingUpgradeFields,
    /// `Values/ModuleOwnerUpgrade/ModuleLimitPercent`.
    pub module_limit_percent: Option<String>,
    /// `Values/InfluenceSourceUpgrade/InfluenceAmounUpgrade/Value` (real
    /// schema spells it `InfluenceAmounUpgrade`).
    pub influence_amount: Option<String>,
    /// `Values/PowerplantUpgrade/IndustrializationRangeUpgrade/Value`.
    pub powerplant_industrialization_range: Option<String>,
    /// `Values/CultureUpgrade/AttractivenessUpgrade/Value` (no `Percental`).
    pub attractiveness: Option<String>,
    /// `Values/VisitorHarborUpgrade/SpawnProbabilityFactor/Value`.
    pub visitor_harbor_spawn_probability: Option<String>,
    /// `Values/KontorUpgrade`.
    pub kontor: KontorUpgrade,
    /// `Values/RepairCraneUpgrade`.
    pub repair_crane: RepairCraneUpgrade,
    /// `Values/IndustrializableUpgrade/ProvideIndustrialization` (`1`/`0`).
    pub provide_industrialization: bool,
    /// `Values/ItemContainerUpgrade/SocketCountUpgrade/Value == 1`.
    pub socket_count_upgrade: bool,
    /// `Values/HeaterUpgrade/HeatRangeUpgrade/Value`.
    pub heater_range: Option<String>,
    /// `Values/IrrigationUpgrade/PipeCapacityUpgrade/Value` (no `Percental`).
    pub irrigation_pipe_capacity: Option<String>,
    /// `Values/PierUpgrade/PierSpeedUpgrade/Value`.
    pub pier_speed: Option<String>,
    /// `Values/ShipyardUpgrade/AddAssemblyOptions/Item/NewOption` values in
    /// order (the GUI exposes the first four, 49785–49804/57115–57127).
    pub shipyard_assembly_options: Vec<String>,
    /// `Values/PassiveTradeGoodGenUpgrade`.
    pub passive_trade: Option<PassiveTradeGen>,
    /// `Values/IncidentInfluencerUpgrade`.
    pub incident_influencer: IncidentInfluencerUpgrade,
    /// `Values/IncidentInfectableUpgrade`.
    pub incident_infectable: IncidentInfectableUpgrade,
    /// Origin list rows (save-side companion ModOps; populated from the
    /// `_lAllSources` cache by the caller, not stored in the asset).
    pub origins: Vec<OriginRow>,
    /// `$CNATETRELAWNEY` — add this craftable item to the Trelawney crafter
    /// (list 77) on save.
    pub nate_trelawney: bool,
    /// `$CNATEARCTIC` — add this craftable item to the Arctic crafter
    /// (list 117422) on save.
    pub nate_arctic: bool,
    /// `$FLAGCRAFTABLE` override; when `None` it is derived from
    /// `crafting_costs.is_empty()` as the original does (57054–57055).
    pub craftable_flag: Option<bool>,
}

impl ItemModel {
    /// Empty model with AutoIt `ZEROITEM($ALL)` defaults for a brand new item
    /// (`all = true`): `Allocation=Guildhouse`, `ItemType=Specialist`,
    /// `MaxStackSize=1`, `Rarity=Common` (52718–52880).
    pub fn new_item(template: &str, guid: &str, all: bool) -> Self {
        let mut model = Self {
            guid: guid.to_string(),
            template: template.to_string(),
            ..Self::default()
        };
        if all {
            model.item.allocation = Some("Guildhouse".to_string());
            model.item.item_type = Some("Specialist".to_string());
            model.item.max_stack_size = Some("1".to_string());
            model.item.rarity = Some("Common".to_string());
        }
        model
    }

    /// Whether the model's crafting list makes the item craftable
    /// (`$FLAGCRAFTABLE`, 57053–57055).
    pub fn is_craftable(&self) -> bool {
        self.craftable_flag
            .unwrap_or(!self.crafting_costs.is_empty())
    }
}

/// `ZEROITEM($ALL = 0)` (52718–52880) as a fresh typed model.
///
/// The legacy GUI zeroing mostly clears controls; this returns the equivalent
/// empty field state plus the `$ALL` new-object defaults.  Fields the source
/// forgot to reset (`IMAXSTACK`, `INUMCARGOSLOTS`, the last two ingredient
/// controls, `IEXPBASEMORALE` in `ZEROITEM`) are deliberately always cleared
/// here so a new object can never inherit stale editor values.
pub fn zero_item(all: bool) -> ItemModel {
    ItemModel::new_item("", "", all)
}

/// Default template used when a brand-new item is created before a template
/// is chosen in the GUI (the legacy `BTTEMPLATE` must be non-empty to save;
/// 56333–56335).
pub const DEFAULT_ITEM_TEMPLATE: &str = "GuildhouseItem";

/// Editor wrapper holding the current model and its frozen load baseline.
#[derive(Debug, Clone)]
pub struct ItemEditor {
    /// Mutable editor state (exposed for the GUI).
    pub model: ItemModel,
    /// State captured at load time (or empty for a new object).
    pub baseline: ItemModel,
    /// Whether this editor was created for a new object rather than loaded.
    pub is_new: bool,
}

impl ItemEditor {
    /// Start a new item editor (`ZEROITEM($ALL=1)`); `guid` is the freshly
    /// allocated GUID and `template` the chosen template.
    pub fn new(template: &str, guid: &str) -> Self {
        let model = ItemModel::new_item(template, guid, true);
        Self {
            baseline: ItemModel::default(),
            model,
            is_new: true,
        }
    }

    /// Load an item asset by GUID (no `RewardPool` lookup; `pool_items` stays
    /// empty).
    pub fn load(doc: &Document, guid: &str) -> EditorResult<Self> {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node(doc, asset)
    }

    /// Load an item from an already-located `<Asset>` node.  This avoids the
    /// document-wide GUID search and is the entry point for bulk sweeps.
    pub fn load_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        Self::load_impl_node(doc, asset)
    }

    /// Load an item asset by GUID, resolving a `PassiveTradeGoodGenUpgrade`
    /// `GenPool` through `lookup` so the reward-pool contents can be edited.
    /// `lookup` receives the pool GUID and returns the pool's asset document.
    pub fn load_with_pools<F>(doc: &Document, guid: &str, mut lookup: F) -> EditorResult<Self>
    where
        F: FnMut(&str) -> Option<Document>,
    {
        let mut editor = Self::load(doc, guid)?;
        if let Some(passive) = &mut editor.model.passive_trade
            && let Some(pool_guid) = passive.gen_pool.clone()
            && let Some(pool_doc) = lookup(&pool_guid)
            && let Some(pool_node) = find_asset_node(&pool_doc, &pool_guid)
        {
            passive.pool_items = read_reward_pool_items(&pool_doc, pool_node);
        }
        editor.baseline = editor.model.clone();
        Ok(editor)
    }

    /// Attach the contents of the referenced `RewardPool` after
    /// [`ItemEditor::load`] (the catalog/cache layer resolves
    /// `GenPool -> RewardPool` asset; use [`read_reward_pool_items`] on that
    /// asset).  The items become part of the baseline, so an unchanged save
    /// does not rewrite the pool; editing them produces a companion
    /// `RewardPool` ModOp in [`ItemEditor::save`].
    pub fn attach_passive_pool_items(&mut self, items: Vec<RewardPoolItem>) {
        if let Some(passive) = &mut self.model.passive_trade {
            passive.pool_items = items.clone();
            if let Some(base_passive) = &mut self.baseline.passive_trade {
                base_passive.pool_items = items;
            }
        }
    }

    fn load_impl_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        let guid = asset_guid(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue("asset has no Values/Standard/GUID".to_string())
        })?;
        let template = asset_template(doc, asset)
            .ok_or_else(|| EditorObjectError::MissingTemplate(guid.clone()))?;
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {guid} has no <Values>"))
        })?;
        let mut model = ItemModel {
            guid: guid.to_string(),
            template: template.clone(),
            standard: StandardFields::from_values(doc, values),
            item: ItemFields {
                max_stack_size: path_value(doc, values, &["Item", "MaxStackSize"]),
                rarity: path_value(doc, values, &["Item", "Rarity"])
                    .or_else(|| Some("Common".to_string())),
                item_type: path_value(doc, values, &["Item", "ItemType"]),
                allocation: path_value(doc, values, &["Item", "Allocation"])
                    .or_else(|| default_allocation_for_template(&template).map(str::to_string)),
                trade_price: path_value(doc, values, &["Item", "TradePrice"]),
            },
            item_action: ItemActionFields::from_values(doc, values),
            diving_bell: DivingBellUpgrade::from_values(doc, values),
            factory: FactoryUpgrade::from_values(doc, values),
            item_effect: ItemEffectFields {
                targets: read_item_list(
                    doc,
                    values,
                    &["ItemEffect", "EffectTargets"],
                    |doc, item| leaf_value(doc, item, "GUID"),
                ),
            },
            expedition: ExpeditionFields::from_values(doc, values),
            residence: ResidenceUpgrade::from_values(doc, values),
            population: PopulationUpgrade::from_values(doc, values),
            crafting_costs: read_item_list(
                doc,
                values,
                &["CraftableItem", "CraftingCosts"],
                |doc, item| {
                    let product = leaf_value(doc, item, "Product");
                    let amount = leaf_value(doc, item, "Amount");
                    if product.is_none() && amount.is_none() {
                        None
                    } else {
                        Some(CraftableCost { product, amount })
                    }
                },
            ),
            trade_ship: TradeShipUpgrade::from_values(doc, values),
            vehicle: VehicleUpgradeFields::from_values(doc, values),
            attacker: AttackerUpgradeFields::from_values(doc, values),
            attackable: AttackableUpgradeFields::from_values(doc, values),
            building: BuildingUpgradeFields::from_values(doc, values),
            module_limit_percent: path_value(
                doc,
                values,
                &["ModuleOwnerUpgrade", "ModuleLimitPercent"],
            ),
            influence_amount: read_value_with_percental(
                doc,
                values,
                &["InfluenceSourceUpgrade", "InfluenceAmounUpgrade"],
                "Value",
                false,
            ),
            powerplant_industrialization_range: read_value_with_percental(
                doc,
                values,
                &["PowerplantUpgrade", "IndustrializationRangeUpgrade"],
                "Value",
                false,
            ),
            attractiveness: path_value(
                doc,
                values,
                &["CultureUpgrade", "AttractivenessUpgrade", "Value"],
            ),
            visitor_harbor_spawn_probability: read_value_with_percental(
                doc,
                values,
                &["VisitorHarborUpgrade", "SpawnProbabilityFactor"],
                "Value",
                false,
            ),
            kontor: KontorUpgrade::from_values(doc, values),
            repair_crane: RepairCraneUpgrade::from_values(doc, values),
            provide_industrialization: path_value(
                doc,
                values,
                &["IndustrializableUpgrade", "ProvideIndustrialization"],
            )
            .map(|v| autoit_int(&v) != 0)
            .unwrap_or(false),
            socket_count_upgrade: path_value(
                doc,
                values,
                &["ItemContainerUpgrade", "SocketCountUpgrade", "Value"],
            )
            .map(|v| autoit_int(&v) == 1)
            .unwrap_or(false),
            heater_range: read_value_with_percental(
                doc,
                values,
                &["HeaterUpgrade", "HeatRangeUpgrade"],
                "Value",
                false,
            ),
            irrigation_pipe_capacity: path_value(
                doc,
                values,
                &["IrrigationUpgrade", "PipeCapacityUpgrade", "Value"],
            ),
            pier_speed: read_value_with_percental(
                doc,
                values,
                &["PierUpgrade", "PierSpeedUpgrade"],
                "Value",
                false,
            ),
            shipyard_assembly_options: read_item_list(
                doc,
                values,
                &["ShipyardUpgrade", "AddAssemblyOptions"],
                |doc, item| leaf_value(doc, item, "NewOption"),
            ),
            passive_trade: PassiveTradeGen::from_values(doc, values),
            incident_influencer: IncidentInfluencerUpgrade::from_values(doc, values),
            incident_infectable: IncidentInfectableUpgrade::from_values(doc, values),
            origins: Vec::new(),
            nate_trelawney: false,
            nate_arctic: false,
            craftable_flag: None,
        };
        // `XGETMODELSTRING`/`IconFilename` normalisation is not applied: the
        // model keeps the real XML icon/name so an unchanged save is a no-op.
        model.craftable_flag = None;
        Ok(Self {
            baseline: model.clone(),
            model,
            is_new: false,
        })
    }

    /// `HANDLENATECONTROL` state for this item (72697–72711).
    pub fn nate_controls_enabled(&self) -> bool {
        nate_controls_enabled(self.model.nate_trelawney, self.model.nate_arctic)
    }

    /// `XMLREADEXPEDITION` display list for this item (61463–61467): unknown
    /// attributes render as `<<GUID>>`.
    pub fn expedition_display<F: Fn(&str) -> Option<String>>(
        &self,
        name_of: F,
    ) -> Vec<(String, String)> {
        self.model.expedition.display_attributes(name_of)
    }

    /// Whether saving would change anything (asset or companion plan).
    pub fn is_dirty(&self) -> bool {
        self.model != self.baseline
    }

    /// Save to the asset identified by `model.guid` in `doc` and refresh the
    /// baseline.  A no-op when nothing changed.
    pub fn save(
        &mut self,
        doc: &mut Document,
        options: &ItemSaveOptions,
    ) -> EditorResult<ItemSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new item has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let asset = find_asset_node(doc, &self.model.guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(self.model.guid.clone()))?;
        self.save_node(doc, asset, options)
    }

    /// Save to a specific `<Asset>` node (bulk sweeps / already-located node).
    pub fn save_node(
        &mut self,
        doc: &mut Document,
        asset: NodeId,
        options: &ItemSaveOptions,
    ) -> EditorResult<ItemSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new item has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {} has no <Values>", self.model.guid))
        })?;
        let dirty = self.model != self.baseline;
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_item(
            doc,
            asset,
            values,
            &snapshot,
            &self.baseline,
            options,
            &mut working,
        )?;
        self.model = working;
        self.baseline = self.model.clone();
        report.changed = dirty;
        Ok(report)
    }

    /// Build a complete standalone `<Asset>` document for a new item and
    /// apply every field of the model.  `standard.name` must be set; the
    /// caller allocates the assembly GUID, `InfoDescription` GUID and any
    /// passive-pool GUID (legacy `GETFREEGUID`).
    pub fn render_new_asset(&mut self, options: &ItemSaveOptions) -> EditorResult<Document> {
        if self.model.guid.trim().is_empty() {
            return Err(EditorObjectError::MissingGuid("item"));
        }
        if self.model.template.trim().is_empty() {
            return Err(EditorObjectError::InvalidValue(
                "item template is required (56333-56335)".to_string(),
            ));
        }
        let clean_name = self
            .model
            .standard
            .name
            .as_deref()
            .map(|name| clean_string(name, 1));
        let mut shell_standard = self.model.standard.clone();
        if let Some(name) = clean_name {
            shell_standard.name = Some(name);
        }
        if shell_standard.icon_filename.is_none()
            && let Some(display) = &self.model.standard.name
        {
            shell_standard.icon_filename = Some(mod_icon_filename(display));
        }
        let mut doc = asset_shell(&self.model.guid, &self.model.template, &shell_standard)?;
        let asset = doc
            .root_element()
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        let values = values_of(&doc, asset)
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        // Baseline: empty except the values already materialised by the shell.
        let mut baseline = self.baseline.clone();
        baseline.guid = self.model.guid.clone();
        baseline.template = self.model.template.clone();
        baseline.standard = self.model.standard.clone();
        // New assets get the legacy `ItemDifficulties=Hard` / fluff default
        // only when the caller did not set them.
        let mut model = self.model.clone();
        if model.expedition.item_difficulties.is_none() {
            model.expedition.item_difficulties = Some("Hard".to_string());
        }
        if model.expedition.fluff_text.is_none()
            && let Some(info) = &model.standard.info_description
        {
            model.expedition.fluff_text = Some(info.clone());
        }
        // A new passive-trade pool is created through the plan when goods are
        // present; the model's GenPool is allocated inside apply.
        let snapshot = model.clone();
        let mut working = model.clone();
        let mut report = apply_item(
            &mut doc,
            asset,
            values,
            &snapshot,
            &baseline,
            options,
            &mut working,
        )?;
        report.changed = true;
        self.model = working;
        Ok(doc)
    }
}

impl PassiveTradeGen {
    fn from_values(doc: &Document, values: NodeId) -> Option<Self> {
        let section = doc.child(values, "PassiveTradeGoodGenUpgrade")?;
        Some(Self {
            probability: leaf_value(doc, section, "GenProbability"),
            gen_pool: leaf_value(doc, section, "GenPool"),
            pool_items: Vec::new(),
        })
    }
}

impl ResidenceUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "ResidenceUpgrade") else {
            return out;
        };
        out.additional_happiness = leaf_value(doc, section, "AdditionalHappiness");
        out.workforce_modifier_in_percent = leaf_value(doc, section, "WorkforceModifierInPercent");
        out.tax_modifier_in_percent = leaf_value(doc, section, "TaxModifierInPercent");
        out.need_provides = read_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "NeedProvideNeedUpgrade"],
            |doc, item| {
                let provided = leaf_value(doc, item, "ProvidedNeed");
                let substitute = leaf_value(doc, item, "SubstituteNeed");
                if provided.is_none() && substitute.is_none() {
                    None
                } else {
                    Some(NeedProvideNeed {
                        provided_need: provided,
                        substitute_need: substitute,
                    })
                }
            },
        );
        out.good_consumptions = read_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "GoodConsumptionUpgrade"],
            |doc, item| {
                let need = leaf_value(doc, item, "ProvidedNeed");
                let percent = leaf_value(doc, item, "AmountInPercent");
                if need.is_none() && percent.is_none() {
                    None
                } else {
                    Some(GoodConsumption {
                        provided_need: need,
                        amount_in_percent: percent,
                    })
                }
            },
        );
        out
    }
}

impl PopulationUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "PopulationUpgrade") else {
            return out;
        };
        out.residents_upgrade = leaf_value(
            doc,
            doc.child(section, "ResidentsUpgrade").unwrap_or(section),
            "Value",
        );
        out.stress_upgrade = leaf_value(
            doc,
            doc.child(section, "StressUpgrade").unwrap_or(section),
            "Value",
        );
        out.input_benefits = read_item_list(
            doc,
            values,
            &["PopulationUpgrade", "InputBenefitModifier"],
            |doc, item| {
                let entry = InputBenefit {
                    product: leaf_value(doc, item, "Product"),
                    additional_supply: leaf_value(doc, item, "AdditionalSupply"),
                    additional_happiness: leaf_value(doc, item, "AdditionalHappiness"),
                    additional_money: leaf_value(doc, item, "AdditionalMoney"),
                    additional_research: leaf_value(doc, item, "AdditionalResearch"),
                };
                if entry.product.is_none()
                    && entry.additional_supply.is_none()
                    && entry.additional_happiness.is_none()
                    && entry.additional_money.is_none()
                    && entry.additional_research.is_none()
                {
                    None
                } else {
                    Some(entry)
                }
            },
        );
        out
    }
}

impl FactoryUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "FactoryUpgrade") else {
            return out;
        };
        out.productivity = read_value_with_percental(
            doc,
            values,
            &["FactoryUpgrade", "ProductivityUpgrade"],
            "Value",
            false,
        );
        out.needed_area_percent = path_value(
            doc,
            values,
            &["FactoryUpgrade", "NeededAreaPercentUpgrade", "Value"],
        );
        out.added_fertility = leaf_value(doc, section, "AddedFertility");
        out.replace_inputs = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "ReplaceInputs"],
            |doc, item| {
                let old_input = leaf_value(doc, item, "OldInput");
                let new_input = leaf_value(doc, item, "NewInput");
                if old_input.is_none() && new_input.is_none() {
                    None
                } else {
                    Some(ReplaceInput {
                        old_input,
                        new_input,
                    })
                }
            },
        );
        out.input_amounts = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "InputAmountUpgrade"],
            |doc, item| {
                let product = leaf_value(doc, item, "Product");
                let amount = leaf_value(doc, item, "Amount");
                if product.is_none() && amount.is_none() {
                    None
                } else {
                    Some(InputAmount { product, amount })
                }
            },
        );
        out.additional_outputs = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "AdditionalOutput"],
            |doc, item| {
                let product = leaf_value(doc, item, "Product");
                let cycle = leaf_value(doc, item, "AdditionalOutputCycle");
                let amount = leaf_value(doc, item, "Amount");
                let force = leaf_value(doc, item, "ForceProductSameAsFactoryOutput").is_some();
                if product.is_none() && cycle.is_none() && amount.is_none() && !force {
                    None
                } else {
                    Some(AdditionalOutput {
                        product,
                        force_same_as_factory_output: force,
                        additional_output_cycle: cycle,
                        amount,
                    })
                }
            },
        );
        out
    }
}

impl TradeShipUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "TradeShipUpgrade") else {
            return out;
        };
        out.active_trade_price_in_percent = leaf_value(doc, section, "ActiveTradePriceInPercent")
            .and_then(|raw| autoit_number(&raw).map(|number| format_autoit_number(number - 100.0)));
        out.loading_speed = read_value_with_percental(
            doc,
            values,
            &["TradeShipUpgrade", "LoadingSpeedUpgrade"],
            "Value",
            false,
        );
        out
    }
}

impl VehicleUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            maintainance: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "MaintainanceUpgrade"],
                "Value",
                false,
            ),
            ignore_damage_factor: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "IgnoreDamageFactorUpgrade"],
                "Value",
                false,
            ),
            ignore_weight_factor: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "IgnoreWeightFactorUpgrade"],
                "Value",
                false,
            ),
            forward_speed: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "ForwardSpeedUpgrade"],
                "Value",
                false,
            ),
        }
    }
}

impl AttackerUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "AttackerUpgrade") else {
            return out;
        };
        out.flamethrower = leaf_value(doc, section, "UseProjectile")
            .map(|value| value == "111134")
            .unwrap_or(false);
        out.damage_building = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "Building", "Factor"],
        );
        out.damage_sail_ship = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SailShip", "Factor"],
        );
        out.damage_steam_ship = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SteamShip", "Factor"],
        );
        out.accuracy = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "AccuracyUpgrade"],
            "Value",
            false,
        );
        out.attack_range = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "AttackRangeUpgrade"],
            "Value",
            false,
        );
        out.line_of_sight_range = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "LineOfSightRangeUpgrade"],
            "Value",
            false,
        );
        out.base_damage = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "BaseDamageUpgrade"],
            "Value",
            false,
        );
        out
    }
}

impl AttackableUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "AttackableUpgrade") else {
            return out;
        };
        out.active_healing = walk_path(
            doc,
            section,
            &["SelfHealPausedTimeIfAttackedUpgrade", "Value"],
        )
        .and_then(|node| doc.text_content(node))
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
        out.max_hitpoints = path_value(
            doc,
            values,
            &["AttackableUpgrade", "MaxHitpointsUpgrade", "Value"],
        );
        out.self_heal = read_value_with_percental(
            doc,
            values,
            &["AttackableUpgrade", "SelfHealUpgrade"],
            "Value",
            false,
        );
        out.resist_ships = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Normal",
                "Factor",
            ],
        );
        out.resist_torpedo = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Torpedo",
                "Factor",
            ],
        );
        out.resist_cannon = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Cannon",
                "Factor",
            ],
        );
        out.resist_big_bertha = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "BigBertha",
                "Factor",
            ],
        );
        out
    }
}

impl BuildingUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            maintenance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "MaintenanceUpgrade"],
                "Value",
                false,
            ),
            resolver_unit_count: path_value(
                doc,
                values,
                &["BuildingUpgrade", "ResolverUnitCountUpgrade", "Value"],
            ),
            resolver_unit_decrease: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "ResolverUnitDecreaseUpgrade"],
                "Value",
                false,
            ),
            replacing_workforce: path_value(
                doc,
                values,
                &["BuildingUpgrade", "ReplacingWorkforce"],
            ),
            workforce_amount: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "WorkforceAmountUpgrade"],
                "Value",
                false,
            ),
            public_service_full_satisfaction_distance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "PublicServiceFullSatisfactionDistance"],
                "Value",
                false,
            ),
            public_service_no_satisfaction_distance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "PublicServiceNoSatisfactionDistance"],
                "Value",
                false,
            ),
        }
    }
}

impl RepairCraneUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            heal_radius: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealRadiusUpgrade"],
                "Value",
                false,
            ),
            heal_per_minute: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealPerMinuteUpgrade"],
                "Value",
                false,
            ),
            heal_buildings_per_minute: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealBuildingsPerMinuteUpgrade"],
                "Value",
                false,
            ),
        }
    }
}

impl KontorUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(section) = doc.child(values, "KontorUpgrade") else {
            return Self::default();
        };
        let checked = |name: &str| {
            leaf_value(doc, section, name)
                .map(|value| value == "1")
                .unwrap_or(false)
        };
        Self {
            happiness_ignores_morale: checked("HappinessIgnoresMorale"),
            block_buy_share: checked("BlockBuyShare"),
            block_hostile_takeover: checked("BlockHostileTakeover"),
        }
    }
}

fn read_incident_field(
    doc: &Document,
    values: NodeId,
    section: &str,
    field: &str,
    scaled: bool,
) -> Option<String> {
    let node = walk_path(doc, values, &[section, field])?;
    let raw = leaf_value(doc, node, "Value")?;
    if scaled {
        let percental = leaf_value(doc, node, "Percental");
        scale_if_not_percental(&raw, percental.as_deref())
    } else {
        Some(raw)
    }
}

impl IncidentInfluencerUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            riot: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[0],
                INFLUENCER_SCALED[0],
            ),
            fire: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[1],
                INFLUENCER_SCALED[1],
            ),
            illness: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[2],
                INFLUENCER_SCALED[2],
            ),
            special_unit_happiness_threshold: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[3],
                INFLUENCER_SCALED[3],
            ),
        }
    }
}

impl IncidentInfectableUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            riot: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[0],
                INCREASER_SCALED[0],
            ),
            fire: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[1],
                INCREASER_SCALED[1],
            ),
            illness: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[2],
                INCREASER_SCALED[2],
            ),
            arctic_illness: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[3],
                INCREASER_SCALED[3],
            ),
            explosion: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[4],
                INCREASER_SCALED[4],
            ),
        }
    }
}

/// Options for [`ItemEditor::save`]/[`ItemEditor::render_new_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemSaveOptions {
    /// Newly allocated GUID for a passive-trade `RewardPool` asset.  Required
    /// when passive-trade goods/probability create a pool that does not exist
    /// yet (`GETFREEGUID` in SAVEITEM 57069).  May be any unused mod GUID.
    pub new_pool_guid: Option<String>,
    /// Lists of the game that already contain the item.
    pub known: KnownOrigins,
}

/// Where the game itself already offers one of its own items. Those entries
/// are not added a second time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownOrigins {
    /// Reward pools (and the item's weight in them).
    pub rows: Vec<OriginRow>,
    /// Trelawney's crafting list (77).
    pub trelawney: bool,
    /// The Arctic crafting list (117422).
    pub arctic: bool,
}

/// Result of saving an item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemSaveReport {
    /// Whether the model differed from the baseline / assets were produced.
    pub changed: bool,
    /// Companion `<ModOp>` requests (origin pools, craftable regions, passive
    /// reward pool).
    pub companion_modops: Vec<ModOpRequest>,
    /// Non-fatal notes (e.g. a pool could not be regenerated).
    pub warnings: Vec<String>,
}

/// Read `RewardPool/ItemsPool/Item` entries from a pool asset node.
pub fn read_reward_pool_items(doc: &Document, asset: NodeId) -> Vec<RewardPoolItem> {
    let mut out = Vec::new();
    let Some(values) = values_of(doc, asset) else {
        return out;
    };
    let Some(pool) = doc.child(values, "RewardPool") else {
        return out;
    };
    let Some(items) = doc.child(pool, "ItemsPool") else {
        return out;
    };
    for item in doc.children_named(items, "Item") {
        let entry = RewardPoolItem {
            item_link: leaf_value(doc, item, "ItemLink"),
            min_amount: leaf_value(doc, item, "MinAmount"),
            max_amount: leaf_value(doc, item, "MaxAmount"),
            weight: leaf_value(doc, item, "Weight"),
        };
        if entry.item_link.is_some()
            || entry.min_amount.is_some()
            || entry.max_amount.is_some()
            || entry.weight.is_some()
        {
            out.push(entry);
        }
    }
    out
}

/// Build a standalone `<Asset Template="RewardPool">` document for a passive
/// trade pool (57138–57156).
///
/// Weights: loaded/preserved values are kept; for entries without a weight the
/// legacy `Int(100 / count)` is used.  `MinAmount`/`MaxAmount` default to `5`.
/// `GenerateUniqueRewards` is `0` (57156).
pub fn reward_pool_asset(guid: &str, items: &[RewardPoolItem]) -> EditorResult<Document> {
    Document::parse(&reward_pool_xml(guid, items)).map_err(EditorObjectError::from)
}

/// The raw `<Asset Template="RewardPool">` markup for a passive-trade pool
/// (used both by [`reward_pool_asset`] and the companion ModOp plan).
pub fn reward_pool_xml(guid: &str, items: &[RewardPoolItem]) -> String {
    let mut xml = String::new();
    xml.push_str("<Asset><Template>RewardPool</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    xml.push_str("<Name>reward pool</Name></Standard><RewardPool><ItemsPool>");
    let default_weight = if items.is_empty() {
        0
    } else {
        100 / items.len() as i64
    };
    for item in items {
        let Some(link) = &item.item_link else {
            continue;
        };
        xml.push_str("<Item>");
        xml.push_str(&format!("<ItemLink>{}</ItemLink>", escape_xml_text(link)));
        xml.push_str(&format!(
            "<MinAmount>{}</MinAmount>",
            escape_xml_text(item.min_amount.as_deref().unwrap_or("5"))
        ));
        xml.push_str(&format!(
            "<MaxAmount>{}</MaxAmount>",
            escape_xml_text(item.max_amount.as_deref().unwrap_or("5"))
        ));
        let weight = item
            .weight
            .clone()
            .unwrap_or_else(|| default_weight.to_string());
        xml.push_str(&format!("<Weight>{}</Weight>", escape_xml_text(&weight)));
        xml.push_str("</Item>");
    }
    xml.push_str("</ItemsPool><GenerateUniqueRewards>0</GenerateUniqueRewards></RewardPool></Values></Asset>");
    xml
}

/// Apply the item model to an existing asset node.  Shared by
/// [`ItemEditor::save`] and [`ItemEditor::render_new_asset`]; `model` may be
/// updated (new pool GUID allocation).
fn apply_item(
    doc: &mut Document,
    asset: NodeId,
    values: NodeId,
    model: &ItemModel,
    baseline: &ItemModel,
    options: &ItemSaveOptions,
    model_out: &mut ItemModel,
) -> EditorResult<ItemSaveReport> {
    let mut report = ItemSaveReport::default();
    let mut changed = false;
    let (model, baseline) = (&without_zeros(model), &without_zeros(baseline));

    // Template / GUID standard fields.  For an existing asset only patch when
    // the model changed; `render_new_asset` passes baseline values equal to
    // the shell.
    if normalize_opt(&Some(model.template.clone()))
        != normalize_opt(&Some(baseline.template.clone()))
    {
        // `Template` is a direct child of `<Asset>`.
        let template = model.template.as_str();
        if let Some(existing) = doc.child(asset, "Template") {
            doc.set_text_content(existing, template)?;
        } else {
            let node = doc.new_element("Template")?;
            doc.set_text_content(node, template)?;
            doc.prepend_child(asset, node)?;
        }
        changed = true;
    }
    if normalize_opt(&Some(model.guid.clone())) != normalize_opt(&Some(baseline.guid.clone())) {
        let guid = Some(model.guid.clone());
        let old = Some(baseline.guid.clone());
        changed |= patch_text(doc, values, &["Standard"], "GUID", &guid, &old)?;
    }
    changed |= patch_standard(doc, values, &model.standard, &baseline.standard, true)?;

    // ---- Item section -----------------------------------------------------
    {
        let cur = &model.item;
        let base = &baseline.item;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "MaxStackSize",
            &cur.max_stack_size,
            &base.max_stack_size,
        )?;
        changed |= patch_text(doc, values, &["Item"], "Rarity", &cur.rarity, &base.rarity)?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "ItemType",
            &cur.item_type,
            &base.item_type,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "Allocation",
            &cur.allocation,
            &base.allocation,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "TradePrice",
            &cur.trade_price,
            &base.trade_price,
        )?;
    }

    // ---- ItemAction (only for ItemSpecialAction) --------------------------
    if model.template == "ItemSpecialAction" {
        let cur = &model.item_action;
        let base = &baseline.item_action;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActiveBuff",
            &cur.active_buff,
            &base.active_buff,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ItemAction",
            &cur.item_action,
            &base.item_action,
        )?;
        // Fixed defect: load/schema use ActionTarget/ActionScope.
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionTarget",
            &cur.action_target,
            &base.action_target,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionScope",
            &cur.action_scope,
            &base.action_scope,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "IsDestroyedAfterCooldown",
            cur.is_destroyed_after_cooldown,
            base.is_destroyed_after_cooldown,
            "1",
            false,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "CanEndItemAction",
            cur.can_end_item_action,
            base.can_end_item_action,
            "1",
            false,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "StopMovementOnInteraction",
            cur.stop_movement_on_interaction,
            base.stop_movement_on_interaction,
            "1",
            false,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "Charges",
            &cur.charges,
            &base.charges,
        )?;
        // Fixed defect: duration is its own field (legacy used charges).
        // GUI values are `m:ss`; save as milliseconds.
        let duration = cur
            .action_duration
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        let base_duration = base
            .action_duration
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        if normalize_opt(&cur.action_duration) != normalize_opt(&base.action_duration) {
            changed |= patch_text(
                doc,
                values,
                &["ItemAction"],
                "ActionDuration",
                &duration,
                &base_duration,
            )?;
        }
        let cooldown = cur
            .action_cooldown
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        let base_cooldown = base
            .action_cooldown
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        if normalize_opt(&cur.action_cooldown) != normalize_opt(&base.action_cooldown) {
            changed |= patch_text(
                doc,
                values,
                &["ItemAction"],
                "ActionCooldown",
                &cooldown,
                &base_cooldown,
            )?;
        }
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionDistance",
            &cur.action_distance,
            &base.action_distance,
        )?;
    }

    // ---- DivingBellUpgrade ------------------------------------------------
    changed |= patch_diving_bell(doc, values, &model.diving_bell, &baseline.diving_bell)?;

    // ---- FactoryUpgrade ---------------------------------------------------
    changed |= patch_factory_upgrade(doc, values, &model.factory, &baseline.factory)?;

    // ---- ItemEffect/EffectTargets ----------------------------------------
    if model.item_effect.targets != baseline.item_effect.targets {
        let targets = &model.item_effect.targets;
        rebuild_item_list(
            doc,
            values,
            &["ItemEffect", "EffectTargets"],
            targets.is_empty(),
            |doc, parent| {
                for target in targets {
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "GUID", target)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    // ---- ExpeditionAttribute ---------------------------------------------
    changed |= model
        .expedition
        .patch(&baseline.expedition, doc, values, false)?;

    // ---- ResidenceUpgrade -------------------------------------------------
    changed |= patch_residence(doc, values, &model.residence, &baseline.residence)?;

    // ---- PopulationUpgrade ------------------------------------------------
    changed |= patch_population(doc, values, &model.population, &baseline.population)?;

    // ---- CraftableItem/CraftingCosts -------------------------------------
    if model.crafting_costs != baseline.crafting_costs {
        let costs = &model.crafting_costs;
        if costs.is_empty() {
            // Keep an empty `<CraftableItem/>` when it already existed; remove
            // only the costs list.
            if existing_container(doc, values, &["CraftableItem"]).is_some() {
                remove_container(doc, values, &["CraftableItem", "CraftingCosts"]);
            }
        } else {
            ensure_section(doc, values, "CraftableItem")?;
            rebuild_named_list(
                doc,
                values,
                &["CraftableItem", "CraftingCosts"],
                "Item",
                false,
                |doc, parent| {
                    for cost in costs {
                        let item = append_child(doc, parent, "Item")?;
                        if let Some(product) = &cost.product {
                            append_leaf(doc, item, "Product", product)?;
                        }
                        if let Some(amount) = &cost.amount {
                            append_leaf(doc, item, "Amount", amount)?;
                        }
                    }
                    Ok(())
                },
            )?;
        }
        changed = true;
    }

    // ---- TradeShipUpgrade -------------------------------------------------
    {
        let cur = &model.trade_ship;
        let base = &baseline.trade_ship;
        if normalize_opt(&cur.active_trade_price_in_percent)
            != normalize_opt(&base.active_trade_price_in_percent)
        {
            // Display value = XML - 100; write scalar leaf (fixed defect).
            let raw = normalize_opt(&cur.active_trade_price_in_percent)
                .and_then(|display| autoit_number(&display))
                .map(|number| format_autoit_number(number + 100.0));
            let base_raw = normalize_opt(&base.active_trade_price_in_percent)
                .and_then(|display| autoit_number(&display))
                .map(|number| format_autoit_number(number + 100.0));
            changed |= patch_text(
                doc,
                values,
                &["TradeShipUpgrade"],
                "ActiveTradePriceInPercent",
                &raw,
                &base_raw,
            )?;
        }
        changed |= patch_percental(
            doc,
            values,
            &["TradeShipUpgrade", "LoadingSpeedUpgrade"],
            "Value",
            &cur.loading_speed,
            &base.loading_speed,
            true,
        )?;
    }

    // ---- VehicleUpgrade ---------------------------------------------------
    {
        let cur = &model.vehicle;
        let base = &baseline.vehicle;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "MaintainanceUpgrade"],
            "Value",
            &cur.maintainance,
            &base.maintainance,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "IgnoreDamageFactorUpgrade"],
            "Value",
            &cur.ignore_damage_factor,
            &base.ignore_damage_factor,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "IgnoreWeightFactorUpgrade"],
            "Value",
            &cur.ignore_weight_factor,
            &base.ignore_weight_factor,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "ForwardSpeedUpgrade"],
            "Value",
            &cur.forward_speed,
            &base.forward_speed,
            true,
        )?;
    }

    // ---- AttackerUpgrade --------------------------------------------------
    {
        let cur = &model.attacker;
        let base = &baseline.attacker;
        // Flame-thrower checkbox: `UseProjectile == 111134`; when unticked
        // the legacy code removed only that value.  We keep a non-111134 value
        // untouched because the checkbox stays false in both baseline/current.
        changed |= patch_bool(
            doc,
            values,
            &["AttackerUpgrade"],
            "UseProjectile",
            cur.flamethrower,
            base.flamethrower,
            "111134",
            true,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "Building"],
            "Factor",
            &cur.damage_building,
            &base.damage_building,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SailShip"],
            "Factor",
            &cur.damage_sail_ship,
            &base.damage_sail_ship,
        )?;
        // Fixed defect: SteamShip, not DamageSteamShip.
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SteamShip"],
            "Factor",
            &cur.damage_steam_ship,
            &base.damage_steam_ship,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "AccuracyUpgrade"],
            "Value",
            &cur.accuracy,
            &base.accuracy,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "AttackRangeUpgrade"],
            "Value",
            &cur.attack_range,
            &base.attack_range,
            true,
        )?;
        // 56852: a new attack range is also the line of sight.
        let line_of_sight = if cur.attack_range != base.attack_range
            && cur.line_of_sight_range == base.line_of_sight_range
        {
            &cur.attack_range
        } else {
            &cur.line_of_sight_range
        };
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "LineOfSightRangeUpgrade"],
            "Value",
            line_of_sight,
            &base.line_of_sight_range,
            true,
        )?;
        model_out.attacker.line_of_sight_range = line_of_sight.clone();
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "BaseDamageUpgrade"],
            "Value",
            &cur.base_damage,
            &base.base_damage,
            true,
        )?;
    }

    // ---- AttackableUpgrade ------------------------------------------------
    changed |= patch_attackable_upgrade(doc, values, &model.attackable, &baseline.attackable)?;

    // ---- BuildingUpgrade --------------------------------------------------
    changed |= patch_building_upgrade(doc, values, &model.building, &baseline.building)?;

    // ---- ModuleOwnerUpgrade ----------------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["ModuleOwnerUpgrade"],
        "ModuleLimitPercent",
        &model.module_limit_percent,
        &baseline.module_limit_percent,
    )?;

    // ---- InfluenceSourceUpgrade ------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["InfluenceSourceUpgrade", "InfluenceAmounUpgrade"],
        "Value",
        &model.influence_amount,
        &baseline.influence_amount,
        false,
    )?;

    // ---- PowerplantUpgrade ------------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["PowerplantUpgrade", "IndustrializationRangeUpgrade"],
        "Value",
        &model.powerplant_industrialization_range,
        &baseline.powerplant_industrialization_range,
        true,
    )?;

    // ---- CultureUpgrade ---------------------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["CultureUpgrade", "AttractivenessUpgrade"],
        "Value",
        &model.attractiveness,
        &baseline.attractiveness,
    )?;

    // ---- VisitorHarborUpgrade --------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["VisitorHarborUpgrade", "SpawnProbabilityFactor"],
        "Value",
        &model.visitor_harbor_spawn_probability,
        &baseline.visitor_harbor_spawn_probability,
        true,
    )?;

    // ---- KontorUpgrade ----------------------------------------------------
    {
        let cur = &model.kontor;
        let base = &baseline.kontor;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "HappinessIgnoresMorale",
            cur.happiness_ignores_morale,
            base.happiness_ignores_morale,
            "1",
            true,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "BlockBuyShare",
            cur.block_buy_share,
            base.block_buy_share,
            "1",
            true,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "BlockHostileTakeover",
            cur.block_hostile_takeover,
            base.block_hostile_takeover,
            "1",
            true,
        )?;
    }

    // ---- RepairCraneUpgrade ----------------------------------------------
    changed |= patch_repair_crane(doc, values, &model.repair_crane, &baseline.repair_crane)?;

    // ---- IndustrializableUpgrade / ItemContainerUpgrade -------------------
    changed |= patch_bool(
        doc,
        values,
        &["IndustrializableUpgrade"],
        "ProvideIndustrialization",
        model.provide_industrialization,
        baseline.provide_industrialization,
        "1",
        false,
    )?;
    if model.socket_count_upgrade != baseline.socket_count_upgrade {
        if model.socket_count_upgrade {
            changed |= patch_percental(
                doc,
                values,
                &["ItemContainerUpgrade", "SocketCountUpgrade"],
                "Value",
                &Some("1".to_string()),
                &None,
                false,
            )?;
        } else {
            remove_container(doc, values, &["ItemContainerUpgrade", "SocketCountUpgrade"]);
            changed = true;
        }
    }

    // ---- HeaterUpgrade / IrrigationUpgrade / PierUpgrade ------------------
    changed |= patch_percental(
        doc,
        values,
        &["HeaterUpgrade", "HeatRangeUpgrade"],
        "Value",
        &model.heater_range,
        &baseline.heater_range,
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["IrrigationUpgrade", "PipeCapacityUpgrade"],
        "Value",
        &model.irrigation_pipe_capacity,
        &baseline.irrigation_pipe_capacity,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["PierUpgrade", "PierSpeedUpgrade"],
        "Value",
        &model.pier_speed,
        &baseline.pier_speed,
        true,
    )?;

    // ---- ShipyardUpgrade/AddAssemblyOptions ------------------------------
    if model.shipyard_assembly_options != baseline.shipyard_assembly_options {
        let options_list = &model.shipyard_assembly_options;
        if options_list.is_empty() {
            // Legacy recreates an empty ShipyardUpgrade/AddAssemblyOptions.
            ensure_section(doc, values, "ShipyardUpgrade")?;
            ensure_path(doc, values, &["ShipyardUpgrade", "AddAssemblyOptions"])?;
            remove_children_named(
                doc,
                existing_container(doc, values, &["ShipyardUpgrade", "AddAssemblyOptions"])
                    .expect("just ensured"),
                "Item",
            );
        } else {
            rebuild_item_list(
                doc,
                values,
                &["ShipyardUpgrade", "AddAssemblyOptions"],
                false,
                |doc, parent| {
                    for option in options_list {
                        let item = append_child(doc, parent, "Item")?;
                        append_leaf(doc, item, "NewOption", option)?;
                    }
                    Ok(())
                },
            )?;
        }
        changed = true;
    }

    // ---- PassiveTradeGoodGenUpgrade --------------------------------------
    changed |= patch_passive_trade(
        doc,
        values,
        model,
        baseline,
        options,
        model_out,
        &mut report,
    )?;

    // ---- IncidentInfluencerUpgrade / IncidentInfectableUpgrade -----------
    changed |= patch_incident_influencer(
        doc,
        values,
        &model.incident_influencer,
        &baseline.incident_influencer,
    )?;
    changed |= patch_incident_infectable(
        doc,
        values,
        &model.incident_infectable,
        &baseline.incident_infectable,
    )?;

    // ---- Companion origin/craftable ModOps --------------------------------
    report
        .companion_modops
        .extend(item_origin_modops(model, &options.known));
    // The legacy saver also copies referenced ItemEffectTargetPool assets and
    // language text; those are export-module concerns (see module docs).
    report.changed = changed || report.changed;
    Ok(report)
}

/// The model without the zeros `SAVEITEM` leaves out (`If Int($READ) <> 0`,
/// 56452–57033).
fn without_zeros(model: &ItemModel) -> ItemModel {
    let mut model = model.clone();
    for field in [
        &mut model.item_action.charges,
        &mut model.item_action.action_distance,
        &mut model.item_action.active_buff,
        &mut model.trade_ship.active_trade_price_in_percent,
        &mut model.trade_ship.loading_speed,
        &mut model.vehicle.maintainance,
        &mut model.vehicle.ignore_damage_factor,
        &mut model.vehicle.ignore_weight_factor,
        &mut model.vehicle.forward_speed,
        &mut model.attacker.damage_building,
        &mut model.attacker.damage_sail_ship,
        &mut model.attacker.damage_steam_ship,
        &mut model.attacker.accuracy,
        &mut model.attacker.attack_range,
        &mut model.attacker.line_of_sight_range,
        &mut model.attacker.base_damage,
        &mut model.module_limit_percent,
        &mut model.influence_amount,
        &mut model.powerplant_industrialization_range,
        &mut model.attractiveness,
        &mut model.visitor_harbor_spawn_probability,
        &mut model.heater_range,
        &mut model.irrigation_pipe_capacity,
        &mut model.pier_speed,
    ] {
        *field = normalized_nonzero(field);
    }
    model
}

/// Normalize a value for fields written only when nonzero
/// (`Int($READ) <> 0`): zero becomes `None`.
fn normalized_nonzero(value: &Option<String>) -> Option<String> {
    match normalize_opt(value) {
        Some(text) if autoit_int(&text) != 0 => Some(text),
        _ => None,
    }
}

/// Normalize a value for fields written only when positive
/// (`Int($READ) > 0`): zero/negative becomes `None`.
fn normalized_positive(value: &Option<String>) -> Option<String> {
    match normalize_opt(value) {
        Some(text) if autoit_int(&text) > 0 => Some(text),
        _ => None,
    }
}

/// `(path, field, current, baseline)` row of the `DivingBellUpgrade` patch table.
type DivingBellField<'a> = (
    &'a [&'a str],
    &'a str,
    &'a Option<String>,
    &'a Option<String>,
);

fn patch_diving_bell(
    doc: &mut Document,
    values: NodeId,
    cur: &DivingBellUpgrade,
    base: &DivingBellUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [DivingBellField; 15] = [
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Uncommon"],
            "AdditionalWeight",
            &cur.rarity_uncommon,
            &base.rarity_uncommon,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Rare"],
            "AdditionalWeight",
            &cur.rarity_rare,
            &base.rarity_rare,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Epic"],
            "AdditionalWeight",
            &cur.rarity_epic,
            &base.rarity_epic,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Legendary"],
            "AdditionalWeight",
            &cur.rarity_legendary,
            &base.rarity_legendary,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "GuildHouse"],
            "AdditionalWeight",
            &cur.allocation_guild_house,
            &base.allocation_guild_house,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "TownHall"],
            "AdditionalWeight",
            &cur.allocation_town_hall,
            &base.allocation_town_hall,
        ),
        (
            &[
                "DivingBellUpgrade",
                "AllocationWeightUpgrade",
                "HarborOffice",
            ],
            "AdditionalWeight",
            &cur.allocation_harbor_office,
            &base.allocation_harbor_office,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Ship"],
            "AdditionalWeight",
            &cur.allocation_ship,
            &base.allocation_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "SailShip"],
            "AdditionalWeight",
            &cur.allocation_sail_ship,
            &base.allocation_sail_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "SteamShip"],
            "AdditionalWeight",
            &cur.allocation_steam_ship,
            &base.allocation_steam_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Warship"],
            "AdditionalWeight",
            &cur.allocation_warship,
            &base.allocation_warship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Tradeship"],
            "AdditionalWeight",
            &cur.allocation_tradeship,
            &base.allocation_tradeship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Museum"],
            "AdditionalWeight",
            &cur.allocation_museum,
            &base.allocation_museum,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Zoo"],
            "AdditionalWeight",
            &cur.allocation_zoo,
            &base.allocation_zoo,
        ),
        (
            &["DivingBellUpgrade", "ScrapAmountLevelUpgrade"],
            "Value",
            &cur.scrap_amount_level,
            &base.scrap_amount_level,
        ),
    ];
    for (path, field, current, baseline) in fields {
        // Legacy guards for DivingBellUpgrade are `Int($READ) > 0`.
        changed |= patch_text(
            doc,
            values,
            path,
            field,
            &normalized_positive(current),
            &normalized_positive(baseline),
        )?;
    }
    Ok(changed)
}

fn patch_factory_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &FactoryUpgrade,
    base: &FactoryUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["FactoryUpgrade", "ProductivityUpgrade"],
        "Value",
        &normalized_nonzero(&cur.productivity),
        &normalized_nonzero(&base.productivity),
        true,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["FactoryUpgrade", "NeededAreaPercentUpgrade"],
        "Value",
        &normalized_nonzero(&cur.needed_area_percent),
        &normalized_nonzero(&base.needed_area_percent),
        false,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["FactoryUpgrade"],
        "AddedFertility",
        &normalized_nonzero(&cur.added_fertility),
        &normalized_nonzero(&base.added_fertility),
    )?;

    if cur.replace_inputs != base.replace_inputs {
        let list = &cur.replace_inputs;
        // Fixed defect: the AutoIt loop ran one past the end (`To $COUNT`).
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "ReplaceInputs"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let item = append_child(doc, parent, "Item")?;
                    if let Some(old) = normalized_nonzero(&entry.old_input) {
                        append_leaf(doc, item, "OldInput", &old)?;
                    }
                    if let Some(new) = normalized_nonzero(&entry.new_input) {
                        append_leaf(doc, item, "NewInput", &new)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    if cur.input_amounts != base.input_amounts {
        let list = &cur.input_amounts;
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "InputAmountUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let item = append_child(doc, parent, "Item")?;
                    if let Some(product) = normalized_nonzero(&entry.product) {
                        append_leaf(doc, item, "Product", &product)?;
                    }
                    if let Some(amount) = normalize_opt(&entry.amount) {
                        append_leaf(doc, item, "Amount", &amount)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    if cur.additional_outputs != base.additional_outputs {
        let list = &cur.additional_outputs;
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "AdditionalOutput"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let is_boost = entry.is_boost();
                    let amount = normalize_opt(&entry.amount);
                    let cycle = normalize_opt(&entry.additional_output_cycle);
                    let product = normalize_opt(&entry.product);
                    // Legacy only wrote the boost item when both amount and
                    // ratio were positive (56435–56440); regular rows need a
                    // product (56443–56449).
                    let write = if is_boost {
                        amount
                            .as_deref()
                            .map(|v| autoit_int(v) > 0)
                            .unwrap_or(false)
                            && cycle.as_deref().map(|v| autoit_int(v) > 0).unwrap_or(false)
                    } else {
                        product.is_some()
                    };
                    if !write {
                        continue;
                    }
                    let item = append_child(doc, parent, "Item")?;
                    if is_boost {
                        append_leaf(doc, item, "ForceProductSameAsFactoryOutput", "1")?;
                    } else if let Some(product) = &product {
                        append_leaf(doc, item, "Product", product)?;
                    }
                    if let Some(cycle) = &cycle {
                        append_leaf(doc, item, "AdditionalOutputCycle", cycle)?;
                    }
                    if let Some(amount) = &amount {
                        append_leaf(doc, item, "Amount", amount)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

fn patch_residence(
    doc: &mut Document,
    values: NodeId,
    cur: &ResidenceUpgrade,
    base: &ResidenceUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "AdditionalHappiness",
        &normalized_nonzero(&cur.additional_happiness),
        &normalized_nonzero(&base.additional_happiness),
    )?;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "WorkforceModifierInPercent",
        &normalized_nonzero(&cur.workforce_modifier_in_percent),
        &normalized_nonzero(&base.workforce_modifier_in_percent),
    )?;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "TaxModifierInPercent",
        &normalized_nonzero(&cur.tax_modifier_in_percent),
        &normalized_nonzero(&base.tax_modifier_in_percent),
    )?;
    if cur.need_provides != base.need_provides {
        let list = &cur.need_provides;
        rebuild_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "NeedProvideNeedUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(provided) = normalized_nonzero(&entry.provided_need) else {
                        continue;
                    };
                    let Some(substitute) = normalized_nonzero(&entry.substitute_need) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "ProvidedNeed", &provided)?;
                    append_leaf(doc, item, "SubstituteNeed", &substitute)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    if cur.good_consumptions != base.good_consumptions {
        let list = &cur.good_consumptions;
        // Fixed defect: AutoIt loaded only the last pair and its save loop ran
        // one past the end (`To $NEEDCOUNT`).
        rebuild_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "GoodConsumptionUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(need) = normalized_nonzero(&entry.provided_need) else {
                        continue;
                    };
                    let Some(amount) = normalize_opt(&entry.amount_in_percent) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "ProvidedNeed", &need)?;
                    append_leaf(doc, item, "AmountInPercent", &amount)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

fn patch_population(
    doc: &mut Document,
    values: NodeId,
    cur: &PopulationUpgrade,
    base: &PopulationUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["PopulationUpgrade", "ResidentsUpgrade"],
        "Value",
        &normalized_nonzero(&cur.residents_upgrade),
        &normalized_nonzero(&base.residents_upgrade),
        true,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["PopulationUpgrade", "StressUpgrade"],
        "Value",
        &normalized_nonzero(&cur.stress_upgrade),
        &normalized_nonzero(&base.stress_upgrade),
        true,
    )?;
    if cur.input_benefits != base.input_benefits {
        let list = &cur.input_benefits;
        rebuild_item_list(
            doc,
            values,
            &["PopulationUpgrade", "InputBenefitModifier"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(product) = normalized_nonzero(&entry.product) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "Product", &product)?;
                    // Each entry keeps its own bonuses (fixed defect: the old
                    // code copied the last-loaded scalar values to every row).
                    for (field, value) in [
                        ("AdditionalMoney", &entry.additional_money),
                        ("AdditionalSupply", &entry.additional_supply),
                        ("AdditionalHappiness", &entry.additional_happiness),
                        ("AdditionalResearch", &entry.additional_research),
                    ] {
                        if let Some(value) = normalize_opt(value) {
                            append_leaf(doc, item, field, &value)?;
                        }
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

fn patch_attackable_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &AttackableUpgradeFields,
    base: &AttackableUpgradeFields,
) -> EditorResult<bool> {
    let mut changed = false;
    // Active Healing: legacy load checked presence of the wrapper; save writes
    // Value=-100, Percental=1 when the box is ticked (56908–56913).
    if cur.active_healing != base.active_healing {
        if cur.active_healing {
            let value = Some("-100".to_string());
            let base_value = if base.active_healing {
                Some("-100".to_string())
            } else {
                None
            };
            changed |= patch_percental(
                doc,
                values,
                &["AttackableUpgrade", "SelfHealPausedTimeIfAttackedUpgrade"],
                "Value",
                &value,
                &base_value,
                true,
            )?;
        } else {
            remove_container(
                doc,
                values,
                &["AttackableUpgrade", "SelfHealPausedTimeIfAttackedUpgrade"],
            );
            changed = true;
        }
    }
    changed |= patch_percental(
        doc,
        values,
        &["AttackableUpgrade", "MaxHitpointsUpgrade"],
        "Value",
        &normalized_nonzero(&cur.max_hitpoints),
        &normalized_nonzero(&base.max_hitpoints),
        false,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["AttackableUpgrade", "SelfHealUpgrade"],
        "Value",
        &normalized_nonzero(&cur.self_heal),
        &normalized_nonzero(&base.self_heal),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Normal"],
        "Factor",
        &cur.resist_ships,
        &base.resist_ships,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Torpedo"],
        "Factor",
        &cur.resist_torpedo,
        &base.resist_torpedo,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Cannon"],
        "Factor",
        &cur.resist_cannon,
        &base.resist_cannon,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "BigBertha"],
        "Factor",
        &cur.resist_big_bertha,
        &base.resist_big_bertha,
    )?;
    Ok(changed)
}

fn patch_building_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &BuildingUpgradeFields,
    base: &BuildingUpgradeFields,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "MaintenanceUpgrade"],
        "Value",
        &normalized_nonzero(&cur.maintenance),
        &normalized_nonzero(&base.maintenance),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["BuildingUpgrade", "ResolverUnitCountUpgrade"],
        "Value",
        &normalized_nonzero(&cur.resolver_unit_count),
        &normalized_nonzero(&base.resolver_unit_count),
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "ResolverUnitDecreaseUpgrade"],
        "Value",
        &normalized_nonzero(&cur.resolver_unit_decrease),
        &normalized_nonzero(&base.resolver_unit_decrease),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["BuildingUpgrade"],
        "ReplacingWorkforce",
        &normalized_nonzero(&cur.replacing_workforce),
        &normalized_nonzero(&base.replacing_workforce),
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "WorkforceAmountUpgrade"],
        "Value",
        &normalized_nonzero(&cur.workforce_amount),
        &normalized_nonzero(&base.workforce_amount),
        true,
    )?;

    // PublicService* distances: legacy only loaded the full distance and
    // wrote both from it (56988–56995).  We load both; a changed full distance
    // mirrors into the no-satisfaction field unless that field itself changed.
    let full_changed = normalized_nonzero(&cur.public_service_full_satisfaction_distance)
        != normalized_nonzero(&base.public_service_full_satisfaction_distance);
    let no_changed = normalized_nonzero(&cur.public_service_no_satisfaction_distance)
        != normalized_nonzero(&base.public_service_no_satisfaction_distance);
    if full_changed || no_changed {
        let new_full = normalized_nonzero(&cur.public_service_full_satisfaction_distance);
        let new_no = if no_changed {
            normalized_nonzero(&cur.public_service_no_satisfaction_distance)
        } else {
            normalized_nonzero(&cur.public_service_full_satisfaction_distance)
        };
        let base_full = normalized_nonzero(&base.public_service_full_satisfaction_distance);
        let base_no = if base.public_service_no_satisfaction_distance.is_some() {
            normalized_nonzero(&base.public_service_no_satisfaction_distance)
        } else {
            base_full.clone()
        };
        changed |= patch_percental(
            doc,
            values,
            &["BuildingUpgrade", "PublicServiceFullSatisfactionDistance"],
            "Value",
            &new_full,
            &base_full,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["BuildingUpgrade", "PublicServiceNoSatisfactionDistance"],
            "Value",
            &new_no,
            &base_no,
            true,
        )?;
    }
    Ok(changed)
}

fn patch_repair_crane(
    doc: &mut Document,
    values: NodeId,
    cur: &RepairCraneUpgrade,
    base: &RepairCraneUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let radius_changed =
        normalized_nonzero(&cur.heal_radius) != normalized_nonzero(&base.heal_radius);
    let speed_changed =
        normalized_nonzero(&cur.heal_per_minute) != normalized_nonzero(&base.heal_per_minute);
    let buildings_changed = normalized_nonzero(&cur.heal_buildings_per_minute)
        != normalized_nonzero(&base.heal_buildings_per_minute);
    // Legacy replaces the whole RepairCraneUpgrade and only creates it when
    // radius or speed is nonzero (57005–57023).
    if radius_changed || speed_changed || buildings_changed {
        let new_radius = normalized_nonzero(&cur.heal_radius);
        let new_speed = normalized_nonzero(&cur.heal_per_minute);
        let new_buildings = if speed_changed {
            normalized_nonzero(&cur.heal_per_minute)
        } else {
            normalized_nonzero(&cur.heal_buildings_per_minute)
        };
        let base_radius = normalized_nonzero(&base.heal_radius);
        let base_speed = normalized_nonzero(&base.heal_per_minute);
        let base_buildings = normalized_nonzero(&base.heal_buildings_per_minute);
        if new_radius.is_none() && new_speed.is_none() && new_buildings.is_none() {
            remove_container(doc, values, &["RepairCraneUpgrade"]);
            return Ok(true);
        }
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealRadiusUpgrade"],
            "Value",
            &new_radius,
            &base_radius,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealPerMinuteUpgrade"],
            "Value",
            &new_speed,
            &base_speed,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealBuildingsPerMinuteUpgrade"],
            "Value",
            &new_buildings,
            &base_buildings,
            true,
        )?;
    }
    Ok(changed)
}

fn patch_incident_influencer(
    doc: &mut Document,
    values: NodeId,
    cur: &IncidentInfluencerUpgrade,
    base: &IncidentInfluencerUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 4] = [
        (INFLUENCER_NAMES[0], &cur.riot, &base.riot),
        (INFLUENCER_NAMES[1], &cur.fire, &base.fire),
        (INFLUENCER_NAMES[2], &cur.illness, &base.illness),
        (
            INFLUENCER_NAMES[3],
            &cur.special_unit_happiness_threshold,
            &base.special_unit_happiness_threshold,
        ),
    ];
    for (field, current, baseline) in fields {
        // Save always writes Percental=1 for every existing value; cleared
        // values remove the field (legacy could not clear).
        changed |= patch_percental(
            doc,
            values,
            &["IncidentInfluencerUpgrade", field],
            "Value",
            &normalized_nonzero(current),
            &normalized_nonzero(baseline),
            true,
        )?;
    }
    Ok(changed)
}

fn patch_incident_infectable(
    doc: &mut Document,
    values: NodeId,
    cur: &IncidentInfectableUpgrade,
    base: &IncidentInfectableUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 5] = [
        (INCREASER_NAMES[0], &cur.riot, &base.riot),
        (INCREASER_NAMES[1], &cur.fire, &base.fire),
        (INCREASER_NAMES[2], &cur.illness, &base.illness),
        (
            INCREASER_NAMES[3],
            &cur.arctic_illness,
            &base.arctic_illness,
        ),
        (INCREASER_NAMES[4], &cur.explosion, &base.explosion),
    ];
    for (field, current, baseline) in fields {
        changed |= patch_percental(
            doc,
            values,
            &["IncidentInfectableUpgrade", field],
            "Value",
            &normalized_nonzero(current),
            &normalized_nonzero(baseline),
            true,
        )?;
    }
    Ok(changed)
}

/// `PassiveTradeGoodGenUpgrade` and its pool (57064–57079, 57130–57157).
///
/// The goods always go into a pool of the item's own, with a new GUID. Only an
/// unchanged list of a game pool keeps using that pool, with its amounts and
/// weights.
fn patch_passive_trade(
    doc: &mut Document,
    values: NodeId,
    model: &ItemModel,
    baseline: &ItemModel,
    options: &ItemSaveOptions,
    model_out: &mut ItemModel,
    report: &mut ItemSaveReport,
) -> EditorResult<bool> {
    const SECTION: &[&str] = &["PassiveTradeGoodGenUpgrade"];
    let cur = model.passive_trade.clone().unwrap_or_default();
    let base = baseline.passive_trade.clone().unwrap_or_default();
    let own_pool = !cur.pool_items.is_empty()
        && cur
            .gen_pool
            .as_deref()
            .is_some_and(|pool| autoit_int(pool) >= i64::from(crate::export::BASE_GUID_LOWEST));
    if cur == base && !own_pool {
        return Ok(false);
    }
    let same_pool = cur.gen_pool.is_some() && !own_pool && cur.pool_items == base.pool_items;
    let probability = normalized_positive(&cur.probability);
    if probability.is_none() || (!same_pool && cur.pool_items.is_empty()) {
        if probability.is_some() {
            report
                .warnings
                .push("passive trade without goods is not saved (57132)".to_owned());
        }
        let existed = existing_container(doc, values, SECTION).is_some();
        remove_container(doc, values, SECTION);
        return Ok(existed);
    }
    let mut changed = patch_text(
        doc,
        values,
        SECTION,
        "GenProbability",
        &probability,
        &base.probability,
    )?;
    if same_pool {
        return Ok(changed);
    }
    let pool = normalize_opt(&options.new_pool_guid)
        .ok_or(EditorObjectError::MissingGuid("passive trade RewardPool"))?;
    report.companion_modops.push(ModOpRequest::new(
        "addnextSibling",
        REWARD_POOL_ANCHOR_GUID,
        "",
        reward_pool_xml(&pool, &cur.pool_items),
    ));
    let pool = Some(pool);
    changed |= patch_text(doc, values, SECTION, "GenPool", &pool, &base.gen_pool)?;
    model_out.passive_trade.get_or_insert_default().gen_pool = pool;
    Ok(changed)
}

/// Build the item-origin companion ModOps (`SAVEITEM` 57159–57207).
///
/// * research list types (`123536..=123704` or `120303..=120305`) are grouped
///   into one `add` ModOp of `<Item><Asset>GUID</Asset></Item>` entries
///   appended to `/Values/AssetPool/AssetList` (57167–57189);
/// * list type `77` is skipped here (NATE crafting is handled separately);
/// * other list types become one `add` ModOp per origin, appending
///   `<Item><ItemLink>GUID</ItemLink>[<Weight>w</Weight>]</Item>` to
///   `/Values/RewardPool/ItemsPool` (57172–57180).  A `Weight` is written when
///   the origin row carries one (the list-view helper adds `|50` for
///   `RewardItemPool` rows, 49358–49360);
/// * when the item is craftable and NATE Trelawney/Arctic is ticked, the item
///   is added to item crafter 77 / 117422 (57192–57207);
/// * lists of the game that already contain a game item (`known`) are not
///   extended again, only a changed weight is written.
pub fn item_origin_modops(model: &ItemModel, known: &KnownOrigins) -> Vec<ModOpRequest> {
    let mut requests = Vec::new();
    let guid = model.guid.as_str();
    let mut research: Vec<String> = Vec::new();
    for row in &model.origins {
        let list_type = row.list_type.trim();
        if list_type.is_empty() {
            continue;
        }
        let number = autoit_int(list_type);
        let is_research =
            (123_536..=123_704).contains(&number) || (120_303..=120_305).contains(&number);
        if is_research {
            research.push(list_type.to_string());
            continue;
        }
        if list_type == "77" {
            continue;
        }
        let weight = normalize_opt(&row.weight)
            .map(|weight| format!("<Weight>{}</Weight>", escape_xml_text(&weight)));
        let same_list = |known: &&OriginRow| known.list_type.trim() == list_type;
        if let Some(known) = known.rows.iter().find(same_list) {
            if known.weight != row.weight
                && let Some(weight) = weight
            {
                requests.push(ModOpRequest::new(
                    "replace",
                    list_type,
                    &format!("/Values/RewardPool/ItemsPool/Item[ItemLink='{guid}']/Weight"),
                    weight,
                ));
            }
            continue;
        }
        let payload = format!(
            "<Item><ItemLink>{}</ItemLink>{}</Item>",
            escape_xml_text(guid),
            weight.unwrap_or_default()
        );
        requests.push(ModOpRequest::new(
            "add",
            list_type,
            "/Values/RewardPool/ItemsPool",
            payload,
        ));
    }
    if !research.is_empty() {
        let payload = format!("<Item><Asset>{}</Asset></Item>", escape_xml_text(guid));
        requests.push(ModOpRequest::new(
            "add",
            &research.join(","),
            "/Values/AssetPool/AssetList",
            payload,
        ));
    }
    if model.is_craftable() {
        for (enabled, list_guid, path) in [
            (
                model.nate_trelawney && !known.trelawney,
                "77",
                "/Values/ItemCrafter/CraftableItemsInRegion/Moderate/CraftableItems",
            ),
            (
                model.nate_arctic && !known.arctic,
                "117422",
                "/Values/ItemCrafter/CraftableItemsInRegion/Arctic/CraftableItems",
            ),
        ] {
            if enabled {
                requests.push(ModOpRequest::new(
                    "add",
                    list_guid,
                    path,
                    format!("<Item><Item>{}</Item></Item>", escape_xml_text(guid)),
                ));
            }
        }
    }
    requests
}

/// Build an `ItemEffectTargetPool` asset (used by `EFFECTLISTTOARRAY`,
/// 68054–68122).
///
/// The legacy function writes the asset into a new mod folder and two cache
/// folders; this builder produces the exact `<Asset>` content so the export
/// layer can write it.  `name` is the list name (the original cleaned it with
/// `CLEANSTRING` for `<Name>`/mod name).  The GUID must be freshly allocated
/// by the caller (legacy `GETFREEGUID`).
pub fn effect_list_asset(guid: &str, name: &str, guids: &[String]) -> EditorResult<Document> {
    let clean = clean_string(name, 1);
    let mut xml = String::new();
    xml.push_str("<Asset><Template>ItemEffectTargetPool</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    xml.push_str(&format!("<Name>{}</Name>", escape_xml_text(&clean)));
    xml.push_str(
        "<IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename>",
    );
    xml.push_str("</Standard><Text><LocaText><English><Text>Effect List</Text><Status>Exported</Status><ExportCount>1</ExportCount></English></LocaText><LineID>15231</LineID></Text>");
    xml.push_str("<ItemEffectTargetPool><EffectTargetGUIDs>");
    for target in guids {
        let target = target.trim();
        if target.is_empty() {
            continue;
        }
        xml.push_str(&format!(
            "<Item><GUID>{}</GUID></Item>",
            escape_xml_text(target)
        ));
    }
    xml.push_str("</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>");
    Document::parse(&xml).map_err(EditorObjectError::from)
}

/// The `/Values/ItemEffectTargetPool/EffectTargetGUIDs` inner `<Item>` markup
/// and the `addnextSibling`/`AddNextSibling` wrapper from
/// `EFFECTLISTTOARRAY` (68074–68106) as a [`ModOpRequest`].
///
/// The legacy function wrote `GUID="6000018" Type="AddNextSibling"` with no
/// `Path`; the request keeps the exact legacy casing.
pub fn effect_list_modop(guid: &str, guids: &[String]) -> ModOpRequest {
    let mut payload =
        String::from("<Asset><Template>ItemEffectTargetPool</Template><Values><Standard>");
    payload.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    payload.push_str("<Name>effect_list</Name><IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename></Standard>");
    payload.push_str("<ItemEffectTargetPool><EffectTargetGUIDs>");
    for target in guids {
        payload.push_str(&format!(
            "<Item><GUID>{}</GUID></Item>",
            escape_xml_text(target.trim())
        ));
    }
    payload.push_str("</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>");
    ModOpRequest::new("AddNextSibling", "6000018", "", payload)
}
