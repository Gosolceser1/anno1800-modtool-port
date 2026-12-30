//! Vehicle (ship) editor: UI-side state over the new Rust engine and the
//! backend ported in `modtool_features::editors_objects`.
//!
//! Source mapping (`_research/autoit/AssetEditor.decoded.au3`):
//!
//! * `CREATEVEHICLEGUI` 61510–61808 (generated table in `form_data_vehicle`).
//! * `VEHICLE_EDITOR` 73552–73861 (loop setup, combo items, event cases).
//! * `LOADVEHICLEXML` 58927–58959 + `__LOADVEHICLEXML` 58960–59118 (bind).
//! * `XMLREADEXPEDITION` 61446–61470 (six expedition slots).
//! * `XMLGETCOSTSFARMSFACTORIES` 51196–51256 (costs, maintenance, influence).
//! * `UPDATEAUTOCARGO` 58913–58926 + `RESETGLOBALSETTINGS` 73540–73551.
//! * `SAVEVEHICLE` 59389–59602 (export through `VehicleEditor::save_node` /
//!   `render_new_asset`, ModOps wrapper and anchor `114341`).
//!
//! Data parsing/saving lives in `modtool_features::editors_objects::VehicleEditor`
//! (task-27); this module only holds the GUI-facing lookups (localized labels,
//! combo item lists, projectile cache, free GUIDs, ModOps wrapper).

use std::fs;
use std::path::Path;

use modtool_features::editors_objects::{
    GlobalTradeSettings, ModOpRequest, VEHICLE_ANCHOR_GUID, VEHICLE_TEMPLATES, VehicleEditor,
    mod_icon_filename,
};

use crate::form::{Lang, translate};
use crate::loader::LoadedCatalog;
use crate::product::{
    TriggerState, expedition_label, find_text_element, free_guid, load_trigger_state,
    parse_list_file_name,
};
use crate::texts::GameTexts;

/// Default ship opened by the Vehicle editor (`100438`, Schooner (Trade)).
pub const DEFAULT_VEHICLE_GUID: &str = "100438";

/// `$G_BASEGUIDLOWEST` (38958).
pub const MOD_GUID_BASE: u64 = 1_400_000_000;

/// `$MYARDCONTEXT` owner default (`SHIPYARDSELECT` 73595).
pub const DEFAULT_SHIPYARD_GUID: &str = "1010520";

/// `$LISTSHIPYARDS` built-ins (LISTSHIPYARDMODS 73507–73511).
pub const BUILTIN_SHIPYARDS: [&str; 5] = ["1010520", "1010521", "101277", "635", "112689"];

/// Whether the GUID is a mod-range GUID (`UPDATEGUIDLABEL` 50552–50558).
pub fn is_mod_guid(guid: &str) -> bool {
    guid.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE)
}

/// The template is one of `$__TEMPLATES_VEHICLES` (38233).
pub fn template_supported(template: &str) -> bool {
    VEHICLE_TEMPLATES.contains(&template)
}

/// `$CPATHPLANNERLAYER` items (VEHICLE_EDITOR 73580–73581):
/// `"Air"`, `"Water"` passed through `GUI_TRANSLATE`.
pub fn path_planner_items(lang: Lang) -> Vec<String> {
    vec![translate(lang, "Air"), translate(lang, "Water")]
}

/// `$CMESHPLACEMENT` items (VEHICLE_EDITOR 73582–73585).
pub fn mesh_placement_items(lang: Lang) -> Vec<String> {
    vec![
        "---".to_owned(),
        translate(lang, "OnWaterSlope"),
        translate(lang, "OnWater"),
        translate(lang, "OnTerrain"),
    ]
}

/// The XML value written for `$CMESHPLACEMENT` index (73582–73585). Index 0
/// (`"---"`) clears the value like SAVEVEHICLE 59504–59508.
pub fn mesh_placement_value(index: usize) -> Option<&'static str> {
    match index {
        1 => Some("OnWaterSlope"),
        2 => Some("OnWater"),
        3 => Some("OnTerrain"),
        _ => None,
    }
}

