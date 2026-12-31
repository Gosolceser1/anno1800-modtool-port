//! Ship editor (`VEHICLE_EDITOR`, 73552-73861).
//!
//! As in the original the controls hold the ship: loading writes them, saving
//! reads them (see `form.rs`). Only what no control holds is kept in
//! [`Loaded`].

mod commands;
mod form;
mod load;
mod objects;
mod save;
mod skins;
mod testing;
#[cfg(test)]
mod tests;
mod trade;
mod windows;
mod wrapper;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::Document;
use modtool_core::autoit::autoit_int;
use modtool_core::files::atomic_write;
use modtool_features::docklands::{
    TradeRouteSettings, load_traderoute, save_traderoute_mod, trade_route_path,
};
use modtool_features::editors::clean_string;
use modtool_features::export::{ExportRequest, ModToolData, product_icon_filename};
use modtool_features::modops::modops_document;
use modtool_features::settings::Settings;
use modtool_features::ship::{Ship, Shipyard, VEHICLE_TEMPLATES, list_shipyard_mods};
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::HWND;

use crate::data::guid_allocator::{GuidAllocator, free_guid_with_extra};
use crate::data::load_helpers::show_guid;
use crate::data::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::data::mod_export::{
    apply_create_mod_install_defaults, attach_export_model, base_modtool_data,
    create_mod_export_status, ensure_export_resources, export_app_root, export_layout,
    model_path_for_guid, modtool_author,
};
use crate::data::quick_files;
use crate::data::related::Relation;
use crate::data::save_tools::{self, ExportTriggers, SavedMod};
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::*;
use crate::editors::object_icon::DEFAULT_BACKDROP;
use crate::editors::object_picks::{PickerSeam, pick_quick};
use crate::editors::trigger_output::AssetPoolScope;
use crate::editors::trigger_state::TriggerState;
use crate::program::app::{APP_TITLE, EditorKind, LaunchOptions, open_external_xml_editor};
use crate::program::resources::Resources;
use crate::tables::vehicle::{VEHICLE_CONTROLS, VEHICLE_MENUS, VEHICLE_WINDOW};
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, COL_RED, Lang, translate};
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::windows::history::HistoryHost;
use crate::windows::popups::{Choice, Rows};
use crate::windows::quickload::QuickRequest;
use crate::windows::search::{FilterXmlResult, find_by_xml};

use form::Projectile;
use skins::{Skin, all_skins};
pub use wrapper::is_mod_guid;
pub(crate) use wrapper::{modops_wrapper, modops_wrapper_after};

/// Ship of the first start: the Schooner.
const DEFAULT_SHIP: &str = "100438";
/// `$IYARD` of the start (73594): the sailing shipyard.
const DEFAULT_SHIPYARD: &str = "1010520";

/// What no control holds.
struct Loaded {
    /// The asset that saving starts from.
    asset_xml: String,
    /// `$G_LF_VEHICLE`
    source_guid: String,
    /// The ship as loaded.
    ship: Ship,
    /// Description as loaded; a changed one gets its own text GUID.
    description: String,
    /// Text GUIDs that belong to this ship only.
    own_texts: Vec<String>,
}

pub struct VehicleApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    ship: Option<Loaded>,
    trigger: TriggerState,
    /// The trigger the game has for the open object.
    game_trigger: TriggerState,
    current_icon: Option<String>,
    /// List that the menu of `$BTSAVETRADE` edits (`$YARDARRAY`).
    yard: Option<Shipyard>,
    projectiles: Vec<Projectile>,
    allocator: Option<GuidAllocator>,
    picker_seam: PickerSeam,
    quick_root_override: Option<PathBuf>,
    export_root_override: Option<PathBuf>,
    last_create_request: Option<crate::windows::createmod_ui::CreateModRequest>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    export_status: Option<String>,
}

impl HistoryHost for VehicleApp {
    fn history_context(&self) -> crate::windows::history::HistoryContext<'_> {
        crate::windows::history::HistoryContext {
            window: self.form.hwnd,
            objects: self.icons(),
            guid: self.guid(),
        }
    }

    fn load_from_history(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }
}

impl VehicleApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let mut window = VEHICLE_WINDOW;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            VEHICLE_CONTROLS,
            VEHICLE_MENUS,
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
        let allocator = crate::data::guid_allocator::guid_allocator_from_options(&opts)?;
        let projectiles = form::projectiles(resources.editor_files.as_deref(), None, lang);
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            ship: None,
            game_trigger: TriggerState::default(),
            trigger: TriggerState {
                bind: crate::editors::trigger_panel::bound(),
                ..TriggerState::default()
            },
            current_icon: None,
            yard: None,
            projectiles,
            allocator,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            export_root_override: None,
            last_create_request: None,
            quit: false,
            next_editor: None,
            started: Instant::now(),
            bound_once: false,
            report_written: false,
            load_error_reported: false,
            export_status: None,
        };
        app.initialise_controls();
        app.start_loading();
        if !app.loader.is_loading() {
            app.reveal();
        }
        Ok(app)
    }

    /// 73566-73593
    fn initialise_controls(&mut self) {
        crate::windows::model_viewer::bind_button(&self.form, "$BTMODELVIEW", &self.resources);
        form::fill_choices(&self.form, self.lang, &self.projectiles);
        self.form.set_text("$LBAPPTITLE", "");
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        let mut auto_cargo = true;
        if crate::program::paths::uses_home()
            && let Ok(load) = Settings::load(&crate::program::paths::home(&self.resources))
        {
            auto_cargo = load.settings.auto_ship_cargo;
        }
        trade::show(
            &self.form,
            &TradeRouteSettings {
                auto_adjust_ship_cargo: auto_cargo,
                ..TradeRouteSettings::default()
            },
        );
        if crate::program::paths::uses_home() {
            // LOADTRADEROUTE(0): silent at the start.
            self.load_trade(false);
        }
        self.update_auto_cargo();
        let _ = drain_events();
    }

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
            let bound = self.opts.exit_after_bind && self.bound_once;
            if self.quit || bound || deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                break;
            }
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
        self.quit = true;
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
                            self.refresh_projectiles();
                            self.bind_default();
                            self.reveal();
                        }
                        Err(error) if !self.load_error_reported => {
                            self.load_error_reported = true;
                            self.reveal();
                            self.warn(&format!("Could not load assets.xml:\n{error}"));
                        }
                        Err(_) => {}
                    }
                }
            }
        }
    }

    fn refresh_projectiles(&mut self) {
        self.projectiles = form::projectiles(
            self.resources.editor_files.as_deref(),
            self.loaded.as_ref(),
            self.lang,
        );
        form::fill_choices(&self.form, self.lang, &self.projectiles);
    }

    fn warn(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x30);
    }

    fn guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn text_for(&self, guid: &str) -> String {
        form::text_for(&self.texts, guid)
    }

    /// `GETFREEGUID` (57401), none of `used`.
    fn free_guid(&self, used: &[&str]) -> String {
        let used: Vec<u32> = used
            .iter()
            .filter_map(|guid| guid.trim().parse().ok())
            .collect();
        match self.loaded.as_ref() {
            Some(loaded) => free_guid_with_extra(loaded, self.allocator.as_ref(), &used),
            None => String::new(),
        }
    }
}
