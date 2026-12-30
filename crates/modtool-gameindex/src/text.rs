//! Localized-text loading and `TextOverride` name resolution.
//!
//! # Confirmed naming rule (installed 1800 exe, `0x142044390`)
//!
//! The TextManager walks every asset that has a `Text` property. Where the
//! Text's `TextOverride` (`+0x24` in memory) is non-zero it keeps, under the
//! asset's own GUID, the *other* text id; otherwise the asset's own GUID is
//! used. The lookup therefore is:
//!
//! ```text
//! text_id = TextOverride if TextOverride != 0 else asset GUID
//! ```
//!
//! The copy of a `Text` property copies `TextOverride`, so a base asset or a
//! template hands the override on. The shipped examples below are checked in
//! the real-data tests:
//!
//! * 5187 (no own text) → `TextOverride 5188` → texts_english[5188] =
//!   "Square Tower";
//! * 105538 → `TextOverride 7995` → "Paddle Steamer", while its own number
//!   105538 has "Clipper";
//! * 1388 → `TextOverride 1010305` → "Iron Mine", own 1388 = "Mineral Mine";
//! * 25926 → `TextOverride 26048` → "Boardwalk", own 25926 = "Tree-Top".
//!
//! `Text/LocaText` and `Text/LineID` are the makers' source strings used when
//! the text files are exported; the runtime lookup goes through the text id
//! above. 1,642 shipped assets have no text under either id; the game then
//! creates a `TextID <id> Added` placeholder, while the old tools fell back to
//! the maker's `Standard/Name`. [`TextResolution::display_name`] keeps that
//! old-tool fallback explicit.
//!
//! A `Building/BuildingCategoryName` is also a text id (for example 100004 =
//! "Residence", 100000 = "Production", 100005 = "Culture"),
//! [`resolve_building_category`] resolves it the same way.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::Path;

use modtool_core::asset_xml::{Document, XmlError};
use serde::Serialize;

use crate::scenario::MergedAsset;
use crate::values::EffectiveAsset;

/// `texts_<language>.xml` entries keyed by `<GUID>`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TextCatalog {
    entries: BTreeMap<u32, String>,
    /// GUIDs that occurred more than once in the file (first kept). The game
    /// rejects a file with duplicates; the shipped English file has none.
    pub duplicate_guids: Vec<u32>,
    /// Entries without a parsable `<GUID>` or without a `<Text>`.
    pub malformed_entries: usize,
}

impl TextCatalog {
    pub fn parse(xml: &[u8]) -> Result<Self, XmlError> {
        let document = Document::parse_bytes(xml)?;
        Ok(Self::from_document(&document))
    }

    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, TextLoadError> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| TextLoadError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&bytes).map_err(|source| TextLoadError::Xml {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn from_document(document: &Document) -> Self {
        let mut catalog = Self::default();
        let Some(root) = document.root_element() else {
            return catalog;
        };
        for texts in document
            .child_elements(root)
            .filter(|node| document.name(*node) == Some("Texts"))
        {
            for entry in document
                .child_elements(texts)
                .filter(|node| document.name(*node) == Some("Text"))
            {
                let Some(guid) = document
                    .child_text(entry, "GUID")
                    .and_then(|text| text.trim().parse::<u32>().ok())
                else {
                    catalog.malformed_entries += 1;
                    continue;
                };
                let Some(value) = document.child_text(entry, "Text") else {
                    catalog.malformed_entries += 1;
                    continue;
                };
                match catalog.entries.entry(guid) {
                    Entry::Occupied(_) => catalog.duplicate_guids.push(guid),
                    Entry::Vacant(entry) => {
                        entry.insert(value.into_owned());
                    }
                }
            }
        }
        catalog
    }

    pub fn get(&self, id: u32) -> Option<&str> {
        self.entries.get(&id).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.entries.keys().copied()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TextLoadError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("XML error in {path}: {source}")]
    Xml {
        path: std::path::PathBuf,
        #[source]
        source: XmlError,
    },
}

/// Where the text id came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextIdSource {
    /// `Text/TextOverride` (non-zero) — the asset's own number has no text
    /// role in the TextManager map.
    Override,
    /// The asset's own GUID.
    OwnGuid,
    /// The GUID is not numeric and there is no override.
    None,
}

/// Result of resolving an asset's display name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextResolution {
    pub guid: String,
    /// `TextOverride` when non-zero, else the asset GUID.
    pub text_id: Option<u32>,
    pub source: TextIdSource,
    pub override_id: Option<u32>,
    /// Text from `texts_<language>.xml` at `text_id`.
    pub localized: Option<String>,
    /// Maker's `Standard/Name`, kept for editor/old-tool fallback.
    pub maker_name: Option<String>,
    /// `localized`, falling back to `maker_name` when the game has no text.
    pub display_name: Option<String>,
    /// True when a text id exists but the text file has no entry for it
    /// (the game then shows `TextID <id> Added`).
    pub text_missing: bool,
}

