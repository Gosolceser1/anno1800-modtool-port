//! `collection.xml` and the construction menu.

use super::*;

/// Result of `CreateCollection(verbose)`.
#[derive(Debug, Clone, Serialize)]
pub struct CollectionFiles {
    /// Serialized `collection.xml`: `<ModOps>` with every imported ModOp.
    pub collection_xml: String,
    /// Serialized `_lGlobalBuildMenu/org/000000 BuildMenus.xml`: only the
    /// ModOps whose first `Asset/Template` inside that ModOp is
    /// `ConstructionCategory`.
    pub menus_xml: String,
    /// Number of `_tAll` entries imported into `collection.xml`.
    pub modop_count: usize,
    /// Number of `ConstructionCategory` ModOps imported into the build menu.
    pub menu_modop_count: usize,
}

/// Port of `CreateCollection(verbose)` (lines 1052-1087).
///
/// Reads every top-level `*.xml` of `EditorFiles/_tAll` (the C# uses
/// `GetFiles("*.xml")`, so the search is not recursive), imports every
/// `ModOp` of each file into `collection.xml` (defect fix: the C# imported only
/// the first ModOp), and imports each `ConstructionCategory` ModOp into the
/// menu document. ModOps generated from ModTool mods are overlaid by file name,
/// mirroring the files `integrate` wrote into `_tAll` before `CreateCollection`
/// ran.
///
/// Files are sorted case-insensitively by name (NTFS enumeration order); the
/// C# uses the raw filesystem order.
pub fn create_collection(
    editor_files_dir: &Path,
    generated_mod_files: &[GeneratedModFile],
    verbose: bool,
    log: &mut BuildLog,
) -> Result<CollectionFiles, CacheError> {
    let files = list_xml_files(&editor_files_dir.join("_tAll"))?;
    let total = files.len();
    let show = |done| {
        if verbose {
            log.status("", "Creating collection...", done, total);
        }
    };
    let parts = parallel(&files, show, |file| {
        read_document(file)
            .map(|document| collection_part(&document))
            .map_err(|error| error.to_string())
    });
    let names = files.iter().map(|file| file_name(file));
    Ok(add_generated(
        names.zip(parts).collect(),
        generated_mod_files,
        log,
    ))
}

pub(super) type NamedPart = (String, Result<CollectionPart, String>);

pub(super) fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Joins the parts of `_tAll` with the files of ModTool mods.
pub(super) fn add_generated(
    mut parts: Vec<NamedPart>,
    generated_mod_files: &[GeneratedModFile],
    log: &mut BuildLog,
) -> CollectionFiles {
    let generated = generated_mod_files.iter();
    parts.extend(generated.map(|file| (file.filename.clone(), parse_collection_part(&file.xml))));
    join_collection(parts, log)
}

/// The ModOps of one file.
#[derive(Default)]
pub(super) struct CollectionPart {
    /// Text of each ModOp and whether it is a construction menu.
    modops: Vec<(String, bool)>,
}

pub(super) fn parse_collection_part(xml: &str) -> Result<CollectionPart, String> {
    Document::parse(xml)
        .map(|document| collection_part(&document))
        .map_err(|error| error.to_string())
}

/// Defect fix: the C# imported only the first //ModOp of a file and classified
/// the whole file by the first //Asset/Template.
pub(super) fn collection_part(document: &Document) -> CollectionPart {
    let modops = all_elements_named(document, "ModOp")
        .into_iter()
        .map(|modop| {
            let template = first_asset_template_in(document, modop);
            (
                document.subtree_to_string(modop),
                template.as_deref() == Some("ConstructionCategory"),
            )
        })
        .collect();
    CollectionPart { modops }
}

/// Merge the files into the collection and menu documents. The last file of a
/// name (case-insensitive) counts, exactly like the C# saving over the file.
pub(super) fn join_collection(files: Vec<NamedPart>, log: &mut BuildLog) -> CollectionFiles {
    let ordered: std::collections::BTreeMap<String, _> = files
        .into_iter()
        .map(|(name, part)| (name.to_lowercase(), (name, part)))
        .collect();
    let mut result = CollectionFiles {
        collection_xml: "<ModOps>\r\n".to_owned(),
        menus_xml: "<ModOps>\r\n".to_owned(),
        modop_count: 0,
        menu_modop_count: 0,
    };
    for (name, part) in ordered.into_values() {
        let part = match part {
            Ok(part) => part,
            Err(error) => {
                log.warning(
                    "collection_file_unreadable",
                    format!("CreateCollection: {name}: {error}"),
                    None,
                );
                continue;
            }
        };
        if part.modops.is_empty() {
            log.warning(
                "collection_file_without_modop",
                format!("CreateCollection: {name} has no ModOp; skipped"),
                None,
            );
        }
        for (modop, is_menu) in part.modops {
            let line = format!("  {modop}\r\n");
            result.collection_xml.push_str(&line);
            result.modop_count += 1;
            if is_menu {
                result.menus_xml.push_str(&line);
                result.menu_modop_count += 1;
            }
        }
    }
    result.collection_xml.push_str("</ModOps>");
    result.menus_xml.push_str("</ModOps>");
    result
}
