//! The files of Research and their XML.

use super::*;

/// Escape character data for generated XML.
pub fn xml_escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape a double-quoted attribute value for generated XML.
pub fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            '\n' => out.push_str("&#xA;"),
            '\t' => out.push_str("&#x9;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Sanitise text for an XML comment: XML forbids `--` inside comments, a
/// comment ending in `-`, and most C0 control characters. The legacy
/// `_XMLCREATECOMMENTFILE` passed text through unchanged, which could make
/// MSXML fail to save (data loss).
pub fn xml_comment_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\t' | '\n' | '\r' => text.push(' '),
            '\u{0}'..='\u{1F}' | '\u{7F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => text.push(ch),
        }
    }
    while text.contains("--") {
        text = text.replace("--", "-");
    }
    while text.ends_with('-') {
        text.pop();
    }
    text
}

fn require_root(document: &Document) -> Result<NodeId, ResearchError> {
    document
        .root_element()
        .ok_or_else(|| ResearchError::Invalid("XML document has no root element".to_owned()))
}

pub(super) fn xpath_nodes(
    document: &Document,
    xpath_expression: &str,
) -> Result<Vec<NodeId>, ResearchError> {
    let root = require_root(document)?;
    Ok(xpath::select_nodes(document, root, xpath_expression)?)
}

/// The direct text/CDATAs of a node, following the MSXML node list walk in
/// `_XMLGETVALUE` (source 36293–36326):
///
/// * a node without children yields one empty value;
/// * otherwise each direct `Text`/`CDATA` child yields one value, while
///   elements, comments and processing instructions are skipped.
fn node_direct_values(document: &Document, node: NodeId) -> Vec<String> {
    let Some(first) = document.first_child(node) else {
        return vec![String::new()];
    };
    let mut values = Vec::new();
    let mut cursor = Some(first);
    while let Some(child) = cursor {
        match document.node_kind(child) {
            Some(NodeKind::Text) | Some(NodeKind::CData) => {
                values.push(csharp_inner_text(document, child));
            }
            _ => {}
        }
        cursor = document.next_sibling(child);
    }
    values
}

