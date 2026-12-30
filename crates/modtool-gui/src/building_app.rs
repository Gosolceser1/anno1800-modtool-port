//! Native Farm / Factory editor application.
//!
//! Mirrors `FARM_EDITOR` (71796-72285) / `FACTORY7_EDITOR` (72298-72575):
//! creates `CREATEFARMGUI` / `CREATEFACTORYGUI` plus the shared
//! `$FACTORYEXGUI` window (`CREATEINCIDENTINFECTABLEGUI`), binds an asset from
//! the catalog with the `LOADFARMXML_INTERNAL` / `LOADFACTORYXML_INTERNAL`
//! field mapping, edits controls in place and exports a ModOps XML file
//! (the XML part of `SAVEFARM` / `SAVEFACTORY7`).
//!
//! # Wave 7a picker wiring
//!
//! Uses the shared picker helpers / `PickerSeam` from `app.rs`:
//! * `$BTOBJID` (`farm_ids.cache` / `factory_ids.cache`), `$BTFREEAREATYPE`
//!   (`freeAreaTypes.cache`) — `QUICKCHOICE` cache pickers.
//! * `$BTSOUND` (`#_tFarms;#_tFactories`), `$BTBOOSTER` (`_tBuffFactory`;
//!   `Tractor`/`Silo` derived from the `TEXTFORID` name; Ctrl clears to `---`),
//!   `$BTOBJFERTI` (`_tFertiFactory`; Ctrl clears), `$BTMODULE` (`#_tFarmfields`).
//! * `$BTADDTARGETGROUP` (`#_lEffects`), `$BTINGREDIENT1..6` (`#_pProducts`,
//!   default amount `10`), `$BTMAINTENANCE1/2` (defaults `25`/`250`),
//!   `$BTTIER0` output product (`#_pProducts`, defaults amount `1`/storage `5`,
//!   `FIXMAINFACTORY` via `catalog_query::show_producer`), `$BTTIER1_1` /
//!   `$BTTIER1_2` input products (`#_pProducts`, defaults `1`/`5`).
//! * `$BTMODEL` (`GETMODEL` via `model_viewer::choose_model`) and `$BTMODELVIEW`
//!   (in-process `ModelViewer` toggle; Esc/close/language/run-loop cleanup,
//!   button image reset).
//! * Four trigger-target buttons (`apply_trigger_target_pick` +
//!   `sync_trigger_values`), `$CPARTICIPANTSQUICK` / `$CBPARTICIPANTS`
//!   (`participant_quick_update`: Population mode, resident targets,
//!   maintenance 2, build-menu row, region), and `$BTSHOWMYITEMS`
//!   (`catalog_query::find_related_items` → native picker → `LOADOBJECT`).
//! * `GENICONLIB` runs the native icon-library dialog; a missing ModTool
//!   directory shows an explicit message.
//!
//! # Wave 7b wiring
//!
//! * `IMPORTOBJECT` (49386–49394) on F9 / Ctrl+O / `$DEFIMPORT` and XML-search
//!   results via `app::pick_import_object_seam` (`quickload::pick_import_object[_preview]_with`,
//!   `$APPMODE` 2 Farm / 3 Factory selecting `QLGETFILEFILTER` category;
//!   preview when `Settings::item_preview`) → `parse_import_guid` →
//!   `load_search_result_guid`; same-editor GUIDs load locally, other-editor
//!   GUIDs queue `PENDING_LOAD_GUID` and switch editor.
//! * `$BTPEEK` (CHECKINGREDIENTS 66897–66899): traces GUID column 1 of
//!   `$LTARGETLIST` (selected rows if any, else all rows;
//!   `TRACELISTFROMLV($LISTVIEW, 0)` 53011–53033) and opens
//!   `effectlist_ui::peek_list_rows`; the target list is `LVS_SORTASCENDING`.
//! * `$BTMODELDEF` (72002–72004 / 72554–72556) and `$BTSOUNDDEF`
//!   (72005–72007 / 72557–72559) reset to the last loaded GUID (`last_guid`,
//!   updated on every successful `load_record`, like `$G_LASTGUID`; clones keep
//!   the source GUID) instead of showing notices.
//! * Cross-editor handoff (`template_for_guid` / `template_editor_kind` with
//!   `_tAll` fallback) from Finder, related items and import.
//! * `DEFSAVE`/`DEFLOAD` quick files per editor kind (`farms.quick` /
//!   `factories.quick` family, sidecars) in the writable
//!   `<settings-app-root>/quicksave` sandbox: `$DEFCANCEL` and editor switches
//!   save, the startup bind loads. **Gap:** `DEFLOAD` restores form controls
//!   only, the typed `BuildingModel` is not refreshed.
//! * First-run `#welcome` help (`settings_ui::welcome_if_due`).
//! * `$BTFINDER` opens the configured external editor on
//!   `Temp/export/current/assets.xml` via `ShellExecuteW` (honest notice when
//!   missing); `$BTFINDERCUR` opens `history_ui::open_history` over the
//!   persistent `History` stack (`History::add` on each load, returned
//!   mutations kept; modal deviation). F44 About outcomes that request
//!   `RELOADAPP` prepare the restart and re-enter `app::run` in-process.
//! * `$DEFEXPORT` (SAVEFARM 54336 / SAVEFACTORY7 53700 → `CREATEMOD`)
//!   opens the native F14 dialog (`createmod_ui::open_create_mod`) with a
//!   `CreateModRequest` built by `build_create_mod_request` (name, GUIDs,
//!   region, save XML, `<ModTool>` data, icon, install defaults; final
//!   `_aw`/`_nw`/`_ar`/`_en` suffix via `derive_export_names`); `--auto-save`
//!   keeps the raw ModOps XML output.
//!
//! # Deviations / remaining gaps
//!
//! * Picker dialogs return a single selection; legacy multi-select loops
//!   (`#_lEffects` target groups) add one row per invocation.
//! * Product-icon blitting (`GUICTRLSETPNG` / `_tAll` icon cache) is skipped
//!   (BMP fallbacks; tooltips are updated). `FIXMAINFACTORY` approximates the
//!   legacy `$ODICTOUTPUTS` check with `catalog_query::show_producer`.
//! * `CREATETIERS` / deeper `$BTTIER*` buttons show the production-chain tier
//!   notice; Ctrl-click on `$BTTIER1_1`/`$BTTIER1_2` shows the
//!   `PC_CHOOSE_DOUBLE` notice; build-menu editing/entry buttons and
//!   `$BTCONVERTREGION` remain honest notices.
//! * The F14 request leaves `ExportRequest::model` as `None`: the `$MODEL`
//!   argument and `FIXMODEL` copy are not wired (custom building model files
//!   are not copied into the mod folder yet).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect,
};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, Prompt, apply_export_modtool_block,
    apply_trigger_target_pick, base_modtool_data, build_prompt, modtool_author, pick_filter,
    pick_id_cache, pick_model, pick_trigger_target, sanitize_file_name,
    trigger_target_kind_for_var, trigger_target_var_names,
};
use crate::building::{
    BuildingKind, BuildingModel, INCIDENT_FIELDS, PARTICIPANT_ARCHETYPES, effect_rows_for,
    fertility_combo_items, participant_combo_items, participant_image, terrain_combo_items,
    work_area_combo_items,
};
use crate::finder_ui::{FinderCatalog, FinderEntry, FinderOptions};
use crate::form::{Kind, Lang, translate};
use crate::form_data_buildings::{
    FACTORY_CONTROLS, FACTORY_EXTRAS_CONTROLS, FACTORY_EXTRAS_WINDOW, FACTORY_MENUS,
    FACTORY_WINDOW, FARM_CONTROLS, FARM_EXTRAS_CONTROLS, FARM_EXTRAS_WINDOW, FARM_MENUS,
    FARM_WINDOW,
};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::loader::{CatalogLoader, LoadedCatalog, LoaderEvent};
use crate::menu_panel::{CurrentObject, HOST_MENU_FILTER, MenuPanel, menu_use, set_rows_mode};
use crate::model_viewer::{
    ModelViewer, ModelViewerOptions, model_viewer_button_image, open_model_viewer,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::product::{GuidAllocator, TriggerMode, TriggerState, free_guid_with};
use crate::resources::Resources;
use crate::texts::GameTexts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptAction {
    CloneObject,
    /// Fallback position of the selected build-menu row.
    FallbackPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceAction {
    InfluenceCostType,
}

/// Influence cost types offered by CHECKINGREDIENTS 66803 (the count "13" is
/// not part of the entries).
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

#[derive(Debug, Clone)]
struct BuildingExportBundle {
    model: BuildingModel,
    output: String,
    modtool_data: modtool_features::export::ModToolData,
    author: String,
    notes: Vec<String>,
    is_new: bool,
    editor: modtool_mods::compiler::LegacyEditor,
}

pub struct BuildingApp {
    opts: LaunchOptions,
    kind: BuildingKind,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    extras: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    model: Option<BuildingModel>,
    current_icon: Option<String>,
    /// `$ODICTINPUTS` / `$ODICTOUTPUTS` of the loaded catalog.
    chain_index: Option<modtool_features::editors::FactoryIndex>,
    prompt: Option<Prompt>,
    prompt_action: Option<PromptAction>,
    choice: Option<crate::choice::QuickChoice>,
    choice_action: Option<ChoiceAction>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    help_panel: Option<HtmlPanel>,
    /// In-process model viewer (`$BTMODELVIEW` toggle).
    model_viewer: Option<ModelViewer>,
    /// One-shot test seam for the modal picker helpers.
    picker_seam: PickerSeam,
    /// Test/evidence override for the writable quicksave workspace root.
    quick_root_override: Option<PathBuf>,
    /// Persistent `$G_HISTORY` stack (`HISTADDTHIS` on every load).
    history: modtool_features::history::History,
    /// Test seam: writable `@ScriptDir` for F14 exports.
    export_root_override: Option<PathBuf>,
    /// Last F14 `CREATEMOD` request built by an export (test seam).
    last_create_request: Option<crate::createmod_ui::CreateModRequest>,
    /// `$G_LASTGUID` equivalent: GUID of the asset bound by the last load
    /// (`$BTMODELDEF` / `$BTSOUNDDEF` reset target; clones keep it).
    last_guid: String,
    fertility_items: Vec<(String, String)>,
    /// Build-menu preview and position mode.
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

/// `$G_ONLINE_BUILDMENU` (38332).
const ONLINE_BUILD_MENU_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";

/// Form tables for one editor (main window, extras window, menus).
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

impl BuildingApp {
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
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            model: None,
            current_icon: None,
            chain_index: None,
            prompt: None,
            prompt_action: None,
            choice: None,
            choice_action: None,
            help_panel: None,
            model_viewer: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            history: modtool_features::history::History::new(),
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

    /// Initial control state from `FARM_EDITOR` 71801-71829 /
    /// `CREATEFACTORYGUI` 62880-62889: combo items and "Loading...".
    fn initialise_controls(&mut self) {
        let terrain = terrain_combo_items(self.lang);
        self.form
            .combo_set_items("$CBTERRAINTYPE", &terrain, Some(0));
        let participants = participant_combo_items(self.lang);
        self.form
            .combo_set_items("$CBPARTICIPANTS", &participants, None);
        self.fertility_items = fertility_combo_items(
            self.resources.editor_files.as_deref(),
            &self.texts,
            self.lang,
        );
        let fertility_labels: Vec<String> = self
            .fertility_items
            .iter()
            .map(|(_, label)| label.clone())
            .collect();
        self.form
            .combo_set_items("$CBFERTILITY", &fertility_labels, Some(0));
        if self.kind == BuildingKind::Factory {
            let work = work_area_combo_items(self.lang);
            self.form.combo_set_items("$CBWORKAREAS", &work, Some(0));
        }
        self.form.fit_amount_fonts();
        // FARMCREATECOSTS 66280-66285: ModTool sets the check box itself.
        let automatic = self
            .resources
            .modtool_dir
            .as_deref()
            .and_then(|dir| modtool_features::settings::Settings::load(dir).ok())
            .is_none_or(|load| load.settings.auto_handle_main_factory);
        self.form.set_enabled_var("$MAINFACTORYCHECK", !automatic);
        self.form.set_text("$LBAPPTITLE", "");
        // Creation state: trigger mode "Always" (`$CTRIGGERTRUE` checked).
        self.form.set_checked("$CTRIGGERTRUE", true);
        self.extras.hide();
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
            .unwrap_or_else(|| self.kind.default_guid().to_owned())
    }

    fn bind_default(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self.requested_guid();
        let mut record_index = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == requested);
        if record_index.is_none() {
            record_index = loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == self.kind.default_guid());
        }
        if record_index.is_none() {
            record_index = loaded.catalog.assets.iter().position(|asset| {
                self.kind.template_prefixes().iter().any(|prefix| {
                    asset.effective_template.starts_with(prefix)
                        || asset.template.starts_with(prefix)
                })
            });
        }
        match record_index {
            Some(index) => {
                self.load_record(index);
                if self.model.is_some() {
                    self.load_quick_state();
                }
            }
            None => {
                message_box(
                    self.form.hwnd,
                    &format!(
                        "No {} asset found in the catalog for GUID {}.",
                        self.kind.label(),
                        requested
                    ),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn load_record(&mut self, record_index: usize) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        match BuildingModel::load(
            loaded,
            record_index,
            self.kind,
            self.resources.editor_files.as_deref(),
            &self.texts,
            self.lang,
        ) {
            Ok(mut model) => {
                let menus = menu_use(loaded, &model.guid, self.kind, &self.texts, self.lang);
                model.build_menu_rows = menus.rows;
                if let Some(chain) = menus.chain {
                    model.chain_guid = chain;
                }
                self.menu_panel = MenuPanel::default();
                self.current_icon = None;
                let _ = self.history.add(&model.guid);
                self.last_guid = model.guid.clone();
                self.model = Some(model);
                self.sync_form_from_model();
                self.bound_once = true;
                self.form.set_text("$LBAPPTITLE", "");
                if self.opts.show_extras {
                    self.extras.show();
                    if let Some(tab) = self.opts.extras_tab {
                        self.extras.select_tab("$TABFACTORYEXTRA", tab);
                    }
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not bind {} asset: {error}", self.kind.label()),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    // -----------------------------------------------------------------
    // Model -> form
    // -----------------------------------------------------------------

    fn sync_form_from_model(&mut self) {
        let Some(model) = self.model.clone() else {
            return;
        };
        let image_model = if !model.model_guid.is_empty() {
            self.text_for(&model.model_guid)
        } else if !model.model_filename.is_empty() {
            model
                .model_filename
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&model.model_filename)
                .to_owned()
        } else {
            String::new()
        };
        {
            let form = &self.form;
            form.set_text("$IGUID", &model.guid);
            // UPDATEGUIDLABEL: yellow for own objects.
            let color = if model.is_mod_guid() {
                15_843_084
            } else {
                0xDA_CF_A7
            };
            form.set_bk_color_var("$IGUID", Some(color));
            form.set_text("$IGUID_D", &model.description_guid);
            form.set_text("$INAME", &model.name);
            form.set_text("$IDESC", &model.description);
            // The Factory loader starts from "-" (50623), the Farm loader from "".
            form.set_text(
                "$BTOBJID",
                if model.object_id.is_empty() && self.kind == BuildingKind::Factory {
                    "-"
                } else {
                    &model.object_id
                },
            );
            form.set_text("$BTTEMPLATE", &model.template);
            let icon = self
                .current_icon
                .clone()
                .unwrap_or_else(|| model.icon_filename.clone());
            self.icons().update_icon(form, &icon, "back_factory.bmp");
            form.set_text("$BTSOUND", &model.name);
            form.set_text("$ISOUNDGUID", &model.sound_guid);
            form.set_text("$BTMODEL", &image_model);
            form.set_text(
                "$IMODELGUID",
                if model.model_guid.is_empty() {
                    &model.model_filename
                } else {
                    &model.model_guid
                },
            );

            // Participant combo and picture.
            if let Some(index) = model.participant_index {
                form.combo_select("$CBPARTICIPANTS", index);
                let picture = participant_image(index);
                if !picture.is_empty() {
                    self.icons().set_res_png(form, "$BTPARTIMG", picture);
                }
            }
            // Regions (SETREGIONSTRING 47650-47671).
            for (index, var) in ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"]
                .iter()
                .enumerate()
            {
                form.set_checked(var, model.regions[index]);
            }
            form.set_checked("$CADDDECAL", model.add_decal);
            form.set_enabled_var("$CADDDECAL", model.terrain_index > 0);
            form.combo_select("$CBTERRAINTYPE", model.terrain_index.min(3));
            let fertility_selection = model
                .fertility_index
                .min(self.fertility_items.len().saturating_sub(1));
            if fertility_selection == 0 {
                form.combo_clear_selection("$CBFERTILITY");
            } else {
                form.combo_select("$CBFERTILITY", fertility_selection);
            }
            form.set_text("$IFERTILITYGUID", &model.fertility_guid);

            // Costs.
            for index in 0..6 {
                form.set_text(
                    &format!("$IINGREDIENTGUID{}", index + 1),
                    &model.ingredients[index].guid,
                );
                form.set_text(
                    &format!("$IAMOUNT{}", index + 1),
                    &model.ingredients[index].amount,
                );
                self.icons().set_png(
                    form,
                    &format!("$BTINGREDIENT{}", index + 1),
                    // 51239-51244: a slot without an amount shows the blank tile.
                    if model.ingredients[index].amount.is_empty() {
                        ""
                    } else {
                        &model.ingredients[index].guid
                    },
                    "back_factory.bmp",
                );
            }
            for index in 0..2 {
                form.set_text(
                    &format!("$IMAINTENANCEGUID{}", index + 1),
                    &model.maintenance[index].guid,
                );
                form.set_text(
                    &format!("$IMAINTENANCEAMOUNT{}", index + 1),
                    &model.maintenance[index].amount,
                );
                self.icons().set_png(
                    form,
                    &format!("$BTMAINTENANCE{}", index + 1),
                    &model.maintenance[index].guid,
                    "back_factory.bmp",
                );
            }
            // An asset without these values has the template's defaults.
            let or = |text: &str, default: &str| {
                if text.trim().is_empty() {
                    default
                } else {
                    text
                }
                .to_owned()
            };
            form.set_text(
                "$BTCHOOSEINFLUENCECOSTTYPE",
                &or(&model.influence_cost_type, "None"),
            );
            form.set_text(
                "$IINFLUENCECOSTPOINTS",
                &or(&model.influence_cost_points, "1"),
            );

            // Checkboxes.
            form.set_checked("$MAINFACTORYCHECK", model.main_factory);
            form.set_checked("$CELECTRICITYPROFIT", model.boosted_industry);
            form.set_checked("$CELECTRICITY", model.mandatory_industry);
            form.set_checked("$CHEAT", model.heated);
            form.set_checked("$CIRRIGATION", model.irrigation);
            form.set_checked("$CIRRIGATIONPROFIT", model.irrigation_profit);
            form.set_checked("$CADDTOPRODUCTIVITYINCREASE", model.add_to_productivity);
            form.set_checked("$CRAILROAD", model.rail);

            // Outputs / inputs / cycle.
            form.set_text("$IOUTPUTGUID", &model.output.guid);
            form.set_text("$IOUTPUTAMOUNT", &model.output.amount);
            form.set_text("$IOUTPUTMAX", &model.output.storage);
            form.set_text("$ICYCLETIME", &model.cycle_time);
            form.set_text("$IINPUTGUID1", &model.inputs[0].guid);
            form.set_text("$IINPUTGUID2", &model.inputs[1].guid);
            form.set_text("$IINPUTAMOUNT1", &model.inputs[0].amount);
            form.set_text("$IINPUTAMOUNT2", &model.inputs[1].amount);
            form.set_text("$IINPUTMAX1", &model.inputs[0].storage);
            form.set_text("$IINPUTMAX2", &model.inputs[1].storage);

            // Farm production-type panel and free-area/module fields.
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

            // Factory slot / chain.
            if self.kind == BuildingKind::Factory {
                form.combo_select(
                    "$CBWORKAREAS",
                    model
                        .work_area_index
                        .min(crate::building::WORK_AREAS.len() - 1),
                );
            }
            form.set_text("$LBFRESHPRODCHAIN", &model.chain_guid);
            // GUICTRLSETDATACOL
            let color = if model.chain_guid.trim().parse::<u64>().unwrap_or(0) >= 1_400_000_000 {
                8_450_176
            } else {
                15_790_208
            };
            form.set_bk_color_var("$LBFRESHPRODCHAIN", Some(color));
            // CHECKSLOTOPTIONS (66748-66753)
            form.set_enabled_var(
                "$CBWORKAREAS",
                model.template.contains("SlotFactoryBuilding7"),
            );

            // Effect lists and build menu entries.
            form.listview_clear("$LTARGETLIST");
            for row in &model.effect_rows {
                form.listview_add_row("$LTARGETLIST", row);
            }
            form.listview_clear("$LBUILDMENULIST");
            for row in &model.build_menu_rows {
                form.listview_add_row("$LBUILDMENULIST", row);
            }

            // Incident tab inputs (19).
            for (index, field) in INCIDENT_FIELDS.iter().enumerate() {
                form.set_text(field.var, &model.incident[index]);
            }

            self.sync_trigger_values(&model.trigger);
        }
        self.show_chain_icons();
        self.show_menu_row(0);
        if self.kind == BuildingKind::Farm {
            self.apply_farm_area_radio();
        }
        let _ = model;
    }

    /// `HANDLEFARMAREARADIO` 51048-51095: show the module controls or the
    /// free-area controls depending on the selected production type.
    fn apply_farm_area_radio(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let modules = model.has_modules;
        let form = &self.form;
        if form.hwnd_by_var("$CHASMODULES").is_none() {
            return;
        }
        form.set_checked("$CHASMODULES", modules);
        form.set_checked("$CHASRANGE", !modules);
        let range_vars = [
            "$LBLMODULES",
            "$INUMMODULES",
            "$BTMODULE",
            "$BTBOOSTER",
            "$LBLBOOSTER",
            "$BTOBJFERTI",
            "$LBLOBJFERTI",
            "$IFRADIUS",
            "$LBLFRADIUS",
            "$BTEDITFIELDS",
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
            "$BTCLONEFARMFIELD",
        ];
        for var in range_vars {
            let show = if modules {
                matches!(
                    var,
                    "$LBLMODULES"
                        | "$INUMMODULES"
                        | "$BTMODULE"
                        | "$BTBOOSTER"
                        | "$LBLBOOSTER"
                        | "$BTOBJFERTI"
                        | "$LBLOBJFERTI"
                        | "$IFRADIUS"
                        | "$LBLFRADIUS"
                        | "$BTCLONEFARMFIELD"
                )
            } else {
                !matches!(
                    var,
                    "$LBLMODULES"
                        | "$INUMMODULES"
                        | "$BTMODULE"
                        | "$BTBOOSTER"
                        | "$LBLBOOSTER"
                        | "$BTOBJFERTI"
                        | "$LBLOBJFERTI"
                        | "$IFRADIUS"
                        | "$LBLFRADIUS"
                        | "$BTCLONEFARMFIELD"
                )
            };
            form.set_visible_var(var, show);
        }
        form.set_visible_var("$BTEDITFIELDS", false);
    }

    fn sync_trigger_values(&mut self, trigger: &TriggerState) {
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
        crate::product::show_trigger_mode(&self.form, trigger.mode);
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.choice.is_some() {
            self.dispatch_choice(event);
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
        let targets_viewer = match &event {
            UiEvent::Close { window }
            | UiEvent::Destroyed { window }
            | UiEvent::Command { window, .. }
            | UiEvent::MenuCommand { window, .. }
            | UiEvent::Notify { window, .. }
            | UiEvent::ContextMenu { window, .. }
            | UiEvent::Wheel { window, .. }
            | UiEvent::Key { window, .. } => *window == hwnd,
        };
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

    /// Events while the modal `QUICKCHOICE` dialog is open.
    fn dispatch_choice(&mut self, event: UiEvent) {
        let Some(choice) = self.choice.as_mut() else {
            return;
        };
        let finished = choice.handle_event(event);
        if !finished {
            return;
        }
        let choice = self.choice.take().expect("choice");
        self.form.enable(true);
        self.form.foreground();
        if !choice.accepted {
            return;
        }
        let value = choice.result.clone().unwrap_or_default();
        if value.is_empty() {
            return;
        }
        match self.choice_action.take() {
            Some(ChoiceAction::InfluenceCostType) => {
                self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &value);
                if let Some(model) = self.model.as_mut() {
                    model.influence_cost_type = value;
                }
            }
            None => {}
        }
    }

    /// Open the native `QUICKCHOICE` dialog for one of the Farm/Factory
    /// `QUICKCHOICE` buttons (defaults: 400×300, sorted, both columns).
    #[allow(clippy::too_many_arguments)]
    fn open_list_choice(
        &mut self,
        action: ChoiceAction,
        title0: String,
        title1: String,
        entries: &[String],
        width: i32,
        height: i32,
        sort: bool,
        single: i32,
    ) {
        let params = crate::choice::QuickChoiceParams {
            parent: self.form.hwnd,
            lang: self.lang,
            title0: &title0,
            title1: &title1,
            choices: entries,
            numsel: 1,
            checkboxes: 0,
            width,
            height,
            sort,
            single,
            show_regions: false,
            region_of: None,
            texts: &self.texts,
        };
        match crate::choice::QuickChoice::open(params, &self.resources) {
            Ok(choice) => {
                self.form.enable(false);
                self.choice = Some(choice);
                self.choice_action = Some(action);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the selection dialog: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// CHECKINGREDIENTS 66802–66805: influence cost type `QUICKCHOICE`.
    fn open_influence_cost_type(&mut self) {
        let entries: Vec<String> = INFLUENCE_COST_TYPES
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect();
        let title = translate(self.lang, "Influence Cost Type");
        self.open_list_choice(
            ChoiceAction::InfluenceCostType,
            title,
            String::new(),
            &entries,
            200,
            500,
            false,
            1,
        );
    }

    /// FARM_EDITOR 72026–72030 / FACTORY7_EDITOR 72473–72477: `$BTOBJID`
    /// `QUICKCHOICE("ID", GT("Choose"), $ARRFARMIDS / $ARRFACTORYIDS, …)` over
    /// `res/cache/farm_ids.cache` / `factory_ids.cache`.
    fn pick_object_id_cache(&mut self) {
        let file = match self.kind {
            BuildingKind::Farm => "farm_ids.cache",
            BuildingKind::Factory => "factory_ids.cache",
        };
        let title1 = translate(self.lang, "Choose");
        let Some(value) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "ID",
            &title1,
            file,
            400,
            300,
        ) else {
            return;
        };
        self.form.set_text("$BTOBJID", &value);
        if let Some(model) = self.model.as_mut() {
            model.object_id = value;
        }
    }

    /// FARM_EDITOR 72021–72025: `$BTFREEAREATYPE`
    /// `QUICKCHOICE("Type", GT("Choose"), $ARRFREEAREATYPES, $FARMGUI, 1, 0)`
    /// over `res/cache/freeAreaTypes.cache`.
    fn pick_free_area_type_cache(&mut self) {
        let title1 = translate(self.lang, "Choose");
        let Some(value) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "Type",
            &title1,
            "freeAreaTypes.cache",
            400,
            300,
        ) else {
            return;
        };
        self.form.set_text("$BTFREEAREATYPE", &value);
        if let Some(model) = self.model.as_mut() {
            model.free_area_type = value;
        }
    }

    /// Pick a product from `#_pProducts` (QUICKLOAD mode 1).
    fn pick_product(&mut self) -> Option<String> {
        let title = translate(self.lang, "Choose");
        pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_pProducts",
            400,
            300,
        )
    }

    /// FARM_EDITOR 72008–72013 / FACTORY7_EDITOR 72560–72565: `$BTSOUND`
    /// `QUICKLOAD("", "#_tFarms;#_tFactories", 1, 0, …)`.
    fn pick_sound(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_tFarms;#_tFactories",
            400,
            300,
        ) else {
            return;
        };
        let label = self.text_for(&res);
        self.form.set_text("$BTSOUND", &label);
        self.form.set_text("$ISOUNDGUID", &res);
        if let Some(model) = self.model.as_mut() {
            model.sound_guid = res;
        }
    }

    /// FARM_EDITOR 71908–71926: `$BTBOOSTER` (`_tBuffFactory`, Ctrl clears to
    /// `---`; `Tractor`/`Silo` derived from the `TEXTFORID` name).
    fn pick_booster(&mut self) {
        let ctrl = unsafe { (GetKeyState(VK_CONTROL as i32) as i16) < 0 };
        if ctrl {
            self.form.set_text("$IBOOSTERTYPE", "");
            self.form.set_text("$BTBOOSTER", "---");
            self.form.set_text("$IBOOSTERGUID", "");
            if let Some(model) = self.model.as_mut() {
                model.motorizable_type.clear();
                model.booster_guid.clear();
            }
            return;
        }
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "_tBuffFactory",
            400,
            300,
        ) else {
            return;
        };
        let trans = self.text_for(&res);
        let lower = trans.to_lowercase();
        let kind = if lower.contains("tra") {
            Some("Tractor")
        } else if lower.contains("silo") {
            Some("Silo")
        } else {
            None
        };
        if let Some(kind) = kind {
            self.form.set_text("$IBOOSTERTYPE", kind);
        }
        self.form.set_text("$BTBOOSTER", &trans);
        self.form.set_text("$IBOOSTERGUID", &res);
        self.form.update_tip("$BTBOOSTER", &trans);
        if let Some(model) = self.model.as_mut() {
            if let Some(kind) = kind {
                model.motorizable_type = kind.to_owned();
            }
            model.booster_guid = res;
        }
    }

    /// FARM_EDITOR 71927–71937: `$BTOBJFERTI` (`_tFertiFactory`, Ctrl clears).
    fn pick_obj_fertility(&mut self) {
        let ctrl = unsafe { (GetKeyState(VK_CONTROL as i32) as i16) < 0 };
        if ctrl {
            self.form.set_text("$BTOBJFERTI", "---");
            self.form.set_text("$IOBJFERTIGUID", "");
            if let Some(model) = self.model.as_mut() {
                model.obj_fert_guid.clear();
            }
            return;
        }
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "_tFertiFactory",
            400,
            300,
        ) else {
            return;
        };
        let label = self.text_for(&res);
        self.form.set_text("$BTOBJFERTI", &label);
        self.form.set_text("$IOBJFERTIGUID", &res);
        self.form.update_tip("$BTOBJFERTI", &label);
        if let Some(model) = self.model.as_mut() {
            model.obj_fert_guid = res;
        }
    }

    /// FARM_EDITOR 71938–71944: `$BTMODULE` (`#_tFarmfields`).
    fn pick_module(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_tFarmfields",
            400,
            300,
        ) else {
            return;
        };
        let label = self.text_for(&res);
        self.form.set_text("$BTMODULE", &label);
        self.form.set_text("$IMODULEGUID", &res);
        self.form.update_tip("$BTMODULE", &label);
        if let Some(model) = self.model.as_mut() {
            model.module_guid = res;
        }
    }

    /// FARM_EDITOR 71963–71970 / FACTORY7_EDITOR 72461–72468: `$BTADDTARGETGROUP`
    /// (`QUICKLOAD("", "#_lEffects", -1, 0, …)`) appends `TEXTFORID | GUID`
    /// rows to `$LTARGETLIST`.
    fn add_target_group(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(res) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            "#_lEffects",
            400,
            300,
        ) else {
            return;
        };
        let label = self.text_for(&res);
        self.form
            .listview_add_row("$LTARGETLIST", &[label.clone(), res.clone()]);
        if let Some(model) = self.model.as_mut() {
            model.effect_rows.push([label, res]);
        }
    }

    /// `CHECKINGREDIENTS` 66826–66874: `$BTINGREDIENT1..6` (`#_pProducts`,
    /// default amount `10` when the amount input reads `0`).
    fn pick_ingredient(&mut self, index: usize) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let n = index + 1;
        let amount_var = format!("$IAMOUNT{n}");
        let default_amount =
            modtool_features::editors_objects::autoit_int(&self.form.text(&amount_var)) == 0;
        self.form.set_text(&format!("$IINGREDIENTGUID{n}"), &guid);
        if default_amount {
            self.form.set_text(&amount_var, "10");
        }
        let label = self.text_for(&guid);
        self.form.update_tip(&format!("$BTINGREDIENT{n}"), &label);
        if let Some(model) = self.model.as_mut() {
            model.ingredients[index].guid = guid;
            if default_amount {
                model.ingredients[index].amount = "10".to_owned();
            }
        }
    }

    /// `CHECKINGREDIENTS` 66806–66825: `$BTMAINTENANCE1/2` (`#_pProducts`,
    /// default amounts `25` / `250` when the amount input reads `0`).
    fn pick_maintenance(&mut self, index: usize) {
        let Some(guid) = self.pick_product() else {
            return;
        };
        let guid = guid.trim().to_owned();
        let n = index + 1;
        let amount_var = format!("$IMAINTENANCEAMOUNT{n}");
        let default_amount =
            modtool_features::editors_objects::autoit_int(&self.form.text(&amount_var)) == 0;
        let fallback = if index == 0 { "25" } else { "250" };
        self.form.set_text(&format!("$IMAINTENANCEGUID{n}"), &guid);
        if default_amount {
            self.form.set_text(&amount_var, fallback);
        }
        let label = self.text_for(&guid);
        self.form.update_tip(&format!("$BTMAINTENANCE{n}"), &label);
        if let Some(model) = self.model.as_mut() {
            model.maintenance[index].guid = guid;
            if default_amount {
                model.maintenance[index].amount = fallback.to_owned();
            }
        }
    }

    /// FARM_EDITOR 71977–71992 / FACTORY7_EDITOR 72532–72544: `$BTTIER0`
    /// output product (`#_pProducts`), default amount `1`, default storage `5`,
    /// `FIXMAINFACTORY` check and `$BTTIER0` tooltip.
    fn pick_output_product(&mut self) {
        let Some(res) = self.pick_product() else {
            return;
        };
        let label = self.text_for(&res);
        let default_amount =
            modtool_features::editors_objects::autoit_int(&self.form.text("$IOUTPUTAMOUNT")) == 0;
        let default_storage =
            modtool_features::editors_objects::autoit_int(&self.form.text("$IOUTPUTMAX")) == 0;
        self.form.set_text("$IOUTPUTGUID", &res);
        if default_amount {
            self.form.set_text("$IOUTPUTAMOUNT", "1");
        }
        if default_storage {
            self.form.set_text("$IOUTPUTMAX", "5");
        }
        // FIXMAINFACTORY (49303–49319): when the output product is known to
        // ODICTOUTPUTS the checkbox is ticked only if this factory produces it;
        // unknown outputs stay ticked.
        let main_factory = match self.loaded.as_ref() {
            Some(loaded) => {
                let producers = crate::catalog_query::show_producer(loaded, &res, false);
                if producers.is_empty() {
                    true
                } else {
                    producers
                        .iter()
                        .any(|guid| self.model.as_ref().is_some_and(|model| &model.guid == guid))
                }
            }
            None => true,
        };
        self.form.set_checked("$MAINFACTORYCHECK", main_factory);
        if let Some(model) = self.model.as_mut() {
            model.output.guid = res;
            if default_amount {
                model.output.amount = "1".to_owned();
            }
            if default_storage {
                model.output.storage = "5".to_owned();
            }
            model.output_name = label;
            model.main_factory = main_factory;
        }
    }

    /// FACTORY7_EDITOR 72478–72508: `$BTTIER1_1` / `$BTTIER1_2` input product
    /// (`#_pProducts`, defaults `1` / `5`, `$BTTIER` tooltip). Ctrl-click
    /// (`PC_CHOOSE_DOUBLE`) and `CREATETIERS` remain unported.
    fn pick_input_product(&mut self, var: &str) {
        let ctrl = unsafe { (GetKeyState(VK_CONTROL as i32) as i16) < 0 };
        if ctrl {
            self.not_ported("Production-chain double-slot editor (PC_CHOOSE_DOUBLE)");
            return;
        }
        let index = if var == "$BTTIER1_2" { 1 } else { 0 };
        let Some(res) = self.pick_product() else {
            return;
        };
        let n = index + 1;
        let amount_var = format!("$IINPUTAMOUNT{n}");
        let max_var = format!("$IINPUTMAX{n}");
        let default_amount =
            modtool_features::editors_objects::autoit_int(&self.form.text(&amount_var)) == 0;
        let default_storage =
            modtool_features::editors_objects::autoit_int(&self.form.text(&max_var)) == 0;
        self.form.set_text(&format!("$IINPUTGUID{n}"), &res);
        if default_amount {
            self.form.set_text(&amount_var, "1");
        }
        if default_storage {
            self.form.set_text(&max_var, "5");
        }
        if let Some(model) = self.model.as_mut() {
            model.inputs[index].guid = res;
            if default_amount {
                model.inputs[index].amount = "1".to_owned();
            }
            if default_storage {
                model.inputs[index].storage = "5".to_owned();
            }
        }
        self.show_chain_icons();
    }

    /// Output button and, for factories, the production chain (`CREATETIERS`,
    /// 49040-49199): each button shows the building that makes the input.
    fn show_chain_icons(&mut self) {
        const TIERS: [[&str; 7]; 2] = [
            [
                "$BTTIER1_1",
                "$BTTIER2_1_1",
                "$BTTIER3_1_1_1",
                "$BTTIER3_1_1_2",
                "$BTTIER2_1_2",
                "$BTTIER3_1_2_1",
                "$BTTIER3_1_2_2",
            ],
            [
                "$BTTIER1_2",
                "$BTTIER2_2_1",
                "$BTTIER3_2_1_1",
                "$BTTIER3_2_1_2",
                "$BTTIER2_2_2",
                "$BTTIER3_2_2_1",
                "$BTTIER3_2_2_2",
            ],
        ];
        let Some(model) = self.model.clone() else {
            return;
        };
        self.icons().set_png(
            &self.form,
            "$BTTIER0",
            &model.output.guid,
            "back_factory.bmp",
        );
        if self.kind != BuildingKind::Factory {
            return;
        }
        if self.chain_index.is_none() {
            self.chain_index = self.loaded.as_ref().map(|loaded| {
                modtool_features::editors::FactoryIndex::from_document(&loaded.document)
            });
        }
        let Some(index) = self.chain_index.as_ref() else {
            return;
        };
        let selection = crate::building_export::chain_selection(&model);
        for (input, vars) in model.inputs.iter().zip(TIERS) {
            // Buttons in `vars` order: tier 1, then two groups of tier 2 + 3.
            let mut buildings = [const { String::new() }; 7];
            let tiers =
                modtool_features::editors::create_tiers(index, input.guid.trim(), "", &selection);
            if let Some(first) = tiers.recipe.branches.first() {
                buildings[0].clone_from(&first.building);
                for (group, second) in first.tier2.iter().take(2).enumerate() {
                    let start = 1 + group * 3;
                    buildings[start].clone_from(&second.building);
                    for (offset, third) in second.tier3.iter().take(2).enumerate() {
                        buildings[start + 1 + offset].clone_from(third);
                    }
                }
            }
            for (position, (var, building)) in vars.iter().zip(&buildings).enumerate() {
                let backdrop = match (position, building.is_empty()) {
                    (0, true) => "back_factory.bmp",
                    (0, false) => "back_uncommon.bmp",
                    (1 | 4, false) => "back_factory.bmp",
                    _ => "back_factory_d.bmp",
                };
                self.icons().set_png(&self.form, var, building, backdrop);
                if building.is_empty() {
                    self.form.update_tip(var, "");
                }
            }
        }
    }

    /// `$BTMODEL` (`GETMODEL`, 72014–72020 / 72566–72572): pick a model GUID
    /// and update `$BTMODEL`, `$IMODELGUID`, their tooltip and the model.
    fn pick_model_dialog(&mut self) {
        let initial = self
            .model
            .as_ref()
            .map(|model| model.model_guid.clone())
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
        let path = crate::app::model_path_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            &res,
        );
        if path.is_none() {
            self.notice_status(
                "This object has no model file, so the previous model stays in the export.",
            );
        }
        if let Some(model) = self.model.as_mut() {
            // SAVEFARM/SAVEFACTORY7 write the picked model's file.
            if let Some(path) = path {
                model.model_filename = path;
            }
            model.model_guid = res;
        }
    }

    /// `$BTMODELVIEW` (`MODELVIEWER($IMODELGUID, 1)`, 72000–72001 /
    /// 72552–72553): toggle the in-process model viewer.
    fn toggle_model_viewer(&mut self) {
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
        let guid = {
            let form_guid = self.form.text("$IMODELGUID");
            if form_guid.trim().is_empty() {
                self.model
                    .as_ref()
                    .map(|model| model.model_guid.clone())
                    .unwrap_or_default()
            } else {
                form_guid
            }
        };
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
            let Some(model) = self.model.as_ref() else {
                return;
            };
            apply_trigger_target_pick(&model.trigger, kind, &guid, &self.texts)
        };
        self.sync_trigger_values(&next);
        if let Some(model) = self.model.as_mut() {
            model.trigger = next;
        }
    }

    /// `UPDATEPARTICIPANT` (48264–48304) quick path (`$CPARTICIPANTSQUICK`):
    /// population trigger mode + both population targets set to the resident
    /// GUID, maintenance 2, build-menu row, region group.
    fn update_participant_quick(&mut self, select: usize) {
        let Some(name) = PARTICIPANT_ARCHETYPES.get(select).copied() else {
            return;
        };
        let mut names = modtool_features::triggers::TriggerNames::new();
        if let Some(participant) = modtool_features::triggers::participant_for_key(name) {
            for guid in [participant.quick_build_menu, participant.quick_product] {
                names.insert(guid, self.texts.text_for_id(&guid.to_string()));
            }
        }
        let update = modtool_features::triggers::participant_quick_update(name, &names);
        let trigger = {
            let Some(model) = self.model.as_mut() else {
                return;
            };
            model.trigger.mode = crate::product::TriggerMode::Population;
            if let Some(participant) = update.participant {
                let residents = participant.residents.to_string();
                let label = self.texts.text_for_id(&residents);
                let target = crate::product::TriggerTarget {
                    label,
                    amount: "1".to_owned(),
                    guid: residents,
                };
                model.trigger.unhide_population = target.clone();
                model.trigger.unlock_population = target;
            }
            if let Some(guid) = update.maintenance_guid {
                let raw = guid.to_string();
                model.maintenance[1].guid = raw.clone();
                let tip = self.texts.text_for_id(&raw);
                self.form.set_text("$IMAINTENANCEGUID2", &raw);
                self.form.set_text("$BTMAINTENANCE2", &tip);
                self.form.update_tip("$BTMAINTENANCE2", &tip);
            }
            let mut columns = update.build_menu.columns();
            columns[1] = translate(self.lang, "before");
            model.build_menu_rows = vec![columns.clone()];
            model.regions = [false; 4];
            if let Some(region) = update.region {
                match region {
                    modtool_features::triggers::ParticipantRegion::Moderate => {
                        model.regions[0] = true
                    }
                    modtool_features::triggers::ParticipantRegion::Colony01 => {
                        model.regions[1] = true
                    }
                    modtool_features::triggers::ParticipantRegion::Arctic => {
                        model.regions[2] = true
                    }
                    modtool_features::triggers::ParticipantRegion::Africa => {
                        model.regions[3] = true
                    }
                }
            }
            for (index, var) in ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"]
                .iter()
                .enumerate()
            {
                self.form.set_checked(var, model.regions[index]);
            }
            model.trigger.clone()
        };
        self.sync_trigger_values(&trigger);
        self.sync_menu_rows(0);
        self.show_menu_row(0);
    }

    /// `$BTSHOWMYITEMS` (`SHOWRELATEDITEMS`, 43780–43793): related items via
    /// `catalog_query::find_related_items` → native picker → `LOADOBJECT`.
    fn show_related_items(&mut self) {
        let Some(guid) = self.model.as_ref().map(|model| model.guid.clone()) else {
            return;
        };
        let guids = {
            let Some(loaded) = self.loaded.as_ref() else {
                message_box(
                    self.form.hwnd,
                    "Load an assets.xml first (the related-items query needs the catalog).",
                    APP_TITLE,
                    0x30,
                );
                return;
            };
            crate::catalog_query::find_related_items(loaded, &[guid]).merged_guids()
        };
        let title1 = translate(self.lang, "Choose");
        let Some(chosen) = crate::app::pick_guids(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title1,
            &guids,
            400,
            300,
            true,
        ) else {
            return;
        };
        self.load_search_result_guid(&chosen);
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
            if self.extras.is_visible() {
                self.extras.enable(true);
            }
            self.form.foreground();
            match action {
                Some(PromptAction::CloneObject) if accepted => self.finish_clone(value),
                Some(PromptAction::FallbackPosition) if accepted => {
                    self.set_fallback_position(&value)
                }
                _ => {}
            }
        }
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Destroyed { window } if window == self.form.hwnd as isize => self.quit = true,
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::Command { window, id, code } if window == self.extras.hwnd as isize => {
                self.handle_extras_command(id, code);
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                if self.form.var_by_control_id(id) == Some("$LBUILDMENULIST") {
                    match code as i32 {
                        // NM_CLICK: show the row's menu; NM_DBLCLK: edit the
                        // fallback position (71857-71868).
                        -2 => {
                            if let Some(row) = self.form.listview_selected("$LBUILDMENULIST") {
                                self.show_menu_row(row);
                            }
                        }
                        -3 => self.open_fallback_prompt(),
                        _ => {}
                    }
                }
            }
            UiEvent::Notify { window, id, .. } if window == self.extras.hwnd as isize => {
                // TCN_SELCHANGE / TCN_SELCHANGING on the Extras tab control.
                if self.extras.kind_by_control_id(id) == Some(Kind::Tab) {
                    self.extras.sync_tab_from_control(id);
                }
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                self.handle_context_menu(target);
            }
            UiEvent::Close { window } if window == self.extras.hwnd as isize => {
                // $FACTORYEXGUI has no close button of its own (WS_POPUP); a
                // WM_CLOSE hides it like $BTCLOSEEX.
                self.extras.hide();
                self.form.foreground();
            }
            UiEvent::Key { vk, ctrl, .. } => self.handle_key(vk, ctrl),
            _ => {}
        }
    }

    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        // CHECKKEYBOARD 52123-52187.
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
            0x76 /* F7 */ => self.toggle_model_viewer(),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn handle_context_menu(&mut self, target: isize) {
        if target == 0 {
            return;
        }
        let Some(hwnd) = self.form.var_by_hwnd(target as HWND) else {
            return;
        };
        let command = if hwnd == "$BTFINDERCUR" {
            self.form.show_menu_at("$BTFINDERCUR", true)
        } else if hwnd == "$DEFTOOLS" {
            self.form.show_menu_at("$DEFTOOLS", true)
        } else if hwnd == "$LBUILDMENULIST"
            || hwnd.starts_with("$MENUARR[")
            || hwnd == "$BTBUILDMENU"
        {
            self.form.show_menu_var("$MBUILDMENUCONTEXT", true)
        } else {
            None
        };
        if let Some(command) = command {
            self.handle_menu_command(command);
        }
    }

    /// Tools menu `$M_DEFICONLIB`: native `GENICONLIB` (52234-52237).
    fn open_icon_library_dialog(&mut self) {
        let Some(app_dir) = self.resources.modtool_dir.clone() else {
            message_box(
                self.form.hwnd,
                "ModTool directory was not found (GENICONLIB needs EditorFiles and modgraphics).",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let compatibility = modtool_features::modmanager::CompatibilityList::default();
        let library =
            modtool_features::icons::IconLibrary::load_modtool_caches(&app_dir, &compatibility);
        if let Some(report) = crate::icon_ui::select_and_generate_icon_library(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &library,
        ) {
            let message = format!(
                "Icon library written: {} icons copied ({} DDS converted); skipped: {} without text, {} without template, {} unclassified, {} missing source; {} failed.",
                report.copied.len(),
                report
                    .copied
                    .iter()
                    .filter(|icon| icon.converted_dds)
                    .count(),
                report.skipped_no_text.len(),
                report.skipped_no_template.len(),
                report.skipped_unclassified.len(),
                report.skipped_missing_source.len(),
                report.failed.len(),
            );
            message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
        }
    }

    /// Tools menu `$M_DEFGLOBAL`: native `CREATEGLOBALGUI` (F43, 65044–65471).
    fn open_global_settings_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let game_dir = modtool_features::settings::Settings::load(&app_dir)
            .map(|load| load.settings.game_path)
            .unwrap_or_default();
        let options = crate::settings_ui::GlobalSettingsOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
            &game_dir,
        );
        if let Err(error) = crate::settings_ui::open_global_settings(options) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the start options: {error}"),
                APP_TITLE,
                0x30,
            );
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

    /// Writable sandbox root for the tool dialogs (`@ScriptDir` equivalent;
    /// never the read-only shipped `ModTool_5.5/ModTool` tree).
    fn tool_sandbox_root(&self) -> std::path::PathBuf {
        crate::settings_ui::settings_app_root(&self.resources)
    }

    /// Tools menu `$M_DEFSPLITTER`: native `CREATESPLITASSETSGUI` (F50,
    /// 68571–68690). The dialog gets a writable sandbox `app_dir`
    /// (`<settings-app-root>/split-app`) seeded with the shipped
    /// `bin/assetsplit.txt`, `bin/assetsplit.Backup` and
    /// `bin/used_templates.txt`, so "Edit…" and "Standard" work without
    /// touching the read-only original `bin/`. `source_xml/` inputs are read
    /// from the sandbox when prepared, else read-only from the shipped
    /// `source_xml/` or the live retail extraction (see
    /// `splitter_readonly_source`).
    fn open_splitter_dialog(&mut self) {
        let sandbox = self.tool_sandbox_root().join("split-app");
        let bin = sandbox.join("bin");
        if let Some(shipped) = &self.resources.modtool_dir {
            let source_bin = shipped.join("bin");
            for name in ["assetsplit.txt", "assetsplit.Backup", "used_templates.txt"] {
                let target = bin.join(name);
                let source = source_bin.join(name);
                if !target.exists() && source.is_file() {
                    if std::fs::create_dir_all(&bin).is_ok() {
                        let _ = std::fs::copy(&source, &target);
                    }
                }
            }
        }
        let mut options = crate::split_ui::SplitOptions::new().with_app_dir(&sandbox);
        if !sandbox.join("source_xml").join("assets.xml").is_file() {
            if let Some(source) = splitter_readonly_source(&self.resources, self.lang) {
                options = options.with_source(source);
            }
        }
        let _ =
            crate::split_ui::open_split_assets(self.form.hwnd, self.lang, &self.resources, options);
    }

    /// Tools menu `$M_DEFEMERGENCY`: native `CREATEEMERGENCYGUI` (F41,
    /// 64325–64453). Reads `res/` (`zzzTrigger` template), `EditorFiles/` and
    /// `html/` read-only from the resources; the generated
    /// `<sorter>zzzTrigger` mod is written to the game `mods` folder
    /// ([`crate::paths::game_mods_dir`]), as in the original.
    fn open_emergency_dialog(&mut self) {
        let mods_dir = crate::paths::game_mods_dir(&self.resources);
        let mut options = crate::emergency_ui::EmergencyOptions::new().with_mods_dir(&mods_dir);
        if let Some(res_dir) = &self.resources.res_dir {
            options = options.with_res_dir(res_dir);
        }
        if let Some(editor_files) = &self.resources.editor_files {
            options = options.with_editor_files_dir(editor_files);
        }
        let _ = crate::emergency_ui::open_emergency(
            self.form.hwnd,
            self.lang,
            &self.resources,
            options,
        );
    }

    /// Tools menu `$M_DEFMODMAN` / `$M_DEFCOMPOSE`: native `CREATEMODMANGUI`
    /// (F42, 64454–64892) and `CREATEJOINGUI` (F40, 63742–64170). The dialogs
    /// jump to each other (`$BTJUMPCOMPOSER` / `$BTJUMPMODMAN`), so they are
    /// looped here until one closes. `ModManager` paths live in the writable
    /// sandbox `<settings-app-root>/mod-tools` (game dir `anno/`), never in
    /// the shipped `ModTool_5.5/ModTool/new_mods` or the game `mods` folder
    /// (deviation: read-only original tree).
    fn open_mod_tools_dialog(&mut self, start_manager: bool) {
        seed_sandbox_bonus_mods(&self.resources);
        let manager = mod_tools_manager(&self.resources, self.lang);
        let mut manager_page = start_manager;
        loop {
            if manager_page {
                let options = crate::modman_ui::ModManOptions::new(manager.clone());
                match crate::modman_ui::mod_manager(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    options,
                ) {
                    Some(crate::modman_ui::ModManExit::Composer) => manager_page = false,
                    _ => break,
                }
            } else {
                let options = crate::modman_ui::ComposerOptions::new(manager.clone());
                match crate::modman_ui::mod_composer(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    options,
                ) {
                    Some(crate::modman_ui::ComposerExit::ModManager) => manager_page = true,
                    _ => break,
                }
            }
        }
    }

    /// Tools menu `$M_DEFGUIDMGR`: native `CREATEGUIDMGR` (F47, 67854–67975).
    fn open_guid_manager_dialog(&mut self) {
        let options = guid_manager_options(self.form.hwnd, self.lang, &self.resources);
        crate::guid_ui::create_guid_manager(options, &self.resources);
    }

    /// Tools menu `$M_DEFFERTILITY`: native `CREATEFERTILITYGUI` (F29,
    /// 58707–58795).
    fn open_fertility_dialog(&mut self) {
        let options = fertility_options(self.form.hwnd, self.lang, &self.resources);
        if let Err(error) = crate::fertility_ui::create_fertility_gui(options, &self.resources) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the Fertility Editor: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Tools menu `$M_IGNOREMODS` / `$BTSHOWIGNORE`: native `CREATEIGNOREGUI`
    /// (F27, 58370–58471; 67592–67593). On OK the caller refreshes the build
    /// menu (`UPDATEMENUPREVIEW`, 58463).
    fn open_ignore_mods_dialog(&mut self) {
        let options = crate::ignore_ui::IgnoreModsOptions::sandbox(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        if crate::ignore_ui::create_ignore_gui(options, &self.resources) {
            self.refresh_after_build_menu_change();
        }
    }

    fn build_menu_writable_context(&self) -> crate::buildmenu_ui::BuildMenuContext {
        // Writable work root `target/tmp/buildmenu-ui` from `from_resources`;
        // reads use the shipped EditorFiles read-only.
        crate::buildmenu_ui::BuildMenuContext::from_resources(&self.resources, self.lang)
    }

    fn build_menu_current_guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn build_menu_current_name(&self) -> String {
        self.form.text("$INAME").trim().to_owned()
    }

    /// `$IBUILDMENUGUID`, `$MENUARR[$LASTBUTTONPRESSED]` (`$HLASTBUTTON`) and
    /// `_ISCHECKED($CMENUPOSITION)` (`0` before, `1` after, `2` replace).
    fn build_menu_host_state(&self) -> (String, String, modtool_features::buildmenu::InsertMode) {
        let host_menu = self.form.text("$IBUILDMENUGUID").trim().to_owned();
        let host_item = self.form.text("$HLASTBUTTON").trim().to_owned();
        let insert_mode = modtool_features::buildmenu::InsertMode::from_flag(i64::from(
            self.form.check_state("$CMENUPOSITION"),
        ));
        (host_menu, host_item, insert_mode)
    }

    fn refresh_after_build_menu_change(&mut self) {
        self.reload_menu_panel();
    }

    fn after_new_menu(&mut self, outcome: crate::buildmenu_ui::NewMenuOutcome) {
        // The blocking wrapper does not expose `$HASCHANGED`; refresh unless
        // the dialog refused to load the object (`NoGuid`).
        if outcome.needs_refresh(true) {
            self.refresh_after_build_menu_change();
        }
    }

    fn after_new_prod_chain(&mut self, outcome: crate::buildmenu_ui::NewProdChainOutcome) {
        if outcome.needs_refresh(true) {
            self.refresh_after_build_menu_change();
        }
    }

    /// Tools menu `$M_DEFBUILDMENU`: native `CREATEBUILDMENUGUI` (F63,
    /// 78249–78546; 52250–52251).
    fn open_build_menu_pager(&mut self) {
        let options = crate::buildmenu_ui::BuildMenuPagerOptions {
            parent: Some(self.form.hwnd),
            current_guid: self.build_menu_current_guid(),
            ..Default::default()
        };
        let _ = crate::buildmenu_ui::create_build_menu_gui(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
    }

    /// Tools menu `$M_BM_ADDSUBMENU`: `CREATENEWMENU(parent, hostMenu,
    /// hostItem, currentGuid, 0)` (71769–71770).
    fn open_build_menu_add_submenu(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewMenuOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: (!current_guid.is_empty()).then(|| current_guid.clone()),
            exclusive: false,
            new: false,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_menu(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
        self.after_new_menu(outcome);
    }

    /// Tools menu `$M_BM_ADDPRODCHAIN`: `CREATENEWPRODCHAIN(parent, hostMenu,
    /// hostItem, currentGuid, 0)` (71771–71772).
    fn open_build_menu_add_prod_chain(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewProdChainOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: (!current_guid.is_empty()).then(|| current_guid.clone()),
            exclusive: false,
            new: false,
            current_guid,
            current_name: self.build_menu_current_name(),
            rchain: self.form.text("$LBFRESHPRODCHAIN").trim().to_owned(),
            app_mode_factory: self.kind == BuildingKind::Factory,
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_prod_chain(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
        self.after_new_prod_chain(outcome);
    }

    /// Tools menu `$M_BM_EDITMENU`: "Clone this menu object..." (71773–71780)
    /// → `CREATENEWPRODCHAIN(parent, host, sel, sel, 0)` for a `ProductionChain`
    /// or `CREATENEWMENU(parent, host, sel, sel, 0)` for a
    /// `ConstructionCategory` selected in the build-menu preview.
    fn open_build_menu_edit_menu(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        if host_item.is_empty() {
            message_box(
                self.form.hwnd,
                "Select a custom menu or production-chain entry first.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let context = self.build_menu_writable_context();
        let template = context
            .assets
            .template(&host_item)
            .ok()
            .flatten()
            .unwrap_or_default();
        let current_guid = self.build_menu_current_guid();
        let current_name = self.build_menu_current_name();
        match template.as_str() {
            "ProductionChain" => {
                let options = crate::buildmenu_ui::NewProdChainOptions {
                    parent: Some(self.form.hwnd),
                    host_menu,
                    host_item: host_item.clone(),
                    force_guid: Some(host_item.clone()),
                    exclusive: false,
                    new: false,
                    current_guid,
                    current_name,
                    rchain: self.form.text("$LBFRESHPRODCHAIN").trim().to_owned(),
                    app_mode_factory: self.kind == BuildingKind::Factory,
                    insert_mode,
                    ..Default::default()
                };
                let outcome = crate::buildmenu_ui::create_new_prod_chain(
                    &self.resources,
                    self.lang,
                    context,
                    options,
                );
                self.after_new_prod_chain(outcome);
            }
            "ConstructionCategory" => {
                let options = crate::buildmenu_ui::NewMenuOptions {
                    parent: Some(self.form.hwnd),
                    host_menu,
                    host_item: host_item.clone(),
                    force_guid: Some(host_item.clone()),
                    exclusive: false,
                    new: false,
                    current_guid,
                    current_name,
                    insert_mode,
                    ..Default::default()
                };
                let outcome = crate::buildmenu_ui::create_new_menu(
                    &self.resources,
                    self.lang,
                    context,
                    options,
                );
                self.after_new_menu(outcome);
            }
            _ => {}
        }
    }

    /// Tools menu `$M_BM_SUBMENUS`: `CREATENEWMENU(..., NEW = 0)` when custom
    /// menus exist, else `NEW = 1` (71781–71786; `NEWMENU_GETMODS(..., 1)`).
    fn open_build_menu_custom_submenus(&mut self) {
        let context = self.build_menu_writable_context();
        let has_custom = modtool_features::buildmenu::new_menu_get_mods(
            &context.layout,
            &context.names,
            None,
            true,
        )
        .map(|list| list.count() > 0)
        .unwrap_or(false);
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewMenuOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: None,
            exclusive: false,
            new: !has_custom,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome =
            crate::buildmenu_ui::create_new_menu(&self.resources, self.lang, context, options);
        self.after_new_menu(outcome);
    }

    /// Tools menu `$M_BM_PRODCHAINS`: `CREATENEWPRODCHAIN(..., NEW = 0)` when
    /// custom chains exist, else `NEW = 1` (71787–71792).
    fn open_build_menu_custom_prod_chains(&mut self) {
        let context = self.build_menu_writable_context();
        let has_custom = modtool_features::buildmenu::new_prodchains_get_mods(
            &context.layout,
            &context.names,
            None,
            true,
        )
        .map(|list| list.count() > 0)
        .unwrap_or(false);
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewProdChainOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: None,
            exclusive: false,
            new: !has_custom,
            current_guid,
            current_name: self.build_menu_current_name(),
            rchain: self.form.text("$LBFRESHPRODCHAIN").trim().to_owned(),
            app_mode_factory: self.kind == BuildingKind::Factory,
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_prod_chain(
            &self.resources,
            self.lang,
            context,
            options,
        );
        self.after_new_prod_chain(outcome);
    }

    /// Tools menu `$M_BM_DELCUSTOMMENU`: `DELCUSTOMMENU($ID)` (52340–52362,
    /// 71767–71768) removes the selected entry from the custom host menus.
    fn open_build_menu_delete_custom(&mut self) {
        let (host_menu, host_item, _) = self.build_menu_host_state();
        if host_item.is_empty() {
            message_box(
                self.form.hwnd,
                "Select a custom menu entry first.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let context = self.build_menu_writable_context();
        match modtool_features::buildmenu::delete_custom_menu(
            &context.layout,
            &host_menu,
            &host_item,
        ) {
            Ok(report) => {
                if report.chains_updated || report.menus_updated {
                    self.refresh_after_build_menu_change();
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not remove the custom menu entry: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    fn open_xml_search_dialog(&mut self) {
        let dir = self.tool_sandbox_root().join("filterxml");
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

    /// `LOADOBJECT($RES)` for a chosen GUID (72105–72174): hand off to the
    /// owning main editor when the template belongs elsewhere, otherwise clear
    /// this editor's quick files and load the record.
    fn load_search_result_guid(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() {
            return;
        }
        let current = match self.kind {
            BuildingKind::Farm => EditorKind::Farm,
            BuildingKind::Factory => EditorKind::Factory,
        };
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            guid,
            current,
        ) {
            let workspace = self.quick_workspace();
            if let Some(quick_kind) = crate::app::quick_kind_for_editor(kind) {
                let _ = crate::app::clear_quick_kind(&workspace, quick_kind);
            }
            crate::app::request_load_guid(guid);
            self.request_editor(kind);
            return;
        }
        let workspace = self.quick_workspace();
        if let Some(quick_kind) = crate::app::quick_kind_for_editor(current) {
            let _ = crate::app::clear_quick_kind(&workspace, quick_kind);
        }
        let index = self.loaded.as_ref().and_then(|loaded| {
            loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == guid)
        });
        match index {
            Some(index) => self.load_record(index),
            None => {
                message_box(
                    self.form.hwnd,
                    &format!("Asset {guid} is not in the loaded catalog."),
                    APP_TITLE,
                    0x40,
                );
            }
        }
    }

    /// Catalog entries for `GLOBALFINDER` seeded from the loaded catalog
    /// (guid, translated/asset name, effective template); falls back to the
    /// `EditorFiles` `xml.list` catalog when no catalog is loaded.
    fn finder_catalog(&self) -> FinderCatalog {
        let mut entries: Vec<FinderEntry> = Vec::new();
        if let Some(loaded) = &self.loaded {
            for asset in &loaded.catalog.assets {
                let guid = asset.guid.trim();
                if guid.is_empty() {
                    continue;
                }
                let translated = self.texts.text_for_id(guid);
                let text = if translated != guid {
                    translated
                } else if !asset.name.trim().is_empty() {
                    asset.name.trim().to_owned()
                } else {
                    guid.to_owned()
                };
                let template = if !asset.effective_template.trim().is_empty() {
                    Some(asset.effective_template.trim().to_owned())
                } else if !asset.template.trim().is_empty() {
                    Some(asset.template.trim().to_owned())
                } else {
                    None
                };
                entries.push(FinderEntry {
                    guid: guid.to_owned(),
                    text,
                    template,
                });
            }
        }
        if entries.is_empty() {
            return FinderCatalog::from_resources(&self.resources, self.lang, true);
        }
        FinderCatalog::from_entries(entries, true)
    }

    /// `$BTFINDER` / `$BTFINDERCUR` → native `GLOBALFINDER` (F55,
    /// `finder_ui::global_finder`). A chosen GUID is loaded through
    /// `load_search_result_guid`; cancel is a no-op. (Deviation from the 5.5
    /// source, where `$BTFINDER` launched the external XML editor and
    /// `$BTFINDERCUR` toggled the history list; history stays on its context
    /// menu and the Tools menu.)
    #[allow(dead_code)] // Source 5.5 never calls GLOBALFINDER; kept as an internal helper.
    fn open_global_finder(&mut self) {
        let catalog = self.finder_catalog();
        let text = translate(self.lang, "Global finder");
        let mut options = FinderOptions::new(&text, "");
        if let Some(guid) = crate::finder_ui::global_finder(
            self.form.hwnd,
            self.lang,
            &self.resources,
            catalog,
            &mut options,
        ) {
            self.load_search_result_guid(&guid);
        }
    }

    /// Current `$CURRENTICON`: the last icon chosen in this session, else the
    /// loaded object's `<Standard><IconFilename>` under the shipped
    /// `modgraphics` folder (`@ScriptDir & "\modgraphics\" & IconFilename`).
    fn current_icon_path(&self) -> Option<String> {
        if let Some(icon) = &self.current_icon {
            return Some(icon.clone());
        }
        let model = self.model.as_ref()?;
        let icon = model.icon_filename.trim();
        if icon.is_empty() {
            return None;
        }
        let root = crate::icon_ui::resolve_modgraphics_dir(&self.resources)?;
        Some(
            root.join(icon.replace('/', "\\"))
                .to_string_lossy()
                .into_owned(),
        )
    }

    /// `$BTICON`: `GETITEMIMAGE` + `UPDATEICON` (43645–43665, 43721–43740,
    /// 71755–71756 / 71975–71976 / 72471–72472 / 73442–73443 / 73739–73740 /
    /// 74242–74243). Converted icons go to the writable
    /// `<settings-app-root>/modgraphics` sandbox (deviation: the shipped
    /// `ModTool_5.5/ModTool/modgraphics` is never written).
    fn open_icon_chooser_dialog(&mut self) {
        let chosen = {
            let modgraphics = self.tool_sandbox_root().join("modgraphics");
            let current = self.current_icon_path();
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
        let model = self.model.as_ref()?;
        Some((model.guid.clone(), model.trigger.clone()))
    }

    /// Apply a `FINDTRIGGERS` / `IMPORTTRIGGERS` state to the trigger panel
    /// (`HANDLETRIGGERRADIO`, 57322–57390).
    fn apply_output_trigger_state(&mut self, output: crate::trigger_output::TriggerState) {
        let bind = self
            .model
            .as_ref()
            .map(|model| model.trigger.bind)
            .unwrap_or(false);
        let mut converted = trigger_state_from_output(&output, &self.texts);
        converted.bind = bind;
        if let Some(model) = self.model.as_mut() {
            model.trigger = converted.clone();
        }
        self.sync_trigger_values(&converted);
        let snapshot = crate::trigger_output::trigger_ui_snapshot(&output, &self.texts);
        for update in &snapshot.layout.updates {
            let var = crate::trigger_output::trigger_control_var(update.control);
            if let Some(enabled) = update.enabled {
                self.form.set_enabled_var(var, enabled);
            }
            if let Some(visible) = update.visible {
                self.form.set_visible_var(var, visible);
            }
        }
    }

    /// `$BTTRIGGERBIND` (52212–52218): toggle `$G_BIND_TRIGGERS` and its image.
    fn toggle_trigger_bind(&mut self) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        model.trigger.bind = !model.trigger.bind;
        let bind = model.trigger.bind;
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

    fn trigger_source(&self) -> crate::trigger_output::EditorTriggerSource {
        match self.kind {
            BuildingKind::Farm => crate::trigger_output::EditorTriggerSource::Farm,
            BuildingKind::Factory => crate::trigger_output::EditorTriggerSource::Factory,
        }
    }

    fn trigger_pool_scope(&self) -> crate::trigger_output::AssetPoolScope {
        crate::trigger_output::AssetPoolScope::Default
    }

    /// `$BTFINDTRIGGER`: `FINDTRIGGERS($IGUID, 1)` (52207–52208, 63313–63482).
    fn find_triggers(&mut self) {
        let Some((guid, ui_state)) = self.trigger_current() else {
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
        let Some(target) = self
            .trigger_source()
            .find_target_guid(guid.trim().parse::<modtool_mods::Guid>().ok())
        else {
            message_box(
                self.form.hwnd,
                "The current object has no valid GUID.",
                APP_TITLE,
                0x40,
            );
            return;
        };
        let initial = trigger_output_state_from_ui(&ui_state);
        let store = crate::trigger_output::TriggerCacheStore::new(&root)
            .with_base_guid(modtool_features::export::BASE_GUID_LOWEST);
        let scope = self.trigger_pool_scope();
        let (pools, mut warnings) = trigger_asset_pools(&self.resources, scope);
        let report = match crate::trigger_ui::resolve_triggers_with_picker(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &store,
            &pools,
            target,
            &initial,
            &self.texts,
        ) {
            Ok(report) => report,
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
                return;
            }
        };
        warnings.extend(report.warnings.iter().cloned());
        show_trigger_warnings(self.form.hwnd, &warnings);
        match report.state {
            Some(state) => self.apply_output_trigger_state(state),
            None => {
                message_box(
                    self.form.hwnd,
                    "No trigger definitions were found in EditorFiles/Trigger.",
                    APP_TITLE,
                    0x40,
                );
            }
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

    /// `$M_HIST_DEL` / `$M_HIST_SHOW` (58571–58606) and `$BTFINDERCUR`
    /// (58590–58595): native history panel (`open_history`, F28) over this
    /// editor's persistent `$G_HISTORY` stack (every loaded GUID is recorded
    /// via `History::add`; delete/clear/load mutations are kept from
    /// `HistoryResult::history`). Deviation: `open_history` is modal (Close
    /// hides it), whereas the AutoIt panel toggles as a non-modal side window.
    fn open_history_dialog(&mut self) {
        let guid = self
            .model
            .as_ref()
            .map(|model| model.guid.clone())
            .unwrap_or_default();
        if !guid.trim().is_empty() {
            let _ = self.history.add(guid.trim());
        }
        let lookup = history_lookup_for(self.loaded.as_ref(), &self.texts, &guid);
        let workspace = self.tool_sandbox_root().join("history").join("Workspace");
        let options = crate::history_ui::HistoryOptions::new()
            .with_workspace_dir(workspace)
            .with_current_guid(guid.clone())
            .with_history(self.history.clone())
            .with_lookup(Box::new(lookup));
        if let Some(result) =
            crate::history_ui::open_history(self.form.hwnd, self.lang, &self.resources, options)
        {
            self.history = result.history.clone();
            let load_guid = result.load_guid.trim().to_owned();
            if !load_guid.is_empty() && load_guid != guid {
                self.load_search_result_guid(&load_guid);
            }
        }
    }

    /// Writable sandbox `ExportLayout` for `CLONEFARMFIELD`: the shipped
    /// `EditorFiles` is read-only; `_tFarmfieldsAll/xml.List` and the
    /// `_tAll/<id> *.xml` wrappers are materialised under
    /// `<settings_app_root>/clone-farm-field/EditorFiles` from the shipped
    /// list and the loaded catalog DOM, and the new mod folder is written to
    /// the writable `<settings_app_root>/mod-tools/new_mods` sandbox (shared
    /// with the MOD manager/composer).
    fn clone_farm_field_layout(&self) -> Option<modtool_features::export::ExportLayout> {
        let shipped = self.resources.editor_files.clone()?;
        let root = self.tool_sandbox_root().join("clone-farm-field");
        let editor_files = root.join("EditorFiles");
        let _ = copy_sandbox_tree(
            &shipped.join("_tFarmfieldsAll"),
            &editor_files.join("_tFarmfieldsAll"),
        );
        let t_all = editor_files.join("_tAll");
        if let Some(loaded) = self.loaded.as_ref() {
            let entries =
                crate::clonefarmfield_ui::load_farm_field_entries(&shipped, &self.texts, None);
            for entry in entries {
                let prefix = format!("{} ", entry.id);
                let exists = fs::read_dir(&t_all)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|item| item.file_name().to_string_lossy().starts_with(&prefix));
                if exists {
                    continue;
                }
                let Some(node) = loaded.index.first_node_for_guid(&entry.id) else {
                    continue;
                };
                let Ok(asset_xml) =
                    modtool_anno::splitter::serialize_asset_xml(&loaded.document, node)
                else {
                    continue;
                };
                let safe_name = if entry.name.trim().is_empty() {
                    entry.id.clone()
                } else {
                    sanitize_file_name(entry.name.trim())
                };
                let wrapper = format!(
                    "<ModOps>\n<ModOp GUID=\"{}\" Type=\"replace\" Path=\"/\">\n{}\n</ModOp>\n</ModOps>\n",
                    entry.id, asset_xml
                );
                let _ = fs::create_dir_all(&t_all);
                let _ = fs::write(
                    t_all.join(format!("{} [{}].xml", entry.id, safe_name)),
                    wrapper,
                );
            }
        }
        Some(
            modtool_features::export::ExportLayout::new(&root)
                .with_new_mods_dir(crate::paths::new_mods_dir(&self.resources)),
        )
    }

    /// `$BTCLONEFARMFIELD` (71902–71903 → `CLONEFARMFIELD`, 57950–58022):
    /// native F25 Clone Farm Field dialog (Farm editor only; the Factory
    /// editor shows an honest notice).
    fn open_clone_farm_field_dialog(&mut self) {
        if self.kind != BuildingKind::Farm {
            message_box(
                self.form.hwnd,
                "Farm field cloning (CLONEFARMFIELD) is only available in the Farm editor.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let Some(layout) = self.clone_farm_field_layout() else {
            message_box(
                self.form.hwnd,
                "EditorFiles directory was not found.",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let mut options = crate::clonefarmfield_ui::CloneFarmFieldOptions::new(layout);
        options.regions = self
            .model
            .as_ref()
            .map(|model| modtool_features::editors::RegionSet {
                moderate: model.regions[0],
                colony01: model.regions[1],
                arctic: model.regions[2],
                africa: model.regions[3],
            })
            .unwrap_or_default();
        options.used_guids = self
            .loaded
            .as_ref()
            .map(|loaded| {
                loaded
                    .catalog
                    .assets
                    .iter()
                    .map(|asset| asset.guid.clone())
                    .collect()
            })
            .unwrap_or_default();
        let result = crate::clonefarmfield_ui::open_clone_farm_field(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        );
        if let Some(result) = result {
            // 58013–58014: GUICtrlSetData($BTMODULE, TEXTFORID($NEWID)) /
            // GUICtrlSetData($IMODULEGUID, $NEWID).
            let label = self.text_for(&result.new_guid);
            self.form.set_text("$IMODULEGUID", &result.new_guid);
            self.form.set_text("$BTMODULE", &label);
            if let Some(model) = self.model.as_mut() {
                model.module_guid = result.new_guid.clone();
            }
            let mut message = format!(
                "Farm field cloned: {} ({})\nMod folder: {}\n",
                result.display_name,
                result.new_guid,
                result.mod_dir.display()
            );
            for note in &result.notes {
                message.push_str(&format!("- {note}\n"));
            }
            message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
        }
    }

    fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_HIST_DEL" | "$M_HIST_SHOW" => self.open_history_dialog(),
            "$M_DEFCOMPOSE" => self.open_mod_tools_dialog(false),
            "$M_DEFMODMAN" => self.open_mod_tools_dialog(true),
            "$M_DEFFERTILITY" => self.open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => self.request_editor(EditorKind::WorldMap),
            "$M_DEFGUIDMGR" => self.open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.open_emergency_dialog(),
            "$M_IGNOREMODS" => self.open_ignore_mods_dialog(),
            "$M_DEFSPLITTER" => self.open_splitter_dialog(),
            "$M_DEFICONLIB" => self.open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            "$M_DEFBUILDMENU" => self.open_build_menu_pager(),
            "$M_BM_ADDSUBMENU" => self.open_build_menu_add_submenu(),
            "$M_BM_ADDPRODCHAIN" => self.open_build_menu_add_prod_chain(),
            "$M_BM_EDITMENU" => self.open_build_menu_edit_menu(),
            "$M_BM_SUBMENUS" => self.open_build_menu_custom_submenus(),
            "$M_BM_PRODCHAINS" => self.open_build_menu_custom_prod_chains(),
            "$M_BM_DELCUSTOMMENU" => self.open_build_menu_delete_custom(),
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
        match code {
            0x0300 => {
                // EN_CHANGE: commit the edited text immediately.
                let value = self.form.text(var);
                self.commit_value(var, &value, None);
                if var == "$INAME" {
                    self.form.set_text("$LBAPPTITLE", "");
                }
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

    /// Commands from the shared `$FACTORYEXGUI` Extras window: the 19 incident
    /// inputs (EN_CHANGE) and the Close button (BN_CLICKED).
    fn handle_extras_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.extras.var_by_control_id(id) else {
            return;
        };
        match code {
            0x0300 => {
                let value = self.extras.text(var);
                self.commit_value(var, &value, None);
            }
            0 if var == "$BTCLOSEEX" => {
                self.extras.hide();
                self.form.foreground();
            }
            _ => {}
        }
    }

    fn commit_value(&mut self, var: &str, value: &str, checked: Option<bool>) {
        let checked = checked.unwrap_or_else(|| self.form.is_checked(var));
        if let Some(model) = self.model.as_mut() {
            model.commit_var(var, value, checked);
            if var == "$LBFRESHPRODCHAIN" {
                model.chain_guid = value.trim().to_owned();
            }
        }
    }

    fn handle_combo(&mut self, var: &str) {
        match var {
            "$CBPARTICIPANTS" => {
                let select = self.form.combo_selected("$CBPARTICIPANTS");
                let mut show_picture = None;
                if let (Some(model), Some(select)) = (self.model.as_mut(), select) {
                    if let Some(archetype) = PARTICIPANT_ARCHETYPES.get(select) {
                        model.participant = (*archetype).to_owned();
                        model.participant_index = Some(select);
                        let picture = participant_image(select);
                        if !picture.is_empty() {
                            show_picture = Some(picture);
                        }
                    }
                }
                if let Some(picture) = show_picture {
                    self.icons().set_res_png(&self.form, "$BTPARTIMG", picture);
                }
                if let Some(select) = select
                    && self.form.is_checked("$CPARTICIPANTSQUICK")
                {
                    self.update_participant_quick(select);
                }
            }
            "$CBFERTILITY" => {
                let select = self.form.combo_selected("$CBFERTILITY").unwrap_or(0);
                let guid = self
                    .fertility_items
                    .get(select)
                    .map(|(guid, _)| guid.clone())
                    .unwrap_or_default();
                self.form.set_text("$IFERTILITYGUID", &guid);
                if let Some(model) = self.model.as_mut() {
                    model.fertility_index = select;
                    model.fertility_guid = guid;
                }
            }
            "$CBTERRAINTYPE" => {
                let select = self.form.combo_selected("$CBTERRAINTYPE").unwrap_or(0);
                self.form.set_enabled_var("$CADDDECAL", select > 0);
                if let Some(model) = self.model.as_mut() {
                    model.terrain_index = select.min(3);
                }
            }
            "$CBWORKAREAS" => {
                let select = self.form.combo_selected("$CBWORKAREAS").unwrap_or(0);
                if let Some(model) = self.model.as_mut() {
                    model.work_area_index = select;
                }
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        match var {
            "$DEFEXPORT" => self.export(),
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTEXTRAS" => {
                self.extras.show();
            }
            "$BTCLOSEEX" => {
                self.extras.hide();
                self.form.foreground();
            }
            "$BTGETFRESHGUID" => self.open_clone_prompt(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload(),
            "$BTHELP" => {
                let anchor = match self.kind {
                    BuildingKind::Farm => "#farmeditor",
                    BuildingKind::Factory => "#factoryeditor",
                };
                self.open_help(anchor);
            }
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targets"),
            "$BTHELPBUILDMENU" => self.open_help("#buildmenu"),
            "$BTINFOREGION" => self.open_help("#Region"),
            "$BTONLINEHELPBUILDMENU" => {
                let _ = crate::html_ui::show_video(ONLINE_BUILD_MENU_URL);
            }
            "$BTFINDER" => {
                if let Err(error) =
                    crate::app::open_external_xml_editor(self.form.hwnd, &self.resources)
                {
                    self.notice_status(&error);
                }
            }
            "$BTFINDERCUR" => self.open_history_dialog(),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => {
                if self.kind != BuildingKind::Farm {
                    self.request_editor(EditorKind::Farm);
                }
            }
            "$DEFFACTORY" => {
                if self.kind != BuildingKind::Factory {
                    self.request_editor(EditorKind::Factory);
                }
            }
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTPEEK" => self.peek_target_list(),
            "$BTTARGETCLEAR" => {
                self.form.listview_clear("$LTARGETLIST");
                if let Some(model) = self.model.as_mut() {
                    model.effect_rows.clear();
                }
            }
            "$BTTARGETDEL" => {
                if let Some(selected) = self.form.listview_selected("$LTARGETLIST") {
                    self.form.listview_delete_selected("$LTARGETLIST");
                    if let Some(model) = self.model.as_mut() {
                        if selected < model.effect_rows.len() {
                            model.effect_rows.remove(selected);
                        }
                    }
                }
            }
            "$BTTARGETDEF" => self.refresh_effect_rows(),
            "$BTREFRESHMENU" => self.reload_menu_panel(),
            "$CRAILROAD"
            | "$CMODERATE"
            | "$CCOLONY01"
            | "$CARCTIC"
            | "$CAFRICA"
            | "$CADDDECAL"
            | "$CELECTRICITYPROFIT"
            | "$CELECTRICITY"
            | "$CHEAT"
            | "$MAINFACTORYCHECK"
            | "$CIRRIGATION"
            | "$CIRRIGATIONPROFIT"
            | "$CADDTOPRODUCTIVITYINCREASE"
            | "$CCUTTREE" => {
                let checked = self.form.is_checked(var);
                self.commit_value(var, "", Some(checked));
            }
            "$CHASMODULES" | "$CHASRANGE" => {
                let checked = self.form.is_checked(var);
                if var == "$CHASMODULES" && checked {
                    if let Some(model) = self.model.as_mut() {
                        model.has_modules = true;
                    }
                    self.apply_farm_area_radio();
                } else if var == "$CHASRANGE" && checked {
                    if let Some(model) = self.model.as_mut() {
                        model.has_modules = false;
                    }
                    self.apply_farm_area_radio();
                }
            }
            "$CPARTICIPANTSQUICK" => {
                if self.form.is_checked(var)
                    && let Some(select) = self.form.combo_selected("$CBPARTICIPANTS")
                {
                    self.update_participant_quick(select);
                }
            }
            "$CTRIGGERTRUE" | "$CTRIGGERPOPULATION" | "$CTRIGGEROBJECT" | "$CTRIGGERUNLOCK" => {
                let checked = self.form.is_checked(var);
                if checked {
                    let mode = match var {
                        "$CTRIGGERPOPULATION" => TriggerMode::Population,
                        "$CTRIGGEROBJECT" => TriggerMode::Objects,
                        "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
                        _ => TriggerMode::Always,
                    };
                    crate::product::show_trigger_mode(&self.form, mode);
                    if let Some(model) = self.model.as_mut() {
                        model.trigger.mode = mode;
                    }
                }
            }
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => self.pick_object_id_cache(),
            "$BTFREEAREATYPE" => self.pick_free_area_type_cache(),
            "$BTMODEL" => self.pick_model_dialog(),
            "$BTMODELVIEW" => self.toggle_model_viewer(),
            "$BTMODELDEF" => self.reset_model_guid(),
            "$BTSOUNDDEF" => self.reset_sound_guid(),
            "$BTSOUND" => self.pick_sound(),
            "$BTBOOSTER" => self.pick_booster(),
            "$BTOBJFERTI" => self.pick_obj_fertility(),
            "$BTMODULE" => self.pick_module(),
            "$BTCLONEFARMFIELD" => self.open_clone_farm_field_dialog(),
            "$BTFERTILITYEDITOR" => self.open_fertility_dialog(),
            "$BTADDTARGETGROUP" => self.add_target_group(),
            "$BTCHOOSEINFLUENCECOSTTYPE" => self.open_influence_cost_type(),
            "$BTINGREDIENT1" | "$BTINGREDIENT2" | "$BTINGREDIENT3" | "$BTINGREDIENT4"
            | "$BTINGREDIENT5" | "$BTINGREDIENT6" => {
                if let Some(index) = var
                    .trim_start_matches("$BTINGREDIENT")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=6).contains(index))
                {
                    self.pick_ingredient(index - 1);
                }
            }
            "$BTMAINTENANCE1" | "$BTMAINTENANCE2" => {
                if let Some(index) = var
                    .trim_start_matches("$BTMAINTENANCE")
                    .parse::<usize>()
                    .ok()
                    .filter(|index| (1..=2).contains(index))
                {
                    self.pick_maintenance(index - 1);
                }
            }
            "$BTTIER0" => self.pick_output_product(),
            "$BTTIER1_1" | "$BTTIER1_2" => self.pick_input_product(var),
            other if other.starts_with("$BTTIER") => {
                self.not_ported("Production-chain tier editing (CREATETIERS)")
            }
            "$BTSHOWIGNORE" => self.open_ignore_mods_dialog(),
            "$BTADDBUILDMENU" => self.add_menu_row(),
            "$BTREMOVEBUILDMENU" => self.remove_menu_row(),
            "$BTREMOVEALLBUILDMENU" => {
                if let Some(model) = self.model.as_mut() {
                    model.build_menu_rows.clear();
                }
                self.sync_menu_rows(0);
            }
            "$BTBUILDMENU" => self.pick_host_menu(),
            "$BTPREVMENU" => {
                self.menu_panel.scroll_by(-1);
                self.render_menu_panel();
            }
            "$BTNEXTMENU" => {
                self.menu_panel.scroll_by(1);
                self.render_menu_panel();
            }
            "$PICMENUMODE" | "$CMENUPOSITION" => {
                self.menu_panel.next_mode();
                self.render_menu_panel();
            }
            "$CBUILDMENUMODE" => {
                let show = self.form.is_checked("$CBUILDMENUMODE");
                self.menu_panel.set_show_object(show);
                self.render_menu_panel();
            }
            other if other.starts_with("$MENUARR[") => {
                let guid = self.form.text(other);
                if self.menu_panel.select(guid.trim()) {
                    self.render_menu_panel();
                }
            }
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            "$BTTRIGGERBIND" => self.toggle_trigger_bind(),
            "$BTTRIGGERUNHIDEPOPULATION"
            | "$BTTRIGGERUNLOCKPOPULATION"
            | "$BTTRIGGERUNHIDEOBJECT"
            | "$BTTRIGGERUNLOCKOBJECT" => self.pick_trigger_target_into(var),
            "$BTCONVERTREGION" => self.not_ported("Region conversion (CONVERTREGION)"),
            "$BTSHOWMYITEMS" => self.show_related_items(),
            _ => {}
        }
    }

    fn not_ported(&self, feature: &str) {
        message_box(
            self.form.hwnd,
            &format!("{feature} is not ported yet."),
            APP_TITLE,
            0x40,
        );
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

    fn quick_kind(&self) -> crate::quicksave::QuickSaveKind {
        match self.kind {
            BuildingKind::Farm => crate::quicksave::QuickSaveKind::Farm,
            BuildingKind::Factory => crate::quicksave::QuickSaveKind::Factory,
        }
    }

    /// `DEFSAVE()` (72056–72072): capture the live controls into
    /// `Temp/farms.quick` / `Temp/factories.quick` (+ ListView sidecars).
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

    /// `DEFLOAD()` (72073–72089) into the freshly loaded Building form.
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        match crate::app::load_startup_quick(&self.form, &workspace, self.quick_kind()) {
            Ok(Some(report)) => {
                if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
                    self.current_icon = Some(icon);
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("warning: DEFLOAD failed: {error}"),
        }
    }

    /// `$BTMODELDEF` (FARM 72002–72004 / FACTORY7 72554–72556):
    /// `$BTMODEL`/`$IMODELGUID` reset to `$G_LASTGUID`.
    fn reset_model_guid(&mut self) {
        let last = self.last_guid.trim().to_owned();
        if last.is_empty() {
            return;
        }
        let label = self.text_for(&last);
        self.form.set_text("$BTMODEL", &label);
        self.form.set_text("$IMODELGUID", &last);
        self.form.update_tip("$BTMODEL", &last);
        if let Some(model) = self.model.as_mut() {
            model.model_guid = last;
        }
    }

    /// `$BTSOUNDDEF` (FARM 72005–72007 / FACTORY7 72557–72559):
    /// `$BTSOUND`/`$ISOUNDGUID` reset to `$G_LASTGUID`.
    fn reset_sound_guid(&mut self) {
        let last = self.last_guid.trim().to_owned();
        if last.is_empty() {
            return;
        }
        let label = self.text_for(&last);
        self.form.set_text("$BTSOUND", &label);
        self.form.set_text("$ISOUNDGUID", &last);
        if let Some(model) = self.model.as_mut() {
            model.sound_guid = last;
        }
    }

    /// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2,
    /// 0, $PARENT)` → `LOADOBJECT($RES)`.
    fn import_object(&mut self) {
        let appmode = match self.kind {
            BuildingKind::Farm => 2,
            BuildingKind::Factory => 3,
        };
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

    /// `$BTPEEK` (CHECKINGREDIENTS 66897–66899): trace the selected (else all)
    /// `$LTARGETLIST` GUID rows and show the read-only contents chooser.
    fn peek_target_list(&mut self) {
        let rows = crate::app::traced_list_rows(&self.form, "$LTARGETLIST", 1);
        if rows.is_empty() {
            return;
        }
        if crate::app::capture_peek_rows(&mut self.picker_seam, &rows) {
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

    fn open_clone_prompt(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let default = model.name.clone();
        // GT("New object:") in FARM_EDITOR 71952 / FACTORY7_EDITOR 72448.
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
                if self.extras.is_visible() {
                    self.extras.enable(false);
                }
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

    fn finish_clone(&mut self, value: String) {
        if value.is_empty() {
            return;
        }
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let new_guid = free_guid_with(loaded, self.allocator.as_ref());
        if let Some(model) = self.model.as_mut() {
            model.name = value.clone();
            model.guid = new_guid.clone();
            model.cloned = true;
            model.chain_guid = new_guid.clone();
            // A new object is inserted before the original (71957).
            let before = modtool_features::buildmenu::InsertMode::Before;
            set_rows_mode(&mut model.build_menu_rows, before, self.lang);
        }
        self.sync_menu_rows(0);
        self.show_menu_row(0);
        self.form.set_text("$INAME", &value);
        self.form.set_text("$IGUID", &new_guid);
        self.form.set_text("$LBFRESHPRODCHAIN", &new_guid);
        self.form.set_bk_color_var("$IGUID", Some(15_843_084));
    }

    fn reload(&mut self) {
        clear_quick_sandbox(&self.resources);
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let index = model.record_index;
        self.form.listview_clear("$LTARGETLIST");
        self.load_record(index);
        self.notice_status("Object reloaded from assets.xml (unsaved edits discarded).");
    }

    fn refresh_effect_rows(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let rows = effect_rows_for(
            self.resources.editor_files.as_deref(),
            &model.guid,
            &self.texts,
            self.lang,
        );
        let form = &self.form;
        form.listview_clear("$LTARGETLIST");
        for row in &rows {
            form.listview_add_row("$LTARGETLIST", row);
        }
        if let Some(model) = self.model.as_mut() {
            model.effect_rows = rows;
        }
    }

    // -----------------------------------------------------------------
    // Build menu panel (CHECKBUILDMENU 67523-67689)
    // -----------------------------------------------------------------

    fn render_menu_panel(&self) {
        let (guid, template) = self.model.as_ref().map_or(("", ""), |model| {
            (model.guid.as_str(), model.template.as_str())
        });
        let icon = self.current_icon_path().unwrap_or_default();
        self.menu_panel.render(
            &self.form,
            &self.resources,
            &self.texts,
            self.lang,
            self.loaded.as_ref(),
            CurrentObject {
                guid,
                template,
                icon: &icon,
            },
        );
    }

    fn load_menu_panel(&mut self, menu: &str, search: Option<&str>, fallback: Option<usize>) {
        self.menu_panel.load(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            menu,
            search,
            fallback,
        );
        self.render_menu_panel();
    }

    /// `$BTREFRESHMENU`: read the shown menu again; the rows stay as edited.
    fn reload_menu_panel(&mut self) {
        self.menu_panel
            .reload(self.loaded.as_ref(), self.resources.editor_files.as_deref());
        self.render_menu_panel();
    }

    /// Show the menu of row `index`, or the region's default menu.
    fn show_menu_row(&mut self, index: usize) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        if let Some(row) = model.build_menu_rows.get(index).cloned() {
            self.menu_panel
                .set_mode(modtool_features::buildmenu::InsertMode::from_flag(
                    row[5].trim().parse().unwrap_or(0),
                ));
            self.load_menu_panel(&row[3], Some(&row[4]), row[6].trim().parse().ok());
        } else {
            let menu = MenuPanel::default_menu(&model.regions);
            self.load_menu_panel(menu, None, None);
        }
    }

    /// Model rows to `$LBUILDMENULIST`, keeping `selected` highlighted.
    fn sync_menu_rows(&self, selected: usize) {
        self.form.listview_clear("$LBUILDMENULIST");
        let Some(model) = self.model.as_ref() else {
            return;
        };
        for row in &model.build_menu_rows {
            self.form.listview_add_row("$LBUILDMENULIST", row);
        }
        if selected < model.build_menu_rows.len() {
            self.form.listview_select("$LBUILDMENULIST", selected);
        }
    }

    fn add_menu_row(&mut self) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        if let Some(index) =
            self.menu_panel
                .add_row(&mut model.build_menu_rows, &self.texts, self.lang)
        {
            self.sync_menu_rows(index);
        }
    }

    fn remove_menu_row(&mut self) {
        let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
            return;
        };
        if let Some(model) = self.model.as_mut()
            && row < model.build_menu_rows.len()
        {
            model.build_menu_rows.remove(row);
        }
        self.sync_menu_rows(0);
    }

    /// `$BTBUILDMENU` 67678-67686.
    fn pick_host_menu(&mut self) {
        let title = translate(self.lang, "Choose");
        let Some(menu) = pick_filter(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "",
            &title,
            HOST_MENU_FILTER,
            400,
            300,
        ) else {
            return;
        };
        self.load_menu_panel(&menu, None, None);
    }

    fn open_fallback_prompt(&mut self) {
        let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
            return;
        };
        let default = self.form.listview_cell("$LBUILDMENULIST", row, 6);
        let message = translate(self.lang, "Enter fallback position");
        match build_prompt(
            &self.resources,
            self.lang,
            self.form.hwnd,
            &message,
            &default,
        ) {
            Ok(prompt) => {
                self.form.enable(false);
                if self.extras.is_visible() {
                    self.extras.enable(false);
                }
                self.prompt = Some(prompt);
                self.prompt_action = Some(PromptAction::FallbackPosition);
            }
            Err(error) => eprintln!("warning: fallback position dialog: {error}"),
        }
    }

    fn set_fallback_position(&mut self, value: &str) {
        let Some(row) = self.form.listview_selected("$LBUILDMENULIST") else {
            return;
        };
        // Only a list position makes sense here; anything else is ignored.
        let Ok(position) = value.trim().parse::<u32>() else {
            return;
        };
        if let Some(entry) = self
            .model
            .as_mut()
            .and_then(|model| model.build_menu_rows.get_mut(row))
        {
            entry[6] = position.max(1).to_string();
        }
        self.sync_menu_rows(row);
    }

    fn notice_status(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x40);
    }

    // -----------------------------------------------------------------
    // Language switch
    // -----------------------------------------------------------------

    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        // GUISWITCHLANG: the original saves the quick state, rebuilds the GUI in
        // the other language and reloads. Edits are preserved in the model.
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let (main_window, main_controls, menus, extras_window, extras_controls) = tables(self.kind);
        let mut window = *main_window;
        window.title = APP_TITLE;
        let extras_visible = self.extras.is_visible();
        let new_form = match NativeForm::create(
            &window,
            main_controls,
            menus,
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
        let new_extras = match NativeForm::create(
            extras_window,
            extras_controls,
            &[],
            &self.resources,
            new_lang,
            CreateOptions {
                position: None,
                owner: Some(new_form.hwnd),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(((1600 - 362) / 2, (692 - 372) / 2)),
            },
        ) {
            Ok(form) => form,
            Err(error) => {
                drop(new_form);
                self.notice_status(&format!("Language switch failed: {error}"));
                return;
            }
        };
        let old_extras = std::mem::replace(&mut self.extras, new_extras);
        drop(old_extras);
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
        if let Some(model) = self.model.as_mut() {
            // Refresh the localized derived labels shown on buttons.
            model.output_name = if model.output.guid.is_empty() {
                String::new()
            } else {
                self.texts.text_for_id(&model.output.guid)
            };
        }
        self.sync_form_from_model();
        if extras_visible {
            self.extras.show();
        }
    }

    // -----------------------------------------------------------------
    // Save As (ModOps XML)
    // -----------------------------------------------------------------

    fn export(&mut self) {
        let bundle = match self.build_export_bundle() {
            Ok(bundle) => bundle,
            Err(error) => {
                if error == "Please choose a model!" {
                    self.notice_status(&error);
                } else {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
                }
                return;
            }
        };
        let request = match self.create_mod_request_from_bundle(&bundle) {
            Ok(request) => {
                self.last_create_request = Some(request.clone());
                request
            }
            Err(error) => {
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
        if let Some(path) = self.opts.auto_save.clone() {
            match std::fs::write(&path, bundle.output.as_bytes()) {
                Ok(()) => {
                    self.export_status = Some(format!(
                        "export_path: {}\nexport_ok: true\nexport_is_new: {}\nexport_notes: {:?}\n",
                        path.display(),
                        bundle.is_new,
                        bundle.notes
                    ));
                }
                Err(error) => {
                    self.export_status = Some(format!(
                        "export_path: {}\nexport_ok: false\nexport_error: {error}\n",
                        path.display()
                    ));
                }
            }
            return;
        }
        match crate::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) {
            Some(result) => {
                crate::app::remember_auto_install_models(result.auto_install_models);
                self.export_status = Some(crate::app::create_mod_export_status(&result));
            }
            None => {
                self.export_status =
                    Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            }
        }
    }

    /// F14 `CREATEMOD` request built from the current Farm/Factory model (test
    /// seam verifying name, GUIDs, XML, icon and suffix without opening F14).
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

    /// GUIDs an export needs besides the object GUID: a text GUID for a changed
    /// description (54020–54025) and a production-chain GUID (53481, 54451).
    /// They are stored in the model, so exporting again reuses them.
    fn allocate_export_guids(&mut self) {
        let (Some(loaded), Some(model)) = (self.loaded.as_ref(), self.model.as_mut()) else {
            return;
        };
        let number = |guid: &str| guid.trim().parse::<u32>().ok();
        if crate::building_export::needs_production_chain(self.kind, model) {
            let chain = number(&model.chain_guid).unwrap_or(0);
            if chain == 0 || Some(chain) == number(&model.guid) {
                let used: Vec<u32> = [&model.guid, &model.description_guid]
                    .into_iter()
                    .filter_map(|guid| number(guid))
                    .collect();
                model.chain_guid =
                    crate::app::free_text_guid(loaded, self.allocator.as_ref(), &used);
                self.form.set_text("$LBFRESHPRODCHAIN", &model.chain_guid);
            }
        }
        if model.description != model.baseline_description && !model.description_guid_allocated {
            let used: Vec<u32> = [&model.guid, &model.chain_guid]
                .into_iter()
                .filter_map(|guid| number(guid))
                .collect();
            model.description_guid =
                crate::app::free_text_guid(loaded, self.allocator.as_ref(), &used);
            model.description_guid_allocated = true;
            // The old text node belongs to the source object; leave it alone.
            model.description_node = None;
            self.form.set_text("$IGUID_D", &model.description_guid);
        }
    }

    fn build_export_bundle(&mut self) -> Result<BuildingExportBundle, String> {
        self.allocate_export_guids();
        let Some(model) = self.model.clone() else {
            return Err("No building is bound.".to_owned());
        };
        // SAVEFARM 54011-54015: the original refuses to save without a model.
        if self.kind == BuildingKind::Farm
            && model.model_filename.trim().is_empty()
            && model.model_guid.trim().is_empty()
        {
            return Err("Please choose a model!".to_owned());
        }
        let Some(loaded) = self.loaded.as_mut() else {
            return Err("assets.xml is not loaded".to_owned());
        };
        // Indexed before `write_all` changes the document in place.
        let index = if crate::building_export::needs_production_chain(self.kind, &model) {
            modtool_features::editors::FactoryIndex::from_document(&loaded.document)
        } else {
            Default::default()
        };
        let outputs = crate::building_export::building_outputs(
            self.kind,
            &model,
            &index,
            self.resources.res_dir.as_deref(),
            &self.texts,
        )
        .map_err(|error| format!("Export failed: {error}"))?;
        let mut notes = model
            .write_all(&mut loaded.document)
            .map_err(|error| format!("Export failed while updating the asset XML: {error}"))?;
        let asset_xml =
            modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node)
                .map_err(|error| format!("Export failed while serializing the asset: {error}"))?;
        let is_new = model
            .guid
            .parse::<u64>()
            .is_ok_and(|value| value >= 1_400_000_000);
        let mut output = crate::building::modops_wrapper(self.kind, &model.guid, &asset_xml);
        notes.extend(outputs.notes.iter().cloned());
        let append_outputs = |output: &mut String| {
            if let Some(close) = output.rfind("</ModOps>") {
                output.insert_str(close, &outputs.xml);
            }
        };
        // Factory: chain, pool lists, build menu, then triggers (53478–53495).
        if self.kind == BuildingKind::Factory {
            append_outputs(&mut output);
        }
        // 53493 (Factory) / 54074 (Farm): OUTPUTTRIGGERS($OUTFILE, $GUID, "").
        match append_export_triggers(
            &output,
            &model.guid,
            &[model.description_guid.as_str(), model.chain_guid.as_str()],
            &model.trigger,
            &self.texts,
            self.loaded.as_ref(),
            outputs.chain_guid.as_deref(),
        ) {
            Ok((xml, lint, collector)) => {
                output = xml;
                notes.extend(lint);
                if !collector.is_empty() {
                    notes.push(format!("trigger collector: {collector}"));
                }
            }
            Err(error) => notes.push(format!("trigger output not written: {error}")),
        }
        // Farm: triggers, then pool lists and build menu (54073–54077).
        if self.kind == BuildingKind::Farm {
            append_outputs(&mut output);
        }
        let author = modtool_author(&self.resources);
        let editor_tag = match self.kind {
            BuildingKind::Farm => modtool_mods::compiler::LegacyEditor::Farm,
            BuildingKind::Factory => modtool_mods::compiler::LegacyEditor::Factory,
        };
        let mut modtool_data = modtool_features::export::ModToolData {
            regions: Some(modtool_features::export::region_string(
                model.regions[0],
                model.regions[1],
                model.regions[2],
                model.regions[3],
            )),
            effect_lists: model
                .effect_rows
                .iter()
                .map(|row| row[1].trim().to_owned())
                .filter(|value| !value.is_empty())
                .collect(),
            menu_string: outputs.menu_string.clone(),
            tiers: outputs.tiers.clone(),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&model.trigger))
        };
        if self.kind == BuildingKind::Factory {
            // `$G_CURCHAIN`, or `$IGUID` when no chain was written (48802).
            modtool_data.production_chain = Some(
                outputs
                    .chain_guid
                    .clone()
                    .unwrap_or_else(|| model.guid.clone()),
            );
        }
        apply_export_modtool_block(&mut output, editor_tag, &modtool_data, &author, &mut notes);
        // Self-check the generated ModOps XML before writing it.
        notes.extend(crate::packaging::validate_export_modops(&output)?);
        Ok(BuildingExportBundle {
            model,
            output,
            modtool_data,
            author,
            notes,
            is_new,
            editor: editor_tag,
        })
    }

    fn create_mod_request_from_bundle(
        &self,
        bundle: &BuildingExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let region = modtool_features::export::region_string(
            model.regions[0],
            model.regions[1],
            model.regions[2],
            model.regions[3],
        );
        let layout = crate::app::export_layout(&app_root, &bundle.author);
        let mut export = modtool_features::export::ExportRequest::new(
            layout,
            bundle.editor,
            model.display_name().to_owned(),
            model.guid.clone(),
        )
        .with_description(model.description.clone(), model.description_guid.clone())
        .with_region(region)
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool_data.clone();
        if let Some(icon) = self
            .current_icon_path()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
        {
            export.icon_source = Some(icon);
        }
        let mut request = crate::createmod_ui::CreateModRequest::new(export);
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        crate::app::attach_export_model(
            &mut request,
            &self.resources,
            &app_root,
            model.terrain_index > 0,
        );
        Ok(request)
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

    /// Test/evidence instrumentation: the live native form.
    #[doc(hidden)]
    pub fn test_form(&self) -> &NativeForm {
        &self.form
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
        self.finder_catalog()
    }

    /// Test/evidence instrumentation: apply a `GLOBALFINDER` result GUID.
    #[doc(hidden)]
    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    /// Test/evidence instrumentation: the bound building model.
    #[doc(hidden)]
    pub fn test_model(&self) -> Option<&BuildingModel> {
        self.model.as_ref()
    }

    /// Test/evidence instrumentation: click handler (`BN_CLICKED`).
    #[doc(hidden)]
    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    /// Test/evidence instrumentation: canned result for the next picker arm.
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: select a participant combo row.
    #[doc(hidden)]
    pub fn test_select_participant(&mut self, index: usize) {
        self.form.combo_select("$CBPARTICIPANTS", index);
        self.handle_combo("$CBPARTICIPANTS");
    }

    /// Test/evidence instrumentation: open model viewer state.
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

    /// Test/evidence instrumentation: capture `$BTPEEK` rows without a dialog.
    #[doc(hidden)]
    pub fn test_capture_peek(&mut self) {
        self.picker_seam.peek_capture = Some(Vec::new());
    }

    /// Test/evidence instrumentation: rows captured by `$BTPEEK`.
    #[doc(hidden)]
    pub fn test_peek_rows(&self) -> Option<Vec<String>> {
        self.picker_seam.peek_capture.clone()
    }

    /// Test/evidence instrumentation: use a temp sandbox quicksave root.
    #[doc(hidden)]
    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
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

    /// Test/evidence instrumentation: trigger CHECKKEYBOARD handling.
    #[doc(hidden)]
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }
}

/// Read-only `SOURCE_XML` inputs for the Asset Splitter when the sandbox has no
/// prepared `source_xml/`: prefer the shipped `source_xml/`, else the live
/// retail extraction (`target/retail-current`, `extract-latest` layout).
/// Mirrors `split_ui::derive_split_source` (including the `texts_german.xml`
/// fallback) and never writes to these locations.
fn splitter_readonly_source(
    resources: &Resources,
    lang: Lang,
) -> Option<modtool_anno::legacy_split::LocalSource> {
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    if let Some(dir) = &resources.modtool_dir {
        let root = dir.join("source_xml");
        if root.join("assets.xml").is_file() {
            let mut texts = root.join(format!("texts_{language}.xml"));
            if !texts.is_file() {
                let german = root.join("texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets: root.join("assets.xml"),
                templates: root.join("templates.xml"),
                properties: root.join("properties.xml"),
                texts,
            });
        }
    }
    if let Some(workspace) = &resources.workspace_root {
        let retail = workspace.join("target").join("retail-current");
        let assets = retail.join("data33/data/config/export/main/asset/assets.xml");
        if assets.is_file() {
            let mut texts = retail.join(format!("data33/data/config/gui/texts_{language}.xml"));
            if !texts.is_file() {
                let german = retail.join("data33/data/config/gui/texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets,
                templates: retail.join("data27/data/config/export/main/asset/templates.xml"),
                properties: retail.join("data31/data/config/export/main/asset/properties.xml"),
                texts,
            });
        }
    }
    None
}

/// `ModManager` rooted in the writable tool sandbox
/// (`<settings-app-root>/mod-tools`, game dir `anno/`), never the shipped
/// `ModTool_5.5/ModTool/new_mods` or the user's game `mods` folder (deviation:
/// keeps the read-only original tree hash-identical).
fn mod_tools_manager(
    resources: &Resources,
    lang: Lang,
) -> modtool_features::modmanager::ModManager {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    let anno = crate::paths::game_dir(resources);
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    let mut manager =
        modtool_features::modmanager::ModManager::new(&root, &anno).with_language(language);
    // The folder every editor exports to, so new mods show up in the manager.
    manager.new_mods_dir = crate::paths::new_mods_dir(resources);
    manager
}

/// Seed the shipped bundled `res/BonusMods` into the writable `mod-tools`
/// sandbox once, so source mode 3 of the MOD manager lists the bundled bonus
/// mods without reading or writing the read-only shipped tree.
fn seed_sandbox_bonus_mods(resources: &Resources) {
    let sandbox = crate::settings_ui::settings_app_root(resources)
        .join("mod-tools")
        .join("res")
        .join("BonusMods");
    if sandbox.exists() {
        return;
    }
    let Some(shipped) = &resources.modtool_dir else {
        return;
    };
    let source = shipped.join("res").join("BonusMods");
    if source.is_dir() {
        let _ = copy_sandbox_tree(&source, &sandbox);
    }
}

/// Recursive copy used to seed the writable tool sandbox from read-only
/// shipped resources. Never overwrites existing sandbox files.
fn copy_sandbox_tree(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_sandbox_tree(&from, &to)?;
        } else if entry.file_type()?.is_file() && !to.exists() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Opening options for `CREATEGUIDMGR` (F47) in the writable MOD-tools
/// sandbox: `new_mods` is shared with the MOD composer (`$M_DEFMODMAN` /
/// `$M_DEFCOMPOSE`) and the fertility editor, and `guids.cache` lives in the
/// sandbox `Temp/` — never the shipped `ModTool_5.5/ModTool` tree.
fn guid_manager_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::guid_ui::GuidManagerOptions {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    crate::guid_ui::GuidManagerOptions {
        parent,
        lang,
        new_mods_dir: root.join("new_mods"),
        cache_path: root.join("Temp").join("guids.cache"),
        suppress_dialogs: false,
    }
}

/// Opening options for `CREATEFERTILITYGUI` (F29): the module's sandbox
/// layout keeps the pristine `EditorFiles/Fertility` template read-only from
/// the resources, while the working copy, `new_mods` and the auto-install game
/// `mods` folder live in the writable `<settings-app-root>/mod-tools` sandbox
/// (deviation: the original installed into `$GGANNOPATH\mods`; the shipped
/// tree and the user's game folder stay untouched).
fn fertility_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::fertility_ui::FertilityOptions {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    let mut options = crate::fertility_ui::FertilityOptions::sandbox(parent, lang, resources);
    options.layout.work_dir = root.join("Temp").join("Fertility");
    options.layout.new_mods_dir = crate::paths::new_mods_dir(resources);
    options.layout.game_mods_dir = Some(crate::paths::game_mods_dir(resources));
    // `$G_AUTOINSTALL` (38377, default 1) from the settings INI.
    options.auto_install = modtool_features::settings::Settings::load(
        &crate::settings_ui::settings_app_root(resources),
    )
    .map(|load| load.settings.auto_install)
    .unwrap_or(true);
    options
}

/// `BTRELOAD` (72197–72201): `FileDelete($APPTEMP & "*.quick")` in the
/// writable quick-save sandbox (never the shipped `Temp/`).
fn clear_quick_sandbox(resources: &Resources) {
    let workspace = crate::quicksave::QuickSaveWorkspace::new(
        crate::settings_ui::settings_app_root(resources).join("quicksave"),
    );
    let _ = crate::quicksave::clear_quick_files(&workspace);
}

/// `HistoryLookup` for the history panel: every asset of the loaded catalog
/// (name/template; region empty) plus the current object GUID, falling back to
/// `TEXTFORID` names. Built per panel open as a `MemoryLookup` so the panel
/// needs no borrowed catalog.
fn history_lookup_for(
    loaded: Option<&crate::loader::LoadedCatalog>,
    texts: &GameTexts,
    current_guid: &str,
) -> crate::history_ui::MemoryLookup {
    let mut lookup = crate::history_ui::MemoryLookup::new();
    let current = current_guid.trim();
    let mut current_found = false;
    if let Some(loaded) = loaded {
        for asset in &loaded.catalog.assets {
            if asset.guid == current {
                current_found = true;
            }
            let name = if asset.name.trim().is_empty() {
                texts.text_for_id(&asset.guid)
            } else {
                asset.name.clone()
            };
            let template = if !asset.effective_template.is_empty() {
                asset.effective_template.clone()
            } else {
                asset.template.clone()
            };
            lookup.insert(&asset.guid, &name, &template, "");
        }
    }
    if !current.is_empty() && !current_found {
        let name = texts.text_for_id(current);
        lookup.insert(current, &name, "", "");
    }
    lookup
}

/// `OUTPUTTRIGGERS($OUTFILE, $GUID, $CHAINGUID)` (53493, 54074, 56041, 56381,
/// 59429, 60734): append the generated trigger ModOps to an editor-built
/// `<ModOps>` document for mod-range GUIDs (`$GUID >= $G_BASEGUIDLOWEST`).
/// The `GuidRegistry` is seeded with the loaded catalog and the exported
/// companion GUIDs so allocated trigger GUIDs never collide. Returns the final
/// XML, the lint findings and the `$GGUIDCOLLECTOR` segment; non-mod GUIDs
/// return the input unchanged.
fn append_export_triggers(
    output: &str,
    object_guid: &str,
    extra_guids: &[&str],
    ui_state: &crate::product::TriggerState,
    texts: &GameTexts,
    loaded: Option<&crate::loader::LoadedCatalog>,
    chain_guid: Option<&str>,
) -> Result<(String, Vec<String>, String), String> {
    let Ok(number) = object_guid.trim().parse::<u32>() else {
        return Ok((output.to_owned(), Vec::new(), String::new()));
    };
    let asset = modtool_mods::Guid::new(number);
    let chain = chain_guid
        .and_then(|guid| guid.trim().parse::<u32>().ok())
        .map(modtool_mods::Guid::new);
    // 53492: a new chain needs its triggers even when the building is original.
    if ![Some(asset), chain].into_iter().flatten().any(|guid| {
        crate::trigger_output::should_output_triggers(
            guid,
            modtool_features::export::BASE_GUID_LOWEST,
        )
    }) {
        return Ok((output.to_owned(), Vec::new(), String::new()));
    }
    let state = trigger_output_state_from_ui(ui_state);
    let mut options = crate::trigger_output::OutputTriggersOptions::new();
    options.output.chain_guid = chain;
    let names = crate::trigger_output::trigger_names_for(asset, &state, &options.output, texts);
    let mut registry = modtool_mods::GuidRegistry::new();
    if let Some(loaded) = loaded {
        registry.collect_catalog(&loaded.catalog);
    }
    registry.insert(asset, "exported asset");
    for extra in extra_guids {
        if let Ok(value) = extra.trim().parse::<u32>() {
            if value > 0 {
                registry.insert(modtool_mods::Guid::new(value), "exported companion");
            }
        }
    }
    let report = crate::trigger_output::append_output_triggers(
        output,
        &mut registry,
        asset,
        &state,
        &options,
        &names,
    )?;
    Ok((report.xml, report.lint_findings, report.collector))
}

/// Writable working `EditorFiles` root for `FINDTRIGGERS` / `IMPORTTRIGGERS`:
/// `<settings_app_root>/trigger-work/EditorFiles` seeded with the small
/// read-only caches from the shipped `EditorFiles` (`Trigger/`, `_tTriggers/`,
/// `_lAssets/`, `_lAssets_Items/`). Cache writes (`SAVETRIGGERS`) therefore land
/// in the sandbox, never in `ModTool_5.5/`.
fn trigger_editor_files(resources: &Resources) -> Option<std::path::PathBuf> {
    let shipped = resources.editor_files.as_ref()?;
    let root = crate::settings_ui::settings_app_root(resources)
        .join("trigger-work")
        .join("EditorFiles");
    for relative in ["Trigger", "_tTriggers", "_lAssets", "_lAssets_Items"] {
        let source = shipped.join(relative);
        if source.is_dir() {
            let _ = copy_sandbox_tree(&source, &root.join(relative));
        }
    }
    let _ = std::fs::create_dir_all(root.join("Trigger"));
    Some(root)
}

/// Asset-pool index for `FINDTRIGGERS` (`FINDINASSETPOOL`): empty when the
/// shipped `EditorFiles/_tAll` pool-file cache is absent.
fn trigger_asset_pools(
    resources: &Resources,
    scope: crate::trigger_output::AssetPoolScope,
) -> (crate::trigger_output::AssetPoolIndex, Vec<String>) {
    let Some(shipped) = resources.editor_files.as_ref() else {
        return (Default::default(), Vec::new());
    };
    if !shipped.join("_tAll").is_dir() {
        return (Default::default(), Vec::new());
    }
    match crate::trigger_output::load_asset_pools(shipped, scope) {
        Ok(pools) => {
            let warnings = pools.warnings().to_vec();
            (pools, warnings)
        }
        Err(error) => (Default::default(), vec![error]),
    }
}

fn show_trigger_warnings(parent: HWND, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    let mut lines: Vec<String> = warnings.iter().take(6).cloned().collect();
    if warnings.len() > 6 {
        lines.push(format!("... and {} more warning(s)", warnings.len() - 6));
    }
    message_box(
        parent,
        &format!("Trigger warnings:\n{}", lines.join("\n")),
        APP_TITLE,
        0x30,
    );
}

/// Convert the editors' string-based trigger panel state (`crate::product` /
/// `HANDLETRIGGERRADIO`) into the `trigger_output` state used by
/// `FINDTRIGGERS`/`IMPORTTRIGGERS`.
fn trigger_output_state_from_ui(
    state: &crate::product::TriggerState,
) -> crate::trigger_output::TriggerState {
    use crate::product::TriggerMode as UiMode;
    use crate::trigger_output::{
        TriggerMode as OutMode, TriggerState as OutState, TriggerTarget as OutTarget,
    };
    let mode = match state.mode {
        UiMode::Always => OutMode::AlwaysTrue,
        UiMode::Population => OutMode::Population,
        UiMode::Objects => OutMode::Objects,
        UiMode::Unlock => OutMode::Unlock,
    };
    let target = |target: &crate::product::TriggerTarget| -> OutTarget {
        let guid = target.guid.trim();
        OutTarget {
            guid: if guid.is_empty() {
                None
            } else {
                guid.parse::<modtool_mods::Guid>().ok()
            },
            amount: target.amount.trim().parse::<u32>().ok(),
        }
    };
    OutState {
        mode,
        unhide_object: target(&state.unhide_object),
        unlock_object: target(&state.unlock_object),
        unhide_population: target(&state.unhide_population),
        unlock_population: target(&state.unlock_population),
    }
}

/// Convert a `trigger_output` / `trigger_ui` state back into the editors'
/// string-based trigger panel state (labels from `TEXTFORID`).
fn trigger_state_from_output(
    state: &crate::trigger_output::TriggerState,
    texts: &GameTexts,
) -> crate::product::TriggerState {
    use crate::product::{
        TriggerMode as UiMode, TriggerState as UiState, TriggerTarget as UiTarget,
    };
    use crate::trigger_output::TriggerMode as OutMode;
    let mode = match state.mode {
        OutMode::AlwaysTrue => UiMode::Always,
        OutMode::Population => UiMode::Population,
        OutMode::Objects => UiMode::Objects,
        OutMode::Unlock => UiMode::Unlock,
    };
    let target = |target: &crate::trigger_output::TriggerTarget| -> UiTarget {
        let guid = target.guid.map(|guid| guid.to_string()).unwrap_or_default();
        let label = if guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&guid)
        };
        UiTarget {
            label,
            amount: target
                .amount
                .map(|amount| amount.to_string())
                .unwrap_or_default(),
            guid,
        }
    };
    UiState {
        mode,
        unhide_population: target(&state.unhide_population),
        unlock_population: target(&state.unlock_population),
        unhide_object: target(&state.unhide_object),
        unlock_object: target(&state.unlock_object),
        bind: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
    <Selection><ParticipantMessageArcheType>Africa_Resident_tier02</ParticipantMessageArchetype></Selection>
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
    </IncidentInfectable>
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
        assert_eq!(app.test_form().text("$BTMAINTENANCE2"), "Farmer Workforce");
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
        assert!(app.history.contains("1010262"), "initial bind recorded");
        assert!(app.history.contains("1010268"), "import/load recorded");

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
                "<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>{guid}</GUID><Name>m</Name></Standard><ConstructionCategory><BuildingList>{items}</BuildingList></ConstructionCategory></Values></Asset>"
            )
        };
        let extra = format!(
            "{}{}<Asset><Template>ProductionChain</Template><Values><Standard><GUID>500100</GUID><Name>c</Name></Standard><ProductionChain><Building>1010304</Building></ProductionChain></Values></Asset></Assets>",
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
        assert_eq!(rows(&app), ["25000;500100;2;2"]);
        assert_eq!(app.test_model().unwrap().chain_guid, "500100");
        assert_eq!(app.test_form().text("$IBUILDMENUGUID"), "25000");
        assert_eq!(app.test_form().text("$HLASTBUTTON"), "500100");
        assert_eq!(app.test_form().text("$MENUARR[2]"), "500100");

        // A clone goes before the original instead of replacing it.
        app.finish_clone("Test Mill".to_owned());
        assert_eq!(rows(&app), ["25000;500100;0;2"]);

        // Pick another menu, select its second object, add "after" it.
        app.test_set_picker_result("25000189");
        app.test_click("$BTBUILDMENU");
        app.test_click("$BTADDBUILDMENU");
        assert_eq!(rows(&app).len(), 1, "nothing selected yet");
        app.test_click("$MENUARR[2]");
        app.test_click("$PICMENUMODE");
        app.test_click("$BTADDBUILDMENU");
        assert_eq!(rows(&app), ["25000;500100;0;2", "25000189;1010268;1;2"]);

        // The same menu again replaces its row; the fallback can be edited.
        app.test_click("$MENUARR[1]");
        app.test_click("$BTADDBUILDMENU");
        app.set_fallback_position("7");
        app.set_fallback_position("x");
        assert_eq!(rows(&app), ["25000;500100;0;2", "25000189;1010262;1;7"]);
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
        app.finish_clone("Test Mill".to_owned());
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
            model.model_filename =
                crate::app::model_path_for_guid(app.loaded.as_ref(), None, "1010262")
                    .expect("model file of the picked farm");
        }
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
            xml.contains(&format!("<ModToolMenu>next;25000;1010262;0</ModToolMenu>")),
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
}
