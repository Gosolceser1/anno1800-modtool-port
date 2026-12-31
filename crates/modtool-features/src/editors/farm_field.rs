//! Clones of a farm field and the sounds of a building.

use super::*;

fn copy_node_between(
    dst: &mut Document,
    src: &Document,
    node: NodeId,
    dst_parent: NodeId,
) -> Result<Option<NodeId>, EditorError> {
    use modtool_core::asset_xml::NodeKind;
    match src.node_kind(node) {
        Some(NodeKind::Element) => {
            let name = src.name(node).unwrap_or("").to_owned();
            let new = dst.new_element(&name)?;
            for attr in src.attrs(node) {
                dst.set_attr(new, attr.name(), &attr.value())?;
            }
            dst.append_child(dst_parent, new)?;
            for child in src.children(node) {
                copy_node_between(dst, src, child, new)?;
            }
            Ok(Some(new))
        }
        Some(NodeKind::Text) => {
            let text = src.text_content(node).unwrap_or_default();
            let child = dst.append_text(dst_parent, &text)?;
            Ok(Some(child))
        }
        Some(NodeKind::CData) => {
            let text = src.text_content(node).unwrap_or_default();
            let child = dst.new_cdata(&text);
            dst.append_child(dst_parent, child)?;
            Ok(Some(child))
        }
        Some(NodeKind::Comment) => {
            let text = src.comment(node).unwrap_or("");
            let child = dst.new_comment(text)?;
            dst.append_child(dst_parent, child)?;
            Ok(Some(child))
        }
        // Declarations, processing instructions, recovered raw markup are
        // not part of a copied section.
        _ => Ok(None),
    }
}

/// `COPYSECTIONXML($ID, "\Asset\Values\SoundEmitter\", tmp, "<Maintenance>")`
/// (54296–54300 / 53669–53673): replace the target asset's `SoundEmitter`
/// subtree with the `Values/SoundEmitter` section of the selected asset
/// (`$ISOUNDGUID`). `source_asset_doc` is the per-asset wrapper/document of
/// the selected sound asset; its first `<Asset>` is used. When the selected
/// asset has no `SoundEmitter`, the target section is removed (the original
/// deletes it before copying). The copy is placed before `<Maintenance>` when
/// present, otherwise appended to `<Values>`, matching the original
/// "before tag" insertion point.
///
/// Returns the number of DOM edits (0 or 1).
pub fn copy_sound_emitter(
    doc: &mut Document,
    asset: NodeId,
    source_asset_doc: &Document,
) -> Result<usize, EditorError> {
    let source_asset = first_asset(source_asset_doc).ok_or(EditorError::MissingAsset)?;
    let source_sound = path_node(source_asset_doc, source_asset, &["Values", "SoundEmitter"]);
    let target_sound = path_node(doc, asset, &["Values", "SoundEmitter"]);
    let Some(source_sound) = source_sound else {
        if let Some(target_sound) = target_sound {
            doc.remove(target_sound)?;
            return Ok(1);
        }
        return Ok(0);
    };
    if let Some(target_sound) = target_sound {
        doc.remove(target_sound)?;
    }
    let new_sound = doc.new_element("SoundEmitter")?;
    for attr in source_asset_doc.attrs(source_sound) {
        doc.set_attr(new_sound, attr.name(), &attr.value())?;
    }
    for child in source_asset_doc.children(source_sound) {
        copy_node_between(doc, source_asset_doc, child, new_sound)?;
    }
    let values = ensure_path(doc, asset, &["Values"])?;
    if let Some(maintenance) = doc.child(values, "Maintenance") {
        doc.insert_before(values, maintenance, new_sound)?;
    } else {
        doc.append_child(values, new_sound)?;
    }
    Ok(1)
}

/// Templates of farm modules without `ModuleIrrigation` (templates.xml).
const WITHOUT_IRRIGATION: [&str; 2] = ["BuffFactoryModule", "FactoryModuleElectric"];

