//! Template, regions and rarity of an object, read from the loaded data or,
//! while that is still being loaded, from its file below `EditorFiles`.

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::item::default_allocation_for_template;

use crate::editors::object_icon::IconContext;
use crate::ui::form::translate;
use crate::windows::quickload::{contains, editor_files, editor_of_template};

impl IconContext<'_> {
    fn read(&self, guid: &str, path: &[&str]) -> Option<String> {
        let text = |document: &Document, asset: NodeId| {
            let node = document.find_path(asset, path)?;
            let text = document.text_content(node)?.trim().to_owned();
            (!text.is_empty()).then_some(text)
        };
        if let Some(loaded) = self.loaded {
            let node = loaded.node_of(loaded.find_object(guid)?)?;
            return text(&loaded.document, node);
        }
        let file =
            crate::windows::item_preview::object_file(&editor_files(self.resources, ""), guid)?;
        let document = Document::parse_bytes(&std::fs::read(file).ok()?).ok()?;
        let asset = modtool_anno::catalog::asset_definition_nodes(&document)
            .into_iter()
            .next()?;
        text(&document, asset)
    }

    /// The text of an object, or its internal name when it has none.
    pub fn name_of(&self, guid: &str) -> String {
        let name = self.texts.text_for_id(guid);
        if name != guid {
            return name;
        }
        self.read(guid, &["Values", "Standard", "Name"])
            .unwrap_or(name)
    }

    /// Whether there is an object file. Without one the functions of the
    /// original end with a bare `Return`, which gives 0, and lists show "0".
    fn has_object(&self, guid: &str) -> bool {
        match self.loaded {
            Some(loaded) => loaded.find_object(guid).is_some(),
            None => {
                crate::windows::item_preview::object_file(&editor_files(self.resources, ""), guid)
                    .is_some()
            }
        }
    }

    /// `MODGETTEMPLATE` as a list or label shows it.
    pub fn shown_template(&self, guid: &str) -> String {
        if self.has_object(guid) {
            self.template_of(guid)
        } else {
            "0".to_owned()
        }
    }

    /// `MODGETREGION($ID, 1)` as a list or label shows it.
    pub fn shown_regions(&self, guid: &str) -> String {
        if self.has_object(guid) {
            self.mod_regions_of(guid).join(";")
        } else {
            "0".to_owned()
        }
    }

    /// `MODGETTEMPLATE` (66930)
    pub fn template_of(&self, guid: &str) -> String {
        self.read(guid, &["Template"]).unwrap_or_default()
    }

    fn translated(&self, regions: &str) -> Vec<String> {
        let regions = regions.split(';').filter(|region| !region.is_empty());
        regions.map(|region| translate(self.lang, region)).collect()
    }

    /// `MODGETREGION($ID)` (43978): the regions as in the game's data.
    pub fn region_names_of(&self, guid: &str) -> String {
        let regions = self
            .read(guid, &["Values", "Building", "AssociatedRegions"])
            .or_else(|| self.read(guid, &["Values", "Product", "AssociatedRegion"]));
        regions.unwrap_or_default().trim_end_matches(';').to_owned()
    }

    /// `MODGETREGION($ID, 1)`
    pub fn mod_regions_of(&self, guid: &str) -> Vec<String> {
        self.translated(&self.region_names_of(guid))
    }

    /// `_GETREGION_XML($ID, 1)` (47339): the regions of an object, for items
    /// where they are equipped.
    pub fn region_of(&self, guid: &str) -> String {
        if !self.has_object(guid) {
            return "0".to_owned();
        }
        let template = self.template_of(guid);
        if editor_of_template(&template) == Some(4) {
            let allocation = self
                .read(guid, &["Values", "Item", "Allocation"])
                .or_else(|| default_allocation_for_template(&template).map(str::to_owned));
            return translate(self.lang, &allocation.unwrap_or_default());
        }
        let regions = self
            .read(guid, &["Values", "Product", "AssociatedRegion"])
            .or_else(|| self.read(guid, &["Values", "Building", "AssociatedRegions"]))
            .or_else(|| contains(&template, "_arc").then(|| "Arctic".to_owned()));
        self.translated(&regions.unwrap_or_default()).join(", ")
    }

    /// The rarity of an item; the file of a common one does not name it
    /// (`rarity.cache`, `GETOBJ` 47256).
    fn item_quality(&self, guid: &str) -> Option<String> {
        let common = || {
            let item = editor_of_template(&self.template_of(guid)) == Some(4);
            item.then(|| "Common".to_owned())
        };
        let rarity = self.read(guid, &["Values", "Item", "Rarity"]);
        rarity.or_else(common)
    }

    /// The rarity of `GETOBJ` (47250), "" for other objects than items.
    pub fn item_rarity(&self, guid: &str) -> String {
        translate(self.lang, &self.item_quality(guid).unwrap_or_default())
    }

    /// `GETRARITY_INTERNAL` (47274): the rarity, or the template.
    pub fn rarity_of(&self, guid: &str) -> String {
        let rarity = self.item_quality(guid);
        translate(
            self.lang,
            &rarity.unwrap_or_else(|| self.shown_template(guid)),
        )
    }
}
