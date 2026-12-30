//! Finds the file of an object by its number (FILENAMEFROMID 48385, FILENAMEWILD).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;

use super::*;

/// Explicit directory-based replacement for `FILENAMEFROMID` (48385–48413)
/// and `FILENAMEWILD` (48414–48444).
///
/// Files are named `<GUID> [<Name>].xml` or `<GUID> [<Name>_MOD].xml`; a plain
/// `<GUID>.xml` is also accepted.  Directories are searched in the order
/// given; within a directory names are sorted deterministically.  When
/// `prefer_mods` is set, a `_MOD].xml` wrapper wins over the original.
#[derive(Debug, Clone, Default)]
pub struct AssetFiles {
    dirs: Vec<PathBuf>,
    prefer_mods: bool,
    /// `<Asset>` text by GUID, for objects without a file.
    objects: std::collections::HashMap<String, String>,
}

impl AssetFiles {
    /// Build a resolver over `dirs`.
    pub fn new<I, P>(dirs: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        Self {
            dirs: dirs.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Resolver over a single directory.
    pub fn single(dir: impl Into<PathBuf>) -> Self {
        Self::new([dir])
    }

    /// Toggle `$G_PREFER_MODS`-like preference for `_MOD].xml` wrappers.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// Search directories in order.
    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// Serve object `guid` from memory when there is no file (`asset` is its
    /// `<Asset>` element), for callers that have the game's `assets.xml`.
    pub fn insert_object(&mut self, guid: &str, asset: impl Into<String>) {
        self.objects.insert(normalize_guid(guid), asset.into());
    }

    /// The parsed file (or in-memory object) of `guid`.
    pub(super) fn document(&self, guid: &str) -> Result<Option<Document>, BuildMenuError> {
        if let Some(path) = self.resolve(guid) {
            return parse_document(&path).map(Some);
        }
        self.objects
            .get(&normalize_guid(guid))
            .map(|asset| parse_text(&format!("<ModOps><ModOp>{asset}</ModOp></ModOps>")))
            .transpose()
    }

    /// Resolve a GUID to an existing asset wrapper file.
    pub fn resolve(&self, guid: &str) -> Option<PathBuf> {
        let wanted = normalize_guid(guid);
        if wanted.is_empty() {
            return None;
        }
        for dir in &self.dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            names.sort();
            let mut candidates: Vec<&String> = names
                .iter()
                .filter(|name| asset_file_matches_guid(name, &wanted))
                .collect();
            if candidates.is_empty() {
                continue;
            }
            if self.prefer_mods
                && let Some(modified) = candidates.iter().find(|name| name.ends_with("_MOD].xml"))
            {
                return Some(dir.join(modified.as_str()));
            }
            // Prefer the original wrapper if a mod one is also present and
            // `prefer_mods` is off (matches FILENAMEFROMID's non-mod branch).
            if let Some(original) = candidates.iter().find(|name| !name.ends_with("_MOD].xml")) {
                return Some(dir.join(original.as_str()));
            }
            candidates.sort();
            return Some(dir.join(candidates[0].as_str()));
        }
        None
    }

    /// `MODGETTEMPLATE` (66930–66939): first `<Template>` below the first
    /// `<Asset>` of the wrapper file.
    pub fn template(&self, guid: &str) -> Result<Option<String>, BuildMenuError> {
        let Some(doc) = self.document(guid)? else {
            return Ok(None);
        };
        let Some(asset) = doc.descendants_named(doc.root(), "Asset").next() else {
            return Ok(None);
        };
        Ok(child_text(&doc, asset, "Template"))
    }

    /// `IconFilename` from the asset matching `guid` (first if unspecified).
    pub fn icon_filename(&self, guid: &str) -> Result<Option<String>, BuildMenuError> {
        let Some(doc) = self.document(guid)? else {
            return Ok(None);
        };
        let asset = find_assets(&doc, guid)
            .into_iter()
            .next()
            .or_else(|| doc.descendants_named(doc.root(), "Asset").next());
        Ok(asset.and_then(|asset| path_text(&doc, asset, &["Values", "Standard", "IconFilename"])))
    }
}

pub(super) fn asset_file_matches_guid(file_name: &str, wanted: &str) -> bool {
    if file_name == wanted {
        return true;
    }
    if file_name == format!("{wanted}.xml") {
        return true;
    }
    let Some(rest) = file_name.strip_prefix(wanted) else {
        return false;
    };
    rest.starts_with(' ') || rest.starts_with('_') || rest.starts_with('[') || rest.starts_with('.')
}

pub(super) fn find_file_with_prefix(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(prefix))
        .collect();
    names.sort();
    names.first().map(|name| dir.join(name.as_str()))
}

pub(super) fn xml_files_in(dir: &Path) -> Result<Vec<PathBuf>, BuildMenuError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(dir).map_err(|source| io_error(dir, source))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// First whitespace-delimited token of a chain wrapper file stem
/// (`112709 [Bretter].xml` → `112709`).
pub fn chain_id_from_file(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let token = stem.split_whitespace().next()?;
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}
