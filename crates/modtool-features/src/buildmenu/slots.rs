//! Tiles of the menu window and buildings of the production chain window.

use modtool_core::asset_xml::{Document, NodeId};
use serde::Serialize;

use super::*;

// ---------------------------------------------------------------------------
// 36-tile slot model for the new-menu / new-chain dialogs
// ---------------------------------------------------------------------------

/// Result of [`new_menu_btn_load`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MenuAssetLoad {
    /// GUID returned by `NEWMENUBTN_LOAD`: `Some(guid)` when the loader returns
    /// the GUID, `None` when the file is missing or the icon is missing
    /// (`NEWMENUBTN_LOAD` returns 0 in those cases).
    pub loaded_guid: Option<String>,
    /// True when the asset had a `ConstructionCategory/BuildingList` with at
    /// least one item.
    pub has_building_list: bool,
    /// `Values/Standard/IconFilename`, when present.
    pub icon_filename: Option<String>,
    /// True when the building list exists but `IconFilename` is missing; the
    /// slots are still filled, like the AutoIt code before it returns 0.
    pub missing_icon_filename: bool,
    /// Number of menu entries that did not fit into the slot array (fixed
    /// overflow behaviour).
    pub truncated_items: usize,
}

/// `NEWMENUBTN_DELETE($MENUBTN, $BTN, $NUMENTRIES)` (75267–75279).
///
/// Removes one tile by its 1-based slot index, shifting later tiles left and
/// clearing the last slot.  Returns true when the slot index was valid.
pub fn new_menu_btn_delete(slots: &mut [String], slot: usize) -> bool {
    let count = slots.len();
    if slot == 0 || slot > count {
        return false;
    }
    for index in slot..count {
        slots[index - 1] = slots[index].clone();
    }
    slots[count - 1].clear();
    true
}

/// `NEWMENUBTN_INSERT($MENUBTN, $POS, $NUMENTRIES, $ITEM = "")` (75280–75304).
///
/// Inserts `item` at the first free tile at or before `pos`, or directly at
/// `pos` when that tile is occupied (moving the old tile right), shifting
/// later tiles right and keeping the tile list compact.  The original calls
/// `QUICKLOAD` when `item` is empty; interactive selection is GUI-only, so an
/// empty `item` returns false here.
///
/// Fixed defect: the AutoIt code wrote the new item at `POS - 1` after
/// incrementing `POS`, which overwrote the last non-empty tile when the target
/// slot was empty.  This port keeps the compact-list intent (append after the
/// last occupied tile) while inserting *before* an occupied target tile, as
/// required by the drag/move workflow in `CREATENEWMENU` (75850–75867).
pub fn new_menu_btn_insert(slots: &mut [String], pos: usize, item: &str) -> bool {
    let count = slots.len();
    if count == 0 || item.is_empty() {
        return false;
    }
    let pos = pos.min(count);
    let target = if pos >= 1 && !slots[pos - 1].is_empty() {
        pos
    } else {
        let mut cursor = pos;
        while cursor > 0 && slots[cursor - 1].is_empty() {
            cursor -= 1;
        }
        (cursor + 1).min(count)
    };
    for index in (target..=count).rev() {
        let source = if index >= 2 {
            slots[index - 2].clone()
        } else {
            String::new()
        };
        slots[index - 1] = source;
    }
    slots[target - 1] = item.to_owned();
    true
}

/// `NEWMENUBTN_MOVE($MENUBTN, $POS1, $POS2, $NUMENTRIES)` (75305–75314).
///
/// Moves the tile at 1-based `pos1` to `pos2` by inserting its value and then
/// deleting the now-shifted source tile.  Returns false for invalid indices or
/// an empty source tile (the original would open the object chooser, which is
/// GUI-only).
pub fn new_menu_btn_move(slots: &mut [String], pos1: usize, pos2: usize) -> bool {
    let count = slots.len();
    if pos1 == 0 || pos1 > count || pos2 == 0 || pos2 > count {
        return false;
    }
    let item = slots[pos1 - 1].clone();
    if item.is_empty() {
        return false;
    }
    if !new_menu_btn_insert(slots, pos2, &item) {
        return false;
    }
    let delete_position = if pos1 > pos2 { pos1 + 1 } else { pos1 };
    if delete_position <= count {
        new_menu_btn_delete(slots, delete_position);
    }
    true
}

