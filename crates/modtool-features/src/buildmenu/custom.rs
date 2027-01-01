//! Menus and production chains of the user: where they are used, unhook, export and delete them.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_mods::{guid_list, names_guid};
use serde::Serialize;

use super::*;
use crate::object_files::newest;

/// `GETPRODCHAIN($MGUID, $MENU = "0")` (47548–47589).
///
/// Returns the GUIDs of production chains whose output building
/// (`ProductionChain/Building`) is `building_guid`.
///
/// * `menu_id = None` / `Some("0")` searches every `*.xml` in
///   `EditorFiles/ProductionChain/` (the `FILENAMEWILD` fallback directory of
///   the original).
/// * `menu_id = Some(<menu GUID>)` first reads the menu wrapper through
///   `assets` and tries only the menu's building GUIDs as chain IDs, exactly
///   like the AutoIt branch that builds `$FLIST` from the menu's
///   `BuildingList` and then looks up `ProductionChain\<candidate>`.
///
/// The result is ordered by menu order (restricted case) or sorted file name
/// (full scan).  Unreadable/invalid chain files are skipped; a missing menu
/// wrapper yields an empty list.
pub fn production_chains_for_building(
    layout: &BuildMenuLayout,
    assets: &AssetFiles,
    building_guid: &str,
    menu_id: Option<&str>,
) -> Result<Vec<String>, BuildMenuError> {
    let target = building_guid.trim();
    if target.is_empty() {
        return Ok(Vec::new());
    }
    let chain_dir = layout.production_chain_dir();
    let mut result = Vec::new();
    match menu_id
        .map(str::trim)
        .filter(|menu| !menu.is_empty() && *menu != "0")
    {
        Some(menu) => {
            let Some(doc) = assets.document(menu)? else {
                return Ok(Vec::new());
            };
            for candidate in menu_building_values(&doc) {
                let Some(chain_file) = find_file_with_prefix(&chain_dir, &candidate) else {
                    continue;
                };
                if chain_id_from_file(&chain_file).as_deref() != Some(candidate.trim()) {
                    continue;
                }
                let chain_file = newest(&layout.editor_files(), &candidate, &chain_file);
                if !chain_file
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
                {
                    continue;
                }
                let Ok(chain_doc) = parse_document(&chain_file) else {
                    continue;
                };
                if chain_output_building(&chain_doc).as_deref() == Some(target)
                    && !result.contains(&candidate)
                {
                    result.push(candidate);
                }
            }
        }
        None => {
            for file in xml_files_in(&chain_dir)? {
                let Some(id) = chain_id_from_file(&file) else {
                    continue;
                };
                if result.contains(&id) {
                    continue;
                }
                let file = newest(&layout.editor_files(), &id, &file);
                let Ok(chain_doc) = parse_document(&file) else {
                    continue;
                };
                if chain_output_building(&chain_doc).as_deref() == Some(target) {
                    result.push(id);
                }
            }
        }
    }
    Ok(result)
}

/// `MENUSUSING($MGUID)` (47590–47623).
///
/// For a production-chain GUID `$MGUID` (or any building/product GUID) this
/// finds the custom menus whose `BuildingList` contains `$MGUID`.  If
/// `$MGUID` is the output building of one or more production chains, those
/// chain GUIDs are used instead (the original `GETPRODCHAIN($MGUID)` step).
///
/// The menu IDs are read from `EditorFiles/_lMenuAll/xml.list`; the wrappers
/// are resolved through `assets` (in the shipped distribution
/// `EditorFiles/_lGlobalBuildMenu/all/` holds them, while a configured
/// install keeps them in `EditorFiles/_tAll/`).  Menu wrappers that are
/// missing or unreadable are skipped.
pub fn menus_using(
    layout: &BuildMenuLayout,
    assets: &AssetFiles,
    mguid: &str,
) -> Result<Vec<String>, BuildMenuError> {
    let mguid = mguid.trim();
    if mguid.is_empty() {
        return Ok(Vec::new());
    }
    let mut candidates = production_chains_for_building(layout, assets, mguid, None)?;
    if candidates.is_empty() {
        candidates.push(mguid.to_owned());
    }
    let list_path = layout.menu_summary_list_path();
    if !list_path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&list_path).map_err(|source| io_error(&list_path, source))?;
    let menus: Vec<(&str, Vec<String>)> = text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter_map(|id| {
            let doc = assets.document(id).ok()??;
            let buildings = doc
                .descendants_named(doc.root(), "Building")
                .filter_map(|building| doc.text_content(building))
                .map(|value| value.trim().to_owned())
                .collect();
            Some((id, buildings))
        })
        .collect();
    // Chain by chain, and the menus of each in the order of the list (47601).
    let mut result: Vec<String> = Vec::new();
    for candidate in &candidates {
        for (id, buildings) in &menus {
            if buildings.contains(candidate) && !result.iter().any(|known| known == id) {
                result.push((*id).to_owned());
            }
        }
    }
    Ok(result)
}

