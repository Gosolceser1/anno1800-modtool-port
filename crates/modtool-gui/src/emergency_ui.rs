//! Emergency trigger (`CREATEEMERGENCYGUI`, 64325, form F41): writes a mod into
//! the game that unlocks the listed objects as soon as a savegame is loaded.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::editors::autoit_int;
use modtool_features::export::find_t_all_wrapper;
use modtool_features::modmanager::load_production_chains;
use modtool_features::settings::Settings;
use windows_sys::Win32::Foundation::HWND;

use crate::app::{APP_TITLE, template_for_guid};
use crate::form::{COL_GREEN, Lang, translate};
use crate::html_ui::{HtmlPanel, close_info_box, dispatch_info_box, show_info_box};
use crate::loader::LoadedCatalog;
use crate::messages::Messages;
use crate::native::{NativeForm, UiEvent, message_box};
use crate::quickload::{QuickRequest, quick_load};
use crate::resources::Resources;
use crate::texts::GameTexts;
use crate::tool_dialog::{ToolDialog, create_form, run};

const LIST: &str = "$LASSETLIST";
const INPUT: &str = "$IASSETMANUAL";
const TEMPLATE: &str = "zzzTrigger";
const ASSETS: &str = "data/config/export/main/asset/assets.xml";

const OBJECTS: &str =
    "_pProductsAll;_tFarmsAll;_tFactoriesAll;_iItemsAll;_sShipsAll;_tPublicAll";
const MOD_OBJECTS: &str =
    "_pProductsMODS;_tFarmsMODS;_tFactoriesMODS;_iItemsMODS;_sShipsMODS;_tPublicMODS";
const GROUPS: &str = "_lMenuAll;_lMenuConsumable;_lMenuGoods;_lMenuResidents;_lMenuTown;_lProdChainAll;_lProdChainMODs";

pub struct EmergencyDialog<'a> {
    pub form: NativeForm,
    pub messages: Messages,
    /// `mods` folder of the game.
    mods: Option<PathBuf>,
    resources: Resources,
    lang: Lang,
    texts: &'a GameTexts,
    loaded: Option<&'a LoadedCatalog>,
    help: Option<HtmlPanel>,
}

