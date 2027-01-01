//! The lists of objects below `EditorFiles` that windows and search offer.
//!
//! They are shipped files of October 2022, which neither `AssetSplit.exe` nor
//! `CreateCache.exe` renews: the goods and buildings of the last DLC and some
//! older ones are missing in every choice of the original.

use super::*;

const NEWER: &str = include_str!("newer_objects.txt");
const GONE: &str = include_str!("gone_objects.txt");
/// The table that the lists of a folder were completed with.
const COMPLETED_WITH: &str = "newer_objects.txt";
/// Whether the lists were completed with the table of this version. After an
/// update of ModTool they are not.
pub fn lists_are_complete(editor_files: &Path) -> bool {
    fs::read(editor_files.join(COMPLETED_WITH)).is_ok_and(|text| text == stamp().as_bytes())
}

fn stamp() -> String {
    format!("{NEWER}{GONE}")
}

/// Adds the newer objects that the split game has to the lists and removes
/// those that it does not have (any more). Lists that
/// know them already stay as they are.
pub fn complete_lists(editor_files: &Path) -> io::Result<()> {
    let mut names = HashMap::new();
    for entry in fs::read_dir(editor_files.join("_tAll"))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if let Some((guid, _)) = name.split_once(" [")
            && !name.ends_with("_MOD].xml")
        {
            names.insert(guid.to_owned(), name);
        }
    }
    let lists = NEWER.lines().filter(|line| !line.starts_with('#'));
    for (folder, guids) in lists.filter_map(|line| line.split_once(": ")) {
        let path = editor_files.join(folder).join("xml.list");
        if folder == "Projectile" {
            copy_objects(editor_files, folder, guids, &names)?;
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let mut text = modtool_core::autoit::read_text(&path)?;
        let known: HashSet<String> = (text.lines())
            .filter_map(|line| Some(line.split_once(' ')?.0.to_owned()))
            .collect();
        let new: Vec<&String> = guids
            .split(' ')
            .filter(|&guid| !known.contains(guid))
            .filter_map(|guid| names.get(guid))
            .collect();
        if new.is_empty() {
            continue;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str("\r\n");
        }
        for name in new {
            text.push_str(name);
            text.push_str("\r\n");
        }
        fs::write(&path, text)?;
    }
    remove_missing(editor_files, &names)?;
    fs::write(editor_files.join(COMPLETED_WITH), stamp())
}

/// Takes objects that the game does not have from the lists: they cannot be
/// opened. A table names them, since `_tAll` misses some that the game has,
/// such as the skills of expeditions, which are only texts.
fn remove_missing(editor_files: &Path, names: &HashMap<String, String>) -> io::Result<()> {
    let gone: HashSet<&str> = GONE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(|line| line.split(' '))
        .filter(|&guid| !names.contains_key(guid))
        .collect();
    for entry in fs::read_dir(editor_files)? {
        let path = entry?.path().join("xml.list");
        if !path.is_file() {
            continue;
        }
        let text = modtool_core::autoit::read_text(&path)?;
        let missing = |line: &str| {
            line.split_once(' ')
                .is_some_and(|(guid, _)| gone.contains(guid))
        };
        if text.lines().any(missing) {
            let kept = text.lines().filter(|line| !missing(line));
            let kept: String = kept.flat_map(|line| [line, "\r\n"]).collect();
            fs::write(&path, kept)?;
        }
    }
    Ok(())
}

