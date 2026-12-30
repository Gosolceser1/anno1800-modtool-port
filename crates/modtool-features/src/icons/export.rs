//! The icon library: one named picture for every object (`GENICONLIB` 43150).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use modtool_core::path::safe_file_name;
use modtool_formats::dds::decode_dds_png;

use super::categories::icon_category;
use super::dictionaries::IconLibrary;
use super::{elements_including_root, parse_xml_file, trimmed_text};
use crate::translation::{GameTextDictionary, GuiTranslations};

/// Names and templates of the objects.
pub struct AssetLookups<'a> {
    texts: &'a GameTextDictionary,
    translations: Option<&'a GuiTranslations>,
    /// First file of every GUID in `EditorFiles\_tAll`.
    files: HashMap<String, PathBuf>,
}

impl<'a> AssetLookups<'a> {
    /// `t_all_dir` is `EditorFiles\_tAll`.
    pub fn new(
        texts: &'a GameTextDictionary,
        translations: Option<&'a GuiTranslations>,
        t_all_dir: &Path,
    ) -> Self {
        let mut files: HashMap<String, PathBuf> = HashMap::new();
        for entry in fs::read_dir(t_all_dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".xml") {
                continue;
            }
            let Some((guid, _)) = name.split_once(' ') else {
                continue;
            };
            files
                .entry(guid.to_owned())
                .and_modify(|first| {
                    if path < *first {
                        first.clone_from(&path);
                    }
                })
                .or_insert(path);
        }
        Self {
            texts,
            translations,
            files,
        }
    }

    /// `MODGETTEMPLATE` (66930)
    fn template(&self, guid: &str) -> Option<String> {
        let doc = parse_xml_file(self.files.get(guid)?)?;
        let asset = elements_including_root(&doc, "Asset").next()?;
        Some(trimmed_text(&doc, doc.child(asset, "Template")?))
    }

    fn translate(&self, text: &str) -> String {
        match self.translations {
            Some(translations) => translations.gt(text),
            None => text.to_owned(),
        }
    }
}

/// What [`generate_icon_library`] did.
#[derive(Debug, Default)]
pub struct IconLibraryReport {
    /// Written pictures, in the order of the dictionary.
    pub written: Vec<PathBuf>,
    /// Pictures that could not be read or written.
    pub failed: Vec<String>,
}

/// `GENICONLIB` (43150): write `<out_dir>\<group>\<GUID> [<name>].png` for every
/// object with a name and a known template. `progress` gets the number of
/// objects done and of all objects (every 100 objects, 43156, and at the end).
///
/// The original copies `.dds` pictures with the ending `.png`, and nothing when
/// the name has a character that files cannot have. Here both are readable
/// pictures.
pub fn generate_icon_library(
    library: &IconLibrary,
    out_dir: &Path,
    lookups: &AssetLookups,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<IconLibraryReport> {
    fs::create_dir_all(out_dir)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", out_dir.display())))?;
    let mut report = IconLibraryReport::default();
    let total = library.icons_len();
    for (index, (guid, picture)) in library.icons().enumerate() {
        if index % 100 == 0 {
            progress(index, total);
        }
        let name = lookups.texts.text_for_id(guid);
        if name == guid {
            continue;
        }
        let Some(group) = lookups
            .template(guid)
            .and_then(|template| icon_category(&template))
        else {
            continue;
        };
        let folder = out_dir.join(safe_file_name(
            &lookups.translate(group.translation_key()),
            "_",
        ));
        let target = folder.join(format!("{guid} [{}].png", safe_file_name(&name, guid)));
        match copy_as_png(picture, &folder, &target) {
            Ok(()) => report.written.push(target),
            Err(error) => report
                .failed
                .push(format!("{guid} {}: {error}", picture.display())),
        }
    }
    progress(total, total);
    Ok(report)
}

fn copy_as_png(picture: &Path, folder: &Path, target: &Path) -> Result<(), String> {
    let mut bytes = fs::read(picture).map_err(|error| error.to_string())?;
    if picture
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dds"))
    {
        bytes = decode_dds_png(&bytes, 0).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(folder)
        .and_then(|()| fs::write(target, bytes))
        .map_err(|error| error.to_string())
}
