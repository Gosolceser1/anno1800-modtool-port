//! The list "construction menu" of an object and what it writes into a mod (OUTPUTBUILDMENU 54533).

use modtool_core::modop_type::{ADD, ADD_NEXT_SIBLING, ADD_PREV_SIBLING, REMOVE, REPLACE};
use serde::Serialize;

use super::*;

/// Insert position used by the build-menu preview and the new-menu/chain
/// dialogs (`_ISCHECKED($CMENUPOSITION)` / `$G_ME_MENUMODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[repr(u8)]
pub enum InsertMode {
    /// `0`: insert before the selected object (`addPrevSibling`).
    Before = 0,
    /// `1`: insert after the selected object (`addNextSibling`).
    After = 1,
    /// `2`: replace the selected object (`Replace`).
    Replace = 2,
}

impl InsertMode {
    /// Parse the numeric flag stored in a build-menu list row.
    pub fn from_flag(flag: i64) -> Self {
        match flag {
            0 => Self::Before,
            1 => Self::After,
            _ => Self::Replace,
        }
    }

    /// Numeric flag (`0`, `1`, `2`).
    pub const fn flag(self) -> u8 {
        self as u8
    }

    /// AutoIt `CMENUPOSITION`/`PICMENUMODE` cycle: before → after → replace → before.
    pub const fn next(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::After => Self::Replace,
            Self::Replace => Self::Before,
        }
    }

    /// Canonical ModOp `Type` used by [`append_new_menu_xml_part`] /
    /// [`append_new_prodchain_xml_part`] (`addPrevSibling`, `addNextSibling`,
    /// `replace`).
    pub const fn command(self) -> &'static str {
        match self {
            Self::Before => ADD_PREV_SIBLING,
            Self::After => ADD_NEXT_SIBLING,
            Self::Replace => REPLACE,
        }
    }
}

/// One row of `LBUILDMENULIST` (`Menu|Pos.|Obj.| | | `).
///
/// The AutoIt code appends these seven `|`-separated fields:
/// menu name, position label, object name, menu GUID, position GUID, flag
/// (`_ISCHECKED($CMENUPOSITION)`), emergency position
/// (`LASTBUTTONPRESSED + G_MENUBUTTONSTART`).  `OUTPUTBUILDMENU` reads columns
/// 4–7 (1-based) as menu GUID, position GUID, flag and emergency position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildMenuRow {
    /// Display name of the host menu (`TEXTFORID(menu_id)`).
    pub menu_name: String,
    /// Insert-mode caption (`before`/`after`/`replace`).
    pub position_label: String,
    /// Display name of the selected object (`TEXTFORID(position_id)`).
    pub object_name: String,
    /// Host menu GUID (column 4).
    pub menu_id: String,
    /// Selected object GUID (column 5, `$BMPOS`).
    pub position_id: String,
    /// Insert mode (column 6).
    pub mode: InsertMode,
    /// 1-based absolute index of the selected object in the loaded menu
    /// (column 7, `$LASTBUTTONPRESSED + $G_MENUBUTTONSTART`; the XPath fallback
    /// `position()`).
    pub emergency_position: i64,
}

/// Model of the `LBUILDMENULIST` rows.
///
/// The native list view has `LVS_SORTASCENDING`, so rows are kept sorted by
/// menu name (case-insensitive, then menu GUID) to make `OUTPUTBUILDMENU`
/// order deterministic.  The Windows control's locale collation is a GUI
/// detail; ordinary GUID-derived names sort identically in English.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildMenuList {
    /// Sorted rows.
    pub rows: Vec<BuildMenuRow>,
}

impl BuildMenuList {
    /// Empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// `BTADDBUILDMENU` (67609–67638): add a row, replacing an existing row
    /// for the same host menu (`_GUICTRLLISTVIEW_FINDINTEXT($LBUILDMENULIST,
    /// $MENUGUID)` then delete it).
    pub fn add_row(&mut self, row: BuildMenuRow) {
        self.rows.retain(|existing| existing.menu_id != row.menu_id);
        self.rows.push(row);
        self.sort();
    }

    fn sort(&mut self) {
        self.rows.sort_by(|left, right| {
            left.menu_name
                .to_lowercase()
                .cmp(&right.menu_name.to_lowercase())
                .then_with(|| left.menu_id.cmp(&right.menu_id))
        });
    }

