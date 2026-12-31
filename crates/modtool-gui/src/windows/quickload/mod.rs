//! `QUICKLOAD` (46485): the window where the user picks objects by name.
//!
//! - `lists`: folders, rows and the search
//! - `controls`: the control table
//! - `window`: the window and what its controls do
//! - `preview`: the item preview to the left of the list
//!
//! Which folders, search mode etc. were used last is kept until the program
//! ends, like the globals of the original.

mod controls;
mod lists;
mod preview;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::HWND;

pub(crate) use lists::contains;
pub use lists::{find_assets, write_results};

use crate::editors::object_icon::IconContext;
use crate::program::resources::Resources;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_BLUE, Lang, translate};
use crate::ui::messages::Messages;
use crate::windows::search::{FilterXmlResult, find_by_xml};
use window::{Outcome, QuickLoad};

/// `$__TEMPLATES_*` (38229-38234): the templates of the six editors. The
/// original has "Docklands" for "DocklandMain" and leaves out the last ones of
/// Farm and Public, though its own lists offer them.
pub(crate) const EDITOR_TEMPLATES: [&[&str]; 6] = [
    &["Product", "Product_Ammunition"],
    &[
        "FarmBuilding",
        "FreeAreaBuilding",
        "HeavyFreeAreaBuilding",
        "FreeAreaRecipeBuilding",
        "FarmBuilding_Arctic",
        "HeavyFreeAreaBuilding_Arctic",
        "FreeAreaBuilding_Arctic",
        "FarmBuilding_Electrifiable",
        "FreeAreaBuilding_BuildPermit",
        "FarmBuilding_BuildPermit",
    ],
    &[
        "FactoryBuilding7",
        "FactoryBuilding7_Arctic",
        "HeavyFactoryBuilding",
        "SlotFactoryBuilding7",
        "SlotFactoryBuilding7_Arctic",
        "FactoryBuilding7_BuildPermit",
        "PostBoxBuildingWithDepot",
    ],
    &[
        "GuildhouseItem",
        "HarborOfficeItem",
        "ShipSpecialist",
        "TownhallItem",
        "VehicleItem",
        "CultureItem",
        "QuestItem",
        "ItemSpecialAction",
        "CultureBuff",
        "GuildhouseBuff",
        "VehicleBuff",
        "TownhallBuff",
        "HarbourOfficeBuff",
    ],
    &[
        "AirShip",
        "WarAirShip",
        "DivingBellShip",
        "TradeShip",
        "TradeShipPermit",
        "WarShip",
        "EventTradeShip",
    ],
    &[
        "PowerplantBuilding",
        "PublicServiceBuilding",
        "PublicServiceBuildingWithBus",
        "CityInstitutionBuilding",
        "CityInstitutionBuilding_Africa",
        "CityInstitutionBuildingAdvanced",
        "CultureBuilding",
        "HarborDepot",
        "HarborWarehouseStrategic",
        "HarborLandingStage7",
        "HarborLandingStage7_BuildPermit",
        "DocklandStorageModule",
        "HarborWarehouse7",
        "Warehouse",
        "HarborOffice",
        "Guildhouse",
        "Heater_Arctic",
        "Market",
        "Shipyard",
        "Monument_with_Shipyard",
        "ResearchCenter",
        "DocklandMain",
        "WorkforceConnector",
        "IrrigationPropagationSource",
        "DocklandPierModule",
        "CultureBuildingColony",
        "CityInstitutionBuildingHeated",
        "PublicServiceBuildingWithMusicInfluencer",
    ],
];

/// `EDITORFROMTEMPLATE` (47306): number of the editor, from 1.
pub(crate) fn editor_of_template(template: &str) -> Option<i32> {
    let editor = EDITOR_TEMPLATES
        .iter()
        .position(|names| names.iter().any(|name| name.eq_ignore_ascii_case(template)))?;
    Some(editor as i32 + 1)
}

/// `QLGETFILEFILTER` (45828)
const EDITOR_FILTERS: [&str; 6] = [
    "#_pProducts",
    "#_tFarms",
    "#_tFactories",
    "#_iItems",
    "#_sShips",
    "#_tPublic",
];

/// What the window remembers.
#[derive(Debug, Clone)]
pub struct Memory {
    /// `$DEFCATELEMARR` (38307): folder button per editor.
    category_tags: [i32; 6],
    /// `$ODICTLASTSELECT`: folder button per filter.
    last_tags: HashMap<String, i32>,
    /// `$Q_TAG`
    tag: Option<i32>,
    /// `$G_PREFER_MODS` (38301): the user looked at a folder of mods last, so
    /// objects are read from their mod.
    pub prefer_mods: bool,
    /// `$G_LASTQUICK`: name of the last chosen object.
    last_name: String,
    /// `$G_QUICK_SEARCH_MODE` (39698)
    global_search: bool,
    /// `$G_HIDE_UNSUPPORTED` once the user has changed it.
    hide_unsupported: Option<bool>,
    /// `$APPMODE`: the editor that is open, 1 to 6.
    appmode: i32,
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::new(Memory {
        category_tags: [3, 1, 1, 5, 3, 7],
        last_tags: HashMap::new(),
        tag: None,
        prefer_mods: false,
        last_name: String::new(),
        global_search: true,
        hide_unsupported: None,
        appmode: 1,
    });
}

