//! What the program needs of `WatchDog.exe`: the template groups of the search
//! and `Compose`, which builds the folder of a mod package. (Its searches are
//! done on the loaded assets in memory.)

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_core::path::SafeRelativePath;

use crate::common::{
    ToolsError, all_elements, append_csharp_lines, copy_tree, import_node, read_document,
    require_well_formed, write_atomic,
};
use crate::pretty::{empty_document_bytes, serialize_pretty_bytes};

const G_ALL_SKINS: &[&str] = &["Skin"];
const G_ALL_PRODUCTS: &[&str] = &["Product", "Product_Ammunition"];
const G_ALL_FARMS: &[&str] = &[
    "FarmBuilding",
    "FreeAreaBuilding",
    "HeavyFreeAreaBuilding",
    "FreeAreaRecipeBuilding",
    "FarmBuilding_Arctic",
    "HeavyFreeAreaBuilding_Arctic",
    "FreeAreaBuilding_Arctic",
];
const G_ALL_FACTORIES: &[&str] = &[
    "FactoryBuilding7",
    "FactoryBuilding7_Arctic",
    "HeavyFactoryBuilding",
    "SlotFactoryBuilding7",
    "SlotFactoryBuilding7_Arctic",
    "FactoryBuilding7_BuildPermit",
];
const G_ALL_ITEMS: &[&str] = &[
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
];
const G_ALL_VEHICLES: &[&str] = &["TradeShip", "AirShip", "TradeShipPermit", "WarShip"];
const G_ALL_PUBLIC: &[&str] = &[
    "PowerplantBuilding",
    "PublicServiceBuilding",
    "PublicServiceBuildingWithBus",
    "CityInstitutionBuilding",
    "CityInstitutionBuilding_Africa",
    "CultureBuilding",
    "HarborDepot",
    "HarborLandingStage7",
    "HarborLandingStage7_BuildPermit",
    "DocklandStorageModule",
    "HarborWarehouse7",
    "Warehouse",
    "Guildhouse",
    "Heater_Arctic",
    "Market",
];

/// The eleven language files `Compose` creates (C# lines 224-235), in order.
const COMPOSE_LANGUAGES: [&str; 11] = [
    "english",
    "german",
    "french",
    "italian",
    "chinese",
    "japanese",
    "korean",
    "polish",
    "russian",
    "spanish",
    "taiwanese",
];

/// Template names selected by a `Process` command (`*` or `;Product` ...).
pub fn group_templates(command: &str) -> Option<Vec<&'static str>> {
    let mut values: Vec<&'static str> = Vec::new();
    match command {
        "*" => {
            values.extend(G_ALL_PRODUCTS);
            values.extend(G_ALL_FARMS);
            values.extend(G_ALL_FACTORIES);
            values.extend(G_ALL_ITEMS);
            values.extend(G_ALL_VEHICLES);
            values.extend(G_ALL_PUBLIC);
            values.extend(G_ALL_SKINS);
        }
        ";Product" => values.extend(G_ALL_PRODUCTS),
        ";Farm" => values.extend(G_ALL_FARMS),
        ";Factory" => values.extend(G_ALL_FACTORIES),
        ";Item" => values.extend(G_ALL_ITEMS),
        ";Vehicle" => values.extend(G_ALL_VEHICLES),
        ";Public" => values.extend(G_ALL_PUBLIC),
        ";Skin" => values.extend(G_ALL_SKINS),
        _ => return None,
    }
    Some(values)
}

/// `true` when the element has any visible child (non-whitespace text,
/// element, comment, CDATA, PI, raw markup).
fn has_visible_children(document: &Document, node: NodeId) -> bool {
    document
        .children(node)
        .any(|child| match document.node_kind(child) {
            Some(NodeKind::Text) => {
                let text = document.text_content(child).unwrap_or_default();
                !crate::common::is_insignificant_whitespace(&text)
            }
            Some(NodeKind::Declaration) => false,
            Some(_) => true,
            None => false,
        })
}

