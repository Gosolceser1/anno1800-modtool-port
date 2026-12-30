//! The template groups of `res/templateGroups.xml`.

use super::*;

/// The seven template groups from `res/templateGroups.xml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TemplateGroups {
    pub product: Vec<String>,
    pub farm: Vec<String>,
    pub factory: Vec<String>,
    pub item: Vec<String>,
    pub vehicle: Vec<String>,
    pub public: Vec<String>,
    pub skin: Vec<String>,
}

/// Template family classification used for the `*MODs` output folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateFamily {
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
    Skin,
    ProductionChain,
    ConstructionCategory,
    ItemEffectTargetPool,
    Farmfield,
}

impl TemplateFamily {
    /// Folder below `EditorFiles` that receives a ModTool mod file, or `None`
    /// for templates that are only saved to `_tAll`.
    pub const fn mod_folder(self) -> Option<&'static str> {
        match self {
            TemplateFamily::Product => Some(MOD_FOLDER_PRODUCTS),
            TemplateFamily::Farm => Some(MOD_FOLDER_FARMS),
            TemplateFamily::Factory => Some(MOD_FOLDER_FACTORIES),
            TemplateFamily::Item => Some(MOD_FOLDER_ITEMS),
            TemplateFamily::Vehicle => Some(MOD_FOLDER_SHIPS),
            TemplateFamily::Public => Some(MOD_FOLDER_PUBLIC),
            TemplateFamily::Skin => Some(MOD_FOLDER_SKINS),
            TemplateFamily::ProductionChain => Some(MOD_FOLDER_PROD_CHAIN),
            TemplateFamily::ConstructionCategory => Some(MOD_FOLDER_MENUS),
            TemplateFamily::ItemEffectTargetPool => Some(MOD_FOLDER_EFFECTS),
            TemplateFamily::Farmfield => Some(MOD_FOLDER_FARMFIELDS),
        }
    }
}

impl TemplateGroups {
    /// Parse `templateGroups.xml` (`initTemplates`, lines 180-213).
    ///
    /// The C# XPath expressions are `/Templates/<Group>/Item`; `Item/Item` is
    /// the Item family. InnerText is used verbatim (not trimmed).
    pub fn from_document(document: &Document) -> Self {
        let mut groups = Self::default();
        let Some(root) = document.root_element() else {
            return groups;
        };
        if document.name(root) != Some("Templates") {
            return groups;
        }
        let collect = |group: &str| -> Vec<String> {
            document
                .child(root, group)
                .map(|node| {
                    document
                        .children_named(node, "Item")
                        .filter_map(|item| document.text_content(item))
                        .map(|text| text.into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        groups.product = collect("Product");
        groups.farm = collect("Farm");
        groups.factory = collect("Factory");
        groups.item = collect("Item");
        groups.vehicle = collect("Vehicle");
        groups.public = collect("Public");
        groups.skin = collect("Skin");
        groups
    }

    /// Load and parse `templateGroups.xml` (C# throws if the file is missing).
    pub fn load(path: &Path) -> Result<Self, CacheError> {
        let document = read_document(path)?;
        Ok(Self::from_document(&document))
    }

    /// Classify a template exactly as `initTemplates` + `integrate` do.
    ///
    /// The group lists are checked first (Product, Farm, Factory, Item,
    /// Vehicle, Public, Skin), then the four hard-coded special templates.
    pub fn family_of(&self, template: &str) -> Option<TemplateFamily> {
        let has = |list: &[String]| list.iter().any(|entry| entry == template);
        if has(&self.product) {
            Some(TemplateFamily::Product)
        } else if has(&self.farm) {
            Some(TemplateFamily::Farm)
        } else if has(&self.factory) {
            Some(TemplateFamily::Factory)
        } else if has(&self.item) {
            Some(TemplateFamily::Item)
        } else if has(&self.vehicle) {
            Some(TemplateFamily::Vehicle)
        } else if has(&self.public) {
            Some(TemplateFamily::Public)
        } else if has(&self.skin) {
            Some(TemplateFamily::Skin)
        } else {
            match template {
                "ProductionChain" => Some(TemplateFamily::ProductionChain),
                "ConstructionCategory" => Some(TemplateFamily::ConstructionCategory),
                "ItemEffectTargetPool" => Some(TemplateFamily::ItemEffectTargetPool),
                "Farmfield" => Some(TemplateFamily::Farmfield),
                _ => None,
            }
        }
    }
}