/// Index of a `MeshPlacement` XML value in `$CMESHPLACEMENT` (None when the
/// asset has no placement / an unknown value).
pub fn mesh_placement_index(value: Option<&str>) -> Option<usize> {
    match value {
        Some("OnWaterSlope") => Some(1),
        Some("OnWater") => Some(2),
        Some("OnTerrain") => Some(3),
        _ => None,
    }
}

/// `$CPATHPLANNERLAYER` XML values (`SETVEHICLEWALKING` 59829–59833).
pub fn path_planner_value(index: usize) -> &'static str {
    match index {
        1 => "Water",
        _ => "Air",
    }
}

/// Index of a `PathPlannerLayer` XML value.
pub fn path_planner_index(value: Option<&str>) -> Option<usize> {
    match value {
        Some("Air") => Some(0),
        Some("Water") => Some(1),
        _ => None,
    }
}

/// One `EditorFiles/Projectile/<GUID> [<Name>].xml` entry for the
/// `$CPROJECTILE` ComboBoxEx (VEHICLE_EDITOR 73566–73579).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectileEntry {
    pub guid: String,
    pub display: String,
}

/// ComboBoxEx item list: `"---"` first (not present here), then the cached
/// projectile XML files sorted by display name (`_ARRAYSORT` 73575). The item
/// parameter (`Int($GUID)`) is the `guid` field.
pub fn projectile_entries(editor_files: Option<&Path>, lang: Lang) -> Vec<ProjectileEntry> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let dir = editor_files.join("Projectile");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some((guid, display)) = parse_list_file_name(name) else {
            continue;
        };
        out.push(ProjectileEntry {
            guid,
            display: translate(lang, &display),
        });
    }
    out.sort_by(|a, b| {
        a.display
            .to_lowercase()
            .cmp(&b.display.to_lowercase())
            .then_with(|| a.guid.cmp(&b.guid))
    });
    out
}

/// `GETMODELID` 47529–47547: find `<GUID> [name].xml` under
/// `EditorFiles/_tAll` whose XML contains `<Filename>{filename}</Filename>`.
/// Returns the model asset GUID when the cache exists.
pub fn resolve_model_guid(editor_files: Option<&Path>, filename: &str) -> Option<String> {
    let editor_files = editor_files?;
    let dir = editor_files.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let needle = format!("<Filename>{filename}</Filename>");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
            continue;
        }
        let Some(name) = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
        else {
            continue;
        };
        let Ok(contents) = fs::read_to_string(&path) else {
            continue;
        };
        if contents.contains(&needle) {
            return parse_list_file_name(&name).map(|(guid, _)| guid);
        }
    }
    None
}

/// `OUTPUTMODEL`/`XGETMODELSTRING` 54613–54667: the first
/// `Object/Variations/Item/Filename` in an `EditorFiles/_tAll/<GUID> [*` cache
/// file for a selected model GUID.
pub fn model_filename_for_guid(editor_files: Option<&Path>, model_guid: &str) -> Option<String> {
    let editor_files = editor_files?;
    let dir = editor_files.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let prefix = format!("{model_guid} [");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) || !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let mut inside_object = false;
        for line in contents.lines() {
            let trimmed = line.trim();
            if trimmed.contains("<Object>") {
                inside_object = true;
                continue;
            }
            if inside_object {
                if trimmed.contains("</Object>") {
                    break;
                }
                if let Some(start) = trimmed.find("<Filename>") {
                    let rest = &trimmed[start + "<Filename>".len()..];
                    if let Some(end) = rest.find("</Filename>") {
                        return Some(rest[..end].to_owned());
                    }
                }
            }
        }
    }
    None
}

