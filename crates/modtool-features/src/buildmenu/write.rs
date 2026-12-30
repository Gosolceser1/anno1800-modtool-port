//! Writes new menus and production chains as mods (NEWMENUWRITEFILE 76495, NEWPRODCHAINWRITEFILE 76518).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use serde::Serialize;

use super::*;

/// `CREATEMODROOT` (55975): the empty mod for the user's own menus or chains,
/// unless it exists already.
pub fn create_custom_mod(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
) -> Result<(), BuildMenuError> {
    let path = layout.custom_assets_path(kind);
    if path.exists() {
        return Ok(());
    }
    write_document(&path, &document_from_modops()?)?;
    let tag = layout.custom_mod_dir(kind).join("modtool.tag");
    write_text_file(&tag, "[ModTool]\r\n\r\n\r\n")
}

/// One of the user's own menus or chains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomAssetEntry {
    pub guid: String,
    /// Whether a menu contains it (`//ModOp[Item/Building=<guid>]`).
    pub used: bool,
}

/// `NEWMENU_GETMODS` (76548–76571) / `NEWPRODCHAINS_GETMODS` (76644–76665):
/// the objects in `mods/<sorter>0Menus` or `0Chains`.
///
/// The original compares two flat lists and finds nothing when one object has
/// no template; here every object is looked at by itself.
pub fn custom_assets(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
) -> Result<Vec<CustomAssetEntry>, BuildMenuError> {
    let path = layout.custom_assets_path(kind);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let doc = parse_document(&path)?;
    let used: HashSet<String> = doc
        .descendants_named(doc.root(), "ModOp")
        .flat_map(|modop| modop_item_buildings(&doc, modop))
        .collect();
    Ok(doc
        .descendants_named(doc.root(), "Asset")
        .filter(|asset| {
            child_text(&doc, *asset, "Template").as_deref() == Some(kind.template_filter())
        })
        .filter_map(|asset| asset_standard_guid(&doc, asset))
        .filter(|guid| !guid.is_empty())
        .map(|guid| CustomAssetEntry {
            used: used.contains(&guid),
            guid,
        })
        .collect())
}

pub(super) fn new_asset_modop_attrs<'a>(
    layout: &BuildMenuLayout,
    id: &'a str,
) -> Vec<(&'static str, &'a str)> {
    if layout.is_mod_guid(id) {
        vec![("Type", "addnextsibling"), ("GUID", NEW_ASSET_ANCHOR_GUID)]
    } else {
        vec![("Type", "replace"), ("GUID", id), ("Path", "/")]
    }
}

pub(super) fn append_insert_menu_modop(
    doc: &mut Document,
    root: NodeId,
    insert_menu: Option<&str>,
    position_id: &str,
    fallback_position: i64,
    insert_mode: InsertMode,
    asset_guid: &str,
) -> Result<(), BuildMenuError> {
    let Some(insert_menu) = insert_menu
        .map(str::trim)
        .filter(|menu| !menu.is_empty() && *menu != "0")
    else {
        return Ok(());
    };
    let insert_menu = validate_token(insert_menu, "insert-menu GUID")?;
    if position_id.trim().is_empty() {
        return Err(BuildMenuError::Invalid(
            "position GUID is required when inserting into a menu".to_owned(),
        ));
    }
    validate_token(position_id, "position GUID")?;
    if fallback_position < 0 {
        return Err(BuildMenuError::Invalid(
            "fallback position must not be negative".to_owned(),
        ));
    }
    let path = insert_item_path(position_id.trim(), position_id.trim(), fallback_position);
    let modop = append_el_attr(
        doc,
        root,
        "ModOp",
        &[
            ("Type", insert_mode.command()),
            ("GUID", &insert_menu),
            ("Path", &path),
        ],
    )?;
    let item = append_el(doc, modop, "Item")?;
    append_el_text(doc, item, "Building", asset_guid)?;
    Ok(())
}

