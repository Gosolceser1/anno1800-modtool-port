//! Ship skins in the Vehicle editor: `$BTCLONESKIN` (`MODCLONE`, 57907) and the
//! skins packed into the ship's mod (`SAVESKINS`, 59635).

use std::path::Path;

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::export::ExtraResource;

use super::is_mod_guid;
use crate::data::loader::LoadedCatalog;
use crate::editors::editor_tools::asset_copy;

/// Anchor asset of new skins (57928).
const SKIN_ANCHOR: &str = "130248";

/// GUIDs of every skin, for `$BTADDSKIN` (73653). It asks for templates with
/// "Skin", but WatchDog only knows this one (`g_allSkins`).
pub fn all_skins(loaded: &LoadedCatalog) -> Vec<String> {
    loaded
        .catalog
        .assets
        .iter()
        .filter(|asset| !asset.guid.is_empty() && asset.template == "Skin")
        .map(|asset| asset.guid.clone())
        .collect()
}

/// A skin as it is written into a mod: without its `ID` and unlocked
/// (57930, 59686).
pub struct Skin {
    pub guid: String,
    document: Document,
    asset: NodeId,
}

impl Skin {
    pub fn read(loaded: &LoadedCatalog, guid: &str) -> Result<Self, String> {
        let (document, asset) = asset_copy(loaded, guid)?;
        let mut skin = Self {
            guid: guid.to_owned(),
            document,
            asset,
        };
        skin.document
            .delete_node("//Values/Standard/ID")
            .map_err(|error| error.to_string())?;
        skin.replace("Locked", "DefaultLockedState", "0")?;
        Ok(skin)
    }

    /// `MODCLONE`: a new skin after its source. It gets texts of its own; the
    /// original writes the new name over the text of the game's skin.
    pub fn make_clone(
        &mut self,
        [guid, name_guid, description_guid]: [&str; 3],
        name: &str,
    ) -> Result<(), String> {
        self.replace("Standard", "GUID", guid)?;
        self.replace("Standard", "Name", name)?;
        self.replace("Skin", "SkinName", name_guid)?;
        self.replace("Skin", "SkinDescription", description_guid)?;
        guid.clone_into(&mut self.guid);
        Ok(())
    }

    fn replace(&mut self, section: &str, name: &str, text: &str) -> Result<(), String> {
        self.document
            .replace_node(&format!("//Values/{section}"), name, text)
            .map_err(|error| error.to_string())
    }

    fn value(&self, section: &str, name: &str) -> Option<String> {
        self.document
            .path_text(self.asset, &["Values", section, name])
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    /// Text GUID of the description.
    pub fn description_guid(&self) -> Option<String> {
        self.value("Skin", "SkinDescription")
    }

    /// The texts of `SAVELANGUAGE` (53908) as (text GUID, object with the
    /// text): the name is that of the skin itself.
    pub fn texts(&self) -> Vec<(String, String)> {
        let name = self.value("Skin", "SkinName");
        let name = name.map(|guid| (guid, self.guid.clone()));
        let description = self.description_guid();
        name.into_iter()
            .chain(description.map(|guid| (guid.clone(), guid)))
            .collect()
    }

    /// The ModOp that adds or replaces the skin.
    pub fn modop_xml(&self) -> Result<String, String> {
        let asset =
            serialize_asset_xml(&self.document, self.asset).map_err(|error| error.to_string())?;
        let operation = if is_mod_guid(&self.guid) {
            format!(
                "<ModOp GUID='{SKIN_ANCHOR}' Type=\"{}\">",
                modtool_core::modop_type::ADD_NEXT_SIBLING
            )
        } else {
            format!(
                "<ModOp GUID='{}' Type=\"{}\" Path=\"/\">",
                self.guid,
                modtool_core::modop_type::REPLACE
            )
        };
        Ok(format!("{operation}\n{}\n</ModOp>\n", asset.trim()))
    }

    /// Icon and model folders of the skin that exist under `graphics_root`
    /// (`$APPGFX`). Files of the game itself are not there and not needed.
    pub fn resources(&self, graphics_root: &Path) -> Vec<ExtraResource> {
        let mut resources = Vec::new();
        if let Some(icon) = self
            .value("Standard", "IconFilename")
            .and_then(|path| safe_path(&path))
            && graphics_root.join(&icon).is_file()
        {
            resources.push(ExtraResource::file(graphics_root.join(&icon), icon));
        }
        let mut folders = Vec::new();
        for list in self
            .document
            .descendants_named(self.asset, "SkinVariations")
        {
            for item in self.document.children_named(list, "Item") {
                let folder = self
                    .document
                    .child_text(item, "FileName")
                    .and_then(|path| safe_path(&path))
                    .and_then(|path| path.rsplit_once('/').map(|(folder, _)| folder.to_owned()));
                if let Some(folder) = &folder
                    && !folders.contains(folder)
                {
                    crate::program::game_models::fetch(&graphics_root.join(folder));
                }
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
        let loaded = crate::data::loader::load_assets_file(&file, &mut |_| {}).unwrap();
        assert_eq!(all_skins(&loaded), ["133344"]);
        let mut skin = Skin::read(&loaded, "133344").unwrap();
        assert_eq!(skin.description_guid().as_deref(), Some("5002"));
        assert_eq!(
            skin.texts(),
            [("5001", "133344"), ("5002", "5002")].map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        let xml = skin.modop_xml().unwrap();
        assert!(xml.starts_with("<ModOp GUID='133344' Type=\"replace\" Path=\"/\">"));
        assert!(xml.contains("<DefaultLockedState>0</DefaultLockedState>"));

        let ids = ["1400000001", "1400000002", "1400000003"];
        skin.make_clone(ids, "Red & Gold").unwrap();
        assert_eq!(skin.texts()[0], (ids[1].to_owned(), ids[0].to_owned()));
        let xml = skin.modop_xml().unwrap();
        assert!(xml.starts_with("<ModOp GUID='130248' Type=\"addNextSibling\">"));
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

        assert!(Skin::read(&loaded, "1").is_err());
    }
}
