//! Finds the file of an object by its number (FILENAMEFROMID 48385, FILENAMEWILD).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;

use super::*;
use crate::object_files::find_by_id;

/// The files of objects in some folders, searched in this order.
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
        self.dirs
            .iter()
            .find_map(|dir| find_by_id(dir, &wanted, self.prefer_mods))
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

pub(super) fn find_file_with_prefix(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut names = crate::object_files::names_starting_with(dir, prefix);
    names.retain(|name| name.starts_with(prefix));
    names.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
    names.first().map(|name| dir.join(name.as_str()))
}

pub(super) fn xml_files_in(dir: &Path) -> Result<Vec<PathBuf>, BuildMenuError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(dir).map_err(|source| io_error(dir, source))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(modtool_core::files::is_file)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort_by_cached_key(|path| {
        modtool_core::files::windows_order_key(
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_file_with_prefix_takes_the_first_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["1a", "1B1"] {
            fs::write(dir.path().join(name), b"").unwrap();
        }
        assert_eq!(
            find_file_with_prefix(dir.path(), "1"),
            Some(dir.path().join("1a"))
        );
    }

    #[test]
    fn xml_files_in_dir_lists_in_windows_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(dir.path().join(format!("{name}.xml")), b"").unwrap();
        }
        fs::write(dir.path().join("ignored.txt"), b"").unwrap();
        let names: Vec<String> = xml_files_in(dir.path())
            .unwrap()
            .into_iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "-m.xml", "1.xml", "a.xml", "B1.xml", "b10.xml", "b9.xml", "k.xml", "_u.xml"
            ]
        );
    }
}
