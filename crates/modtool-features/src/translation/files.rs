//! Reading and writing text files.

use super::*;

use modtool_core::xml::text_of;

/// Insertion-ordered string map with `DICTREPLACE` semantics: replacing an
/// existing key removes it and appends the new value at the end, matching
/// `Scripting.Dictionary.Remove` + `Add`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct OrderedTextMap {
    entries: Vec<(String, String)>,
    index: HashMap<String, usize>,
}

impl OrderedTextMap {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.index
            .get(key)
            .map(|&position| self.entries[position].1.as_str())
    }

    pub(super) fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    /// Insert only when the key is not present (first non-empty value wins).
    fn insert_if_absent(&mut self, key: &str, value: &str) -> bool {
        if self.index.contains_key(key) {
            return false;
        }
        self.replace(key, value);
        true
    }

    pub(super) fn replace(&mut self, key: &str, value: &str) {
        if let Some(position) = self.index.remove(key) {
            self.entries.remove(position);
            for (offset, entry) in self.entries.iter().enumerate().skip(position) {
                self.index.insert(entry.0.clone(), offset);
            }
        }
        let position = self.entries.len();
        self.entries.push((key.to_owned(), value.to_owned()));
        self.index.insert(key.to_owned(), position);
    }
}

/// Escape character data for generated XML files (semantic text -> markup).
pub(super) fn escape_xml_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            // Escape CR so XML parser newline normalization does not turn a
            // caller-supplied CRLF/CR into LF on the next read.
            '\r' => output.push_str("&#13;"),
            other => output.push(other),
        }
    }
    output
}

/// Read a required file, mapping a missing file to [`TranslationError::MissingFile`].
pub(super) fn read_required_bytes(path: &Path) -> Result<Vec<u8>, TranslationError> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            Err(TranslationError::MissingFile(path.to_path_buf()))
        }
        Err(source) => Err(io_error(path, source)),
    }
}

pub(super) fn parse_document_bytes(
    path: &Path,
    bytes: &[u8],
) -> Result<Document, TranslationError> {
    Document::parse_bytes(bytes).map_err(|source| TranslationError::Xml {
        path: path.to_path_buf(),
        source,
    })
}

/// Read and parse an XML file with the tolerant DOM; a missing file is an error.
pub(super) fn read_document(path: &Path) -> Result<Document, TranslationError> {
    let bytes = read_required_bytes(path)?;
    parse_document_bytes(path, &bytes)
}

/// Write bytes atomically: temp file in the destination directory, then rename.
pub(super) fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), TranslationError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "translation".to_owned());
    let temp_path = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(source) = fs::write(&temp_path, bytes) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error(&temp_path, source));
    }
    if let Err(source) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error(path, source));
    }
    Ok(())
}

pub(super) fn write_text(path: &Path, text: &str) -> Result<(), TranslationError> {
    write_bytes(path, text.as_bytes())
}

/// Owned content of a whitespace-only text node.
fn whitespace_text(document: &Document, node: NodeId) -> Option<String> {
    if document.node_kind(node) != Some(NodeKind::Text) {
        return None;
    }
    let text = text_of(document, node);
    text.chars().all(char::is_whitespace).then_some(text)
}

