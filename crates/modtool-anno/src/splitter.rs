use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use modtool_core::path::SafeRelativePath;
use thiserror::Error;

use crate::catalog::{asset_definition_nodes, build_catalog_from_document};

#[derive(Debug, Clone, Default)]
pub struct SplitOptions {
    /// Exact template names to split. Empty means all template kinds.
    pub templates: BTreeSet<String>,
    /// Exact GUIDs to split. Empty means all GUIDs.
    pub guids: BTreeSet<String>,
    /// Write files under `<out>/<Template>/...`.
    pub by_template: bool,
    /// Replace existing files instead of failing.
    pub overwrite: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct SplitSummary {
    pub asset_count: usize,
    pub matched_assets: usize,
    pub written_files: usize,
    pub skipped_missing_guid: usize,
}

#[derive(Debug, Error)]
pub enum SplitError {
    #[error(transparent)]
    Xml(#[from] XmlError),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot serialize {0:?}: unsupported XML node kind in an <Asset> subtree")]
    UnsupportedNode(&'static str),
    #[error("unsafe generated file path: {0}")]
    UnsafePath(String),
}

/// Split an `assets.xml` file into the original ModTool-style per-asset
/// wrapper files: `<GUID> [<Name>].xml`, each containing
/// `<ModOps><ModOp GUID="…" Type="Replace" Path="/"><Asset>…</Asset></ModOp></ModOps>`.
pub fn split_file(
    assets_xml: &Path,
    out_dir: &Path,
    options: &SplitOptions,
) -> Result<SplitSummary, SplitError> {
    let bytes = fs::read(assets_xml).map_err(|source| SplitError::Io {
        path: assets_xml.to_path_buf(),
        source,
    })?;
    split_bytes(&bytes, out_dir, options)
}

pub fn split_bytes(
    bytes: &[u8],
    out_dir: &Path,
    options: &SplitOptions,
) -> Result<SplitSummary, SplitError> {
    let document = Document::parse_bytes(bytes)?;
    if document.root_element().is_none() {
        return Ok(SplitSummary::default());
    }
    let nodes = asset_definition_nodes(&document);
    // Resolve BaseAssetGUID inheritance once so both --template filters and
    // --by-template folders classify derived assets under their real template.
    let catalog = build_catalog_from_document(&document);
    let effective_by_guid: HashMap<&str, &str> = catalog
        .assets
        .iter()
        .map(|asset| (asset.guid.as_str(), asset.effective_template.as_str()))
        .collect();
    fs::create_dir_all(out_dir).map_err(|source| SplitError::Io {
        path: out_dir.to_path_buf(),
        source,
    })?;

    let mut summary = SplitSummary {
        asset_count: nodes.len(),
        ..SplitSummary::default()
    };
    let mut used_names = HashSet::new();
    for node in nodes {
        let declared_template = document
            .child_text(node, "Template")
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        let guid = document
            .path_text(node, &["Values", "Standard", "GUID"])
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        // Fall back to the declared template when the GUID is empty or a
        // duplicate (the catalog keeps the first occurrence's chain).
        let template = if !guid.is_empty() {
            effective_by_guid
                .get(guid.as_str())
                .filter(|effective| !effective.is_empty())
                .map(|effective| (*effective).to_owned())
                .unwrap_or_else(|| declared_template.clone())
        } else {
            declared_template.clone()
        };
        if !options.guids.is_empty() && !options.guids.contains(&guid) {
            continue;
        }
        if !options.templates.is_empty() && !options.templates.contains(&template) {
            continue;
        }
        summary.matched_assets += 1;
        if guid.is_empty() {
            summary.skipped_missing_guid += 1;
            continue;
        }
        let name = document
            .path_text(node, &["Values", "Standard", "Name"])
            .map(|text| text.into_owned())
            .unwrap_or_default();
        let mut xml = String::from("<ModOps><ModOp GUID=\"");
        xml.push_str(&escape_attribute(&guid));
        xml.push_str("\" Type=\"Replace\" Path=\"/\">");
        serialize_element(&document, node, &mut xml)?;
        xml.push_str("</ModOp></ModOps>\n");

        let template_dir = if options.by_template {
            sanitize_component(&template, "Unknown")
        } else {
            String::new()
        };
        let mut relative = if template_dir.is_empty() {
            filename_for(&guid, &name)
        } else {
            format!("{template_dir}/{}", filename_for(&guid, &name))
        };
        let mut counter = 1u32;
        loop {
            let existing_key = relative.to_ascii_lowercase();
            if used_names.insert(existing_key) {
                break;
            }
            counter += 1;
            let suffix = format!("~{}", counter);
            let slash = relative.rfind('/');
            relative = if let Some(slash) = slash {
                format!(
                    "{}{}{}",
                    &relative[..=slash],
                    suffix,
                    &relative[slash + 1..]
                )
            } else {
                format!("{suffix}{relative}")
            };
        }
        let safe = SafeRelativePath::parse(&relative)
            .map_err(|_| SplitError::UnsafePath(relative.clone()))?;
        let target = out_dir.join(safe.as_path());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|source| SplitError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let mut open = OpenOptions::new();
        open.write(true);
        if options.overwrite {
            open.create(true).truncate(true);
        } else {
            open.create_new(true);
        }
        let mut file = open.open(&target).map_err(|source| SplitError::Io {
            path: target.clone(),
            source,
        })?;
        file.write_all(xml.as_bytes())
            .map_err(|source| SplitError::Io {
                path: target.clone(),
                source,
            })?;
        summary.written_files += 1;
    }
    Ok(summary)
}

/// Serialize one `<Asset>` definition in the same XML dialect used inside a
/// split `<ModOps>` wrapper. Useful for inspection and for building single
/// asset edits without writing a file first.
pub fn serialize_asset_xml(document: &Document, node: NodeId) -> Result<String, SplitError> {
    let mut xml = String::new();
    serialize_element(document, node, &mut xml)?;
    Ok(xml)
}

fn filename_for(guid: &str, name: &str) -> String {
    let clean_guid = sanitize_component(guid, "Asset");
    let clean_name = sanitize_component(name, &clean_guid);
    format!("{clean_guid} [{clean_name}].xml")
}

fn sanitize_component(raw: &str, fallback: &str) -> String {
    let mut result = String::new();
    for character in raw.chars().take(64) {
        if character.is_control()
            || matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            )
        {
            result.push('_');
        } else {
            result.push(character);
        }
    }
    let result = result.trim_end_matches([' ', '.']).to_owned();
    if result.is_empty() {
        return sanitize_component(fallback, "Asset");
    }
    // Reserved Windows device names are unsafe as path components.
    if SafeRelativePath::parse(&result).is_err() {
        format!("_{result}")
    } else {
        result
    }
}

fn serialize_element(document: &Document, id: NodeId, out: &mut String) -> Result<(), SplitError> {
    let name = document
        .name(id)
        .ok_or(SplitError::UnsupportedNode("unnamed element"))?;
    out.push('<');
    out.push_str(name);
    for attribute in document.attrs(id) {
        out.push(' ');
        out.push_str(attribute.name());
        out.push_str("=\"");
        out.push_str(&escape_attribute(attribute.value().as_ref()));
        out.push('"');
    }
    out.push('>');
    for child in document.children(id) {
        match document.node_kind(child) {
            Some(NodeKind::Element) => serialize_element(document, child, out)?,
            Some(NodeKind::Text) => {
                if let Some(text) = document.text_content(child) {
                    out.push_str(&escape_text(&text));
                }
            }
            Some(NodeKind::Comment) => {
                if let Some(comment) = document.comment(child) {
                    out.push_str("<!--");
                    out.push_str(comment);
                    out.push_str("-->");
                }
            }
            Some(NodeKind::CData) => {
                let Some(text) = document.text_content(child) else {
                    return Err(SplitError::UnsupportedNode("CData"));
                };
                out.push_str("<![CDATA[");
                out.push_str(&text.replace("]]>", "]]]]><![CDATA[>"));
                out.push_str("]]>");
            }
            Some(NodeKind::ProcessingInstruction) => {
                // Rare in asset definitions; omitting instructions is safer
                // than copying raw markup with unvalidated delimiters.
            }
            other => {
                return Err(SplitError::UnsupportedNode(match other {
                    Some(NodeKind::Declaration) => "Declaration",
                    Some(NodeKind::StrayEndTag) => "StrayEndTag",
                    Some(NodeKind::RawMarkup) => "RawMarkup",
                    Some(NodeKind::Document) => "Document",
                    _ => "unknown",
                }));
            }
        }
    }
    out.push_str("</");
    out.push_str(name);
    out.push('>');
    Ok(())
}

fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attribute(text: &str) -> String {
    escape_text(text)
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