pub(super) fn append_text_block(
    doc: &mut Document,
    values: NodeId,
    name: &str,
    line_id: &str,
) -> Result<(), BuildMenuError> {
    let text = append_el(doc, values, "Text")?;
    let loca = append_el(doc, text, "LocaText")?;
    let english = append_el(doc, loca, "English")?;
    append_el_text(doc, english, "Text", name)?;
    append_el_text(doc, english, "Status", "Exported")?;
    append_el_text(doc, english, "ExportCount", "1")?;
    append_el_text(doc, text, "LineID", line_id)?;
    Ok(())
}

/// Input of [`append_new_menu_xml_part`] / [`new_menu_write_file`].
#[derive(Debug, Clone)]
pub struct NewMenuPart<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name before [`clean_string`] (`$TEXT`).
    pub name: &'a str,
    /// Raw icon dictionary entry (e.g. `<app>/modgraphics/data/modgraphics/icons/x.png`);
    /// the `@ScriptDir\modgraphics\` prefix is stripped for `IconFilename`.
    pub icon_raw: Option<&'a str>,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` means "save only".
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// 1-based fallback position (`$FALLBACKPOS`, `G_MENUBUTTONSTART + LASTBUTTONPRESSED`).
    pub fallback_position: i64,
    /// Insert mode (`$CMENUPOSITION` / `$G_ME_MENUMODE`).
    pub insert_mode: InsertMode,
    /// 36 menu tiles (`$ITEMARR`); empty entries are skipped.
    pub items: &'a [String],
}

/// `NEWMENUWRITEFILEXMLPART` (75531–75596).
///
/// Appends the `ConstructionCategory` asset ModOp and, when `insert_menu` is
/// set, the `Item` insertion ModOp to a `<ModOps>` DOM, then adds the
/// localized name through [`add_gui_text`].  Layout of the generated asset
/// (matching the original call order):
///
/// ```xml
/// <ModOp Type="replace" GUID="…" Path="/">            <!-- or addnextsibling 112790 -->
///   <Asset><Template>ConstructionCategory</Template>
///     <Values><Standard><GUID>…</GUID><Name>clean</Name><IconFilename>…</IconFilename></Standard>
///       <ConstructionCategory><BuildingList><Item><Building>…</Building></Item>…</BuildingList></ConstructionCategory>
///       <Text><LocaText><English><Text>original name</Text><Status>Exported</Status><ExportCount>1</ExportCount></English></LocaText><LineID>45755</LineID></Text>
///     </Values></Asset>
/// </ModOp>
/// ```
///
/// `Standard/Name` and the icon filename use the cleaned values; the
/// `LocaText` text and the language-file entry use the original `name`
/// (like `$TEXT` in the AutoIt function).
pub fn append_new_menu_xml_part(
    layout: &BuildMenuLayout,
    doc: &mut Document,
    part: &NewMenuPart<'_>,
) -> Result<usize, BuildMenuError> {
    let id = validate_token(part.id, "menu GUID")?;
    let root = root_modops(doc)?;
    let cleaned = clean_string(part.name);
    let cleaned = if cleaned.is_empty() {
        id.clone()
    } else {
        cleaned
    };
    let icon = part
        .icon_raw
        .map(|raw| strip_modgraphics_prefix(layout, raw))
        .unwrap_or_default();
    let modop = append_el_attr(doc, root, "ModOp", &new_asset_modop_attrs(layout, &id))?;
    let asset = append_el(doc, modop, "Asset")?;
    append_el_text(doc, asset, "Template", "ConstructionCategory")?;
    let values = append_el(doc, asset, "Values")?;
    let standard = append_el(doc, values, "Standard")?;
    append_el_text(doc, standard, "GUID", &id)?;
    append_el_text(doc, standard, "Name", &cleaned)?;
    append_el_text(doc, standard, "IconFilename", &icon)?;
    let category = append_el(doc, values, "ConstructionCategory")?;
    let building_list = append_el(doc, category, "BuildingList")?;
    for item_guid in part.items {
        let item_guid = item_guid.trim();
        if item_guid.is_empty() {
            continue;
        }
        validate_token(item_guid, "menu item GUID")?;
        let item = append_el(doc, building_list, "Item")?;
        append_el_text(doc, item, "Building", item_guid)?;
    }
    append_text_block(doc, values, part.name, "45755")?;
    append_insert_menu_modop(
        doc,
        root,
        part.insert_menu,
        part.position_id,
        part.fallback_position,
        part.insert_mode,
        &id,
    )?;
    add_gui_text(layout, CustomAssetKind::Menu, &id, part.name)
}