fn resolve(
    guid: &str,
    override_id: Option<u32>,
    maker_name: Option<String>,
    texts: &TextCatalog,
) -> TextResolution {
    let own_id = guid.trim().parse::<u32>().ok();
    let (text_id, source) = match (override_id, own_id) {
        (Some(id), _) => (Some(id), TextIdSource::Override),
        (None, Some(id)) => (Some(id), TextIdSource::OwnGuid),
        (None, None) => (None, TextIdSource::None),
    };
    let localized = text_id.and_then(|id| texts.get(id)).map(str::to_owned);
    let text_missing = text_id.is_some_and(|id| texts.get(id).is_none());
    let display_name = localized.clone().or_else(|| maker_name.clone());
    TextResolution {
        guid: guid.to_owned(),
        text_id,
        source,
        override_id,
        localized,
        maker_name,
        display_name,
        text_missing,
    }
}

/// Resolve the name of a merged-catalog asset (uses the metadata carried in
/// the catalog: effective `TextOverride` and `Standard/Name`).
pub fn resolve_asset_text(asset: &MergedAsset, texts: &TextCatalog) -> TextResolution {
    resolve(&asset.guid, asset.text_override, asset.name.clone(), texts)
}

/// Resolve the name of a fully merged effective asset (uses the effective
/// `Values` tree, so it is authoritative even for fields not mirrored in the
/// catalog metadata).
pub fn resolve_effective_text(
    effective: &EffectiveAsset,
    maker_name: Option<&str>,
    texts: &TextCatalog,
) -> TextResolution {
    let maker = maker_name
        .map(str::to_owned)
        .or_else(|| effective.value(&["Standard", "Name"]).map(str::to_owned));
    resolve(&effective.guid, effective.text_override(), maker, texts)
}

/// `BuildingCategoryName` as a text id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CategoryResolution {
    pub id: u32,
    pub label: Option<String>,
}

/// Resolve `Building/BuildingCategoryName` (text id) of a catalog asset.
pub fn resolve_building_category(
    asset: &MergedAsset,
    texts: &TextCatalog,
) -> Option<CategoryResolution> {
    let id = asset.building_category_name?;
    Some(CategoryResolution {
        id,
        label: texts.get(id).map(str::to_owned),
    })
}

impl EffectiveAsset {
    /// Resolve the display name from the effective `Text` property.
    pub fn text_resolution(&self, maker_name: Option<&str>, texts: &TextCatalog) -> TextResolution {
        resolve_effective_text(self, maker_name, texts)
    }

    /// Localized name only (no maker-name fallback).
    pub fn localized_name(&self, texts: &TextCatalog) -> Option<String> {
        self.text_id()
            .and_then(|id| texts.get(id))
            .map(str::to_owned)
    }

    /// `BuildingCategoryName` label from `texts_<language>.xml`.
    pub fn building_category_label(&self, texts: &TextCatalog) -> Option<String> {
        self.building_category_name()
            .and_then(|id| texts.get(id))
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_resolves_override_and_own_guid() {
        let xml = r#"<TextExport><Texts>
            <Text><GUID>1</GUID><Text>Own One</Text></Text>
            <Text><GUID>2</GUID><Text>Override Two</Text></Text>
            <Text><GUID>100</GUID><Text>One Hundred</Text></Text>
        </Texts></TextExport>"#;
        let texts = TextCatalog::parse(xml.as_bytes()).unwrap();
        assert_eq!(texts.len(), 3);
        assert_eq!(texts.get(2), Some("Override Two"));

        // Own GUID fallback.
        let r = resolve("1", None, Some("maker".into()), &texts);
        assert_eq!(r.text_id, Some(1));
        assert_eq!(r.source, TextIdSource::OwnGuid);
        assert_eq!(r.localized.as_deref(), Some("Own One"));
        assert_eq!(r.display_name.as_deref(), Some("Own One"));
        assert!(!r.text_missing);

        // Override wins over the own number.
        let r = resolve("1", Some(2), Some("maker".into()), &texts);
        assert_eq!(r.text_id, Some(2));
        assert_eq!(r.source, TextIdSource::Override);
        assert_eq!(r.localized.as_deref(), Some("Override Two"));
        assert_eq!(r.maker_name.as_deref(), Some("maker"));

        // Missing text: game shows "TextID 9 Added"; old tools fall back to maker name.
        let r = resolve("9", None, Some("Maker Nine".into()), &texts);
        assert_eq!(r.text_id, Some(9));
        assert!(r.localized.is_none());
        assert!(r.text_missing);
        assert_eq!(r.display_name.as_deref(), Some("Maker Nine"));
    }
}