/// `NEWMENUBTN_LOAD($GUID, $MENUBTN, $NUMENTRIES)` (75315–75340).
///
/// Resolves the asset wrapper for `guid`, fills `slots` with the menu's
/// `BuildingList` entries, clears the remaining tiles and verifies
/// `Values/Standard/IconFilename`.  Slot overflow is clamped (fixed defect)
/// and reported in [`MenuAssetLoad::truncated_items`].
///
/// Behaviour matched to the original:
/// * missing file ⇒ no slot change, `loaded_guid = None`;
/// * file present but no matching asset / no building list ⇒ all slots
///   cleared, `loaded_guid = Some(guid)`;
/// * building list present but `IconFilename` missing ⇒ slots filled,
///   `missing_icon_filename = true`, `loaded_guid = None`.
pub fn new_menu_btn_load(
    assets: &AssetFiles,
    guid: &str,
    slots: &mut [String],
) -> Result<MenuAssetLoad, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(MenuAssetLoad::default());
    }
    let Some(doc) = assets.document(guid)? else {
        return Ok(MenuAssetLoad::default());
    };
    let count = slots.len();
    let asset = find_assets(&doc, guid).into_iter().next();
    let Some(asset) = asset else {
        for slot in slots.iter_mut() {
            slot.clear();
        }
        return Ok(MenuAssetLoad {
            loaded_guid: Some(guid.to_owned()),
            ..MenuAssetLoad::default()
        });
    };
    let has_building_list = doc
        .find_path(asset, &["Values", "ConstructionCategory", "BuildingList"])
        .is_some();
    let items = menu_buildings_of_asset(&doc, asset);
    if !has_building_list || items.is_empty() {
        for slot in slots.iter_mut() {
            slot.clear();
        }
        return Ok(MenuAssetLoad {
            loaded_guid: Some(guid.to_owned()),
            ..MenuAssetLoad::default()
        });
    }
    let mut truncated = 0usize;
    for (index, item) in items.iter().enumerate() {
        if index < count {
            slots[index] = item.clone();
        } else {
            truncated += 1;
        }
    }
    for slot in slots.iter_mut().skip(items.len().min(count)) {
        slot.clear();
    }
    let icon = path_text(&doc, asset, &["Values", "Standard", "IconFilename"]);
    if icon.is_none() {
        return Ok(MenuAssetLoad {
            loaded_guid: None,
            has_building_list: true,
            icon_filename: None,
            missing_icon_filename: true,
            truncated_items: truncated,
        });
    }
    Ok(MenuAssetLoad {
        loaded_guid: Some(guid.to_owned()),
        has_building_list: true,
        icon_filename: icon,
        missing_icon_filename: false,
        truncated_items: truncated,
    })
}

/// Production-chain layout selected by the number of `Tier1/Item` children
/// (`$MODE`: 0 = 2×2×2 tree, 1 = 3×2 tree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[repr(u8)]
pub enum ChainMode {
    /// `$MODE = 0`: one output building, 2 tier-1, 4 tier-2 and 8 tier-3 slots.
    Binary = 0,
    /// `$MODE = 1`: one output building, 3 tier-1 and 6 tier-2 slots, no tier-3.
    Ternary = 1,
}

impl ChainMode {
    /// Number of tier-1 slots: 2 (`Binary`) or 3 (`Ternary`).
    pub const fn tier1_len(self) -> usize {
        match self {
            Self::Binary => 2,
            Self::Ternary => 3,
        }
    }

