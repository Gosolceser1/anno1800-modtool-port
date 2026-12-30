//! Taking objects of a mod over into the editors (PICKUPMODS).

use super::*;

/// Layout used by [`pickup_mods`]: `@ScriptDir` plus `$GGTARGET`
/// (`new_mods`) and `$G_MODTOOL_FIRST`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickupLayout {
    /// ModTool root (`EditorFiles`, `modgraphics`).
    pub app_dir: PathBuf,
    /// `$GGTARGET`: default `new_mods` root.
    pub new_mods_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` (`SORTER()` = `"_"`).
    pub modtool_first: bool,
}

impl PickupLayout {
    /// Layout rooted at `app_dir` with `new_mods` below it.
    pub fn new(app_dir: impl Into<PathBuf>) -> Self {
        let app_dir = app_dir.into();
        Self {
            new_mods_dir: app_dir.join("new_mods"),
            app_dir,
            modtool_first: true,
        }
    }

    /// Override `$GGTARGET`.
    pub fn with_new_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.new_mods_dir = dir.into();
        self
    }

    /// Set `$G_MODTOOL_FIRST`.
    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.modtool_first = modtool_first;
        self
    }

    /// `EditorFiles`.
    pub fn editor_files(&self) -> PathBuf {
        self.app_dir.join("EditorFiles")
    }

    /// `modgraphics`.
    pub fn modgraphics(&self) -> PathBuf {
        self.app_dir.join("modgraphics")
    }
}

/// Entry appended to `$ODICTPRODCHAINS` by `PICKUPMODS_INTERNAL`: the first
/// ModOp asset GUID mapped to the production-chain GUID and building GUIDs
/// (`chain;building;building…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionChainEntry {
    /// Asset GUID key (`$RGUID`).
    pub guid: String,
    /// `;`-separated chain + building GUIDs.
    pub value: String,
}

/// One mod asset picked up into `EditorFiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedMod {
    /// Folder name in the scanned mod root.
    pub mod_folder: String,
    /// First ModOp asset GUID (`$RGUID`).
    pub guid: String,
    /// First ModOp asset template (`$VAL`).
    pub template: String,
    /// `GETMODTYPE` content type used for the copy switch.
    pub content_type: String,
    /// Target `EditorFiles` subfolder (`_pProductsMODs`, …); `None` when no
    /// wrapper file was copied (icon-only run or empty display name).
    pub destination_folder: Option<String>,
    /// Wrapper XML files written (`<folder>/…` and `_tAll/…`).
    pub editor_files: Vec<PathBuf>,
    /// `data/modgraphics/icons` was copied into the app `modgraphics` tree.
    pub icons_copied: bool,
    /// `$ICONONLY = 1` run.
    pub icon_only: bool,
}

/// Result of [`pickup_mods`] / [`pickup_mods_internal`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PickupReport {
    /// Mod entries whose `assets.xml` could be read and parsed.
    pub mods_seen: usize,
    /// Mod entries skipped (missing `assets.xml` or folder).
    pub mods_skipped: Vec<String>,
    /// `$ODICTPRODCHAINS` entries appended, in dictionary order.
    pub production_chains: Vec<ProductionChainEntry>,
    /// Successfully picked-up assets.
    pub picked: Vec<PickedMod>,
    /// Informational problems (unreadable XML, unsafe GUID, empty display
    /// name, …) replacing `SHOWINFOMSG`.
    pub warnings: Vec<String>,
}

/// `PICKUPMODSCOPYFILES` / `PICKUPMODSCOPYICONS` destination rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PickupRules {
    folder: &'static str,
    copy_to_t_all: bool,
    copy_icons_on_files: bool,
    copy_icons_on_icon_only: bool,
}