/// Input of [`append_new_prodchain_xml_part`] / [`new_prodchain_write_file`].
#[derive(Debug, Clone)]
pub struct NewProdChainPart<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name before [`clean_string`] (`$TEXT`).
    pub name: &'a str,
    /// Raw icon dictionary entry; the `@ScriptDir\modgraphics\` prefix is stripped.
    pub icon_raw: Option<&'a str>,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` means "save only".
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// 1-based fallback position (`$FALLBACKPOS`).
    pub fallback_position: i64,
    /// Insert mode (`$CMENUPOSITION` / `$G_ME_MENUMODE`).
    pub insert_mode: InsertMode,
    /// Tier slots (`$TIER0` … `$TIER3`).
    pub slots: &'a TierSlots,
}

/// `NEWPRODCHAINFILEXMLPART` (75428–75530).
///
/// Appends the `ProductionChain` asset ModOp and optional menu insertion
/// ModOp, then adds the localized text through [`add_gui_text`].  Slot mapping
/// is documented on [`TierSlots`].  Fixed deviations from the AutoIt output:
/// `<Building>` precedes `<Tier1>` (matching real chain assets and
/// `res/chain_*.xml`), and tier containers are emitted only when they have at
/// least one non-empty child (the empty `<Tier1>` container in the original
/// was an artefact of creating it before filling).  `LineID` is `14911`.
pub fn append_new_prodchain_xml_part(
    layout: &BuildMenuLayout,
    doc: &mut Document,
    part: &NewProdChainPart<'_>,
) -> Result<usize, BuildMenuError> {
    let id = validate_token(part.id, "chain GUID")?;
    let root = root_modops(doc)?;
    let cleaned = clean_string(part.name);
    let cleaned = if cleaned.is_empty() {
        id.clone()
    } else {
        cleaned
    };
    let icon = part
        .icon_raw
        .map(|raw| strip_modgraphics_prefix(layout, raw))
        .unwrap_or_default();
    let slots = part.slots;
    let modop = append_el_attr(doc, root, "ModOp", &new_asset_modop_attrs(layout, &id))?;
    let asset = append_el(doc, modop, "Asset")?;
    append_el_text(doc, asset, "Template", "ProductionChain")?;
    let values = append_el(doc, asset, "Values")?;
    let standard = append_el(doc, values, "Standard")?;
    append_el_text(doc, standard, "GUID", &id)?;
    append_el_text(doc, standard, "Name", &cleaned)?;
    append_el_text(doc, standard, "IconFilename", &icon)?;
    let chain = append_el(doc, values, "ProductionChain")?;
    let tier0 = slots.tier0.trim();
    if !tier0.is_empty() {
        validate_token(tier0, "output building GUID")?;
        append_el_text(doc, chain, "Building", tier0)?;
    }
    let mut tier1_node: Option<NodeId> = None;
    for x in 0..slots.mode.tier1_len() {
        let tier1_guid = slots.tier1[x].trim();
        if tier1_guid.is_empty() {
            continue;
        }
        let tier1_node = match tier1_node {
            Some(node) => node,
            None => {
                let node = append_el(doc, chain, "Tier1")?;
                tier1_node = Some(node);
                node
            }
        };
        validate_token(tier1_guid, "tier 1 building GUID")?;
        let item = append_el(doc, tier1_node, "Item")?;
        append_el_text(doc, item, "Building", tier1_guid)?;
        let has_tier2 = (0..2).any(|y| {
            let flat = y + x * 2;
            flat < slots.tier2.len() && !slots.tier2[flat].trim().is_empty()
        });
        if !has_tier2 {
            continue;
        }
        let mut tier2_node: Option<NodeId> = None;
        for y in 0..2 {
            let flat = y + x * 2;
            let Some(tier2_guid) = slots.tier2.get(flat).map(|value| value.trim()) else {
                continue;
            };
            if tier2_guid.is_empty() {
                continue;
            }
            let tier2_node = match tier2_node {
                Some(node) => node,
                None => {
                    let node = append_el(doc, item, "Tier2")?;
                    tier2_node = Some(node);
                    node
                }
            };
            validate_token(tier2_guid, "tier 2 building GUID")?;
            let tier2_item = append_el(doc, tier2_node, "Item")?;
            append_el_text(doc, tier2_item, "Building", tier2_guid)?;
            if slots.mode != ChainMode::Binary {
                continue;
            }
            let has_tier3 = (0..2).any(|z| {
                let flat3 = z + x * 4 + y * 2;
                flat3 < slots.tier3.len() && !slots.tier3[flat3].trim().is_empty()
            });
            if !has_tier3 {
                continue;
            }
            let mut tier3_node: Option<NodeId> = None;
            for z in 0..2 {
                let flat3 = z + x * 4 + y * 2;
                let Some(tier3_guid) = slots.tier3.get(flat3).map(|value| value.trim()) else {
                    continue;
                };
                if tier3_guid.is_empty() {
                    continue;
                }
                let tier3_node = match tier3_node {
                    Some(node) => node,
                    None => {
                        let node = append_el(doc, tier2_item, "Tier3")?;
                        tier3_node = Some(node);
                        node
                    }
                };
                validate_token(tier3_guid, "tier 3 building GUID")?;
                let tier3_item = append_el(doc, tier3_node, "Item")?;
                append_el_text(doc, tier3_item, "Building", tier3_guid)?;
            }
        }
    }
    append_text_block(doc, values, part.name, "14911")?;
    append_insert_menu_modop(
        doc,
        root,
        part.insert_menu,
        part.position_id,
        part.fallback_position,
        part.insert_mode,
        &id,
    )?;
    add_gui_text(layout, CustomAssetKind::Chain, &id, part.name)
}

