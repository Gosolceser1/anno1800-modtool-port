//! Small helpers for files, lines and nodes.

use super::*;

use modtool_core::xml::text_of;

pub(super) fn validate_language(language: &str) -> Result<String, CacheError> {
    match SafeRelativePath::parse(language) {
        Ok(safe) if safe.components().len() == 1 && safe.components()[0] == language => {
            Ok(language.to_owned())
        }
        _ => Err(CacheError::UnsafePath(format!(
            "language {language:?} must be a single safe file-name component"
        ))),
    }
}

pub(super) fn load_include_texts(layout: &CacheLayout, log: &mut BuildLog) -> Vec<String> {
    match &layout.include_texts_path {
        Some(path) => match read_text_file(path) {
            Ok(text) => trimmed_lines(&text),
            Err(error) => {
                log.warning(
                    "include_texts_missing",
                    format!(
                        "include_texts.txt not loaded; cleanLanguage continues with the collection whitelist only: {error}"
                    ),
                    Some(path),
                );
                Vec::new()
            }
        },
        None => {
            log.info(
                "include_texts_unset",
                "no include_texts.txt configured; cleanLanguage continues with the collection whitelist only",
                None,
            );
            Vec::new()
        }
    }
}

pub(super) fn count_subdirectories(path: Option<&PathBuf>) -> usize {
    let Some(path) = path else {
        return 0;
    };
    fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .filter(modtool_core::files::is_dir)
                .count()
        })
        .unwrap_or(0)
}

pub(super) fn read_mod_author(mod_dir: &Path) -> String {
    let Some(path) = resolve_case_insensitive(mod_dir, &["modinfo.json"]) else {
        return "unknown".to_owned();
    };
    let Ok(text) = read_text_file(&path) else {
        return "unknown".to_owned();
    };
    let lines = split_text_lines(&text);
    let Some(line) = lines.iter().find(|line| line.contains("CreatorName")) else {
        return "unknown".to_owned();
    };
    let parts: Vec<&str> = line.split('"').collect();
    parts
        .get(3)
        .map(|value| (*value).to_owned())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// Resolve a relative path below `base`, matching directory entries
/// case-insensitively (the original runs on Windows).
pub(super) fn resolve_case_insensitive(base: &Path, segments: &[&str]) -> Option<PathBuf> {
    let mut current = base.to_path_buf();
    for segment in segments {
        let direct = current.join(segment);
        if direct.exists() {
            current = direct;
            continue;
        }
        let entries = fs::read_dir(&current).ok()?;
        let mut found = None;
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(segment)
            {
                found = Some(entry.path());
                break;
            }
        }
        current = found?;
    }
    Some(current)
}

pub(super) fn list_xml_files(dir: &Path) -> Result<Vec<PathBuf>, CacheError> {
    if !dir.is_dir() {
        return Err(CacheError::MissingInput(dir.to_path_buf()));
    }
    let entries = fs::read_dir(dir).map_err(|source| CacheError::io(dir, source))?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(modtool_core::files::is_file)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .map(|extension| extension.to_string_lossy().eq_ignore_ascii_case("xml"))
                .unwrap_or(false)
        })
        .collect();
    files.sort_by_cached_key(|path| {
        path.file_name()
            .map(|name| modtool_core::files::windows_order_key(&name.to_string_lossy()))
            .unwrap_or_default()
    });
    Ok(files)
}