fn pickup_rules(content_type: &str) -> PickupRules {
    let table: [(&str, PickupRules); 8] = [
        (
            "Farm Field",
            PickupRules {
                folder: "_tFarmfieldsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: false,
                copy_icons_on_icon_only: false,
            },
        ),
        (
            "Effect list",
            PickupRules {
                folder: "_lEffects",
                copy_to_t_all: false,
                copy_icons_on_files: false,
                copy_icons_on_icon_only: false,
            },
        ),
        (
            "Public",
            PickupRules {
                folder: "_tPublicMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Vehicle",
            PickupRules {
                folder: "_sShipsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Product",
            PickupRules {
                folder: "_pProductsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Factory",
            PickupRules {
                folder: "_tFactoriesMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Farm",
            PickupRules {
                folder: "_tFarmsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
        (
            "Item",
            PickupRules {
                folder: "_iItemsMODs",
                copy_to_t_all: true,
                copy_icons_on_files: true,
                copy_icons_on_icon_only: true,
            },
        ),
    ];
    table
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(content_type))
        .map(|(_, rules)| *rules)
        .unwrap_or(PickupRules {
            folder: UNKNOWN_MOD_FOLDER,
            copy_to_t_all: true,
            copy_icons_on_files: true,
            copy_icons_on_icon_only: false,
        })
}

/// `//Asset[Template="ProductionChain"]/Values/Standard/GUID` — first match.
fn production_chain_guid(doc: &Document) -> Option<String> {
    for asset in elements_including_root(doc, "Asset") {
        let is_production_chain = doc
            .child(asset, "Template")
            .is_some_and(|template| trimmed_text(doc, template) == "ProductionChain");
        if !is_production_chain {
            continue;
        }
        if let Some(node) = doc.find_path(asset, &["Values", "Standard", "GUID"]) {
            return Some(trimmed_text(doc, node));
        }
    }
    None
}

/// `//ConstructionCategory/BuildingList/Item/Building` — all values in
/// document order.
fn construction_buildings(doc: &Document) -> Vec<String> {
    let mut buildings = Vec::new();
    for category in elements_including_root(doc, "ConstructionCategory") {
        for list in doc.children_named(category, "BuildingList") {
            for item in doc.children_named(list, "Item") {
                for building in doc.children_named(item, "Building") {
                    buildings.push(trimmed_text(doc, building));
                }
            }
        }
    }
    buildings
}

/// `$ODICTPRODCHAINS`, kept in `Temp\\modProdChains.cache` as `GUID->value`
/// lines (44504).
pub fn load_production_chains(temp_dir: &Path) -> Vec<ProductionChainEntry> {
    let bytes = fs::read(temp_dir.join("modProdChains.cache")).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| line.split_once("->"))
        .filter(|(guid, _)| autoit_int(guid) > 0)
        .map(|(guid, value)| ProductionChainEntry {
            guid: guid.trim().to_owned(),
            value: value.trim().to_owned(),
        })
        .collect()
}

/// Add the chains of new mods to the list of [`load_production_chains`].
pub fn remember_production_chains(
    temp_dir: &Path,
    new: &[ProductionChainEntry],
) -> std::io::Result<()> {
    let mut entries = load_production_chains(temp_dir);
    let known = entries.clone();
    for entry in new {
        entries.retain(|old| old.guid != entry.guid);
        entries.push(entry.clone());
    }
    if entries == known {
        return Ok(());
    }
    let text: String = entries
        .iter()
        .map(|entry| format!("{}->{}\r\n", entry.guid, entry.value))
        .collect();
    fs::create_dir_all(temp_dir)?;
    fs::write(temp_dir.join("modProdChains.cache"), text)
}

fn append_production_chain(entries: &mut Vec<ProductionChainEntry>, key: &str, item: &str) {
    if let Some(position) = entries.iter().position(|entry| entry.guid == key) {
        if entries[position]
            .value
            .split(';')
            .any(|token| token == item)
        {
            return;
        }
        let mut entry = entries.remove(position);
        entry.value.push(';');
        entry.value.push_str(item);
        entries.push(entry);
    } else {
        entries.push(ProductionChainEntry {
            guid: key.to_owned(),
            value: item.to_owned(),
        });
    }
}

/// Extract the first `ModOp` into a formatted `<ModOps>` document (replaces
/// the line scanner + `BEAUTIFYXML($APPTEMP & "import_" & $RGUID & ".xml")`
/// at 47836–47856).
fn extract_first_modop_document(doc: &Document) -> Option<Vec<u8>> {
    let modop = first_modop(doc)?;
    let mut wrapper = Document::parse("<ModOps></ModOps>").ok()?;
    let root = wrapper.root_element()?;
    let imported = import_node(&mut wrapper, doc, modop).ok()??;
    wrapper.append_child(root, imported).ok()?;
    Some(beautify_modops(&wrapper.to_string()).ok()?.into_bytes())
}

/// Copy the app-relative `data/modgraphics/icons` folder of a mod into
/// `<app>/modgraphics/data/modgraphics/icons` (`DirCopy(..., 1)`).
fn copy_mod_icons(
    mod_dir: &Path,
    layout: &PickupLayout,
) -> Result<(bool, CopyStats), ModManagerError> {
    let source = mod_dir.join("data").join("modgraphics").join("icons");
    match fs::symlink_metadata(&source) {
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) {
                return Err(ModManagerError::Symlink(source));
            }
            if !metadata.is_dir() {
                return Ok((false, CopyStats::default()));
            }
        }
        Err(error) if is_not_found(&error) => return Ok((false, CopyStats::default())),
        Err(error) => return Err(io_error(&source, error)),
    }
    let destination = layout
        .modgraphics()
        .join("data")
        .join("modgraphics")
        .join("icons");
    let stats = copy_dir_merge(&source, &destination)?;
    Ok((true, stats))
}

fn write_wrapper_file(path: &Path, bytes: &[u8]) -> Result<(), ModManagerError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    fs::write(path, bytes).map_err(|error| io_error(path, error))
}

/// `PICKUPMODS($MODFOLDER, $VERBOSE = 0)` (47788–47791).
///
/// When `SORTER() = "_"` and `mod_folder` does not start with `_`, the folder
/// name gets a leading `_`; then [`pickup_mods_internal`] runs on
/// `layout.new_mods_dir`.
pub fn pickup_mods(
    layout: &PickupLayout,
    texts: &GameTextDictionary,
    mod_folder: &str,
) -> Result<PickupReport, ModManagerError> {
    let mut folder = mod_folder.to_owned();
    if sorter(layout.modtool_first) == "_" && !folder.starts_with('_') {
        folder.insert(0, '_');
    }
    pickup_mods_internal(layout, texts, &layout.new_mods_dir, Some(&folder), false)
}

/// `PICKUPMODS_INTERNAL($MODROOT, $MODFOLDER = "", $VERBOSE = 0, $STATUS = "",
/// $ICONONLY = 0)` (47792–47870) with `PICKUPMODSCOPYFILES` (47672–47748)
/// and `PICKUPMODSCOPYICONS` (47749–47773).
///
/// * `mod_folder` selects one folder; `None` scans every entry of `mod_root`.
/// * Mods without `assets.xml` are skipped.
/// * Reads the first `ModOp`'s `Asset/Values/Standard/GUID` (`$RGUID`) and
///   `Asset/Template` (`$VAL`), the first `ProductionChain` asset GUID and
///   all `ConstructionCategory/BuildingList/Item/Building` values.
/// * Updates the returned `$ODICTPRODCHAINS` entries.
/// * Unless `icon_only`, extracts the first `ModOp` into a `<ModOps>`
///   document, cleans `TEXTFORID($RGUID)` with `CLEANSTRING(..., 0)` and
///   writes `<RGUID> [<name>_MOD].xml` into the type-specific EditorFiles
///   folder and (except `Effect list`) `_tAll`, plus copies the mod's icon
///   folder for the copy-file branches.
/// * With `icon_only = 1` only the icon folder is copied for the
///   `Public`/`Vehicle`/`Product`/`Factory`/`Farm`/`Item` types.
///
/// Reports warnings instead of `SHOWINFOMSG` and does not invoke
/// `WATCHDOG`/`BEAUTIFYXML` processes.
pub fn pickup_mods_internal(
    layout: &PickupLayout,
    texts: &GameTextDictionary,
    mod_root: &Path,
    mod_folder: Option<&str>,
    icon_only: bool,
) -> Result<PickupReport, ModManagerError> {
    let names: Vec<String> = match mod_folder {
        Some(name) => {
            validate_mod_folder_name(name)?;
            vec![name.to_owned()]
        }
        None => list_child_entries(mod_root),
    };
    let mut report = PickupReport::default();

    for name in names {
        if validate_mod_folder_name(&name).is_err() {
            report.mods_skipped.push(name);
            continue;
        }
        let mod_dir = mod_root.join(&name);
        let assets_path = assets_xml_in(&mod_dir);
        if !assets_path.is_file() {
            report.mods_skipped.push(name);
            continue;
        }
        let doc = match read_xml_document(&assets_path)? {
            Some(doc) => doc,
            None => {
                report
                    .warnings
                    .push(format!("xmlopen: {}", assets_path.display()));
                report.mods_skipped.push(name);
                continue;
            }
        };
        report.mods_seen += 1;

        let Some(guid) = first_modop_asset_path(&doc, &["Values", "Standard", "GUID"]) else {
            continue;
        };
        if guid.is_empty() {
            continue;
        }
        let template = first_modop_asset_path(&doc, &["Template"]);

        if let Some(chain) = production_chain_guid(&doc)
            && !chain.is_empty()
        {
            let mut value = chain;
            for building in construction_buildings(&doc) {
                if autoit_int(&building) > 0 {
                    value.push(';');
                    value.push_str(&building);
                }
            }
            append_production_chain(&mut report.production_chains, &guid, &value);
        }

        let Some(template) = template else {
            continue;
        };
        if validate_mod_folder_name(&guid).is_err() {
            report
                .warnings
                .push(format!("unsafe GUID {guid:?} in mod {name}"));
            continue;
        }
        let info = get_mod_type(mod_root, &name, layout.modtool_first)?;
        let content_type = info.content_type;
        let rules = pickup_rules(&content_type);
        let display_name = clean_string(&texts.text_for_id(&guid), CleanStringMode::Other);
        if display_name.is_empty() {
            report
                .warnings
                .push(format!("empty display name for GUID {guid} in mod {name}"));
            continue;
        }

        let mut picked = PickedMod {
            mod_folder: name.clone(),
            guid: guid.clone(),
            template,
            content_type,
            destination_folder: None,
            editor_files: Vec::new(),
            icons_copied: false,
            icon_only,
        };

        if icon_only {
            if rules.copy_icons_on_icon_only {
                let (copied, _) = copy_mod_icons(&mod_dir, layout)?;
                picked.icons_copied = copied;
            }
            report.picked.push(picked);
            continue;
        }

        let Some(import_bytes) = extract_first_modop_document(&doc) else {
            report
                .warnings
                .push(format!("first ModOp missing in mod {name}"));
            continue;
        };
        let file_name = format!("{guid} [{display_name}_MOD].xml");
        if validate_mod_folder_name(&file_name).is_err() {
            report
                .warnings
                .push(format!("unsafe wrapper name {file_name:?} in mod {name}"));
            continue;
        }
        let editor_files = layout.editor_files();
        let mut destinations = vec![editor_files.join(rules.folder).join(&file_name)];
        if rules.copy_to_t_all {
            destinations.push(editor_files.join("_tAll").join(&file_name));
        }
        for destination in &destinations {
            write_wrapper_file(destination, &import_bytes)?;
            picked.editor_files.push(destination.clone());
        }
        picked.destination_folder = Some(rules.folder.to_owned());
        if rules.copy_icons_on_files {
            let (copied, _) = copy_mod_icons(&mod_dir, layout)?;
            picked.icons_copied = copied;
        }
        report.picked.push(picked);
    }

    Ok(report)
}