    /// `BTREMOVEALLBUILDMENU` (67645–67647).
    pub fn clear(&mut self) {
        self.rows.clear();
    }
}

/// Result of [`output_build_menu`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildMenuOutput {
    /// ModOp XML lines written by `OUTPUTBUILDMENU` (empty when no row emits).
    pub xml: String,
    /// `$MENUSTRING` (`mode;menu;position;cursor` entries joined by `;`, no
    /// trailing separator).
    pub menu_string: String,
    /// Number of rows that emitted at least one ModOp.
    pub rows_written: usize,
}

/// `building` is the GUID as the caller writes it: quoted (54568) or not (75523).
pub(super) fn insert_item_path(
    building: &str,
    position_id: &str,
    emergency_position: i64,
) -> String {
    let emergency = if emergency_position <= 0 {
        1
    } else {
        emergency_position
    };
    format!(
        "/Values/ConstructionCategory/BuildingList/Item[Building={building} or (position()={emergency} and (not(../Item[Building='{position_id}'])))]"
    )
}

pub(super) fn replace_building_comment() -> &'static str {
    "<!-- replace building: first add object BEFORE building (if building does not exist, place it at the selected position) then add/remove target guid -->"
}

/// `OUTPUTBUILDMENU($OUTFILE, $GUID, $CHAINGUID = "")` (54533–54612).
///
/// Converts the build-menu list rows into `Item` insertion ModOps for the
/// export flow (product/farm/factory/item exports).  Returns the XML text the
/// original writes to `$OUTFILE` plus the `$MENUSTRING` stored in the
/// `ModToolMenu` tag by [`crate`]-external export code.
///
/// Parameters:
/// * `object_guid` — `$GUID`, the object being exported.
/// * `chain_guid` — `$CHAINGUID`, the production chain created during the
///   same export, if any.  For a row whose host menu is an original
///   (`menu_id < $G_BASEGUIDLOWEST`) the chain GUID is inserted instead of the
///   object GUID, as in the original condition.
/// * `layout` — supplies `$G_BASEGUIDLOWEST`.
///
/// `$MENUSTRING` keeps the fallback position of every row; the original wrote
/// the last clicked menu button there and lost it.
///
/// Fixed defect: the AutoIt code overwrote `$GUID` with `$CHAINGUID` and kept
/// using the chain GUID for later rows; here the effective GUID is recomputed
/// per row.  `EMERGENCYPOS` is clamped to at least 1 like the original
/// `If $EMERGENCYPOS = 0 Then $EMERGENCYPOS = 1`.
///
/// The dead menu lookup the original performs with `_XMLFILEOPEN`/`_XMLGETVALUE`
/// (lines 54550–54564) has no effect on the output and is omitted.
pub fn output_build_menu(
    list: &BuildMenuList,
    object_guid: &str,
    chain_guid: Option<&str>,
    layout: &BuildMenuLayout,
) -> Result<BuildMenuOutput, BuildMenuError> {
    let object_guid = validate_token(object_guid, "object GUID")?;
    let chain_guid = chain_guid
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "0");
    if let Some(chain) = chain_guid {
        validate_token(chain, "chain GUID")?;
    }
    let mut output = BuildMenuOutput::default();
    let mut menu_string = String::new();
    for row in &list.rows {
        let menu_id = validate_token(&row.menu_id, "menu GUID")?;
        let position_id = validate_token(&row.position_id, "position GUID")?;
        let effective = if layout.is_mod_guid(&menu_id) {
            object_guid.as_str()
        } else {
            chain_guid.unwrap_or(object_guid.as_str())
        };
        let emergency = if row.emergency_position <= 0 {
            1
        } else {
            row.emergency_position
        };
        let path = insert_item_path(&format!("'{position_id}'"), &position_id, emergency);
        match row.mode {
            InsertMode::Before | InsertMode::After => {
                let op_type = if row.mode == InsertMode::Before {
                    ADD_PREV_SIBLING
                } else {
                    ADD_NEXT_SIBLING
                };
                let command = if row.mode == InsertMode::Before {
                    "prev"
                } else {
                    "next"
                };
                output.xml.push_str(&format!(
                    "<ModOp Type=\"{op_type}\" GUID='{menu_id}' Path=\"{path}\">\n<!-- Build Menu -->\n<Item>\n<Building>{effective}</Building>\n</Item>\n</ModOp>\n"
                ));
                menu_string.push_str(&format!("{command};{menu_id};{position_id};{emergency};"));
                output.rows_written += 1;
            }
            InsertMode::Replace => {
                if position_id == effective {
                    continue;
                }
                let replace_path = format!(
                    "/Values/ConstructionCategory/BuildingList/Item[Building='{position_id}']"
                );
                output.xml.push('\n');
                output.xml.push_str(replace_building_comment());
                output.xml.push('\n');
                output.xml.push_str(&format!(
                    "<ModOp Type=\"{ADD_PREV_SIBLING}\" GUID='{menu_id}' Path=\"{path}\">\n<Item>\n<Building>{effective}</Building>\n</Item>\n</ModOp>\n"
                ));
                output.xml.push_str(&format!(
                    "<ModOp Type=\"{ADD_PREV_SIBLING}\" GUID='{menu_id}' Path=\"/Values/ConstructionCategory/BuildingList/Item[1]\">\n<Item>\n<Building>{position_id}</Building>\n</Item>\n</ModOp>\n"
                ));
                output.xml.push_str(&format!(
                    "<ModOp Type=\"{REMOVE}\" GUID='{menu_id}' Path=\"{replace_path}\" />\n\n"
                ));
                menu_string.push_str(&format!("replace;{menu_id};{position_id};{emergency};"));
                output.rows_written += 1;
            }
        }
    }
    output.menu_string = menu_string
        .strip_suffix(';')
        .unwrap_or(&menu_string)
        .to_owned();
    Ok(output)
}

