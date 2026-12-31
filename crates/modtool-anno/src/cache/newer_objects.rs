//! The lists of objects below `EditorFiles` that windows and search offer.
//!
//! They are shipped files of October 2022, which neither `AssetSplit.exe` nor
//! `CreateCache.exe` renews: the goods and buildings of the last DLC and some
//! older ones are missing in every choice of the original.

use super::*;

const NEWER: &str = include_str!("newer_objects.txt");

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
        // The old Windows character set, and no line end
        write("_pProductsRaw/xml.list", b"5383 [Kr\xe4uter].xml");
        for _ in 0..2 {
            complete_lists(dir.path()).unwrap();
            let list = fs::read_to_string(dir.path().join("_pProductsRaw/xml.list")).unwrap();
            assert_eq!(
                list,
                "5383 [Kräuter].xml\r\n5380 [Calamari].xml\r\n5384 [Leather].xml\r\n"
            );
        }
        assert!(!dir.path().join("_pProductsAll").exists());
    }

    #[test]
    fn the_table_names_folders_and_numbers() {
        for line in NEWER.lines().filter(|line| !line.starts_with('#')) {
            let (folder, guids) = line.split_once(": ").unwrap();
            assert!(folder.starts_with('_'), "{folder}");
            assert!(guids.split(' ').all(|guid| guid.parse::<u32>().is_ok()));
        }
    }
}
