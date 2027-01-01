//! A file of the game as it is with the installed mods on: the mods in the
//! order of the game, and each mod's lists of changes made in the file, in
//! memory. This is the part the mod tool adds around what came from the viewer.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::game::Which;
use crate::mods::{self, Mod};
use crate::patch::ops::{self, Around, Told};
use crate::patch::order;
use crate::patch::tree::{self, Tree};

/// Such a list is only read when another one names it.
const INCLUDED: &str = ".include.xml";
/// The endings behind which a list means the file without its ".xml".
const DOUBLE: [&str; 2] = [".cfg.xml", ".fc.xml"];

/// The mods of a game folder, as the game takes them.
#[derive(Debug, Default)]
pub struct Installed {
    /// In the order in which the game makes their changes.
    pub mods: Vec<Mod>,
    /// What the order had to say: a mod twice, one replaced, a ring of "after".
    pub remarks: Vec<String>,
}

/// A file with the changes of the mods in it.
#[derive(Debug)]
pub struct Applied {
    pub bytes: Vec<u8>,
    /// What became of each mod's list, by the name of the mod.
    pub told: Vec<(String, Told)>,
}

/// The mods installed in the folder `mods` of the game in *game*.
pub fn installed(game: &Path) -> Result<Installed, String> {
    in_order(mods::installed(game)?)
}

/// The mods in the folder *mods* itself, wherever it lies.
pub fn installed_in(mods: &Path) -> Result<Installed, String> {
    in_order(mods::players(mods)?)
}

fn in_order(found: Vec<Mod>) -> Result<Installed, String> {
    let (mods, remarks) = order::ordered(Which::Anno1800, found);
    Ok(Installed { mods, remarks })
}

/// The name in the game of what a list changes. None: it is for others.
fn target(name: &str) -> Option<&str> {
    if name.ends_with(INCLUDED) {
        return None;
    }
    let is_double = DOUBLE.iter().any(|own| name.ends_with(own));
    if is_double {
        name.strip_suffix(".xml")
    } else {
        Some(name)
    }
}

impl Installed {
    /// Whether a mod has a list of changes for the file *name* of the game
    /// (lower case, with `/`, as `data/config/export/main/asset/assets.xml`).
    pub fn changes(&self, name: &str) -> bool {
        self.lists(name).next().is_some()
    }

    fn lists<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (&'a Mod, &'a Path)> {
        self.mods.iter().flat_map(move |own| {
            let wanted = own
                .changes
                .iter()
                .filter(move |list| target(&list.name) == Some(name));
            wanted.map(move |list| (own, list.path.as_path()))
        })
    }

