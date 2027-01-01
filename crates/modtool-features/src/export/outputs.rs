//! The ModOps and texts that belong to an object.

use modtool_core::modop_type::{ADD, ADD_PREV_SIBLING, REMOVE};
use modtool_core::xml::read_xml_document;

use super::*;

/// Icon copy report (part of [`ExportResult`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IconReport {
    /// `$CURRENTICON` source path.
    pub source: Option<PathBuf>,
    /// Icon inside the mod folder.
    pub destination: Option<PathBuf>,
    /// Preview-cache icon in the app `modgraphics` folder.
    pub mirror_destination: Option<PathBuf>,
    /// The icon was written to the mod folder.
    pub copied: bool,
    /// The preview-cache icon was written.
    pub mirrored: bool,
    /// Number of icon bytes copied.
    pub bytes: u64,
}

pub(super) fn remap_path(path: &Path, stage: &Path, final_dir: &Path) -> PathBuf {
    match path.strip_prefix(stage) {
        Ok(relative) => final_dir.join(relative),
        Err(_) => path.to_path_buf(),
    }
}

pub(super) fn push_collector(collector: &mut Vec<String>, seen: &mut BTreeSet<String>, raw: &str) {
    let key = normalize_guid_text(raw);
    if key.is_empty() || key == "0" {
        return;
    }
    if seen.insert(key) {
        collector.push(raw.trim().to_owned());
    }
}

/// `//Values/Standard/GUID` values of a mod `assets.xml` for the duplicate scan.
pub(super) fn values_standard_guids(document: &Document) -> Vec<String> {
    let mut guids = Vec::new();
    for standard in document.descendants_named(document.root(), "Standard") {
        if document
            .parent(standard)
            .and_then(|parent| document.name(parent))
            != Some("Values")
        {
            continue;
        }
        for guid in document.children_named(standard, "GUID") {
            if let Some(text) = document.text_content(guid) {
                let value = text.trim();
                if !value.is_empty() {
                    guids.push(value.to_owned());
                }
            }
        }
    }
    guids
}

/// `CREATEMOD` duplicate-GUID scan (53068–53098): for every folder in
/// `new_mods`, open its `assets.xml` and report folders that contain any GUID
/// of `guids` (`$DBLARR`).
///
/// * Folders without an `assets.xml` and unreadable/malformed files are
///   skipped, like the original's `_XMLFILEOPEN(...) = -1` / `_XMLGETVALUE = -1`
///   `ContinueLoop`.
/// * GUID text is normalized before comparison (the original compared raw
///   strings and could miss `01400000001` vs `1400000001`).
/// * `exclude_folder` skips the folder being exported, so re-exporting a mod
///   with the same GUID no longer reports itself as a duplicate (the original
///   scanned the old target folder before deleting it).
/// * Hidden staging/temp folders (names starting with `.`) are ignored.
///
/// Returns the affected folder names sorted alphabetically (the original used
/// the OS directory order).
pub fn scan_duplicate_guids(
    mods_root: &Path,
    guids: &[String],
    exclude_folder: Option<&str>,
) -> Result<Vec<String>, ExportError> {
    let wanted: BTreeSet<String> = guids
        .iter()
        .map(|guid| normalize_guid_text(guid))
        .filter(|guid| !guid.is_empty() && guid != "0")
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let entries = match fs::read_dir(mods_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(mods_root, error)),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(mods_root, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if exclude_folder.is_some_and(|excluded| excluded == name) {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| io_error(&entry.path(), error))?;
        if !file_type.is_dir() {
            continue;
        }
        names.push(name);
    }
    names.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
    let mut affected = Vec::new();
    for name in names {
        let assets = mods_root.join(&name).join(ASSETS_XML_RELATIVE_PATH);
        if !assets.is_file() {
            continue;
        }
        let bytes = match fs::read(&assets) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let document = match Document::parse_bytes(&bytes) {
            Ok(document) => document,
            Err(_) => continue,
        };
        if values_standard_guids(&document)
            .iter()
            .any(|guid| wanted.contains(&normalize_guid_text(guid)))
        {
            affected.push(name);
        }
    }
    Ok(affected)
}

