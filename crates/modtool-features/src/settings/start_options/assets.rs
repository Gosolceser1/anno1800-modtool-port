//! The split objects of the game: maintenance, stack size and slots of ships.

use super::*;

/// Read-only access to the split asset files under `EditorFiles\_tAll`.
/// Malformed XML yields `None`/defaults
/// instead of a blocking AutoIt error box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TAllAssets {
    /// Usually `<app>\EditorFiles\_tAll`.
    pub dir: PathBuf,
    /// Mirror `$G_PREFER_MODS` / the `$PREFERMOD` argument.
    pub prefer_mods: bool,
}

impl TAllAssets {
    /// Standard layout under `app_dir`.
    pub fn new(app_dir: &Path) -> Self {
        Self {
            dir: AppPaths::new(app_dir).editor_files_all_dir(),
            prefer_mods: false,
        }
    }

    /// Explicit directory (tests or alternative layouts).
    pub fn from_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            prefer_mods: false,
        }
    }

    /// Set `$G_PREFER_MODS`-style lookup preference.
    pub fn with_prefer_mods(mut self, prefer_mods: bool) -> Self {
        self.prefer_mods = prefer_mods;
        self
    }

    /// `FILENAMEFROMID` (48385).
    pub fn find_asset_file(&self, guid: &str) -> Option<PathBuf> {
        let number = guid.trim().parse::<u64>().map(|number| number.to_string());
        let id = number.as_deref().unwrap_or(guid);
        crate::object_files::find_by_id(&self.dir, id, self.prefer_mods)
    }

    /// Load and parse the asset XML for `guid`; `None` when missing or not
    /// well-formed enough for the tolerant parser.
    pub fn load_asset(&self, guid: &str) -> Option<Document> {
        let path = self.find_asset_file(guid)?;
        let bytes = fs::read(path).ok()?;
        let document = Document::parse_bytes(&bytes).ok()?;
        // MSXML refused malformed asset XML; the tolerant DOM recovers it,
        // so require a clean parse before using lookup values.
        document.is_well_formed().then_some(document)
    }

    /// `_XMLGETVALUEFROMID($GUID, "//ShipMaintenance/Maintenance")` as used
    /// by `UPDATEMAINTENANCE` (65037): first `<Maintenance>` of the first
    /// `<ShipMaintenance>`, parsed as an unsigned decimal.
    pub fn ship_maintenance(&self, ship_guid: &str) -> Option<u32> {
        let document = self.load_asset(ship_guid)?;
        for ship_maintenance in document.descendants_named(document.root(), "ShipMaintenance") {
            if let Some(node) = document.child(ship_maintenance, "Maintenance")
                && let Some(text) = document.text_content(node)
            {
                return text.trim().parse::<u32>().ok();
            }
        }
        None
    }

    /// `_XMLGETVALUEFROMID($GUID, "//Values/Item/MaxStackSize")` as used when
    /// picking cargo items (65204–65209, 65234–65239): the positive max stack
    /// size, or 1 when missing/zero/unparseable.
    pub fn item_max_stack_size(&self, item_guid: &str) -> u32 {
        let Some(document) = self.load_asset(item_guid) else {
            return 1;
        };
        for values in document.descendants_named(document.root(), "Values") {
            for item in document.children_named(values, "Item") {
                if let Some(node) = document.child(item, "MaxStackSize")
                    && let Some(text) = document.text_content(node)
                    && let Ok(value) = text.trim().parse::<u32>()
                {
                    return if value > 0 { value } else { 1 };
                }
            }
        }
        1
    }

    /// `_XMLGETVALUEFROMID($GUID, "//ItemContainer/SlotCount")` as used when
    /// selecting a ship (65261–65267): the number of cargo slots, if present.
    pub fn ship_slot_count(&self, ship_guid: &str) -> Option<u32> {
        let document = self.load_asset(ship_guid)?;
        for container in document.descendants_named(document.root(), "ItemContainer") {
            if let Some(node) = document.child(container, "SlotCount")
                && let Some(text) = document.text_content(node)
                && let Ok(value) = text.trim().parse::<u32>()
            {
                return Some(value);
            }
        }
        None
    }
}