/// Mod folder name for a cloned farm field: `"field_" & CLEANSTRING($NAME)`
/// (57997–58001).
pub fn farm_field_clone_folder(user_name: &str) -> String {
    format!("field_{}", clean_string(user_name, 1))
}

/// Result of the `CLONEFARMFIELD` asset transform (the original's
/// `MODCLONE` + `_XMLREPLACE` patches, 57994–58018).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FarmFieldClone {
    /// New cloned per-asset wrapper XML (same encoding as the source).
    pub xml: Vec<u8>,
    /// GUID of the source farm field.
    pub old_guid: String,
    /// Newly allocated GUID written to `Standard/GUID`.
    pub new_guid: String,
    /// `field_<cleaned user name>` mod folder name.
    pub mod_folder: String,
    /// User-entered farm-field display name (not written into the asset XML;
    /// the original used it for the language files / dictionary).
    pub display_name: String,
}

/// `CLONEFARMFIELD($PARENT)` (57950–58022) data part: clone the selected
/// farm-field wrapper with `MODCLONE` (delegated to
/// [`modtool_mods::clone::clone_modops_bytes`], which implements 57907–57949:
/// new GUID, `addnextsibling`/130248 operation, `Locked/DefaultLockedState=0`,
/// `Standard/ID` removal, `Standard/GUID` rewrite, everything else
/// preserved), then apply the two editor-specific patches:
///
/// * `//Values/Building/AssociatedRegions` = `Moderate;Colony01;Africa;Arctic`;
/// * unless the current region string is exactly `Africa`,
///   `//Values/ModuleIrrigation/RequiresIrrigation` = `0`
///   (the original's `_XMLREPLACE` creates the node when `ModuleIrrigation`
///   is empty, as in retail 1010273). Powered pastures and pools have no
///   irrigation in the game and get none here.
///
/// The original dialog (`GETUSERVALUE`, list view), `PICKUPMODS`, icon/label
/// updates and success message are GUI/packaging. `new_guid` is allocated by
/// the caller (`GETFREEGUID`). An empty `user_name` or an invalid GUID is an
/// error; the original silently returned from the dialog on an empty name.
pub fn clone_farm_field_wrapper(
    source_wrapper: &[u8],
    new_guid: &str,
    user_name: &str,
    current_regions: RegionSet,
) -> Result<FarmFieldClone, EditorError> {
    let user_name = user_name.trim();
    if user_name.is_empty() {
        return Err(EditorError::Invalid(
            "farm field name must not be empty".to_owned(),
        ));
    }
    let guid =
        Guid::parse(new_guid.trim()).map_err(|_| EditorError::InvalidGuid(new_guid.to_owned()))?;
    let clone = clone_modops_bytes(source_wrapper, guid, &CloneOptions::default())?;
    let mut cloned_doc = Document::parse_bytes(&clone.xml)?;
    let asset = first_asset(&cloned_doc).ok_or(EditorError::MissingAsset)?;
    let building = ensure_path(&mut cloned_doc, asset, &["Values", "Building"])?;
    set_child_text(
        &mut cloned_doc,
        building,
        "AssociatedRegions",
        FARM_FIELD_REGIONS,
    )?;
    let template = cloned_doc.child_text(asset, "Template");
    let irrigated = !template.is_some_and(|template| WITHOUT_IRRIGATION.contains(&template.trim()));
    if irrigated && current_regions.to_region_string() != "Africa" {
        let irrigation = ensure_path(&mut cloned_doc, asset, &["Values", "ModuleIrrigation"])?;
        set_child_text(&mut cloned_doc, irrigation, "RequiresIrrigation", "0")?;
    }
    Ok(FarmFieldClone {
        xml: cloned_doc.to_bytes(),
        old_guid: clone.old_guid.to_string(),
        new_guid: clone.new_guid.to_string(),
        mod_folder: farm_field_clone_folder(user_name),
        display_name: user_name.to_owned(),
    })
}
