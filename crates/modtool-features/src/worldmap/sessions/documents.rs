//! Reading and writing assets.xml and the texts of the sessions mod.

use super::*;

pub(super) fn require_modops(document: &Document, what: &str) -> Result<NodeId, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid(format!("{what} has no root element")))?;
    if document.name(root) != Some("ModOps") {
        return Err(WorldMapError::Invalid(format!(
            "{what} root is <{}>, expected <ModOps>",
            document.name(root).unwrap_or("?")
        )));
    }
    Ok(root)
}

pub(in crate::worldmap) fn parse_empty_modops() -> Result<Document, WorldMapError> {
    Document::parse("<ModOps></ModOps>").map_err(WorldMapError::from)
}

pub(in crate::worldmap) fn load_asset_document(
    layout: &WorldMapLayout,
) -> Result<(Document, bool), WorldMapError> {
    let path = layout.asset_path();
    if path.is_file() {
        let document = read_document(&path)?;
        require_modops(&document, "assets.xml")?;
        Ok((document, true))
    } else {
        Ok((parse_empty_modops()?, false))
    }
}

pub(in crate::worldmap) fn save_asset_document(
    layout: &WorldMapLayout,
    document: &Document,
) -> Result<(), WorldMapError> {
    write_modops(&layout.asset_path(), &document.to_string())?;
    Ok(())
}

/// Append XML fragments (already escaped) as children of the `<ModOps>` root.
pub(in crate::worldmap) fn append_fragments(
    document: &mut Document,
    fragments: &str,
) -> Result<usize, WorldMapError> {
    let root = require_modops(document, "assets.xml")?;
    let wrapper = format!("<Fragment>{fragments}</Fragment>");
    let source = Document::parse(&wrapper)?;
    let source_root = source
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("fragment wrapper has no root".to_owned()))?;
    let before = document.child_elements(root).count();
    import_children(document, &source, source_root, root)?;
    Ok(document.child_elements(root).count().saturating_sub(before))
}

/// Delete ModOps whose `GUID` attribute names `guid` as one comma-separated
/// token. A ModOp that also names other GUIDs keeps them: only `guid` leaves
/// its attribute, and the operation with its content stays; a ModOp that names
/// only `guid` is removed.
pub(in crate::worldmap) fn delete_modops_with_guid(
    document: &mut Document,
    guid: &str,
) -> Result<usize, WorldMapError> {
    let root = require_modops(document, "assets.xml")?;
    let modops: Vec<NodeId> = document
        .descendants_named(root, "ModOp")
        .filter(|&modop| {
            document
                .attr(modop, "GUID")
                .is_some_and(|raw| names_guid(&raw, guid))
        })
        .collect();
    let mut changed = 0usize;
    for modop in modops {
        let Some(raw) = document.attr(modop, "GUID") else {
            continue;
        };
        let remaining: Vec<&str> = guid_list(&raw)
            .into_iter()
            .filter(|token| *token != guid)
            .collect();
        if remaining.is_empty() {
            document.remove(modop)?;
        } else {
            document.set_attr(modop, "GUID", &remaining.join(","))?;
        }
        changed += 1;
    }
    Ok(changed)
}

pub(super) fn comment_text(raw: &str) -> String {
    xml_comment_text(raw)
}

pub(in crate::worldmap) fn find_texts_document(
    layout: &WorldMapLayout,
) -> Result<(Document, String), WorldMapError> {
    let german = layout.texts_path("german");
    if german.is_file() {
        let document = read_document(&german)?;
        require_modops(&document, "texts_german.xml")?;
        return Ok((document, "german".to_owned()));
    }
    for language in TEXT_LANGUAGES {
        let path = layout.texts_path(language);
        if path.is_file() {
            let document = read_document(&path)?;
            require_modops(&document, &format!("texts_{language}.xml"))?;
            return Ok((document, language.to_owned()));
        }
    }
    Ok((parse_empty_modops()?, "german".to_owned()))
}