pub(super) fn has_standard_guid(doc: &Document, guid: &str) -> bool {
    doc.descendants_named(doc.root(), "GUID").any(|node| {
        doc.text_content(node)
            .is_some_and(|value| value.trim() == guid)
            && doc
                .parent(node)
                .and_then(|standard| doc.parent(standard))
                .is_some_and(|values| doc.name(values) == Some("Values"))
    })
}

/// `ISCUSTOMMENU($ID)` (52363–52393): true when `mods/<sorter>0Chains` or
/// `mods/<sorter>0Menus` defines an asset with `Values/Standard/GUID = $ID`.
pub fn is_custom_menu(layout: &BuildMenuLayout, guid: &str) -> Result<bool, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(false);
    }
    for kind in [CustomAssetKind::Chain, CustomAssetKind::Menu] {
        let path = layout.custom_assets_path(kind);
        if !path.exists() {
            continue;
        }
        let doc = parse_document(&path)?;
        if has_standard_guid(&doc, guid) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Remove every `Item` with a matching `<Building>` directly below a `ModOp`
/// whose `Path` contains `ConstructionCategory` and whose `GUID` contains
/// `host_menu` (`//ModOp[contains(@Path,'ConstructionCategory') and
/// contains(@GUID,'<host>')]/Item[Building = '<id>']`).
pub(super) fn remove_menu_items_for_host(
    doc: &mut Document,
    host_menu: &str,
    building_id: &str,
) -> usize {
    let mut removals = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let path = doc.attr(modop, "Path").unwrap_or_default();
        let guid = doc.attr(modop, "GUID").unwrap_or_default();
        if !path.contains("ConstructionCategory") || !guid.contains(host_menu.trim()) {
            continue;
        }
        for item in child_elements_named(doc, modop, "Item") {
            if child_text(doc, item, "Building").as_deref() == Some(building_id.trim()) {
                removals.push(item);
            }
        }
    }
    let count = removals.len();
    for item in removals {
        let _ = doc.remove(item);
    }
    count
}

/// `DELEMPTYMODOPS` (52325–52339): delete every `<ModOp>` that has no child
/// elements (`_XMLGETVALUE("//ModOp[i]/*") = -1`).  Comments and whitespace do
/// not count as children.
pub fn remove_empty_modops(doc: &mut Document) -> usize {
    let mut removals = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let has_element_child = doc
            .children(modop)
            .any(|child| doc.node_kind(child) == Some(NodeKind::Element));
        if !has_element_child {
            removals.push(modop);
        }
    }
    let count = removals.len();
    for modop in removals {
        let _ = doc.remove(modop);
    }
    count
}

/// Report of [`delete_custom_menu`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeleteCustomMenuReport {
    /// `mods/<sorter>0Chains/...assets.xml` existed and was processed
    pub chains_updated: bool,
    /// `mods/<sorter>0Menus/...assets.xml` existed and was processed.
    pub menus_updated: bool,
    /// Number of `Item[Building=<id>]` nodes removed from host menus.
    pub items_removed: usize,
    /// Number of empty `ModOp` nodes cleaned up afterwards.
    pub empty_modops_removed: usize,
}

/// `DELCUSTOMMENU($ID)` (52340–52362).
///
/// `$HOSTMENU` is the menu GUID currently open in the preview
/// (`IBUILDMENUGUID`) and `$ID` is the object clicked in the preview
/// (`$MENUARR[$LASTBUTTONPRESSED]`).  Both `0Chains` and `0Menus` aggregates
/// are scanned; matching insertion items are deleted and empty ModOps are
/// removed.  The custom menu/chain asset itself and its text entries are
/// kept, so it can be re-inserted from the custom-menus list.
///
/// Like the original, `chains_updated`/`menus_updated` are set whenever the
/// aggregate existed, even if no item matched (the caller then refreshes the
/// build-menu database).
pub fn delete_custom_menu(
    layout: &BuildMenuLayout,
    host_menu: &str,
    building_id: &str,
) -> Result<DeleteCustomMenuReport, BuildMenuError> {
    let mut report = DeleteCustomMenuReport::default();
    for kind in [CustomAssetKind::Chain, CustomAssetKind::Menu] {
        let path = layout.custom_assets_path(kind);
        if !path.exists() {
            continue;
        }
        let mut doc = parse_document(&path)?;
        let removed = remove_menu_items_for_host(&mut doc, host_menu, building_id);
        let empty = remove_empty_modops(&mut doc);
        write_document(&path, &doc)?;
        report.items_removed += removed;
        report.empty_modops_removed += empty;
        match kind {
            CustomAssetKind::Chain => report.chains_updated = true,
            CustomAssetKind::Menu => report.menus_updated = true,
        }
    }
    Ok(report)
}

