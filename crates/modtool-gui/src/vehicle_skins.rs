//! Ship skins created in the Vehicle editor (`$BTCLONESKIN`, `MODCLONE`, and
//! the asset and file part of `SAVESKINS` 59635–59689).
//!
//! The original wrote each cloned skin to a mod of its own and then copied it
//! into the ship's mod as well. Here the clone lives in the ship's mod only,
//! with its own text GUIDs, so the original skin keeps its name in the game.

use std::path::Path;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::export::ExtraResource;

use crate::loader::LoadedCatalog;

/// Anchor asset of new skins (`MODCLONE`: `//ModOp[1]/@GUID`).
const SKIN_ANCHOR: &str = "130248";

/// A skin cloned in this session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSkin {
    pub guid: String,
    pub name_guid: String,
    pub description_guid: String,
    pub name: String,
    pub description: String,
    /// The complete `<Asset>`.
    asset_xml: String,
}

fn skin_node(loaded: &LoadedCatalog, guid: &str) -> Option<NodeId> {
    let (record, asset) = loaded
        .catalog
        .assets
        .iter()
        .enumerate()
        .find(|(_, asset)| asset.guid == guid && asset.template == "Skin")?;
    loaded.index.node_for_record(record, asset)
}

/// GUIDs of every skin in the game, for `$BTADDSKIN`.
pub fn all_skins(loaded: &LoadedCatalog) -> Vec<String> {
    loaded
        .catalog
        .assets
        .iter()
        .filter(|asset| asset.template == "Skin" && !asset.guid.is_empty())
        .map(|asset| asset.guid.clone())
        .collect()
}