    /// Number of tier-2 slots: 4 (`Binary`) or 6 (`Ternary`).
    pub const fn tier2_len(self) -> usize {
        match self {
            Self::Binary => 4,
            Self::Ternary => 6,
        }
    }

    /// Number of tier-3 slots: 8 (`Binary`) or 0 (`Ternary`).
    pub const fn tier3_len(self) -> usize {
        match self {
            Self::Binary => 8,
            Self::Ternary => 0,
        }
    }

    /// Select the layout from the number of `Tier1/Item` nodes
    /// (`GETPRODCHAINMODE`: exactly 3 ⇒ `Ternary`, anything else ⇒ `Binary`).
    pub const fn from_tier1_count(count: usize) -> Self {
        if count == 3 {
            Self::Ternary
        } else {
            Self::Binary
        }
    }
}

/// Slot model of the new-production-chain dialog.
///
/// The AutoIt code keeps four 1..8 button arrays (`$TIER0` … `$TIER3`); the
/// XML writer maps them as:
///
/// * `tier0[0]` → `ProductionChain/Building`;
/// * `tier1[x - 1]` → `Tier1/Item[x]/Building`;
/// * `tier2[(y - 1) + (x - 1) * 2]` → `Tier1/Item[x]/Tier2/Item[y]/Building`;
/// * `tier3[(z - 1) + (x - 1) * 4 + (y - 1) * 2]` →
///   `Tier1/Item[x]/Tier2/Item[y]/Tier3/Item[z]/Building` (binary mode only).
///
/// This is the same row-major mapping as `NEWPRODCHAIN_LOAD` (75388–75396,
/// 75416–75420) and `NEWPRODCHAINFILEXMLPART` (75462–75493), with the
/// unused slots always empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TierSlots {
    /// Current chain layout.
    pub mode: ChainMode,
    /// Output building (`Building` directly below `ProductionChain`).
    pub tier0: String,
    /// Up to 3 tier-1 buildings (indices `x - 1`).
    pub tier1: [String; 3],
    /// Up to 6 tier-2 buildings (indices `(y - 1) + (x - 1) * 2`).
    pub tier2: [String; 6],
    /// Up to 8 tier-3 buildings (indices `(z - 1) + (x - 1) * 4 + (y - 1) * 2`).
    pub tier3: [String; 8],
}

impl Default for TierSlots {
    fn default() -> Self {
        Self::new(ChainMode::Binary)
    }
}

impl TierSlots {
    /// Empty slots for `mode`.
    pub fn new(mode: ChainMode) -> Self {
        Self {
            mode,
            tier0: String::new(),
            tier1: std::array::from_fn(|_| String::new()),
            tier2: std::array::from_fn(|_| String::new()),
            tier3: std::array::from_fn(|_| String::new()),
        }
    }

    /// Clear all slot values without changing the mode.
    pub fn clear(&mut self) {
        let mode = self.mode;
        *self = Self::new(mode);
    }

    /// Active tier-1 slots for the current mode.
    pub fn tier1_active(&self) -> &[String] {
        &self.tier1[..self.mode.tier1_len()]
    }

    /// Active tier-2 slots for the current mode.
    pub fn tier2_active(&self) -> &[String] {
        &self.tier2[..self.mode.tier2_len()]
    }

    /// Active tier-3 slots for the current mode (empty in ternary mode).
    pub fn tier3_active(&self) -> &[String] {
        &self.tier3[..self.mode.tier3_len()]
    }
}

/// Result of [`new_prodchain_load`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ChainLoadOutcome {
    /// `None` when the asset wrapper could not be resolved (original returns 0);
    /// otherwise the requested GUID (original `Return $GUID`).
    pub loaded_guid: Option<String>,
    /// Loaded tier slots, cleared for the selected layout before filling.
    pub slots: TierSlots,
}

pub(super) fn count_tier1_items(doc: &Document, asset: NodeId) -> usize {
    doc.find_path(asset, &["Values", "ProductionChain", "Tier1"])
        .map(|tier1| child_elements_named(doc, tier1, "Item").len())
        .unwrap_or(0)
}