pub(super) fn modop_item_buildings(doc: &Document, modop: NodeId) -> Vec<String> {
    let mut values = Vec::new();
    for item in child_elements_named(doc, modop, "Item") {
        if let Some(building) = child_text(doc, item, "Building") {
            values.push(building);
        }
    }
    values
}

pub(super) fn modop_item_assets(doc: &Document, modop: NodeId) -> Vec<String> {
    let mut values = Vec::new();
    for item in child_elements_named(doc, modop, "Item") {
        if let Some(asset) = child_text(doc, item, "Asset") {
            values.push(asset);
        }
    }
    values
}

/// The menus into which the custom menu or chain `guid` is inserted
/// (`UNHOOKMENU` 75602–75611, `MENUINUSE` 75657); none without a file.
pub fn host_menus(menu_xml: &Path, guid: &str) -> Result<Vec<String>, BuildMenuError> {
    if !menu_xml.exists() {
        return Ok(Vec::new());
    }
    let doc = parse_document(menu_xml)?;
    let mut hosts: Vec<String> = Vec::new();
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        if !modop_item_buildings(&doc, modop)
            .iter()
            .any(|item| item == guid)
        {
            continue;
        }
        let Some(host_attr) = doc.attr(modop, "GUID") else {
            continue;
        };
        for host in guid_list(&host_attr) {
            if !hosts.iter().any(|existing| existing == host) {
                hosts.push(host.to_owned());
            }
        }
    }
    Ok(hosts)
}

/// Report of [`unhook_menu`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UnhookReport {
    /// Number of `ModOp` nodes removed.
    pub removed: usize,
    /// True when the file was rewritten.
    pub changed: bool,
}

/// `UNHOOKMENU($MENUXML, $MOD, $HOSTMENU = 0)` (75597–75656).
///
/// Removes the insertion operations that reference `mod_guid`.
///
/// * `host_menu = Some(host)` restricts removal to ModOps whose `GUID`
///   attribute names `host` as one token of a single or comma-separated list
///   (the original `$HOSTMENU` branch). When the attribute names other hosts
///   too, only the `host` token leaves the attribute; the operation and its
///   content stay for the other hosts, and every other byte of the file stays
///   as it was. An operation whose only host is `host` is removed.
/// * `host_menu = None` removes every matching insertion (the original
///   interactive `QUICKCHOICE` with all menus selected).
///
/// The original `QUICKCHOICE` dialog and the "This submenu is currently not
/// in use" info box are GUI-only.  The port removes all matching ModOps
/// (fixing the original first-match-only deletion bug) and rewrites the file
/// only when something changed.
pub fn unhook_menu(
    menu_xml: &Path,
    mod_guid: &str,
    host_menu: Option<&str>,
) -> Result<UnhookReport, BuildMenuError> {
    let mod_guid = mod_guid.trim();
    if mod_guid.is_empty() || !menu_xml.exists() {
        return Ok(UnhookReport::default());
    }
    let doc = parse_document(menu_xml)?;
    let mut edits = Vec::new();
    let mut removed = 0usize;
    for modop in doc.descendants_named(doc.root(), "ModOp") {
        let references_mod = modop_item_buildings(&doc, modop)
            .iter()
            .any(|building| building == mod_guid);
        let mut edit = ModOpEdit::Keep;
        if references_mod {
            match host_menu {
                Some(host) => {
                    let host = host.trim();
                    if let Some(raw) = doc.attr(modop, "GUID")
                        && names_guid(&raw, host)
                    {
                        let remaining: Vec<&str> = guid_list(&raw)
                            .into_iter()
                            .filter(|token| *token != host)
                            .collect();
                        if remaining.is_empty() {
                            edit = ModOpEdit::Remove;
                            removed += 1;
                        } else {
                            edit = ModOpEdit::RewriteGuid(remaining.join(","));
                        }
                    }
                }
                None => {
                    edit = ModOpEdit::Remove;
                    removed += 1;
                }
            }
        }
        edits.push(edit);
    }
    let changed = edits.iter().any(|edit| !matches!(edit, ModOpEdit::Keep));
    if changed {
        let new_text = apply_modop_edits(doc.source(), &edits);
        let encoded = doc.encode_text(&new_text);
        fs::write(menu_xml, encoded).map_err(|source| BuildMenuError::Io {
            path: menu_xml.to_path_buf(),
            source,
        })?;
    }
    Ok(UnhookReport { removed, changed })
}