/// Text GUID of the skin's description.
pub fn description_guid(loaded: &LoadedCatalog, guid: &str) -> Option<String> {
    let node = skin_node(loaded, guid)?;
    loaded
        .document
        .path_text(node, &["Values", "Skin", "SkinDescription"])
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Set `parent/name` to `text`, creating the element when it is missing.
fn set_leaf(document: &mut Document, parent: NodeId, name: &str, text: &str) -> Result<(), String> {
    let error = |error| format!("could not write <{name}>: {error}");
    let node = match document.child(parent, name) {
        Some(node) => node,
        None => {
            let node = document.new_element(name).map_err(error)?;
            document.append_child(parent, node).map_err(error)?;
            node
        }
    };
    document.set_text_content(node, text).map_err(error)
}

impl NewSkin {
    /// Copy skin `source` under new GUIDs, unlocked by default.
    pub fn clone_from(
        loaded: &LoadedCatalog,
        source: &str,
        [guid, name_guid, description_guid]: [String; 3],
        name: &str,
        description: &str,
    ) -> Result<Self, String> {
        let node = skin_node(loaded, source)
            .ok_or_else(|| format!("{source} is not a skin of the game"))?;
        let xml = modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
            .map_err(|error| format!("could not copy skin {source}: {error}"))?;
        let mut document = Document::parse(&xml)
            .map_err(|error| format!("could not copy skin {source}: {error}"))?;
        let missing = || format!("skin {source} has an unexpected structure");
        let asset = document.root_element().ok_or_else(missing)?;
        let values = document.child(asset, "Values").ok_or_else(missing)?;
        let standard = document.child(values, "Standard").ok_or_else(missing)?;
        let skin = document.child(values, "Skin").ok_or_else(missing)?;
        for (parent, name) in [(standard, "ID"), (values, "Locked")] {
            let old: Vec<NodeId> = document.children_named(parent, name).collect();
            for node in old {
                document
                    .remove(node)
                    .map_err(|error| format!("could not edit skin {source}: {error}"))?;
            }
        }
        set_leaf(&mut document, standard, "GUID", &guid)?;
        set_leaf(&mut document, standard, "Name", name)?;
        set_leaf(&mut document, skin, "SkinName", &name_guid)?;
        set_leaf(&mut document, skin, "SkinDescription", &description_guid)?;
        let locked = document
            .new_element("Locked")
            .and_then(|locked| document.append_child(values, locked).map(|_| locked))
            .map_err(|error| format!("could not edit skin {source}: {error}"))?;
        set_leaf(&mut document, locked, "DefaultLockedState", "0")?;
        Ok(Self {
            guid,
            name_guid,
            description_guid,
            name: name.to_owned(),
            description: description.to_owned(),
            asset_xml: document.to_string(),
        })
    }

    /// The ModOp that adds the skin to the game.
    pub fn modop_xml(&self) -> String {
        format!(
            "<ModOp Type=\"addNextSibling\" GUID=\"{SKIN_ANCHOR}\">\n{}\n</ModOp>\n",
            self.asset_xml.trim()
        )
    }

    /// `(text GUID, text)` entries for the language files.
    pub fn texts(&self) -> [(String, String); 3] {
        [
            (self.guid.clone(), self.name.clone()),
            (self.name_guid.clone(), self.name.clone()),
            (self.description_guid.clone(), self.description.clone()),
        ]
    }

    /// Icon and model folders of the skin that exist under `graphics_root`
    /// (`$APPGFX`). Files of the game itself are not there and not needed.
    pub fn resources(&self, graphics_root: &Path) -> Vec<ExtraResource> {
        let Ok(document) = Document::parse(&self.asset_xml) else {
            return Vec::new();
        };
        let Some(asset) = document.root_element() else {
            return Vec::new();
        };
        let mut resources = Vec::new();
        if let Some(icon) = document
            .path_text(asset, &["Values", "Standard", "IconFilename"])
            .and_then(|path| safe_path(&path))
            && graphics_root.join(&icon).is_file()
        {
            resources.push(ExtraResource::file(graphics_root.join(&icon), icon));
        }
        let mut folders = Vec::new();
        for list in document.descendants_named(asset, "SkinVariations") {
            for item in document.children_named(list, "Item") {
                let folder = document
                    .child_text(item, "FileName")
                    .and_then(|path| safe_path(&path))
                    .and_then(|path| path.rsplit_once('/').map(|(folder, _)| folder.to_owned()));
                if let Some(folder) = folder
                    && !folders.contains(&folder)
                    && graphics_root.join(&folder).is_dir()
                {
                    folders.push(folder);
                }
            }
        }
        resources.extend(folders.into_iter().map(|folder| ExtraResource::Directory {
            source: graphics_root.join(&folder),
            relative_path: folder,
        }));
        resources
    }
}

/// A relative game path with `/`; `None` when it would leave the folder.
fn safe_path(path: &str) -> Option<String> {
    let path = path.trim().replace('\\', "/");
    let ok = !path.is_empty()
        && !path.contains(':')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    ok.then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSETS: &str = "<AssetList><Assets><Asset><Template>Skin</Template><Values><Standard><GUID>133344</GUID><ID>x</ID><Name>Old</Name><IconFilename>data/ui/skin.png</IconFilename></Standard><Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin><Object><SkinVariations><Item><FileName>data/ships/red/ship.cfg</FileName></Item><Item><FileName>../../secret/ship.cfg</FileName></Item></SkinVariations></Object><Locked><DefaultLockedState>1</DefaultLockedState></Locked></Values></Asset></Assets></AssetList>";

    #[test]
    fn cloned_skin_has_its_own_ids_and_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("assets.xml");
        std::fs::write(&file, ASSETS).unwrap();
        let loaded = crate::loader::load_assets_file(&file, &mut |_| {}).unwrap();
        assert_eq!(all_skins(&loaded), ["133344"]);
        assert_eq!(description_guid(&loaded, "133344").as_deref(), Some("5002"));

        let ids = ["1400000001", "1400000002", "1400000003"].map(str::to_owned);
        let skin = NewSkin::clone_from(&loaded, "133344", ids, "Red & Gold", "Nice").unwrap();
        let xml = skin.modop_xml();
        let document = Document::parse(&format!("<ModOps>{xml}</ModOps>")).unwrap();
        let asset = document
            .descendants_named(document.root(), "Asset")
            .next()
            .unwrap();
        let text = |path: &[&str]| document.path_text(asset, path);
        assert_eq!(
            text(&["Values", "Standard", "GUID"]).as_deref(),
            Some("1400000001")
        );
        assert_eq!(
            text(&["Values", "Standard", "Name"]).as_deref(),
            Some("Red & Gold")
        );
        assert_eq!(
            text(&["Values", "Skin", "SkinName"]).as_deref(),
            Some("1400000002")
        );
        assert_eq!(
            text(&["Values", "Locked", "DefaultLockedState"]).as_deref(),
            Some("0")
        );
        assert_eq!(xml.matches("<Locked>").count(), 1);
        assert!(!xml.contains("<ID>"));

        // Only files that exist in the graphics folder are packed, and paths
        // cannot point outside it.
        assert!(skin.resources(dir.path()).is_empty());
        std::fs::create_dir_all(dir.path().join("data/ships/red")).unwrap();
        std::fs::create_dir_all(dir.path().join("data/ui")).unwrap();
        std::fs::write(dir.path().join("data/ui/skin.png"), b"x").unwrap();
        assert_eq!(skin.resources(dir.path()).len(), 2);

        assert!(NewSkin::clone_from(&loaded, "1", Default::default(), "a", "b").is_err());
    }
}