/// Objects that the original lists as files in a folder.
fn copy_objects(
    editor_files: &Path,
    folder: &str,
    guids: &str,
    names: &HashMap<String, String>,
) -> io::Result<()> {
    let folder = editor_files.join(folder);
    if !folder.is_dir() {
        return Ok(());
    }
    for name in guids.split(' ').filter_map(|guid| names.get(guid)) {
        let copy = folder.join(name);
        if !copy.exists() {
            fs::copy(editor_files.join("_tAll").join(name), copy)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_objects_of_the_game_are_added_once() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("_tAll/5380 [Calamari].xml", b"");
        write("_tAll/5384 [Leather].xml", b"");
        write("_tAll/5384 [Leather_MOD].xml", b"");
        write("_tAll/2037 [Flak_Gun_Shot].xml", b"");
        write("Projectile/100501 [Small_Single_Shot].xml", b"");
        // The old Windows character set, and no line end
        write("_pProductsRaw/xml.list", b"5383 [Kr\xe4uter].xml");
        assert!(!lists_are_complete(dir.path()));
        for _ in 0..2 {
            complete_lists(dir.path()).unwrap();
            assert!(lists_are_complete(dir.path()));
            let list = fs::read_to_string(dir.path().join("_pProductsRaw/xml.list")).unwrap();
            assert_eq!(
                list,
                "5383 [Kräuter].xml\r\n5380 [Calamari].xml\r\n5384 [Leather].xml\r\n"
            );
        }
        // An older version of ModTool completed them.
        write("newer_objects.txt", b"_pProductsRaw: 5380");
        assert!(!lists_are_complete(dir.path()));
        assert!(!dir.path().join("_pProductsAll").exists());
        assert!(
            dir.path()
                .join("Projectile/2037 [Flak_Gun_Shot].xml")
                .is_file()
        );
    }

    #[test]
    fn objects_that_the_game_does_not_have_leave_the_lists() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let list = || fs::read_to_string(dir.path().join("_lOwn/xml.list")).unwrap();
        let kept = "7 [Fish].xml\r\n12261 [PerkEntertainer].xml\r\n000000 [All].xml\r\n";
        let text = "1400000026 [oliven_MOD].xml\r\n269951 [Silo_Test].xml\r\n".to_owned() + kept;
        write("_lOwn/xml.list", &text);
        // A mod of the user with the number of the olives.
        write("_tAll/1400000026 [Boat_MOD].xml", "");
        complete_lists(dir.path()).unwrap();
        assert_eq!(list(), kept);
        // An update of the game brings one of them.
        write("_tAll/269951 [Silo].xml", "");
        write("_lOwn/xml.list", &text);
        complete_lists(dir.path()).unwrap();
        assert_eq!(list(), format!("269951 [Silo_Test].xml\r\n{kept}"));
    }

    #[test]
    fn city_institution_building_advanced_is_added_to_public_lists() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let houses = [
            ("6258", "institution_colony01_01"),
            ("6259", "institution_colony01_02"),
            ("6260", "institution_colony01_03"),
            ("6353", "institution_moderate_01"),
            ("6354", "institution_moderate_02"),
            ("6355", "institution_moderate_03"),
        ];
        for (guid, name) in houses {
            write(&format!("_tAll/{guid} [{name}].xml"), b"");
        }
        write("_tPublicAll/xml.list", b"5062 [Old].xml\r\n");
        write(
            "_tPublicCityInstitution/xml.list",
            b"1010462 [Police].xml\r\n",
        );
        complete_lists(dir.path()).unwrap();
        for folder in ["_tPublicAll", "_tPublicCityInstitution"] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            for (guid, name) in houses {
                assert!(
                    list.contains(&format!("{guid} [{name}].xml")),
                    "{folder}: {list}"
                );
            }
            assert_eq!(list.matches("institution_").count(), 6, "{folder}: {list}");
        }
    }

    /// The game moved the finished airship hangar of the Old World from 635
    /// to 636; the New World got stages of its own.
    #[test]
    fn airship_hangars_are_added_to_the_shipyards() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        for guid in ["636", "692", "693", "695"] {
            write(&format!("_tAll/{guid} [Hangar].xml"), b"");
        }
        write("_tPublicShipyards/xml.list", b"635 [Hangar].xml\r\n");
        write("_bMonument/xml.list", b"635 [Hangar].xml\r\n");
        complete_lists(dir.path()).unwrap();
        for folder in ["_tPublicShipyards", "_bMonument"] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            assert_eq!(list.lines().count(), 5, "{folder}: {list}");
            assert!(list.contains("636 [Hangar].xml"), "{folder}: {list}");
        }
    }

    #[test]
    fn build_permit_farms_are_added_to_moderate_and_all_lists() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("_tAll/24657 [Forester].xml", b"");
        write("_tAll/24658 [Aquafarm].xml", b"");
        write("_tFarms1Moderate/xml.list", b"1010262 [Farm].xml\r\n");
        write("_tFarmsAll/xml.list", b"1010262 [Farm].xml\r\n");
        complete_lists(dir.path()).unwrap();
        for folder in ["_tFarms1Moderate", "_tFarmsAll"] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            assert!(list.contains("24657 [Forester].xml"), "{folder}: {list}");
            assert!(list.contains("24658 [Aquafarm].xml"), "{folder}: {list}");
        }
    }

    #[test]
    fn war_airships_are_added_to_the_airship_list() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let ships = [
            "1054", "1056", "1731", "1732", "4386", "103557", "103826", "104104",
        ];
        for guid in ships {
            write(&format!("_tAll/{guid} [Airship].xml"), b"");
        }
        write("_sShipsAirShip/xml.list", b"101136 [Zephyr].xml\r\n");
        complete_lists(dir.path()).unwrap();
        let list = fs::read_to_string(dir.path().join("_sShipsAirShip/xml.list")).unwrap();
        for guid in ships {
            assert!(list.contains(&format!("{guid} [Airship].xml")), "{list}");
        }
    }

    #[test]
    fn model_lists_get_the_missing_models() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let folders = [
            "_lModelsFactory",
            "_lModelsFarm",
            "_lModelsHarbor",
            "_lModelsMisc",
            "_lModelsOrnamental",
            "_lModelsPublic",
            "_lModelsRailroad",
            "_lModelsResidents",
            "_lModelsShips",
        ];
        for folder in folders {
            write(&format!("{folder}/xml.list"), b"1 [Old].xml\r\n");
        }
        let expected: [(&str, &[&str]); 7] = [
            ("_lModelsFactory", &["1388", "5458", "6080"]),
            ("_lModelsFarm", &["1345", "5457", "5463", "1010558"]),
            ("_lModelsPublic", &["5164", "6353"]),
            ("_lModelsOrnamental", &["5187", "20860"]),
            ("_lModelsResidents", &["5405", "6086"]),
            (
                "_lModelsShips",
                &["1054", "1060", "720", "7995", "102875", "15831", "15836"],
            ),
            (
                "_lModelsMisc",
                &[
                    "538", "614", "618", "625", "635", "923", "1047", "1309", "1363", "2632",
                    "5464", "6117", "6136", "10293", "11478",
                ],
            ),
        ];
        for (_, guids) in &expected {
            for guid in *guids {
                write(&format!("_tAll/{guid} [Model].xml"), b"");
            }
        }
        let excluded = [
            "126945", "10244", "10187", "14202", "24055", "5989", "2533", "2231", "4781", "103542",
            "1954", "7413", "13991", "12712", "10284",
        ];
        for guid in excluded {
            write(&format!("_tAll/{guid} [Quest].xml"), b"");
        }
        complete_lists(dir.path()).unwrap();
        complete_lists(dir.path()).unwrap();
        for (folder, guids) in &expected {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            let lines: Vec<&str> = list.lines().collect();
            assert_eq!(lines.len(), guids.len() + 1, "{folder}: {list}");
            let unique: std::collections::HashSet<&str> = lines.iter().copied().collect();
            assert_eq!(unique.len(), lines.len(), "{folder}: {list}");
            for guid in *guids {
                assert!(
                    lines
                        .iter()
                        .any(|line| line.starts_with(&format!("{guid} "))),
                    "{folder} misses {guid}: {list}"
                );
            }
        }
        for folder in ["_lModelsHarbor", "_lModelsRailroad"] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            assert_eq!(list, "1 [Old].xml\r\n", "{folder}");
        }
        for guid in excluded {
            for folder in folders {
                let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
                assert!(
                    !list.contains(&format!("{guid} ")),
                    "{folder} has {guid}: {list}"
                );
            }
        }
    }

    #[test]
    fn ammunition_goods_and_their_buffs_are_added_to_the_lists() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &[u8]| {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let goods = [
            ("846", "Bombs"),
            ("847", "Sea_Mines"),
            ("848", "Flyers"),
            ("849", "Care_Packages"),
            ("850", "Water_Drop"),
        ];
        for (guid, name) in goods {
            write(&format!("_tAll/{guid} [{name}].xml"), b"");
        }
        let townhall = [
            ("1284", "Outrage"),
            ("1285", "Resentment"),
            ("1286", "Mistrust"),
        ];
        let guildhouse = [
            ("1287", "Outrage"),
            ("1288", "Resentment"),
            ("1289", "Mistrust"),
        ];
        let townhall_care = [
            ("1292", "Received"),
            ("1293", "Consuming"),
            ("1294", "Satisfaction"),
        ];
        let guildhouse_care = [
            ("1297", "Received"),
            ("1298", "Consuming"),
            ("1299", "Satisfaction"),
        ];
        for (guid, name) in townhall
            .into_iter()
            .chain(guildhouse)
            .chain(townhall_care)
            .chain(guildhouse_care)
        {
            write(&format!("_tAll/{guid} [{name}].xml"), b"");
        }
        for folder in [
            "_pProductsAll",
            "_pProductsOther",
            "_tBuffGuildhouse",
            "_tBuffTownhall",
            "_iItemsBuffs",
        ] {
            write(&format!("{folder}/xml.list"), b"1 [Old].xml\r\n");
        }
        write("_pProductsRaw/xml.list", b"1 [Old].xml\r\n");
        complete_lists(dir.path()).unwrap();
        complete_lists(dir.path()).unwrap();
        for folder in ["_pProductsAll", "_pProductsOther"] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            let lines: Vec<&str> = list.lines().collect();
            assert_eq!(lines.len(), 6, "{folder}: {list}");
            let unique: std::collections::HashSet<&str> = lines.iter().copied().collect();
            assert_eq!(unique.len(), lines.len(), "{folder}: {list}");
            for (guid, name) in goods {
                assert!(
                    list.contains(&format!("{guid} [{name}].xml")),
                    "{folder}: {list}"
                );
            }
        }
        for (folder, buffs) in [
            (
                "_tBuffTownhall",
                [
                    ("1284", "Outrage"),
                    ("1285", "Resentment"),
                    ("1286", "Mistrust"),
                    ("1292", "Received"),
                    ("1293", "Consuming"),
                    ("1294", "Satisfaction"),
                ],
            ),
            (
                "_tBuffGuildhouse",
                [
                    ("1287", "Outrage"),
                    ("1288", "Resentment"),
                    ("1289", "Mistrust"),
                    ("1297", "Received"),
                    ("1298", "Consuming"),
                    ("1299", "Satisfaction"),
                ],
            ),
        ] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            let lines: Vec<&str> = list.lines().collect();
            assert_eq!(lines.len(), 7, "{folder}: {list}");
            for (guid, name) in buffs {
                assert!(
                    list.contains(&format!("{guid} [{name}].xml")),
                    "{folder}: {list}"
                );
            }
        }
        for folder in ["_pProductsRaw", "_iItemsBuffs"] {
            let list = fs::read_to_string(dir.path().join(folder).join("xml.list")).unwrap();
            assert_eq!(list, "1 [Old].xml\r\n", "{folder}");
        }
    }

    #[test]
    fn the_table_names_folders_and_numbers() {
        for line in NEWER.lines().filter(|line| !line.starts_with('#')) {
            let (folder, guids) = line.split_once(": ").unwrap();
            assert!(folder.starts_with('_') || folder == "Projectile");
            assert!(guids.split(' ').all(|guid| guid.parse::<u32>().is_ok()));
        }
    }

    fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }

    /// Double-quoted string literals of production code, without comments or
    /// `#[cfg(test)]` tails.
    fn string_literals(text: &str) -> Vec<String> {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"//") {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            } else if bytes[i..].starts_with(b"/*") {
                i += 2;
                while i + 1 < bytes.len() && !bytes[i..].starts_with(b"*/") {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            } else if bytes[i] == b'"' {
                i += 1;
                let mut literal = String::new();
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                    }
                    literal.push(bytes[i] as char);
                    i += 1;
                }
                i += 1;
                out.push(literal);
            } else if bytes[i] == b'\'' {
                if i + 2 < bytes.len() && bytes[i + 2] == b'\'' {
                    i += 3;
                } else if i + 3 < bytes.len() && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                    i += 4;
                } else {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        out
    }

    /// Every list folder the table completes must be named by some picker or
    /// matched by a `#prefix` folder filter in the production code.
    #[test]
    fn every_table_list_is_offered_by_some_picker() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("crates");
        let mut files = Vec::new();
        for crate_name in ["modtool-gui", "modtool-features", "modtool-anno"] {
            collect_rs(&crates.join(crate_name).join("src"), &mut files);
        }
        let mut literals = Vec::new();
        for path in files {
            if path
                .file_name()
                .is_some_and(|name| name == "newer_objects.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let production = text.split("#[cfg(test)]").next().unwrap_or("");
            literals.extend(string_literals(production));
        }
        let literals: Vec<String> = literals.iter().map(|lit| lit.to_lowercase()).collect();
        let mut unread = Vec::new();
        for line in NEWER.lines().filter(|line| !line.starts_with('#')) {
            let Some((folder, _)) = line.split_once(": ") else {
                continue;
            };
            let folder = folder.to_lowercase();
            let read = literals.iter().any(|literal| {
                if literal.contains(&folder) {
                    return true;
                }
                let mut rest = literal.as_str();
                while let Some(at) = rest.find('#') {
                    rest = &rest[at + 1..];
                    let end = rest
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .unwrap_or(rest.len());
                    let prefix = &rest[..end];
                    if !prefix.is_empty() && folder.starts_with(prefix) {
                        return true;
                    }
                    rest = &rest[end..];
                }
                false
            });
            if !read {
                unread.push(folder);
            }
        }
        assert!(
            unread.is_empty(),
            "lists the newer table writes but no picker reads: {unread:?}"
        );
    }
}
