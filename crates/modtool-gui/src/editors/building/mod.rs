//! The Farm and Factory editors: `FARM_EDITOR` (71796) and `FACTORY7_EDITOR`
//! (72298) with their common extras window.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::autoit::autoit_int;
use modtool_features::buildmenu::{BuildMenuLayout, InsertMode};
use modtool_features::editors::{FactoryIndex, clone_farm_field_wrapper, fix_main_factory};
use modtool_features::export::{ExportRequest, LanguagesRequest, ModToolData};
use modtool_features::settings::Settings;
use modtool_features::translation::GameTextDictionary;
use modtool_features::triggers::PARTICIPANTS;
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::HWND;

use crate::data::guid_allocator::{GuidAllocator, free_guid_with_extra};
use crate::data::load_helpers::{effect_list_name, object_file, show_guid};
use crate::data::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::data::mod_export::{base_modtool_data, modtool_author};
use crate::data::quick_files;
use crate::data::related::Relation;
use crate::data::save_tools::{self, ExportTriggers, SavedMod};
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::*;
use crate::editors::menu_panel::{
    self, MenuPanel, PanelHost, PanelObject, menu_use, set_rows_mode,
};
use crate::editors::object_icon::DEFAULT_BACKDROP;
use crate::editors::object_picks::{PickerSeam, pick_quick};
use crate::editors::trigger_output::AssetPoolScope;
use crate::editors::trigger_state::{TriggerMode, TriggerState, TriggerTarget};
use crate::program::app::{APP_TITLE, EditorKind, LaunchOptions};
use crate::program::resources::Resources;
use crate::tables::buildings::{
    FACTORY_CONTROLS, FACTORY_EXTRAS_CONTROLS, FACTORY_EXTRAS_WINDOW, FACTORY_MENUS,
    FACTORY_WINDOW, FARM_CONTROLS, FARM_EXTRAS_CONTROLS, FARM_EXTRAS_WINDOW, FARM_MENUS,
    FARM_WINDOW,
};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_GREEN, Kind, Lang, translate};
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::windows::createmod_ui::CreateModRequest;
use crate::windows::history::HistoryHost;
use crate::windows::popups::{Choice, Rows};
use crate::windows::quickload::QuickRequest;
use crate::windows::search::{FilterXmlResult, find_by_xml};

mod chain;
mod controls;
mod document;
mod events;
mod lists;
#[cfg(test)]
mod live_tests;
mod load;
mod model;
mod objects;
mod pickers;
mod save;
mod testing;
#[cfg(test)]
mod tests;
mod write;

use document::chain_selection;
pub(crate) use document::{build_menu_list, is_own};
pub use document::{building_asset, building_extras, building_outputs, chain_tiers};
pub use lists::*;
pub use model::*;

/// `CHECKINGREDIENTS` (66803)
const INFLUENCE_COST_TYPES: [&str; 13] = [
    "None",
    "AirShip",
    "Guildhouse",
    "HarborOffice",
    "Townhall",
    "WarShip",
    "TradeShip",
    "MuseumModule",
    "ZooModule",
    "CharterRoutes",
    "DefenseBuilding",
    "WorkforceTransfer",
    "BotanicModule",
];

const REGION_VARS: [&str; 4] = ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"];

/// The production chain in the order of `ModToolTiers` (48734).
const TIER_VARS: [&str; 14] = [
    "$BTTIER1_1",
    "$BTTIER2_1_1",
    "$BTTIER3_1_1_1",
    "$BTTIER3_1_1_2",
    "$BTTIER2_1_2",
    "$BTTIER3_1_2_1",
    "$BTTIER3_1_2_2",
    "$BTTIER1_2",
    "$BTTIER2_2_1",
    "$BTTIER3_2_1_1",
    "$BTTIER3_2_1_2",
    "$BTTIER2_2_2",
    "$BTTIER3_2_2_1",
    "$BTTIER3_2_2_2",
];