/// Resolve the `SAVELANGUAGES` inputs from the request.
pub(super) fn resolve_languages(
    request: &ExportRequest,
    chain_guid: Option<&str>,
) -> LanguagesRequest {
    let mut languages = request.languages.clone().unwrap_or_default();
    if languages.object_name.is_empty() {
        languages.object_name = request.object_name.clone();
    }
    if languages.desc.is_empty() {
        languages.desc = request.description.clone();
    }
    if languages.guid.is_empty() {
        languages.guid = request.object_guid.clone();
    }
    if languages.desc_guid.is_empty() {
        languages.desc_guid = request.description_guid.clone();
    }
    if languages.chain_guid.is_empty()
        && let Some(chain) = chain_guid
    {
        languages.chain_guid = chain.to_owned();
    }
    if languages.output_guid.is_empty() {
        languages.output_guid = request.object_guid.clone();
    }
    languages
}

pub(super) fn skin_field(document: &Document, field: &str) -> Option<String> {
    let root = document.root_element()?;
    let mut skins: Vec<NodeId> = Vec::new();
    if document.name(root) == Some("Skin") {
        skins.push(root);
    }
    skins.extend(document.descendants_named(root, "Skin"));
    for skin in skins {
        if let Some(node) = document.child(skin, field) {
            let value = document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// `SAVELANGUAGE` vehicle-skin branch (53933–53953): for every `$LSKINS` GUID
/// read `//Skin/SkinName` and `//Skin/SkinDescription` from its `_tAll`
/// wrapper and return the `(text GUID, text)` language entries.
///
/// `SkinName` maps to `TEXTFORID(skin GUID)`; `SkinDescription` maps to
/// `TEXTFORID(description GUID)`.  A missing wrapper or `SkinName` is skipped
/// (the original `ContinueLoop`); a missing `SkinDescription` is skipped
/// instead of crashing on an undefined array (fixed).
pub fn vehicle_skin_language_entries(
    layout: &ExportLayout,
    skin_guids: &[String],
    dictionary: &GameTextDictionary,
) -> Result<Vec<(String, String)>, ExportError> {
    let mut entries = Vec::new();
    for skin_guid in skin_guids {
        let skin_guid = skin_guid.trim();
        if skin_guid.is_empty() {
            continue;
        }
        let Some(wrapper) = find_t_all_wrapper(&layout.t_all_dir(), skin_guid, true) else {
            continue;
        };
        let document = read_xml_document(&wrapper)?;
        let Some(name_guid) = skin_field(&document, "SkinName") else {
            continue;
        };
        entries.push((name_guid, dictionary.text_for_id(skin_guid)));
        if let Some(desc_guid) = skin_field(&document, "SkinDescription") {
            let text = dictionary.text_for_id(&desc_guid);
            entries.push((desc_guid, text));
        }
    }
    Ok(entries)
}

/// Append a rendered ModOps fragment (`<ModOp>` or `<ModOps>`) to `document`.
pub(super) fn append_modops_xml(
    document: &mut Document,
    fragment_xml: &str,
) -> Result<usize, ExportError> {
    let trimmed = fragment_xml.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let wrapped = if trimmed.contains("<ModOps") {
        trimmed.to_owned()
    } else {
        format!("<ModOps>{trimmed}</ModOps>")
    };
    let fragment = Document::parse(&wrapped)?;
    let fragment_root = fragment.root_element().ok_or_else(|| {
        ExportError::InvalidInput("output fragment has no root element".to_owned())
    })?;
    let operations = modop_nodes(&fragment, fragment_root);
    let mut appended = 0usize;
    for operation in operations {
        let Some(imported) = import_node(&fragment, operation, document)? else {
            continue;
        };
        let target_root = root_named(document, "ModOps")?;
        append_child_pretty(document, target_root, imported, "")?;
        appended += 1;
    }
    Ok(appended)
}

// ---------------------------------------------------------------------------
// SAVEPRODUCT warehouse list ModOps (56135–56175)
// ---------------------------------------------------------------------------

/// Fixed storage-list GUID written by `SAVEPRODUCT` (56164–56175).
pub const PRODUCT_STORAGE_LIST_GUID: &str = "120055";

/// `Standard/IconFilename` value written by `SAVEPRODUCT` (56050–56056):
/// `data/modgraphics/icons/icon_<clean lower name>.png`.
pub fn product_icon_filename(display_name: &str) -> String {
    format!(
        "data/modgraphics/icons/icon_{}.png",
        buildmenu::clean_string(display_name)
    )
}

/// `SAVEPRODUCT` 56135–56175 warehouse-list ModOps: for each `(list_guid,
/// position)` row of `$LPRODUCTLISTS` (column 1 = list GUID, column 2 =
/// insertion position) emit the three ModOps of the source — `add` to
/// `/Values/ProductList/List`, `remove` of
/// `/Values/ProductList/List/Item[Product=<guid>]`, then `add` (empty position)
/// or `addprevsibling` at `/Values/ProductList/List/Item[Product='<pos>']` —
/// followed by the fixed `120055` `ProductStorageList/ProductList` triple.
///
/// The returned string is indented for insertion inside `<ModOps>` (2-space
/// indentation like the AutoIt file writes). Returns an empty string when
/// `guid` is blank. The caller inserts it after `OUTPUTTRIGGERS` and before
/// `SAVEDEMANDDATA` (Product `app.rs::prepare_product_export`), matching the
/// original `SAVEPRODUCT` order 56041 → 56135–56175 → 56176.
pub fn product_list_modops(guid: &str, rows: &[(String, String)]) -> String {
    let guid = guid.trim();
    if guid.is_empty() {
        return String::new();
    }
    let guid_attr = escape_xml_text(guid);
    let mut out = String::new();
    let push_item_add = |out: &mut String, op_type: &str, list: &str, path: &str| {
        let list = escape_xml_text(list);
        let path = escape_xml_text(path);
        out.push_str(&format!(
            "  <ModOp Type=\"{op_type}\" GUID=\"{list}\" Path=\"{path}\">\n    <Item>\n      <Product>{guid_attr}</Product>\n    </Item>\n  </ModOp>\n"
        ));
    };
    for (list, position) in rows {
        let list = list.trim();
        if list.is_empty() {
            continue;
        }
        push_item_add(&mut out, ADD, list, "/Values/ProductList/List");
        out.push_str(&format!(
            "  <ModOp Type=\"{REMOVE}\" GUID=\"{}\" Path=\"/Values/ProductList/List/Item[Product={guid_attr}]\" />\n",
            escape_xml_text(list)
        ));
        let position = position.trim();
        if position.is_empty() {
            push_item_add(&mut out, ADD, list, "/Values/ProductList/List");
        } else {
            push_item_add(
                &mut out,
                ADD_PREV_SIBLING,
                list,
                &format!("/Values/ProductList/List/Item[Product='{position}']"),
            );
        }
    }
    push_item_add(
        &mut out,
        ADD,
        PRODUCT_STORAGE_LIST_GUID,
        "/Values/ProductStorageList/ProductList",
    );
    out.push_str(&format!(
        "  <ModOp Type=\"{REMOVE}\" GUID=\"{PRODUCT_STORAGE_LIST_GUID}\" Path=\"/Values/ProductStorageList/ProductList/Item[Product={guid_attr}]\" />\n"
    ));
    push_item_add(
        &mut out,
        ADD,
        PRODUCT_STORAGE_LIST_GUID,
        "/Values/ProductStorageList/ProductList",
    );
    out
}

/// Validate an `assets.xml` text with `modtool-mods` (malformed XML and
/// validation errors become [`ExportError`]).
pub(super) fn validate_assets_xml(assets_xml: &str) -> Result<ModOpsDocument, ExportError> {
    let validated = ModOpsDocument::parse(assets_xml)?;
    if validated.has_errors() {
        return Err(ExportError::InvalidSaveXml(summarize_issues(
            validated.issues(),
        )));
    }
    Ok(validated)
}

/// Render every `OUTPUT*` piece and the `ModTool` block onto the save XML.
///
/// This is the in-memory part of the save pipeline: it reads `$SAVENAME`,
/// appends the production chain, pool lists, build menu, triggers and reset
/// trigger in the original order, resolves and writes the `ModTool` values
/// (`SAVEMODTOOLDATA`), validates the resulting document with
/// `modtool-mods` and scans for duplicate GUIDs.  This validation is the
/// intermediate check of the rendered text; [`build_mod`] validates the final
/// text again after effect lists and joining.  It does not write the mod
/// folder; [`build_mod`] does.  The one file side effect is the production
/// chain wrapper in `EditorFiles/_tAll`, written by the reused
/// [`output_production_chain`] exactly like the original.
pub fn render_export_outputs(request: &ExportRequest) -> Result<RenderedExport, ExportError> {
    let names = derive_export_names(
        &request.layout,
        request.editor,
        &request.object_name,
        request.mod_name.as_deref(),
        &request.region,
    )?;
    let save_bytes = request.save.load()?;
    let modops = ModOpsDocument::parse_bytes(&save_bytes)?;
    if modops.has_errors() {
        return Err(ExportError::InvalidSaveXml(summarize_issues(
            modops.issues(),
        )));
    }
    let mut document = modops.document().clone();
    root_named(&document, "ModOps")?;
    let mut registry = request.guid_registry.clone();
    let mut allocated: Vec<Guid> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    // 1. OUTPUTPRODUCTIONCHAIN.
    let mut chain_outcome: Option<ProductionChainOutcome> = None;
    let mut chain_guid: Option<String> = None;
    if let Some(chain) = &request.outputs.chain {
        let mut effective_chain_guid = chain.chain_guid.trim().to_owned();
        if effective_chain_guid == request.object_guid.trim() {
            let fresh = registry.allocate_for("production chain")?;
            allocated.push(fresh);
            effective_chain_guid = fresh.to_string();
        }
        let export = ProductionChainExport {
            icon: &chain.icon,
            object_guid: &request.object_guid,
            chain_guid: &effective_chain_guid,
            tiers: &chain.tiers,
        };
        let mut unexpected_allocation = || {
            Err(BuildMenuError::Invalid(
                "unexpected production chain GUID re-allocation".to_owned(),
            ))
        };
        let outcome = output_production_chain(
            &request.layout.build,
            &export,
            &request.names,
            &mut unexpected_allocation,
        )?;
        append_modops_xml(&mut document, &outcome.modop_xml)?;
        chain_guid = Some(outcome.chain_guid.clone());
        chain_outcome = Some(outcome);
    }

    // 2. OUTPUTPOOLLISTS.
    if !request.outputs.pools.is_empty()
        && let Some(xml) = output_pool_lists(&request.outputs.pools, &request.object_guid)
    {
        append_modops_xml(&mut document, &xml)?;
    }

    // 3. OUTPUTBUILDMENU.
    let build_menu = match &request.outputs.build_menu {
        Some(list) => {
            let output = output_build_menu(
                list,
                &request.object_guid,
                chain_guid.as_deref(),
                &request.layout.build,
            )?;
            if !output.xml.trim().is_empty() {
                append_modops_xml(&mut document, &output.xml)?;
            }
            Some(output)
        }
        None => None,
    };

    // 4. OUTPUTTRIGGERS.
    let mut trigger_generation: Option<TriggerGeneration> = None;
    let mut trigger_guids: Vec<Guid> = Vec::new();
    if let Some(trigger_request) = &request.outputs.triggers {
        let asset_guid = Guid::parse(request.object_guid.trim()).map_err(|_| {
            ExportError::InvalidInput(format!(
                "trigger output requires a numeric object GUID, got {:?}",
                request.object_guid
            ))
        })?;
        let generation = triggers::generate_triggers(
            &mut registry,
            asset_guid,
            &trigger_request.state,
            &trigger_request.options,
            &trigger_request.names,
        )?;
        append_modops_xml(&mut document, &generation.modops_xml())?;
        trigger_guids = generation.guids().collect();
        allocated.extend(trigger_guids.iter().copied());
        trigger_generation = Some(generation);
    }

    // 5. XML_OUTPUTTRIGGERRESET.
    let mut reset_trigger: Option<TriggerResetOutcome> = None;
    if request.outputs.create_reset_trigger {
        let outcome = triggers::append_trigger_reset_xml(&document.to_string(), &mut registry)?;
        if let TriggerResetOutcome::Appended { reset_guid, xml } = &outcome {
            allocated.push(*reset_guid);
            document = Document::parse(xml)?;
            root_named(&document, "ModOps")?;
        }
        reset_trigger = Some(outcome);
    }

    // 6. SAVEMODTOOLDATA: resolve defaults and insert <ModTool>.
    let mut modtool = request.modtool.clone();
    if modtool
        .menu_string
        .as_deref()
        .is_none_or(|value| value.is_empty())
        && let Some(menu) = &build_menu
        && !menu.menu_string.is_empty()
    {
        modtool.menu_string = Some(menu.menu_string.clone());
    }
    if modtool.version.is_none() && !request.layout.version.is_empty() {
        modtool.version = Some(request.layout.version.clone());
    }
    if modtool.regions.is_none() && !request.region.is_empty() {
        modtool.regions = Some(request.region.clone());
    }
    if modtool.author.is_none() && !request.layout.author.is_empty() {
        modtool.author = Some(request.layout.author.clone());
    }
    if modtool.trigger_state.is_none() {
        modtool.trigger_state = Some(TriggerState::default());
    }
    if matches!(
        request.editor,
        LegacyEditor::Farm | LegacyEditor::Factory | LegacyEditor::Public
    ) && modtool.effect_lists.is_empty()
        && !request.outputs.pools.is_empty()
    {
        modtool.effect_lists = request
            .outputs
            .pools
            .iter()
            .map(|row| row.name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
    }
    if request.editor == LegacyEditor::Factory
        && modtool
            .production_chain
            .as_deref()
            .is_none_or(|value| value.is_empty())
    {
        modtool.production_chain = Some(
            chain_guid
                .clone()
                .unwrap_or_else(|| request.object_guid.clone()),
        );
    }
    if request.editor == LegacyEditor::Item && modtool.item_craftable.is_none() {
        modtool.item_craftable = Some((false, false));
    }
    apply_modtool_data(
        &mut document,
        request.editor,
        &modtool,
        &request.layout.author,
    )?;

    // 7. Validate and collect GUIDs.
    // BEAUTIFYXML (48850)
    let assets_xml = beautify_modops(&document.to_string())
        .map_err(|error| ExportError::InvalidInput(error.to_string()))?;
    let _validated = validate_assets_xml(&assets_xml)?;
    if let Some(found) = super::anno1800::not_for_anno_1800(&assets_xml) {
        return Err(ExportError::InvalidSaveXml(found));
    }
    let mut collector: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for guid in &request.guid_collector {
        push_collector(&mut collector, &mut seen, guid);
    }
    push_collector(&mut collector, &mut seen, &request.object_guid);
    push_collector(&mut collector, &mut seen, &request.description_guid);
    if let Some(chain) = &chain_guid {
        push_collector(&mut collector, &mut seen, chain);
    }
    for guid in &trigger_guids {
        push_collector(&mut collector, &mut seen, &guid.to_string());
    }
    let duplicate_guids = scan_duplicate_guids(
        &request.layout.new_mods_dir,
        &collector,
        Some(&names.folder_name),
    )?;
    if !duplicate_guids.is_empty() {
        warnings.push(format!(
            "double GUIDs found in: {}",
            duplicate_guids.join(", ")
        ));
    }
    Ok(RenderedExport {
        assets_xml,
        modtool,
        build_menu,
        chain: chain_outcome,
        trigger_generation,
        reset_trigger,
        registry,
        allocated_guids: allocated,
        collector,
        duplicate_guids,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_duplicate_guids_lists_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("new_mods");
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            let path = mods.join(name).join(ASSETS_XML_RELATIVE_PATH);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                &path,
                "<ModOps><ModOp><Asset><Values><Standard><GUID>1400009999</GUID></Standard></Values></Asset></ModOp></ModOps>",
            )
            .unwrap();
        }
        let affected = scan_duplicate_guids(&mods, &["1400009999".to_owned()], None).unwrap();
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(affected, expected);
    }
}
