//! The Farm and Factory editors: `FARM_EDITOR` (71796) and `FACTORY7_EDITOR`
//! (72298) with their common extras window.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_features::buildmenu::{BuildMenuLayout, InsertMode};
use modtool_features::editors::{FactoryIndex, autoit_int, fix_main_factory};
use modtool_features::export::{ExportRequest, LanguagesRequest, ModToolData};
use modtool_features::settings::Settings;
use modtool_features::translation::GameTextDictionary;
use modtool_features::triggers::participant_for_key;
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect,
};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, apply_export_modtool_block,
    base_modtool_data, modtool_author, pick_id_cache, pick_model, pick_quick,
};
use crate::building::{
    BuildingKind, BuildingModel, INCIDENT_FIELDS, PARTICIPANT_ARCHETYPES, effect_rows_for,
    fertility_combo_items, modops_wrapper, participant_combo_items, participant_image,
    terrain_combo_items, work_area_combo_items, workforce_for_region,
};
use crate::building_export::{
    building_asset, building_extras, building_outputs, chain_selection, chain_tiers, is_own,
    needs_production_chain,
};
use crate::createmod_ui::CreateModRequest;
use crate::desaturate::ModalDesaturation;
use crate::editor_tools::*;
use crate::finder_ui::FinderCatalog;
use crate::form::{Kind, Lang, translate};
use crate::form_data_buildings::{
    FACTORY_CONTROLS, FACTORY_EXTRAS_CONTROLS, FACTORY_EXTRAS_WINDOW, FACTORY_MENUS,
    FACTORY_WINDOW, FARM_CONTROLS, FARM_EXTRAS_CONTROLS, FARM_EXTRAS_WINDOW, FARM_MENUS,
    FARM_WINDOW,
};
use crate::history_side::HistoryHost;
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::menu_panel::{self, MenuPanel, PanelHost, PanelObject, menu_use, set_rows_mode};
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::object_icon::DEFAULT_BACKDROP;
use crate::product::{
    GuidAllocator, TriggerMode, TriggerState, TriggerTarget, free_guid_with_extra,
};
use crate::quickload::QuickRequest;
use crate::resources::Resources;
use crate::save_tools::{self, ExportTriggers, SavedMod};
use crate::texts::GameTexts;
use crate::trigger_output::AssetPoolScope;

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

/// What the save window needs.
struct BuildingExportBundle {
    model: BuildingModel,
    output: String,
    modtool_data: ModToolData,
    author: String,
    /// `$GGUIDCOLLECTOR`
    collector: String,
    /// `$CHAINGUID`, when a chain was written
    chain_guid: Option<String>,
    notes: Vec<String>,
}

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
    /// The editor is blocked while the extras are open.
    extras_block: Option<ModalDesaturation>,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    model: Option<BuildingModel>,
    /// `$CURRENTICON` when it is not the one of the loaded object.
    current_icon: Option<String>,
    /// `$ODICTINPUTS` / `$ODICTOUTPUTS`
    chain_index: Option<FactoryIndex>,
    help_panel: Option<HtmlPanel>,
    model_viewer: Option<ModelViewer>,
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
}

/// `$G_ONLINE_BUILDMENU` (38332)
const ONLINE_BUILD_MENU_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";