/// `MERGEXML($PATCHXML, $TARGETXML)` (67477–67503) DOM equivalent: appends the
/// `<ModOp>` children of `fragment_xml` (wrapped or bare) to the end of the
/// target `<ModOps>` document.  The original copied lines up to `</ModOps>`
/// and re-appended the closing tag; the tolerant DOM does the same without
/// line-based fragility.  Returns the number of appended elements.
pub fn merge_modops_fragment(
    target: &mut Document,
    fragment_xml: &str,
) -> Result<usize, BuildMenuError> {
    let fragment_xml = fragment_xml.trim();
    if fragment_xml.is_empty() {
        return Ok(0);
    }
    let wrapped = !fragment_xml.contains("<ModOps");
    let text = if wrapped {
        format!("<ModOps>{fragment_xml}</ModOps>")
    } else {
        fragment_xml.to_owned()
    };
    let fragment = parse_text(&text)?;
    let target_root = root_modops(target)?;
    let Some(fragment_root) = fragment.root_element() else {
        return Ok(0);
    };
    let sources: Vec<NodeId> = if fragment.name(fragment_root) == Some("ModOps") {
        element_children(&fragment, fragment_root)
    } else {
        vec![fragment_root]
    };
    let mut appended = 0usize;
    for source in sources {
        if fragment.node_kind(source) != Some(NodeKind::Element) {
            continue;
        }
        let imported = import_subtree(&fragment, source, target)?;
        target.append_child(target_root, imported)?;
        appended += 1;
    }
    Ok(appended)
}

pub(super) fn resolve_icon_source(layout: &BuildMenuLayout, raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        layout.app_dir.join(path)
    }
}

