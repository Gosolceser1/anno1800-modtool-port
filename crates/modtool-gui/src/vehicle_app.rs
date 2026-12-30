//! Vehicle (ship) editor window: `CREATEVEHICLEGUI` 61510-61808 and the event
//! loop `VEHICLE_EDITOR` 73552-73861 over [`VehicleState`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect,
};

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::Document;
use modtool_features::docklands::TradeRouteSettings;
use modtool_features::editors_objects::{
    CostItem, GlobalTradeSettings, MaintenanceItem, ShipyardState, VEHICLE_TEMPLATES, VehicleModel,
    VehicleSaveOptions, autoit_int, clean_string, list_shipyard_mods, modops_document,
};
use modtool_features::export::product_icon_filename;
use modtool_features::settings::Settings;

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, Prompt, apply_export_modtool_block,
    apply_trigger_target_pick, base_modtool_data, build_prompt, modtool_author, pick_model,
    pick_quick, pick_trigger_target, trigger_target_kind_for_var, trigger_target_var_names,
};
use crate::editor_tools::*;
use crate::finder_ui::FinderCatalog;
use crate::form::{Kind, Lang, translate};
use crate::form_data_vehicle::{VEHICLE_CONTROLS, VEHICLE_MENUS, VEHICLE_WINDOW};
use crate::history_side::HistoryHost;
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::infomsg_ui::{COL_BACK, COL_GREEN, COL_RED, COL_YELLOW};
use crate::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::product::{GuidAllocator, TriggerMode, free_guid_with_extra};
use crate::quickload::QuickRequest;
use crate::resources::Resources;
use crate::save_tools::{self, ExportTriggers, SavedMod};
use crate::texts::GameTexts;
use crate::trigger_output::AssetPoolScope;
use crate::vehicle::{
    DEFAULT_SHIPYARD_GUID, DEFAULT_VEHICLE_GUID, ProjectileEntry, VehicleState, is_mod_guid,
    mesh_placement_index, mesh_placement_items, mesh_placement_value, modops_wrapper,
    path_planner_index, path_planner_items, path_planner_value, projectile_entries,
};
use crate::vehicle_skins::{Skin, all_skins};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    CloneObject,
}

/// Result of writing the ship itself.
struct ExportOutcome {
    asset_xml: String,
    notes: Vec<String>,
    changed: bool,
}

struct VehicleExportBundle {
    guid: String,
    description_guid: String,
    name: String,
    description: String,
    output: String,
    /// Skins written into the ship's mod.
    skins: Vec<Skin>,
    modtool_data: modtool_features::export::ModToolData,
    author: String,
    /// `$GGUIDCOLLECTOR` part of the triggers.
    collector: String,
    notes: Vec<String>,
    changed: bool,
}

pub struct VehicleApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    state: Option<VehicleState>,
    current_icon: Option<String>,
    /// Shipyard list the menu of `$BTSAVETRADE` edits (`$YARDARRAY`).
    yard: Option<ShipyardState>,
    projectiles: Vec<ProjectileEntry>,
    /// `$G_AUTOSHIPCARGO` (default 1): UI-global auto cargo flag.
    auto_cargo: bool,
    /// UI-global trade/route settings shown in `$TRADEROUTEPROPERTIES*` etc.;
    /// mirrored into `state.trade` for `VehicleEditor::update_auto_cargo`.
    trade: GlobalTradeSettings,
    /// Registered creator GUID range (`--creator` + `--guid-registry`),
    /// `None` = legacy `1400000000+` allocation.
    allocator: Option<GuidAllocator>,
    prompt: Option<Prompt>,
    prompt_action: Option<PromptAction>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    help_panel: Option<HtmlPanel>,
    /// In-process model viewer (`$BTMODELVIEW` toggle).
    model_viewer: Option<ModelViewer>,
    /// One-shot test seam for the modal picker helpers.
    picker_seam: PickerSeam,
    /// Test/evidence override for the writable quicksave workspace root.
    quick_root_override: Option<PathBuf>,
    /// Test seam: writable `@ScriptDir` for F14 exports.
    export_root_override: Option<PathBuf>,
    /// Last F14 `CREATEMOD` request built by an export (test seam).
    last_create_request: Option<crate::createmod_ui::CreateModRequest>,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    export_status: Option<String>,
}

/// Trimmed non-empty text -> `Some`, otherwise `None`.
fn opt_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn show_opt(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

/// Next free GUID (`GETFREEGUID`, 57401) that is not one of `taken`.
fn allocate_guid(
    loaded: &LoadedCatalog,
    allocator: Option<&GuidAllocator>,
    taken: &[&str],
) -> String {
    let extra_used: Vec<u32> = taken
        .iter()
        .filter_map(|guid| guid.trim().parse::<u32>().ok())
        .collect();
    free_guid_with_extra(loaded, allocator, &extra_used)
}

/// Mutable borrow of the trade setting behind one GUI control.
fn trade_field_mut<'a>(trade: &'a mut GlobalTradeSettings, var: &str) -> Option<&'a mut String> {
    match var {
        "$TRADEROUTEPROPERTIES[0]" => Some(&mut trade.max_good_transfer_amount_normal),
        "$TRADEROUTEPROPERTIES[1]" => Some(&mut trade.max_trade_actions_per_station_normal),
        "$TRADEROUTEPROPERTIES[2]" => Some(&mut trade.max_good_transfer_amount_oil),
        "$TRADEROUTEPROPERTIES[3]" => Some(&mut trade.max_trade_actions_per_station_oil),
        "$TRADEROUTEPROPERTIES[4]" => Some(&mut trade.max_good_transfer_amount_charter),
        "$IHARBOURRANGE" => Some(&mut trade.harbour_range),
        "$TRADERREROLLINTERVALL" => Some(&mut trade.trader_reroll_interval),
        "$TRADERREROLLCOSTBASE" => Some(&mut trade.trader_reroll_cost_base),
        "$TRADERREROLLCOSTINCREASE" => Some(&mut trade.trader_reroll_cost_increase),
        _ => None,
    }
}

fn walking_field_mut(model: &mut VehicleModel, index: usize) -> Option<&mut Option<String>> {
    let walking = &mut model.walking;
    match index {
        0 => Some(&mut walking.forward_speed),
        1 => Some(&mut walking.acceleration),
        2 => Some(&mut walking.deceleration),
        3 => Some(&mut walking.turn_radius),
        4 => Some(&mut walking.turn_speed),
        5 => Some(&mut walking.turn_speed_in_place),
        6 => Some(&mut walking.leaning_max_angle),
        7 => Some(&mut walking.wind_min_slowdown_factor),
        8 => Some(&mut walking.wind_max_speedup_factor),
        _ => None,
    }
}

fn walking_field(model: &VehicleModel, index: usize) -> Option<&Option<String>> {
    let walking = &model.walking;
    match index {
        0 => Some(&walking.forward_speed),
        1 => Some(&walking.acceleration),
        2 => Some(&walking.deceleration),
        3 => Some(&walking.turn_radius),
        4 => Some(&walking.turn_speed),
        5 => Some(&walking.turn_speed_in_place),
        6 => Some(&walking.leaning_max_angle),
        7 => Some(&walking.wind_min_slowdown_factor),
        8 => Some(&walking.wind_max_speedup_factor),
        _ => None,
    }
}

fn attacker_field_mut(model: &mut VehicleModel, index: usize) -> Option<&mut Option<String>> {
    let attacker = &mut model.attacker;
    match index {
        0 => Some(&mut attacker.attack_range),
        1 => Some(&mut attacker.line_of_sight_range),
        2 => Some(&mut attacker.reload_time),
        3 => Some(&mut attacker.base_damage),
        4 => Some(&mut attacker.accuracy_base),
        5 => Some(&mut attacker.accuracy_increase_over_distance),
        6 => Some(&mut attacker.accuracy_speed_decay),
        7 => Some(&mut attacker.projectile_count),
        _ => None,
    }
}

fn attacker_field(model: &VehicleModel, index: usize) -> Option<&Option<String>> {
    let attacker = &model.attacker;
    match index {
        0 => Some(&attacker.attack_range),
        1 => Some(&attacker.line_of_sight_range),
        2 => Some(&attacker.reload_time),
        3 => Some(&attacker.base_damage),
        4 => Some(&attacker.accuracy_base),
        5 => Some(&attacker.accuracy_increase_over_distance),
        6 => Some(&attacker.accuracy_speed_decay),
        7 => Some(&attacker.projectile_count),
        _ => None,
    }
}

fn attackable_field_mut(model: &mut VehicleModel, index: usize) -> Option<&mut Option<String>> {
    let attackable = &mut model.attackable;
    match index {
        0 => Some(&mut attackable.maximum_hit_points),
        1 => Some(&mut attackable.self_heal_per_heal_tick),
        2 => Some(&mut attackable.accuracy_width),
        3 => Some(&mut attackable.alert_range),
        4 => Some(&mut attackable.self_heal_paused_time_if_attacked),
        5 => Some(&mut attackable.can_be_attacked_by_player),
        _ => None,
    }
}

fn attackable_field(model: &VehicleModel, index: usize) -> Option<&Option<String>> {
    let attackable = &model.attackable;
    match index {
        0 => Some(&attackable.maximum_hit_points),
        1 => Some(&attackable.self_heal_per_heal_tick),
        2 => Some(&attackable.accuracy_width),
        3 => Some(&attackable.alert_range),
        4 => Some(&attackable.self_heal_paused_time_if_attacked),
        5 => Some(&attackable.can_be_attacked_by_player),
        _ => None,
    }
}

/// Write `model.costs[index]` field, extending with empty `CostItem`s only
/// when a non-empty value is typed (`None` clears an existing slot field).
fn set_cost_field(costs: &mut Vec<CostItem>, index: usize, value: &str, ingredient: bool) {
    let Some(text) = opt_text(value) else {
        if let Some(item) = costs.get_mut(index) {
            if ingredient {
                item.ingredient = None;
            } else {
                item.amount = None;
            }
        }
        return;
    };
    if costs.len() <= index {
        costs.resize(index + 1, CostItem::default());
    }
    let item = &mut costs[index];
    if ingredient {
        item.ingredient = Some(text);
    } else {
        item.amount = Some(text);
    }
}

/// Write `model.maintenances[index].product`, extending only for non-empty
/// typed text.
fn set_maintenance_field(maintenances: &mut Vec<MaintenanceItem>, index: usize, value: &str) {
    let Some(text) = opt_text(value) else {
        if let Some(item) = maintenances.get_mut(index) {
            item.product = None;
        }
        return;
    };
    if maintenances.len() <= index {
        maintenances.resize(index + 1, MaintenanceItem::default());
    }
    maintenances[index].product = Some(text);
}

/// The ship as `SAVEVEHICLE` (59404-59557) writes it. `state.source_xml`
/// becomes the written asset.
fn build_export(
    state: &mut VehicleState,
    loaded: &LoadedCatalog,
    editor_files: Option<&Path>,
    allocator: Option<&GuidAllocator>,
    own_icon: bool,
) -> Result<ExportOutcome, String> {
    // 59404: a changed description gets a text of its own.
    if state.description != state.baseline_description {
        state.description_guid =
            allocate_guid(loaded, allocator, &[state.guid(), &state.description_guid]);
        state.baseline_description = state.description.clone();
    }
    let mut options = VehicleSaveOptions::default();
    // OUTPUTMODEL (54613)
    if let Some(model_guid) = &state.editor.model.model_guid
        && state.editor.model.model_guid != state.editor.baseline.model_guid
    {
        options.model_filename_for_guid =
            crate::app::model_path_for_guid(Some(loaded), editor_files, model_guid);
    }
    let model = &mut state.editor.model;
    model.standard.info_description = Some(state.description_guid.clone());
    if own_icon {
        model.standard.icon_filename = Some(product_icon_filename(&state.name));
    }
    model.expedition.item_difficulties = Some("Hard".to_owned());
    model.expedition.fluff_text = Some(state.description_guid.clone());

    let mut document = Document::parse(&state.source_xml).map_err(|error| error.to_string())?;
    let asset = document
        .root_element()
        .ok_or("the ship has no <Asset> element")?;
    let report = state
        .editor
        .save_node(&mut document, asset, &options)
        .map_err(|error| format!("could not update the ship: {error}"))?;
    // A new name alone does not bring a new icon file.
    if let Some(icon) = &state.editor.model.standard.icon_filename
        && let Some(node) =
            document.find_path(asset, &["Values", "Standard", "IconFilename"])
    {
        document
            .set_text_content(node, icon)
            .map_err(|error| error.to_string())?;
    }
    let mut unwanted = Vec::new();
    // 59511
    if !state
        .editor
        .model
        .template
        .to_lowercase()
        .contains("permit")
    {
        unwanted.push(["Values", "BuildPermit"].as_slice());
    }
    // 59556
    if state.editor.model.selectable == Some(true) {
        unwanted.push(&["Values", "Selection", "GUIType"]);
    }
    for path in unwanted {
        if let Some(node) = document.find_path(asset, path) {
            document.remove(node).map_err(|error| error.to_string())?;
        }
    }
    state.source_xml = serialize_asset_xml(&document, asset).map_err(|error| error.to_string())?;
    Ok(ExportOutcome {
        asset_xml: state.source_xml.clone(),
        notes: report.warnings,
        changed: report.changed,
    })
}

impl crate::history_side::HistoryHost for VehicleApp {
    fn history_context(&self) -> crate::history_side::HistoryContext<'_> {
        crate::history_side::HistoryContext {
            window: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            guid: self.state.as_ref().map(|m| m.guid().to_owned()).unwrap_or_default(),
        }
    }

    fn load_from_history(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }
}

impl VehicleApp {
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

    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let allocator = crate::app::guid_allocator_from_options(&opts)?;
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
                position: match (opts.x, opts.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                },
                owner: None,
                manual_guid: opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            state: None,
            current_icon: None,
            yard: None,
            projectiles: Vec::new(),
            auto_cargo: true,
            trade: GlobalTradeSettings::defaults(),
            allocator,
            prompt: None,
            prompt_action: None,
            help_panel: None,
            model_viewer: None,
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
        if crate::paths::uses_home()
            && let Ok(load) = Settings::load(&crate::paths::home(&app.resources))
        {
            app.auto_cargo = load.settings.auto_ship_cargo;
        }
        app.initialise_controls();
        if crate::paths::uses_home() {
            // LOADTRADEROUTE(0): silent at the start.
            app.load_trade(false);
        }
        app.form.show();
        if app.opts.welcome_help
            && let Some(anchor) = crate::app::welcome_anchor_if_due(&app.resources, app.lang)
        {
            app.open_help(&anchor);
        }
        app.start_loading();
        Ok(app)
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

    fn text_for(&self, guid: &str) -> String {
        if guid.is_empty() {
            String::new()
        } else {
            self.texts.text_for_id(guid)
        }
    }