pub(super) fn read_text_file(path: &Path) -> Result<String, CacheError> {
    let bytes = fs::read(path).map_err(|source| CacheError::io(path, source))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() % 2 == 0 {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() % 2 == 0 {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// `File.ReadAllLines` semantics: `\r\n`, `\n` and `\r` split lines; a trailing
/// line terminator does not create a final empty line.
pub(super) fn split_text_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            '\n' => lines.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Non-empty, trimmed lines from a list file (`used_templates.txt`,
/// `unsupported.guid`, `include_texts.txt`). Blank lines used to be able to
/// make `template.Contains("")` select every asset or add an empty whitelist
/// entry.
pub(super) fn trimmed_lines(text: &str) -> Vec<String> {
    split_text_lines(text)
        .into_iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

pub(super) fn read_document(path: &Path) -> Result<Document, CacheError> {
    let bytes = fs::read(path).map_err(|source| CacheError::io(path, source))?;
    // The original uses XmlDocument.Load, which rejects malformed XML; strict
    // mode matches that (Anno's `</>` closing tag is accepted in both modes).
    Document::parse_bytes_strict(&bytes).map_err(|source| CacheError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

pub(super) fn document_to_string(document: &Document) -> String {
    let mut out = String::new();
    document
        .write_to(&mut out)
        .expect("writing XML into a String cannot fail");
    out
}

/// Inner text with surrounding whitespace removed; used for GUIDs, template
/// names and other identifier-like fields.
pub(super) fn text_trimmed(document: &Document, node: NodeId) -> String {
    text_of(document, node).trim().to_owned()
}

/// Build a `key -> line position` index for `key->value` cache lines.
pub(super) fn build_line_index(lines: &[String]) -> HashMap<String, usize> {
    let mut index = HashMap::new();
    for (position, line) in lines.iter().enumerate() {
        if let Some((key, _)) = line.split_once("->") {
            index.insert(key.to_owned(), position);
        }
    }
    index
}

/// Insert `line` or replace the line with the same `key` in place, updating
/// the index.
pub(super) fn upsert_line(
    lines: &mut Vec<String>,
    index: &mut HashMap<String, usize>,
    key: &str,
    line: String,
) {
    if let Some(&position) = index.get(key) {
        lines[position] = line;
    } else {
        index.insert(key.to_owned(), lines.len());
        lines.push(line);
    }
}

/// Remove the line with `key` from an indexed cache list and re-index the
/// remaining entries. Used to clear stale region entries before re-integrating
/// an asset GUID.
pub(super) fn remove_line_key(
    lines: &mut Vec<String>,
    index: &mut HashMap<String, usize>,
    key: &str,
) -> bool {
    let Some(position) = index.remove(key) else {
        return false;
    };
    lines.remove(position);
    for (offset, line) in lines.iter().enumerate().skip(position) {
        if let Some((entry_key, _)) = line.split_once("->") {
            index.insert(entry_key.to_owned(), offset);
        }
    }
    true
}

/// Last non-empty `Values/Item/Rarity` text of an asset.
pub(super) fn asset_rarity(document: &Document, asset: NodeId) -> Option<String> {
    let values = document.child(asset, "Values")?;
    let mut rarity = None;
    for item in document.children_named(values, "Item") {
        for node in document.children_named(item, "Rarity") {
            let value = text_trimmed(document, node);
            if !value.is_empty() {
                rarity = Some(value);
            }
        }
    }
    rarity
}

/// All non-empty `Values/Object/Variations/Item/Filename` texts of an asset in
/// document order.
pub(super) fn asset_model_filenames(document: &Document, asset: NodeId) -> Vec<String> {
    let Some(values) = document.child(asset, "Values") else {
        return Vec::new();
    };
    let mut filenames = Vec::new();
    for object in document.children_named(values, "Object") {
        for variations in document.children_named(object, "Variations") {
            for item in document.children_named(variations, "Item") {
                for node in document.children_named(item, "Filename") {
                    let filename = text_trimmed(document, node);
                    if !filename.is_empty() {
                        filenames.push(filename);
                    }
                }
            }
        }
    }
    filenames
}

/// Collect every non-empty, supported `<container>/Item/Product` value in
/// document order (all inputs/outputs, not only the first two / first one as
/// in the C#), de-duplicated by exact GUID.
pub(super) fn collect_product_refs(
    document: &Document,
    asset: NodeId,
    container: &str,
    unsupported: &[String],
) -> Vec<String> {
    let Some(node) = document.find_path(asset, &["Values", "FactoryBase", container]) else {
        return Vec::new();
    };
    let mut products = Vec::new();
    for item in document.children_named(node, "Item") {
        let Some(product_node) = document.child(item, "Product") else {
            continue;
        };
        let product = text_trimmed(document, product_node);
        if product.is_empty() || unsupported.iter().any(|entry| entry == &product) {
            continue;
        }
        if !products.contains(&product) {
            products.push(product);
        }
    }
    products
}

pub(super) fn first_element_named(document: &Document, name: &str) -> Option<NodeId> {
    if let Some(root) = document.root_element()
        && document.name(root) == Some(name)
    {
        return Some(root);
    }
    document
        .root_element()
        .and_then(|root| document.descendants_named(root, name).next())
}

pub(super) fn all_elements_named(document: &Document, name: &str) -> Vec<NodeId> {
    let mut result = Vec::new();
    if let Some(root) = document.root_element() {
        if document.name(root) == Some(name) {
            result.push(root);
        }
        result.extend(document.descendants_named(root, name));
    }
    result
}

/// All elements whose ancestor chain matches `path` (`//A/B/C` style).
pub(super) fn nodes_at_path(document: &Document, path: &[&str]) -> Vec<NodeId> {
    let Some(last) = path.last().copied() else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    if let Some(root) = document.root_element() {
        candidates.push(root);
        candidates.extend(document.descendants(root));
    }
    let mut result = Vec::new();
    for node in candidates {
        if document.node_kind(node) != Some(NodeKind::Element) || document.name(node) != Some(last)
        {
            continue;
        }
        let mut ancestors: Vec<&str> = Vec::new();
        for ancestor in document.ancestors(node) {
            if let Some(name) = document.name(ancestor) {
                ancestors.push(name);
            }
        }
        if ancestors.len() < path.len() - 1 {
            continue;
        }
        let matches = path[..path.len() - 1]
            .iter()
            .rev()
            .zip(ancestors.iter())
            .all(|(expected, actual)| expected == actual);
        if matches {
            result.push(node);
        }
    }
    result
}

/// Inner text of the first `Asset/Template` inside `scope`.
pub(super) fn first_asset_template_in(document: &Document, scope: NodeId) -> Option<String> {
    let mut candidates = vec![scope];
    candidates.extend(document.descendants(scope));
    candidates.into_iter().find_map(|node| {
        let is_template = document.name(node) == Some("Template")
            && document
                .parent(node)
                .and_then(|parent| document.name(parent))
                == Some("Asset");
        is_template.then(|| text_of(document, node))
    })
}

pub(super) fn copy_subtree(
    source: &Document,
    source_node: NodeId,
    target: &mut Document,
    parent: NodeId,
) -> Result<(), XmlError> {
    match source.node_kind(source_node) {
        Some(NodeKind::Element) => {
            let Some(name) = source.name(source_node) else {
                return Ok(());
            };
            let element = target.new_element(name)?;
            for attribute in source.attrs(source_node) {
                target.set_attr(element, attribute.name(), &attribute.value())?;
            }
            target.append_child(parent, element)?;
            for child in source.children(source_node) {
                copy_subtree(source, child, target, element)?;
            }
        }
        Some(NodeKind::Text) => {
            let text = source.text_content(source_node).unwrap_or_default();
            let node = target.new_text(&text);
            target.append_child(parent, node)?;
        }
        Some(NodeKind::CData) => {
            let text = source.text_content(source_node).unwrap_or_default();
            let node = target.new_cdata(&text);
            target.append_child(parent, node)?;
        }
        Some(NodeKind::Comment) => {
            let content = source.comment(source_node).unwrap_or("");
            if let Ok(node) = target.new_comment(content) {
                target.append_child(parent, node)?;
            }
        }
        // Processing instructions, declarations, recovered markup: not copied.
        _ => {}
    }
    Ok(())
}

pub(super) fn absolute_windows_path(path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = absolute.to_string_lossy().replace('/', "\\");
    text.trim_end_matches('\\').to_owned()
}

/// Port of `RemoveInvalidChars` (lines 1047-1050): remove every character that
/// `Path.GetInvalidFileNameChars()` rejects on Windows (`" < > | : * ? \ /` and
/// control characters U+0000..=U+001F).
pub fn remove_invalid_chars(filename: &str) -> String {
    filename
        .chars()
        .filter(|character| {
            !matches!(character, '\u{0}'..='\u{1F}')
                && !matches!(
                    character,
                    '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/'
                )
        })
        .collect()
}

pub(super) fn write_line_file(path: &Path, lines: &[String]) -> Result<(), CacheError> {
    let mut text = lines.join("\r\n");
    if !lines.is_empty() {
        text.push_str("\r\n");
    }
    write_bytes_file(path, text.as_bytes())
}

pub(super) fn write_bytes_file(path: &Path, bytes: &[u8]) -> Result<(), CacheError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CacheError::io(parent, source))?;
    }
    fs::write(path, bytes).map_err(|source| CacheError::io(path, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_xml_files_returns_windows_folder_order() {
        let temp = tempfile::tempdir().unwrap();
        let names = [
            "-m.xml", "1.xml", "a.xml", "B1.xml", "b10.xml", "b9.xml", "k.xml", "_u.xml",
        ];
        for name in names {
            fs::write(temp.path().join(name), "<ModOps/>").unwrap();
        }
        let mut expected = names;
        expected.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
        assert_eq!(expected, names, "test names are in Windows folder order");

        let files = list_xml_files(temp.path()).unwrap();
        let actual: Vec<String> = files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, expected);
    }
}