/// `TEXTFORID` plus fallback to `Standard/Name`, the catalog record and then
/// the GUID itself (the original returns the GUID when no dictionary entry
/// exists; the XML `Name` keeps the header readable in that case).
pub fn display_name(
    guid: &str,
    xml_name: Option<&str>,
    record_name: &str,
    texts: &GameTexts,
) -> String {
    let localized = texts.text_for_id(guid);
    if !localized.trim().is_empty() && localized != guid {
        return localized;
    }
    if let Some(name) = xml_name.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    if !record_name.trim().is_empty() {
        return record_name.to_owned();
    }
    guid.to_owned()
}

/// `SAVEVEHICLE` ModOps wrapper (59389–59602 + `SAVETRIGGER...` companions).
///
/// * original GUID: `<ModOp GUID='{guid}' Type="Replace" Path="/">` (59412–59413)
/// * mod-range GUID: `<ModOp GUID='114341' Type="addNextSibling">` (59414–59415)
/// * followed by the asset XML and the companion ModOps returned by the
///   backend (`ShipyardState::reposition_modops`, `580` etc.).
pub fn modops_wrapper(guid: &str, asset_xml: &str, companion: &[ModOpRequest]) -> String {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\"?>\n");
    output.push_str("<!-- Author: Pogobuckel -->\n");
    output.push_str("<ModOps>\n");
    if is_mod_guid(guid) {
        output.push_str(&format!(
            "<ModOp GUID='{VEHICLE_ANCHOR_GUID}' Type=\"addNextSibling\">\n"
        ));
    } else {
        output.push_str(&format!(
            "<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\">\n"
        ));
    }
    output.push_str(asset_xml);
    output.push('\n');
    output.push_str("</ModOp>\n");
    for request in companion {
        output.push_str(&request.to_xml());
        output.push('\n');
    }
    output.push_str("</ModOps>\n");
    output
}