pub fn memory() -> Memory {
    MEMORY.with_borrow(Memory::clone)
}

fn remember<T>(change: impl FnOnce(&mut Memory) -> T) -> T {
    MEMORY.with_borrow_mut(change)
}

/// `$APPMODE`: an editor was opened. "Import" of the XML search inside any
/// picker offers the lists of this editor (49389).
pub(crate) fn set_appmode(appmode: i32) {
    remember(|memory| memory.appmode = appmode);
}

/// `IMPORTOBJECT` (49386) from the XML search of a picker.
fn import_of_the_open_editor() -> QuickRequest<'static> {
    QuickRequest::import(memory().appmode)
}

/// `$G_PREFER_MODS = 1` (58477): a double click in the history opens the mod.
pub(crate) fn prefer_mods() {
    remember(|memory| memory.prefer_mods = true);
}

fn settings(resources: &Resources) -> modtool_features::settings::Settings {
    modtool_features::settings::Settings::load(&crate::program::paths::home(resources))
        .map(|load| load.settings)
        .unwrap_or_default()
}

/// `$G_HIDE_UNSUPPORTED`: the INI value, or what the count button was set to
/// since the start.
pub(crate) fn hide_unsupported(resources: &Resources) -> bool {
    memory()
        .hide_unsupported
        .unwrap_or_else(|| settings(resources).hide_unsupported)
}

/// The arguments of `QUICKLOAD`.
#[derive(Debug, Clone, Copy)]
pub struct QuickRequest<'a> {
    /// Folders below `EditorFiles`, e.g. `"#_pProducts"`; `"*"` shows a button
    /// per editor and starts with `appmode`.
    pub filter: &'a str,
    /// Folder button chosen at the start (0 = all). A negative number ignores
    /// the button remembered from the last time.
    pub tag: i32,
    pub multi: bool,
    /// Editor of the caller (1-6).
    pub appmode: i32,
    pub show_icon: bool,
    /// `$G_GLOBAL_SEARCH`: the search also finds objects no editor can open.
    pub all_assets: bool,
    /// Also list objects marked as unsupported (73435).
    pub show_unsupported: bool,
}

impl<'a> QuickRequest<'a> {
    pub fn new(filter: &'a str, tag: i32) -> Self {
        Self {
            filter,
            tag,
            multi: false,
            appmode: 1,
            show_icon: true,
            all_assets: false,
            show_unsupported: false,
        }
    }

    pub fn multi(mut self) -> Self {
        self.multi = true;
        self
    }

    /// `IMPORTOBJECT` (49386): any object of the six editors.
    pub fn import(appmode: i32) -> Self {
        Self {
            appmode,
            ..Self::new("*", 2)
        }
    }

    /// `GETMODEL` (72576)
    pub fn models() -> Self {
        Self {
            all_assets: true,
            ..Self::new("#_lModels", 1).multi()
        }
    }
}

/// `$APPSOURCE`. Lists written while the program runs are in the home folder.
pub(crate) fn editor_files(resources: &Resources, filter: &str) -> PathBuf {
    let name = filter.trim_start_matches('#');
    let written = ["_g", "_tChoose", "_lTemp"]
        .iter()
        .any(|start| name.starts_with(start));
    let shipped = resources.editor_files.clone().filter(|_| !written);
    shipped.unwrap_or_else(|| crate::program::paths::home(resources).join("EditorFiles"))
}

/// Show the window and return the GUIDs of the chosen objects, none when
/// cancelled.
pub fn quick_load(
    parent: HWND,
    icons: &IconContext<'_>,
    request: &QuickRequest<'_>,
) -> Vec<String> {
    let blocked = ModalDesaturation::on(parent, icons.resources);
    let mut messages = Messages::new(icons.resources, icons.lang, false);
    messages.busy(parent, "Loading...", COL_BLUE);
    let window = QuickLoad::open(parent, icons, request);
    messages.hide();
    let outcome = match window {
        Ok(window) => crate::ui::tool_dialog::run_blocking(window, parent, blocked).outcome,
        Err(error) => {
            crate::ui::native::message_box(parent, &error, "ModTool", 0x10);
            return Vec::new();
        }
    };
    match outcome {
        Outcome::Cancelled => Vec::new(),
        Outcome::Chosen(guids) => guids,
        Outcome::XmlSearch => match find_by_xml(parent, icons) {
            FilterXmlResult::OpenAsset(guid) => vec![guid],
            FilterXmlResult::ImportObject => {
                quick_load(parent, icons, &import_of_the_open_editor())
            }
            FilterXmlResult::Cancelled => Vec::new(),
        },
    }
}

/// Drop search results that no editor can open.
fn keep_editable(guids: &mut Vec<String>, lists: &lists::Lists<'_>, all_assets: bool) {
    guids.retain(|guid| {
        editor_of_template(&lists.template(guid)).is_some()
            || all_assets && lists.icons.texts.text_for_id(guid) != *guid
    });
}

fn objects_text(count: usize, lang: Lang) -> String {
    format!("{count} {}", translate(lang, "Objects"))
}