/// Append `child` to `parent` while keeping simple element-only XML readable.
///
/// The tolerant DOM normally preserves existing whitespace and serializes new
/// nodes compactly. To keep generated/edited language files readable, this
/// inserts a newline + copied child indentation before `child` (and a closing
/// newline when the parent previously had no children). Files with mixed
/// content are left to plain DOM serialization.
pub(super) fn append_pretty_child(
    document: &mut Document,
    parent: NodeId,
    child: NodeId,
    default_indent_unit: &str,
) -> Result<(), XmlError> {
    let has_non_whitespace_text = document.children(parent).any(|node| {
        document.node_kind(node) == Some(NodeKind::Text)
            && document
                .text_content(node)
                .is_some_and(|text| !text.chars().all(char::is_whitespace))
    });
    if has_non_whitespace_text {
        return document.append_child(parent, child);
    }

    let parent_indent = document
        .prev_sibling(parent)
        .and_then(|previous| whitespace_text(document, previous))
        .and_then(|whitespace| {
            whitespace
                .rfind('\n')
                .map(|index| whitespace[index + 1..].to_owned())
        })
        .unwrap_or_default();

    let element_children: Vec<NodeId> = document.child_elements(parent).collect();
    let existing_child_indent = element_children.iter().find_map(|&element| {
        let previous = document.prev_sibling(element)?;
        let whitespace = whitespace_text(document, previous)?;
        let index = whitespace.rfind('\n')?;
        Some(whitespace[index + 1..].to_owned())
    });
    let child_indent =
        existing_child_indent.unwrap_or_else(|| format!("{parent_indent}{default_indent_unit}"));

    let trailing_whitespace = document
        .last_child(parent)
        .filter(|&last| whitespace_text(document, last).is_some_and(|text| text.contains('\n')));

    let leading = document.new_text(&format!("\n{child_indent}"));
    if let Some(trailing) = trailing_whitespace {
        document.insert_before(parent, trailing, leading)?;
        document.insert_before(parent, trailing, child)?;
    } else {
        document.append_child(parent, leading)?;
        document.append_child(parent, child)?;
        let closing = document.new_text(&format!("\n{parent_indent}"));
        document.append_child(parent, closing)?;
    }
    Ok(())
}

/// Remove an element together with the whitespace that indents it, so deleted
/// list entries do not leave blank lines behind.
pub(super) fn remove_node_tidy(document: &mut Document, node: NodeId) -> Result<(), XmlError> {
    if let Some(previous) = document.prev_sibling(node)
        && whitespace_text(document, previous).is_some_and(|text| text.contains('\n'))
    {
        document.remove(previous)?;
    }
    document.remove(node)
}

pub(super) fn require_root(
    document: &Document,
    path: &Path,
    expected: &'static str,
) -> Result<NodeId, TranslationError> {
    match document.root_element() {
        Some(root) if document.name(root) == Some(expected) => Ok(root),
        Some(root) => Err(TranslationError::UnexpectedRoot {
            path: path.to_path_buf(),
            expected,
            found: document.name(root).map(str::to_owned),
        }),
        None => Err(TranslationError::UnexpectedRoot {
            path: path.to_path_buf(),
            expected,
            found: None,
        }),
    }
}

/// All elements named `name`, including a root of that name when present.
pub(super) fn elements_with_root_named(document: &Document, name: &str) -> Vec<NodeId> {
    let mut items = Vec::new();
    if let Some(root) = document.root_element()
        && document.name(root) == Some(name)
    {
        items.push(root);
    }
    items.extend(document.descendants_named(document.root(), name));
    items
}

/// Non-empty direct `<gui>` values of every `<Item>`, in document order.
pub(super) fn collect_gui_values(document: &Document) -> Vec<String> {
    let mut values = Vec::new();
    for item in elements_with_root_named(document, "Item") {
        for gui in document.children_named(item, "gui") {
            let value = text_of(document, gui);
            if !value.is_empty() {
                values.push(value);
            }
        }
    }
    values
}

/// Effective GUI dictionary for `CREATEGUITRANS`: empty translations are
/// ignored and, for duplicate GUI keys, the first non-empty translation wins
/// (preserving AutoIt's first-match order while fixing blank entries such as
/// the shipped `GUID is in use by`).
pub(super) fn build_gui_entries(document: &Document) -> OrderedTextMap {
    let mut entries = OrderedTextMap::new();
    for item in elements_with_root_named(document, "Item") {
        let mut guis = Vec::new();
        for gui in document.children_named(item, "gui") {
            let value = text_of(document, gui);
            if !value.is_empty() {
                guis.push(value);
            }
        }
        if guis.is_empty() {
            continue;
        }
        let translation = document
            .children_named(item, "trans")
            .map(|trans| text_of(document, trans))
            .find(|translation| !translation.is_empty());
        let Some(translation) = translation else {
            continue;
        };
        for gui in guis {
            entries.insert_if_absent(&gui, &translation);
        }
    }
    entries
}