    /// The file *name* of the game, whose text without mods is *first*, with
    /// the changes of every mod in it.
    pub fn applied(&self, name: &str, first: &[u8]) -> Result<Applied, String> {
        // No mod has a word to say about it: the file stays, byte for byte.
        if !self.changes(name) {
            return Ok(Applied {
                bytes: first.to_vec(),
                told: Vec::new(),
            });
        }
        let ids: HashSet<String> = self.mods.iter().map(Mod::known_as).collect();
        let options = HashMap::new();
        let mut tree = Tree::read(first.to_vec())?;
        let mut told = Vec::new();
        for (own, list) in self.lists(name) {
            let id = own.known_as();
            let around = Around {
                which: Which::Anno1800,
                ids: &ids,
                options: &options,
                id: &id,
                folder: &own.folder,
            };
            told.push((own.title(), ops::make(&mut tree, list, &around)));
        }
        let bytes = tree::together(first, &tree.pieces())
            .ok_or_else(|| String::from("the changed file could not be put together"))?;
        Ok(Applied { bytes, told })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ASSETS: &str = "data/config/export/main/asset/assets.xml";
    const GAME: &str = "<AssetList><Groups><Group><Assets>\
        <Asset><Template>Product</Template><Values><Standard><GUID>1010200</GUID><Name>Fish</Name></Standard>\
        <Product><StorageLevel>Building</StorageLevel></Product></Values></Asset>\
        <Asset><Template>Product</Template><Values><Standard><GUID>1010201</GUID><Name>Wool</Name></Standard>\
        </Values></Asset></Assets></Group></Groups></AssetList>";

    fn laid(root: &Path, folder: &str, about: &str, list: &str) {
        let at = root.join(folder).join("data/config/export/main/asset");
        fs::create_dir_all(&at).unwrap();
        fs::write(root.join(folder).join("modinfo.json"), about).unwrap();
        fs::write(at.join("assets.xml"), list).unwrap();
    }

    fn place(name: &str) -> std::path::PathBuf {
        let at =
            std::env::temp_dir().join(format!("modtool-modloader-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(&at).unwrap();
        at
    }

    #[test]
    fn the_changes_of_the_mods_are_made_in_the_order_of_the_game() {
        let root = place("order");
        // "b" says it comes after "a", though its folder sorts first.
        laid(
            &root,
            "[A] comes later",
            r#"{"ModID":"b","Version":"1.0.0","LoadAfterIds":["a"]}"#,
            "<ModOps><ModOp Type='replace' GUID='1010200' Path='/Values/Standard/Name'><Name>Cod</Name></ModOp></ModOps>",
        );
        laid(
            &root,
            "[B] comes first",
            r#"{"ModID":"a","Version":"1.0.0"}"#,
            "<ModOps><ModOp Type='replace' GUID='1010200' Path='/Values/Standard/Name'><Name>Herring</Name></ModOp>\
             <ModOp Type='add' GUID='1010201' Path='/Values'><Product><StorageLevel>Area</StorageLevel></Product></ModOp></ModOps>",
        );
        laid(
            &root,
            "-switched off",
            r#"{"ModID":"c","Version":"1.0.0"}"#,
            "<ModOps><ModOp Type='remove' GUID='1010201'/></ModOps>",
        );
        let installed = installed_in(&root).unwrap();
        let ids: Vec<String> = installed.mods.iter().map(Mod::known_as).collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(installed.changes(ASSETS));
        assert!(!installed.changes("data/config/gui/texts_english.xml"));
        let applied = installed.applied(ASSETS, GAME.as_bytes()).unwrap();
        let text = String::from_utf8(applied.bytes).unwrap();
        assert!(text.contains("<Name>Cod</Name>"), "{text}");
        assert!(
            !text.contains("Herring") && !text.contains("<Name>Fish</Name>"),
            "{text}"
        );
        assert!(
            text.contains("<Name>Wool</Name>")
                && text.contains("<StorageLevel>Area</StorageLevel>"),
            "{text}"
        );
        for (title, told) in &applied.told {
            assert!(told.problems.is_empty(), "{title}: {:?}", told.problems);
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// The mods of a real game on its real `assets.xml`, with the seconds.
    #[test]
    #[ignore = "needs MODLOADER_MODS (a folder of mods) and MODTOOL_ASSETS_XML"]
    fn real_mods_on_the_real_file() {
        let mods = std::env::var("MODLOADER_MODS").unwrap();
        let file = std::env::var("MODTOOL_ASSETS_XML").unwrap();
        let begun = std::time::Instant::now();
        let installed = installed_in(Path::new(&mods)).unwrap();
        println!(
            "{} mods found in {:.2} s",
            installed.mods.len(),
            begun.elapsed().as_secs_f32()
        );
        installed
            .remarks
            .iter()
            .for_each(|own| println!("order: {own}"));
        let first = fs::read(&file).unwrap();
        let begun = std::time::Instant::now();
        let applied = installed.applied(ASSETS, &first).unwrap();
        println!(
            "applied in {:.2} s: {} -> {} bytes",
            begun.elapsed().as_secs_f32(),
            first.len(),
            applied.bytes.len()
        );
        let (mut made, mut unmet, mut problems) = (0, 0, 0);
        for (title, told) in &applied.told {
            made += told.made;
            unmet += told.unmet;
            problems += told.problems.len();
            println!(
                "{title}: {} made, {} unmet, {} problems",
                told.made,
                told.unmet,
                told.problems.len()
            );
            told.problems
                .iter()
                .take(3)
                .for_each(|own| println!("    {own}"));
        }
        println!("all: {made} made, {unmet} unmet, {problems} problems");
    }

    #[test]
    fn a_game_without_mods_keeps_its_file() {
        let root = place("none");
        let installed = installed_in(&root).unwrap();
        assert!(installed.mods.is_empty() && !installed.changes(ASSETS));
        let applied = installed.applied(ASSETS, GAME.as_bytes()).unwrap();
        assert_eq!(applied.bytes, GAME.as_bytes());
        let _ = fs::remove_dir_all(&root);
    }

    /// Two folders of mods that must give the same game: `MODLOADER_SAME_A` and `_B`.
    #[test]
    #[ignore = "needs two folders of mods and the game's file"]
    fn two_ways_of_writing_give_the_same_game() {
        let folder = |name: &str| std::path::PathBuf::from(std::env::var(name).unwrap());
        let first = std::fs::read(folder("MODTOOL_ASSETS_XML")).unwrap();
        let made = |name: &str| {
            let mods = installed_in(&folder(name)).unwrap();
            let done = mods
                .applied("data/config/export/main/asset/assets.xml", &first)
                .unwrap();
            assert_ne!(done.bytes.len(), first.len(), "{name} changed nothing");
            done.bytes
        };
        assert!(made("MODLOADER_SAME_A") == made("MODLOADER_SAME_B"));
    }
}
