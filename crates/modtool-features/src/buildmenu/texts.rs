//! Texts of a mod in every language (ADDGUITEXT 53852, REMOVEGUITEXT 53838).

use modtool_core::modop_type::ADD;

use super::*;

/// A new language file (53860-53864).
fn empty_texts() -> String {
    format!(
        "<?xml version=\"1.0\"?><ModOps>\r\n<ModOp Type=\"{ADD}\" Path=\"/TextExport/Texts\">\r\n</ModOp>\r\n</ModOps>"
    )
}

/// `ADDGUITEXT($MODNAME, $GUID, $TEXT, $ROOT)` (53852–53874).
///
/// For every `$G_LANGUAGE_TEXTFILES` entry below
/// `mods/<sorter><folder>/data/config/gui/`, add
/// `<ModOp Type="add" Path="/TextExport/Texts"><Text><GUID>..</GUID><Text>..</Text></Text></ModOp>`
/// (removing an older entry with the same GUID first).  Only GUIDs at or above
/// `$G_BASEGUIDLOWEST` are added, exactly like the original.
///
/// Fixed defect: if an existing language file has no `<ModOp>` child, the port
/// creates the `/TextExport/Texts` ModOp instead of silently dropping the
/// text.  Returns the number of language files touched (0 for base-game GUIDs
/// or an empty GUID).
pub fn add_gui_text(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guid: &str,
    text: &str,
) -> Result<usize, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() || !layout.is_mod_guid(guid) {
        return Ok(0);
    }
    let mut touched = 0usize;
    for path in text_paths(layout, kind) {
        let mut doc = if path.exists() {
            parse_document(&path)?
        } else {
            parse_text(&empty_texts())?
        };
        let root = root_modops(&doc)?;
        // Remove older Text entries with the same GUID anywhere below ModOps.
        let mut stale = Vec::new();
        for modop in doc.descendants_named(doc.root(), "ModOp") {
            for text_node in child_elements_named(&doc, modop, "Text") {
                if child_text(&doc, text_node, "GUID").as_deref() == Some(guid) {
                    stale.push(text_node);
                }
            }
        }
        for text_node in stale {
            doc.remove(text_node)?;
        }
        let modop = match child_elements_named(&doc, root, "ModOp").first() {
            Some(modop) => *modop,
            None => append_el_attr(
                &mut doc,
                root,
                "ModOp",
                &[("Type", ADD), ("Path", "/TextExport/Texts")],
            )?,
        };
        // _XMLCREATECHILDNODE puts a line break behind every new element.
        let entry = append_el(&mut doc, modop, "Text")?;
        doc.append_text(modop, "\r\n")?;
        doc.append_text(entry, "\r\n")?;
        for (name, value) in [("GUID", guid), ("Text", text)] {
            append_el_text(&mut doc, entry, name, value)?;
            doc.append_text(entry, "\r\n")?;
        }
        write_document(&path, &doc)?;
        touched += 1;
    }
    Ok(touched)
}

/// The language files of a custom text folder: the layout's list, then every
/// other `texts_*.xml` that lies there already, so that a file of a language
/// the game cannot show stays in step (`translation::other_text_files`).
fn text_paths(layout: &BuildMenuLayout, kind: CustomAssetKind) -> Vec<PathBuf> {
    let dir = layout.custom_text_dir(kind);
    let listed: Vec<&str> = layout
        .text_files
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    let mut paths: Vec<PathBuf> = listed.iter().map(|name| dir.join(name)).collect();
    for other in crate::translation::other_text_files(&dir) {
        let name = other
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !listed.iter().any(|known| known.eq_ignore_ascii_case(&name)) {
            paths.push(other);
        }
    }
    paths
}

/// `REMOVEGUITEXT($MODNAME, $GUID, $ROOT)` (53838–53851): remove
/// `//ModOp/Text[GUID=<guid>]` from every existing language file.
/// Returns the number of modified language files.
pub fn remove_gui_text(
    layout: &BuildMenuLayout,
    kind: CustomAssetKind,
    guid: &str,
) -> Result<usize, BuildMenuError> {
    let guid = guid.trim();
    if guid.is_empty() {
        return Ok(0);
    }
    let mut touched = 0usize;
    for path in text_paths(layout, kind) {
        if !path.exists() {
            continue;
        }
        let mut doc = parse_document(&path)?;
        let mut stale = Vec::new();
        for modop in doc.descendants_named(doc.root(), "ModOp") {
            for text_node in child_elements_named(&doc, modop, "Text") {
                if child_text(&doc, text_node, "GUID").as_deref() == Some(guid) {
                    stale.push(text_node);
                }
            }
        }
        if stale.is_empty() {
            continue;
        }
        for text_node in stale {
            doc.remove(text_node)?;
        }
        write_document(&path, &doc)?;
        touched += 1;
    }
    Ok(touched)
}