enum ModOpEdit {
    Keep,
    Remove,
    RewriteGuid(String),
}

/// Apply per-`ModOp` edits to the raw text, leaving every byte not named by
/// an edit untouched.
fn apply_modop_edits(text: &str, edits: &[ModOpEdit]) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut spans: Vec<(usize, usize, String)> = Vec::new();
    let mut op_index = 0usize;
    let mut i = 0usize;
    while i < len {
        if bytes[i] == b'<' {
            if bytes[i..].starts_with(b"<!--") {
                i = skip_after(bytes, i + 4, b"-->");
                continue;
            }
            if bytes[i..].starts_with(b"<![CDATA[") {
                i = skip_after(bytes, i + 9, b"]]>");
                continue;
            }
            if bytes[i..].starts_with(b"<?") {
                i = skip_after(bytes, i + 2, b"?>");
                continue;
            }
            if bytes[i..].starts_with(b"<!") {
                i = skip_after(bytes, i + 2, b">");
                continue;
            }
            if i + 1 < len && bytes[i + 1] == b'/' {
                i = skip_after(bytes, i + 2, b">");
                continue;
            }
            let tag_start = i;
            i += 1;
            let name_start = i;
            while i < len && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'>' | b'/') {
                i += 1;
            }
            let name = &bytes[name_start..i];
            let (tag_end, self_closing, guid_span) = scan_start_tag(bytes, i);
            i = tag_end;
            if name == b"ModOp" {
                let edit = edits.get(op_index).unwrap_or(&ModOpEdit::Keep);
                op_index += 1;
                match edit {
                    ModOpEdit::Keep => {}
                    ModOpEdit::RewriteGuid(value) => {
                        if let Some((start, end)) = guid_span {
                            spans.push((start, end, value.clone()));
                        }
                    }
                    ModOpEdit::Remove => {
                        let element_end = if self_closing {
                            tag_end
                        } else {
                            modop_element_end(bytes, tag_end)
                        };
                        let (start, remove_end) =
                            standalone_line_span(bytes, tag_start, element_end);
                        spans.push((start, remove_end, String::new()));
                        i = element_end;
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    let mut out = String::with_capacity(len);
    let mut last = 0usize;
    for (start, end, replacement) in spans {
        if start >= last && end <= len {
            out.push_str(&text[last..start]);
            out.push_str(&replacement);
            last = end;
        }
    }
    out.push_str(&text[last..]);
    out
}

/// When a removed operation stands alone on its lines (only indentation before
/// it on its first line and only indentation plus a line end after its last
/// line), take the whole line(s) so no empty indented line is left behind.
fn standalone_line_span(bytes: &[u8], start: usize, end: usize) -> (usize, usize) {
    let mut line_start = start;
    while line_start > 0 && matches!(bytes[line_start - 1], b' ' | b'\t') {
        line_start -= 1;
    }
    if line_start > 0 && bytes[line_start - 1] != b'\n' {
        return (start, end);
    }
    let mut after = end;
    while after < bytes.len() && matches!(bytes[after], b' ' | b'\t') {
        after += 1;
    }
    if after + 1 < bytes.len() && bytes[after] == b'\r' && bytes[after + 1] == b'\n' {
        return (line_start, after + 2);
    }
    if after < bytes.len() && bytes[after] == b'\n' {
        return (line_start, after + 1);
    }
    if after == bytes.len() {
        return (line_start, after);
    }
    (start, end)
}

fn skip_after(bytes: &[u8], from: usize, marker: &[u8]) -> usize {
    let len = bytes.len();
    let mut i = from;
    while i < len && !bytes[i..].starts_with(marker) {
        i += 1;
    }
    (i + marker.len()).min(len)
}

/// Scan a start tag beginning at `from` (just after its name): returns the
/// position after `>`, whether it is self-closing, and the value span of its
/// `GUID` attribute when present.
fn scan_start_tag(bytes: &[u8], from: usize) -> (usize, bool, Option<(usize, usize)>) {
    let len = bytes.len();
    let mut i = from;
    let mut guid_span = None;
    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            return (len, false, guid_span);
        }
        if bytes[i] == b'>' {
            return (i + 1, false, guid_span);
        }
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'>' {
            return (i + 2, true, guid_span);
        }
        let name_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'=' | b'>' | b'/')
        {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let name = &bytes[name_start..i];
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        let value_start = i + 1;
        i = value_start;
        while i < len && bytes[i] != quote {
            i += 1;
        }
        if i >= len {
            return (len, false, guid_span);
        }
        if name == b"GUID" {
            guid_span = Some((value_start, i));
        }
        i += 1;
    }
    (len, false, guid_span)
}

fn modop_element_end(bytes: &[u8], from: usize) -> usize {
    let len = bytes.len();
    let mut i = from;
    while i < len {
        if bytes[i..].starts_with(b"<!--") {
            i = skip_after(bytes, i + 4, b"-->");
            continue;
        }
        if bytes[i..].starts_with(b"<![CDATA[") {
            i = skip_after(bytes, i + 9, b"]]>");
            continue;
        }
        if bytes[i..].starts_with(b"</ModOp") {
            return skip_after(bytes, i + 7, b">");
        }
        i += 1;
    }
    len
}

/// True when a `ModOp` defines the asset `guid`
/// (`//ModOp[Asset/Values/Standard/GUID="<guid>"]`, possibly several Assets).
pub(super) fn modop_defines_asset(doc: &Document, modop: NodeId, guid: &str) -> bool {
    child_elements_named(doc, modop, "Asset")
        .iter()
        .any(|asset| asset_standard_guid(doc, *asset).as_deref() == Some(guid))
}

/// True when a trigger `ActionUnlockAsset` list references `guid`:
/// `Asset/Values/Trigger/TriggerActions/Item/TriggerAction/Values/ActionUnlockAsset/(UnhideAssets|UnlockAssets)/Item/Asset`.
pub(super) fn modop_trigger_references(doc: &Document, modop: NodeId, guid: &str) -> bool {
    let Some(values) =
        child_element(doc, modop, "Asset").and_then(|asset| child_element(doc, asset, "Values"))
    else {
        return false;
    };
    let Some(trigger) = child_element(doc, values, "Trigger") else {
        return false;
    };
    let Some(actions) = child_element(doc, trigger, "TriggerActions") else {
        return false;
    };
    for item in child_elements_named(doc, actions, "Item") {
        let Some(action) = child_element(doc, item, "TriggerAction") else {
            continue;
        };
        let Some(action_values) = child_element(doc, action, "Values") else {
            continue;
        };
        let Some(unlock) = child_element(doc, action_values, "ActionUnlockAsset") else {
            continue;
        };
        for list_name in ["UnhideAssets", "UnlockAssets"] {
            let Some(list) = child_element(doc, unlock, list_name) else {
                continue;
            };
            for entry in child_elements_named(doc, list, "Item") {
                if child_text(doc, entry, "Asset").as_deref() == Some(guid) {
                    return true;
                }
            }
        }
    }
    false
}

/// Whether `modop` belongs to the custom menu or chain `guid`: its
/// definition, the places it is inserted at and its triggers.
pub(super) fn modop_belongs_to(doc: &Document, modop: NodeId, guid: &str) -> bool {
    let mentions = |items: Vec<String>| items.iter().any(|item| item == guid);
    modop_defines_asset(doc, modop, guid)
        || mentions(modop_item_buildings(doc, modop))
        || mentions(modop_item_assets(doc, modop))
        || modop_trigger_references(doc, modop, guid)
}

/// `$BTMENUSAVE` (75891–75916 / 76358–76384): add the ModOps of the chosen
/// menus or chains to the mod `<sorter><name>`, like WatchDog's
/// `AddModToPck`, in the game's mod folder and in `new_mods`. Older versions
/// of the same objects are replaced.
pub fn export_custom_assets(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guids: &[String],
    name: &str,
) -> Result<PathBuf, BuildMenuError> {
    let name = clean_string(name);
    if name.is_empty() {
        return Err(BuildMenuError::Invalid("no mod name".to_owned()));
    }
    let folder = format!("{}{name}", layout.sorter_prefix);
    let mod_dir = layout.mods_root.join(&folder);
    let target_path = mod_dir.join(ASSET_RELATIVE_PATH);
    let source = parse_document(&layout.custom_assets_path(kind))?;
    let mut target = if target_path.exists() {
        parse_document(&target_path)?
    } else {
        document_from_modops()?
    };
    let root = root_modops(&target)?;
    let of = |doc: &Document| -> Vec<NodeId> {
        doc.descendants_named(doc.root(), "ModOp")
            .filter(|modop| guids.iter().any(|guid| modop_belongs_to(doc, *modop, guid)))
            .collect()
    };
    for modop in of(&target) {
        target.remove(modop)?;
    }
    for modop in of(&source) {
        let copy = import_subtree(&source, modop, &mut target)?;
        target.append_child(root, copy)?;
    }
    write_document(&target_path, &target)?;
    let tag = match kind {
        CustomAssetKind::Menu => "CustMenu",
        CustomAssetKind::Chain => "ProdChain",
    };
    write_text_file(
        &mod_dir.join("modtool.tag"),
        &format!("[ModTool]\r\n{tag}\r\n"),
    )?;
    let copy = layout.target_dir().join(&folder);
    crate::modmanager::copy_dir_merge(&mod_dir, &copy)
        .map_err(|error| BuildMenuError::Invalid(error.to_string()))?;
    Ok(mod_dir)
}

/// Report of [`delete_custom_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeleteCustomAssetReport {
    /// Number of aggregate ModOps removed (asset definition, menu insertion
    /// and trigger references).
    pub modops_removed: usize,
    /// Number of `data/config/gui/texts_*.xml` files updated by
    /// [`remove_gui_text`].
    pub text_files_updated: usize,
    /// True when the aggregate file was rewritten.
    pub changed: bool,
}