pub(super) fn raw_prodchain_root(doc: &Document) -> Option<NodeId> {
    doc.descendants_named(doc.root(), "Values")
        .filter_map(|values| child_element(doc, values, "ProductionChain"))
        .next()
}

/// `GETPRODCHAINMODE($GUID)` (75341–75353): `Ternary` when the asset's
/// `Values/ProductionChain/Tier1` has exactly three `Item` children, otherwise
/// `Binary` (including missing files/assets and parse errors).
pub fn get_prodchain_mode(assets: &AssetFiles, guid: &str) -> Result<ChainMode, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(ChainMode::Binary);
    }
    let Ok(Some(doc)) = assets.document(guid) else {
        return Ok(ChainMode::Binary);
    };
    let Some(asset) = find_assets(&doc, guid).into_iter().next() else {
        return Ok(ChainMode::Binary);
    };
    Ok(ChainMode::from_tier1_count(count_tier1_items(&doc, asset)))
}

/// `NEWPRODCHAIN_LOAD` (75354–75427): load a chain asset into [`TierSlots`].
///
/// The layout is detected from the asset (`Tier1/Item` count == 3 ⇒
/// `Ternary`), all slots are cleared before filling, and the tier mapping
/// follows the row-major indices documented on [`TierSlots`].  Missing files
/// return `loaded_guid = None`; missing buildings leave the corresponding slot
/// empty.
pub fn new_prodchain_load(
    assets: &AssetFiles,
    guid: &str,
) -> Result<ChainLoadOutcome, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(ChainLoadOutcome::default());
    }
    let Some(doc) = assets.document(guid)? else {
        return Ok(ChainLoadOutcome::default());
    };
    let asset = find_assets(&doc, guid).into_iter().next();
    let mode = match asset {
        Some(asset) => ChainMode::from_tier1_count(count_tier1_items(&doc, asset)),
        None => {
            let count = raw_prodchain_root(&doc)
                .and_then(|chain| child_element(&doc, chain, "Tier1"))
                .map(|tier1| child_elements_named(&doc, tier1, "Item").len())
                .unwrap_or(0);
            ChainMode::from_tier1_count(count)
        }
    };
    let mut slots = TierSlots::new(mode);
    if let Some(asset) = asset
        && let Some(chain) = doc
            .find_path(asset, &["Values"])
            .and_then(|values| child_element(&doc, values, "ProductionChain"))
    {
        slots.tier0 = child_text(&doc, chain, "Building").unwrap_or_default();
        let tier1_items = child_element(&doc, chain, "Tier1")
            .map(|tier1| child_elements_named(&doc, tier1, "Item"))
            .unwrap_or_default();
        for (x_index, item) in tier1_items.iter().enumerate().take(mode.tier1_len()) {
            slots.tier1[x_index] = child_text(&doc, *item, "Building").unwrap_or_default();
            let tier2_items = child_element(&doc, *item, "Tier2")
                .map(|tier2| child_elements_named(&doc, tier2, "Item"))
                .unwrap_or_default();
            for (y_index, tier2_item) in tier2_items.iter().enumerate().take(2) {
                let flat = y_index + x_index * 2;
                slots.tier2[flat] = child_text(&doc, *tier2_item, "Building").unwrap_or_default();
                if mode == ChainMode::Binary {
                    let tier3_items = child_element(&doc, *tier2_item, "Tier3")
                        .map(|tier3| child_elements_named(&doc, tier3, "Item"))
                        .unwrap_or_default();
                    for (z_index, tier3_item) in tier3_items.iter().enumerate().take(2) {
                        slots.tier3[z_index + x_index * 4 + y_index * 2] =
                            child_text(&doc, *tier3_item, "Building").unwrap_or_default();
                    }
                }
            }
        }
    }
    Ok(ChainLoadOutcome {
        loaded_guid: Some(guid.to_owned()),
        slots,
    })
}