/// Read all custom `Text` entries from the session mod's text files (German
/// preferred, then the first available language).
pub fn load_session_texts(
    layout: &WorldMapLayout,
) -> Result<BTreeMap<String, String>, WorldMapError> {
    let (document, _) = find_texts_document(layout)?;
    let root = require_modops(&document, "texts")?;
    let mut texts = BTreeMap::new();
    for node in xpath::select_nodes(&document, root, "//ModOp/Text")? {
        let Some(guid) = first_child_text(&document, node, "GUID") else {
            continue;
        };
        let guid = guid.trim().to_owned();
        if guid.is_empty() {
            continue;
        }
        let text = first_child_text(&document, node, "Text").unwrap_or_default();
        texts.insert(guid, text);
    }
    Ok(texts)
}

fn ensure_text_anchor(document: &mut Document) -> Result<NodeId, WorldMapError> {
    let root = require_modops(document, "texts")?;
    for child in document.child_elements(root) {
        if document.name(child) != Some("ModOp") {
            continue;
        }
        let is_anchor = document.attr(child, "Type").is_some_and(|value| {
            modtool_core::modop_type::is_type(&value, modtool_core::modop_type::ADD)
        }) && document
            .attr(child, "Path")
            .is_some_and(|value| value == "/TextExport/Texts");
        if is_anchor {
            return Ok(child);
        }
    }
    let anchor = document.new_element("ModOp")?;
    document.set_attr(anchor, "Type", modtool_core::modop_type::ADD)?;
    document.set_attr(anchor, "Path", "/TextExport/Texts")?;
    document.append_child(root, anchor)?;
    Ok(anchor)
}

pub(in crate::worldmap) fn set_text_entry(
    document: &mut Document,
    guid: &str,
    text: &str,
) -> Result<(), WorldMapError> {
    let anchor = ensure_text_anchor(document)?;
    let existing: Vec<NodeId> = document
        .children_named(anchor, "Text")
        .filter(|&node| {
            document
                .child(node, "GUID")
                .map(|guid_node| csharp_inner_text(document, guid_node).trim() == guid)
                .unwrap_or(false)
        })
        .collect();
    for node in existing {
        if document.parent(node).is_some() {
            document.remove(node)?;
        }
    }
    let entry = document.new_element("Text")?;
    let guid_node = document.new_element("GUID")?;
    document.set_text_content(guid_node, guid)?;
    let text_node = document.new_element("Text")?;
    if !text.is_empty() {
        document.set_text_content(text_node, text)?;
    }
    document.append_child(entry, guid_node)?;
    document.append_child(entry, text_node)?;
    document.append_child(anchor, entry)?;
    Ok(())
}

pub(super) fn remove_text_entry(
    document: &mut Document,
    guid: &str,
) -> Result<bool, WorldMapError> {
    let root = require_modops(document, "texts")?;
    let mut removed = false;
    for node in xpath::select_nodes(document, root, "//ModOp/Text")? {
        let matches = document
            .child(node, "GUID")
            .map(|guid_node| csharp_inner_text(document, guid_node).trim() == guid)
            .unwrap_or(false);
        if matches && document.parent(node).is_some() {
            document.remove(node)?;
            removed = true;
        }
    }
    Ok(removed)
}

/// Save the German text asset and copy the same bytes to the ten other
/// languages ([`TEXT_LANGUAGES`]) and to every other text file that lies
/// there already (`other_text_files`). Returns the written paths with the
/// German file first.
pub(in crate::worldmap) fn write_all_text_languages(
    layout: &WorldMapLayout,
    document: &Document,
) -> Result<Vec<PathBuf>, WorldMapError> {
    let german = layout.texts_path("german");
    save_pretty(document, &german)?;
    let bytes = fs::read(&german).map_err(|source| io_error(&german, source))?;
    let others = german
        .parent()
        .map(crate::translation::other_text_files)
        .unwrap_or_default();
    let mut written = vec![german];
    for path in TEXT_LANGUAGES
        .into_iter()
        .map(|language| layout.texts_path(language))
        .chain(others)
    {
        write_atomic(&path, &bytes)?;
        written.push(path);
    }
    Ok(written)
}

pub(in crate::worldmap) fn welcome_text(session_name: &str) -> String {
    format!("\"{session_name}\" betreten")
}