/// Remove ModOps for rows of the game's own build menus that the user deleted.
///
/// Original `OUTPUTBUILDMENU` (54533-54612) loops only over the rows still in
/// the list and writes no remove ModOp for an absent row, so the game keeps
/// it. The port writes the remove ModOp of the replace branch (54603) for
/// each `(menu GUID, factory entry GUID)` pair whose menu is no longer listed.
/// The entry is the asset that stands for the factory in that menu: its
/// ProductionChain GUID, or the factory's own GUID when it has no chain
/// (`MENUSUSING` / `GETPRODCHAIN` 47590-47601, row built at 51020-51029). It
/// is not a position marker or another building.
pub fn output_removed_menu_rows(removed: &[(&str, &str)]) -> Result<String, BuildMenuError> {
    let mut xml = String::new();
    for (menu_id, entry_id) in removed {
        let menu_id = validate_token(menu_id, "menu GUID")?;
        let entry_id = validate_token(entry_id, "factory entry GUID")?;
        xml.push_str(&format!(
            "<ModOp Type=\"{REMOVE}\" GUID='{menu_id}' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='{entry_id}']\" />\n"
        ));
    }
    Ok(xml)
}

/// `OUTPUTPOOLLISTS($OUTFILE, $GUID)` (54474–54493).
///
/// `rows` are the `LTARGETLIST` rows; the third list-view column
/// (`$NEXTLIST[2]`, modelled as [`PoolListRow::guid`]) is the target GUID.
/// The original returns without writing anything when the list is empty or a
/// row has fewer than two columns (represented here by an empty `guid`).
/// Each non-empty target list emits one `add` ModOp appending all target
/// GUIDs to `/Values/ItemEffectTargetPool/EffectTargetGUIDs` and the object
/// GUID itself to the pool list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PoolListRow {
    /// Column 1 (`$NEXTLIST[1]`, display name).
    pub name: String,
    /// Column 2 (`$NEXTLIST[2]`, target GUID).
    pub guid: String,
}

/// Output of [`output_pool_lists`].
pub fn output_pool_lists(rows: &[PoolListRow], object_guid: &str) -> Option<String> {
    let object_guid = object_guid.trim();
    if rows.is_empty() || object_guid.is_empty() {
        return None;
    }
    if rows.iter().any(|row| row.guid.trim().is_empty()) {
        return None;
    }
    let guids = rows
        .iter()
        .map(|row| row.guid.trim())
        .collect::<Vec<_>>()
        .join(",");
    let mut out = String::new();
    out.push_str(&format!(
        "<ModOp Type=\"{ADD}\" GUID='{guids}' Path=\"/Values/ItemEffectTargetPool/EffectTargetGUIDs\">\n"
    ));
    out.push_str("<!-- Pool Lists -->\n");
    out.push_str("<Item>\n");
    out.push_str(&format!("<GUID>{object_guid}</GUID>\n"));
    out.push_str("</Item>\n");
    out.push_str("</ModOp>\n");
    Some(out)
}