pub(super) fn sanitize_file_label(label: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches('.').to_owned();
    if trimmed.is_empty() {
        sanitize_file_label(fallback, "asset")
    } else {
        trimmed
    }
}

pub(super) fn copy_icon_to_mod(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    icon_raw: Option<&str>,
) -> Result<(Option<PathBuf>, bool), BuildMenuError> {
    let Some(raw) = icon_raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok((None, false));
    };
    let stripped = strip_modgraphics_prefix(layout, raw);
    let relative = match validate_safe_relative(&stripped) {
        Ok(relative) => relative,
        Err(_) => return Ok((None, false)),
    };
    let source = resolve_icon_source(layout, raw);
    if !source.is_file() {
        return Ok((None, false));
    }
    let destination = layout.custom_mod_dir(kind).join(&relative);
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let copied = fs::copy(&source, &destination).is_ok();
    Ok((Some(destination), copied))
}

/// Report of [`new_menu_write_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NewMenuWriteReport {
    /// Requested GUID.
    pub id: String,
    /// Original display name.
    pub name: String,
    /// Cleaned file-name label (`CLEANSTRING`).
    pub clean_name: String,
    /// `EditorFiles/_lMenuMODs/<GUID> [<clean>_MOD].xml`.
    pub per_asset_file: PathBuf,
    /// `mods/<sorter>0Menus/data/config/export/main/asset/assets.xml`.
    pub aggregate_file: PathBuf,
    /// `EditorFiles/_tAll/<GUID> [<clean>_MOD].xml`.
    pub t_all_file: PathBuf,
    /// Copied icon destination, if an icon source existed.
    pub icon_file: Option<PathBuf>,
    /// True when the icon file was copied.
    pub icon_copied: bool,
    /// True when the per-asset wrapper was copied to `_tAll` (the AutoIt
    /// return value of `FileCopy`).
    pub t_all_written: bool,
    /// Number of language files updated by the final `ADDGUITEXT` call.
    pub language_files: usize,
    /// Number of aggregate ModOps removed for this GUID before re-adding.
    pub stale_modops_removed: usize,
}

/// Input of [`new_menu_write_file`].
#[derive(Debug, Clone)]
pub struct NewMenuWrite<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name (`$NAME`).
    pub name: &'a str,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` saves without inserting.
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// Fallback position (`$FALLBACKPOS`).
    pub fallback_position: i64,
    /// Insert mode (`$CMENUPOSITION` for exclusive=0, `$G_ME_MENUMODE` for 1).
    pub insert_mode: InsertMode,
    /// 36 menu tiles (`$ITEMARR`).
    pub items: &'a [String],
}