/// Avatar icon file for an icon button (`ICONFORID`/`GUICTRLSETPNG` 49200):
/// `modgraphics/icons/icon_<clean name>.png`. Returns the relative path under
/// the `modgraphics` folder when the icon file is shipped.
pub fn icon_for_guid(modtool_dir: Option<&Path>, texts: &GameTexts, guid: &str) -> Option<String> {
    let modtool_dir = modtool_dir?;
    let name = texts.text_for_id(guid);
    if name.trim().is_empty() || name == guid {
        return None;
    }
    let dirty = format!("icon_{}.png", name.trim().to_lowercase());
    let cleaned: String = dirty
        .chars()
        .map(|c| {
            if c.is_control()
                || c == ' '
                || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let candidate = modtool_dir.join("modgraphics").join("icons").join(&cleaned);
    if candidate.is_file() {
        Some(format!("icons/{cleaned}"))
    } else {
        let _ = mod_icon_filename(&name);
        None
    }
}

/// Complete GUI state of one bound Vehicle editor session.
#[derive(Debug, Clone)]
pub struct VehicleState {
    /// Backend model + frozen baseline (task-27 `VehicleEditor`).
    pub editor: VehicleEditor,
    /// Catalog record index of the loaded asset (`None` for a clone).
    pub record_index: Option<usize>,
    /// Localized display name shown in `$INAME` (also synced to
    /// `editor.model.standard.name` when edited).
    pub name: String,
    /// Localized description shown in `$IDESC`.
    pub description: String,
    /// `$IGUID_D` text GUID (freshly allocated when the asset has none).
    pub description_guid: String,
    /// Original `TEXTFORID($IGUID_D)` at load time, used to detect description
    /// edits that need a new text GUID on save (SAVEVEHICLE 59404–59408).
    pub baseline_description: String,
    /// `$IMODELGUID` (resolved through `_tAll`, empty when the cache is absent).
    pub model_guid: String,
    /// `$BTMODEL` label (`TEXTFORID(model_guid)`).
    pub model_label: String,
    /// `$BTFIXEDCARGO` label (`TEXTFORID(fixed cargo GUID)` or `All`).
    pub fixed_cargo_label: String,
    /// Currently selected projectile GUID (`None` = `"---"`).
    pub projectile_guid: Option<String>,
    /// Trigger panel state from the trigger cache (`FINDTRIGGERS`).
    pub trigger: TriggerState,
    /// Global trade settings (`RESETGLOBALSETTINGS` 73540–73551); UI-global,
    /// not part of the ship asset.
    pub trade: GlobalTradeSettings,
    /// Whether the object is a clone/new object (`$IGUID` mod range).
    pub cloned: bool,
}

impl VehicleState {
    /// `ZEROVEHICLE` + editor defaults for a fresh ship before any asset is
    /// loaded (`--no-load` path).
    pub fn empty(loaded: Option<&LoadedCatalog>) -> Self {
        let description_guid = loaded.map(free_guid).unwrap_or_default();
        Self {
            editor: VehicleEditor::new("", ""),
            record_index: None,
            name: String::new(),
            description: String::new(),
            description_guid,
            baseline_description: String::new(),
            model_guid: String::new(),
            model_label: String::new(),
            fixed_cargo_label: String::new(),
            projectile_guid: None,
            trigger: TriggerState::default(),
            trade: GlobalTradeSettings::defaults(),
            cloned: false,
        }
    }

    /// Bind one catalog record with the `__LOADVEHICLEXML` field mapping.
    pub fn load(
        loaded: &LoadedCatalog,
        record_index: usize,
        editor_files: Option<&Path>,
        texts: &GameTexts,
        lang: Lang,
    ) -> Result<Self, String> {
        let record = loaded
            .catalog
            .assets
            .get(record_index)
            .ok_or_else(|| format!("asset #{record_index} is outside the catalog"))?;
        let node = loaded
            .index
            .node_for_record(record_index, record)
            .ok_or_else(|| format!("no <Asset> node found for record #{record_index}"))?;
        let editor = VehicleEditor::load_node_with_model_lookup(&loaded.document, node, |f| {
            resolve_model_guid(editor_files, f)
        })
        .map_err(|error| error.to_string())?;
        let guid = editor.model.guid.clone();
        let name = display_name(
            &guid,
            editor.model.standard.name.as_deref(),
            &record.name,
            texts,
        );
        let xml_description_guid = editor
            .model
            .standard
            .info_description
            .clone()
            .unwrap_or_default();
        let (description_guid, description) = if xml_description_guid.is_empty() {
            // __LOADVEHICLEXML 58986–58991: GETFREEGUID + ADDTEXT($VAL, "").
            (free_guid(loaded), String::new())
        } else {
            let mut desc = texts.text_for_id(&xml_description_guid);
            if desc == xml_description_guid {
                desc = find_text_element(loaded, &xml_description_guid)
                    .and_then(|node| loaded.document.text_content(node).map(|t| t.into_owned()))
                    .unwrap_or_default();
            }
            (xml_description_guid, desc)
        };
        let model_guid = editor.model.model_guid.clone().unwrap_or_default();
        let model_label = if model_guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&model_guid)
        };
        let fixed_guid = editor.model.fixed_slot_content.clone().unwrap_or_default();
        let fixed_cargo_label = if fixed_guid.is_empty() {
            translate(lang, "All")
        } else {
            texts.text_for_id(&fixed_guid)
        };
        let trigger = load_trigger_state(editor_files, &guid, texts);
        let projectile_guid = editor.model.projectile_asset.clone();
        Ok(Self {
            editor,
            record_index: Some(record_index),
            name,
            baseline_description: description.clone(),
            description,
            description_guid,
            model_guid,
            model_label,
            fixed_cargo_label,
            projectile_guid,
            trigger,
            trade: GlobalTradeSettings::defaults(),
            cloned: false,
        })
    }

    /// The GUID currently shown in `$IGUID` (`VehicleModel::guid`).
    pub fn guid(&self) -> &str {
        &self.editor.model.guid
    }

    /// `XMLREADEXPEDITION` / `apply_expedition` presentation: the six
    /// `(button label, amount, attribute guid)` rows.
    pub fn expedition_rows(
        &self,
        editor_files: Option<&Path>,
        texts: &GameTexts,
    ) -> [(String, String, String); 6] {
        let slots = self.editor.model.expedition.six_slots();
        std::array::from_fn(
            |index| match slots.get(index).and_then(|slot| slot.as_ref()) {
                Some(entry) => {
                    let attribute = entry.attribute.clone().unwrap_or_default();
                    let label = expedition_label(editor_files, &attribute, texts);
                    (label, entry.amount.clone().unwrap_or_default(), attribute)
                }
                None => (String::new(), String::new(), String::new()),
            },
        )
    }

    /// `UPDATEAUTOCARGO` 58913–58926: when auto cargo is on, copy the global
    /// transfer amount (oil when a fixed cargo GUID is set) into the ship's
    /// `ItemContainer/StackLimit`.
    pub fn apply_auto_cargo(&mut self, enabled: bool) -> bool {
        let update = self.editor.update_auto_cargo(enabled, &self.trade);
        update.adjusted
    }

    /// Rebuild the expedition attribute list from the six GUI slots
    /// (`SAVEVEHICLE` 59529–59550: only rows whose amount is a non-zero Int()
    /// are written, in slot order). Attributes beyond six (not editable in the
    /// GUI) are preserved at the end so data is never silently dropped.
    pub fn set_expedition_from_form(&mut self, rows: [(String, String, String); 6]) {
        let extras: Vec<_> = self
            .editor
            .model
            .expedition
            .attributes
            .iter()
            .skip(6)
            .cloned()
            .collect();
        let mut attributes = Vec::new();
        for (_label, amount, attribute) in rows {
            if modtool_features::editors_objects::autoit_int(&amount) == 0 {
                continue;
            }
            attributes.push(modtool_features::editors_objects::ExpeditionAttribute {
                attribute: if attribute.trim().is_empty() {
                    None
                } else {
                    Some(attribute.trim().to_owned())
                },
                amount: Some(amount.trim().to_owned()),
            });
        }
        attributes.extend(extras);
        self.editor.model.expedition.attributes = attributes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_guid_and_mesh_mapping() {
        assert!(!is_mod_guid("100438"));
        assert!(is_mod_guid("1400000000"));
        assert_eq!(mesh_placement_value(0), None);
        assert_eq!(mesh_placement_value(1), Some("OnWaterSlope"));
        assert_eq!(mesh_placement_value(3), Some("OnTerrain"));
        assert_eq!(mesh_placement_index(Some("OnWater")), Some(2));
        assert_eq!(mesh_placement_index(None), None);
        assert_eq!(path_planner_value(1), "Water");
        assert_eq!(path_planner_index(Some("Air")), Some(0));
        assert_eq!(path_planner_index(None), None);
    }

    #[test]
    fn modops_wrapper_uses_replace_and_anchor_114341() {
        let original = modops_wrapper("100438", "<Asset/>", &[]);
        assert!(original.contains("<ModOp GUID='100438' Type=\"Replace\" Path=\"/\">"));
        assert!(original.ends_with("</ModOps>\n"));
        let cloned = modops_wrapper("1400000000", "<Asset/>", &[]);
        assert!(cloned.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"));
        assert!(!cloned.contains("Path="));
    }

    #[test]
    fn projectile_cache_reads_shipped_distribution() {
        let resources = crate::resources::Resources::discover(None, None, None, None, None);
        let Some(editor_files) = resources.editor_files.as_deref() else {
            return;
        };
        let entries = projectile_entries(Some(editor_files), Lang::English);
        assert_eq!(
            entries.len(),
            16,
            "shipped EditorFiles/Projectile has 16 XML files"
        );
        assert!(entries.iter().any(|entry| entry.guid == "100501"));
        assert!(entries.iter().all(|entry| !entry.display.is_empty()));
        let mut sorted = entries.clone();
        sorted.sort_by_key(|entry| entry.display.to_lowercase());
        assert_eq!(entries, sorted);
    }
}