fn sort_copy_dirs(copy_dirs: &mut [(String, PathBuf)]) {
    copy_dirs.sort_by_cached_key(|(name, _)| modtool_core::files::windows_order_key(name));
}

/// Build a package folder from the mods in `mods_dir` (C# `Compose`). A line is
/// `<mod>*<type>`. Nothing is written when a mod cannot be read. Returns what
/// was left out.
pub fn compose_package(
    mods_dir: &Path,
    target_dir: &Path,
    package_lines: &[String],
) -> Result<Vec<String>, ToolsError> {
    let mut warnings = Vec::new();
    if target_dir.exists() && !target_dir.is_dir() {
        return Err(ToolsError::UnsafePath(format!(
            "compose target {} exists and is not a directory",
            target_dir.display()
        )));
    }

    // ---- preflight / build in memory ---------------------------------
    struct PackagePlan {
        name: String,
        kind: String,
        copy_dirs: Vec<(String, PathBuf)>,
        assets_doc: Document,
        texts: Vec<Option<Document>>,
    }
    let mut plans: Vec<PackagePlan> = Vec::new();
    for line in package_lines {
        let parts: Vec<&str> = line.split('*').collect();
        if parts.len() != 2 {
            warnings.push(format!(
                "package line {line:?} does not split into exactly two '*' fields; skipped"
            ));
            continue;
        }
        let (name, kind) = (parts[0], parts[1]);
        let valid_name = SafeRelativePath::parse(name)
            .map(|path| path.components().len() == 1)
            .unwrap_or(false);
        if !valid_name {
            warnings.push(format!(
                "package name {name:?} is not a safe single folder name; package skipped"
            ));
            continue;
        }
        let mod_dir = mods_dir.join(name);
        let data_dir = mod_dir.join("data");
        if !data_dir.is_dir() {
            return Err(ToolsError::Compose(format!(
                "mod {name:?}: data directory is missing: {}",
                data_dir.display()
            )));
        }
        let assets_path = data_dir
            .join("config")
            .join("export")
            .join("main")
            .join("asset")
            .join("assets.xml");
        let assets_doc = read_document(&assets_path).map_err(|error| {
            ToolsError::Compose(format!(
                "mod {name:?}: cannot load {}: {error}",
                assets_path.display()
            ))
        })?;
        require_well_formed(&assets_path, &assets_doc)
            .map_err(|error| ToolsError::Compose(format!("mod {name:?}: {error}")))?;
        if assets_doc.root_element().is_none() {
            return Err(ToolsError::Compose(format!(
                "mod {name:?}: {} has no root element",
                assets_path.display()
            )));
        }
        let mut copy_dirs = Vec::new();
        for entry in fs::read_dir(&data_dir).map_err(|error| ToolsError::io(&data_dir, error))? {
            let entry = entry.map_err(|error| ToolsError::io(&data_dir, error))?;
            let file_type = entry
                .file_type()
                .map_err(|error| ToolsError::io(entry.path(), error))?;
            if !file_type.is_dir() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            if dir_name == "config" {
                continue;
            }
            let valid = SafeRelativePath::parse(&dir_name)
                .map(|path| path.components().len() == 1)
                .unwrap_or(false);
            if !valid {
                warnings.push(format!(
                    "mod {name:?}: data subfolder {dir_name:?} is not a safe single folder name; not copied"
                ));
                continue;
            }
            copy_dirs.push((dir_name, entry.path()));
        }
        sort_copy_dirs(&mut copy_dirs);
        let mut texts = Vec::with_capacity(COMPOSE_LANGUAGES.len());
        for language in COMPOSE_LANGUAGES {
            let texts_path = data_dir
                .join("config")
                .join("gui")
                .join(format!("texts_{language}.xml"));
            if !texts_path.is_file() {
                // C# swallowed the load exception; a missing language file
                // is an ordinary state for a mod.
                texts.push(None);
                continue;
            }
            match read_document(&texts_path) {
                Ok(document) if document.root_element().is_some() && document.is_well_formed() => {
                    texts.push(Some(document))
                }
                Ok(_) => {
                    warnings.push(format!(
                        "mod {name:?}: language file {} has no root element or is malformed; skipped",
                        texts_path.display()
                    ));
                    texts.push(None);
                }
                Err(error) => {
                    warnings.push(format!(
                        "mod {name:?}: language file {} could not be loaded ({error}); skipped",
                        texts_path.display()
                    ));
                    texts.push(None);
                }
            }
        }
        plans.push(PackagePlan {
            name: name.to_owned(),
            kind: kind.to_owned(),
            copy_dirs,
            assets_doc,
            texts,
        });
    }

    let mut assets_doc = Document::parse("<ModOps></ModOps>")?;
    let assets_root = assets_doc
        .root_element()
        .ok_or_else(|| ToolsError::data(None, "compose assets root missing"))?;
    let mut language_docs: Vec<Document> = Vec::with_capacity(COMPOSE_LANGUAGES.len());
    for _ in COMPOSE_LANGUAGES {
        language_docs.push(Document::parse("<ModOps></ModOps>")?);
    }
    for plan in &plans {
        for modop in all_elements(&plan.assets_doc)
            .into_iter()
            .filter(|&node| plan.assets_doc.name(node) == Some("ModOp"))
        {
            if let Some(imported) = import_node(&mut assets_doc, &plan.assets_doc, modop)? {
                assets_doc.append_child(assets_root, imported)?;
            }
        }
        for (index, texts) in plan.texts.iter().enumerate() {
            let Some(texts) = texts else {
                continue;
            };
            let target_root = language_docs[index]
                .root_element()
                .ok_or_else(|| ToolsError::data(None, "compose language root missing"))?;
            for modop in all_elements(texts)
                .into_iter()
                .filter(|&node| texts.name(node) == Some("ModOp"))
            {
                if let Some(imported) = import_node(&mut language_docs[index], texts, modop)? {
                    language_docs[index].append_child(target_root, imported)?;
                }
            }
        }
    }

    // ---- replace target and write files ------------------------------
    if target_dir.exists() {
        fs::remove_dir_all(target_dir).map_err(|error| ToolsError::io(target_dir, error))?;
    }
    let assets_dir = target_dir
        .join("data")
        .join("config")
        .join("export")
        .join("main")
        .join("asset");
    let gui_dir = target_dir.join("data").join("config").join("gui");
    fs::create_dir_all(&assets_dir).map_err(|error| ToolsError::io(&assets_dir, error))?;
    fs::create_dir_all(&gui_dir).map_err(|error| ToolsError::io(&gui_dir, error))?;

    write_atomic(
        &target_dir.join("modtool.tag"),
        "[ModTool]\r\nMOD package".as_bytes(),
    )?;

    for plan in &plans {
        for (dir_name, source_dir) in &plan.copy_dirs {
            let target_subdir = target_dir.join("data").join(dir_name);
            let report = copy_tree(source_dir, &target_subdir, false, false)?;
            warnings.extend(report.warnings);
        }
        append_csharp_lines(
            &target_dir.join("package_dir.txt"),
            std::slice::from_ref(&plan.name),
        )?;
        append_csharp_lines(
            &target_dir.join("package_info.txt"),
            &[format!("{} ({})", plan.name, plan.kind)],
        )?;
    }

    let assets_bytes = if has_visible_children(&assets_doc, assets_root) {
        serialize_pretty_bytes(&assets_doc)
    } else {
        empty_document_bytes("ModOps")
    };
    write_atomic(&assets_dir.join("assets.xml"), &assets_bytes)?;

    for (index, language) in COMPOSE_LANGUAGES.iter().enumerate() {
        let output = gui_dir.join(format!("texts_{language}.xml"));
        let root = language_docs[index]
            .root_element()
            .ok_or_else(|| ToolsError::data(None, "compose language root missing"))?;
        let bytes = if has_visible_children(&language_docs[index], root) {
            serialize_pretty_bytes(&language_docs[index])
        } else {
            empty_document_bytes("ModOps")
        };
        write_atomic(&output, &bytes)?;
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(folder: &Path, file: &str) -> String {
        fs::read_to_string(folder.join(file)).expect(file)
    }

    #[test]
    fn copy_dirs_follow_windows_folder_order() {
        let mut copy_dirs: Vec<(String, PathBuf)> = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]
            .map(|name| (name.to_owned(), PathBuf::from(name)))
            .to_vec();
        sort_copy_dirs(&mut copy_dirs);
        let names: Vec<_> = copy_dirs.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]);
    }

    #[test]
    fn template_groups_hold_the_templates_of_the_original() {
        assert_eq!(group_templates("*").map(|all| all.len()), Some(43));
        assert_eq!(
            group_templates(";Product"),
            Some(vec!["Product", "Product_Ammunition"])
        );
        assert_eq!(group_templates("unknown"), None);
    }

    #[test]
    fn a_package_joins_the_files_of_its_mods() {
        let temp = tempfile::tempdir().expect("folder");
        let write = |path: &str, text: &str| {
            let path = temp.path().join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("folder");
            fs::write(path, text).expect("file");
        };
        let modops = |guid| format!("<ModOps><ModOp GUID=\"{guid}\"><A>1</A></ModOp></ModOps>");
        for (name, guid) in [("A", 9001), ("B", 9002)] {
            let data = format!("mods/{name}/data");
            write(
                &format!("{data}/config/export/main/asset/assets.xml"),
                &modops(guid),
            );
            write(
                &format!("{data}/config/gui/texts_english.xml"),
                &modops(guid + 100),
            );
            write(&format!("{data}/modgraphics/top.txt"), name);
            write(&format!("{data}/modgraphics/sub/deep.txt"), name);
        }
        write("mods/A/data/config/gui/texts_french.xml", "<ModOps><broken");
        write("pack/old.txt", "old");
        let (mods, pack) = (temp.path().join("mods"), temp.path().join("pack"));
        let lines =
            |lines: &[&str]| -> Vec<String> { lines.iter().map(|&line| line.into()).collect() };

        // A mod that cannot be read leaves the old package alone.
        let missing = lines(&["A*Product", "C*Product"]);
        assert!(compose_package(&mods, &pack, &missing).is_err());
        assert_eq!(read(&pack, "old.txt"), "old");

        let all = lines(&["A*Product", "B*Farm", "BadLine", "../Escape*X"]);
        let left_out = compose_package(&mods, &pack, &all).expect("package");
        assert_eq!(left_out.len(), 3, "{left_out:?}");
        assert!(!pack.join("old.txt").exists());
        assert_eq!(read(&pack, "modtool.tag"), "[ModTool]\r\nMOD package");
        assert_eq!(read(&pack, "package_dir.txt"), "A\r\nB\r\n");
        assert_eq!(
            read(&pack, "package_info.txt"),
            "A (Product)\r\nB (Farm)\r\n"
        );
        let joined = |a, b| {
            format!(
                "<ModOps>\r\n  <ModOp GUID=\"{a}\">\r\n    <A>1</A>\r\n  </ModOp>\r\n  \
                 <ModOp GUID=\"{b}\">\r\n    <A>1</A>\r\n  </ModOp>\r\n</ModOps>"
            )
        };
        let assets = read(&pack, "data/config/export/main/asset/assets.xml");
        assert_eq!(assets, joined(9001, 9002));
        assert_eq!(
            read(&pack, "data/config/gui/texts_english.xml"),
            joined(9101, 9102)
        );
        for language in COMPOSE_LANGUAGES
            .iter()
            .filter(|&&language| language != "english")
        {
            let texts = read(&pack, &format!("data/config/gui/texts_{language}.xml"));
            assert_eq!(texts, "<ModOps>\r\n</ModOps>");
        }
        // CopyAll keeps an existing file in the top folder only.
        assert_eq!(read(&pack, "data/modgraphics/top.txt"), "A");
        assert_eq!(read(&pack, "data/modgraphics/sub/deep.txt"), "B");
    }
}