/// `NEWMENUWRITEFILE` (76495–76517).
///
/// 1. Writes `EditorFiles/_lMenuMODs/<GUID> [<clean>_MOD].xml` containing the
///    asset ModOp (and insertion ModOp when requested).
/// 2. Removes the old `//ModOp[Asset/Values/Standard/GUID="<GUID>"]` entry from
///    `mods/<sorter>0Menus/.../assets.xml`, appends the new parts and writes
///    the aggregate.
/// 3. Copies the icon into the custom mod folder (when the dictionary entry
///    points at an existing file) and the per-asset wrapper to `_tAll`.
/// 4. `ADDGUITEXT` runs from both XML part calls, so the language files are
///    created/updated in `mods/<sorter>0Menus/data/config/gui/`.
///
/// `BEAUTIFYXML` is not invoked; see the module documentation for the
/// formatting difference.  File names use [`clean_string`] with a non-empty
/// fallback (fix for unbounded names).
pub fn new_menu_write_file(
    layout: &BuildMenuLayout,
    write: &NewMenuWrite<'_>,
    icons: &IconTable,
) -> Result<NewMenuWriteReport, BuildMenuError> {
    let id = validate_token(write.id, "menu GUID")?;
    let clean_name = clean_string(write.name);
    let label = if clean_name.is_empty() {
        id.clone()
    } else {
        clean_name.clone()
    };
    let icon_raw = icons.raw(&id);
    let file_name = format!("{id} [{label}_MOD].xml");
    let per_asset_file = layout.menu_mods_dir().join(&file_name);
    let aggregate_file = layout.custom_assets_path(CustomAssetKind::Menu);
    let t_all_file = layout.t_all_dir().join(&file_name);

    let part = NewMenuPart {
        id: &id,
        name: write.name,
        icon_raw,
        insert_menu: write.insert_menu,
        position_id: write.position_id,
        fallback_position: write.fallback_position,
        insert_mode: write.insert_mode,
        items: write.items,
    };

    // 1. Per-asset wrapper file.
    let mut per_doc = document_from_modops()?;
    append_new_menu_xml_part(layout, &mut per_doc, &part)?;
    write_beautified(&per_asset_file, &per_doc)?;

    // 2. Aggregate custom-menu mod.
    let mut aggregate_doc = if aggregate_file.exists() {
        parse_document(&aggregate_file)?
    } else {
        document_from_modops()?
    };
    let stale: Vec<NodeId> = aggregate_doc
        .descendants_named(aggregate_doc.root(), "ModOp")
        .filter(|modop| modop_defines_asset(&aggregate_doc, *modop, &id))
        .collect();
    let stale_modops_removed = stale.len();
    for modop in stale {
        aggregate_doc.remove(modop)?;
    }
    let language_files = append_new_menu_xml_part(layout, &mut aggregate_doc, &part)?;
    write_beautified(&aggregate_file, &aggregate_doc)?;

    // 3. Icon and _tAll wrapper.
    let (icon_file, icon_copied) = copy_icon_to_mod(layout, CustomAssetKind::Menu, icon_raw)?;
    if let Some(parent) = t_all_file.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let t_all_written = fs::copy(&per_asset_file, &t_all_file).is_ok();

    Ok(NewMenuWriteReport {
        id,
        name: write.name.to_owned(),
        clean_name: label,
        per_asset_file,
        aggregate_file,
        t_all_file,
        icon_file,
        icon_copied,
        t_all_written,
        language_files,
        stale_modops_removed,
    })
}

/// Report of [`new_prodchain_write_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NewProdChainWriteReport {
    /// Requested GUID.
    pub id: String,
    /// Original display name.
    pub name: String,
    /// Cleaned file-name label.
    pub clean_name: String,
    /// `EditorFiles/_lProdChainMODs/<GUID> [<clean>_MOD].xml`.
    pub per_asset_file: PathBuf,
    /// `mods/<sorter>0Chains/data/config/export/main/asset/assets.xml`.
    pub aggregate_file: PathBuf,
    /// `EditorFiles/_tAll/<GUID> [<clean>_MOD].xml`.
    pub t_all_file: PathBuf,
    /// Copied icon destination, if an icon source existed.
    pub icon_file: Option<PathBuf>,
    /// True when the icon file was copied.
    pub icon_copied: bool,
    /// True when the per-asset wrapper was copied to `_tAll`.
    pub t_all_written: bool,
    /// Number of language files updated.
    pub language_files: usize,
    /// Old asset-defining ModOps removed from the aggregate.
    pub asset_modops_removed: usize,
    /// Old trigger ModOps referencing this chain removed from the aggregate.
    pub trigger_modops_removed: usize,
    /// Trigger ModOps appended from `triggers_xml`.
    pub trigger_modops_merged: usize,
}

/// Input of [`new_prodchain_write_file`].
#[derive(Debug, Clone)]
pub struct NewProdChainWrite<'a> {
    /// Asset GUID (`$ID`).
    pub id: &'a str,
    /// Display name (`$NAME`).
    pub name: &'a str,
    /// Host menu GUID (`$INSMENU`); `None`/`"0"` saves without inserting.
    pub insert_menu: Option<&'a str>,
    /// Selected object GUID (`$POSID`).
    pub position_id: &'a str,
    /// Fallback position (`$FALLBACKPOS`).
    pub fallback_position: i64,
    /// Insert mode.
    pub insert_mode: InsertMode,
    /// Tier slots.
    pub slots: &'a TierSlots,
    /// Optional trigger ModOps fragment produced by the trigger backend
    /// (`OUTPUTTRIGGERS` → `Temp/temp_trigger.xml`).  Merged into the
    /// aggregate `<sorter>0Chains` file, not into the per-asset wrapper,
    /// exactly like `MERGEXML` in the original.
    pub triggers_xml: Option<&'a str>,
}