/// First value of a node under the `_XMLGETVALUE` rules.
fn node_first_value(document: &Document, node: NodeId) -> String {
    node_direct_values(document, node)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// Evaluate the XPath subset and return the `_XMLGETVALUE` value array.
///
/// `None` corresponds to the legacy `-1` (no matching node); `Some(values)`
/// mirrors the AutoIt array `[count, value1, ...]` without its leading count.
/// Structured errors (malformed XPath, XML edit failure) are returned as
/// [`ResearchError`] instead of being swallowed.
pub fn xml_select_values(
    document: &Document,
    xpath_expression: &str,
) -> Result<Option<Vec<String>>, ResearchError> {
    let nodes = xpath_nodes(document, xpath_expression)?;
    if nodes.is_empty() {
        return Ok(None);
    }
    let mut values = Vec::new();
    for node in nodes {
        values.extend(node_direct_values(document, node));
    }
    Ok(Some(values))
}

/// Evaluate the XPath subset and return the first text value (`$VAL[1]` in the
/// legacy callers), or `None` when nothing matched.
pub fn xml_select_value(
    document: &Document,
    xpath_expression: &str,
) -> Result<Option<String>, ResearchError> {
    let nodes = xpath_nodes(document, xpath_expression)?;
    Ok(nodes.first().map(|node| node_first_value(document, *node)))
}

/// `_XMLDELETENODE` (source 36327–36353) on a parsed document.
///
/// Returns the number of removed nodes. Deleting a non-matching path is a
/// successful no-op (the legacy function saved the document and returned `1`).
/// Whitespace-only text children are removed from each matched node first, as
/// in the original; removing the node itself removes the rest.
pub fn xml_delete_nodes(
    document: &mut Document,
    xpath_expression: &str,
) -> Result<usize, ResearchError> {
    let nodes = xpath_nodes(document, xpath_expression)?;
    let mut removed = 0usize;
    for node in nodes {
        if document.parent(node).is_none() {
            continue;
        }
        let whitespace_texts: Vec<NodeId> = document
            .children(node)
            .filter(|&child| {
                document.node_kind(child) == Some(NodeKind::Text)
                    && document
                        .text_content(child)
                        .is_some_and(|text| text.trim().is_empty())
            })
            .collect();
        for text in whitespace_texts {
            if document.parent(text).is_some() {
                document.remove(text)?;
            }
        }
        if document.parent(node).is_some() {
            document.remove(node)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Paths used by the research editor.
///
/// `app_dir` is the extracted ModTool directory (the AutoIt `@ScriptDir`);
/// `work_dir` is `Temp/Research` and can be redirected for tests while the
/// read-only source tree stays in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchLayout {
    app_dir: PathBuf,
    work_dir: PathBuf,
    editor_files: PathBuf,
}

impl ResearchLayout {
    /// Build the layout from an explicit working directory; sources are read
    /// from `<app_dir>/EditorFiles`.
    pub fn new(app_dir: impl Into<PathBuf>, work_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            editor_files: app_dir.join("EditorFiles"),
            app_dir,
            work_dir: work_dir.into(),
        }
    }

    /// Standard layout: `work_dir = <app_dir>/Temp/Research`.
    pub fn from_app_root(app_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        let work_dir = app_dir.join("Temp").join(RESEARCH_WORK_DIR_NAME);
        Self::new(app_dir, work_dir)
    }

    /// Override the `EditorFiles` source directory.
    pub fn with_editor_files(mut self, editor_files: impl Into<PathBuf>) -> Self {
        self.editor_files = editor_files.into();
        self
    }

    /// Extracted ModTool directory (`@ScriptDir`).
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// Working directory (`Temp/Research`).
    pub fn work_dir(&self) -> &Path {
        &self.work_dir
    }

    /// `EditorFiles` directory (`$G_APPDIR`).
    pub fn editor_files(&self) -> &Path {
        &self.editor_files
    }

    /// `Temp/Research` is safe to remove recursively only when it is a real
    /// subdirectory that does not coincide with the app/source tree.
    pub(super) fn validate_work_dir(&self) -> Result<(), ResearchError> {
        if self.work_dir.as_os_str().is_empty()
            || self.work_dir.parent().is_none()
            || self.work_dir == self.app_dir
            || self.work_dir == self.editor_files
        {
            return Err(ResearchError::Invalid(format!(
                "refusing to use unsafe research work directory {}",
                self.work_dir.display()
            )));
        }
        Ok(())
    }
}

/// `_GETRESEARCHSOURCEFILE` (source 69943–69949): the source *directory* whose
/// `*.xml` files `RESTORERESEARCH` copies. The legacy function returned
/// `...\Godlike\*.xml` / `...\GodlikeBonus\*.xml`; callers enumerate `*.xml`
/// here instead of embedding a wildcard in a path.
pub fn get_research_source_file(layout: &ResearchLayout, bonus_mods: bool) -> PathBuf {
    let dir = if bonus_mods {
        "GodlikeBonus"
    } else {
        "Godlike"
    };
    layout.editor_files().join(dir)
}

/// Resolve the first `<prefix>*.xml` file in `dir` (the legacy
/// `FILEFULLNAME($APPTEMP & "Research\" & $GUID & "*.xml")`). Deterministic
/// (case-insensitive name order) and `Ok(None)` when the directory is absent.
pub fn resolve_research_file(dir: &Path, prefix: &str) -> Result<Option<PathBuf>, ResearchError> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let matches = find_prefixed_xml(dir, prefix)?;
    Ok(matches.into_iter().next())
}

/// Resolve the working `ResearchFeature` asset (`120244*.xml`).
pub fn find_research_feature_file(
    layout: &ResearchLayout,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), RESEARCH_FEATURE_GUID)
}

/// Resolve the working Research Center asset (`118940*.xml`).
pub fn find_research_center_file(
    layout: &ResearchLayout,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), RESEARCH_CENTER_GUID)
}

/// Resolve a Godlike item asset by GUID.
pub fn find_godlike_file(
    layout: &ResearchLayout,
    guid: &str,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), guid)
}

/// Resolve a `ProgressBalancing` asset by GUID.
pub fn find_balance_file(
    layout: &ResearchLayout,
    guid: &str,
) -> Result<Option<PathBuf>, ResearchError> {
    resolve_research_file(layout.work_dir(), guid)
}

pub(super) fn absolute_limit_value(document: &Document) -> Result<Option<String>, ResearchError> {
    xml_select_value(document, "//ProgressBalancing/AbsoluteLimit")
}

/// Parse a millisecond value from XML text the way AutoIt's numeric `Int`
/// conversion does; malformed text becomes `0`.
pub(super) fn xml_millis(text: &str) -> i64 {
    autoit_int(text)
}