/// Rows behind `REFRESHTRANSLIST`, paired per `<Item>` instead of zipping the
/// two global `//Item/gui` and `//Item/trans` lists.
pub(super) fn build_gui_rows(document: &Document) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for item in elements_with_root_named(document, "Item") {
        let mut guis = Vec::new();
        for gui in document.children_named(item, "gui") {
            let value = text_of(document, gui);
            if !value.is_empty() {
                guis.push(value);
            }
        }
        let translation = document
            .children_named(item, "trans")
            .map(|trans| text_of(document, trans))
            .find(|translation| !translation.is_empty());
        if guis.is_empty() {
            if let Some(translation) = translation {
                rows.push((String::new(), translation));
            }
        } else {
            let translation = translation.unwrap_or_default();
            for gui in guis {
                rows.push((gui.clone(), translation.clone()));
            }
        }
    }
    rows
}

/// Build a detached two-child element `<outer><first>..</first><second>..</second></outer>`.
pub(super) fn build_two_child_element(
    document: &mut Document,
    outer: &str,
    first_name: &str,
    first_text: &str,
    second_name: &str,
    second_text: &str,
) -> Result<NodeId, XmlError> {
    let item = document.new_element(outer)?;
    let first = document.new_element(first_name)?;
    document.set_text_content(first, first_text)?;
    document.append_child(item, first)?;
    let second = document.new_element(second_name)?;
    document.set_text_content(second, second_text)?;
    document.append_child(item, second)?;
    Ok(item)
}

pub(super) fn render_empty_translations() -> String {
    "<?xml version=\"1.0\"?>\n<Translations>\n</Translations>\n".to_owned()
}

/// Fresh `<Translations>` file where every seed GUI string maps to itself.
pub(super) fn render_translations_from_guis(guis: &[String]) -> String {
    let mut output = String::from("<?xml version=\"1.0\"?>\n<Translations>\n");
    for gui in guis {
        output.push_str("\t<Item>\n\t\t<gui>");
        output.push_str(&escape_xml_text(gui));
        output.push_str("</gui>\n\t\t<trans>");
        output.push_str(&escape_xml_text(gui));
        output.push_str("</trans>\n\t</Item>\n");
    }
    output.push_str("</Translations>\n");
    output
}

/// True when a `<Translations>` root has no element content or comments yet.
pub(super) fn is_bare_translations(document: &Document, root: NodeId) -> bool {
    document.children(root).all(|child| {
        document.node_kind(child) == Some(NodeKind::Text)
            && document
                .text_content(child)
                .is_some_and(|text| text.chars().all(char::is_whitespace))
    })
}

pub(super) fn read_deduplicated_seed_guis(seed: &Path) -> Result<Vec<String>, TranslationError> {
    let document = read_document(seed)?;
    let mut seen = HashSet::new();
    let mut guis = Vec::new();
    for gui in collect_gui_values(&document) {
        if seen.insert(gui.clone()) {
            guis.push(gui);
        }
    }
    if guis.is_empty() {
        return Err(TranslationError::EmptySeed(seed.to_path_buf()));
    }
    Ok(guis)
}

/// The `GUID->text` lines of a text table (`CREATELANGUAGE`, 44247): only lines
/// that start with a number, and the first text of a GUID counts. A table made
/// before 2027 still holds the game's marks for texts never written
/// ([`modtool_core::game_text::is_placeholder`]); they are left out.
pub fn read_text_table(path: &Path) -> std::io::Result<HashMap<String, String>> {
    let bytes = fs::read(path)?;
    let mut texts = HashMap::new();
    for line in String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .lines()
    {
        let start: String = line.chars().take(2).collect();
        if autoit_int(&start) > 0
            && let Some((guid, text)) = line.split_once("->")
            && !modtool_core::game_text::is_placeholder(text)
        {
            texts
                .entry(guid.to_owned())
                .or_insert_with(|| txt_correct_strange_hex(text));
        }
    }
    Ok(texts)
}
