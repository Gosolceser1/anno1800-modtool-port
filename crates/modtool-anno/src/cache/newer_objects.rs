//! The lists of objects below `EditorFiles` that windows and search offer.
//!
//! They are shipped files of October 2022, which neither `AssetSplit.exe` nor
//! `CreateCache.exe` renews: the goods and buildings of the last DLC and some
//! older ones are missing in every choice of the original.

use super::*;

const NEWER: &str = include_str!("newer_objects.txt");
/// The table that the lists of a folder were completed with.
const COMPLETED_WITH: &str = "newer_objects.txt";

/// Whether the lists were completed with the table of this version. After an
/// update of ModTool they are not.
pub fn lists_are_complete(editor_files: &Path) -> bool {
    fs::read(editor_files.join(COMPLETED_WITH)).is_ok_and(|table| table == NEWER.as_bytes())
}

/// Adds the newer objects that the split game has to the lists. Lists that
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
    fs::write(editor_files.join(COMPLETED_WITH), NEWER)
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
    fn the_table_names_folders_and_numbers() {
        for line in NEWER.lines().filter(|line| !line.starts_with('#')) {
            let (folder, guids) = line.split_once(": ").unwrap();
            assert!(folder.starts_with('_') || folder == "Projectile");
            assert!(guids.split(' ').all(|guid| guid.parse::<u32>().is_ok()));
        }
    }
}
