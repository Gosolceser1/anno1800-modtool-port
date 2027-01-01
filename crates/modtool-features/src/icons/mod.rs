//! Pictures of the objects, and what else the lists show about them.

mod caches;
mod categories;
mod dictionaries;
mod export;
pub mod on_demand;
mod saved;

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};

pub use categories::{IconCategory, icon_category};
pub use dictionaries::IconLibrary;
pub use export::{AssetLookups, IconLibraryReport, generate_icon_library};
pub use saved::object_saved;

fn trimmed_text(doc: &Document, id: NodeId) -> String {
    doc.text_content(id)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

fn elements_including_root<'a>(
    doc: &'a Document,
    name: &'a str,
) -> impl Iterator<Item = NodeId> + 'a {
    let root = doc.root();
    let first = doc
        .root_element()
        .filter(|&element| doc.name(element) == Some(name));
    first.into_iter().chain(doc.descendants_named(root, name))
}

/// Parse a file into a tolerant DOM; `None` when unreadable, empty, not
/// parseable or without a root element (MSXML `_XMLFILEOPEN(...) = -1`).
fn parse_xml_file(path: &Path) -> Option<Document> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() == 0 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let doc = Document::parse_bytes(&bytes).ok()?;
    doc.root_element()?;
    Some(doc)
}
