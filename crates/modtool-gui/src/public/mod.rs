//! Editor of public buildings (`PUBLIC_EDITOR`, 73862-74319).
//!
//! As in the original the controls hold the building: loading writes them,
//! saving reads them. Only what no control holds is kept in [`Building`].

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::Document;
use modtool_core::autoit::autoit_int;
use modtool_features::buildmenu::{
    BuildMenuLayout, InsertMode, PoolListRow, apply_menu_modops, output_build_menu,
    output_pool_lists,
};
use modtool_features::editors::{RegionSet, TerrainType};
use modtool_features::export::{ExportRequest, ModToolData, product_icon_filename};
use modtool_features::modmanager::{AnnoModsFilter, get_anno_mods};
use modtool_features::public::{Amount, Influence, PublicFamily, PublicModel, Resolver};
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::ChildWindowFromPoint;

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, apply_about_outcome,
    apply_export_modtool_block, base_modtool_data, modtool_author, open_external_xml_editor,
    parse_import_guid, pick_id_cache, pick_import_object_seam, pick_model, pick_quick,
    restore_quick, save_form_quick_compat,
};
use crate::editor_tools::*;
use crate::finder_ui::FinderCatalog;
use crate::form::{Lang, MenuItemSpec, MenuSpec, translate};
use crate::form_data_public::{PUBLIC_CONTROLS, PUBLIC_MENUS, PUBLIC_WINDOW};
use crate::history_side::HistoryHost;
use crate::infomsg_ui::COL_BACK;
use crate::load_helpers::show_guid;
use crate::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::menu_panel::{self, MenuPanel, PanelHost, PanelObject, menu_use, set_rows_mode};
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::object_icon::{DEFAULT_BACKDROP, MOD_BACKDROP};
use crate::product::{GuidAllocator, TriggerState, free_guid_with_extra, parse_list_file_name};
use crate::quickload::QuickRequest;
use crate::resources::Resources;
use crate::save_tools::{self, ExportTriggers, SavedMod};
use crate::texts::GameTexts;
use crate::trigger_output::AssetPoolScope;
use crate::vehicle::modops_wrapper;

mod actions;
mod load;
mod save;
mod ships;
mod testing;

use load::get_effect_lists;
use ships::{YARD_MENU, add_installed_ships, yard_cell};

/// Building of the first start: the Trade Union.
pub const DEFAULT_PUBLIC_GUID: &str = "1010516";

/// `$G_ONLINE_BUILDMENU` (38332).
const ONLINE_BUILD_MENU_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";
const REGIONS: [&str; 4] = ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"];
const RESOLVERS: [(&str, Resolver); 4] = [
    ("$CHOSPITAL", Resolver::Hospital),
    ("$CFIRE", Resolver::Fire),
    ("$CPOLICE", Resolver::Police),
    ("$CPOLAR", Resolver::Arctic),
];
/// Cells of the ship list, three in a row.
const CELLS: usize = 9;

fn app_menus() -> &'static [MenuSpec] {
    static MENUS: OnceLock<Vec<MenuSpec>> = OnceLock::new();
    MENUS
        .get_or_init(|| {
            let mut menus = PUBLIC_MENUS.to_vec();
            menus.push(YARD_MENU);
            menus
        })
        .as_slice()
}

/// What no control holds.
struct Building {
    /// The asset that saving starts from.
    asset_xml: String,
    /// `$G_LASTGUID`
    source_guid: String,
    template: String,
    module: String,
    /// `IconFilename` of the loaded object.
    icon: String,
    /// `$YARDARRAY`
    ships: Vec<String>,
    /// The ships of the loaded object.
    loaded_ships: Vec<String>,
    /// Description as loaded; a changed one gets its own text GUID.
    loaded_description: String,
    /// Text GUIDs that belong to this object only.
    own_texts: Vec<String>,
}

pub struct PublicApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    building: Option<Building>,
    trigger: TriggerState,
    resolver: Option<Resolver>,
    /// First shown ship and the ship that the menu acts on.
    yard_start: usize,
    yard_selected: Option<usize>,
    current_icon: Option<String>,
    model_viewer: Option<ModelViewer>,
    menu_panel: MenuPanel,
    picker_seam: PickerSeam,
    quick_root_override: Option<PathBuf>,
    export_root_override: Option<PathBuf>,
    last_create_request: Option<crate::createmod_ui::CreateModRequest>,
    allocator: Option<GuidAllocator>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    export_status: Option<String>,
}