/// Backend of the "Delete menu" / "Delete all" button in the new-menu and
/// new-chain dialogs (`CREATENEWMENU` 75941–75957, `CREATENEWPRODCHAIN`
/// 76385–76406): removes the asset definition, every `Item/Building` and
/// `Item/Asset` insertion and — for chains — trigger Unhide/Unlock references
/// from the aggregate `assets.xml`, then removes the localized text entries
/// from every language file.  The icon file is left in place (as in the
/// original).
pub fn delete_custom_asset(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guid: &str,
) -> Result<DeleteCustomAssetReport, BuildMenuError> {
    let guid = guid.trim();
    let mut report = DeleteCustomAssetReport::default();
    if guid.is_empty() {
        return Ok(report);
    }
    let path = layout.custom_assets_path(kind);
    if path.exists() {
        let mut doc = parse_document(&path)?;
        let removals: Vec<NodeId> = doc
            .descendants_named(doc.root(), "ModOp")
            .filter(|modop| modop_belongs_to(&doc, *modop, guid))
            .collect();
        report.modops_removed = removals.len();
        for modop in removals {
            doc.remove(modop)?;
        }
        if report.modops_removed > 0 {
            write_document(&path, &doc)?;
            report.changed = true;
        }
    }
    report.text_files_updated = remove_gui_text(layout, kind, guid)?;
    Ok(report)
}