    /// Initial control state from `VEHICLE_EDITOR` 73566–73598:
    /// combo items (`$CPATHPLANNERLAYER`, `$CMESHPLACEMENT`, `$CPROJECTILE`),
    /// trigger radio "Always", `$AUTOSHIPCARGO` and the
    /// `RESETGLOBALSETTINGS` defaults.
    fn initialise_controls(&mut self) {
        let path_items = path_planner_items(self.lang);
        self.form
            .combo_set_items("$CPATHPLANNERLAYER", &path_items, Some(0));
        let mesh_items = mesh_placement_items(self.lang);
        self.form
            .combo_set_items("$CMESHPLACEMENT", &mesh_items, Some(0));
        self.projectiles = projectile_entries(self.resources.editor_files.as_deref(), self.lang);
        let mut projectile_items = vec!["---".to_owned()];
        projectile_items.extend(self.projectiles.iter().map(|entry| entry.display.clone()));
        self.form
            .comboex_set_items("$CPROJECTILE", &projectile_items, None);
        self.form.set_text("$LBAPPTITLE", "");
        if let Some(state) = self.state.as_ref() {
            self.form.set_checked(
                "$CSPECIALMOVEMENTTYPE",
                state.editor.model.air_constant_height,
            );
        }
        self.form.set_checked("$AUTOSHIPCARGO", self.auto_cargo);
        self.form.set_checked("$CTRIGGERTRUE", true);
        self.apply_trigger_mode(TriggerMode::Always);
        self.show_trade_controls();
        if self.auto_cargo {
            self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_GREEN));
        } else {
            self.form.set_bk_color_var("$ICARGOSTACK", Some(COL_BACK));
        }
    }

    /// Write the UI-global trade settings into their form controls
    /// (`RESETGLOBALSETTINGS` 73540–73551).
    fn show_trade_controls(&self) {
        let trade = &self.trade;
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[0]",
            &trade.max_good_transfer_amount_normal,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[1]",
            &trade.max_trade_actions_per_station_normal,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[2]",
            &trade.max_good_transfer_amount_oil,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[3]",
            &trade.max_trade_actions_per_station_oil,
        );
        self.form.set_text(
            "$TRADEROUTEPROPERTIES[4]",
            &trade.max_good_transfer_amount_charter,
        );
        self.form.set_text("$IHARBOURRANGE", &trade.harbour_range);
        // `$TRADERREROLLINTERVALL` is not part of the Vehicle form inventory;
        // set_text is a no-op when the control is absent.
        self.form
            .set_text("$TRADERREROLLINTERVALL", &trade.trader_reroll_interval);
        self.form
            .set_text("$TRADERREROLLCOSTBASE", &trade.trader_reroll_cost_base);
        self.form.set_text(
            "$TRADERREROLLCOSTINCREASE",
            &trade.trader_reroll_cost_increase,
        );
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
            if self.opts.exit_after_bind && self.bound_once && !self.report_written {
                self.write_report();
            }
            if self.opts.exit_after_bind && self.bound_once {
                self.quit = true;
            }
            if self.quit {
                break;
            }
            if let Some(deadline) = deadline {
                if Instant::now() >= deadline {
                    self.write_report();
                    self.quit = true;
                    break;
                }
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
        if let Some(prompt) = self.prompt.take() {
            drop(prompt);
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
                LoaderEvent::Finished(result) => match *result {
                    Ok(loaded) => {
                        self.loaded = Some(loaded);
                        self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
                        self.bind_default();
                        self.form.set_text("$LBAPPTITLE", "");
                    }
                    Err(error) => {
                        self.form.set_text("$LBAPPTITLE", "");
                        if !self.load_error_reported {
                            self.load_error_reported = true;
                            message_box(
                                self.form.hwnd,
                                &format!("Could not load assets.xml:\n{error}"),
                                APP_TITLE,
                                0x30,
                            );
                        }
                    }
                },
            }
        }
    }

    fn requested_guid(&self) -> String {
        self.opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| save_tools::last_object(&self.resources, EditorKind::Vehicle))
            .unwrap_or_else(|| DEFAULT_VEHICLE_GUID.to_owned())
    }

    /// Load the requested ship, otherwise the default one or the first ship of
    /// the catalog.
    fn bind_default(&mut self) {
        self.load_yard();
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self.requested_guid();
        let guid = [requested.as_str(), DEFAULT_VEHICLE_GUID]
            .into_iter()
            .find(|guid| loaded.find_object(guid).is_some())
            .map(str::to_owned)
            .or_else(|| {
                let assets = &loaded.catalog.assets;
                let ship = assets.iter().find(|asset| {
                    VEHICLE_TEMPLATES.contains(&asset.effective_template.as_str())
                        || VEHICLE_TEMPLATES.contains(&asset.template.as_str())
                });
                ship.map(|asset| asset.guid.clone())
            });
        self.load_vehicle(guid.as_deref().unwrap_or(&requested));
        if self.state.is_some() {
            self.load_quick_state();
        }
    }

    /// `LOADVEHICLEXML` (58927).
    fn load_vehicle(&mut self, guid: &str) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let editor_files = self.resources.editor_files.clone();
        let mut state = match VehicleState::load(
            loaded,
            guid,
            editor_files.as_deref(),
            &self.texts,
            self.lang,
        ) {
            Ok(state) => state,
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                return;
            }
        };
        write_current_asset(&self.resources, guid, &state.source_xml);
        // The trade settings belong to the window, not to the ship.
        state.trade = self.trade.clone();
        self.add_to_history(guid);
        let home = crate::paths::uses_home();
        if home
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                guid,
                &state.trigger,
                AssetPoolScope::Default,
                false,
            )
        {
            state.trigger = trigger;
        }
        // LOADMODTOOLDATA (48852)
        if let Some(block) = save_tools::load_modtool_block(editor_files.as_deref(), guid) {
            save_tools::show_modtool_block(&self.form, self.lang, &block);
            if let Some(trigger) = &block.data.trigger_state {
                state.trigger = trigger_state_from_output(trigger, &self.texts);
            }
        }
        if home {
            let home = crate::paths::home(&self.resources);
            save_tools::remember_last_object(&home, EditorKind::Vehicle, guid);
        }
        self.current_icon = state.editor.model.standard.icon_filename.clone();
        self.state = Some(state);
        self.sync_form_from_model();
        self.bound_once = true;
        self.form.set_text("$LBAPPTITLE", "");
    }

    /// `LOADSHIPYARDS` (59157): the list of the last saved ship, otherwise the
    /// game's sailing shipyard.
    fn load_yard(&mut self) {
        let saved = if crate::paths::uses_home() {
            fs::read(self.last_yard_path())
                .ok()
                .and_then(|bytes| Document::parse_bytes(&bytes).ok())
                .and_then(|document| ShipyardState::load(&document))
        } else {
            None
        };
        self.yard = saved.or_else(|| {
            let (document, asset) =
                asset_copy(self.loaded.as_ref()?, DEFAULT_SHIPYARD_GUID).ok()?;
            ShipyardState::from_asset(&document, asset)
        });
    }

    fn last_yard_path(&self) -> PathBuf {
        crate::paths::home(&self.resources)
            .join("Temp")
            .join("last_yard.xml")
    }

    /// `SAVESHIPYARDS` (59448).
    fn save_yard(&self) {
        let Some(requests) = self.yard.as_ref().and_then(|yard| yard.replace_modops().ok()) else {
            return;
        };
        let path = self.last_yard_path();
        if crate::paths::uses_home()
            && let Err(error) = fs::write(&path, modops_document(&requests))
        {
            eprintln!("warning: {}: {error}", path.display());
        }
    }

    // -----------------------------------------------------------------
    // Model -> form
    // -----------------------------------------------------------------

    /// `__LOADVEHICLEXML` 58960–59118 + `XMLREADEXPEDITION` +
    /// `XMLGETCOSTSFARMSFACTORIES` + `UPDATEAUTOCARGO`.
    fn sync_form_from_model(&mut self) {
        let Some(state) = self.state.clone() else {
            return;
        };
        {
            let model = &state.editor.model;
            let form = &self.form;
            form.set_text("$IGUID", state.guid());
            form.set_bk_color_var(
                "$IGUID",
                Some(if is_mod_guid(state.guid()) {
                    COL_YELLOW
                } else {
                    COL_BACK
                }),
            );
            form.set_text("$IGUID_D", &state.description_guid);
            form.set_text("$INAME", &state.name);
            form.set_text("$IDESC", &state.description);
            form.set_text("$BTTEMPLATE", &model.template);
            let icon = self.current_icon.clone().unwrap_or_default();
            self.icons().update_icon(form, &icon, "back_factory.bmp");

            // `$CPROJECTILE`: match `Attacker/ProjectileAsset` numerically
            // against the ComboBoxEx item params (index 0 is "---").
            let projectile = model
                .projectile_asset
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let selected = projectile.and_then(|value| {
                self.projectiles.iter().position(|entry| {
                    entry.guid == value || autoit_int(&entry.guid) == autoit_int(value)
                })
            });
            match selected {
                Some(index) => form.comboex_select("$CPROJECTILE", index + 1),
                None => form.comboex_clear_selection("$CPROJECTILE"),
            }

            // Skins list (`Object/Skins/SkinList/Item/SkinAssetGuid`).
            form.listview_clear("$LSKINS");
            for skin in &model.skins {
                form.listview_add_row("$LSKINS", &[self.text_for(skin), skin.clone()]);
            }

            // Model variation.
            form.set_text("$IMODELGUID", &state.model_guid);
            form.set_text("$BTMODEL", &state.model_label);
            form.update_tip("$BTMODEL", &state.model_guid);

            // Checkboxes.
            form.set_checked("$CSHIPSELECTABLE", model.selectable_checkbox());
            form.set_checked("$CSHIPMULTISELECTABLE", model.multi_selectable_checkbox());
            form.set_checked("$CSPECIALMOVEMENTTYPE", model.air_constant_height);

            // Combos.
            form.combo_select(
                "$CMESHPLACEMENT",
                mesh_placement_index(model.mesh_placement.as_deref()).unwrap_or(0),
            );
            form.combo_select(
                "$CPATHPLANNERLAYER",
                path_planner_index(model.path_planner_layer.as_deref()).unwrap_or(0),
            );

            // Item container / maintenance / influence / crafting time.
            form.set_text("$INUMITEMSLOTS", &show_opt(&model.socket_count));
            form.set_text("$INUMCARGOSLOTS", &show_opt(&model.slot_count));
            form.set_text("$ICARGOSTACK", &show_opt(&model.stack_limit));
            form.set_text("$IMAINTENANCE", &show_opt(&model.ship_maintenance));
            form.set_text("$IINFLUENCE", &show_opt(&model.influence_cost_points));
            form.set_text("$ICRAFTINGTIME", &show_opt(&model.crafting_time_seconds));
            form.set_text("$IFIXEDCARGOGUID", &show_opt(&model.fixed_slot_content));
            form.set_text("$BTFIXEDCARGO", &state.fixed_cargo_label);

            // Walking / Attacker / Attackable property inputs.
            for index in 0..9 {
                if let Some(field) = walking_field(model, index) {
                    form.set_text(&format!("$VEHICLEPROPERTIES[{index}]"), &show_opt(field));
                }
            }
            for index in 0..8 {
                if let Some(field) = attacker_field(model, index) {
                    form.set_text(&format!("$ATTACKERPROPERTIES[{index}]"), &show_opt(field));
                }
            }
            for index in 0..5 {
                if let Some(field) = attackable_field(model, index) {
                    form.set_text(&format!("$ATTACKABLEPROPERTIES[{index}]"), &show_opt(field));
                }
            }
            // `$ATTACKABLEPROPERTIES[5]` is a push button showing "0"/"1".
            match model.attackable.can_be_attacked_by_player.as_deref() {
                Some(value) => {
                    form.set_text("$ATTACKABLEPROPERTIES[5]", value);
                    form.set_bk_color_var(
                        "$ATTACKABLEPROPERTIES[5]",
                        Some(if autoit_int(value) == 0 {
                            COL_RED
                        } else {
                            COL_GREEN
                        }),
                    );
                }
                None => {
                    form.set_text("$ATTACKABLEPROPERTIES[5]", "");
                    form.set_bk_color_var("$ATTACKABLEPROPERTIES[5]", Some(COL_BACK));
                }
            }

            // Costs: 4 visible amount inputs, 6 hidden ingredient GUIDs.
            for index in 0..4 {
                let amount = model
                    .costs
                    .get(index)
                    .and_then(|item| item.amount.as_deref())
                    .unwrap_or("");
                form.set_text(&format!("$IAMOUNT{}", index + 1), amount);
            }
            for index in 0..6 {
                let ingredient = model
                    .costs
                    .get(index)
                    .and_then(|item| item.ingredient.as_deref())
                    .unwrap_or("");
                form.set_text(&format!("$IINGREDIENTGUID{}", index + 1), ingredient);
            }
            for index in 0..4 {
                let ingredient = model
                    .costs
                    .get(index)
                    .and_then(|item| item.ingredient.as_deref())
                    .unwrap_or("");
                self.icons().set_png(
                    form,
                    &format!("$BTINGREDIENT{}", index + 1),
                    ingredient,
                    "back_factory.bmp",
                );
            }
            // Hidden maintenance GUID inputs.
            for index in 0..2 {
                let product = model
                    .maintenances
                    .get(index)
                    .and_then(|item| item.product.as_deref())
                    .unwrap_or("");
                form.set_text(&format!("$IMAINTENANCEGUID{}", index + 1), product);
                self.icons().set_png(
                    form,
                    &format!("$BTMAINTENANCE{}", index + 1),
                    product,
                    "back_factory.bmp",
                );
            }

            // Expedition (`XMLREADEXPEDITION`).
            form.set_text("$IEXPBASEMORALE", &show_opt(&model.expedition.base_morale));
            let rows = state.expedition_rows(self.resources.editor_files.as_deref(), &self.texts);
            for (index, (label, amount, attribute)) in rows.iter().enumerate() {
                form.set_text(&format!("$BTEXP{}", index + 1), label);
                form.set_text(&format!("$IEXP{}", index + 1), amount);
                form.set_text(&format!("$IEXPGUID{}", index + 1), attribute);
            }

            // Trade settings and auto cargo checkbox.
            self.show_trade_controls();
            form.set_checked("$AUTOSHIPCARGO", self.auto_cargo);

            // Trigger panel.
            self.sync_trigger_values(&state.trigger);
            self.apply_trigger_mode(state.trigger.mode);
        }
        // `UPDATEAUTOCARGO` runs after every load (LOADVEHICLEXML 58945).
        self.apply_update_auto_cargo();
    }

    /// `HANDLETRIGGERRADIO` 57322–57390: radio state and
    /// enable/disable/visibility of the population/object target controls.
    fn apply_trigger_mode(&self, mode: TriggerMode) {
        let radios = [
            ("$CTRIGGERTRUE", TriggerMode::Always),
            ("$CTRIGGERPOPULATION", TriggerMode::Population),
            ("$CTRIGGEROBJECT", TriggerMode::Objects),
            ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
        ];
        for (var, radio_mode) in radios {
            self.form.set_checked(var, radio_mode == mode);
        }
        let labels = ["$LBLTRIG1", "$LBLTRIG2"];
        let pop_controls = [
            "$BTTRIGGERUNHIDEPOPULATION",
            "$BTTRIGGERUNLOCKPOPULATION",
            "$ITRIGGERUNHIDEPOPULATION",
            "$ITRIGGERUNLOCKPOPULATION",
        ];
        let obj_buttons = ["$BTTRIGGERUNHIDEOBJECT", "$BTTRIGGERUNLOCKOBJECT"];
        let obj_inputs = ["$ITRIGGERUNHIDEOBJECT", "$ITRIGGERUNLOCKOBJECT"];
        match mode {
            TriggerMode::Always => {
                for var in labels {
                    self.form.set_enabled_var(var, false);
                }
                for var in pop_controls
                    .iter()
                    .chain(obj_buttons.iter())
                    .chain(obj_inputs.iter())
                {
                    self.form.set_enabled_var(var, false);
                }
            }
            TriggerMode::Population => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in obj_buttons.iter().chain(obj_inputs.iter()) {
                    self.form.set_visible_var(var, false);
                    self.form.set_enabled_var(var, false);
                }
                for var in pop_controls {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
            }
            TriggerMode::Objects => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in pop_controls {
                    self.form.set_visible_var(var, false);
                    self.form.set_enabled_var(var, false);
                }
                for var in obj_buttons.iter().chain(obj_inputs.iter()) {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
            }
            TriggerMode::Unlock => {
                for var in labels {
                    self.form.set_enabled_var(var, true);
                }
                for var in pop_controls {
                    self.form.set_visible_var(var, false);
                    self.form.set_enabled_var(var, false);
                }
                for var in obj_buttons {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, true);
                }
                for var in obj_inputs {
                    self.form.set_enabled_var(var, true);
                    self.form.set_visible_var(var, false);
                }
            }
        }
    }

    fn sync_trigger_values(&self, trigger: &crate::product::TriggerState) {
        let pairs: [(&str, &str, &str, &crate::product::TriggerTarget); 4] = [
            (
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
                &trigger.unhide_population,
            ),
            (
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
                &trigger.unlock_population,
            ),
            (
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
                &trigger.unhide_object,
            ),
            (
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
                &trigger.unlock_object,
            ),
        ];
        for (button, amount, guid, target) in pairs {
            self.form.set_text(button, &target.label);
            self.form.set_text(amount, &target.amount);
            self.form.set_text(guid, &target.guid);
        }
    }

    /// `UPDATEAUTOCARGO` 58913–58926: sync `state.trade`, let the backend copy
    /// the matching global transfer amount into `ItemContainer/StackLimit`
    /// while auto-adjust is on and show the adjusted value / colour / tip.
    fn apply_update_auto_cargo(&mut self) {
        if let Some(state) = self.state.as_mut() {
            state.trade = self.trade.clone();
        }
        let Some(state) = self.state.as_mut() else {
            self.show_auto_cargo();
            return;
        };
        if state.apply_auto_cargo(self.auto_cargo) {
            let limit = show_opt(&state.editor.model.stack_limit);
            self.form.set_text("$ICARGOSTACK", &limit);
        }
        self.show_auto_cargo();
    }

    fn show_auto_cargo(&self) {
        let (color, tip) = if self.auto_cargo {
            let tip = translate(self.lang, "Adjusted to match global settings");
            (COL_GREEN, tip)
        } else {
            (COL_BACK, String::new())
        };
        self.form.set_bk_color_var("$ICARGOSTACK", Some(color));
        self.form.update_tip("$ICARGOSTACK", &tip);
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.dispatch_model_viewer(event) {
            return;
        }
        if self.dispatch_help(event) {
            return;
        }
        self.dispatch_main(event);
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

    /// Route events for the in-process help panel (`INFOBOX` → `HtmlPanel`):
    /// panel button clicks/close go through `HtmlPanel::handle_event`; `Esc`
    /// while the panel is visible closes it; the panel is dropped when hidden.
    /// Returns `true` when the event was consumed by the panel.
    fn dispatch_help(&mut self, event: UiEvent) -> bool {
        let Some(panel) = self.help_panel.as_mut() else {
            return false;
        };
        let panel_hwnd = panel.hwnd() as isize;
        let belongs = matches!(
            event,
            UiEvent::Command { window, .. }
                | UiEvent::Close { window }
                | UiEvent::Destroyed { window }
                if window == panel_hwnd
        );
        if belongs {
            let command = panel.handle_event(event);
            let website = matches!(command, Some(HtmlCommand::Website));
            let hide = matches!(command, Some(HtmlCommand::Hide))
                || matches!(event, UiEvent::Destroyed { .. });
            if website {
                let _ = panel.open_website();
            }
            if hide && let Some(panel) = self.help_panel.take() {
                panel.close();
            }
            return true;
        }
        if panel.is_visible() && matches!(event, UiEvent::Key { vk, .. } if vk == 0x1B) {
            if let Some(panel) = self.help_panel.take() {
                panel.close();
            }
            return true;
        }
        false
    }

    fn dispatch_prompt(&mut self, event: UiEvent) {
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        prompt.handle_event(event);
        if prompt.done {
            let prompt = self.prompt.take().expect("prompt");
            let accepted = prompt.accepted;
            let value = prompt.value.clone();
            let action = self.prompt_action.take();
            self.form.enable(true);
            self.form.foreground();
            if accepted && action == Some(PromptAction::CloneObject) {
                self.finish_clone(value);
            }
        }
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        if self.history_event(&event) {
            return;
        }
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window }
                if window == self.form.hwnd as isize =>
            {
                self.quit = true;
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                self.handle_context_menu(target);
            }
            UiEvent::AltClick { window, target } if window == self.form.hwnd as isize => {
                let text = self
                    .form
                    .var_by_hwnd(target as HWND)
                    .map(|var| self.form.text(var))
                    .unwrap_or_default();
                if let Some(guid) =
                    crate::mouse::object_behind_button(self.loaded.as_ref(), &text)
                {
                    self.load_search_result_guid(&guid);
                }
            }
            UiEvent::Key { vk, ctrl, .. } => self.handle_key(vk, ctrl),
            _ => {}
        }
    }

    /// `CHECKKEYBOARD` (52123).
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => {} // already the active editor
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => self.toggle_model_viewer(&self.form.text("$IGUID")),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn handle_context_menu(&mut self, target: isize) {
        let Some(var) = self.form.var_by_hwnd(target as HWND) else {
            return;
        };
        match var {
            "$BTFINDERCUR" | "$DEFTOOLS" | "$BTSAVETRADE" => {
                if let Some(command) = self.form.show_menu_at(var, true) {
                    self.handle_menu_command(command);
                }
            }
            "$BTFINDER" => {
                if let Err(error) = crate::settings_ui::choose_text_editor(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                ) {
                    self.notice_status(&error.to_string());
                }
            }
            _ => self.clear_by_right_click(var),
        }
    }

    /// `GUIHANDLERCLICK` (52394): a right click empties the field.
    fn clear_by_right_click(&mut self, var: &str) {
        let fields =
            crate::mouse::cleared_by_right_click(crate::mouse::VEHICLE, var, key_down(VK_SHIFT));
        for (field, text) in &fields {
            self.form.set_text(field, text);
            self.commit_value(field, text);
            if let Some(state) = self.state.as_mut() {
                clear_trigger_label(&mut state.trigger, field);
            }
        }
        if !fields.is_empty() && var.starts_with("$BTINGREDIENT") {
            self.icons()
                .set_png(&self.form, var, "", "back_factory.bmp");
        }
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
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
                let hwnd = self.form.hwnd;
                if crate::app::apply_about_outcome(&self.resources, &outcome, |notice| {
                    message_box(hwnd, notice, APP_TITLE, 0x30);
                }) {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the configuration: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Tools menu `$M_IGNOREMODS`: native `CREATEIGNOREGUI` (F27, 58370–58471).
    fn open_ignore_mods_dialog(&mut self) {
        let options = crate::ignore_ui::IgnoreModsOptions::sandbox(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        let _ = crate::ignore_ui::create_ignore_gui(options, &self.resources);
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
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
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    /// `LOADOBJECT` (72105) for a chosen GUID.
    fn load_search_result_guid(&mut self, guid: &str) {
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            EditorKind::Vehicle,
        ) {
            LoadTarget::Here(_) => self.load_vehicle(guid.trim()),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    /// The PNG file of the current icon (`$CURRENTICON`), if there is one.
    fn icon_file(&self) -> Option<PathBuf> {
        let icon = self.current_icon.as_deref()?;
        crate::iteminfo_ui::resolve_icon_path(&self.resources, icon).filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        })
    }

    /// `$BTICON`: `GETITEMIMAGE` + `UPDATEICON` (43645–43665, 43721–43740,
    /// 71755–71756 / 71975–71976 / 72471–72472 / 73442–73443 / 73739–73740 /
    /// 74242–74243). Converted icons go to the writable
    /// `<settings-app-root>/modgraphics` sandbox (deviation: the shipped
    /// `ModTool_5.5/ModTool/modgraphics` is never written).
    fn open_icon_chooser_dialog(&mut self) {
        let chosen = {
            let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
            let current = self.current_icon.clone();
            let options = crate::icon_ui::IconChooserOptions {
                current_icon: current.as_deref(),
                ctrl_pressed: unsafe {
                    (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL as i32,
                    ) as i16)
                        < 0
                },
                modgraphics_dir: Some(modgraphics.as_path()),
                pick_file: None,
                background: None,
            };
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options)
        };
        if let Some(path) = chosen {
            let icon = path.replace('/', "\\");
            self.current_icon = Some(icon.clone());
            self.icons()
                .update_icon(&self.form, &icon, "back_factory.bmp");
        }
    }

    /// Current object GUID + trigger panel state for `FINDTRIGGERS` /
    /// `IMPORTTRIGGERS`.
    fn trigger_current(&self) -> Option<(String, crate::product::TriggerState)> {
        let state = self.state.as_ref()?;
        Some((state.guid().to_owned(), state.trigger.clone()))
    }

    /// Show the result of `IMPORTTRIGGERS`.
    fn apply_output_trigger_state(&mut self, output: crate::trigger_output::TriggerState) {
        let mut trigger = trigger_state_from_output(&output, &self.texts);
        trigger.bind = self.state.as_ref().is_some_and(|state| state.trigger.bind);
        self.show_trigger_state(trigger);
    }

    /// `$BTTRIGGERBIND` (52212–52218): toggle `$G_BIND_TRIGGERS` and its image.
    fn toggle_trigger_bind(&mut self) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        state.trigger.bind = !state.trigger.bind;
        let bind = state.trigger.bind;
        self.form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
    }

    /// `$BTFINDTRIGGER`: `FINDTRIGGERS($IGUID, 1)` (52207).
    fn find_triggers(&mut self) {
        let Some((guid, current)) = self.trigger_current() else {
            return;
        };
        if let Some(found) = save_tools::find_triggers(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            &guid,
            &current,
            AssetPoolScope::Default,
            true,
        ) {
            self.show_trigger_state(found);
        }
    }

    fn show_trigger_state(&mut self, trigger: crate::product::TriggerState) {
        self.sync_trigger_values(&trigger);
        self.apply_trigger_mode(trigger.mode);
        if let Some(state) = self.state.as_mut() {
            state.trigger = trigger;
        }
    }

    /// `$BTIMPORTTRIGGER`: trigger import picker (`IMPORTTRIGGERS`,
    /// 52255–52257, 63483–63519); cache rows restore, definitions import.
    fn import_trigger(&mut self) {
        let Some((_, ui_state)) = self.trigger_current() else {
            return;
        };
        let Some(root) = trigger_editor_files(&self.resources) else {
            message_box(
                self.form.hwnd,
                "EditorFiles directory was not found.",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let initial = trigger_output_state_from_ui(&ui_state);
        let outcome = {
            let candidates = crate::trigger_ui::trigger_import_candidates(&root, None, &self.texts);
            let options = crate::trigger_ui::TriggerImportPickOptions::new(
                &candidates,
                crate::trigger_output::TriggerRole::Unlock,
                &initial,
                &root,
            );
            crate::trigger_ui::pick_trigger_import(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &options,
                &self.texts,
            )
        };
        if let Some(outcome) = outcome {
            show_trigger_warnings(self.form.hwnd, &outcome.warnings);
            self.apply_output_trigger_state(outcome.state);
        }
    }

    fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_HIST_DEL" => self.clear_history(),
            "$M_HIST_SHOW" => self.choose_from_history(),
            "$M_DEFCOMPOSE" => self.tools().open_mod_tools_dialog(false),
            "$M_DEFMODMAN" => self.tools().open_mod_tools_dialog(true),
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => self.request_editor(EditorKind::WorldMap),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            "$M_IGNOREMODS" => self.open_ignore_mods_dialog(),
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            // Menu of `$BTSAVETRADE` (73755-73772).
            "$IDADDLOADED" => self.edit_yard(true),
            "$IDDEL" => self.edit_yard(false),
            _ => {}
        }
    }

    /// Add this ship to the shipyard list or remove it.
    fn edit_yard(&mut self, add: bool) {
        let (Some(yard), Some(state)) = (self.yard.as_mut(), self.state.as_ref()) else {
            return;
        };
        let guid = state.guid();
        yard.vehicles.retain(|vehicle| vehicle != guid);
        if add {
            yard.vehicles.push(guid.to_owned());
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        match code {
            0x0300 => {
                // EN_CHANGE: commit the edited text immediately.
                let value = self.form.text(var);
                self.commit_value(var, &value);
                return;
            }
            1 => {
                // CBN_SELCHANGE
                self.handle_combo(var);
                return;
            }
            0 => {}
            _ => return,
        }
        self.handle_click(var);
    }

    /// Commit one `EN_CHANGE` edit into the UI-global trade settings or the
    /// bound `VehicleState` model.
    fn commit_value(&mut self, var: &str, value: &str) {
        if let Some(field) = trade_field_mut(&mut self.trade, var) {
            if field == value {
                return;
            }
            *field = value.to_owned();
            if let Some(state) = self.state.as_mut() {
                state.trade = self.trade.clone();
            }
            // 73632: the cargo of this ship follows the matching amount.
            let fixed = autoit_int(&self.form.text("$IFIXEDCARGOGUID")) > 0;
            if (var, fixed) == ("$TRADEROUTEPROPERTIES[0]", false)
                || (var, fixed) == ("$TRADEROUTEPROPERTIES[2]", true)
            {
                self.form.set_text("$ICARGOSTACK", value);
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.stack_limit = opt_text(value);
                }
            }
            return;
        }
        if var == "$INAME" {
            self.form.set_text("$LBAPPTITLE", "");
        }
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if matches!(
            var,
            "$IEXP1"
                | "$IEXP2"
                | "$IEXP3"
                | "$IEXP4"
                | "$IEXP5"
                | "$IEXP6"
                | "$IEXPGUID1"
                | "$IEXPGUID2"
                | "$IEXPGUID3"
                | "$IEXPGUID4"
                | "$IEXPGUID5"
                | "$IEXPGUID6"
        ) {
            // SAVEVEHICLE 59529–59550 reads amount and attribute GUID
            // together, so either edit rebuilds the expedition list from all
            // six GUI slots.
            let rows = std::array::from_fn(|index| {
                (
                    self.form.text(&format!("$BTEXP{}", index + 1)),
                    self.form.text(&format!("$IEXP{}", index + 1)),
                    self.form.text(&format!("$IEXPGUID{}", index + 1)),
                )
            });
            state.set_expedition_from_form(rows);
            return;
        }
        let model = &mut state.editor.model;
        match var {
            "$INAME" => {
                state.name = value.to_owned();
                model.standard.name = Some(value.to_owned());
            }
            "$IDESC" => state.description = value.to_owned(),
            "$IEXPBASEMORALE" => model.expedition.base_morale = opt_text(value),
            "$IINFLUENCE" => model.influence_cost_points = opt_text(value),
            "$IMAINTENANCE" => model.ship_maintenance = opt_text(value),
            "$INUMITEMSLOTS" => {
                model.socket_count = if autoit_int(value) > 0 {
                    opt_text(value)
                } else {
                    None
                };
            }
            "$INUMCARGOSLOTS" => model.slot_count = opt_text(value),
            "$ICARGOSTACK" => model.stack_limit = opt_text(value),
            "$ICRAFTINGTIME" => model.crafting_time_seconds = opt_text(value),
            "$IFIXEDCARGOGUID" => model.fixed_slot_content = opt_text(value),
            "$IMODELGUID" => {
                let guid = opt_text(value).unwrap_or_default();
                model.model_guid = if guid.is_empty() {
                    None
                } else {
                    Some(guid.clone())
                };
                state.model_guid = guid;
            }
            "$IAMOUNT1" | "$IAMOUNT2" | "$IAMOUNT3" | "$IAMOUNT4" | "$IAMOUNT5" | "$IAMOUNT6" => {
                if let Some(index) = amount_index(var) {
                    set_cost_field(&mut model.costs, index, value, false);
                }
            }
            "$IINGREDIENTGUID1" | "$IINGREDIENTGUID2" | "$IINGREDIENTGUID3"
            | "$IINGREDIENTGUID4" | "$IINGREDIENTGUID5" | "$IINGREDIENTGUID6" => {
                if let Some(index) = amount_index(var) {
                    set_cost_field(&mut model.costs, index, value, true);
                }
            }
            "$IMAINTENANCEGUID1" | "$IMAINTENANCEGUID2" => {
                let index = if var.ends_with('2') { 1 } else { 0 };
                set_maintenance_field(&mut model.maintenances, index, value);
            }
            "$ITRIGGERUNHIDEPOPULATION" => {
                state.trigger.unhide_population.amount = value.to_owned()
            }
            "$ITRIGGERUNLOCKPOPULATION" => {
                state.trigger.unlock_population.amount = value.to_owned()
            }
            "$ITRIGGERUNHIDEOBJECT" => state.trigger.unhide_object.amount = value.to_owned(),
            "$ITRIGGERUNLOCKOBJECT" => state.trigger.unlock_object.amount = value.to_owned(),
            "$ITRIGGERUNHIDEPOPULATIONGUID" => {
                state.trigger.unhide_population.guid = value.to_owned();
            }
            "$ITRIGGERUNLOCKPOPULATIONGUID" => {
                state.trigger.unlock_population.guid = value.to_owned();
            }
            "$ITRIGGERUNHIDEOBJECTGUID" => state.trigger.unhide_object.guid = value.to_owned(),
            "$ITRIGGERUNLOCKOBJECTGUID" => state.trigger.unlock_object.guid = value.to_owned(),
            other => {
                if let Some(index) = bracket_index(other, "$VEHICLEPROPERTIES[") {
                    if let Some(field) = walking_field_mut(model, index) {
                        *field = opt_text(value);
                    }
                } else if let Some(index) = bracket_index(other, "$ATTACKERPROPERTIES[") {
                    if let Some(field) = attacker_field_mut(model, index) {
                        *field = opt_text(value);
                    }
                } else if let Some(index) = bracket_index(other, "$ATTACKABLEPROPERTIES[") {
                    if index < 5 {
                        if let Some(field) = attackable_field_mut(model, index) {
                            *field = opt_text(value);
                        }
                    }
                }
            }
        }
    }

    fn handle_combo(&mut self, var: &str) {
        match var {
            "$CMESHPLACEMENT" => {
                let index = self.form.combo_selected("$CMESHPLACEMENT").unwrap_or(0);
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.mesh_placement =
                        mesh_placement_value(index).map(str::to_owned);
                }
            }
            "$CPATHPLANNERLAYER" => {
                let index = self.form.combo_selected("$CPATHPLANNERLAYER").unwrap_or(0);
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.path_planner_layer =
                        Some(path_planner_value(index).to_owned());
                }
            }
            "$CPROJECTILE" => {
                let Some(selected) = self.form.comboex_selected("$CPROJECTILE") else {
                    return;
                };
                let guid = if selected == 0 {
                    // Index 0 is the `"---"` entry (no projectile).
                    None
                } else {
                    self.projectiles
                        .get(selected - 1)
                        .map(|entry| entry.guid.clone())
                        .filter(|guid| !guid.trim().is_empty())
                };
                if let Some(state) = self.state.as_mut() {
                    state.projectile_guid = guid.clone();
                    state.editor.model.projectile_asset = guid;
                }
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        // `$BTTEMPLATE`, `$BTSHOWMYITEMS`, `$BTOBJID`, `$CUNLOADALL`,
        // `$MAINFACTORYCHECK` and unknown control notifications are no-ops
        // like the original VEHICLE_EDITOR dispatch.
        if let Some(index) = bracket_index(var, "$TRADEROUTEPROPERTIESRESET[") {
            self.reset_trade_property(index);
            return;
        }
        match var {
            "$DEFEXPORT" => self.export(),
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTGETFRESHGUID" => self.open_clone_prompt(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" => self.open_help("#shipeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.reopen();
                }
            }
            "$BTFINDER" => {
                if let Err(error) =
                    crate::app::open_external_xml_editor(self.form.hwnd, &self.resources)
                {
                    self.notice_status(&error);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            // Sidebar editor switches.
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFVEHICLE" => {}
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            // Vehicle properties.
            "$CSPECIALMOVEMENTTYPE" => self.toggle_airship_type(),
            "$CSHIPSELECTABLE" => {
                let checked = self.form.is_checked("$CSHIPSELECTABLE");
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.selectable = Some(checked);
                }
            }
            "$CSHIPMULTISELECTABLE" => {
                let checked = self.form.is_checked("$CSHIPMULTISELECTABLE");
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.multi_selectable = Some(checked);
                }
            }
            "$ATTACKABLEPROPERTIES[5]" => self.toggle_can_be_attacked(),
            "$BTMODELDEF" => self.set_model_from_current_guid(),
            "$BTMODELVIEW" => self.toggle_model_viewer(&self.form.text("$IMODELGUID")),
            "$BTMODEL" => self.pick_model_dialog(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTFIXEDCARGO" => self.pick_fixed_cargo(),
            // Skins.
            "$BTDELSKIN" => self.delete_selected_skins(),
            "$BTCLEARSKIN" => {
                self.form.listview_clear("$LSKINS");
                if let Some(state) = self.state.as_mut() {
                    state.editor.model.skins.clear();
                }
            }
            "$BTADDSKIN" => self.pick_skin(),
            "$BTCLONESKIN" => self.clone_skin_dialog(),
            // Global trade settings.
            "$AUTOSHIPCARGO" => {
                self.auto_cargo = self.form.is_checked("$AUTOSHIPCARGO");
                self.remember_auto_cargo();
                self.apply_update_auto_cargo();
            }
            "$BTHARBOURRANGERESET" => self.set_trade_value("$IHARBOURRANGE", "28"),
            "$BTRESTORECOST" => self.set_trade_value("$TRADERREROLLCOSTBASE", "5000"),
            "$BTRESTOREINCREASE" => self.set_trade_value("$TRADERREROLLCOSTINCREASE", "5000"),
            "$BTRESTOREINTERVALL" => self.set_trade_value("$TRADERREROLLINTERVALL", "300000"),
            "$BTRESTORETRADE" => self.reset_all_trade(),
            "$BTLOADTRADE" => self.load_trade(true),
            "$BTSAVETRADE" => self.save_trade_dialog(),
            "$BTSESSIONEDITOR" => self.request_editor(EditorKind::WorldMap),
            "$BTSTARTOPTIONS" => self.tools().open_global_settings_dialog(),
            // The 3x3 shipyard grid and its buttons are created hidden and
            // never shown in this editor (61567, 61791-61802).
            "$BTSHIPYARDTYPE" => self.pick_shipyard(),
            // Costs pickers (CHECKINGREDIENTS with $MAX_ING = 4).
            "$BTINGREDIENT1" | "$BTINGREDIENT2" | "$BTINGREDIENT3" | "$BTINGREDIENT4" => {
                if let Some(index) = var
                    .trim_start_matches("$BTINGREDIENT")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=4).contains(index))
                {
                    self.pick_ingredient(index - 1);
                }
            }
            // Expedition picker (CHECKEXPEDITION → SETEXPEDITION 49320–49334).
            "$BTEXP1" | "$BTEXP2" | "$BTEXP3" | "$BTEXP4" | "$BTEXP5" | "$BTEXP6" => {
                if let Some(index) = var
                    .trim_start_matches("$BTEXP")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=6).contains(index))
                {
                    self.pick_expedition(index - 1);
                }
            }
            // Triggers.
            "$CTRIGGERTRUE" | "$CTRIGGERPOPULATION" | "$CTRIGGEROBJECT" | "$CTRIGGERUNLOCK" => {
                if self.form.is_checked(var) {
                    let mode = match var {
                        "$CTRIGGERPOPULATION" => TriggerMode::Population,
                        "$CTRIGGEROBJECT" => TriggerMode::Objects,
                        "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
                        _ => TriggerMode::Always,
                    };
                    if let Some(state) = self.state.as_mut() {
                        state.trigger.mode = mode;
                    }
                    self.apply_trigger_mode(mode);
                }
            }
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            "$BTTRIGGERBIND" => self.toggle_trigger_bind(),
            "$BTTRIGGERUNHIDEPOPULATION"
            | "$BTTRIGGERUNLOCKPOPULATION"
            | "$BTTRIGGERUNHIDEOBJECT"
            | "$BTTRIGGERUNLOCKOBJECT" => self.pick_trigger_target_into(var),
            _ => {}
        }
    }

    /// `$BTMODEL` (`GETMODEL`, 73726–73732): native `_lModels` chooser; a
    /// picked model GUID updates `$BTMODEL`, `$IMODELGUID`, their tooltip and
    /// the bound model (`model_guid`).
    fn pick_model_dialog(&mut self) {
        let initial = self
            .state
            .as_ref()
            .map(|state| state.model_guid.clone())
            .filter(|guid| !guid.trim().is_empty())
            .or_else(|| {
                let text = self.form.text("$IMODELGUID");
                (!text.trim().is_empty()).then_some(text)
            });
        let Some(res) = pick_model(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            initial.as_deref(),
        ) else {
            return;
        };
        let label = self.text_for(&res);
        self.form.set_text("$BTMODEL", &label);
        self.form.set_text("$IMODELGUID", &res);
        self.form.update_tip("$BTMODEL", &res);
        if let Some(state) = self.state.as_mut() {
            state.model_guid = res.clone();
            state.model_label = label;
            state.editor.model.model_guid = Some(res);
        }
    }

    /// `MODELVIEWER($GUID, 1)`: open the model viewer or close it.
    fn toggle_model_viewer(&mut self, guid: &str) {
        if self.model_viewer.is_some() {
            if let Some(mut viewer) = self.model_viewer.take() {
                viewer.close();
            }
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(false),
            );
            return;
        }
        let mut options = ModelViewerOptions::for_model_guid(self.lang, guid.trim());
        options = options.with_parent(self.form.hwnd);
        if let Some(dir) = self.resources.modtool_dir.clone() {
            options = options.with_app_dir(dir);
        }
        match open_model_viewer(&self.resources, &options) {
            Ok(Some(viewer)) => {
                self.form
                    .set_image("$BTMODELVIEW", &self.resources, viewer.button_image());
                self.model_viewer = Some(viewer);
            }
            Ok(None) => {}
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the model viewer: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `QUICKLOAD` for one object.
    fn pick_one(&mut self, filter: &str, tag: i32) -> Option<String> {
        pick_quick(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            &QuickRequest::new(filter, tag),
        )
        .into_iter()
        .next()
    }

    /// `$BTFIXEDCARGO` (73707–73717): Ctrl+click clears the fixed cargo to
    /// `All`; otherwise `QUICKLOAD("", "#_pProducts", 1, 0, …)` sets
    /// `$IFIXEDCARGOGUID` and the `TEXTFORID` label.
    fn pick_fixed_cargo(&mut self) {
        if key_down(VK_CONTROL) {
            self.form.set_text("$IFIXEDCARGOGUID", "");
            self.form
                .set_text("$BTFIXEDCARGO", &translate(self.lang, "All"));
            if let Some(state) = self.state.as_mut() {
                state.editor.model.fixed_slot_content = None;
                state.fixed_cargo_label = translate(self.lang, "All");
            }
            return;
        }
        let Some(val) = self.pick_one("#_pProducts", 1) else {
            return;
        };
        let label = self.text_for(&val);
        self.form.set_text("$IFIXEDCARGOGUID", &val);
        self.form.set_text("$BTFIXEDCARGO", &label);
        if let Some(state) = self.state.as_mut() {
            state.editor.model.fixed_slot_content = Some(val);
            state.fixed_cargo_label = label;
        }
    }

    /// `$BTINGREDIENT1..4` (`CHECKINGREDIENTS`, 66826): 10 pieces when there is
    /// no amount yet.
    fn pick_ingredient(&mut self, index: usize) {
        let Some(guid) = self.pick_one("#_pProducts", -3) else {
            return;
        };
        let n = index + 1;
        let amount_var = format!("$IAMOUNT{n}");
        let default_amount = autoit_int(&self.form.text(&amount_var)) == 0;
        self.form.set_text(&format!("$IINGREDIENTGUID{n}"), &guid);
        if default_amount {
            self.form.set_text(&amount_var, "10");
        }
        self.icons().set_png(
            &self.form,
            &format!("$BTINGREDIENT{n}"),
            &guid,
            "back_factory.bmp",
        );
        if let Some(state) = self.state.as_mut() {
            set_cost_field(&mut state.editor.model.costs, index, &guid, true);
            if default_amount {
                set_cost_field(&mut state.editor.model.costs, index, "10", false);
            }
        }
    }

    /// `$BTEXP1..6` (`CHECKEXPEDITION` → `SETEXPEDITION`, 49320–49334): pick
    /// from `#_lExpedition`; map the GUID through `$ODICTEXP` to the attribute
    /// name (only when known), set the label and amount (`1` for `Perk…`,
    /// otherwise `15`), then rebuild the model's expedition rows.
    fn pick_expedition(&mut self, slot: usize) {
        let Some(guid) = self.pick_one("#_lExpedition", 0) else {
            return;
        };
        let n = slot + 1;
        let label = self.text_for(&guid);
        let attribute = crate::product::expedition_attribute_for_guid(
            self.resources.editor_files.as_deref(),
            &guid,
        );
        let resolved = attribute.clone().unwrap_or_else(|| guid.clone());
        let amount = if resolved.to_ascii_lowercase().contains("perk") {
            "1"
        } else {
            "15"
        };
        self.form.set_text(&format!("$BTEXP{n}"), &label);
        if let Some(attribute) = attribute {
            self.form.set_text(&format!("$IEXPGUID{n}"), &attribute);
        }
        self.form.set_text(&format!("$IEXP{n}"), amount);
        if let Some(state) = self.state.as_mut() {
            let rows = std::array::from_fn(|index| {
                (
                    self.form.text(&format!("$BTEXP{}", index + 1)),
                    self.form.text(&format!("$IEXP{}", index + 1)),
                    self.form.text(&format!("$IEXPGUID{}", index + 1)),
                )
            });
            state.set_expedition_from_form(rows);
        }
    }

    /// `CHECKTRIGGERRADIO` (52262–52321): pick one of the four trigger target
    /// rows and apply the GUID + paired-button/bind semantics.
    fn pick_trigger_target_into(&mut self, var: &str) {
        let Some(kind) = trigger_target_kind_for_var(var) else {
            return;
        };
        let vars = trigger_target_var_names(kind);
        let initial = self.form.text(vars.guid);
        let Some(guid) = pick_trigger_target(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            kind,
            initial.trim(),
        ) else {
            return;
        };
        let next = {
            let Some(state) = self.state.as_ref() else {
                return;
            };
            apply_trigger_target_pick(&state.trigger, kind, &guid, &self.texts)
        };
        if let Some(state) = self.state.as_mut() {
            state.trigger = next.clone();
        }
        self.sync_trigger_values(&next);
    }

    fn toggle_airship_type(&mut self) {
        // VEHICLE_EDITOR 73718–73725: Airship checked -> "---"/"Air",
        // unchecked -> "OnWaterSlope"/"Water".
        let checked = self.form.is_checked("$CSPECIALMOVEMENTTYPE");
        self.form
            .combo_select("$CMESHPLACEMENT", if checked { 0 } else { 1 });
        self.form
            .combo_select("$CPATHPLANNERLAYER", if checked { 0 } else { 1 });
        if let Some(state) = self.state.as_mut() {
            state.editor.model.air_constant_height = checked;
            state.editor.model.mesh_placement =
                mesh_placement_value(if checked { 0 } else { 1 }).map(str::to_owned);
            state.editor.model.path_planner_layer =
                Some(path_planner_value(if checked { 0 } else { 1 }).to_owned());
        }
    }

    fn toggle_can_be_attacked(&mut self) {
        // VEHICLE_EDITOR 73709–73716: push button toggles "0" <-> "1".
        let current = self.form.text("$ATTACKABLEPROPERTIES[5]");
        let (next, color) = if current.trim() == "0" {
            ("1", COL_GREEN)
        } else {
            ("0", COL_RED)
        };
        self.form.set_text("$ATTACKABLEPROPERTIES[5]", next);
        self.form
            .set_bk_color_var("$ATTACKABLEPROPERTIES[5]", Some(color));
        if let Some(state) = self.state.as_mut() {
            state.editor.model.attackable.can_be_attacked_by_player = Some(next.to_owned());
        }
    }

    /// `$BTMODELDEF` (73727–73730): the legacy copied `$G_LASTGUID` (the
    /// asset GUID) into the model field; the asset GUID is always the current
    /// GUID here.
    fn set_model_from_current_guid(&mut self) {
        let Some(guid) = self.state.as_ref().map(|state| state.guid().to_owned()) else {
            return;
        };
        if guid.trim().is_empty() {
            return;
        }
        let label = self.text_for(&guid);
        let Some(state) = self.state.as_mut() else {
            return;
        };
        state.editor.model.model_guid = Some(guid.clone());
        state.model_guid = guid.clone();
        state.model_label = label.clone();
        self.form.set_text("$BTMODEL", &label);
        self.form.set_text("$IMODELGUID", &guid);
        self.form.update_tip("$BTMODEL", &guid);
    }

    fn delete_selected_skins(&mut self) {
        self.form.listview_delete_selected("$LSKINS");
        self.read_skins();
    }

    fn read_skins(&mut self) {
        let count = self.form.listview_count("$LSKINS");
        let skins = (0..count)
            .map(|row| self.form.listview_cell("$LSKINS", row, 1))
            .collect();
        if let Some(state) = self.state.as_mut() {
            state.editor.model.skins = skins;
        }
    }

    /// One reset button. The original writes every value into the first field
    /// (73781-73790).
    fn reset_trade_property(&mut self, index: usize) {
        let var = format!("$TRADEROUTEPROPERTIES[{index}]");
        let mut defaults = GlobalTradeSettings::defaults();
        if let Some(value) = trade_field_mut(&mut defaults, &var).cloned() {
            self.set_trade_value(&var, &value);
        }
    }

    fn set_trade_value(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        self.commit_value(var, value);
    }

    /// `$BTRESTORETRADE`: `RESETGLOBALSETTINGS` (73540).
    fn reset_all_trade(&mut self) {
        self.set_trade(GlobalTradeSettings::defaults());
    }

    fn set_trade(&mut self, trade: GlobalTradeSettings) {
        self.trade = trade;
        self.show_trade_controls();
        self.apply_update_auto_cargo();
    }

    /// Remember `$G_AUTOSHIPCARGO` for the next start.
    fn remember_auto_cargo(&self) {
        if !crate::paths::uses_home() {
            return;
        }
        let home = crate::paths::home(&self.resources);
        if let Ok(load) = Settings::load(&home)
            && load.report.existed
        {
            let mut settings = load.settings;
            settings.auto_ship_cargo = self.auto_cargo;
            if let Err(error) = settings.save(&home) {
                eprintln!("warning: {error}");
            }
        }
    }

    /// `$BTADDSKIN` (73652): choose from all objects with a skin template.
    fn pick_skin(&mut self) {
        if crate::paths::uses_home()
            && let Some(loaded) = &self.loaded
            && let Some(editor_files) = &self.resources.editor_files
        {
            let list: String = all_skins(loaded)
                .iter()
                .map(|guid| format!("{guid} [{}].xml\r\n", self.text_for(guid)))
                .collect();
            let folder = editor_files.join("_lTemp");
            if let Err(error) = fs::create_dir_all(&folder)
                .and_then(|()| fs::write(folder.join("xml.list"), list))
            {
                eprintln!("warning: {}: {error}", folder.display());
            }
        }
        let request = QuickRequest {
            show_icon: false,
            ..QuickRequest::new("_lTemp", 1).multi()
        };
        let picked = pick_quick(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            &request,
        );
        for guid in picked {
            self.add_skin_row(&guid);
        }
    }

    fn add_skin_row(&mut self, guid: &str) {
        self.form
            .listview_add_row("$LSKINS", &[self.text_for(guid), guid.to_owned()]);
        if let Some(state) = self.state.as_mut() {
            state.editor.model.skins.push(guid.to_owned());
        }
    }

    /// `$BTCLONESKIN` (73670): ask for the name and description.
    fn clone_skin_dialog(&mut self) {
        let Some(row) = self.form.listview_selected("$LSKINS") else {
            return;
        };
        let source = self.form.listview_cell("$LSKINS", row, 1);
        let name = self.text_for(&source);
        let description = self
            .loaded
            .as_ref()
            .and_then(|loaded| Skin::read(loaded, &source).ok())
            .and_then(|skin| skin.description_guid())
            .map(|guid| self.text_for(&guid))
            .unwrap_or_default();
        let heading = translate(self.lang, "New skin");
        let Some((name, description)) = crate::dialogs::get_user_values(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &crate::dialogs::GetUserValuesOptions {
                text: &heading,
                default_name: &name,
                default_desc: &description,
                clean: false,
                ..Default::default()
            },
        ) else {
            return;
        };
        let busy = self.tools().busy(&translate(self.lang, "Saving..."));
        let result = self.clone_skin(&source, name.trim(), description.trim());
        drop(busy);
        if let Err(error) = result {
            message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
        }
    }

    /// `MODCLONE` (57907): the new skin becomes a mod of its own, and the ship
    /// uses it.
    fn clone_skin(&mut self, source: &str, name: &str, description: &str) -> Result<(), String> {
        let clean = clean_string(name, 1);
        let (Some(loaded), false) = (self.loaded.as_ref(), clean.is_empty()) else {
            return Ok(());
        };
        let mut taken: Vec<String> = self
            .state
            .iter()
            .flat_map(|state| [state.guid().to_owned(), state.description_guid.clone()])
            .collect();
        let ids: [String; 3] = std::array::from_fn(|_| {
            let used: Vec<&str> = taken.iter().map(String::as_str).collect();
            let guid = allocate_guid(loaded, self.allocator.as_ref(), &used);
            taken.push(guid.clone());
            guid
        });
        let mut skin = Skin::read(loaded, source)?;
        skin.make_clone(ids.clone(), name)?;
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let sorter = crate::app::export_layout(&app_root, "").sorter().to_owned();
        let folder = format!("{sorter}skin_{clean}");
        let author = modtool_author(&self.resources).replace("--", "-");
        let xml = format!(
            "<?xml version=\"1.0\"?>\n<!-- Author: {author} -->\n<ModOps>\n{}</ModOps>\n",
            skin.modop_xml()?
        );
        let [guid, name_guid, description_guid] = &ids;
        write_object_mod(
            &app_root.join("new_mods").join(&folder),
            "Skin",
            xml.as_bytes(),
            guid,
            name,
            &[
                (name_guid.as_str(), name),
                (description_guid.as_str(), description),
            ],
        )?;
        for (id, text) in [
            (guid, name),
            (name_guid, name),
            (description_guid, description),
        ] {
            self.texts.insert(id, text);
        }
        save_tools::pick_up_mod(&app_root, self.loaded.as_mut(), &folder, guid, name);
        self.add_skin_row(guid);
        let last = self.form.listview_count("$LSKINS") - 1;
        self.form.listview_select("$LSKINS", last);
        Ok(())
    }

    /// `$BTSHIPYARDTYPE` (73775): open a shipyard in the public editor.
    fn pick_shipyard(&mut self) {
        let picked = match self.picker_seam.picked.take() {
            Some(guid) => Some(guid),
            None => self
                .tools()
                .choose(&Choice {
                    title: &translate(self.lang, "Shipyard"),
                    subtitle: &translate(self.lang, "Import"),
                    entries: &self.shipyards(),
                    numsel: 1,
                    checkboxes: 0,
                    width: 400,
                    height: 300,
                    sort: true,
                    regions: true,
                })
                .and_then(|guids| guids.into_iter().next()),
        };
        if let Some(guid) = picked {
            self.load_search_result_guid(&guid);
        }
    }

    /// `LISTSHIPYARDMODS` (73503): the game's shipyards and those of the mods.
    fn shipyards(&self) -> Vec<String> {
        let mods: Vec<(String, String)> = self
            .loaded
            .iter()
            .flat_map(|loaded| {
                let assets = loaded.catalog.assets.iter().enumerate();
                assets.filter(|(record, asset)| {
                    loaded.is_mod_record(*record) || is_mod_guid(&asset.guid)
                })
            })
            .map(|(_, asset)| (asset.guid.clone(), asset.template.clone()))
            .collect();
        list_shipyard_mods(&mods)
    }

    /// `new_mods` folder and sorter preference of the `0Global` mod.
    fn trade_mod_location(&self) -> (PathBuf, bool) {
        let root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let layout = crate::app::export_layout(&root, "");
        (root.join("new_mods"), layout.sorter() == "_")
    }

    /// `LOADTRADEROUTE` (59239).
    fn load_trade(&mut self, verbose: bool) {
        let (mods, first) = self.trade_mod_location();
        let path = modtool_features::docklands::trade_route_path(&mods, first);
        let saved = match modtool_features::docklands::load_traderoute(&path) {
            Ok(Some(saved)) => saved,
            result => {
                if let Err(error) = result {
                    eprintln!("warning: {}: {error}", path.display());
                }
                if verbose {
                    let text = translate(self.lang, "No saved settings found");
                    self.tools().info(&text, 2000, COL_BACK);
                }
                return;
            }
        };
        self.auto_cargo = saved.auto_adjust_ship_cargo;
        self.form.set_checked("$AUTOSHIPCARGO", self.auto_cargo);
        self.set_trade(GlobalTradeSettings {
            max_good_transfer_amount_normal: saved.max_good_transfer_amount_normal.to_string(),
            max_trade_actions_per_station_normal: saved
                .max_trade_actions_per_station_normal
                .to_string(),
            max_good_transfer_amount_oil: saved.max_good_transfer_amount_oil.to_string(),
            max_trade_actions_per_station_oil: saved.max_trade_actions_per_station_oil.to_string(),
            max_good_transfer_amount_charter: saved.max_good_transfer_amount_charter.to_string(),
            harbour_range: saved.harbour_construction_area_radius.to_string(),
            trader_reroll_interval: self.trade.trader_reroll_interval.clone(),
            trader_reroll_cost_base: saved.trader_item_reroll_cost.to_string(),
            trader_reroll_cost_increase: saved.trader_item_reroll_cost_increase.to_string(),
        });
        if verbose {
            let text = translate(self.lang, "Success.");
            self.tools().info(&text, 500, COL_BACK);
        }
    }

    /// The trade fields as numbers; names the first field that is not one.
    fn trade_settings(&self) -> Result<TradeRouteSettings, String> {
        let number = |label: &str, value: &str| {
            value
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("{label}: \"{value}\" is not a whole number."))
        };
        let trade = &self.trade;
        Ok(TradeRouteSettings {
            max_good_transfer_amount_normal: number(
                "Transfer amount (normal and mail)",
                &trade.max_good_transfer_amount_normal,
            )?,
            max_trade_actions_per_station_normal: number(
                "Trade actions (normal and mail)",
                &trade.max_trade_actions_per_station_normal,
            )?,
            max_good_transfer_amount_oil: number(
                "Transfer amount (oil)",
                &trade.max_good_transfer_amount_oil,
            )?,
            max_trade_actions_per_station_oil: number(
                "Trade actions (oil)",
                &trade.max_trade_actions_per_station_oil,
            )?,
            max_good_transfer_amount_charter: number(
                "Transfer amount (charter)",
                &trade.max_good_transfer_amount_charter,
            )?,
            harbour_construction_area_radius: number("Harbour range", &trade.harbour_range)?,
            trader_item_reroll_cost: number("Reroll cost", &trade.trader_reroll_cost_base)?,
            trader_item_reroll_cost_increase: number(
                "Reroll cost increase",
                &trade.trader_reroll_cost_increase,
            )?,
            auto_adjust_ship_cargo: self.auto_cargo,
        })
    }

    /// Write the `0Global` mod; returns its folder.
    fn save_trade(&self) -> Result<PathBuf, String> {
        let settings = self.trade_settings()?;
        let (mods, first) = self.trade_mod_location();
        modtool_features::docklands::save_traderoute_mod(&mods, first, &settings, true)
            .map(|outcome| outcome.package_dir)
            .map_err(|error| format!("Could not save the settings: {error}"))
    }

    /// `$BTSAVETRADE` (73801): save, then offer to install.
    fn save_trade_dialog(&mut self) {
        let (mods, first) = self.trade_mod_location();
        let folder = mods.join(if first { "_0Global" } else { "0Global" });
        // ASKOVERWRITE (61276)
        if folder.exists()
            && !self
                .tools()
                .ask(&translate(self.lang, "Mod exists. Overwrite?"))
        {
            return;
        }
        match self.save_trade() {
            Ok(folder) => {
                let text = translate(self.lang, "Success.");
                self.tools().info(&text, 800, COL_GREEN);
                self.tools().ask_auto_install(&folder);
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// Writable quicksave workspace (`<settings_app_root>/quicksave`, or the
    /// test override).
    fn quick_workspace(&self) -> crate::quicksave::QuickSaveWorkspace {
        crate::app::quick_workspace(&self.resources, self.quick_root_override.as_deref())
    }

    /// Quick-save wiring is active for interactive launches and for tests that
    /// inject a workspace root; evidence runs keep the shared sandbox clean.
    fn quick_wiring_enabled(&self) -> bool {
        self.quick_root_override.is_some()
            || (self.opts.auto_close_ms.is_none()
                && !self.opts.exit_after_bind
                && self.opts.dump_report.is_none()
                && self.opts.auto_save.is_none()
                && !self.opts.no_load)
    }

    /// `DEFSAVE()` (72056–72072): capture the live controls into
    /// `Temp/vehicles.quick` (+ ListView sidecars).
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) = crate::app::save_form_quick_compat(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Vehicle,
            icon,
        ) {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD()` (72073–72089) into the freshly loaded Vehicle form.
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        match crate::app::load_startup_quick(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Vehicle,
        ) {
            Ok(Some(report)) => {
                if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
                    self.icons()
                        .update_icon(&self.form, &icon, "back_factory.bmp");
                    self.current_icon = Some(icon);
                }
                self.read_form();
            }
            Ok(None) => {}
            Err(error) => eprintln!("warning: DEFLOAD failed: {error}"),
        }
    }

    /// Take over what `DEFLOAD` put into the controls.
    fn read_form(&mut self) {
        let guid = self.form.text("$IGUID");
        let description_guid = self.form.text("$IGUID_D");
        let mode = [
            ("$CTRIGGERPOPULATION", TriggerMode::Population),
            ("$CTRIGGEROBJECT", TriggerMode::Objects),
            ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
        ]
        .into_iter()
        .find(|(var, _)| self.form.is_checked(var))
        .map_or(TriggerMode::Always, |(_, mode)| mode);
        for spec in VEHICLE_CONTROLS {
            if matches!(spec.kind, Kind::Input | Kind::Edit) {
                let value = self.form.text(spec.var);
                self.commit_value(spec.var, &value);
            }
        }
        for var in ["$CMESHPLACEMENT", "$CPATHPLANNERLAYER", "$CPROJECTILE"] {
            self.handle_combo(var);
        }
        self.read_skins();
        self.auto_cargo = self.form.is_checked("$AUTOSHIPCARGO");
        self.show_auto_cargo();
        let form = &self.form;
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if !guid.trim().is_empty() && guid != state.guid() {
            state.editor.model.guid = guid;
            state.cloned = true;
            // The text of the clone is not saved yet.
            state.baseline_description = state.description.clone();
        }
        state.description_guid = description_guid;
        state.model_label = form.text("$BTMODEL");
        state.fixed_cargo_label = form.text("$BTFIXEDCARGO");
        let model = &mut state.editor.model;
        model.selectable = Some(form.is_checked("$CSHIPSELECTABLE"));
        model.multi_selectable = Some(form.is_checked("$CSHIPMULTISELECTABLE"));
        model.air_constant_height = form.is_checked("$CSPECIALMOVEMENTTYPE");
        model.attackable.can_be_attacked_by_player =
            opt_text(&form.text("$ATTACKABLEPROPERTIES[5]"));
        let trigger = &mut state.trigger;
        trigger.mode = mode;
        for (target, button) in [
            (&mut trigger.unhide_population, "$BTTRIGGERUNHIDEPOPULATION"),
            (&mut trigger.unlock_population, "$BTTRIGGERUNLOCKPOPULATION"),
            (&mut trigger.unhide_object, "$BTTRIGGERUNHIDEOBJECT"),
            (&mut trigger.unlock_object, "$BTTRIGGERUNLOCKOBJECT"),
        ] {
            target.label = form.text(button);
        }
        self.apply_trigger_mode(mode);
        for index in 1..=4 {
            self.icons().set_png(
                &self.form,
                &format!("$BTINGREDIENT{index}"),
                &self.form.text(&format!("$IINGREDIENTGUID{index}")),
                "back_factory.bmp",
            );
        }
    }

    /// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2,
    /// 0, $PARENT)` → `LOADOBJECT($RES)`.
    fn import_object(&mut self) {
        let outcome = crate::app::pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            5,
        );
        match outcome {
            Ok(Some(text)) => {
                if let Some(guid) = crate::app::parse_import_guid(&text) {
                    self.load_search_result_guid(&guid);
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.notice_status(&format!("Import object (IMPORTOBJECT) failed: {error}"))
            }
        }
    }

    /// Close this window and open the same editor again.
    fn reopen(&mut self) {
        self.save_quick_state();
        self.next_editor = Some(EditorKind::Vehicle);
        self.quit = true;
    }

    fn request_editor(&mut self, editor: EditorKind) {
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX($TAG, $_X, $_Y)` (68268–68274): in-process native `HtmlPanel`
    /// (F49 `html_ui`), opened lazily and reused for later anchors. The panel
    /// renders the shipped `html/<lang>/modtool.htm` (German fallback) as plain
    /// text and keeps its own honest fallback message when the file is missing;
    /// no external browser is launched.
    fn open_help(&mut self, anchor: &str) {
        if self.help_panel.is_none() {
            let options = HtmlPanelOptions {
                lang: self.lang,
                ..HtmlPanelOptions::default()
            };
            match HtmlPanel::open(options, &self.resources) {
                Ok(panel) => self.help_panel = Some(panel),
                Err(error) => {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not open the help viewer (INFOBOX): {error}"),
                        APP_TITLE,
                        0x30,
                    );
                    return;
                }
            }
        }
        if let Some(panel) = self.help_panel.as_mut() {
            panel.info_box(anchor);
        }
    }

    // -----------------------------------------------------------------
    // Clone / reload / language
    // -----------------------------------------------------------------

    fn open_clone_prompt(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let default = state.name.clone();
        // GT("New object:") in VEHICLE_EDITOR 73822.
        let message = translate(self.lang, "New object:");
        match build_prompt(
            &self.resources,
            self.lang,
            self.form.hwnd,
            &message,
            &default,
        ) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(PromptAction::CloneObject);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the New object prompt: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `$BTGETFRESHGUID` (73821): a new name and new GUIDs, everything else
    /// stays.
    fn finish_clone(&mut self, name: String) {
        let (Some(loaded), Some(state)) = (self.loaded.as_ref(), self.state.as_mut()) else {
            return;
        };
        if name.is_empty() {
            return;
        }
        let guid = allocate_guid(loaded, self.allocator.as_ref(), &[]);
        let description_guid = allocate_guid(loaded, self.allocator.as_ref(), &[&guid]);
        self.form.set_text("$INAME", &name);
        self.form.set_text("$IGUID", &guid);
        self.form.set_text("$IGUID_D", &description_guid);
        self.form.set_bk_color_var("$IGUID", Some(COL_YELLOW));
        self.form.set_text("$LBAPPTITLE", "");
        state.editor.model.guid = guid;
        state.editor.model.standard.name = Some(name.clone());
        state.name = name;
        state.description_guid = description_guid;
        state.baseline_description = state.description.clone();
        state.cloned = true;
    }

    /// `$BTRELOAD`: load the ship again as it is on disk.
    fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        if let Some(guid) = self.state.as_ref().map(|state| state.source_guid.clone()) {
            self.load_search_result_guid(&guid);
        }
    }

    /// `GUISWITCHLANG`: rebuild the native form in the other language while
    /// preserving the in-memory model and edits (same approach as
    /// `building_app`).
    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            _ => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let mut window = VEHICLE_WINDOW;
        window.title = APP_TITLE;
        let new_form = match NativeForm::create(
            &window,
            VEHICLE_CONTROLS,
            VEHICLE_MENUS,
            &self.resources,
            new_lang,
            CreateOptions {
                position: match (self.opts.x, self.opts.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                },
                owner: None,
                manual_guid: self.opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        ) {
            Ok(form) => form,
            Err(error) => {
                self.notice_status(&format!("Language switch failed: {error}"));
                return;
            }
        };
        let old_form = std::mem::replace(&mut self.form, new_form);
        drop(old_form);
        self.lang = new_lang;
        self.texts = new_texts;
        if let Some(viewer) = self.model_viewer.as_mut() {
            if let Err(error) = viewer.set_language(&self.resources, new_lang) {
                if let Some(mut viewer) = self.model_viewer.take() {
                    viewer.close();
                }
                self.form.set_image(
                    "$BTMODELVIEW",
                    &self.resources,
                    model_viewer_button_image(false),
                );
                message_box(
                    self.form.hwnd,
                    &format!("Could not update the model viewer language: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
        self.form.show();
        self.initialise_controls();
        if self.model_viewer.is_some() {
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(true),
            );
        }
        if let Some(state) = self.state.as_mut() {
            // Refresh localized derived labels.
            state.model_label = if state.model_guid.is_empty() {
                String::new()
            } else {
                self.texts.text_for_id(&state.model_guid)
            };
            state.fixed_cargo_label = match state.editor.model.fixed_slot_content.as_deref() {
                Some(guid) if !guid.trim().is_empty() => self.texts.text_for_id(guid),
                _ => translate(new_lang, "All"),
            };
        }
        self.sync_form_from_model();
    }

    fn notice_status(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x40);
    }

    // -----------------------------------------------------------------
    // Export (SAVEVEHICLE 59389)
    // -----------------------------------------------------------------

    fn export(&mut self) {
        status(&translate(self.lang, "Saving..."), 0);
        let prepared = self.build_export_bundle().and_then(|bundle| {
            let request = self.create_mod_request_from_bundle(&bundle)?;
            Ok((bundle, request))
        });
        let (bundle, request) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                status("", 0);
                self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                if self.opts.auto_save.is_none() {
                    message_box(
                        self.form.hwnd,
                        &format!("Export failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
                return;
            }
        };
        self.last_create_request = Some(request.clone());
        if let Some(path) = self.opts.auto_save.clone() {
            let _ = self.write_export_file(&path, &bundle);
            return;
        }
        self.save_yard();
        let Some(result) = crate::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) else {
            self.export_status = Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            status("", 0);
            return;
        };
        self.export_status = Some(crate::app::create_mod_export_status(&result));
        let app_root = request.export.layout.app_dir().to_path_buf();
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &mut self.texts,
            &result,
            &SavedMod {
                kind: EditorKind::Vehicle,
                guid: &bundle.guid,
                name: &bundle.name,
                description_guid: &bundle.description_guid,
                description: &bundle.description,
            },
        );
        if let Some(state) = self.state.as_mut() {
            state.source_guid = bundle.guid;
        }
    }

    /// Write only the XML of the mod (`--auto-save` and tests).
    fn write_export_file(
        &mut self,
        path: &Path,
        bundle: &VehicleExportBundle,
    ) -> Result<(), String> {
        let written = fs::write(path, &bundle.output).map_err(|error| error.to_string());
        let mut report = format!("export_path: {}\nexport_ok: {}\n", path.display(), written.is_ok());
        match &written {
            Ok(()) => report.push_str(&format!(
                "export_is_new: {}\nexport_changed: {}\nexport_description_guid: {}\nexport_notes: {:?}\n",
                is_mod_guid(&bundle.guid),
                bundle.changed,
                bundle.description_guid,
                bundle.notes
            )),
            Err(error) => report.push_str(&format!("export_error: {error}\n")),
        }
        self.export_status = Some(report);
        written
    }

    fn build_export_bundle(&mut self) -> Result<VehicleExportBundle, String> {
        let author = modtool_author(&self.resources);
        let editor_files = self.resources.editor_files.clone();
        let own_icon = self.icon_file().is_some();
        let (Some(loaded), Some(state)) = (self.loaded.as_ref(), self.state.as_mut()) else {
            return Err("no ship loaded".to_owned());
        };
        let outcome = build_export(
            state,
            loaded,
            editor_files.as_deref(),
            self.allocator.as_ref(),
            own_icon,
        )?;
        self.form.set_text("$IGUID_D", &state.description_guid);
        let mut notes = outcome.notes;
        let guid = state.guid().to_owned();
        let (mut output, lint, collector) = save_tools::append_export_triggers(
            &modops_wrapper(&author, &guid, &outcome.asset_xml, &[]),
            &ExportTriggers {
                guid: &guid,
                extra_guids: &[state.description_guid.as_str()],
                state: &state.trigger,
                chain_guid: None,
                reset: true,
            },
            &self.texts,
            Some(loaded),
            &self.resources,
        )?;
        notes.extend(lint);

        // XMLSAVESHIPYARDS (59173) and SAVESKINS (59635)
        let yard = self
            .yard
            .as_ref()
            .and_then(|yard| yard.reposition_modops(&guid, "").ok())
            .unwrap_or_default();
        let mut more: String = yard
            .requests
            .iter()
            .map(|request| request.to_xml() + "\n")
            .collect();
        let mut skins: Vec<Skin> = Vec::new();
        for skin in &state.editor.model.skins {
            if skins.iter().any(|known| known.guid == *skin) {
                continue;
            }
            match Skin::read(loaded, skin) {
                Ok(skin) => {
                    more.push_str(&skin.modop_xml()?);
                    skins.push(skin);
                }
                Err(error) => notes.push(format!("skin {skin}: {error}")),
            }
        }
        let end = output
            .rfind("</ModOps>")
            .ok_or("the exported document has no <ModOps>")?;
        output.insert_str(end, &more);

        // SAVEMODTOOLDATA (59572)
        let modtool_data = modtool_features::export::ModToolData {
            menu_string: Some(yard.yard_data).filter(|data| !data.is_empty()),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&state.trigger))
        };
        apply_export_modtool_block(
            &mut output,
            modtool_mods::compiler::LegacyEditor::Vehicle,
            &modtool_data,
            &author,
            &mut notes,
        );
        notes.extend(crate::packaging::validate_export_modops(&output)?);
        Ok(VehicleExportBundle {
            guid,
            description_guid: state.description_guid.clone(),
            name: state.name.clone(),
            description: state.description.clone(),
            output,
            skins,
            modtool_data,
            author,
            collector,
            notes,
            changed: outcome.changed,
        })
    }

    fn create_mod_request_from_bundle(
        &self,
        bundle: &VehicleExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let object_name = if bundle.name.trim().is_empty() {
            bundle.guid.clone()
        } else {
            bundle.name.clone()
        };
        let mut export = modtool_features::export::ExportRequest::new(
            crate::app::export_layout(&app_root, &bundle.author),
            modtool_mods::compiler::LegacyEditor::Vehicle,
            object_name,
            bundle.guid.clone(),
        )
        .with_description(bundle.description.clone(), bundle.description_guid.clone())
        .with_region("")
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool_data.clone();
        export.icon_source = self.icon_file();

        let graphics = [
            Some(app_root.join("modgraphics")),
            crate::icon_ui::resolve_modgraphics_dir(&self.resources),
        ];
        let mut texts = Vec::new();
        for skin in &bundle.skins {
            texts.extend(skin.text_guids().into_iter().filter_map(|guid| {
                let text = self.texts.text_for_id(&guid);
                (text != guid).then_some((guid, text))
            }));
            export.extra_resources.extend(
                graphics
                    .iter()
                    .flatten()
                    .map(|root| skin.resources(root))
                    .find(|found| !found.is_empty())
                    .unwrap_or_default(),
            );
        }
        if !texts.is_empty() {
            export
                .languages
                .get_or_insert_default()
                .extra_entries
                .extend(texts);
        }
        let mut request = crate::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        crate::app::attach_export_model(&mut request, &self.resources, &app_root, false);
        Ok(request)
    }

    /// F14 `CREATEMOD` request built from the current Vehicle model (test seam
    /// verifying name, GUIDs, XML, icon and suffix without opening F14).
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let bundle = self.build_export_bundle()?;
        let request = self.create_mod_request_from_bundle(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    /// Request of the last export attempt (test/evidence seam).
    #[doc(hidden)]
    pub fn test_last_create_request(&self) -> Option<&crate::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }

    /// Test/evidence instrumentation: writable `@ScriptDir` for F14 exports.
    #[doc(hidden)]
    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    /// Test/evidence instrumentation: set `$CURRENTICON` for export requests.
    #[doc(hidden)]
    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }
    // -----------------------------------------------------------------
    // Test / evidence instrumentation
    // -----------------------------------------------------------------

    /// Test/evidence instrumentation: the live native form.
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// Test/evidence instrumentation: the bound editor state, if any.
    pub fn test_state(&self) -> Option<&VehicleState> {
        self.state.as_ref()
    }

    /// Test/evidence instrumentation: export status written by the last
    /// export attempt.
    pub fn test_export_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    /// Test/evidence instrumentation: write `value` into `var` and run the
    /// same `EN_CHANGE` commit path as a real edit.
    pub fn test_edit_text(&mut self, var: &str, value: &str) {
        self.form.set_text(var, value);
        self.commit_value(var, value);
    }

    /// Test/evidence instrumentation: run the `BN_CLICKED` handler for `var`.
    /// Only use it for handlers without a modal dialog/menu.
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Test/evidence instrumentation: set a checkbox/radio and run the same
    /// `BN_CLICKED` handler as a real click.
    pub fn test_set_checked(&mut self, var: &str, checked: bool) {
        self.form.set_checked(var, checked);
        self.handle_click(var);
    }

    /// Test/evidence instrumentation: select a combo index and run the
    /// `CBN_SELCHANGE` handler.
    pub fn test_select_combo(&mut self, var: &str, index: usize) {
        self.form.combo_select(var, index);
        self.handle_combo(var);
    }

    /// Test/evidence instrumentation: select a `$CPROJECTILE` ComboBoxEx index
    /// (`None` clears the selection) and run the `CBN_SELCHANGE` handler.
    pub fn test_select_projectile(&mut self, index: Option<usize>) {
        match index {
            Some(index) => self.form.comboex_select("$CPROJECTILE", index),
            None => self.form.comboex_clear_selection("$CPROJECTILE"),
        }
        if index.is_some() {
            self.handle_combo("$CPROJECTILE");
        }
    }

    /// Test/evidence instrumentation: run the Clone action as if the name
    /// prompt was accepted with `name`.
    pub fn test_clone(&mut self, name: &str) {
        self.finish_clone(name.to_owned());
    }

    /// Test/evidence instrumentation: run the keyboard handler.
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    /// Test/evidence instrumentation: export to `path` without a modal dialog
    /// or message box.
    pub fn test_export_to(&mut self, path: &Path) -> Result<(), String> {
        let bundle = self.build_export_bundle()?;
        self.write_export_file(path, &bundle)
    }

    /// Test/evidence instrumentation: the in-process help panel, if open.
    #[doc(hidden)]
    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Test/evidence instrumentation: the `GLOBALFINDER` catalog built from
    /// the loaded catalog.
    #[doc(hidden)]
    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.tools().finder_catalog()
    }

    /// Test/evidence instrumentation: apply a `GLOBALFINDER` result GUID.
    #[doc(hidden)]
    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    /// Test/evidence instrumentation: canned result for the next picker arm.
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: open model viewer state (`None` when
    /// closed).
    #[doc(hidden)]
    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    /// Test/evidence instrumentation: canned `IMPORTOBJECT` picker result.
    #[doc(hidden)]
    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.import = Some(Ok(outcome.map(str::to_owned)));
    }

    /// Test/evidence instrumentation: simulate a picker failure.
    #[doc(hidden)]
    pub fn test_set_import_error(&mut self, error: &str) {
        self.picker_seam.import = Some(Err(error.to_owned()));
    }

    /// Test/evidence instrumentation: use a temp sandbox quicksave root.
    #[doc(hidden)]
    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
    }

    /// Test/evidence instrumentation: run `DEFLOAD` on the live form.
    #[doc(hidden)]
    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    /// Test/evidence instrumentation: run `DEFSAVE`.
    #[doc(hidden)]
    pub fn test_quick_save(&mut self) {
        self.save_quick_state();
    }

    /// Test/evidence instrumentation: current `next_editor` request.
    #[doc(hidden)]
    pub fn test_next_editor(&self) -> Option<EditorKind> {
        self.next_editor
    }

    // -----------------------------------------------------------------
    // Native inspection report (evidence for `--dump-report`)
    // -----------------------------------------------------------------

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
        out.push_str("editor: Vehicle (Vehicle)\n");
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
        {
            let form = &self.form;
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            let mut client: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetWindowRect(form.hwnd, &mut rect);
                GetClientRect(form.hwnd, &mut client);
            }
            let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
            let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
            out.push_str(&format!(
                "main_window: rect=({}, {}, {}, {}) client={}x{} style=0x{style:08X} exstyle=0x{exstyle:08X} visible={}\n",
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                client.right - client.left,
                client.bottom - client.top,
                form.is_visible()
            ));
            let children = crate::native::inspect::children(form.hwnd);
            out.push_str(&format!("main_child_windows: {}\n", children.len()));
            let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
            for child in &children {
                *by_class.entry(child.class.clone()).or_default() += 1;
            }
            out.push_str(&format!("main_classes: {by_class:?}\n"));
            out.push_str(
                "\n# main native controls (HWND order, with AutoIt instance/source line)\n",
            );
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
        }
        if let Some(state) = &self.state {
            let model = &state.editor.model;
            out.push_str("\n# bound editor model\n");
            out.push_str(&format!("guid: {}\n", state.guid()));
            out.push_str(&format!("name: {}\n", state.name));
            out.push_str(&format!("description: {}\n", state.description));
            out.push_str(&format!("description_guid: {}\n", state.description_guid));
            out.push_str(&format!(
                "description_baseline: {}\n",
                state.baseline_description
            ));
            out.push_str(&format!("template: {}\n", model.template));
            out.push_str(&format!("model_filename: {:?}\n", model.model_filename));
            out.push_str(&format!("model_guid: {}\n", state.model_guid));
            out.push_str(&format!("model_label: {}\n", state.model_label));
            out.push_str(&format!("fixed_cargo_label: {}\n", state.fixed_cargo_label));
            out.push_str(&format!(
                "projectile: asset={:?} selected={:?}\n",
                model.projectile_asset,
                self.form.comboex_selected("$CPROJECTILE")
            ));
            out.push_str(&format!(
                "selectable: {:?} checkbox={}\n",
                model.selectable,
                model.selectable_checkbox()
            ));
            out.push_str(&format!(
                "multi_selectable: {:?} checkbox={}\n",
                model.multi_selectable,
                model.multi_selectable_checkbox()
            ));
            out.push_str(&format!(
                "air_constant_height: {}\n",
                model.air_constant_height
            ));
            out.push_str(&format!("mesh_placement: {:?}\n", model.mesh_placement));
            out.push_str(&format!(
                "path_planner_layer: {:?}\n",
                model.path_planner_layer
            ));
            out.push_str(&format!("socket_count: {:?}\n", model.socket_count));
            out.push_str(&format!("slot_count: {:?}\n", model.slot_count));
            out.push_str(&format!("stack_limit: {:?}\n", model.stack_limit));
            out.push_str(&format!(
                "fixed_slot_content: {:?}\n",
                model.fixed_slot_content
            ));
            out.push_str(&format!("ship_maintenance: {:?}\n", model.ship_maintenance));
            out.push_str(&format!(
                "influence_cost_points: {:?}\n",
                model.influence_cost_points
            ));
            out.push_str(&format!(
                "influence_cost_type: {:?}\n",
                model.influence_cost_type
            ));
            out.push_str(&format!(
                "crafting_time_seconds: {:?}\n",
                model.crafting_time_seconds
            ));
            let walking = [
                ("forward_speed", &model.walking.forward_speed),
                ("acceleration", &model.walking.acceleration),
                ("deceleration", &model.walking.deceleration),
                ("turn_radius", &model.walking.turn_radius),
                ("turn_speed", &model.walking.turn_speed),
                ("turn_speed_in_place", &model.walking.turn_speed_in_place),
                ("leaning_max_angle", &model.walking.leaning_max_angle),
                (
                    "wind_min_slowdown_factor",
                    &model.walking.wind_min_slowdown_factor,
                ),
                (
                    "wind_max_speedup_factor",
                    &model.walking.wind_max_speedup_factor,
                ),
            ];
            for (name, value) in walking {
                out.push_str(&format!("walking.{name}: {value:?}\n"));
            }
            let attacker = [
                ("attack_range", &model.attacker.attack_range),
                ("line_of_sight_range", &model.attacker.line_of_sight_range),
                ("reload_time", &model.attacker.reload_time),
                ("base_damage", &model.attacker.base_damage),
                ("accuracy_base", &model.attacker.accuracy_base),
                (
                    "accuracy_increase_over_distance",
                    &model.attacker.accuracy_increase_over_distance,
                ),
                ("accuracy_speed_decay", &model.attacker.accuracy_speed_decay),
                ("projectile_count", &model.attacker.projectile_count),
            ];
            for (name, value) in attacker {
                out.push_str(&format!("attacker.{name}: {value:?}\n"));
            }
            let attackable = [
                ("maximum_hit_points", &model.attackable.maximum_hit_points),
                (
                    "self_heal_per_heal_tick",
                    &model.attackable.self_heal_per_heal_tick,
                ),
                ("accuracy_width", &model.attackable.accuracy_width),
                ("alert_range", &model.attackable.alert_range),
                (
                    "self_heal_paused_time_if_attacked",
                    &model.attackable.self_heal_paused_time_if_attacked,
                ),
                (
                    "can_be_attacked_by_player",
                    &model.attackable.can_be_attacked_by_player,
                ),
            ];
            for (name, value) in attackable {
                out.push_str(&format!("attackable.{name}: {value:?}\n"));
            }
            out.push_str(&format!(
                "costs: {:?}\n",
                model
                    .costs
                    .iter()
                    .map(|item| format!(
                        "{}+{}",
                        item.ingredient.as_deref().unwrap_or(""),
                        item.amount.as_deref().unwrap_or("")
                    ))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!(
                "maintenances: {:?}\n",
                model
                    .maintenances
                    .iter()
                    .map(|item| format!(
                        "{}+{}+{}",
                        item.product.as_deref().unwrap_or(""),
                        item.amount.as_deref().unwrap_or(""),
                        item.inactive_amount.as_deref().unwrap_or("")
                    ))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!("skins: {:?}\n", model.skins));
            out.push_str(&format!(
                "expedition.base_morale: {:?}\n",
                model.expedition.base_morale
            ));
            out.push_str(&format!(
                "expedition.item_difficulties: {:?}\n",
                model.expedition.item_difficulties
            ));
            out.push_str(&format!(
                "expedition.fluff_text: {:?}\n",
                model.expedition.fluff_text
            ));
            let rows = state.expedition_rows(self.resources.editor_files.as_deref(), &self.texts);
            for (index, (label, amount, attribute)) in rows.iter().enumerate() {
                out.push_str(&format!(
                    "expedition_row.{index}: label={label:?} amount={amount:?} guid={attribute:?}\n"
                ));
            }
            let trade = &self.trade;
            out.push_str(&format!(
                "trade.max_good_transfer_amount_normal: {}\n",
                trade.max_good_transfer_amount_normal
            ));
            out.push_str(&format!(
                "trade.max_trade_actions_per_station_normal: {}\n",
                trade.max_trade_actions_per_station_normal
            ));
            out.push_str(&format!(
                "trade.max_good_transfer_amount_oil: {}\n",
                trade.max_good_transfer_amount_oil
            ));
            out.push_str(&format!(
                "trade.max_trade_actions_per_station_oil: {}\n",
                trade.max_trade_actions_per_station_oil
            ));
            out.push_str(&format!(
                "trade.max_good_transfer_amount_charter: {}\n",
                trade.max_good_transfer_amount_charter
            ));
            out.push_str(&format!("trade.harbour_range: {}\n", trade.harbour_range));
            out.push_str(&format!(
                "trade.trader_reroll_interval: {}\n",
                trade.trader_reroll_interval
            ));
            out.push_str(&format!(
                "trade.trader_reroll_cost_base: {}\n",
                trade.trader_reroll_cost_base
            ));
            out.push_str(&format!(
                "trade.trader_reroll_cost_increase: {}\n",
                trade.trader_reroll_cost_increase
            ));
            out.push_str(&format!("auto_cargo: {}\n", self.auto_cargo));
            out.push_str(&format!("trigger_mode: {:?}\n", state.trigger.mode));
            out.push_str(&format!("trigger.bind: {}\n", state.trigger.bind));
            let targets = [
                ("unhide_population", &state.trigger.unhide_population),
                ("unlock_population", &state.trigger.unlock_population),
                ("unhide_object", &state.trigger.unhide_object),
                ("unlock_object", &state.trigger.unlock_object),
            ];
            for (name, target) in targets {
                out.push_str(&format!(
                    "trigger.{name}: label={:?} amount={:?} guid={:?}\n",
                    target.label, target.amount, target.guid
                ));
            }
            out.push_str(&format!("cloned: {}\n", state.cloned));
        }
        {
            // Selected GUI state, so tests can prove model -> form sync.
            let form = &self.form;
            out.push_str("\n# bound form controls (selected)\n");
            for var in [
                "$IGUID",
                "$IGUID_D",
                "$INAME",
                "$IDESC",
                "$BTTEMPLATE",
                "$IMODELGUID",
                "$BTMODEL",
                "$INUMITEMSLOTS",
                "$INUMCARGOSLOTS",
                "$ICARGOSTACK",
                "$IMAINTENANCE",
                "$IINFLUENCE",
                "$ICRAFTINGTIME",
                "$IFIXEDCARGOGUID",
                "$BTFIXEDCARGO",
                "$IEXPBASEMORALE",
                "$ATTACKABLEPROPERTIES[5]",
                "$LBAPPTITLE",
            ] {
                out.push_str(&format!("form.{var}: {}\n", form.text(var)));
            }
            for var in [
                "$AUTOSHIPCARGO",
                "$CSHIPSELECTABLE",
                "$CSHIPMULTISELECTABLE",
                "$CSPECIALMOVEMENTTYPE",
                "$CTRIGGERTRUE",
                "$CTRIGGERPOPULATION",
                "$CTRIGGEROBJECT",
                "$CTRIGGERUNLOCK",
            ] {
                out.push_str(&format!("form.{var}: {}\n", form.is_checked(var)));
            }
            out.push_str(&format!(
                "form.$CMESHPLACEMENT: {:?}\n",
                form.combo_selected("$CMESHPLACEMENT")
            ));
            out.push_str(&format!(
                "form.$CPATHPLANNERLAYER: {:?}\n",
                form.combo_selected("$CPATHPLANNERLAYER")
            ));
            out.push_str(&format!(
                "form.$CPROJECTILE: {:?}\n",
                form.comboex_selected("$CPROJECTILE")
            ));
            let skin_rows: Vec<Vec<String>> = (0..form.listview_count("$LSKINS"))
                .map(|row| form.listview_cells("$LSKINS", row, 2))
                .collect();
            out.push_str(&format!("form.$LSKINS: {skin_rows:?}\n"));
        }
        if let Some(status) = &self.export_status {
            out.push_str("\n# export (test helper)\n");
            out.push_str(status);
        }
        let _ = std::fs::write(&path, out);
    }
}

fn key_down(key: u16) -> bool {
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// Forget the name behind a trigger button that was cleared.
fn clear_trigger_label(trigger: &mut crate::product::TriggerState, var: &str) {
    let target = match var {
        "$BTTRIGGERUNHIDEPOPULATION" => &mut trigger.unhide_population,
        "$BTTRIGGERUNLOCKPOPULATION" => &mut trigger.unlock_population,
        "$BTTRIGGERUNHIDEOBJECT" => &mut trigger.unhide_object,
        "$BTTRIGGERUNLOCKOBJECT" => &mut trigger.unlock_object,
        _ => return,
    };
    target.label.clear();
}

fn amount_index(var: &str) -> Option<usize> {
    match var {
        "$IAMOUNT1" | "$IINGREDIENTGUID1" => Some(0),
        "$IAMOUNT2" | "$IINGREDIENTGUID2" => Some(1),
        "$IAMOUNT3" | "$IINGREDIENTGUID3" => Some(2),
        "$IAMOUNT4" | "$IINGREDIENTGUID4" => Some(3),
        "$IAMOUNT5" | "$IINGREDIENTGUID5" => Some(4),
        "$IAMOUNT6" | "$IINGREDIENTGUID6" => Some(5),
        _ => None,
    }
}

/// Parse `$PREFIX[<index>]` returning `<index>`.
fn bracket_index(var: &str, prefix: &str) -> Option<usize> {
    let rest = var.strip_prefix(prefix)?.strip_suffix(']')?;
    rest.parse::<usize>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIP: &str = "<Asset><Template>TradeShip</Template><Values><Standard><GUID>100438</GUID><Name>Schooner</Name><IconFilename>data/ui/ship.png</IconFilename><InfoDescription>1083</InfoDescription></Standard><Object><Skins><SkinList /></Skins></Object><Walking><ForwardSpeed>5</ForwardSpeed></Walking><Selection><Selectable>1</Selectable><GUIType>Ship</GUIType></Selection><BuildPermit /><Unknown><Kept>yes</Kept></Unknown></Values></Asset>";
    const SKIN: &str = "<Asset><Template>Skin</Template><Values><Standard><GUID>133344</GUID><ID>red</ID><Name>Red</Name></Standard><Skin><SkinName>5001</SkinName><SkinDescription>5002</SkinDescription></Skin></Values></Asset>";
    const YARD: &str = "<Asset><Template>Shipyard</Template><Values><Standard><GUID>1010520</GUID><Name>Yard</Name></Standard><Shipyard><AssemblyOptions><Item><Vehicle>118718</Vehicle></Item><Item><Vehicle>100438</Vehicle></Item></AssemblyOptions></Shipyard></Values></Asset>";

    /// The editor with the ship above, in a program folder of its own.
    fn open(root: &Path) -> VehicleApp {
        let assets = root.join("bin").join("collection.xml");
        fs::create_dir_all(assets.parent().unwrap()).unwrap();
        fs::create_dir_all(root.join("EditorFiles/_tAll")).unwrap();
        let mut xml = "<ModOps>".to_owned();
        for (guid, asset) in [("100438", SHIP), ("133344", SKIN), ("1010520", YARD)] {
            xml.push_str(&format!(
                "<ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">{asset}</ModOp>"
            ));
        }
        xml.push_str("</ModOps>");
        fs::write(&assets, xml).unwrap();
        let mut app = VehicleApp::new(LaunchOptions {
            editor: EditorKind::Vehicle,
            assets: Some(assets),
            editor_files: Some(root.join("EditorFiles")),
            guid: Some("100438".to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        })
        .unwrap();
        app.run_loop();
        app.quit = false;
        app.test_set_export_root(root);
        app
    }

    fn exported(app: &mut VehicleApp) -> (String, String) {
        let request = app.build_create_mod_request().unwrap();
        let built = modtool_features::export::build_mod(&request.export).unwrap();
        let read = |path: &str| fs::read_to_string(built.mod_dir.join(path)).unwrap();
        let files = (
            read("data/config/export/main/asset/assets.xml"),
            read("data/config/gui/texts_english.xml"),
        );
        fs::remove_dir_all(&built.mod_dir).unwrap();
        files
    }

    #[test]
    fn trade_settings_and_cloned_skins_reach_their_mods() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let mut app = open(&root);

        // Trade settings: save, reset, load.
        app.set_trade_value("$TRADEROUTEPROPERTIES[0]", "60");
        assert_eq!(app.form.text("$ICARGOSTACK"), "60");
        app.set_trade_value("$TRADEROUTEPROPERTIES[2]", "444");
        assert_eq!(app.form.text("$ICARGOSTACK"), "60");
        app.set_trade_value("$IHARBOURRANGE", "31");
        let folder = app.save_trade().unwrap();
        assert!(folder.ends_with("new_mods/_0Global"), "{folder:?}");
        assert!(folder.join("modtool.tag").is_file());
        app.reset_all_trade();
        app.handle_click("$BTLOADTRADE");
        assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[2]"), "444");
        assert_eq!(app.form.text("$IHARBOURRANGE"), "31");
        app.handle_click("$TRADEROUTEPROPERTIESRESET[2]");
        assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[2]"), "400");
        assert_eq!(app.form.text("$TRADEROUTEPROPERTIES[0]"), "60");
        app.set_trade_value("$IHARBOURRANGE", "far");
        assert!(app.save_trade().unwrap_err().contains("far"));

        // Skins: add one of the game, clone it into a mod, use both.
        app.picker_seam.picked = Some("133344".to_owned());
        app.handle_click("$BTADDSKIN");
        app.clone_skin("133344", "Blue & White", "A new look")
            .unwrap();
        assert_eq!(app.form.listview_count("$LSKINS"), 2);
        assert_eq!(app.form.listview_cell("$LSKINS", 1, 0), "Blue & White");
        let clone = app.form.listview_cell("$LSKINS", 1, 1);
        let skin_mod = root.join("new_mods/_skin_blue___white");
        let tag = fs::read_to_string(skin_mod.join("modtool.tag")).unwrap();
        assert!(tag.contains("Skin"), "{tag}");
        let asset = "data/config/export/main/asset/assets.xml";
        let xml = fs::read_to_string(skin_mod.join(asset)).unwrap();
        assert!(xml.contains(&format!("<GUID>{clone}</GUID>")), "{xml}");
        let (xml, texts) = exported(&mut app);
        assert!(xml.contains(&format!("<SkinAssetGuid>{clone}</SkinAssetGuid>")));
        assert!(xml.contains("<SkinAssetGuid>133344</SkinAssetGuid>"));
        assert!(xml.contains(&format!("<GUID>{clone}</GUID>")));
        assert_eq!(xml.matches("<Template>Skin</Template>").count(), 2);
        assert!(!xml.contains("<ID>red</ID>"));
        assert!(texts.contains("Blue &amp; White") && texts.contains("A new look"));

        // The session editor button switches editors.
        app.handle_click("$BTSESSIONEDITOR");
        assert_eq!(app.next_editor, Some(EditorKind::WorldMap));
    }

    #[test]
    fn a_clone_keeps_everything_of_its_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir.path().join("app"));
        app.texts.insert("1083", "A small ship.");
        app.load_vehicle("100438");
        app.test_edit_text("$VEHICLEPROPERTIES[0]", "7");
        app.finish_clone("Fast Ship".to_owned());
        assert_eq!(app.form.text("$IDESC"), "A small ship.");
        let guid = app.form.text("$IGUID");
        let (xml, texts) = exported(&mut app);
        for part in [
            "<ModOp GUID='114341' Type=\"addNextSibling\">".to_owned(),
            format!("<GUID>{guid}</GUID>"),
            "<Kept>yes</Kept>".to_owned(),
            "<ForwardSpeed>7</ForwardSpeed>".to_owned(),
            "<ItemDifficulties>Hard</ItemDifficulties>".to_owned(),
            "<IconFilename>data/ui/ship.png</IconFilename>".to_owned(),
        ] {
            assert!(xml.contains(&part), "{part} is missing in {xml}");
        }
        for part in ["BuildPermit", "GUIType"] {
            assert!(!xml.contains(part), "{part} is left in {xml}");
        }
        assert!(texts.contains("Fast Ship") && texts.contains("A small ship."));
        // A clone is in no shipyard yet; "Add loaded" puts it there.
        assert!(!xml.contains("addnextsibling"));
        app.edit_yard(true);
        let (xml, _) = exported(&mut app);
        assert!(xml.contains("AssemblyOptions/Item[Vehicle='100438']"), "{xml}");

        // The catalog still has the untouched ship.
        app.handle_click("$BTRELOAD");
        assert_eq!(app.form.text("$IGUID"), "100438");
        assert_eq!(app.form.text("$VEHICLEPROPERTIES[0]"), "5");
    }

    #[test]
    fn unsaved_input_survives_an_editor_change() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let mut app = open(&root);
        app.test_set_quick_root(&root);
        app.finish_clone("Later".to_owned());
        app.test_edit_text("$IDESC", "Not saved yet");
        app.test_set_checked("$CSPECIALMOVEMENTTYPE", true);
        app.picker_seam.picked = Some("133344".to_owned());
        app.handle_click("$BTADDSKIN");
        let guid = app.form.text("$IGUID");
        app.test_quick_save();
        app.load_vehicle("100438");
        assert_eq!(app.form.text("$INAME"), "Schooner");
        app.test_quick_load();
        let state = app.state.as_ref().unwrap();
        assert_eq!(state.guid(), guid);
        assert_eq!(state.name, "Later");
        assert_eq!(state.description, "Not saved yet");
        assert!(state.cloned && state.editor.model.air_constant_height);
        assert_eq!(state.editor.model.skins, ["133344"]);
        assert_eq!(
            state.editor.model.path_planner_layer.as_deref(),
            Some("Air")
        );
        let (xml, _) = exported(&mut app);
        assert!(xml.contains(&format!("<GUID>{guid}</GUID>")));
        assert!(xml.contains("<Kept>yes</Kept>"));
    }

    #[test]
    fn a_right_click_empties_the_field() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir.path().join("app"));
        app.picker_seam.picked = Some("1010196".to_owned());
        app.handle_click("$BTINGREDIENT1");
        assert_eq!(app.form.text("$IINGREDIENTGUID1"), "1010196");
        assert_eq!(app.form.text("$IAMOUNT1"), "10");
        app.clear_by_right_click("$BTINGREDIENT1");
        assert_eq!(app.form.text("$IINGREDIENTGUID1"), "");
        assert_eq!(app.form.text("$IAMOUNT1"), "");
        let model = &app.state.as_ref().unwrap().editor.model;
        assert_eq!(model.costs[0], CostItem::default());
    }
}