impl HistoryHost for PublicApp {
    fn history_context(&self) -> crate::history_side::HistoryContext<'_> {
        crate::history_side::HistoryContext {
            window: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            guid: self.guid(),
        }
    }

    fn load_from_history(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }
}

impl PublicApp {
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
        let mut window = PUBLIC_WINDOW;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            PUBLIC_CONTROLS,
            app_menus(),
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
        let allocator = crate::app::guid_allocator_from_options(&opts)?;
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            building: None,
            trigger: TriggerState {
                bind: crate::trigger_panel::bound(),
                ..TriggerState::default()
            },
            resolver: None,
            yard_start: 0,
            yard_selected: None,
            current_icon: None,
            model_viewer: None,
            menu_panel: MenuPanel::default(),
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            export_root_override: None,
            last_create_request: None,
            allocator,
            quit: false,
            next_editor: None,
            started: Instant::now(),
            bound_once: false,
            report_written: false,
            export_status: None,
        };
        app.initialise_controls();
        app.start_loading();
        if !app.loader.is_loading() {
            app.reveal();
        }
        Ok(app)
    }

    /// 73878-73901
    fn initialise_controls(&mut self) {
        let terrain = [
            "Solid ground",
            "Coast only",
            "Water only",
            "Water and coast",
        ]
        .map(|text| translate(self.lang, text));
        self.form
            .combo_set_items("$CBTERRAINTYPE", &terrain, Some(0));
        self.form.listview_set_column_width("$LTARGETLIST", 0, 290);
        self.form.fit_amount_fonts();
        self.form.set_text("$LBAPPTITLE", "");
        self.form.set_image(
            "$BTMODELVIEW",
            &self.resources,
            model_viewer_button_image(false),
        );
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.show_family("");
        self.with_panel(|panel, host| panel.reload(host));
        let _ = drain_events();
    }

    /// Tool windows shared by all editors.
    fn tools(&self) -> crate::editor_tools::Tools<'_> {
        crate::editor_tools::Tools {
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

    fn ask(&mut self, info: &str, default: &str, centred: bool) -> Option<String> {
        ask_value(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            info,
            default,
            centred,
        )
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
        self.quit = true;
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
        }
        self.write_report();
        crate::app::remember_editor_session(self.form.hwnd, self.lang);
        self.next_editor
    }

    /// Shows the editor once it has its object (`HIDEEMPTYGUI` 66000).
    fn reveal(&mut self) {
        let welcome = std::mem::take(&mut self.opts.welcome_help);
        crate::loading_screen::reveal(&self.form, welcome, self.lang, &self.resources);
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
                            self.form.set_text("$LBAPPTITLE", "");
                            self.reveal();
                        }
                        Err(error) => {
                            self.reveal();
                            self.warn(&format!("Could not load assets.xml:\n{error}"));
                        }
                    }
                }
            }
        }
    }

    fn warn(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x30);
    }

    fn dispatch(&mut self, event: UiEvent) {
        if self.dispatch_model_viewer(event) {
            return;
        }
        if self.history_event(&event) {
            return;
        }
        // A key press may name the control that has the focus.
        if let UiEvent::Key { vk, ctrl, .. } = event {
            self.handle_key(vk, ctrl);
            return;
        }
        if event.window() != self.form.hwnd as isize
            || self.with_panel(|panel, host| panel.event(&event, host))
        {
            return;
        }
        match event {
            UiEvent::Command { id, code, .. } => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.handle_command(var, code);
                }
            }
            UiEvent::MenuCommand { id, .. } => self.handle_menu_command(id),
            UiEvent::ContextMenu { target, .. } => self.right_click(target),
            UiEvent::AltClick { target, .. } => {
                if let Some(guid) = alt_click(&self.form, self.loaded.as_ref(), target) {
                    self.load_search_result_guid(&guid);
                }
            }
            UiEvent::Wheel { steps, x, y, .. } => {
                let cell = unsafe { ChildWindowFromPoint(self.form.hwnd, POINT { x, y }) };
                if self.form.var_by_hwnd(cell).and_then(yard_cell).is_some() {
                    self.scroll_shipyard(steps < 0);
                }
            }
            UiEvent::Close { .. } => {
                self.save_quick_state();
                self.quit = true;
            }
            UiEvent::Destroyed { .. } => self.quit = true,
            UiEvent::Notify { .. } | UiEvent::Key { .. } => {}
        }
    }

    /// Route events for the in-process model viewer (`$BTMODELVIEW`): events
    /// of the viewer window and `Esc` close it; closing drops the window and
    /// resets the button image.
    fn dispatch_model_viewer(&mut self, event: UiEvent) -> bool {
        let Some(viewer) = self.model_viewer.as_mut() else {
            return false;
        };
        let hwnd = viewer.hwnd() as isize;
        let targets_viewer = event.window() == hwnd;
        let escape = matches!(event, UiEvent::Key { vk: 0x1B, .. });
        if targets_viewer || escape {
            let closed = viewer.handle_event(event);
            if closed || viewer.is_closed() {
                self.model_viewer = None;
                self.form.set_image(
                    "$BTMODELVIEW",
                    &self.resources,
                    model_viewer_button_image(false),
                );
            }
            return true;
        }
        false
    }

    /// `CHECKKEYBOARD` (52123)
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 => self.request_editor(EditorKind::Farm),
            0x72 => self.request_editor(EditorKind::Factory),
            0x73 => self.request_editor(EditorKind::Item),
            0x74 => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => {}
            0x76 => self.toggle_model_viewer(),
            0x77 => self.open_xml_search_dialog(),
            0x78 => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn right_click(&mut self, target: isize) {
        let var = self.form.var_by_hwnd(target as HWND);
        let command = match var {
            Some(owner @ ("$BTFINDERCUR" | "$DEFTOOLS")) => self.form.show_menu_at(owner, true),
            Some("$IRESOLVERCOUNT") => {
                // 73924
                let count = self
                    .form
                    .text("$IRESOLVERCOUNT")
                    .trim()
                    .parse()
                    .unwrap_or(0);
                let count = (count - 1).max(1);
                self.form.set_text("$IRESOLVERCOUNT", &count.to_string());
                return;
            }
            _ => match var.and_then(yard_cell) {
                Some(cell) => {
                    self.select_ship(cell);
                    self.form.show_menu_var("$MPUBLICYARDCONTEXT", true)
                }
                None => {
                    right_click(&self.form, &self.icons(), crate::mouse::PUBLIC, target);
                    return;
                }
            },
        };
        if let Some(command) = command {
            self.handle_menu_command(command);
        }
    }

    fn trigger_command(&mut self, var: &str, code: u16) -> bool {
        let guid = self.guid();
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
        .command(var, code, &self.trigger);
        let Some(new) = new else {
            return false;
        };
        self.trigger = new;
        self.check_resolver();
        true
    }

    /// The two groups of radio buttons are one for Windows.
    fn check_resolver(&self) {
        for (var, resolver) in RESOLVERS {
            self.form.set_checked(var, self.resolver == Some(resolver));
        }
    }

    fn handle_command(&mut self, var: &'static str, code: u16) {
        if self.trigger_command(var, code) {
            return;
        }
        if var == "$CBTERRAINTYPE" && code == 1 {
            // UPDATEDECALOPTION
            let water = self.form.combo_selected(var).unwrap_or(0) > 0;
            self.form.set_enabled_var("$CADDDECAL", water);
            return;
        }
        if code != 0 {
            return;
        }
        if let Some((_, resolver)) = RESOLVERS.into_iter().find(|(radio, _)| *radio == var) {
            self.resolver = Some(resolver);
            crate::trigger_panel::show_mode(&self.form, self.trigger.mode);
            self.check_resolver();
            return;
        }
        if REGIONS.contains(&var) {
            self.convert_region();
            return;
        }
        if let Some(cell) = yard_cell(var) {
            if !self.select_ship(cell) {
                self.add_ship();
            }
            return;
        }
        if self.product_command(var) {
            return;
        }
        match var {
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$DEFEXPORT" => self.export(),
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTGETFRESHGUID" => {
                let name = self.form.text("$INAME");
                if let Some(name) = self.ask("New object:", &name, false) {
                    self.new_object(&name);
                }
            }
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload_current(),
            "$BTHELP" => self.open_help("#publiceditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targets"),
            "$BTHELPBUILDMENU" => self.open_help("#buildmenu"),
            "$BTINFOREGION" => self.open_help("#Region"),
            "$BTONLINEHELPBUILDMENU" => crate::shell::open(ONLINE_BUILD_MENU_URL),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.reopen();
                }
            }
            "$BTFINDER" => {
                if let Err(error) = open_external_xml_editor(self.form.hwnd, &self.resources) {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x40);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => self.pick_object_id(),
            "$BTSHOWMYITEMS" => self.show_related_items(),
            "$BTCHOOSEINFLUENCECOSTTYPE" => self.choose_influence_type(),
            "$BTPEEK" => self.peek_target_list(),
            "$BTADDTARGETGROUP" => {
                let picked = self.quick_load(&QuickRequest::new("#_lEffects", -1).multi());
                self.add_effects(&picked);
            }
            "$BTTARGETDEL" => self.form.listview_delete_selected("$LTARGETLIST"),
            "$BTTARGETCLEAR" => self.form.listview_clear("$LTARGETLIST"),
            "$BTTARGETDEF" => {
                if let Some(guid) = self.source_guid() {
                    let files = self.resources.editor_files.as_deref();
                    self.show_effects(&get_effect_lists(files, &guid));
                }
            }
            "$BTRESTOREYARD" => self.restore_ships(),
            "$BTSHIPYARDUP" => self.scroll_shipyard(false),
            "$BTSHIPYARDDOWN" => self.scroll_shipyard(true),
            "$IPICKINGASSET" => self.pick_warehouse(var, "$IPICKINGASSETGUID"),
            "$IWAREHOUSEUPGRADE" => self.pick_warehouse(var, "$IWAREHOUSEUPGRADEGUID"),
            "$IPICKINGASSETLOAD" => self.load_named("$IPICKINGASSETGUID"),
            "$IWAREHOUSENEXT" => self.load_named("$IWAREHOUSEUPGRADEGUID"),
            "$BTMODEL" => {
                let current = self.form.text("$IMODELGUID");
                if let Some(guid) = pick_model(
                    &mut self.picker_seam,
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    Some(current.trim()).filter(|guid| !guid.is_empty()),
                ) {
                    self.set_model_guid(&guid);
                }
            }
            "$BTMODELVIEW" => self.toggle_model_viewer(),
            "$BTMODELDEF" => {
                if let Some(guid) = self.source_guid() {
                    self.set_model_guid(&guid);
                }
            }
            "$BTSOUND" => {
                if let Some(guid) = self.pick_one("#_tFarms;#_tFactories", 1) {
                    self.set_sound(&guid);
                }
            }
            "$BTSOUNDDEF" => {
                let Some(guid) = self.source_guid() else {
                    return;
                };
                if menu_panel::is_mod(&guid) {
                    let text = translate(self.lang, "Not available with exported objects");
                    self.tools().info(&text, 2000, COL_BACK);
                } else {
                    self.set_sound(&guid);
                }
            }
            _ => {}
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
            }
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => crate::worldmap_app::open(self.form.hwnd, &self.opts),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            "$M_IGNOREMODS" => {
                if self.tools().open_ignore_mods() {
                    self.with_panel(|panel, host| panel.reload(host));
                }
            }
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => self.yard_command(var),
        }
    }

    /// Run `action` on the build-menu panel.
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
        let regions = self.regions();
        PanelObject {
            guid: self.guid(),
            name: self.form.text("$INAME"),
            icon: self.current_icon_path().unwrap_or_default(),
            chain: None,
            regions: [
                regions.moderate,
                regions.colony01,
                regions.arctic,
                regions.africa,
            ],
            triggers: self.trigger.clone(),
        }
    }

    fn build_report(&self) -> String {
        format!(
            "editor: Public (Public)\nassets_loaded: {}\ntexts_entries: {}\nmain_child_windows: {}\nmodel: {:?}\n{}",
            self.loaded.is_some(),
            self.texts.len(),
            crate::native::inspect::children(self.form.hwnd).len(),
            self.read_form(),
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
