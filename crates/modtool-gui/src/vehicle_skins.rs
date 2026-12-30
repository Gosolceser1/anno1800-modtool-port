//! Ship skins in the Vehicle editor: `$BTCLONESKIN` (`MODCLONE`, 57907) and the
//! skins packed into the ship's mod (`SAVESKINS`, 59635).

use std::path::Path;

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::export::ExtraResource;

use crate::editor_tools::asset_copy;
use crate::loader::LoadedCatalog;
use crate::vehicle::is_mod_guid;

/// Anchor asset of new skins (57928).
const SKIN_ANCHOR: &str = "130248";

/// GUIDs of every skin, for `$BTADDSKIN` (73653: templates with "Skin").
pub fn all_skins(loaded: &LoadedCatalog) -> Vec<String> {
    loaded
        .catalog
        .assets
        .iter()
        .filter(|asset| !asset.guid.is_empty() && asset.template.to_lowercase().contains("skin"))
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
    pub fn read(
        loaded: &LoadedCatalog,
        editor_files: Option<&Path>,
        guid: &str,
    ) -> Result<Self, String> {
        let (document, asset) = asset_copy(loaded, editor_files, guid)?;
        let mut skin = Self {
            guid: guid.to_owned(),
            document,
            asset,
        };
        if let Some(standard) = skin.section("Standard") {
            let ids: Vec<NodeId> = skin.document.children_named(standard, "ID").collect();
            for id in ids {
                skin.document.remove(id).map_err(|e| e.to_string())?;
            }
        }
        skin.set("Locked", "DefaultLockedState", "0")?;
        Ok(skin)
    }

    /// `MODCLONE`: a new skin after its source. It gets texts of its own; the
    /// original writes the new name over the text of the game's skin.
    pub fn make_clone(
        &mut self,
        [guid, name_guid, description_guid]: [String; 3],
        name: &str,
    ) -> Result<(), String> {
        self.set("Standard", "GUID", &guid)?;
        self.set("Standard", "Name", name)?;
        self.set("Skin", "SkinName", &name_guid)?;
        self.set("Skin", "SkinDescription", &description_guid)?;
        self.guid = guid;
        Ok(())
    }

    fn section(&self, name: &str) -> Option<NodeId> {
        let values = self.document.child(self.asset, "Values")?;
        self.document.child(values, name)
    }

    /// Set `Values/<section>/<name>`, creating what is missing.
    fn set(&mut self, section: &str, name: &str, text: &str) -> Result<(), String> {
        let values = self
            .document
            .child(self.asset, "Values")
            .ok_or_else(|| format!("skin {} has no <Values>", self.guid))?;
        let mut node = values;
        for tag in [section, name] {
            node = match self.document.child(node, tag) {
                Some(child) => child,
                None => {
                    let child = self.document.new_element(tag).map_err(|e| e.to_string())?;
                    self.document
                        .append_child(node, child)
                        .map_err(|e| e.to_string())?;
                    child
                }
            };
        }
        self.document
            .set_text_content(node, text)
            .map_err(|e| e.to_string())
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

    /// Name texts of a mod's skin, which the ship's mod needs as well. The
    /// game has the texts of its own skins.
    pub fn text_guids(&self) -> Vec<String> {
        [
            Some(self.guid.clone()),
            self.value("Skin", "SkinName"),
            self.description_guid(),
        ]
        .into_iter()
        .flatten()
        .filter(|guid| is_mod_guid(guid))
        .collect()
    }

    /// The ModOp that adds or replaces the skin.
    pub fn modop_xml(&self) -> Result<String, String> {
        let asset =
            serialize_asset_xml(&self.document, self.asset).map_err(|error| error.to_string())?;
        let operation = if is_mod_guid(&self.guid) {
            format!("<ModOp GUID='{SKIN_ANCHOR}' Type=\"addNextSibling\">")
        } else {
            format!("<ModOp GUID='{}' Type=\"Replace\" Path=\"/\">", self.guid)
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
        let mut skin = Skin::read(&loaded, None, "133344").unwrap();
        assert_eq!(skin.description_guid().as_deref(), Some("5002"));
        assert!(skin.text_guids().is_empty());
        let xml = skin.modop_xml().unwrap();
        assert!(xml.starts_with("<ModOp GUID='133344' Type=\"Replace\" Path=\"/\">"));
        assert!(xml.contains("<DefaultLockedState>0</DefaultLockedState>"));

        let ids = ["1400000001", "1400000002", "1400000003"].map(str::to_owned);
        skin.make_clone(ids.clone(), "Red & Gold").unwrap();
        assert_eq!(skin.text_guids(), ids);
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

        assert!(Skin::read(&loaded, None, "1").is_err());
    }
}