impl<'a> EmergencyDialog<'a> {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        mods: Option<PathBuf>,
        texts: &'a GameTexts,
        loaded: Option<&'a LoadedCatalog>,
        silent: bool,
    ) -> Result<Self, String> {
        let form = create_form("F41", parent, lang, resources)?;
        form.set_topmost(true);
        Ok(Self {
            form,
            messages: Messages::new(resources, lang, silent),
            mods,
            resources: resources.clone(),
            lang,
            texts,
            loaded,
            help: None,
        })
    }

    fn add_row(&self, guid: &str, kind: &str) {
        if !self.guids().iter().any(|known| known == guid) {
            let name = self.texts.text_for_id(guid);
            self.form
                .listview_add_row(LIST, &[name, guid.to_owned(), kind.to_owned()]);
        }
    }

    fn guids(&self) -> Vec<String> {
        (0..self.form.listview_count(LIST))
            .map(|row| self.form.listview_cell(LIST, row, 1))
            .collect()
    }

    fn template(&self, guid: &str) -> Option<String> {
        template_for_guid(self.loaded, self.resources.editor_files.as_deref(), guid)
    }

    /// Values of all elements `parent//name` in the XML of an object.
    fn values(&self, guid: &str, parent: &str, name: &str) -> Vec<String> {
        if let Some(loaded) = self.loaded
            && let Some(record) = loaded.find_object(guid)
            && let Some(asset) = loaded.catalog.assets.get(record)
            && let Some(node) = loaded.index.node_for_record(record, asset)
        {
            return values_below(&loaded.document, node, parent, name);
        }
        self.resources
            .editor_files
            .as_ref()
            .and_then(|folder| find_t_all_wrapper(&folder.join("_tAll"), guid, false).ok()?)
            .and_then(|file| Document::parse_bytes(&fs::read(file).ok()?).ok())
            .map(|document| values_below(&document, document.root(), parent, name))
            .unwrap_or_default()
    }

    /// `ASSETSTOLISTVIEW` (64254): the objects, and for a mod also its
    /// production chain with the buildings of its menu.
    pub fn add_objects(&self, guids: &[String]) {
        let temp = crate::paths::home(&self.resources).join("Temp");
        let chains = load_production_chains(&temp);
        for guid in guids {
            self.add_row(guid, &self.template(guid).unwrap_or_default());
            for chain in chains.iter().filter(|chain| chain.guid == *guid) {
                for building in chain.value.split(';') {
                    self.add_row(building, "ProdChain");
                }
            }
        }
    }

    /// `YARDASSETSTOLISTVIEW` (64306): what the shipyards among `guids` build.
    pub fn add_ships(&self, guids: &[String]) {
        for guid in guids {
            for ship in self.values(guid, "AssemblyOptions", "Vehicle") {
                self.add_row(&ship, &self.template(&ship).unwrap_or_default());
            }
        }
    }

    /// `MENUASSETSTOLISTVIEW` (64282): the buildings of menus and chains.
    pub fn add_groups(&self, guids: &[String]) {
        for guid in guids {
            for building in self.values(guid, "Values", "Building") {
                if let Some(template) = self.template(&building) {
                    self.add_row(&building, &template);
                }
            }
        }
    }

    fn pick(&self, filter: &str, tag: i32, multi: i32) -> Vec<String> {
        let request = QuickRequest {
            multi,
            ..QuickRequest::new(filter, tag)
        };
        let owner = self.form.hwnd;
        quick_load(owner, self.lang, &self.resources, self.loaded, self.texts, &request)
    }

    fn create_trigger(&mut self) {
        let hwnd = self.form.hwnd;
        let guids = self.guids();
        if guids.is_empty() {
            self.messages.info(hwnd, "List is empty!", 800, COL_GREEN);
            return;
        }
        let Some(mods) = &self.mods else {
            let text = "Mod folder not found. Make sure modLoader is installed.";
            self.messages.error(hwnd, text);
            return;
        };
        let first = Settings::load(&crate::paths::home(&self.resources))
            .map_or(true, |load| load.settings.modtool_first);
        let template = self.resources.res_dir.clone().unwrap_or_default();
        let target = mods.join(if first { "_zzzTrigger" } else { TEMPLATE });
        match write_trigger_mod(&template.join(TEMPLATE), &target, &guids) {
            Ok(()) => {
                let text = format!(
                    "{}\r\n\r\n{}",
                    translate(self.lang, "Trigger created and activated."),
                    translate(
                        self.lang,
                        "Now run Anno 1800, load your savegame and the objects should be unlocked."
                    )
                );
                self.messages.info(hwnd, &text, 0, COL_GREEN);
            }
            Err(error) => self.messages.error(hwnd, &error),
        }
    }

    /// Returns `true` once the window is finished.
    fn click(&mut self, var: &str) -> bool {
        match var {
            "$BTCREATEEMERGENCYTRIGGER" => self.create_trigger(),
            "$BTADDMANUAL" => {
                let guid = autoit_int(&self.form.text(INPUT));
                if guid > 0 {
                    let guid = guid.to_string();
                    self.add_row(&guid, &self.template(&guid).unwrap_or_default());
                } else {
                    self.form.set_text(INPUT, "");
                }
            }
            "$BTADDASSET" => self.add_objects(&self.pick(OBJECTS, 1, 1)),
            "$BTADDMOD" => {
                let guids = self.pick(MOD_OBJECTS, 1, 1);
                self.add_objects(&guids);
                self.add_ships(&guids);
            }
            "$BTADDGROUP" => self.add_groups(&self.pick(GROUPS, 4, 0)),
            "$BTCLEARASSET" => self.form.listview_clear(LIST),
            "$BTDELETEASSET" => {
                self.form.listview_delete_selected(LIST);
            }
            "$BTHELPEMERGENCY" => {
                let (lang, hwnd) = (self.lang, self.form.hwnd);
                let anchor = "#emergency_trigger";
                if let Err(error) =
                    show_info_box(&mut self.help, &self.resources, lang, anchor, hwnd)
                {
                    self.messages.error(hwnd, &error);
                }
            }
            "$BTCLOSEMODMAN" => {
                close_info_box(&mut self.help);
                return true;
            }
            _ => {}
        }
        false
    }
}

impl ToolDialog for EmergencyDialog<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if dispatch_info_box(&mut self.help, event) || event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => self.click("$BTCLOSEMODMAN"),
            UiEvent::Command { id, code: 0, .. } => self
                .form
                .var_by_control_id(id)
                .is_some_and(|var| self.click(var)),
            _ => false,
        }
    }
}

fn values_below(document: &Document, node: NodeId, parent: &str, name: &str) -> Vec<String> {
    document
        .descendants_named(node, parent)
        .flat_map(|parent| document.descendants_named(parent, name))
        .filter_map(|node| document.text_content(node))
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

/// Copy the shipped trigger mod to `target` and let it unlock `guids`
/// (64385–64398).
pub fn write_trigger_mod(template: &Path, target: &Path, guids: &[String]) -> Result<(), String> {
    const END: &str = "</UnlockAssets>";
    let file = target.join(ASSETS);
    crate::paths::copy_tree(template, target)
        .map_err(|error| format!("cannot write {}: {error}", target.display()))?;
    let xml = fs::read_to_string(&file)
        .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
    if !xml.contains(END) {
        return Err(format!("{} has no UnlockAssets.", file.display()));
    }
    let items: String = guids
        .iter()
        .map(|guid| format!("<Item><Asset>{guid}</Asset></Item>\r\n"))
        .collect();
    fs::write(&file, xml.replace(END, &(items + END)))
        .map_err(|error| format!("cannot write {}: {error}", file.display()))
}

/// Run the window above `parent`.
pub fn emergency_trigger(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    loaded: Option<&LoadedCatalog>,
) {
    let mods = crate::paths::install_dir(resources);
    match EmergencyDialog::open(parent, lang, resources, mods, texts, loaded, false) {
        Ok(dialog) => drop(run(dialog, parent, resources)),
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
        }
    }
}