/// `NEWPRODCHAINWRITEFILE` (76518–76547).
///
/// Mirrors the original steps: per-chain wrapper (asset + insertion), aggregate
/// cleanup of the old asset definition and trigger Unhide/Unlock references,
/// re-append, optional trigger fragment merge into the aggregate, icon copy
/// and `_tAll` wrapper copy.
pub fn new_prodchain_write_file(
    layout: &BuildMenuLayout,
    write: &NewProdChainWrite<'_>,
    icons: &IconTable,
) -> Result<NewProdChainWriteReport, BuildMenuError> {
    let id = validate_token(write.id, "chain GUID")?;
    let clean_name = clean_string(write.name);
    let label = if clean_name.is_empty() {
        id.clone()
    } else {
        clean_name.clone()
    };
    let icon_raw = icons.raw(&id);
    let file_name = format!("{id} [{label}_MOD].xml");
    let per_asset_file = layout.chain_mods_dir().join(&file_name);
    let aggregate_file = layout.custom_assets_path(CustomAssetKind::Chain);
    let t_all_file = layout.t_all_dir().join(&file_name);
    let part = NewProdChainPart {
        id: &id,
        name: write.name,
        icon_raw,
        insert_menu: write.insert_menu,
        position_id: write.position_id,
        fallback_position: write.fallback_position,
        insert_mode: write.insert_mode,
        slots: write.slots,
    };

    // 1. Per-asset wrapper: asset + insertion only.
    let mut per_doc = document_from_modops()?;
    append_new_prodchain_xml_part(layout, &mut per_doc, &part)?;
    write_beautified(&per_asset_file, &per_doc)?;

    // 2. Aggregate chain mod.
    let mut aggregate_doc = if aggregate_file.exists() {
        parse_document(&aggregate_file)?
    } else {
        document_from_modops()?
    };
    let mut stale_assets = 0usize;
    let mut stale_triggers = 0usize;
    let mut stale = Vec::new();
    for modop in aggregate_doc.descendants_named(aggregate_doc.root(), "ModOp") {
        let defines = modop_defines_asset(&aggregate_doc, modop, &id);
        let trigger = modop_trigger_references(&aggregate_doc, modop, &id);
        if defines || trigger {
            if defines {
                stale_assets += 1;
            }
            if trigger {
                stale_triggers += 1;
            }
            stale.push(modop);
        }
    }
    for modop in stale {
        aggregate_doc.remove(modop)?;
    }
    let language_files = append_new_prodchain_xml_part(layout, &mut aggregate_doc, &part)?;
    let trigger_modops_merged = match write.triggers_xml {
        Some(fragment) if !fragment.trim().is_empty() => {
            merge_modops_fragment(&mut aggregate_doc, fragment)?
        }
        _ => 0,
    };
    write_beautified(&aggregate_file, &aggregate_doc)?;

    // 3. Icon and _tAll wrapper.
    let (icon_file, icon_copied) = copy_icon_to_mod(layout, CustomAssetKind::Chain, icon_raw)?;
    if let Some(parent) = t_all_file.parent() {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let t_all_written = fs::copy(&per_asset_file, &t_all_file).is_ok();

    Ok(NewProdChainWriteReport {
        id,
        name: write.name.to_owned(),
        clean_name: label,
        per_asset_file,
        aggregate_file,
        t_all_file,
        icon_file,
        icon_copied,
        t_all_written,
        language_files,
        asset_modops_removed: stale_assets,
        trigger_modops_removed: stale_triggers,
        trigger_modops_merged,
    })
}