/// Main window, extras window and menus of one editor.
fn tables(
    kind: BuildingKind,
) -> (
    &'static crate::form::WindowSpec,
    &'static [crate::form::ControlSpec],
    &'static [crate::form::MenuSpec],
    &'static crate::form::WindowSpec,
    &'static [crate::form::ControlSpec],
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

fn ctrl_pressed() -> bool {
    unsafe { GetKeyState(i32::from(VK_CONTROL)) < 0 }
}

impl HistoryHost for BuildingApp {
    fn history_context(&self) -> crate::history_side::HistoryContext<'_> {
        crate::history_side::HistoryContext {
            window: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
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
    fn icons(&self) -> crate::object_icon::IconContext<'_> {
        crate::object_icon::IconContext {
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

    fn editor_kind(&self) -> EditorKind {
        match self.kind {
            BuildingKind::Farm => EditorKind::Farm,
            BuildingKind::Factory => EditorKind::Factory,
        }
    }

    /// `$APPMODE`
    fn appmode(&self) -> i32 {
        match self.kind {
            BuildingKind::Farm => crate::mouse::FARM,
            BuildingKind::Factory => crate::mouse::FACTORY,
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
        let allocator = crate::app::guid_allocator_from_options(&opts)?;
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
            current_icon: None,
            chain_index: None,
            help_panel: None,
            model_viewer: None,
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
        };
        app.initialise_controls();
        app.form.show();
        if app.opts.welcome_help
            && let Some(anchor) = crate::app::welcome_anchor_if_due(&app.resources, app.lang)
        {
            app.open_help(&anchor);
        }
        app.start_loading();
        Ok(app)
    }

    /// The lists and the state before the first object (71801-71829, 72304).
    fn initialise_controls(&mut self) {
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
        let trigger = TriggerState {
            bind: crate::trigger_panel::bound(),
            ..TriggerState::default()
        };
        crate::trigger_panel::show(form, &self.resources, &trigger);
        self.extras.hide();
    }

    /// `$G_HANDLEMAINFAC`
    fn handles_main_factory(&self) -> bool {
        Settings::load(&crate::paths::home(&self.resources))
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
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        }
        self.write_report();
        crate::app::remember_editor_session(self.form.hwnd, self.lang);
        self.next_editor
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
                        }
                        Err(error) => {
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

    // Loading ------------------------------------------------------------------

    /// `LOADFARMXML` (50839) and `LOADFACTORYXML` (51291); `quiet` at the start
    /// of the program.
    fn load_record(&mut self, record: usize, quiet: bool) {
        let _wait = WaitCursor::new();
        let editor_files = self.resources.editor_files.clone();
        let files = editor_files.as_deref();
        let Some(loaded) = self.loaded.as_mut() else {
            return;
        };
        loaded.restore_record(record);
        let mut model =
            match BuildingModel::load(loaded, record, self.kind, files, &self.texts, self.lang) {
                Ok(model) => model,
                Err(error) => {
                    if !quiet {
                        let guid = loaded
                            .catalog
                            .assets
                            .get(record)
                            .map_or("", |asset| &asset.guid);
                        let text = format!("FileNameFromID: {guid}\n{error}");
                        message_box(self.form.hwnd, &text, "ERROR", 0x30);
                    }
                    return;
                }
            };
        let menus = menu_use(
            loaded,
            files,
            &model.guid,
            self.kind == BuildingKind::Factory,
            &self.texts,
            self.lang,
        );
        model.build_menu_rows = menus.rows;
        if let Some(chain) = menus.chain {
            model.chain_guid = chain;
        }
        if self.is_factory() && autoit_int(&model.chain_guid) == 0 {
            let used = [model.guid.as_str(), &model.description_guid];
            model.chain_guid = self.free_guid(&used).unwrap_or_default();
        }
        let guid = model.guid.clone();
        save_tools::keep_working_copy(&self.resources, &guid);
        let home = crate::paths::uses_home();
        model.trigger.bind = crate::trigger_panel::bound();
        if home
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                &guid,
                &model.trigger,
                AssetPoolScope::Default,
                false,
            )
        {
            model.trigger = trigger;
        }
        self.current_icon = None;
        self.last_guid.clone_from(&guid);
        let participant = model.participant_index;
        self.model = Some(model);
        self.create_tiers();
        if let Some(participant) = participant {
            self.quick_edit(participant);
        }
        self.load_modtool_data(files, &guid);
        self.sync_form_from_model();
        self.menu_panel = MenuPanel::default();
        let rows = menu_panel::rows(&self.form);
        self.with_panel(|panel, host| panel.object_loaded(host, &rows));
        if home {
            let folder = crate::paths::home(&self.resources);
            save_tools::remember_last_object(&folder, self.editor_kind(), &guid);
        }
        self.load_quick_state();
        self.bound_once = true;
        if self.opts.show_extras {
            self.show_extras();
            if let Some(tab) = self.opts.extras_tab {
                self.extras.select_tab("$TABFACTORYEXTRA", tab);
            }
        }
        if self.model_viewer.is_some() {
            let options = self.viewer_options("$IMODELGUID");
            if let Some(viewer) = self.model_viewer.as_mut() {
                viewer.set_model(&self.resources, &options);
            }
        }
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        self.add_to_history(&guid);
    }

    /// `LOADMODTOOLDATA` (48852): what ModTool wrote into its own mods.
    fn load_modtool_data(&mut self, editor_files: Option<&Path>, guid: &str) {
        let Some(block) = save_tools::load_modtool_block(editor_files, guid) else {
            return;
        };
        save_tools::show_modtool_block(&self.form, self.lang, &block);
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let data = &block.data;
        if data.menu_string.is_some() {
            model.build_menu_rows = block
                .menu
                .iter()
                .map(|entry| {
                    menu_panel::row(
                        &entry.menu_guid,
                        &entry.entry_guid,
                        InsertMode::from_flag(entry.action as i64),
                        entry.default_position.trim().parse().unwrap_or(1),
                        &self.texts,
                        self.lang,
                    )
                })
                .collect();
        }
        if let Some(state) = &data.trigger_state {
            model.trigger = trigger_state_from_output(state, &self.texts);
            model.trigger.bind = crate::trigger_panel::bound();
        }
        if let Some(regions) = &data.regions {
            model.set_regions(regions);
        }
        if !data.effect_lists.is_empty() {
            model.effect_rows.clear();
            for list in &data.effect_lists {
                if !model.effect_rows.iter().any(|row| row[1] == *list) {
                    let name = self.texts.text_for_id(list);
                    model.effect_rows.push([name, list.clone()]);
                }
            }
        }
        // 49023: a "0" keeps the calculated building.
        for (tier, saved) in model.tiers.iter_mut().zip(data.tiers.iter().flatten()) {
            if !saved.is_empty() && saved != "0" {
                tier.clone_from(saved);
            }
        }
    }

    // Model and controls ---------------------------------------------------------

    /// Show the whole model. Controls that already have their value stay as
    /// they are.
    fn sync_form_from_model(&mut self) {
        let Some(model) = self.model.clone() else {
            return;
        };
        let form = &self.form;
        self.show_guid(&model.guid);
        form.set_text("$IGUID_D", &model.description_guid);
        form.set_text("$INAME", &model.name);
        form.set_text("$IDESC", &model.description);
        form.set_text(
            "$BTOBJID",
            // The Factory loader starts from "-" (50623).
            if model.object_id.is_empty() && self.is_factory() {
                "-"
            } else {
                &model.object_id
            },
        );
        form.set_text("$BTTEMPLATE", &model.template);
        let sound = if model.sound_guid == model.guid {
            model.name.clone()
        } else {
            self.text_for(&model.sound_guid)
        };
        form.set_text("$BTSOUND", &sound);
        form.set_text("$ISOUNDGUID", &model.sound_guid);
        if model.model_guid.is_empty() {
            let file = &model.model_filename;
            form.set_text("$BTMODEL", file.rsplit(['/', '\\']).next().unwrap_or(file));
            form.set_text("$IMODELGUID", file);
        } else {
            form.set_text("$BTMODEL", &self.text_for(&model.model_guid));
            form.set_text("$IMODELGUID", &model.model_guid);
        }

        match model.participant_index {
            Some(index) => {
                form.combo_select("$CBPARTICIPANTS", index);
                self.show_participant(index);
            }
            None => form.combo_clear_selection("$CBPARTICIPANTS"),
        }
        for (var, ticked) in REGION_VARS.iter().zip(model.regions) {
            form.set_checked(var, ticked);
        }
        form.set_checked("$CADDDECAL", model.add_decal);
        // UPDATEDECALOPTION (67449)
        form.set_enabled_var("$CADDDECAL", model.terrain_index > 0);
        form.combo_select("$CBTERRAINTYPE", model.terrain_index.min(3));
        match model.fertility_index {
            0 => form.combo_clear_selection("$CBFERTILITY"),
            index => form.combo_select(
                "$CBFERTILITY",
                index.min(self.fertility_items.len().saturating_sub(1)),
            ),
        }
        form.set_text("$IFERTILITYGUID", &model.fertility_guid);

        for (index, slot) in model.ingredients.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IINGREDIENTGUID{number}"), &slot.guid);
            form.set_text(&format!("$IAMOUNT{number}"), &slot.amount);
        }
        for (index, slot) in model.maintenance.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IMAINTENANCEGUID{number}"), &slot.guid);
            form.set_text(&format!("$IMAINTENANCEAMOUNT{number}"), &slot.amount);
        }
        form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &model.influence_cost_type);
        form.set_text("$IINFLUENCECOSTPOINTS", &model.influence_cost_points);

        form.set_checked("$MAINFACTORYCHECK", model.main_factory);
        form.set_checked("$CELECTRICITYPROFIT", model.boosted_industry);
        form.set_checked("$CELECTRICITY", model.mandatory_industry);
        form.set_checked("$CHEAT", model.heated);
        form.set_checked("$CIRRIGATION", model.irrigation);
        form.set_checked("$CIRRIGATIONPROFIT", model.irrigation_profit);
        form.set_checked("$CADDTOPRODUCTIVITYINCREASE", model.add_to_productivity);
        form.set_checked("$CRAILROAD", model.rail);

        form.set_text("$ICYCLETIME", &model.cycle_time);
        form.set_text("$IOUTPUTGUID", &model.output.guid);
        form.set_text("$IOUTPUTAMOUNT", &model.output.amount);
        form.set_text("$IOUTPUTMAX", &model.output.storage);
        for (index, slot) in model.inputs.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IINPUTGUID{number}"), &slot.guid);
            form.set_text(&format!("$IINPUTAMOUNT{number}"), &slot.amount);
            form.set_text(&format!("$IINPUTMAX{number}"), &slot.storage);
        }

        // Farm: production type
        form.set_text("$IRADIUS", &model.influence_radius);
        form.set_text("$IAREA", &model.needed_area_percent);
        form.set_text("$IMAXWORKERS", &model.max_workers);
        form.set_text("$IWORKERPAUSE", &model.worker_pause);
        form.set_text("$INUMMODULES", &model.num_modules);
        form.set_text("$IFRADIUS", &model.build_radius);
        form.set_text("$IWORKERUNIT", &model.worker_unit);
        form.set_text("$IBOOSTERTYPE", &model.motorizable_type);
        form.set_text("$IBOOSTERGUID", &model.booster_guid);
        form.set_text("$IOBJFERTIGUID", &model.obj_fert_guid);
        form.set_text("$IMODULEGUID", &model.module_guid);
        form.set_text("$IHARDCONFIG", &model.hard_config);
        form.set_text("$BTFREEAREATYPE", &model.free_area_type);
        form.set_text("$BTBOOSTER", &self.text_for(&model.booster_guid));
        form.set_text("$BTOBJFERTI", &self.text_for(&model.obj_fert_guid));
        form.set_text("$BTMODULE", &self.text_for(&model.module_guid));
        form.set_checked("$CCUTTREE", model.cut_tree);

        if self.is_factory() {
            let last = crate::building::WORK_AREAS.len() - 1;
            form.combo_select("$CBWORKAREAS", model.work_area_index.min(last));
        }
        // CHECKSLOTOPTIONS (66748)
        form.set_enabled_var(
            "$CBWORKAREAS",
            model.template.contains("SlotFactoryBuilding7"),
        );
        self.show_chain_guid(&model.chain_guid);
        self.show_effects(&model.effect_rows);
        for (field, value) in INCIDENT_FIELDS.iter().zip(&model.incident) {
            self.extras.set_text(field.var, value);
        }
        crate::trigger_panel::show(form, &self.resources, &model.trigger);
        if menu_panel::rows(form) != model.build_menu_rows {
            menu_panel::show_rows(form, &model.build_menu_rows);
        }
        self.show_icon();
        self.draw_pictures();
        self.show_farm_area();
        // The text box has its own line ends.
        if let Some(model) = self.model.as_mut()
            && model.description == model.baseline_description
        {
            model.description = self.form.text("$IDESC");
            model.baseline_description.clone_from(&model.description);
        }
    }

    /// Take all values of the window into the model.
    fn read_form(&mut self) {
        let factory = self.is_factory();
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let form = &self.form;
        for var in FIELDS {
            if form.hwnd_by_var(var).is_some() {
                model.commit_var(var, &form.text(var), form.is_checked(var));
            }
        }
        form.text("$IGUID").trim().clone_into(&mut model.guid);
        model.description_guid = form.text("$IGUID_D").trim().to_owned();
        model.object_id = form.text("$BTOBJID");
        model.sound_guid = form.text("$ISOUNDGUID").trim().to_owned();
        model.influence_cost_type = form.text("$BTCHOOSEINFLUENCECOSTTYPE");
        model.output_name = self.texts.text_for_id(&model.output.guid);
        // A model that belongs to no object is shown as its file name.
        let shown = form.text("$IMODELGUID").trim().to_owned();
        if shown != model.model_filename && shown != model.model_guid {
            if let Some(file) = crate::app::model_path_for_guid(
                self.loaded.as_ref(),
                self.resources.editor_files.as_deref(),
                &shown,
            ) {
                model.model_filename = file;
            }
            model.model_guid = shown;
        }
        model.participant_index = form.combo_selected("$CBPARTICIPANTS");
        if let Some(name) = model
            .participant_index
            .and_then(|index| PARTICIPANT_ARCHETYPES.get(index))
        {
            (*name).clone_into(&mut model.participant);
        }
        model.terrain_index = form.combo_selected("$CBTERRAINTYPE").unwrap_or(0).min(3);
        model.fertility_index = form.combo_selected("$CBFERTILITY").unwrap_or(0);
        model.effect_rows = (0..form.listview_count("$LTARGETLIST"))
            .map(|row| [0, 1].map(|column| form.listview_cell("$LTARGETLIST", row, column)))
            .collect();
        model.build_menu_rows = menu_panel::rows(form);
        model.trigger = crate::trigger_panel::read(form);
        if factory {
            model.work_area_index = form.combo_selected("$CBWORKAREAS").unwrap_or(0);
            model.tiers = TIER_VARS.map(|var| form.text(var).trim().to_owned());
        } else {
            model.free_area_type = form.text("$BTFREEAREATYPE");
            model.has_modules = form.is_checked("$CHASMODULES");
        }
    }

    /// `UPDATEGUIDLABEL` (50552)
    fn show_guid(&self, guid: &str) {
        self.form.set_text("$IGUID", guid);
        let color = if is_own(guid) { 15_843_084 } else { 14_340_007 };
        self.form.set_bk_color_var("$IGUID", Some(color));
    }

    /// `GUICTRLSETDATACOL($LBFRESHPRODCHAIN, …)`
    fn show_chain_guid(&self, guid: &str) {
        self.form.set_text("$LBFRESHPRODCHAIN", guid);
        let color = if is_own(guid) { 8_450_176 } else { 15_790_208 };
        self.form.set_bk_color_var("$LBFRESHPRODCHAIN", Some(color));
    }

    fn show_effects(&self, rows: &[[String; 2]]) {
        self.form.listview_clear("$LTARGETLIST");
        for row in rows {
            self.form.listview_add_row("$LTARGETLIST", row);
        }
    }

    fn show_participant(&self, index: usize) {
        let picture = participant_image(index);
        if !picture.is_empty() {
            self.icons().set_res_png(&self.form, "$BTPARTIMG", picture);
        }
    }

    fn show_icon(&self) {
        let icon = match (&self.current_icon, &self.model) {
            (Some(icon), _) => icon,
            (None, Some(model)) => &model.icon_filename,
            (None, None) => return,
        };
        self.icons().update_icon(&self.form, icon, DEFAULT_BACKDROP);
    }

    /// The goods on their buttons.
    fn draw_pictures(&self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let icons = self.icons();
        let form = &self.form;
        for (index, slot) in model.ingredients.iter().enumerate() {
            let var = format!("$BTINGREDIENT{}", index + 1);
            icons.set_png(form, &var, &slot.guid, DEFAULT_BACKDROP);
        }
        for (index, slot) in model.maintenance.iter().enumerate() {
            let var = format!("$BTMAINTENANCE{}", index + 1);
            icons.set_png(form, &var, &slot.guid, DEFAULT_BACKDROP);
        }
        icons.set_png(form, "$BTTIER0", &model.output.guid, DEFAULT_BACKDROP);
        self.draw_tiers();
    }

    /// `HANDLEFARMAREARADIO` (51048): the controls of a farm with fields or of
    /// one with a free area.
    fn show_farm_area(&self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let form = &self.form;
        if form.hwnd_by_var("$CHASMODULES").is_none() {
            return;
        }
        form.set_checked("$CHASMODULES", model.has_modules);
        form.set_checked("$CHASRANGE", !model.has_modules);
        for var in [
            "$LBLMODULES",
            "$INUMMODULES",
            "$BTMODULE",
            "$BTBOOSTER",
            "$LBLBOOSTER",
            "$BTOBJFERTI",
            "$LBLOBJFERTI",
            "$IFRADIUS",
            "$LBLFRADIUS",
            "$BTCLONEFARMFIELD",
        ] {
            form.set_visible_var(var, model.has_modules);
        }
        for var in [
            "$LBLAREA2",
            "$LBLAREA",
            "$IAREA",
            "$LBLRADIUS",
            "$IRADIUS",
            "$LBLMAXWORKERS",
            "$IMAXWORKERS",
            "$CCUTTREE",
            "$BTFREEAREATYPE",
            "$LBLFREEAREATYPE",
        ] {
            form.set_visible_var(var, !model.has_modules);
        }
        form.set_visible_var("$BTEDITFIELDS", false);
    }

    // Production chain -------------------------------------------------------------

    fn chain_index(&mut self) -> Option<&FactoryIndex> {
        if self.chain_index.is_none() {
            let loaded = self.loaded.as_ref()?;
            self.chain_index = Some(FactoryIndex::from_document(&loaded.document));
        }
        self.chain_index.as_ref()
    }

    /// `CREATETIERS` (49040): find the buildings again.
    fn create_tiers(&mut self) {
        if !self.is_factory() {
            return;
        }
        self.chain_index();
        if let (Some(index), Some(model)) = (self.chain_index.as_ref(), self.model.as_mut()) {
            let inputs = [model.inputs[0].guid.trim(), model.inputs[1].guid.trim()];
            model.tiers = chain_tiers(index, inputs, &chain_selection(model));
        }
    }

    fn draw_tiers(&self) {
        let Some(model) = self.model.as_ref().filter(|_| self.is_factory()) else {
            return;
        };
        for (position, (var, building)) in TIER_VARS.iter().zip(&model.tiers).enumerate() {
            let backdrop = match (position % 7, building.is_empty()) {
                (0, true) => DEFAULT_BACKDROP,
                (0, false) => "back_uncommon.bmp",
                (1 | 4, false) => DEFAULT_BACKDROP,
                _ => "back_factory_d.bmp",
            };
            if !building.is_empty() {
                self.icons().set_png(&self.form, var, building, backdrop);
                continue;
            }
            // Nobody makes it: tier 1 shows the good, which is no building.
            let good = match position % 7 {
                0 => model.inputs[position / 7].guid.as_str(),
                _ => "",
            };
            self.icons().set_png(&self.form, var, good, backdrop);
            self.form.set_text(var, "");
            self.form.update_tip(var, "");
        }
    }

    /// `PC_CHOOSE_DOUBLE` (72262) and the buttons behind it (72509): another
    /// building that makes the same good.
    fn choose_producer(&mut self, var: &str) {
        let building = self.form.text(var).trim().to_owned();
        let producers = self
            .chain_index()
            .and_then(|index| {
                index
                    .outputs
                    .values()
                    .find(|producers| producers.contains(&building))
            })
            .filter(|producers| producers.len() > 1)
            .cloned();
        let Some(producers) = producers else {
            return;
        };
        let mut picked = self.picker_seam.picked.take();
        if picked.is_none() {
            // QUICKLOAD "#_tChoose" shows two folders with the same buildings.
            let root = crate::paths::home(&self.resources).join("EditorFiles");
            let list: String = producers
                .iter()
                .map(|guid| format!("{guid} [{}].xml\r\n", self.texts.text_for_id(guid)))
                .collect();
            for folder in ["_tChooseOriginal", "_tChooseMODs"] {
                let folder = root.join(folder);
                if let Err(error) = std::fs::create_dir_all(&folder)
                    .and_then(|()| std::fs::write(folder.join("xml.List"), &list))
                {
                    self.warn(&format!("{}: {error}", folder.display()));
                    return;
                }
            }
            let mut request = QuickRequest::new("#_tChoose", 1);
            request.editor_files = Some(&root);
            picked = self.quick_load(&request).into_iter().next();
        }
        if let Some(picked) = picked {
            self.icons()
                .set_png(&self.form, var, &picked, DEFAULT_BACKDROP);
        }
    }

    /// `FIXMAINFACTORY` (49303)
    fn fix_main_factory(&mut self) {
        let handle = self.handles_main_factory();
        self.chain_index();
        let (Some(index), Some(model)) = (self.chain_index.as_ref(), self.model.as_mut()) else {
            return;
        };
        if let Some(main) = fix_main_factory(&model.output.guid, &model.guid, index, handle) {
            model.main_factory = main;
            self.form.set_checked("$MAINFACTORYCHECK", main);
        }
    }

    // Participants and regions -------------------------------------------------------

    /// `UPDATEPARTICIPANT` (48264) with `$CPARTICIPANTSQUICK`: triggers,
    /// workforce, menu and region of the participant. Changes the model only.
    fn quick_edit(&mut self, index: usize) {
        if !self.form.is_checked("$CPARTICIPANTSQUICK") {
            return;
        }
        let participant = PARTICIPANT_ARCHETYPES
            .get(index)
            .and_then(|name| participant_for_key(name));
        let (Some(model), Some(participant)) = (self.model.as_mut(), participant) else {
            return;
        };
        let residents = participant.residents.to_string();
        let target = TriggerTarget {
            label: self.texts.text_for_id(&residents),
            amount: "1".to_owned(),
            guid: residents,
        };
        model.trigger.mode = TriggerMode::Population;
        model.trigger.unhide_population = target.clone();
        model.trigger.unlock_population = target;
        model.maintenance[1].guid = participant.workforce.to_string();
        model.build_menu_rows = vec![menu_panel::row(
            &participant.quick_build_menu.to_string(),
            &participant.quick_product.to_string(),
            InsertMode::Before,
            1,
            &self.texts,
            self.lang,
        )];
        model.regions = [false; 4];
        model.regions[participant.quick_region as usize] = true;
    }

    /// `CONVERTREGION` (57765): workforce and goods of the ticked region. The
    /// button does nothing in the original Farm editor, because an empty case
    /// stands before it (71889).
    fn convert_region(&mut self) {
        let workforce: Vec<String> = self
            .resources
            .editor_files
            .as_deref()
            .map(|files| crate::picker_support::list_cache_entries_in(files, "_lWorkforce"))
            .unwrap_or_default()
            .into_iter()
            .map(|entry| entry.guid)
            .collect();
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let region = model.region_string();
        if self.kind == BuildingKind::Farm {
            model.convert_farm_buildings(&region);
        }
        let old = [0, 1].map(|slot: usize| model.maintenance[slot].guid.clone());
        let mut shown = None;
        for (slot, old) in old.iter().enumerate() {
            let (guid, participant) = workforce_for_region(old, &region, &workforce);
            if let Some(index) = participant {
                self.quick_edit(index);
                shown = Some(index);
            }
            let Some(model) = self.model.as_mut() else {
                return;
            };
            if participant.is_some() && guid != *old {
                model.participant_index = participant;
            }
            if guid.is_empty() {
                model.maintenance[slot].amount.clear();
            }
            model.maintenance[slot].guid = guid;
        }
        if let Some(model) = self.model.as_mut() {
            model.convert_materials();
        }
        self.create_tiers();
        self.sync_form_from_model();
        if let Some(index) = shown {
            self.show_participant(index);
        }
    }

    // Events -------------------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.dispatch_model_viewer(event)
            || self.dispatch_help(event)
            || self.history_event(&event)
        {
            return;
        }
        // The window of a key event is the control with the focus.
        if let UiEvent::Key { vk, ctrl, .. } = event {
            self.handle_key(vk, ctrl);
            return;
        }
        if event.window() == self.extras.hwnd as isize {
            self.handle_extras_event(event);
            return;
        }
        if event.window() != self.form.hwnd as isize {
            return;
        }
        if self.with_panel(|panel, host| panel.event(&event, host)) {
            self.read_form();
            return;
        }
        match event {
            UiEvent::Close { .. } => {
                self.save_quick_state();
                self.quit = true;
            }
            UiEvent::Destroyed { .. } => self.quit = true,
            UiEvent::Command { id, code, .. } => self.handle_command(id, code),
            UiEvent::MenuCommand { id, .. } => self.handle_menu_command(id),
            UiEvent::ContextMenu { target, .. } => self.handle_right_click(target),
            UiEvent::AltClick { target, .. } => {
                if let Some(guid) = alt_click(&self.form, self.loaded.as_ref(), target) {
                    self.load_search_result_guid(&guid);
                }
            }
            _ => {}
        }
    }

    /// The model viewer closes with its own button or `Esc`.
    fn dispatch_model_viewer(&mut self, event: UiEvent) -> bool {
        let Some(viewer) = self.model_viewer.as_mut() else {
            return false;
        };
        let escape = matches!(event, UiEvent::Key { vk: 0x1B, .. });
        if event.window() != viewer.hwnd() as isize && !escape {
            return false;
        }
        if viewer.handle_event(event) || viewer.is_closed() {
            self.model_viewer = None;
            self.show_viewer_button();
        }
        true
    }

    fn dispatch_help(&mut self, event: UiEvent) -> bool {
        let Some(panel) = self.help_panel.as_mut() else {
            return false;
        };
        let escape = panel.is_visible() && matches!(event, UiEvent::Key { vk: 0x1B, .. });
        if event.window() != panel.hwnd() as isize && !escape {
            return false;
        }
        let command = if escape {
            Some(HtmlCommand::Hide)
        } else {
            panel.handle_event(event)
        };
        if matches!(command, Some(HtmlCommand::Website)) {
            let _ = panel.open_website();
        }
        if (matches!(command, Some(HtmlCommand::Hide))
            || matches!(event, UiEvent::Destroyed { .. }))
            && let Some(panel) = self.help_panel.take()
        {
            panel.close();
        }
        true
    }

    /// `INFOBOX($TAG)` (68268)
    fn open_help(&mut self, anchor: &str) {
        if self.help_panel.is_none() {
            let options = HtmlPanelOptions {
                lang: self.lang,
                ..HtmlPanelOptions::default()
            };
            match HtmlPanel::open(options, &self.resources) {
                Ok(panel) => self.help_panel = Some(panel),
                Err(error) => {
                    self.warn(&error);
                    return;
                }
            }
        }
        if let Some(panel) = self.help_panel.as_mut() {
            panel.info_box(anchor);
        }
    }

    /// `$FACTORYEXGUI`: incidents.
    fn handle_extras_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { .. } => self.hide_extras(),
            // The tab control
            UiEvent::Notify { id, .. } if self.extras.kind_by_control_id(id) == Some(Kind::Tab) => {
                self.extras.sync_tab_from_control(id);
            }
            UiEvent::Command { id, code, .. } => match self.extras.var_by_control_id(id) {
                Some("$BTCLOSEEX") if code == 0 => self.hide_extras(),
                Some(var) if code == EN_CHANGE => {
                    let value = self.extras.text(var);
                    if let Some(model) = self.model.as_mut() {
                        model.commit_var(var, &value, false);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn show_extras(&mut self) {
        self.extras_block = Some(ModalDesaturation::on(self.form.hwnd, &self.resources));
        self.extras.show();
    }

    fn hide_extras(&mut self) {
        self.extras_block = None;
        self.extras.hide();
        self.form.foreground();
    }

    /// `CHECKKEYBOARD` (52123)
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            // The key shows the building itself, the button the chosen model.
            0x76 /* F7 */ => self.toggle_model_viewer("$IGUID"),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    /// `GUIHANDLERCLICK` (52394) and the menus of two buttons.
    fn handle_right_click(&mut self, target: isize) {
        let Some(var) = self.form.var_by_hwnd(target as HWND) else {
            return;
        };
        if matches!(var, "$BTFINDERCUR" | "$DEFTOOLS") {
            if let Some(command) = self.form.show_menu_at(var, true) {
                self.handle_menu_command(command);
            }
            return;
        }
        if right_click(&self.form, &self.icons(), self.appmode(), target).is_empty() {
            return;
        }
        self.read_form();
        if var == "$BTTIER0" {
            self.draw_pictures();
        } else if var.starts_with("$BTTIER1") {
            // 72362
            self.create_tiers();
            self.draw_tiers();
        }
    }

    fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_HIST_DEL" => self.clear_history(),
            "$M_HIST_SHOW" => self.choose_from_history(),
            "$M_DEFCOMPOSE" | "$M_DEFMODMAN" => {
                let mods = self.tools().open_mod_tools_dialog(var == "$M_DEFMODMAN");
                save_tools::pick_up_mods(
                    &self.resources,
                    self.lang,
                    &mods,
                    self.loaded.as_mut(),
                    &mut self.texts,
                );
                self.chain_index = None;
            }
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => self.request_editor(EditorKind::WorldMap),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            // 58463
            "$M_IGNOREMODS" => {
                if self.tools().open_ignore_mods() {
                    self.with_panel(|panel, host| panel.reload(host));
                }
            }
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => {}
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if self.form.kind_by_control_id(id) == Some(Kind::Tab) {
            return;
        }
        if self.trigger_command(var, code) {
            return;
        }
        match code {
            EN_CHANGE => {
                let value = self.form.text(var);
                if let Some(model) = self.model.as_mut() {
                    model.commit_var(var, &value, false);
                }
            }
            CBN_SELCHANGE => self.handle_combo(var),
            0 => self.click(var),
            _ => {}
        }
    }

    /// The trigger panel (`CHECKTRIGGERRADIO` 52262).
    fn trigger_command(&mut self, var: &str, code: u16) -> bool {
        let guid = self.form.text("$IGUID");
        let state = crate::trigger_panel::read(&self.form);
        let new = crate::trigger_panel::TriggerPanel {
            form: &self.form,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            seam: &mut self.picker_seam,
            guid: &guid,
            scope: AssetPoolScope::Default,
        }
        .command(var, code, &state);
        let Some(new) = new else {
            return false;
        };
        if let Some(model) = self.model.as_mut() {
            model.trigger = new;
        }
        true
    }

    fn handle_combo(&mut self, var: &str) {
        self.read_form();
        match var {
            "$CBPARTICIPANTS" => {
                if let Some(index) = self.form.combo_selected(var) {
                    self.quick_edit(index);
                    self.sync_form_from_model();
                }
            }
            // UPDATEFERTILITY
            "$CBFERTILITY" => {
                let index = self.form.combo_selected(var).unwrap_or(0);
                let guid = self.fertility_items.get(index).map_or("", |item| &item.0);
                self.form.set_text("$IFERTILITYGUID", guid);
                self.read_form();
            }
            // UPDATEDECALOPTION (67449)
            "$CBTERRAINTYPE" => {
                let chosen = self.form.combo_selected(var).unwrap_or(0) > 0;
                self.form.set_enabled_var("$CADDDECAL", chosen);
            }
            _ => {}
        }
    }

    /// A click on `var`: the action, then the model takes over the controls.
    fn click(&mut self, var: &str) {
        self.read_form();
        self.handle_click(var);
        self.read_form();
    }

    fn handle_click(&mut self, var: &str) {
        let form = &self.form;
        match var {
            "$DEFEXPORT" => self.export(),
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => form.minimize(),
            "$BTEXTRAS" => self.show_extras(),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.request_editor(self.editor_kind());
                }
            }
            "$BTGETFRESHGUID" => self.new_object(),
            "$BTFRESHPRODCHAIN" => {
                if let Some(guid) = self.free_guid(&[]) {
                    self.show_chain_guid(&guid);
                }
            }
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" if self.is_factory() => self.open_help("#factoryeditor"),
            "$BTHELP" => self.open_help("#farmeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targets"),
            "$BTHELPBUILDMENU" => self.open_help("#buildmenu"),
            "$BTINFOREGION" => self.open_help("#Region"),
            "$BTONLINEHELPBUILDMENU" => {
                let _ = crate::html_ui::show_video(ONLINE_BUILD_MENU_URL);
            }
            "$BTFINDER" => {
                if let Err(error) = crate::app::open_external_xml_editor(form.hwnd, &self.resources)
                {
                    self.warn(&error);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFTOOLS" => {
                if let Some(command) = form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTSHOWMYITEMS" => self.show_related_items(),

            "$BTPEEK" => self.peek_target_list(),
            "$BTTARGETCLEAR" => form.listview_clear("$LTARGETLIST"),
            "$BTTARGETDEL" => form.listview_delete_selected("$LTARGETLIST"),
            "$BTTARGETDEF" => {
                let files = self.resources.editor_files.as_deref();
                let rows = effect_rows_for(files, &self.last_guid, &self.texts, self.lang);
                self.show_effects(&rows);
            }
            "$BTADDTARGETGROUP" => {
                for guid in self.quick_load(&QuickRequest::new("#_lEffects", -1).multi()) {
                    let row = [self.text_for(&guid), guid];
                    self.form.listview_add_row("$LTARGETLIST", &row);
                }
            }

            "$CHASMODULES" | "$CHASRANGE" => self.show_farm_area(),
            "$CMODERATE" | "$CCOLONY01" | "$CARCTIC" | "$CAFRICA" | "$BTCONVERTREGION" => {
                self.convert_region();
            }

            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => {
                let file = if self.is_factory() {
                    "factory_ids.cache"
                } else {
                    "farm_ids.cache"
                };
                self.pick_from_cache(var, "ID", file);
            }
            "$BTFREEAREATYPE" => self.pick_from_cache(var, "Type", "freeAreaTypes.cache"),
            "$BTCHOOSEINFLUENCECOSTTYPE" => self.pick_influence_cost_type(),
            "$BTMODEL" => {
                let current = form.text("$IMODELGUID");
                let picked = pick_model(
                    &mut self.picker_seam,
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    Some(current.as_str()).filter(|guid| !guid.is_empty()),
                );
                if let Some(guid) = picked {
                    self.form.set_text("$BTMODEL", &self.text_for(&guid));
                    self.form.set_text("$IMODELGUID", &guid);
                    self.form.update_tip("$BTMODEL", &guid);
                }
            }
            "$BTMODELDEF" => {
                form.set_text("$BTMODEL", &self.text_for(&self.last_guid));
                form.set_text("$IMODELGUID", &self.last_guid);
            }
            "$BTMODELVIEW" => self.toggle_model_viewer("$IMODELGUID"),
            "$BTSOUND" => {
                if let Some(guid) = self.pick_one("#_tFarms;#_tFactories", 1) {
                    self.form.set_text("$BTSOUND", &self.text_for(&guid));
                    self.form.set_text("$ISOUNDGUID", &guid);
                }
            }
            "$BTSOUNDDEF" => {
                form.set_text("$BTSOUND", &self.text_for(&self.last_guid));
                form.set_text("$ISOUNDGUID", &self.last_guid);
            }

            "$BTBOOSTER" => self.pick_booster(),
            "$BTOBJFERTI" => {
                if ctrl_pressed() {
                    form.set_text("$BTOBJFERTI", "---");
                    form.set_text("$IOBJFERTIGUID", "");
                } else if let Some(guid) = self.pick_one("_tFertiFactory", 1) {
                    self.form.set_text("$BTOBJFERTI", &self.text_for(&guid));
                    self.form.set_text("$IOBJFERTIGUID", &guid);
                }
            }
            "$BTMODULE" => {
                if let Some(guid) = self.pick_one("#_tFarmfields", 1) {
                    self.form.set_text("$BTMODULE", &self.text_for(&guid));
                    self.form.set_text("$IMODULEGUID", &guid);
                }
            }
            "$BTCLONEFARMFIELD" => self.open_clone_farm_field_dialog(),
            "$BTFERTILITYEDITOR" => self.tools().open_fertility_dialog(),

            "$BTMAINTENANCE1" => {
                self.pick_good(
                    var,
                    "$IMAINTENANCEGUID1",
                    -5,
                    &[("$IMAINTENANCEAMOUNT1", "25")],
                );
            }
            "$BTMAINTENANCE2" => {
                self.pick_good(
                    var,
                    "$IMAINTENANCEGUID2",
                    -8,
                    &[("$IMAINTENANCEAMOUNT2", "250")],
                );
            }
            "$BTTIER0" => self.pick_output(),
            "$BTTIER1_1" | "$BTTIER1_2" => self.pick_input(var),
            _ if var.starts_with("$BTTIER") => self.choose_producer(var),
            _ => {
                if let Some(number) = var.strip_prefix("$BTINGREDIENT") {
                    let amount = format!("$IAMOUNT{number}");
                    let guid = format!("$IINGREDIENTGUID{number}");
                    self.pick_good(var, &guid, -3, &[(&amount, "10")]);
                }
            }
        }
    }

    // Pickers ------------------------------------------------------------------------

    /// Choose a good for the button `var`. Amounts that read as 0 get a start
    /// value (66812-66874).
    fn pick_good(
        &mut self,
        var: &str,
        guid_var: &str,
        tag: i32,
        amounts: &[(&str, &str)],
    ) -> Option<String> {
        let guid = self.pick_one("#_pProducts", tag)?;
        self.icons()
            .set_png(&self.form, var, &guid, DEFAULT_BACKDROP);
        self.form.set_text(guid_var, &guid);
        for (amount, start) in amounts {
            if autoit_int(&self.form.text(amount)) == 0 {
                self.form.set_text(amount, start);
            }
        }
        Some(guid)
    }

    /// 71978 / 72537: the building takes the icon of its good.
    fn pick_output(&mut self) {
        let amounts = [("$IOUTPUTAMOUNT", "1"), ("$IOUTPUTMAX", "5")];
        let Some(guid) = self.pick_good("$BTTIER0", "$IOUTPUTGUID", 2, &amounts) else {
            return;
        };
        if let Some(icon) = self.icons().icon_file(&guid) {
            self.current_icon = Some(icon.to_string_lossy().into_owned());
            self.show_icon();
        }
        self.read_form();
        self.fix_main_factory();
    }

    /// 72472-72508
    fn pick_input(&mut self, var: &str) {
        if shift_pressed() {
            self.choose_producer(var);
            return;
        }
        let number = var.trim_start_matches("$BTTIER1_");
        let picked = self.pick_good(
            var,
            &format!("$IINPUTGUID{number}"),
            1,
            &[
                (&format!("$IINPUTAMOUNT{number}"), "1"),
                (&format!("$IINPUTMAX{number}"), "5"),
            ],
        );
        if picked.is_some() {
            self.read_form();
            self.create_tiers();
            self.draw_tiers();
        }
    }

    /// 71903
    fn pick_booster(&mut self) {
        if ctrl_pressed() {
            self.form.set_text("$IBOOSTERTYPE", "");
            self.form.set_text("$BTBOOSTER", "---");
            self.form.set_text("$IBOOSTERGUID", "");
            return;
        }
        let Some(guid) = self.pick_one("_tBuffFactory", 1) else {
            return;
        };
        let name = self.text_for(&guid);
        let lower = name.to_lowercase();
        if lower.contains("tra") {
            self.form.set_text("$IBOOSTERTYPE", "Tractor");
        } else if lower.contains("silo") {
            self.form.set_text("$IBOOSTERTYPE", "Silo");
        }
        self.form.set_text("$BTBOOSTER", &name);
        self.form.set_text("$IBOOSTERGUID", &guid);
    }

    fn pick_from_cache(&mut self, var: &str, title: &str, file: &str) {
        let picked = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            title,
            &translate(self.lang, "Choose"),
            file,
            0,
            0,
        );
        if let Some(value) = picked {
            self.form.set_text(var, &value);
        }
    }

    fn pick_influence_cost_type(&mut self) {
        let picked = self.picker_seam.picked.take().or_else(|| {
            self.tools()
                .choose(&Choice {
                    title: &translate(self.lang, "Influence Cost Type"),
                    subtitle: "",
                    entries: &INFLUENCE_COST_TYPES.map(str::to_owned),
                    numsel: 1,
                    checkboxes: 0,
                    width: 200,
                    height: 500,
                    sort: false,
                    regions: false,
                })?
                .into_iter()
                .next()
        });
        if let Some(value) = picked.filter(|value| !value.is_empty()) {
            self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &value);
        }
    }

    /// `$CURRENTICON` as a file.
    fn current_icon_path(&self) -> Option<String> {
        let icon = match (&self.current_icon, &self.model) {
            (Some(icon), _) => icon,
            (None, Some(model)) => &model.icon_filename,
            (None, None) => return None,
        };
        crate::iteminfo_ui::resolve_icon_path(&self.resources, icon)
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// `GETITEMIMAGE` (43645)
    fn open_icon_chooser_dialog(&mut self) {
        let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
        let current = self.current_icon_path();
        let options = crate::icon_ui::IconChooserOptions {
            current_icon: current.as_deref(),
            ctrl_pressed: ctrl_pressed(),
            modgraphics_dir: Some(modgraphics.as_path()),
            pick_file: None,
            background: None,
        };
        let chosen =
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options);
        if let Some(path) = chosen {
            self.current_icon = Some(path.replace('/', "\\"));
            self.show_icon();
        }
    }

    /// `CLONEFARMFIELD` (57950)
    fn open_clone_farm_field_dialog(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let layout = crate::app::export_layout(&root, &modtool_author(&self.resources));
        let mut options = crate::clonefarmfield_ui::CloneFarmFieldOptions::new(layout);
        options.regions = chain_selection(model).regions;
        if let Some(loaded) = &self.loaded {
            options.used_guids = loaded
                .catalog
                .assets
                .iter()
                .map(|asset| asset.guid.clone())
                .collect();
        }
        let result = crate::clonefarmfield_ui::open_clone_farm_field(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        );
        if let Some(field) = result {
            self.texts.insert(&field.new_guid, &field.display_name);
            if let Some(loaded) = self.loaded.as_mut() {
                loaded.refresh_mods();
            }
            // 58013
            self.form.set_text("$BTMODULE", &field.display_name);
            self.form.set_text("$IMODULEGUID", &field.new_guid);
        }
    }

    // Model viewer ---------------------------------------------------------------------

    fn viewer_options(&self, var: &str) -> ModelViewerOptions {
        let guid = self.form.text(var);
        let options =
            ModelViewerOptions::for_model_guid(self.lang, guid.trim()).with_parent(self.form.hwnd);
        match self.resources.modtool_dir.clone() {
            Some(dir) => options.with_app_dir(dir),
            None => options,
        }
    }

    fn show_viewer_button(&self) {
        let picture = model_viewer_button_image(self.model_viewer.is_some());
        self.form
            .set_image("$BTMODELVIEW", &self.resources, picture);
    }

    /// `MODELVIEWER(…, 1)`: open or close the viewer for the GUID in `var`.
    fn toggle_model_viewer(&mut self, var: &str) {
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        } else {
            match open_model_viewer(&self.resources, &self.viewer_options(var)) {
                Ok(viewer) => self.model_viewer = viewer,
                Err(error) => self.warn(&error.to_string()),
            }
        }
        self.show_viewer_button();
    }

    // Other objects ----------------------------------------------------------------------

    /// `CREATEABOUTGUI` (65472)
    fn open_about_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options = crate::settings_ui::AboutOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
        );
        match crate::settings_ui::open_about(options) {
            Ok(outcome) => {
                let restart = crate::app::apply_about_outcome(&self.resources, &outcome, |text| {
                    self.warn(text);
                });
                if restart {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => self.warn(&error.to_string()),
        }
    }

    /// `FILTERXML` (70818)
    fn open_xml_search_dialog(&mut self) {
        let dir = self.tools().tool_sandbox_root().join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options = crate::search_ui::FilterXmlOptions::new(
                &presets,
                &backup,
                self.loaded.as_ref(),
                &self.texts,
            );
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => self.import_object(),
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    fn show_related_items(&mut self) {
        let guid = self.form.text("$IGUID");
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        if let Some(chosen) = crate::related::choose(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            loaded,
            &self.texts,
            &guid,
            crate::related::Relation::Items,
        ) {
            self.load_search_result_guid(&chosen);
        }
    }

    /// `LOADOBJECT` (72105)
    fn load_search_result_guid(&mut self, guid: &str) {
        let current = self.editor_kind();
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            current,
        ) {
            LoadTarget::Here(index) => self.load_record(index, false),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// `IMPORTOBJECT` (49386)
    fn import_object(&mut self) {
        let appmode = self.appmode();
        let outcome = crate::app::pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            appmode,
        );
        match outcome {
            Ok(text) => {
                if let Some(guid) = text.and_then(|text| crate::app::parse_import_guid(&text)) {
                    self.load_search_result_guid(&guid);
                }
            }
            Err(error) => self.warn(&error),
        }
    }

    /// `$BTPEEK` (66897): what the chosen target lists contain.
    fn peek_target_list(&mut self) {
        let rows = crate::app::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty() || crate::app::capture_peek_rows(&mut self.picker_seam, &rows) {
            return;
        }
        crate::effectlist_ui::peek_list_rows(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            &rows,
            self.resources.editor_files.as_deref(),
        );
    }

    /// Open another editor, or this one again.
    fn request_editor(&mut self, editor: EditorKind) {
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// 71950 / 72446: a copy with a new GUID and, in the Factory editor, a new
    /// production chain.
    fn new_object(&mut self) {
        let name = ask_value(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &translate(self.lang, "New object:"),
            &self.form.text("$INAME"),
            false,
        );
        let (Some(name), Some(guid)) = (name, self.free_guid(&[])) else {
            return;
        };
        self.form.set_text("$INAME", &name);
        self.show_guid(&guid);
        if self.is_factory() {
            self.form.set_checked("$MAINFACTORYCHECK", false);
            if let Some(chain) = self.free_guid(&[&guid]) {
                self.show_chain_guid(&chain);
            }
        }
        set_rows_mode(&self.form, InsertMode::Before, self.lang);
        if let Some(model) = self.model.as_mut() {
            model.cloned = true;
        }
    }

    /// `$BTRELOAD`: the loaded object again, without the changes.
    fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        let record = self
            .loaded
            .as_ref()
            .and_then(|loaded| loaded.find_object(&self.last_guid));
        if let Some(record) = record {
            self.load_record(record, false);
        }
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    fn switch_language(&mut self) {
        let chosen =
            crate::language_ui::choose_language(self.form.hwnd, self.lang, &self.resources);
        if let Some(lang) = chosen {
            self.save_quick_state();
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }

    // Quick files ------------------------------------------------------------------------

    fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        crate::app::quick_workspace(&self.resources, self.quick_root_override.as_deref())
    }

    /// Not for runs that only write a report or an export.
    fn quick_wiring_enabled(&self) -> bool {
        self.quick_root_override.is_some()
            || (self.opts.auto_close_ms.is_none()
                && !self.opts.exit_after_bind
                && self.opts.dump_report.is_none()
                && self.opts.auto_save.is_none()
                && !self.opts.no_load)
    }

    fn quick_kind(&self) -> crate::quicksave::QuickSaveKind {
        match self.kind {
            BuildingKind::Farm => crate::quicksave::QuickSaveKind::Farm,
            BuildingKind::Factory => crate::quicksave::QuickSaveKind::Factory,
        }
    }

    /// `DEFSAVE` (72056)
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) =
            crate::app::save_form_quick_compat(&self.form, &workspace, self.quick_kind(), icon)
        {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD` (72073)
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let Some(report) = crate::app::restore_quick(&self.form, &workspace, self.quick_kind())
        else {
            return;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.current_icon = Some(icon);
        }
        self.read_form();
        self.with_panel(|panel, host| panel.restored(host));
        self.sync_form_from_model();
    }

    // Build menu -------------------------------------------------------------------------

    fn with_panel<R>(&mut self, action: impl FnOnce(&mut MenuPanel, &mut PanelHost<'_>) -> R) -> R {
        let object = self.panel_object();
        action(
            &mut self.menu_panel,
            &mut PanelHost {
                form: &self.form,
                lang: self.lang,
                resources: &self.resources,
                loaded: self.loaded.as_mut(),
                texts: &mut self.texts,
                allocator: self.allocator.as_ref(),
                seam: &mut self.picker_seam,
                object,
            },
        )
    }

    fn panel_object(&self) -> PanelObject {
        let Some(model) = self.model.as_ref() else {
            return PanelObject::default();
        };
        PanelObject {
            guid: model.guid.clone(),
            name: model.name.clone(),
            icon: self
                .current_icon
                .clone()
                .unwrap_or_else(|| model.icon_filename.clone()),
            chain: self.is_factory().then(|| model.chain_guid.clone()),
            regions: model.regions,
            triggers: model.trigger.clone(),
        }
    }

    // Saving -----------------------------------------------------------------------------

    /// `SAVEFARM` (54004) and `SAVEFACTORY7` (53413) with the `CREATEMOD`
    /// window.
    fn export(&mut self) {
        self.read_form();
        self.fix_main_factory();
        if !self.save_checks() {
            return;
        }
        let text = if self.is_factory() {
            "preparing asset..."
        } else {
            "Saving..."
        };
        status(&translate(self.lang, text), 0);
        let busy = (self.is_factory() && self.opts.auto_save.is_none())
            .then(|| self.tools().busy(&translate(self.lang, "Preparing...")))
            .flatten();
        let wait = WaitCursor::new();
        let built = self.build_export_bundle().and_then(|bundle| {
            let request = self.create_mod_request_from_bundle(&bundle)?;
            Ok((bundle, request))
        });
        drop(wait);
        drop(busy);
        let (bundle, request) = match built {
            Ok(built) => built,
            Err(error) => {
                status("", 0);
                if self.opts.auto_save.is_none() {
                    self.warn(&format!("Export failed: {error}"));
                }
                return;
            }
        };
        self.last_create_request = Some(request.clone());
        if let Some(path) = self.opts.auto_save.clone() {
            let result = std::fs::write(&path, bundle.output.as_bytes());
            let outcome = match result {
                Ok(()) => format!(
                    "export_ok: true\nexport_is_new: {}\nexport_notes: {:?}\n",
                    is_own(&bundle.model.guid),
                    bundle.notes
                ),
                Err(error) => format!("export_ok: false\nexport_error: {error}\n"),
            };
            self.export_status = Some(format!("export_path: {}\n{outcome}", path.display()));
            return;
        }
        let Some(result) = crate::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) else {
            status("", 0);
            self.export_status = Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            return;
        };
        self.export_status = Some(crate::app::create_mod_export_status(&result));
        let app_root = request.export.layout.app_dir().to_path_buf();
        let model = &bundle.model;
        let kind = self.editor_kind();
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &mut self.texts,
            &result,
            &SavedMod {
                kind,
                guid: &model.guid,
                name: &model.name,
                description_guid: &model.description_guid,
                description: &model.description,
            },
        );
        // 53482: a chain has the name of its good.
        if let Some(chain) = &bundle.chain_guid {
            self.texts.insert(chain, &model.output_name);
        }
        self.chain_index = None;
        if self.form.listview_count("$LBUILDMENULIST") > 0 {
            self.form.listview_select("$LBUILDMENULIST", 0);
        }
        self.with_panel(|panel, host| panel.reload(host));
    }

    /// `PERFORMSAVECHECKS` (53991), and a farm needs a model (54011).
    fn save_checks(&mut self) -> bool {
        let Some(model) = self.model.as_mut() else {
            return false;
        };
        if save_tools::fill_empty_triggers(&mut model.trigger, &self.texts) {
            crate::trigger_panel::show(&self.form, &self.resources, &model.trigger);
        }
        if self.opts.auto_save.is_none()
            && !save_tools::check_consistency(
                self.form.hwnd,
                self.lang,
                &self.resources,
                [&model.maintenance[0].guid, &model.maintenance[1].guid],
                &model.region_string(),
            )
        {
            return false;
        }
        if !self.is_factory() && matches!(self.form.text("$IMODELGUID").trim(), "" | "0") {
            let text = translate(self.lang, "Please choose a model!");
            self.tools().info(&text, 0, crate::infomsg_ui::COL_BLUE);
            return false;
        }
        true
    }

    /// The `CREATEMOD` request of the current building, without its window.
    #[doc(hidden)]
    pub fn build_create_mod_request(&mut self) -> Result<CreateModRequest, String> {
        self.read_form();
        let bundle = self.build_export_bundle()?;
        let request = self.create_mod_request_from_bundle(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    #[doc(hidden)]
    pub fn test_last_create_request(&self) -> Option<&CreateModRequest> {
        self.last_create_request.as_ref()
    }

    /// GUIDs a mod needs besides the one of the object: a text GUID for a
    /// changed description (54020) and one for the production chain (53478).
    /// They stay in the window, so saving again uses them again.
    fn allocate_export_guids(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let chain = autoit_int(&model.chain_guid);
        let new_chain = needs_production_chain(self.kind, model)
            && (chain == 0 || chain == autoit_int(&model.guid));
        let new_text =
            model.description != model.baseline_description && !model.description_guid_allocated;
        let guid = model.guid.clone();
        if new_chain && let Some(free) = self.free_guid(&[&guid, &model.description_guid]) {
            self.show_chain_guid(&free);
        }
        let chain = self.form.text("$LBFRESHPRODCHAIN");
        if new_text && let Some(free) = self.free_guid(&[&guid, &chain]) {
            self.form.set_text("$IGUID_D", &free);
        }
        if let Some(model) = self.model.as_mut() {
            model.description_guid_allocated |= new_text;
        }
        self.read_form();
    }

    fn build_export_bundle(&mut self) -> Result<BuildingExportBundle, String> {
        self.allocate_export_guids();
        let model = self
            .model
            .clone()
            .ok_or_else(|| "No building is loaded.".to_owned())?;
        let loaded = self
            .loaded
            .as_ref()
            .ok_or_else(|| "assets.xml is not loaded".to_owned())?;
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let first = Settings::load(&app_root).map_or(true, |load| load.settings.modtool_first);
        let mut layout =
            BuildMenuLayout::new(app_root, crate::paths::game_mods_dir(&self.resources))
                .with_modtool_first(first);
        if let Some(res) = &self.resources.res_dir {
            layout = layout.with_res_dir(res);
        }
        let outputs = building_outputs(self.kind, &model, &layout, &self.texts)?;
        let author = modtool_author(&self.resources);
        let asset = building_asset(&model, loaded)?;
        let mut output = modops_wrapper(self.kind, &model.guid, &author, &asset);
        let append = |output: &mut String, xml: &str| {
            if let Some(end) = output.rfind("</ModOps>") {
                output.insert_str(end, xml);
            }
        };
        // Factory: chain, target lists, menu, triggers (53478); Farm: triggers
        // first (54073).
        if self.is_factory() {
            append(&mut output, &outputs.xml);
        }
        let mut collector = format!(
            "{} (object name);{} (description text);",
            model.guid, model.description_guid
        );
        if let Some(chain) = &outputs.chain_guid {
            collector.push_str(&format!("{chain} (production chain);"));
        }
        let (xml, mut notes, trigger_guids) = save_tools::append_export_triggers(
            &output,
            &ExportTriggers {
                guid: &model.guid,
                extra_guids: &[&model.description_guid, &model.chain_guid],
                state: &model.trigger,
                chain_guid: outputs.chain_guid.as_deref(),
                reset: true,
            },
            &self.texts,
            Some(loaded),
            &self.resources,
        )?;
        output = xml;
        collector.push_str(&trigger_guids);
        if !self.is_factory() {
            append(&mut output, &outputs.xml);
        }
        append(&mut output, &building_extras(self.kind, &model, loaded)?);

        let mut modtool_data = ModToolData {
            regions: Some(model.region_string()),
            effect_lists: model
                .effect_rows
                .iter()
                .map(|row| row[1].trim().to_owned())
                .filter(|guid| !guid.is_empty())
                .collect(),
            menu_string: outputs.menu_string,
            ..base_modtool_data(&author, trigger_output_state_from_ui(&model.trigger))
        };
        if self.is_factory() {
            // 48734, 48802
            let tier = |guid: &String| match guid.as_str() {
                "" => "0".to_owned(),
                guid => guid.to_owned(),
            };
            modtool_data.tiers = Some(model.tiers.iter().map(tier).collect());
            modtool_data.production_chain =
                Some(outputs.chain_guid.as_ref().unwrap_or(&model.guid).clone());
        }
        apply_export_modtool_block(
            &mut output,
            self.legacy_editor(),
            &modtool_data,
            &author,
            &mut notes,
        );
        notes.extend(crate::packaging::validate_export_modops(&output)?);
        Ok(BuildingExportBundle {
            model,
            output,
            modtool_data,
            author,
            collector,
            chain_guid: outputs.chain_guid,
            notes,
        })
    }

    fn legacy_editor(&self) -> LegacyEditor {
        match self.kind {
            BuildingKind::Farm => LegacyEditor::Farm,
            BuildingKind::Factory => LegacyEditor::Factory,
        }
    }

    fn create_mod_request_from_bundle(
        &self,
        bundle: &BuildingExportBundle,
    ) -> Result<CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let mut languages = LanguagesRequest::new(GameTextDictionary::new());
        if let Some(chain) = &bundle.chain_guid {
            // 53914: the text of a chain is the name of its good.
            languages.chain_guid.clone_from(chain);
            languages.output_guid.clone_from(&model.output.guid);
            languages
                .dictionary
                .add_text(&model.output.guid, &model.output_name);
        }
        if !self.is_factory() && is_own(&model.module_guid) {
            // 54364
            let name = self.text_for(&model.module_guid);
            languages
                .extra_entries
                .push((model.module_guid.clone(), name));
        }
        let mut export = ExportRequest::new(
            crate::app::export_layout(&app_root, &bundle.author),
            self.legacy_editor(),
            model.display_name().to_owned(),
            model.guid.clone(),
        )
        .with_description(model.description.clone(), model.description_guid.clone())
        .with_region(model.region_string())
        .with_save_xml(bundle.output.clone())
        .with_languages(languages);
        export.modtool = bundle.modtool_data.clone();
        export.icon_source = self
            .current_icon_path()
            .map(PathBuf::from)
            .filter(|path| path.is_file());
        let mut request = CreateModRequest::new(export);
        request.collector.clone_from(&bundle.collector);
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        crate::app::attach_export_model(
            &mut request,
            &self.resources,
            &app_root,
            model.terrain_index > 0,
        );
        Ok(request)
    }

    // Report and tests -------------------------------------------------------------------

    fn write_report(&mut self) {
        if self.report_written {
            return;
        }
        let Some(path) = self.opts.dump_report.clone() else {
            self.report_written = true;
            return;
        };
        self.report_written = true;
        let mut out = String::new();
        out.push_str("ModTool native Win32 GUI inspection report\n");
        out.push_str("runtime: Rust + windows-sys (Win32 FFI), no AutoIt/.NET/egui\n");
        out.push_str(&format!(
            "editor: {} ({:?})\n",
            self.kind.label(),
            self.kind
        ));
        out.push_str(&format!("window_title: {APP_TITLE}\n"));
        out.push_str(&format!("language: {:?}\n", self.lang));
        out.push_str(&format!("assets_loaded: {}\n", self.loaded.is_some()));
        if let Some(loaded) = &self.loaded {
            out.push_str(&format!("assets_file: {}\n", loaded.path.display()));
            out.push_str(&format!(
                "catalog_assets: {}\n",
                loaded.catalog.assets.len()
            ));
            out.push_str(&format!("dom_nodes: {}\n", loaded.node_count));
            out.push_str(&format!("load_ms: {}\n", loaded.load_duration.as_millis()));
        }
        out.push_str(&format!("texts_entries: {}\n", self.texts.len()));
        for (label, form) in [("main", &self.form), ("extras", &self.extras)] {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            let mut client: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetWindowRect(form.hwnd, &mut rect);
                GetClientRect(form.hwnd, &mut client);
            }
            let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
            let exstyle = unsafe {
                GetWindowLongPtrW(
                    form.hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE,
                ) as u32
            };
            out.push_str(&format!(
                "{label}_window: rect=({}, {}, {}, {}) client={}x{} style=0x{style:08X} exstyle=0x{exstyle:08X} visible={}\n",
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                client.right - client.left,
                client.bottom - client.top,
                form.is_visible()
            ));
            let children = crate::native::inspect::children(form.hwnd);
            out.push_str(&format!("{label}_child_windows: {}\n", children.len()));
            let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
            for child in &children {
                *by_class.entry(child.class.clone()).or_default() += 1;
            }
            out.push_str(&format!("{label}_classes: {by_class:?}\n"));
            out.push_str(&format!(
                "\n# {label} native controls (HWND order, with AutoIt instance/source line)\n"
            ));
            for child in &children {
                let id = child.id as u32;
                let var = form.var_by_control_id(id).unwrap_or("");
                let instance = form.instance_by_control_id(id).unwrap_or("");
                let text = unsafe {
                    let hwnd = child.hwnd as HWND;
                    let len =
                        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd);
                    let mut buffer = vec![0u16; len.max(0) as usize + 1];
                    let copied = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                        hwnd,
                        buffer.as_mut_ptr(),
                        buffer.len() as i32,
                    );
                    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
                };
                let font = crate::native::inspect::font_face(child.hwnd as HWND)
                    .map(|(face, height)| format!("{face} {height}"))
                    .unwrap_or_default();
                let visible = unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(child.hwnd as HWND)
                        != 0
                };
                out.push_str(&format!(
                    "{instance}\t{var}\tclass={}\tid={}\tstyle=0x{:08X}\trect=({},{},{},{})\tvisible={}\ttext={:?}\tfont={:?}\n",
                    child.class, child.id, child.style, child.rect.0, child.rect.1, child.rect.2, child.rect.3, visible, text, font
                ));
            }
            if label == "extras" {
                out.push_str(&format!(
                    "extras_tab_items: {} pages: {} selected: {:?} visible_pages: {:?}\n",
                    form.tab_item_count("$TABFACTORYEXTRA"),
                    form.tab_page_count("$TABFACTORYEXTRA"),
                    form.tab_selected("$TABFACTORYEXTRA"),
                    (0..form.tab_page_count("$TABFACTORYEXTRA"))
                        .map(|page| form.tab_page_visible("$TABFACTORYEXTRA", page))
                        .collect::<Vec<_>>()
                ));
            }
        }
        if let Some(model) = &self.model {
            out.push_str("\n# bound editor model\n");
            out.push_str(&format!("guid: {}\n", model.guid));
            out.push_str(&format!("name: {}\n", model.name));
            out.push_str(&format!("description: {}\n", model.description));
            out.push_str(&format!("description_guid: {}\n", model.description_guid));
            out.push_str(&format!("template: {}\n", model.template));
            out.push_str(&format!("object_id: {}\n", model.object_id));
            out.push_str(&format!("icon_filename: {}\n", model.icon_filename));
            out.push_str(&format!("model_filename: {}\n", model.model_filename));
            out.push_str(&format!("model_guid: {}\n", model.model_guid));
            out.push_str(&format!(
                "participant: {:?} [{}]\n",
                model.participant,
                model
                    .participant_index
                    .map(|i| i.to_string())
                    .unwrap_or_default()
            ));
            out.push_str(&format!("regions: {:?}\n", model.regions));
            out.push_str(&format!(
                "terrain: {} ({})\n",
                model.terrain_index,
                model.terrain_xml()
            ));
            out.push_str(&format!(
                "fertility: {:?} [{}]\n",
                model.fertility_guid, model.fertility_index
            ));
            out.push_str(&format!(
                "ingredients: {:?}\n",
                model
                    .ingredients
                    .iter()
                    .map(|slot| format!("{}+{}", slot.guid, slot.amount))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!(
                "maintenance: {:?}\n",
                model
                    .maintenance
                    .iter()
                    .map(|slot| format!("{}+{}", slot.guid, slot.amount))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!(
                "influence: type={:?} points={:?}\n",
                model.influence_cost_type, model.influence_cost_points
            ));
            out.push_str(&format!(
                "flags: boosted={} mandatory={} heated={} main_factory={} irrigation={} irrigation_profit={} add_productivity={} rail={}\n",
                model.boosted_industry,
                model.mandatory_industry,
                model.heated,
                model.main_factory,
                model.irrigation,
                model.irrigation_profit,
                model.add_to_productivity,
                model.rail
            ));
            out.push_str(&format!(
                "output: guid={} amount={} storage={} name={:?}\n",
                model.output.guid, model.output.amount, model.output.storage, model.output_name
            ));
            out.push_str(&format!(
                "inputs: {:?}\n",
                model
                    .inputs
                    .iter()
                    .map(|slot| format!("{}+{}+{}", slot.guid, slot.amount, slot.storage))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!("cycle_time: {}\n", model.cycle_time));
            out.push_str(&format!(
                "farm_area: has_modules={} has_range={} radius={:?} area={:?} max_workers={:?} pause={:?} num_modules={:?} build_radius={:?} worker_unit={:?} motorizable={:?} free_area_type={:?} cut_tree={} hard_config={:?}\n",
                model.has_modules,
                !model.has_modules,
                model.influence_radius,
                model.needed_area_percent,
                model.max_workers,
                model.worker_pause,
                model.num_modules,
                model.build_radius,
                model.worker_unit,
                model.motorizable_type,
                model.free_area_type,
                model.cut_tree,
                model.hard_config
            ));
            out.push_str(&format!(
                "module_refs: booster={:?} obj_fert={:?} module={:?}\n",
                model.booster_guid, model.obj_fert_guid, model.module_guid
            ));
            out.push_str(&format!(
                "slot: work_area_index={} chain_guid={}\n",
                model.work_area_index, model.chain_guid
            ));
            out.push_str(&format!(
                "build_menu_rows: {}\n",
                model.build_menu_rows.len()
            ));
            for row in &model.build_menu_rows {
                out.push_str(&format!("build_menu_row: {row:?}\n"));
            }
            out.push_str(&format!("effect_rows: {}\n", model.effect_rows.len()));
            for row in &model.effect_rows {
                out.push_str(&format!("effect_row: {row:?}\n"));
            }
            for (index, field) in INCIDENT_FIELDS.iter().enumerate() {
                out.push_str(&format!(
                    "incident: {} {} {}.{} = {:?}\n",
                    index, field.var, field.group, field.element, model.incident[index]
                ));
            }
            out.push_str(&format!("trigger_mode: {:?}\n", model.trigger.mode));
            out.push_str(&format!("cloned: {}\n", model.cloned));
        }
        if let Some(status) = &self.export_status {
            out.push_str("\n# export (test helper)\n");
            out.push_str(status);
        }
        let _ = std::fs::write(&path, out);
    }

    // -----------------------------------------------------------------
    // Test / evidence instrumentation
    // -----------------------------------------------------------------

    #[doc(hidden)]
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    #[doc(hidden)]
    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.help_panel.as_ref()
    }

    #[doc(hidden)]
    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.tools().finder_catalog()
    }

    #[doc(hidden)]
    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    #[doc(hidden)]
    pub fn test_model(&self) -> Option<&BuildingModel> {
        self.model.as_ref()
    }

    #[doc(hidden)]
    pub fn test_click(&mut self, var: &str) {
        if self.with_panel(|panel, host| panel.command(var, 0, host)) {
            self.read_form();
        } else if !self.trigger_command(var, 0) {
            self.click(var);
        }
    }

    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    #[doc(hidden)]
    pub fn test_select_participant(&mut self, index: usize) {
        self.form.combo_select("$CBPARTICIPANTS", index);
        self.handle_combo("$CBPARTICIPANTS");
    }

    #[doc(hidden)]
    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    #[doc(hidden)]
    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.import = Some(Ok(outcome.map(str::to_owned)));
    }

    #[doc(hidden)]
    pub fn test_set_import_error(&mut self, error: &str) {
        self.picker_seam.import = Some(Err(error.to_owned()));
    }

    #[doc(hidden)]
    pub fn test_capture_peek(&mut self) {
        self.picker_seam.peek_capture = Some(Vec::new());
    }

    #[doc(hidden)]
    pub fn test_peek_rows(&self) -> Option<Vec<String>> {
        self.picker_seam.peek_capture.clone()
    }

    #[doc(hidden)]
    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
    }

    #[doc(hidden)]
    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    #[doc(hidden)]
    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }

    #[doc(hidden)]
    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    #[doc(hidden)]
    pub fn test_quick_save(&mut self) {
        self.save_quick_state();
    }

    #[doc(hidden)]
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const TEST_TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>1010262</GUID><Text>Grain Farm</Text></Text>
  <Text><GUID>1010268</GUID><Text>Second Farm</Text></Text>
  <Text><GUID>1010304</GUID><Text>Coal Mine</Text></Text>
  <Text><GUID>11787</GUID><Text>Produces goods.</Text></Text>
  <Text><GUID>11143</GUID><Text>Default description.</Text></Text>
  <Text><GUID>1010192</GUID><Text>Grain</Text></Text>
  <Text><GUID>1010196</GUID><Text>Timber</Text></Text>
  <Text><GUID>1010202</GUID><Text>Reinforced Concrete</Text></Text>
  <Text><GUID>1010231</GUID><Text>Cement</Text></Text>
  <Text><GUID>1010219</GUID><Text>Steel</Text></Text>
  <Text><GUID>1010017</GUID><Text>Coins</Text></Text>
  <Text><GUID>1010571</GUID><Text>Grain Fertility</Text></Text>
  <Text><GUID>1010052</GUID><Text>Farmer Workforce</Text></Text>
  <Text><GUID>1010117</GUID><Text>Engineer Workforce</Text></Text>
  <Text><GUID>100438</GUID><Text>Schooner</Text></Text>
  <Text><GUID>119025</GUID><Text>Silo</Text></Text>
  <Text><GUID>119026</GUID><Text>Tractor Barn</Text></Text>
  <Text><GUID>15000000</GUID><Text>Farmers</Text></Text>
  <Text><GUID>15000001</GUID><Text>Workers</Text></Text>
  <Text><GUID>25000189</GUID><Text>Build Menu</Text></Text>
  <Text><GUID>1000178</GUID><Text>Quick Product</Text></Text>
  <Text><GUID>193400</GUID><Text>Effect Target One</Text></Text>
  <Text><GUID>1010270</GUID><Text>Farm Module</Text></Text>
</Texts></TextExport>"#;

    const TEST_FARM_ASSET: &str = r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1010262</GUID><Name>agriculture_01</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_cereals_2.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Blocking><GroundDecalAsset>0</GroundDecalAsset></Blocking>
    <Cost>
      <Costs>
        <Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item>
        <Item><Ingredient>1010196</Ingredient><Amount>4</Amount></Item>
        <Item><Ingredient>1010205</Ingredient></Item>
      </Costs>
    </Cost>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/agriculture_01/agriculture_01.cfg</Filename></Item></Variations></Object>
    <Selection><ParticipantMessageArcheType>Resident_tier01_atWork</ParticipantMessageArcheType></Selection>
    <FactoryBase>
      <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>60</CycleTime><IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <Factory7><NeededFertility>1010571</NeededFertility></Factory7>
    <LogisticNode />
    <ModuleOwner>
      <ModuleLimits><Main><Limit>144</Limit></Main></ModuleLimits>
      <ConstructionOptions><Item><ModuleGUID>1010270</ModuleGUID></Item></ConstructionOptions>
      <AdditionalModule>269839</AdditionalModule>
      <FertilizerModuleData><Module>25240</Module></FertilizerModuleData>
      <ModuleBuildRadius>0</ModuleBuildRadius>
      <HardFarmsConfig>1</HardFarmsConfig>
      <EnableIrrigationFertilizer>1</EnableIrrigationFertilizer>
      <IrrigationLevelsWorking>LowWater;MediumWater;HighWater;FullWater</IrrigationLevelsWorking>
      <IrrigationLevelsBoosting>LowWater;MediumWater;HighWater;FullWater</IrrigationLevelsBoosting>
    </ModuleOwner>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>20</Amount><InactiveAmount>10</InactiveAmount></Item>
      <Item><Product>1010052</Product><Amount>20</Amount></Item>
    </Maintenances></Maintenance>
    <Industrializable />
    <Motorizable><MotorizableType>Tractor</MotorizableType></Motorizable>
    <IncidentInfectable><IncidentInfectionChanceFactors>
      <Fire><BaseChance>0.1</BaseChance><DensityDistance>20</DensityDistance></Fire>
      <Riot><FactoryOvertimeFactor>0.4</FactoryOvertimeFactor></Riot>
    </IncidentInfectable>
  </Values>
</Asset>"#;

    const TEST_FARM_ASSET_2: &str = r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1010268</GUID><Name>agriculture_02</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_cereals_2.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/agriculture_02/agriculture_02.cfg</Filename></Item></Variations></Object>
    <FactoryBase>
      <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>60</CycleTime><IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>20</Amount></Item>
    </Maintenances></Maintenance>
  </Values>
</Asset>"#;

    const TEST_FACTORY_ASSET: &str = r#"<Asset>
  <Template>SlotFactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1010304</GUID><Name>mining_01</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_coal.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Arctic;Africa</AssociatedRegions><TerrainType>Coast</TerrainType></Building>
    <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>15000</Amount></Item></Costs></Cost>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/mining_01/mining_01.cfg</Filename></Item></Variations></Object>
    <Selection><ParticipantMessageArcheType>Africa_Resident_tier02</ParticipantMessageArcheType></Selection>
    <FactoryBase>
      <FactoryInputs>
        <Item><Product>1010231</Product><Amount>1</Amount><StorageAmount>3</StorageAmount></Item>
        <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
      </FactoryInputs>
      <FactoryOutputs><Item><Product>1010202</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>30</CycleTime><IsMainFactory>0</IsMainFactory>
    </FactoryBase>
    <Factory7 />
    <LogisticNode><PathLayers>Street;Railway</PathLayers></LogisticNode>
    <Slot><SlotType>Coal</SlotType><WorkArea>1010542</WorkArea></Slot>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>400</Amount><InactiveAmount>200</InactiveAmount></Item>
      <Item><Product>1010117</Product><Amount>75</Amount></Item>
    </Maintenances></Maintenance>
    <Industrializable><BoostedByIndustrialization>0</BoostedByIndustrialization></Industrializable>
    <Heated><RequiresHeat>0</RequiresHeat></Heated>
    <IncidentInfectable><IncidentInfectionChanceFactors>
      <Fire><DensityDistance>20</DensityDistance></Fire>
    </IncidentInfectionChanceFactors></IncidentInfectable>
  </Values>
</Asset>"#;

    struct BuildingFixture {
        _dir: tempfile::TempDir,
        assets: PathBuf,
        editor_files: PathBuf,
        texts: PathBuf,
    }

    fn building_fixture() -> BuildingFixture {
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><AssetList><Assets>{TEST_FARM_ASSET}{TEST_FARM_ASSET_2}{TEST_FACTORY_ASSET}<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>110936</GUID><Name>item</Name></Standard><Item><Rarity>Common</Rarity></Item></Values></Asset><Asset><Template>Text</Template><Values><Standard><GUID>11787</GUID></Standard><Text><LocaText><English><Text>Produces goods.</Text></English></LocaText></Text></Values></Asset></Assets></AssetList>"
        );
        let assets_path = dir.path().join("assets.xml");
        fs::write(&assets_path, assets).expect("write assets");
        let texts = dir.path().join("texts_english.xml");
        fs::write(&texts, TEST_TEXTS).expect("write texts");
        let editor_files = dir.path().join("EditorFiles");
        fs::create_dir_all(editor_files.join("_lFertilityAll")).expect("fertility dir");
        fs::write(
            editor_files.join("_lFertilityAll").join("xml.list"),
            "1010571 [Getreide-Fruchtbarkeit].xml\n",
        )
        .expect("fertility list");
        fs::create_dir_all(editor_files.join("_lEffects")).expect("effects dir");
        fs::create_dir_all(editor_files.join("_lMenuAll")).expect("menu dir");
        fs::write(editor_files.join("_lMenuAll").join("xml.list"), "").expect("menu list");
        fs::create_dir_all(editor_files.join("_tAll")).expect("tAll dir");
        BuildingFixture {
            _dir: dir,
            assets: assets_path,
            editor_files,
            texts,
        }
    }

    fn load_building_app(fixture: &BuildingFixture, kind: BuildingKind, guid: &str) -> BuildingApp {
        let editor = match kind {
            BuildingKind::Farm => EditorKind::Farm,
            BuildingKind::Factory => EditorKind::Factory,
        };
        let opts = LaunchOptions {
            editor,
            assets: Some(fixture.assets.clone()),
            editor_files: Some(fixture.editor_files.clone()),
            texts: Some(fixture.texts.clone()),
            guid: Some(guid.to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        };
        let mut app = BuildingApp::new(opts, kind).expect("BuildingApp::new");
        assert_eq!(app.run_loop(), None);
        assert!(
            app.test_model().is_some(),
            "fixture asset {guid} should bind"
        );
        app
    }

    #[test]
    fn farm_picker_arms_update_model_lists_and_trigger_state() {
        let fixture = building_fixture();
        let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
        assert_eq!(app.test_model().expect("model").guid, "1010262");

        // $BTOBJID / $BTFREEAREATYPE (72021–72030) cache pickers.
        app.test_set_picker_result("FarmObj1");
        app.test_click("$BTOBJID");
        assert_eq!(app.test_form().text("$BTOBJID"), "FarmObj1");
        assert_eq!(app.test_model().expect("model").object_id, "FarmObj1");
        app.test_set_picker_result("HarborArea");
        app.test_click("$BTFREEAREATYPE");
        assert_eq!(app.test_form().text("$BTFREEAREATYPE"), "HarborArea");
        assert_eq!(
            app.test_model().expect("model").free_area_type,
            "HarborArea"
        );

        // $BTSOUND (72008–72013) / $BTMODULE (71938–71944) / $BTOBJFERTI
        // (71927–71937).
        app.test_set_picker_result("1010192");
        app.test_click("$BTSOUND");
        assert_eq!(app.test_form().text("$BTSOUND"), "Grain");
        assert_eq!(app.test_form().text("$ISOUNDGUID"), "1010192");
        assert_eq!(app.test_model().expect("model").sound_guid, "1010192");
        // $BTSOUNDDEF (FARM 72005–72007 / FACTORY7 72557–72559).
        app.test_click("$BTSOUNDDEF");
        assert_eq!(app.test_form().text("$BTSOUND"), "Grain Farm");
        assert_eq!(app.test_form().text("$ISOUNDGUID"), "1010262");
        assert_eq!(app.test_model().expect("model").sound_guid, "1010262");
        app.test_set_picker_result("1010270");
        app.test_click("$BTMODULE");
        assert_eq!(app.test_form().text("$IMODULEGUID"), "1010270");
        assert_eq!(app.test_model().expect("model").module_guid, "1010270");
        app.test_set_picker_result("1010571");
        app.test_click("$BTOBJFERTI");
        assert_eq!(app.test_form().text("$BTOBJFERTI"), "Grain Fertility");
        assert_eq!(app.test_form().text("$IOBJFERTIGUID"), "1010571");
        assert_eq!(app.test_model().expect("model").obj_fert_guid, "1010571");

        // $BTBOOSTER (71908–71926): Silo vs Tractor from the TEXTFORID name.
        app.test_set_picker_result("119025");
        app.test_click("$BTBOOSTER");
        assert_eq!(app.test_form().text("$BTBOOSTER"), "Silo");
        assert_eq!(app.test_form().text("$IBOOSTERTYPE"), "Silo");
        assert_eq!(app.test_form().text("$IBOOSTERGUID"), "119025");
        assert_eq!(app.test_model().expect("model").motorizable_type, "Silo");
        assert_eq!(app.test_model().expect("model").booster_guid, "119025");
        app.test_set_picker_result("119026");
        app.test_click("$BTBOOSTER");
        assert_eq!(app.test_form().text("$BTBOOSTER"), "Tractor Barn");
        assert_eq!(app.test_form().text("$IBOOSTERTYPE"), "Tractor");
        assert_eq!(app.test_model().expect("model").motorizable_type, "Tractor");
        assert_eq!(app.test_model().expect("model").booster_guid, "119026");

        // $BTPEEK (CHECKINGREDIENTS 66897–66899): no rows → no dialog.
        app.test_capture_peek();
        app.test_click("$BTPEEK");
        assert_eq!(app.test_peek_rows(), Some(Vec::new()));

        // $BTADDTARGETGROUP (71963–71970): #_lEffects appends TEXTFORID|GUID.
        app.test_set_picker_result("193400");
        app.test_click("$BTADDTARGETGROUP");
        assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 1);
        assert_eq!(
            app.test_form().listview_cell("$LTARGETLIST", 0, 0),
            "Effect Target One"
        );
        assert_eq!(
            app.test_form().listview_cell("$LTARGETLIST", 0, 1),
            "193400"
        );
        assert_eq!(
            app.test_model()
                .expect("model")
                .effect_rows
                .last()
                .map(|row| row[1].as_str()),
            Some("193400")
        );
        // $BTPEEK with no selection traces all rows; with a selection only the
        // selected row (TRACELISTFROMLV($LTARGETLIST, 0)).
        app.test_capture_peek();
        app.test_click("$BTPEEK");
        assert_eq!(app.test_peek_rows(), Some(vec!["193400".to_owned()]));
        app.test_set_picker_result("193401");
        app.test_click("$BTADDTARGETGROUP");
        assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 2);
        // `$LTARGETLIST` is `LVS_SORTASCENDING` (form_data_buildings.rs): the
        // label-less 193401 sorts before "Effect Target One", so find its row
        // instead of assuming insertion order.
        let row_193401 = (0..2)
            .find(|&row| app.test_form().listview_cell("$LTARGETLIST", row, 1) == "193401")
            .expect("193401 row in sorted target list");
        app.test_form().listview_select("$LTARGETLIST", row_193401);
        assert_eq!(
            app.test_form().listview_selected_rows("$LTARGETLIST"),
            vec![row_193401]
        );
        app.test_click("$BTPEEK");
        assert_eq!(app.test_peek_rows(), Some(vec!["193401".to_owned()]));

        // IMPORTOBJECT (49386–49394) via F9: same-editor Farm GUID loads.
        app.test_set_import_result(Some("Second Farm->1010268"));
        app.test_key(0x78, false);
        assert_eq!(app.test_form().text("$IGUID"), "1010268");
        assert_eq!(app.test_model().expect("model").guid, "1010268");
        app.test_load_finder_result("1010262");
        assert_eq!(app.test_model().expect("model").guid, "1010262");

        // $BTINGREDIENT1..6 (CHECKINGREDIENTS 66826–66874): slot 1 keeps the
        // loaded amount 500; empty slot 4 defaults to 10.
        app.test_set_picker_result("1010192");
        app.test_click("$BTINGREDIENT1");
        assert_eq!(app.test_form().text("$IINGREDIENTGUID1"), "1010192");
        assert_eq!(app.test_form().text("$IAMOUNT1"), "500");
        app.test_set_picker_result("1010196");
        app.test_click("$BTINGREDIENT4");
        assert_eq!(app.test_form().text("$IINGREDIENTGUID4"), "1010196");
        assert_eq!(app.test_form().text("$IAMOUNT4"), "10");
        {
            let model = app.test_model().expect("model");
            assert_eq!(model.ingredients[0].guid, "1010192");
            assert_eq!(model.ingredients[0].amount, "500");
            assert_eq!(model.ingredients[3].guid, "1010196");
            assert_eq!(model.ingredients[3].amount, "10");
        }

        // $BTMAINTENANCE1/2 (66806–66825): defaults 25 / 250 when amount is 0,
        // loaded amounts preserved otherwise.
        app.test_set_picker_result("1010192");
        app.test_click("$BTMAINTENANCE1");
        assert_eq!(app.test_form().text("$IMAINTENANCEGUID1"), "1010192");
        assert_eq!(app.test_form().text("$IMAINTENANCEAMOUNT1"), "20");
        app.test_form().set_text("$IMAINTENANCEAMOUNT2", "");
        app.test_set_picker_result("1010196");
        app.test_click("$BTMAINTENANCE2");
        assert_eq!(app.test_form().text("$IMAINTENANCEGUID2"), "1010196");
        assert_eq!(app.test_form().text("$IMAINTENANCEAMOUNT2"), "250");
        {
            let model = app.test_model().expect("model");
            assert_eq!(model.maintenance[0].guid, "1010192");
            assert_eq!(model.maintenance[0].amount, "20");
            assert_eq!(model.maintenance[1].guid, "1010196");
            assert_eq!(model.maintenance[1].amount, "250");
        }

        // $BTTIER0 (71977–71992): #_pProducts output product with default
        // amount 1 / storage 5 and the FIXMAINFACTORY check.
        app.test_form().set_text("$IOUTPUTAMOUNT", "0");
        app.test_form().set_text("$IOUTPUTMAX", "0");
        app.test_set_picker_result("1010192");
        app.test_click("$BTTIER0");
        assert_eq!(app.test_form().text("$IOUTPUTGUID"), "1010192");
        assert_eq!(app.test_form().text("$IOUTPUTAMOUNT"), "1");
        assert_eq!(app.test_form().text("$IOUTPUTMAX"), "5");
        assert!(app.test_form().is_checked("$MAINFACTORYCHECK"));
        {
            let model = app.test_model().expect("model");
            assert_eq!(model.output.guid, "1010192");
            assert_eq!(model.output.amount, "1");
            assert_eq!(model.output.storage, "5");
            assert_eq!(model.output_name, "Grain");
            assert!(model.main_factory);
        }

        // $BTMODEL (72014–72020) + $BTMODELDEF (FARM 72002–72004) +
        // $BTMODELVIEW (72000–72001).
        app.test_set_picker_result("100438");
        app.test_click("$BTMODEL");
        assert_eq!(app.test_form().text("$BTMODEL"), "Schooner");
        assert_eq!(app.test_form().text("$IMODELGUID"), "100438");
        assert_eq!(app.test_model().expect("model").model_guid, "100438");
        app.test_click("$BTMODELDEF");
        assert_eq!(app.test_form().text("$BTMODEL"), "Grain Farm");
        assert_eq!(app.test_form().text("$IMODELGUID"), "1010262");
        assert_eq!(app.test_model().expect("model").model_guid, "1010262");
        app.test_click("$BTMODELVIEW");
        assert!(
            app.test_model_viewer()
                .is_some_and(|viewer| !viewer.is_closed()),
            "model viewer opens for $IMODELGUID"
        );
        app.test_click("$BTMODELVIEW");
        assert!(
            app.test_model_viewer().is_none(),
            "second $BTMODELVIEW click closes and drops the viewer"
        );

        // Trigger target pick (CHECKTRIGGERRADIO): object target gets GUID,
        // amount 1 and label; an empty paired row receives the same target.
        app.test_form().set_checked("$CTRIGGEROBJECT", true);
        app.test_click("$CTRIGGEROBJECT");
        assert_eq!(
            app.test_model().expect("model").trigger.mode,
            TriggerMode::Objects
        );
        app.test_set_picker_result("15000001");
        app.test_click("$BTTRIGGERUNHIDEOBJECT");
        assert_eq!(app.test_form().text("$BTTRIGGERUNHIDEOBJECT"), "Workers");
        assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECT"), "1");
        assert_eq!(
            app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"),
            "15000001"
        );
        {
            let trigger = app.test_model().expect("model").trigger.clone();
            assert_eq!(trigger.unhide_object.guid, "15000001");
            assert_eq!(trigger.unhide_object.amount, "1");
            assert_eq!(trigger.unhide_object.label, "Workers");
            assert_eq!(trigger.unlock_object.guid, "15000001");
            assert_eq!(trigger.unlock_object.amount, "1");
        }

        // $CPARTICIPANTSQUICK (UPDATEPARTICIPANT 48264–48304): population
        // trigger mode, resident targets, maintenance 2, build-menu row and
        // region group.
        app.test_form().set_checked("$CPARTICIPANTSQUICK", true);
        app.test_select_participant(0);
        {
            let model = app.test_model().expect("model");
            assert_eq!(model.participant, "Resident_tier01_atWork");
            assert_eq!(model.participant_index, Some(0));
            assert_eq!(model.trigger.mode, TriggerMode::Population);
            assert_eq!(model.trigger.unhide_population.guid, "15000000");
            assert_eq!(model.trigger.unhide_population.amount, "1");
            assert_eq!(model.trigger.unhide_population.label, "Farmers");
            assert_eq!(model.trigger.unlock_population.guid, "15000000");
            assert_eq!(model.maintenance[1].guid, "1010052");
            assert_eq!(model.build_menu_rows.len(), 1);
            assert_eq!(model.build_menu_rows[0][1], "before");
            assert_eq!(model.build_menu_rows[0][3], "25000189");
            assert_eq!(model.build_menu_rows[0][4], "1000178");
            assert_eq!(model.build_menu_rows[0][5], "0");
            assert_eq!(model.build_menu_rows[0][6], "1");
            assert!(model.regions[0]);
            assert!(!model.regions[1] && !model.regions[2] && !model.regions[3]);
        }
        assert!(app.test_form().is_checked("$CTRIGGERPOPULATION"));
        assert_eq!(
            app.test_form().text("$ITRIGGERUNHIDEPOPULATIONGUID"),
            "15000000"
        );
        assert_eq!(
            app.test_form().text("$BTTRIGGERUNHIDEPOPULATION"),
            "Farmers"
        );
        assert_eq!(app.test_form().text("$IMAINTENANCEGUID2"), "1010052");
        // GUICTRLSETPNG: the button holds the GUID.
        assert_eq!(app.test_form().text("$BTMAINTENANCE2"), "1010052");
        assert_eq!(app.test_form().listview_count("$LBUILDMENULIST"), 1);
        assert_eq!(
            app.test_form().listview_cell("$LBUILDMENULIST", 0, 1),
            "before"
        );
        assert!(app.test_form().is_checked("$CMODERATE"));

        // $BTSHOWMYITEMS (SHOWRELATEDITEMS 43780–43793): catalog query → picker
        // → LOADOBJECT binds the second fixture farm.
        app.test_set_picker_result("1010268");
        app.test_click("$BTSHOWMYITEMS");
        assert_eq!(app.test_form().text("$IGUID"), "1010268");
        assert_eq!(app.test_model().expect("model").guid, "1010268");
        assert_eq!(app.test_model().expect("model").name, "Second Farm");

        // Persistent $G_HISTORY recorded every loaded Farm GUID.
        assert!(
            crate::history_side::entries().contains(&"1010262".to_owned()),
            "initial bind recorded"
        );
        assert!(
            crate::history_side::entries().contains(&"1010268".to_owned()),
            "import/load recorded"
        );

        // Cross-editor handoff: an Item GUID from the Farm editor queues the
        // GUID and requests the Item editor.
        let _guard = crate::app::lock_pending_load_guid_for_test();
        let _ = crate::app::take_pending_load_guid();
        app.test_load_finder_result("110936");
        assert_eq!(app.next_editor, Some(EditorKind::Item));
        assert_eq!(
            crate::app::take_pending_load_guid().as_deref(),
            Some("110936")
        );
        assert_eq!(
            app.test_model().expect("model").guid,
            "1010268",
            "local Farm load is skipped on handoff"
        );
    }

    /// Fixture with two game menus: the second shows the factory through its
    /// production chain.
    fn menu_fixture() -> BuildingFixture {
        let fixture = building_fixture();
        let menu = |guid: &str, items: &str| {
            let items: String = items
                .split(' ')
                .map(|item| format!("<Item><Building>{item}</Building></Item>"))
                .collect();
            format!(
                "<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>{guid}</GUID><Name>m</Name><IconFilename>data/icon_m.png</IconFilename></Standard><ConstructionCategory><BuildingList>{items}</BuildingList></ConstructionCategory></Values></Asset>"
            )
        };
        let extra = format!(
            "{}{}<Asset><Template>ProductionChain</Template><Values><Standard><GUID>500100</GUID><Name>c</Name><IconFilename>data/icon_c.png</IconFilename></Standard><ProductionChain><Building>1010304</Building></ProductionChain></Values></Asset></Assets>",
            menu("25000189", "1010262 1010268"),
            menu("25000", "1010262 500100 1010268"),
        );
        let assets = fs::read_to_string(&fixture.assets).unwrap();
        fs::write(&fixture.assets, assets.replace("</Assets>", &extra)).unwrap();
        fixture
    }

    #[test]
    fn build_menu_buttons_edit_the_exported_rows() {
        let fixture = menu_fixture();
        let app_root = fixture._dir.path().join("app");
        let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
        app.test_set_export_root(&app_root);

        // Loading finds the menu that shows the factory's chain.
        let rows = |app: &BuildingApp| -> Vec<String> {
            app.test_model()
                .unwrap()
                .build_menu_rows
                .iter()
                .map(|row| row[3..].join(";"))
                .collect()
        };
        assert_eq!(rows(&app), ["25000;500100;2;1"]);
        assert_eq!(app.test_model().unwrap().chain_guid, "500100");
        assert_eq!(app.test_form().text("$IBUILDMENUGUID"), "25000");
        assert_eq!(app.test_form().text("$HLASTBUTTON"), "500100");
        assert_eq!(app.test_form().text("$MENUARR[2]"), "500100");

        // A clone goes before the original instead of replacing it.
        app.test_set_picker_result("Test Mill");
        app.test_click("$BTGETFRESHGUID");
        assert_eq!(rows(&app), ["25000;500100;0;1"]);

        // Pick another menu, select its second object, add "after" it.
        app.test_set_picker_result("25000189");
        app.test_click("$BTBUILDMENU");
        app.test_click("$BTADDBUILDMENU");
        assert_eq!(rows(&app).len(), 1, "nothing selected yet");
        app.test_click("$MENUARR[2]");
        // replace -> before -> after
        app.test_click("$PICMENUMODE");
        app.test_click("$PICMENUMODE");
        app.test_click("$BTADDBUILDMENU");
        assert_eq!(rows(&app), ["25000;500100;0;1", "25000189;1010268;1;2"]);

        // The same menu again replaces its row; the fallback can be edited.
        app.test_click("$MENUARR[1]");
        app.test_click("$BTADDBUILDMENU");
        let form = app.test_form();
        form.listview_select("$LBUILDMENULIST", 1);
        form.listview_set_cell("$LBUILDMENULIST", 1, 6, "7");
        app.read_form();
        assert_eq!(rows(&app), ["25000;500100;0;1", "25000189;1010262;1;7"]);
        assert_eq!(app.test_form().listview_count("$LBUILDMENULIST"), 2);

        // Only the remaining row reaches the exported file.
        app.test_form().listview_select("$LBUILDMENULIST", 0);
        app.test_click("$BTREMOVEBUILDMENU");
        let request = app.build_create_mod_request().expect("request");
        let built = modtool_features::export::build_mod(&request.export).expect("build");
        let xml = fs::read_to_string(
            built
                .mod_dir
                .join("data/config/export/main/asset/assets.xml"),
        )
        .unwrap();
        assert!(xml.contains("25000189"), "{xml}");
        assert!(xml.contains("position()=7"), "{xml}");
        assert!(
            !xml.contains("GUID=\"25000\"") && !xml.contains("GUID='25000'"),
            "{xml}"
        );

        app.test_click("$BTREMOVEALLBUILDMENU");
        assert!(rows(&app).is_empty());
    }

    #[test]
    fn farm_menu_rows_refer_to_the_farm() {
        let fixture = menu_fixture();
        let app = load_building_app(&fixture, BuildingKind::Farm, "1010268");
        let rows = &app.test_model().unwrap().build_menu_rows;
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row[4] == "1010268" && row[5] == "2"));
    }

    #[test]
    fn factory_clone_export_writes_chain_pools_menu_and_model() {
        let fixture = building_fixture();
        let app_root = fixture._dir.path().join("app");
        let model_dir =
            app_root.join("modgraphics/data/graphics/buildings/production/agriculture_01");
        fs::create_dir_all(&model_dir).unwrap();
        fs::write(model_dir.join("agriculture_01.cfg"), "<Config></Config>").unwrap();
        fs::write(model_dir.join("agriculture_01.ifo"), "<Info>\n</Info>").unwrap();

        let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
        app.test_set_export_root(&app_root);
        app.test_set_picker_result("Test Mill");
        app.test_click("$BTGETFRESHGUID");
        {
            let model = app.model.as_mut().unwrap();
            // Produced by TEST_FARM_ASSET (1010262).
            model.inputs[0].guid = "1010192".to_owned();
            model.inputs[1].guid.clear();
            model.regions = [true, false, false, false];
            model.description = "Grinds test grain.".to_owned();
            model.effect_rows = vec![["Mills".to_owned(), "190001".to_owned()]];
            model.build_menu_rows =
                vec![["Menu", "after", "Farm", "25000", "1010262", "1", "4"].map(str::to_owned)];
            model.model_guid = "1010262".to_owned();
            model.model_filename =
                crate::app::model_path_for_guid(app.loaded.as_ref(), None, "1010262")
                    .expect("model file of the picked farm");
        }
        app.create_tiers();
        app.sync_form_from_model();
        let request = app.build_create_mod_request().expect("request");
        let model = app.test_model().unwrap().clone();
        assert_eq!(model.guid, "1400000000");
        let mut guids = vec![
            model.guid.clone(),
            model.chain_guid.clone(),
            model.description_guid.clone(),
        ];
        guids.sort();
        guids.dedup();
        assert_eq!(
            guids.len(),
            3,
            "object, chain and text GUIDs differ: {guids:?}"
        );

        let built = modtool_features::export::build_mod(&request.export).expect("build");
        let xml = fs::read_to_string(
            built
                .mod_dir
                .join("data/config/export/main/asset/assets.xml"),
        )
        .unwrap();
        let chain = &model.chain_guid;
        assert!(
            xml.contains("<Template>ProductionChain</Template>"),
            "{xml}"
        );
        assert!(xml.contains("<Building>1010262</Building>"), "{xml}");
        assert!(
            xml.contains("/Values/ItemEffectTargetPool/EffectTargetGUIDs"),
            "{xml}"
        );
        // Original game menus receive the chain, not the building (54573).
        assert!(
            xml.contains("addNextSibling\" GUID=\"25000\"") || xml.contains("GUID='25000'"),
            "{xml}"
        );
        assert!(
            xml.contains(&format!("<Building>{chain}</Building>")),
            "{xml}"
        );
        assert!(
            xml.contains("<ModToolMenu>next;25000;1010262;4</ModToolMenu>"),
            "{xml}"
        );
        assert!(
            xml.contains("<ModToolTiers>1010262;0;0;0;0;0;0;0;0;0;0;0;0;0</ModToolTiers>"),
            "{xml}"
        );
        assert!(
            xml.contains(&format!(
                "<ModToolProductionChain>{chain}</ModToolProductionChain>"
            )),
            "{xml}"
        );
        assert!(
            xml.contains(&format!(
                "<InfoDescription>{}</InfoDescription>",
                model.description_guid
            )),
            "{xml}"
        );
        assert_eq!(xml.matches("<ModTool>").count(), 1);
        for extension in ["cfg", "ifo"] {
            assert!(
                built
                    .mod_dir
                    .join("data/graphics/buildings/production/agriculture_01")
                    .join(format!("agriculture_01.{extension}"))
                    .is_file()
            );
        }

        // Exporting again keeps every GUID.
        app.build_create_mod_request().expect("second request");
        let again = app.test_model().unwrap();
        assert_eq!(again.chain_guid, model.chain_guid);
        assert_eq!(again.description_guid, model.description_guid);
    }

    #[test]
    fn export_builds_f14_create_mod_request_with_region_suffix() {
        let scratch =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/wave7b-f14-building");
        let _ = fs::remove_dir_all(&scratch);
        fs::create_dir_all(&scratch).expect("scratch dir");
        let icon = scratch.join("icon.png");
        fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
        let fixture = building_fixture();

        let mut farm = load_building_app(&fixture, BuildingKind::Farm, "1010262");
        farm.test_set_export_root(&scratch);
        farm.current_icon = Some(icon.to_string_lossy().into_owned());
        let request = farm.build_create_mod_request().expect("farm F14 request");
        assert!(farm.test_last_create_request().is_some());
        assert_eq!(
            request.export.editor,
            modtool_mods::compiler::LegacyEditor::Farm
        );
        assert_eq!(
            request.export.object_name,
            farm.test_model().expect("model").display_name()
        );
        assert_eq!(request.export.object_guid, "1010262");
        assert_eq!(request.export.region, "Moderate");
        assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
        match &request.export.save {
            modtool_features::export::SaveXml::Inline(xml) => {
                assert!(xml.contains("<ModTool>"), "{xml}");
                assert!(xml.contains("<GUID>1010262</GUID>"), "{xml}");
            }
            other => panic!("expected inline save XML, got {other:?}"),
        }
        let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
        assert!(plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);
        assert_eq!(
            plan.mod_dir,
            scratch.join("new_mods").join(&plan.folder_name)
        );

        let mut factory = load_building_app(&fixture, BuildingKind::Factory, "1010304");
        factory.test_set_export_root(&scratch);
        let request = factory
            .build_create_mod_request()
            .expect("factory F14 request");
        assert_eq!(
            request.export.editor,
            modtool_mods::compiler::LegacyEditor::Factory
        );
        assert_eq!(request.export.object_guid, "1010304");
        assert_eq!(request.export.region, "Arctic;Africa");
        let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
        assert!(plan.folder_name.ends_with("_ar_en"), "{}", plan.folder_name);
        let _ = fs::remove_dir_all(&scratch);
    }

    #[test]
    fn building_quick_save_on_close_and_startup_def_load_restore_form() {
        let fixture = building_fixture();
        let quick_root = fixture._dir.path().join("quicksave");
        let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
        app.test_set_quick_root(&quick_root);
        app.test_form().set_text("$INAME", "Quick Saved Farm");
        app.test_click("$DEFCANCEL");
        let quick_file = quick_root.join("Temp").join("farms.quick");
        assert!(
            quick_file.is_file(),
            "DEFSAVE on $DEFCANCEL writes farms.quick"
        );
        let opts = LaunchOptions {
            editor: EditorKind::Farm,
            assets: Some(fixture.assets.clone()),
            editor_files: Some(fixture.editor_files.clone()),
            texts: Some(fixture.texts.clone()),
            guid: Some("1010262".to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        };
        let mut app2 = BuildingApp::new(opts, BuildingKind::Farm).expect("second BuildingApp");
        app2.test_set_quick_root(&quick_root);
        assert_eq!(app2.run_loop(), None);
        assert_eq!(app2.test_form().text("$INAME"), "Quick Saved Farm");
        assert!(!quick_file.exists(), "startup DEFLOAD consumes farms.quick");
    }

    #[test]
    fn factory_tier_input_pickers_apply_defaults_and_model_updates() {
        let fixture = building_fixture();
        let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
        assert_eq!(app.test_model().expect("model").guid, "1010304");

        // $BTTIER1_1 / $BTTIER1_2 (72478–72508): #_pProducts input products
        // with default amount 1 / storage 5 when the fields read 0.
        app.test_form().set_text("$IINPUTAMOUNT1", "0");
        app.test_form().set_text("$IINPUTMAX1", "0");
        app.test_set_picker_result("1010196");
        app.test_click("$BTTIER1_1");
        assert_eq!(app.test_form().text("$IINPUTGUID1"), "1010196");
        assert_eq!(app.test_form().text("$IINPUTAMOUNT1"), "1");
        assert_eq!(app.test_form().text("$IINPUTMAX1"), "5");
        {
            let model = app.test_model().expect("model");
            assert_eq!(model.inputs[0].guid, "1010196");
            assert_eq!(model.inputs[0].amount, "1");
            assert_eq!(model.inputs[0].storage, "5");
        }
        app.test_form().set_text("$IINPUTAMOUNT2", "0");
        app.test_form().set_text("$IINPUTMAX2", "0");
        app.test_set_picker_result("1010192");
        app.test_click("$BTTIER1_2");
        assert_eq!(app.test_form().text("$IINPUTGUID2"), "1010192");
        assert_eq!(app.test_form().text("$IINPUTAMOUNT2"), "1");
        assert_eq!(app.test_form().text("$IINPUTMAX2"), "5");
        {
            let model = app.test_model().expect("model");
            assert_eq!(model.inputs[1].guid, "1010192");
            assert_eq!(model.inputs[1].amount, "1");
            assert_eq!(model.inputs[1].storage, "5");
        }

        // Factory DEFSAVE uses factories.quick in the test workspace.
        let quick_root = fixture._dir.path().join("quicksave");
        app.test_set_quick_root(&quick_root);
        app.test_quick_save();
        assert!(
            quick_root.join("Temp").join("factories.quick").is_file(),
            "Factory DEFSAVE writes factories.quick"
        );
    }

    /// Two factories that make timber, and the workforce list.
    fn chain_fixture() -> BuildingFixture {
        let fixture = building_fixture();
        let factory = |guid: &str| {
            format!(
                "<Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>{guid}</GUID><Name>f</Name></Standard><Building><AssociatedRegions>Moderate;Africa</AssociatedRegions></Building><FactoryBase><FactoryOutputs><Item><Product>1010196</Product><Amount>1</Amount></Item></FactoryOutputs></FactoryBase></Values></Asset>"
            )
        };
        let extra = format!("{}{}</Assets>", factory("1010266"), factory("1010267"));
        let assets = fs::read_to_string(&fixture.assets).unwrap();
        fs::write(&fixture.assets, assets.replace("</Assets>", &extra)).unwrap();
        let workforce = fixture.editor_files.join("_lWorkforce");
        fs::create_dir_all(&workforce).unwrap();
        fs::write(
            workforce.join("xml.list"),
            "1010052 [a].xml\n1010117 [b].xml\n114340 [c].xml\n",
        )
        .unwrap();
        fixture
    }

    #[test]
    fn the_production_chain_follows_input_choice_and_region() {
        let fixture = chain_fixture();
        let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
        for (region, ticked) in REGION_VARS.iter().zip([true, false, false, false]) {
            app.test_form().set_checked(region, ticked);
        }
        app.test_set_picker_result("1010196");
        app.test_click("$BTTIER1_1");
        let first = app.test_form().text("$BTTIER1_1");
        assert!(["1010266", "1010267"].contains(&first.as_str()), "{first}");

        // Another building with the same good.
        let other = if first == "1010266" {
            "1010267"
        } else {
            "1010266"
        };
        app.test_set_picker_result(other);
        app.choose_producer("$BTTIER1_1");
        app.read_form();
        assert_eq!(app.test_model().unwrap().tiers[0], other);

        // Timber becomes wanza timber, the workforce African.
        let form = app.test_form();
        form.set_text("$IINGREDIENTGUID1", "1010196");
        form.set_text("$IMAINTENANCEGUID2", "1010117");
        for (region, ticked) in REGION_VARS.iter().zip([false, false, false, true]) {
            form.set_checked(region, ticked);
        }
        app.test_click("$BTCONVERTREGION");
        let model = app.test_model().unwrap();
        assert_eq!(model.ingredients[0].guid, "114356");
        assert_eq!(model.maintenance[1].guid, "114340");
        assert_eq!(model.participant_index, Some(9));
        assert_eq!(model.regions, [false, false, false, true]);

        // Nothing makes this good: the button shows it, but it is no building.
        app.test_set_picker_result("1010017");
        app.test_click("$BTTIER1_1");
        assert_eq!(app.test_form().text("$BTTIER1_1"), "");
        assert_eq!(app.test_model().unwrap().inputs[0].guid, "1010017");
        assert_eq!(app.test_model().unwrap().tiers[0], "");
    }

    #[test]
    fn incidents_are_shown_and_saved_from_the_extras_window() {
        let fixture = building_fixture();
        let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
        let field = INCIDENT_FIELDS[0].var;
        assert_eq!(
            app.extras.text(field),
            app.test_model().unwrap().incident[0]
        );
        app.test_click("$BTEXTRAS");
        assert!(app.extras.is_visible());
        app.extras.set_text(field, "0.75");
        let id = app.extras.control_id_for_var(field).unwrap();
        app.handle_extras_event(UiEvent::Command {
            window: app.extras.hwnd as isize,
            id,
            code: EN_CHANGE,
        });
        app.hide_extras();
        app.read_form();
        assert_eq!(app.test_model().unwrap().incident[0], "0.75");
    }

    #[test]
    fn a_saved_mod_restores_its_modtool_block() {
        let fixture = building_fixture();
        let own = TEST_FACTORY_ASSET.replace("<GUID>1010304</GUID>", "<GUID>1400000500</GUID>");
        let own = own.replacen(
            "</Values>",
            "</Values><ModTool><ModToolVersion>5.5</ModToolVersion><ModToolRegions>Moderate</ModToolRegions><ModToolTiers>1010262;0;0;0;0;0;0;0;0;0;0;0;0;0</ModToolTiers><ModToolMenu>prev;25000;1010262;3</ModToolMenu></ModTool>",
            1,
        );
        let file = fixture
            .editor_files
            .join("_tAll")
            .join("1400000500 [Own]_MOD].xml");
        fs::write(
            file,
            format!("<ModOps><ModOp>{own}</ModOp></ModOps>"),
        )
        .unwrap();
        let assets = fs::read_to_string(&fixture.assets).unwrap();
        fs::write(
            &fixture.assets,
            assets.replace("</Assets>", &format!("{own}</Assets>")),
        )
        .unwrap();
        let app = load_building_app(&fixture, BuildingKind::Factory, "1400000500");
        let model = app.test_model().unwrap();
        assert_eq!(model.guid, "1400000500");
        assert_eq!(model.regions, [true, false, false, false]);
        assert_eq!(model.tiers[0], "1010262");
        assert_eq!(model.build_menu_rows.len(), 1);
        assert_eq!(
            model.build_menu_rows[0][3..],
            ["25000", "1010262", "0", "3"]
        );
    }
}