/// Controls whose text or tick [`BuildingModel::commit_var`] knows.
const FIELDS: [&str; 57] = [
    "$INAME",
    "$IDESC",
    "$IRADIUS",
    "$IAREA",
    "$IMAXWORKERS",
    "$IWORKERPAUSE",
    "$INUMMODULES",
    "$IFRADIUS",
    "$IWORKERUNIT",
    "$IBOOSTERTYPE",
    "$IBOOSTERGUID",
    "$IOBJFERTIGUID",
    "$IMODULEGUID",
    "$IFERTILITYGUID",
    "$IHARDCONFIG",
    "$ICYCLETIME",
    "$IOUTPUTGUID",
    "$IOUTPUTAMOUNT",
    "$IOUTPUTMAX",
    "$IINPUTGUID1",
    "$IINPUTGUID2",
    "$IINPUTAMOUNT1",
    "$IINPUTAMOUNT2",
    "$IINPUTMAX1",
    "$IINPUTMAX2",
    "$IINGREDIENTGUID1",
    "$IINGREDIENTGUID2",
    "$IINGREDIENTGUID3",
    "$IINGREDIENTGUID4",
    "$IINGREDIENTGUID5",
    "$IINGREDIENTGUID6",
    "$IAMOUNT1",
    "$IAMOUNT2",
    "$IAMOUNT3",
    "$IAMOUNT4",
    "$IAMOUNT5",
    "$IAMOUNT6",
    "$IMAINTENANCEGUID1",
    "$IMAINTENANCEGUID2",
    "$IMAINTENANCEAMOUNT1",
    "$IMAINTENANCEAMOUNT2",
    "$IINFLUENCECOSTPOINTS",
    "$LBFRESHPRODCHAIN",
    "$CMODERATE",
    "$CCOLONY01",
    "$CARCTIC",
    "$CAFRICA",
    "$CADDDECAL",
    "$CELECTRICITYPROFIT",
    "$CELECTRICITY",
    "$CHEAT",
    "$MAINFACTORYCHECK",
    "$CIRRIGATION",
    "$CIRRIGATIONPROFIT",
    "$CADDTOPRODUCTIVITYINCREASE",
    "$CRAILROAD",
    "$CCUTTREE",
];

const EN_CHANGE: u16 = 0x0300;
const CBN_SELCHANGE: u16 = 1;

/// The controls hold the building, as in the original; `model` follows them
/// after every action ([`BuildingApp::read_form`]).
pub struct BuildingApp {
    opts: LaunchOptions,
    kind: BuildingKind,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    /// `$FACTORYEXGUI`
    extras: NativeForm,
    /// Blocks the editor while the extras are open, if colours are taken out (74560).
    extras_block: Option<ModalDesaturation>,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    model: Option<BuildingModel>,
    /// The trigger of the game object, before the ModTool block.
    game_trigger: TriggerState,
    /// `$CURRENTICON` when it is not the one of the loaded object.
    current_icon: Option<String>,
    /// `$ODICTINPUTS` / `$ODICTOUTPUTS`
    chain_index: Option<FactoryIndex>,
    picker_seam: PickerSeam,
    quick_root_override: Option<PathBuf>,
    export_root_override: Option<PathBuf>,
    last_create_request: Option<CreateModRequest>,
    /// `$G_LASTGUID`: the loaded object, also when a copy of it is edited.
    last_guid: String,
    fertility_items: Vec<(String, String)>,
    menu_panel: MenuPanel,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    export_status: Option<String>,
    allocator: Option<GuidAllocator>,
    /// The portrait of the participant, drawn alive.
    live: std::cell::RefCell<crate::editors::live_portrait::LivePortrait>,
}

/// `$G_ONLINE_BUILDMENU` (38332)
const ONLINE_BUILD_MENU_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";

/// Main window, extras window and menus of one editor.
fn tables(
    kind: BuildingKind,
) -> (
    &'static crate::ui::form::WindowSpec,
    &'static [crate::ui::form::ControlSpec],
    &'static [crate::ui::form::MenuSpec],
    &'static crate::ui::form::WindowSpec,
    &'static [crate::ui::form::ControlSpec],
) {
    match kind {
        BuildingKind::Farm => (
            &FARM_WINDOW,
            FARM_CONTROLS,
            FARM_MENUS,
            &FARM_EXTRAS_WINDOW,
            FARM_EXTRAS_CONTROLS,
        ),
        BuildingKind::Factory => (
            &FACTORY_WINDOW,
            FACTORY_CONTROLS,
            FACTORY_MENUS,
            &FACTORY_EXTRAS_WINDOW,
            FACTORY_EXTRAS_CONTROLS,
        ),
    }
}

impl HistoryHost for BuildingApp {
    fn history_context(&self) -> crate::windows::history::HistoryContext<'_> {
        crate::windows::history::HistoryContext {
            window: self.form.hwnd,
            objects: self.icons(),
            guid: self
                .model
                .as_ref()
                .map(|m| m.guid.clone())
                .unwrap_or_default(),
        }
    }

    fn load_from_history(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }
}