/// `BTMENUKILL` (75917–75925 for menus, 76407–76415 for chains): delete the
/// whole custom-mod folder `mods/<sorter>0Menus` or `mods/<sorter>0Chains`.
///
/// Returns `true` when the folder existed and was removed.  The original
/// `YESNO` confirmation prompt is GUI-only; callers must ask the user first.
/// Safety: only the directory exactly named `<sorter><folder>` directly below
/// [`BuildMenuLayout::mods_root`] is ever removed.
pub fn remove_all_custom_assets(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
) -> Result<bool, BuildMenuError> {
    let expected_name = format!("{}{}", layout.sorter_prefix, kind.folder());
    let folder = layout.custom_mod_dir(kind);
    let parent_matches = folder.parent() == Some(layout.mods_root.as_path());
    let name_matches = folder.file_name().and_then(|name| name.to_str()) == Some(&expected_name);
    if !parent_matches || !name_matches {
        return Err(BuildMenuError::Invalid(format!(
            "refusing to delete unexpected custom-mod path {} (expected {} below {})",
            folder.display(),
            expected_name,
            layout.mods_root.display()
        )));
    }
    if !folder.exists() {
        return Ok(false);
    }
    fs::remove_dir_all(&folder).map_err(|source| io_error(&folder, source))?;
    Ok(true)
}