impl BuildingApp {
    /// Tool windows shared by all editors.
    fn tools(&self) -> Tools<'_> {
        Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        }
    }

    /// Icon drawing with this editor's data.
    fn icons(&self) -> crate::editors::object_icon::IconContext<'_> {
        crate::editors::object_icon::IconContext {
            loaded: self.loaded.as_ref(),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        }
    }

    /// An object that `SHOWRELATEDITEMS` and its like offer for `guid`.
    fn related_object(&mut self, guid: &str, relation: Relation) -> Option<String> {
        let picked = self.picker_seam.picked.take();
        picked
            .or_else(|| crate::data::related::choose(self.form.hwnd, &self.icons(), guid, relation))
    }

    /// `QUICKLOAD` with this editor's data.
    fn quick_load(&mut self, request: &QuickRequest<'_>) -> Vec<String> {
        pick_quick(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            request,
        )
    }

    fn pick_one(&mut self, filter: &str, tag: i32) -> Option<String> {
        self.quick_load(&QuickRequest::new(filter, tag))
            .into_iter()
            .next()
    }

    fn editor_kind(&self) -> EditorKind {
        match self.kind {
            BuildingKind::Farm => EditorKind::Farm,
            BuildingKind::Factory => EditorKind::Factory,
        }
    }

    /// `$APPMODE`
    fn appmode(&self) -> i32 {
        match self.kind {
            BuildingKind::Farm => crate::editors::mouse::FARM,
            BuildingKind::Factory => crate::editors::mouse::FACTORY,
        }
    }

    fn is_factory(&self) -> bool {
        self.kind == BuildingKind::Factory
    }

    fn text_for(&self, guid: &str) -> String {
        if guid.is_empty() {
            String::new()
        } else {
            self.texts.text_for_id(guid)
        }
    }

    fn warn(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x30);
    }

    /// `GETFREEGUID($G_BASEGUID)`; `used` are GUIDs of this object.
    fn free_guid(&self, used: &[&str]) -> Option<String> {
        let used: Vec<u32> = used.iter().filter_map(|guid| guid.parse().ok()).collect();
        let loaded = self.loaded.as_ref()?;
        Some(free_guid_with_extra(loaded, self.allocator.as_ref(), &used))
    }

    pub fn new(opts: LaunchOptions, kind: BuildingKind) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let allocator = crate::data::guid_allocator::guid_allocator_from_options(&opts)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let (main_window, main_controls, menus, extras_window, extras_controls) = tables(kind);
        let mut window = *main_window;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            main_controls,
            menus,
            &resources,
            lang,
            CreateOptions {
                position: opts.x.zip(opts.y),
                owner: None,
                manual_guid: opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        // `$GUIX = $G_GUI_X + ($G_GUI_W - $GUIW) / 2`, `$GUIY = ... + 160`.
        let extras = NativeForm::create(
            extras_window,
            extras_controls,
            &[],
            &resources,
            lang,
            CreateOptions {
                position: None,
                owner: Some(form.hwnd),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(((1600 - 362) / 2, (692 - 372) / 2)),
            },
        )?;
        let mut app = Self {
            opts,
            kind,
            resources,
            lang,
            form,
            extras,
            extras_block: None,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            model: None,
            game_trigger: TriggerState::default(),
            current_icon: None,
            chain_index: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            export_root_override: None,
            last_create_request: None,
            last_guid: String::new(),
            fertility_items: Vec::new(),
            menu_panel: MenuPanel::default(),
            quit: false,
            next_editor: None,
            started: Instant::now(),
            bound_once: false,
            report_written: false,
            load_error_reported: false,
            export_status: None,
            allocator,
            live: Default::default(),
        };
        app.initialise_controls();
        app.start_loading();
        if !app.loader.is_loading() {
            app.reveal();
        }
        Ok(app)
    }

    /// The lists and the state before the first object (71801-71829, 72304).
    fn initialise_controls(&mut self) {
        crate::windows::model_viewer::bind_button(&self.form, "$BTMODELVIEW", &self.resources);
        self.fertility_items = fertility_combo_items(
            self.resources.editor_files.as_deref(),
            &self.texts,
            self.lang,
        );
        let fertility: Vec<String> = self
            .fertility_items
            .iter()
            .map(|(_, label)| label.clone())
            .collect();
        let form = &self.form;
        form.combo_set_items("$CBTERRAINTYPE", &terrain_combo_items(self.lang), Some(0));
        form.combo_set_items("$CBPARTICIPANTS", &participant_combo_items(self.lang), None);
        form.combo_set_items("$CBFERTILITY", &fertility, Some(0));
        if self.is_factory() {
            form.combo_set_items("$CBWORKAREAS", &work_area_combo_items(self.lang), Some(0));
        }
        form.fit_amount_fonts();
        // FARMCREATECOSTS 66280-66285: ModTool sets the check box itself.
        form.set_enabled_var("$MAINFACTORYCHECK", !self.handles_main_factory());
        form.set_text("$LBAPPTITLE", "");
        // Only the factory starts with a chosen trigger (72327).
        let mode = match self.kind {
            BuildingKind::Factory => TriggerMode::Always,
            BuildingKind::Farm => TriggerMode::Unset,
        };
        let trigger = TriggerState {
            mode,
            bind: crate::editors::trigger_panel::bound(),
            ..TriggerState::default()
        };
        crate::editors::trigger_panel::show(form, &self.resources, &trigger);
        self.extras.hide();
    }

    /// `$G_HANDLEMAINFAC`
    fn handles_main_factory(&self) -> bool {
        Settings::load(&crate::program::paths::home(&self.resources))
            .is_ok_and(|load| load.settings.auto_handle_main_factory)
    }

    fn start_loading(&mut self) {
        if self.opts.no_load {
            return;
        }
        let Some(assets) = self.resources.assets.clone() else {
            return;
        };
        if let Err(error) = self.loader.start(assets) {
            eprintln!("warning: {error}");
        } else {
            self.form.set_text("$LBAPPTITLE", "Loading...");
        }
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let deadline = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        loop {
            self.poll_loader();
            if self.opts.exit_after_bind && self.bound_once {
                self.quit = true;
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                self.quit = true;
            }
            if self.quit {
                break;
            }
            self.with_panel(|panel, host| panel.tick(host));
            self.tick_portrait();
            if !pump_messages(15) {
                break;
            }
            for event in drain_events() {
                self.dispatch(event);
                if self.quit {
                    break;
                }
            }
        }
        self.write_report();
        crate::program::session::remember_editor_session(self.form.hwnd, self.lang);
        self.next_editor
    }

    /// Shows the editor once it has its object (`HIDEEMPTYGUI` 66000).
    fn reveal(&mut self) {
        let welcome = std::mem::take(&mut self.opts.welcome_help);
        crate::program::loading_screen::reveal(&self.form, welcome, self.lang, &self.resources);
    }

    fn poll_loader(&mut self) {
        for event in self.loader.poll() {
            match event {
                LoaderEvent::Progress(progress) => {
                    if !self.bound_once {
                        self.form.set_text("$LBAPPTITLE", progress.stage.label());
                    }
                }
                LoaderEvent::Finished(result) => {
                    self.form.set_text("$LBAPPTITLE", "");
                    match *result {
                        Ok(loaded) => {
                            self.loaded = Some(loaded);
                            self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
                            self.bind_default();
                            self.reveal();
                        }
                        Err(error) => {
                            self.reveal();
                            if !self.load_error_reported {
                                self.load_error_reported = true;
                                self.warn(&format!("Could not load assets.xml:\n{error}"));
                            }
                        }
                    }
                }
            }
        }
    }

    /// The object of the last time, or the first one of this editor.
    fn bind_default(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let default = self.kind.default_guid();
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| save_tools::last_object(&self.resources, self.editor_kind()))
            .unwrap_or_else(|| default.to_owned());
        let record = loaded
            .find_object(&requested)
            .or_else(|| loaded.find_object(default))
            .or_else(|| {
                loaded.catalog.assets.iter().position(|asset| {
                    self.kind.template_prefixes().iter().any(|prefix| {
                        asset.effective_template.starts_with(prefix)
                            || asset.template.starts_with(prefix)
                    })
                })
            });
        if let Some(record) = record {
            self.load_record(record, true);
        }
    }

    fn build_report(&self) -> String {
        format!(
            "editor: {0:?}\nassets_loaded: {1}\ntexts_entries: {2}\nmain_child_windows: {3}\nmodel: {4:#?}\n{5}",
            self.kind,
            self.loaded.is_some(),
            self.texts.len(),
            crate::ui::native::inspect::children(self.form.hwnd).len(),
            self.model,
            self.export_status.as_deref().unwrap_or(""),
        )
    }

    fn write_report(&mut self) {
        if !std::mem::replace(&mut self.report_written, true)
            && let Some(path) = &self.opts.dump_report
            && let Err(error) = fs::write(path, self.build_report())
        {
            eprintln!("warning: {}: {error}", path.display());
        }
    }
}
