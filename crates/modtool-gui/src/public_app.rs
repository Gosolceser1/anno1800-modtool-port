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
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::infomsg_ui::COL_BACK;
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

/// Building of the first start: the Trade Union.
pub const DEFAULT_PUBLIC_GUID: &str = "1010516";

const MOD_GUID_BASE: u64 = 1_400_000_000;
/// `$G_ONLINE_BUILDMENU` (38332).
const ONLINE_BUILD_MENU_URL: &str =
    "https://annomodtool.wixsite.com/main/kopie-von-baumen%C3%BC-probleme";
/// `CHECKINGREDIENTS` (66802)
const INFLUENCE_TYPES: [&str; 13] = [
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
const REGIONS: [&str; 4] = ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"];
const RESOLVERS: [(&str, Resolver); 4] = [
    ("$CHOSPITAL", Resolver::Hospital),
    ("$CFIRE", Resolver::Fire),
    ("$CPOLICE", Resolver::Police),
    ("$CPOLAR", Resolver::Arctic),
];
const SHIPS: &str = "#_sShips";
/// Cells of the ship list, three in a row.
const CELLS: usize = 9;
/// `$ARRWF_*` (38948-38951).
const WORKFORCE_MODERATE: [&str; 6] = [
    "1010052", "1010115", "1010116", "1010117", "1010128", "124478",
];
const WORKFORCE_COLONY01: [&str; 2] = ["1010366", "1010367"];
const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];

/// `$MPUBLICYARDCONTEXT` (PUBLIC_EDITOR 73869-73877): created dynamically on
/// a Dummy after `CREATEPUBLICGUI`, so it is not part of `PUBLIC_MENUS`.
static YARD_MENU_ITEMS: [MenuItemSpec; 6] = [
    MenuItemSpec {
        var: "$YARDMENULEFT",
        text_en: "Move left",
        text_de: "Nach links",
        line: 73871,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENURIGHT",
        text_en: "Move right",
        text_de: "Nach rechts",
        line: 73872,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "",
        text_en: "",
        text_de: "",
        line: 73873,
        separator: true,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENUADD",
        text_en: "Add",
        text_de: "Hinzu",
        line: 73874,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENUREMOVE",
        text_en: "Remove",
        text_de: "Entfernen",
        line: 73875,
        separator: false,
        disabled: false,
    },
    MenuItemSpec {
        var: "$YARDMENURESET",
        text_en: "Reset",
        text_de: "Reset",
        line: 73876,
        separator: false,
        disabled: false,
    },
];

static YARD_MENU: MenuSpec = MenuSpec {
    var: "$MPUBLICYARDCONTEXT",
    owner: "$HLASTBUTTON",
    line: 73869,
    items: &YARD_MENU_ITEMS,
};

/// `PUBLIC_MENUS` plus the dynamically created shipyard assembly menu.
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

/// `GETEFFECTLISTS` 47450-47471: scan `EditorFiles/_lEffects/*.xml` for
/// `<GUID>{object_guid}</GUID>` and return the effect-list GUIDs.
fn get_effect_lists(editor_files: Option<&Path>, object_guid: &str) -> Vec<String> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(editor_files.join("_lEffects")) else {
        return Vec::new();
    };
    let needle = format!("<GUID>{object_guid}</GUID>");
    let mut lists = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if contents.lines().any(|line| line.contains(&needle))
            && let Some((guid, _)) = parse_list_file_name(&name)
            && !lists.contains(&guid)
        {
            lists.push(guid);
        }
    }
    lists
}

/// `_lWorkforce/xml.list` GUIDs (`FOLDERTOARRAY` 57722-57731).
fn workforce_guids(editor_files: Option<&Path>) -> Vec<String> {
    let mut guids = Vec::new();
    if let Some(editor_files) = editor_files
        && let Ok(contents) = fs::read_to_string(editor_files.join("_lWorkforce").join("xml.list"))
    {
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some((guid, _)) = parse_list_file_name(line) {
                guids.push(guid);
            }
        }
    }
    if guids.is_empty() {
        for list in [
            &WORKFORCE_MODERATE[..],
            &WORKFORCE_COLONY01[..],
            &WORKFORCE_ARCTIC[..],
            &WORKFORCE_AFRICA[..],
        ] {
            guids.extend(list.iter().map(|guid| (*guid).to_owned()));
        }
    }
    guids
}

/// `CONVERTGUID` 57732-57764: convert a workforce maintenance product to
/// the first product of the selected region, or `None` (clear) for
/// multi-region selections.
fn convert_guid_for_region(guid: &str, region: &str, workforce: &[String]) -> Option<String> {
    if !workforce.iter().any(|entry| entry == guid) {
        return Some(guid.to_owned());
    }
    if region.contains(';') {
        return None;
    }
    let list: &[&str] = match region {
        "Moderate" => &WORKFORCE_MODERATE,
        "Colony01" => &WORKFORCE_COLONY01,
        "Arctic" => &WORKFORCE_ARCTIC,
        "Africa" => &WORKFORCE_AFRICA,
        _ => return Some(guid.to_owned()),
    };
    if list.contains(&guid) {
        Some(guid.to_owned())
    } else {
        Some(list[0].to_owned())
    }
}

/// Ships of installed mods: `LOADPUBLICXML` (60274) applies every installed
/// ship mod to the working copy of a shipyard.
fn add_installed_ships(asset_xml: &str, guid: &str, game_dir: &Path) -> Option<String> {
    let mut document = Document::parse(&format!(
        "<ModOps><ModOp GUID=\"{guid}\">{asset_xml}</ModOp></ModOps>"
    ))
    .ok()?;
    let mods = game_dir.join("mods");
    for name in get_anno_mods(game_dir, AnnoModsFilter::WithModToolTag) {
        let folder = mods.join(name);
        // MODGETALLBYTYPE (60249): the second line of modtool.tag
        let ship = fs::read_to_string(folder.join("modtool.tag")).is_ok_and(|tag| {
            tag.lines()
                .nth(1)
                .is_some_and(|line| line.trim() == "Vehicle")
        });
        if !ship {
            continue;
        }
        let file = folder.join("data/config/export/main/asset/assets.xml");
        match fs::read(&file)
            .map_err(|error| error.to_string())
            .and_then(|bytes| Document::parse_bytes(&bytes).map_err(|error| error.to_string()))
        {
            Ok(patch) => drop(apply_menu_modops(&mut document, &patch)),
            Err(error) => eprintln!("warning: {}: {error}", file.display()),
        }
    }
    let asset = document
        .descendants_named(document.root_element()?, "Asset")
        .find(|asset| {
            document
                .path_text(*asset, &["Values", "Standard", "GUID"])
                .is_some_and(|text| text.trim() == guid)
        })?;
    serialize_asset_xml(&document, asset).ok()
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

struct ExportBundle {
    model: PublicModel,
    description: String,
    output: String,
    modtool: ModToolData,
    author: String,
    collector: String,
    trigger: TriggerState,
    notes: Vec<String>,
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
    help_panel: Option<HtmlPanel>,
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
    load_error_reported: bool,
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
            help_panel: None,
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
            load_error_reported: false,
            export_status: None,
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
                        Err(error) if !self.load_error_reported => {
                            self.load_error_reported = true;
                            self.warn(&format!("Could not load assets.xml:\n{error}"));
                        }
                        Err(_) => {}
                    }
                }
            }
        }
    }

    fn warn(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x30);
    }

    fn bind_default(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| save_tools::last_object(&self.resources, EditorKind::Public))
            .unwrap_or_else(|| DEFAULT_PUBLIC_GUID.to_owned());
        let record = loaded
            .find_object(&requested)
            .or_else(|| loaded.find_object(DEFAULT_PUBLIC_GUID))
            .or_else(|| {
                loaded
                    .catalog
                    .assets
                    .iter()
                    .position(|asset| PublicFamily::of(&asset.template) != PublicFamily::Other)
            });
        if let Some(record) = record {
            self.load_record(record);
        }
    }

    // Loading ----------------------------------------------------------------

    /// `LOADPUBLICXML` (60261)
    fn load_record(&mut self, record: usize) -> bool {
        let _wait = WaitCursor::new();
        let Some(loaded) = self.loaded.as_mut() else {
            return false;
        };
        loaded.restore_record(record);
        let guid = loaded.catalog.assets[record].guid.clone();
        let read = || -> Result<(String, PublicModel), String> {
            let (document, node) = asset_copy(loaded, &guid)?;
            let mut xml =
                serialize_asset_xml(&document, node).map_err(|error| error.to_string())?;
            let mut model = PublicModel::load(&document, node);
            if model.template == "Shipyard"
                && crate::paths::uses_home()
                && let Some(patched) =
                    add_installed_ships(&xml, &guid, &crate::paths::game_dir(&self.resources))
            {
                let document = Document::parse(&patched).map_err(|error| error.to_string())?;
                let node = document.root_element().ok_or("empty asset")?;
                model = PublicModel::load(&document, node);
                xml = patched;
            }
            Ok((xml, model))
        };
        let (asset_xml, model) = match read() {
            Ok(read) => read,
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                return false;
            }
        };
        write_current_asset(&self.resources, &guid, &asset_xml);
        self.show_building(model, asset_xml);
        true
    }

    /// `__LOADPUBLICXML` (60305) and the steps after it.
    fn show_building(&mut self, mut model: PublicModel, asset_xml: String) {
        let guid = model.guid.clone();
        let editor_files = self.resources.editor_files.clone();
        let mut own_texts = Vec::new();
        if model.description_guid.is_empty()
            && let Some(loaded) = self.loaded.as_ref()
        {
            // 60521
            let used: Vec<u32> = guid.parse().into_iter().collect();
            model.description_guid = free_guid_with_extra(loaded, self.allocator.as_ref(), &used);
            self.texts.insert(&model.description_guid, "");
            own_texts.push(model.description_guid.clone());
        }
        let name = self.texts.text_for_id(&guid);
        if name != guid {
            model.name = name;
        }
        self.trigger = TriggerState {
            bind: crate::trigger_panel::bound(),
            ..TriggerState::default()
        };
        if crate::paths::uses_home()
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                &guid,
                &self.trigger,
                AssetPoolScope::Default,
                false,
            )
        {
            self.trigger = trigger;
        }
        let mut menus = self
            .loaded
            .as_ref()
            .map(|loaded| {
                let files = editor_files.as_deref();
                menu_use(loaded, files, &guid, false, &self.texts, self.lang).rows
            })
            .unwrap_or_default();
        let mut effects = get_effect_lists(editor_files.as_deref(), &guid);
        // LOADMODTOOLDATA (48852)
        let block = save_tools::load_modtool_block(editor_files.as_deref(), &guid);
        if let Some(block) = &block {
            save_tools::show_modtool_block(&self.form, self.lang, block);
            if let Some(state) = &block.data.trigger_state {
                self.trigger = trigger_state_from_output(state, &self.texts);
                self.trigger.bind = crate::trigger_panel::bound();
            }
            if let Some(regions) = &block.data.regions {
                model.regions = RegionSet::from_region_string(regions);
            }
            if block.data.menu_string.is_some() {
                menus = block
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
            if !block.data.effect_lists.is_empty() {
                effects = block.data.effect_lists.clone();
            }
        }
        // 60547-60559: the object itself when no model is known
        let model_guid = self
            .loaded
            .as_ref()
            .filter(|_| !model.model_file.is_empty())
            .and_then(|loaded| {
                model_guid_for_file(loaded, editor_files.as_deref(), &model.model_file)
            })
            .unwrap_or_else(|| guid.clone());

        self.current_icon = None;
        self.yard_start = 0;
        self.yard_selected = None;
        self.building = Some(Building {
            asset_xml,
            source_guid: guid.clone(),
            template: model.template.clone(),
            module: model.module.clone(),
            icon: if !model.icon.is_empty() || model.output.is_empty() {
                model.icon.clone()
            } else {
                // 60435: power plants and heaters without a picture of their own
                self.icons().icon_name(&model.output).unwrap_or_default()
            },
            ships: model.ships.clone(),
            loaded_ships: model.ships.clone(),
            loaded_description: String::new(),
            own_texts,
        });
        self.show(&model);
        self.set_model_guid(&model_guid);
        self.set_sound(&guid);
        self.show_effects(&effects);
        let description = self.texts.text_for_id(&model.description_guid);
        self.form.set_text("$IDESC", &description);
        let shown = self.form.text("$IDESC");
        if let Some(building) = self.building.as_mut() {
            building.loaded_description = shown;
        }
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.check_resolver();
        self.show_family(&model.template);
        self.menu_panel = MenuPanel::default();
        self.with_panel(|panel, host| panel.object_loaded(host, &menus));
        self.bound_once = true;
        if crate::paths::uses_home() {
            let home = crate::paths::home(&self.resources);
            save_tools::remember_last_object(&home, EditorKind::Public, &guid);
        }
        self.load_quick_state();
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        let _ = drain_events();
        self.add_to_history(&guid);
    }

    /// Write `model` into the controls.
    fn show(&mut self, model: &PublicModel) {
        let form = &self.form;
        let name_and_guid = |guid: &str| format!("{} ({guid})", self.texts.text_for_id(guid));
        self.show_guid(&model.guid);
        form.set_text("$INAME", &model.name);
        form.set_text("$IGUID_D", &model.description_guid);
        form.set_text("$BTTEMPLATE", &model.template);
        form.set_text("$BTOBJID", "");
        let regions = model.regions;
        let checked = [
            regions.moderate,
            regions.colony01,
            regions.arctic,
            regions.africa,
        ];
        for (var, on) in REGIONS.into_iter().zip(checked) {
            form.set_checked(var, on);
        }
        form.combo_select("$CBTERRAINTYPE", model.terrain as usize);
        form.set_enabled_var("$CADDDECAL", model.terrain != TerrainType::Terrain);
        form.set_checked("$CADDDECAL", model.decals);
        for (index, cost) in model.costs.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IINGREDIENTGUID{number}"), &cost.guid);
            form.set_text(&format!("$IAMOUNT{number}"), &cost.amount);
        }
        for (index, cost) in model.maintenance.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IMAINTENANCEGUID{number}"), &cost.guid);
            form.set_text(&format!("$IMAINTENANCEAMOUNT{number}"), &cost.amount);
        }
        form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &model.influence_type);
        form.set_text("$IINFLUENCECOSTPOINTS", &model.influence_points);
        for (index, text) in model.warehouse.iter().enumerate() {
            form.set_text(&format!("$IWAREHOUSE{}", index + 1), text);
        }
        for (button, hidden, guid) in [
            ("$IPICKINGASSET", "$IPICKINGASSETGUID", &model.picking_asset),
            (
                "$IWAREHOUSEUPGRADE",
                "$IWAREHOUSEUPGRADEGUID",
                &model.upgrade,
            ),
        ] {
            form.set_text(hidden, guid);
            if guid.is_empty() {
                form.set_text(button, "---");
                form.update_tip(button, "");
            } else {
                form.set_text(button, &self.texts.text_for_id(guid));
                form.update_tip(button, &name_and_guid(guid));
            }
        }
        form.set_text("$IFULLSATISFACTIONDISTANCE", &model.full_distance);
        form.set_text("$INOSATISFACTIONDISTANCE", &model.no_distance);
        form.set_checked("$CWAREHOUSE3", model.overlap);
        form.set_text("$IOUTPUTGUID", &model.output);
        form.set_text("$BTINPUT1", &model.input_amount);
        form.set_text("$BTSTORAGE1", &model.storage_amount);
        form.set_text("$IOUTPUTPOWERGUID", &model.output_power);
        form.set_text("$IRESOLVERCOUNT", &model.resolver_count);
        for (index, service) in model.services.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$BTSERVICEVALUE{number}"), &service.value);
            form.set_text(&format!("$BTSERVICEDISTANCE{number}"), &service.distance);
        }
        form.set_checked("$CNEEDSPOWER", model.needs_power);
        self.resolver = model.resolver;
        self.draw_pictures();
    }

    /// Draw every picture button from the GUID that belongs to it.
    fn draw_pictures(&self) {
        let form = &self.form;
        let icons = self.icons();
        let pairs = (1..=6)
            .map(|n| (format!("$BTINGREDIENT{n}"), format!("$IINGREDIENTGUID{n}")))
            .chain((1..=2).map(|n| {
                (
                    format!("$BTMAINTENANCE{n}"),
                    format!("$IMAINTENANCEGUID{n}"),
                )
            }))
            .chain([
                ("$BTOUTPUT".to_owned(), "$IOUTPUTGUID".to_owned()),
                ("$BTOUTPUTPOWER".to_owned(), "$IOUTPUTPOWERGUID".to_owned()),
            ]);
        for (button, hidden) in pairs {
            let guid = form.text(&hidden);
            if guid.is_empty() {
                icons.set_res_png(form, &button, DEFAULT_BACKDROP);
                form.set_text(&button, "");
                form.update_tip(&button, "");
            } else {
                icons.set_png(form, &button, &guid, DEFAULT_BACKDROP);
            }
        }
        let power = form.text("$IOUTPUTPOWERGUID");
        let (title, name) = if power.is_empty() {
            Default::default()
        } else {
            let title = translate(self.lang, "PublicServiceOutputs");
            (title, self.texts.text_for_id(&power))
        };
        form.set_text("$LBLOUTPUTPOWER_TEXT1", &title);
        form.set_text("$LBLOUTPUTPOWER_TEXT2", &name);
        let icon = self.current_icon_path().unwrap_or_default();
        icons.update_icon(form, &icon, DEFAULT_BACKDROP);
        self.draw_shipyard();
    }

    /// Read the controls (`SAVEPUBLIC`, 60688-60985).
    fn read_form(&self) -> Option<PublicModel> {
        let building = self.building.as_ref()?;
        let form = &self.form;
        let text = |var: &str| form.text(var).trim().to_owned();
        let numbered = |var: &str, index: usize| text(&format!("{var}{}", index + 1));
        Some(PublicModel {
            guid: text("$IGUID"),
            template: building.template.clone(),
            name: form.text("$INAME"),
            description_guid: text("$IGUID_D"),
            icon: building.icon.clone(),
            model_file: String::new(),
            regions: self.regions(),
            terrain: match form.combo_selected("$CBTERRAINTYPE") {
                Some(1) => TerrainType::Coast,
                Some(2) => TerrainType::WaterExcludingCoast,
                Some(3) => TerrainType::WaterIncludingCoast,
                _ => TerrainType::Terrain,
            },
            decals: form.is_checked("$CADDDECAL"),
            influence_type: text("$BTCHOOSEINFLUENCECOSTTYPE"),
            influence_points: text("$IINFLUENCECOSTPOINTS"),
            costs: std::array::from_fn(|index| Amount {
                guid: numbered("$IINGREDIENTGUID", index),
                amount: numbered("$IAMOUNT", index),
            }),
            maintenance: std::array::from_fn(|index| Amount {
                guid: numbered("$IMAINTENANCEGUID", index),
                amount: numbered("$IMAINTENANCEAMOUNT", index),
            }),
            warehouse: std::array::from_fn(|index| numbered("$IWAREHOUSE", index)),
            picking_asset: text("$IPICKINGASSETGUID"),
            upgrade: text("$IWAREHOUSEUPGRADEGUID"),
            full_distance: text("$IFULLSATISFACTIONDISTANCE"),
            no_distance: text("$INOSATISFACTIONDISTANCE"),
            overlap: form.is_checked("$CWAREHOUSE3"),
            output: text("$IOUTPUTGUID"),
            input_amount: text("$BTINPUT1"),
            storage_amount: text("$BTSTORAGE1"),
            output_power: text("$IOUTPUTPOWERGUID"),
            resolver: self.resolver,
            resolver_count: text("$IRESOLVERCOUNT"),
            services: std::array::from_fn(|index| Influence {
                value: numbered("$BTSERVICEVALUE", index),
                distance: numbered("$BTSERVICEDISTANCE", index),
            }),
            ships: building.ships.clone(),
            needs_power: form.is_checked("$CNEEDSPOWER"),
            module: building.module.clone(),
        })
    }

    fn guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn regions(&self) -> RegionSet {
        let [moderate, colony01, arctic, africa] = REGIONS.map(|var| self.form.is_checked(var));
        RegionSet {
            moderate,
            colony01,
            arctic,
            africa,
        }
    }

    /// `UPDATEGUIDLABEL` (50552)
    fn show_guid(&self, guid: &str) {
        self.form.set_text("$IGUID", guid);
        let own = guid.trim().parse::<u64>().unwrap_or(0) >= MOD_GUID_BASE;
        self.form
            .set_bk_color_var("$IGUID", Some(if own { 15_843_084 } else { 14_340_007 }));
    }

    fn set_model_guid(&self, guid: &str) {
        self.form
            .set_text("$BTMODEL", &self.texts.text_for_id(guid));
        self.form.set_text("$IMODELGUID", guid);
        self.form.update_tip("$BTMODEL", guid);
    }

    fn set_sound(&self, guid: &str) {
        self.form
            .set_text("$BTSOUND", &self.texts.text_for_id(guid));
        self.form.set_text("$ISOUNDGUID", guid);
    }

    fn show_effects(&self, guids: &[String]) {
        self.form.listview_clear("$LTARGETLIST");
        self.add_effects(guids);
    }

    fn add_effects(&self, guids: &[String]) {
        for guid in guids {
            let row = [self.texts.text_for_id(guid), guid.clone()];
            self.form.listview_add_row("$LTARGETLIST", &row);
        }
    }

    /// `UPDATEPUBLICGUI` (59997): show the controls of this kind of building.
    fn show_family(&self, template: &str) {
        use PublicFamily::*;
        let form = &self.form;
        let family = PublicFamily::of(template);
        let show = |on: bool, vars: &[&str]| {
            for var in vars {
                form.set_visible_var(var, on);
            }
        };
        let label = |var: &str, text: &str| {
            let text = if text.is_empty() {
                String::new()
            } else {
                translate(self.lang, text)
            };
            form.set_text(var, &text);
        };
        let storage = matches!(family, Pier | Warehouse);
        let supplied = matches!(family, Powerplant | Heater);
        show(
            false,
            &[
                "$LBLWAREHOUSE4",
                "$IWAREHOUSE4",
                "$CWAREHOUSE4",
                "$LBLWAREHOUSE6",
                "$IWAREHOUSE6",
            ],
        );
        show(
            storage,
            &[
                "$LBLWAREHOUSE1",
                "$IWAREHOUSE1",
                "$LBLWAREHOUSE2",
                "$IWAREHOUSE2",
                "$IWAREHOUSE3",
                "$LBLWAREHOUSEUPGRADE",
                "$IWAREHOUSEUPGRADE",
                "$IWAREHOUSENEXT",
                "$LBLPICKINGASSET",
                "$IPICKINGASSET",
                "$IPICKINGASSETLOAD",
            ],
        );
        show(storage || family == Guildhouse, &["$LBLWAREHOUSE3"]);
        show(family == Guildhouse, &["$CWAREHOUSE3"]);
        show(
            storage || matches!(family, Culture | Guildhouse),
            &["$PCULTURE"],
        );
        show(
            matches!(family, Culture | Service | Powerplant | Guildhouse | Heater),
            &["$LBLFULLSATISFACTIONDISTANCE", "$IFULLSATISFACTIONDISTANCE"],
        );
        show(
            matches!(family, Culture | Service | Powerplant | Guildhouse),
            &["$LBLNOSATISFACTIONDISTANCE", "$INOSATISFACTIONDISTANCE"],
        );
        show(
            matches!(family, Service | Powerplant | Guildhouse | Heater),
            &["$LBLDISTANCE"],
        );
        show(
            family == Institution,
            &[
                "$LBLRESOLVER",
                "$CPOLICE",
                "$CHOSPITAL",
                "$CFIRE",
                "$CPOLAR",
                "$LBLRESOLVERCOUNT",
                "$IRESOLVERCOUNT",
                "$BTSERVICEDISTANCE0",
                "$BTSERVICEVALUE0",
            ],
        );
        for number in 1..=5 {
            for var in ["$LBLSERVICE", "$BTSERVICEDISTANCE", "$BTSERVICEVALUE"] {
                form.set_visible_var(&format!("{var}{number}"), family == Institution);
            }
        }
        show(supplied, &["$BTINPUT1", "$BTSTORAGE1"]);
        show(supplied || family == Service, &["$BTOUTPUT"]);
        show(
            family == Powerplant,
            &[
                "$LBLOUTPUTPOWER",
                "$LBLOUTPUTPOWER_TEXT1",
                "$LBLOUTPUTPOWER_TEXT2",
                "$BTOUTPUTPOWER",
            ],
        );
        // SHOWASSEMBLY (74772)
        let yard = family == Shipyard;
        show(
            yard,
            &[
                "$LBYARD",
                "$BTRESTOREYARD",
                "$BTSHIPYARDUP",
                "$BTSHIPYARDDOWN",
                "$CNEEDSPOWER",
            ],
        );
        for index in 0..CELLS {
            form.set_visible_var(&format!("$SHIPYARD[{index}]"), yard);
        }
        // FARMSHOWEFFECTSLIST (66140)
        show(
            family != Research,
            &[
                "$G_EFF_LABEL",
                "$BTTARGETCLEAR",
                "$BTTARGETDEL",
                "$BTTARGETDEF",
                "$BTPEEK",
                "$BTADDTARGETGROUP",
                "$BTHELPTARGETLIST",
                "$LTARGETLIST",
            ],
        );

        let effect = match family {
            Pier | Warehouse => "Warehouse",
            Culture => "Modules",
            Institution | Service => "Effect",
            Powerplant | Heater => "Inputs",
            _ => "",
        };
        show(!effect.is_empty(), &["$EFFLABEL"]);
        label("$EFFLABEL", effect);
        let (full, none) = match family {
            Service | Powerplant => ("Full satisfaction range", "Satisfaction range"),
            Guildhouse => ("Item effect range", "Socket count (max. 4)"),
            Heater => ("Heat range", "Connecting elements"),
            _ => ("Module build radius", "Connecting elements"),
        };
        label("$LBLFULLSATISFACTIONDISTANCE", full);
        label("$LBLNOSATISFACTIONDISTANCE", none);
        let (full, none) = if family == Culture {
            (
                "Values greater 0 mean unrestricted placement of modules within radius.",
                "Max. number of connecting elements.",
            )
        } else {
            ("", "")
        };
        for (var, tip) in [
            ("$IFULLSATISFACTIONDISTANCE", full),
            ("$INOSATISFACTIONDISTANCE", none),
        ] {
            let tip = if tip.is_empty() {
                String::new()
            } else {
                translate(self.lang, tip)
            };
            form.update_tip(var, &tip);
        }
        label(
            "$LBLDISTANCE",
            if family == Guildhouse {
                "Properties"
            } else {
                "Service distance"
            },
        );
        // The original keeps "Allow overlapping" for a warehouse loaded later.
        label(
            "$LBLWAREHOUSE3",
            if family == Guildhouse {
                "Allow overlapping"
            } else {
                "Current tier"
            },
        );
        if storage {
            let (first, second) = if family == Pier {
                ("Loading speed", "Piers")
            } else {
                ("Storage bonus", "Processing queue")
            };
            label("$LBLWAREHOUSE1", first);
            label("$LBLWAREHOUSE2", second);
        }
        let queue =
            !template.contains("HarborDepot") && !template.contains("DocklandStorageModule");
        form.set_enabled_var("$LBLWAREHOUSE2", queue);
        form.set_enabled_var("$IWAREHOUSE2", queue);
        let module = self
            .building
            .as_ref()
            .map_or("", |building| &building.module);
        let picture = match family {
            Warehouse if queue => "bk_pbl_warehouse.bmp",
            Pier | Warehouse => "bk_pbl_harbordepot.bmp",
            Culture if module == "100454" => "bk_cul_museum.bmp",
            Culture if module == "111104" => "bk_cul_botanic.bmp",
            Culture => "bk_cul_zoo.bmp",
            Guildhouse => "bk_guildhouse.bmp",
            _ => return,
        };
        form.set_image("$PCULTURE", &self.resources, picture);
    }

    // Events -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.dispatch_model_viewer(event) || self.dispatch_help(event) {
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
            "$BTONLINEHELPBUILDMENU" => shell_open(ONLINE_BUILD_MENU_URL),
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

    /// Buttons that show a product (`CHECKINGREDIENTS`, 66801; 74256).
    fn product_command(&mut self, var: &str) -> bool {
        let (tag, hidden, amount, default) = if let Some(number) = var.strip_prefix("$BTINGREDIENT")
        {
            (
                -3,
                format!("$IINGREDIENTGUID{number}"),
                format!("$IAMOUNT{number}"),
                "10",
            )
        } else if let Some(number) = var.strip_prefix("$BTMAINTENANCE") {
            let (tag, default) = if number == "1" {
                (-5, "25")
            } else {
                (-8, "250")
            };
            (
                tag,
                format!("$IMAINTENANCEGUID{number}"),
                format!("$IMAINTENANCEAMOUNT{number}"),
                default,
            )
        } else if var == "$BTOUTPUT" {
            (7, "$IOUTPUTGUID".to_owned(), String::new(), "")
        } else if var == "$BTOUTPUTPOWER" {
            (5, "$IOUTPUTPOWERGUID".to_owned(), String::new(), "")
        } else {
            return false;
        };
        let Some(guid) = self.pick_one("#_pProducts", tag) else {
            return true;
        };
        self.form.set_text(&hidden, guid.trim());
        if !amount.is_empty() && number(&self.form.text(&amount)) == 0 {
            self.form.set_text(&amount, default);
        }
        if var == "$BTOUTPUTPOWER"
            && let Some(icon) = self.icons().icon_name(&guid)
        {
            // 74265: the plant takes over the picture of the product.
            self.current_icon = Some(self.icon_path(&icon).unwrap_or(icon));
        }
        self.draw_pictures();
        true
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
            "$M_DEFWORLDMAPPER" => self.request_editor(EditorKind::WorldMap),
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

    // Build menu ---------------------------------------------------------------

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

    // Ships --------------------------------------------------------------------

    /// `SHIPYARDDRAW` (61486)
    fn draw_shipyard(&self) {
        let ships = self
            .building
            .as_ref()
            .map_or(&[][..], |building| &building.ships);
        let icons = self.icons();
        for cell in 0..CELLS {
            let var = format!("$SHIPYARD[{cell}]");
            if let Some(guid) = ships.get(self.yard_start + cell) {
                let backdrop = if menu_panel::is_mod(guid) {
                    MOD_BACKDROP
                } else {
                    DEFAULT_BACKDROP
                };
                icons.set_png(&self.form, &var, guid, backdrop);
            } else {
                icons.set_res_png(&self.form, &var, DEFAULT_BACKDROP);
                self.form.set_text(&var, "");
                self.form.update_tip(&var, "");
            }
        }
    }

    /// `false` when no ship is shown in `cell`.
    fn select_ship(&mut self, cell: usize) -> bool {
        let index = self.yard_start + cell;
        let count = self
            .building
            .as_ref()
            .map_or(0, |building| building.ships.len());
        self.yard_selected = Some(index).filter(|index| *index < count);
        self.yard_selected.is_some()
    }

    /// 73956: put a ship before the selected one, or at the end.
    fn add_ship(&mut self) {
        let Some(ship) = self.pick_one(SHIPS, 1) else {
            return;
        };
        if let Some(building) = self.building.as_mut() {
            let end = building.ships.len();
            let index = self.yard_selected.unwrap_or(end).min(end);
            building.ships.insert(index, ship);
            self.yard_selected = Some(index);
        }
        self.draw_shipyard();
    }

    fn restore_ships(&mut self) {
        if let Some(building) = self.building.as_mut() {
            building.ships = building.loaded_ships.clone();
        }
        self.yard_start = 0;
        self.yard_selected = None;
        self.draw_shipyard();
    }

    /// The menu of the ships (73951-73990). The original mixes up cells and
    /// ships once the list is scrolled; here the menu acts on the clicked ship.
    fn yard_command(&mut self, var: &str) {
        if self
            .building
            .as_ref()
            .is_none_or(|building| PublicFamily::of(&building.template) != PublicFamily::Shipyard)
        {
            return;
        }
        match var {
            "$YARDMENUADD" => return self.add_ship(),
            "$YARDMENURESET" => return self.restore_ships(),
            _ => {}
        }
        let (Some(building), Some(ship)) = (self.building.as_mut(), self.yard_selected) else {
            return;
        };
        let ships = &mut building.ships;
        match var {
            "$YARDMENUREMOVE" if ship < ships.len() => {
                ships.remove(ship);
                self.yard_selected = Some(ship).filter(|ship| *ship < ships.len());
            }
            "$YARDMENULEFT" if ship > 0 => {
                ships.swap(ship, ship - 1);
                self.yard_selected = Some(ship - 1);
            }
            "$YARDMENURIGHT" if ship + 1 < ships.len() => {
                ships.swap(ship, ship + 1);
                self.yard_selected = Some(ship + 1);
            }
            _ => return,
        }
        self.draw_shipyard();
    }

    /// One row up or down; the last row keeps an empty cell for a new ship.
    fn scroll_shipyard(&mut self, down: bool) {
        let count = self
            .building
            .as_ref()
            .map_or(0, |building| building.ships.len());
        if !down {
            self.yard_start = self.yard_start.saturating_sub(3);
        } else if self.yard_start + CELLS <= count {
            self.yard_start += 3;
        }
        self.draw_shipyard();
    }

    // Actions ------------------------------------------------------------------

    fn source_guid(&self) -> Option<String> {
        self.building
            .as_ref()
            .map(|building| building.source_guid.clone())
    }

    /// `CONVERTREGION` (57765)
    fn convert_region(&mut self) {
        let workforce = workforce_guids(self.resources.editor_files.as_deref());
        let regions = self.regions();
        let region = regions.to_region_string();
        for number in 1..=2 {
            let hidden = format!("$IMAINTENANCEGUID{number}");
            match convert_guid_for_region(self.form.text(&hidden).trim(), &region, &workforce) {
                Some(guid) if !guid.is_empty() => self.form.set_text(&hidden, &guid),
                _ => {
                    self.form.set_text(&hidden, "");
                    self.form
                        .set_text(&format!("$IMAINTENANCEAMOUNT{number}"), "");
                }
            }
        }
        for number in 1..=6 {
            let hidden = format!("$IINGREDIENTGUID{number}");
            let new = match (self.form.text(&hidden).trim(), regions.africa) {
                ("114356", false) => "1010196",
                ("1010196", true) => "114356",
                ("114402", false) => "1010205",
                ("1010205", true) => "114402",
                _ => continue,
            };
            self.form.set_text(&hidden, new);
        }
        self.draw_pictures();
    }

    fn pick_warehouse(&mut self, button: &str, hidden: &str) {
        if let Some(guid) = self.pick_one("_tPublicWarehouse;_tPublicMODs", 1) {
            let name = self.texts.text_for_id(&guid);
            self.form.set_text(button, &name);
            self.form.set_text(hidden, &guid);
            self.form.update_tip(button, &format!("{name} ({guid})"));
        }
    }

    fn load_named(&mut self, hidden: &str) {
        let guid = self.form.text(hidden).trim().to_owned();
        if !guid.is_empty() {
            self.load_search_result_guid(&guid);
        }
    }

    fn choose_influence_type(&mut self) {
        let chosen = self.picker_seam.picked.take().or_else(|| {
            self.tools()
                .choose(&Choice {
                    title: &translate(self.lang, "Influence Cost Type"),
                    subtitle: "",
                    entries: &INFLUENCE_TYPES.map(str::to_owned),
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
        if let Some(chosen) = chosen.filter(|chosen| !chosen.is_empty()) {
            self.form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &chosen);
        }
    }

    fn pick_object_id(&mut self) {
        let title = translate(self.lang, "Choose");
        if let Some(id) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "ID",
            &title,
            "public_ids.cache",
            400,
            300,
        ) {
            self.form.set_text("$BTOBJID", &id);
        }
    }

    fn show_related_items(&mut self) {
        let guid = self.guid();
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

    /// `$BTPEEK` (66897)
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

    /// `$BTGETFRESHGUID` (74243)
    fn new_object(&mut self, name: &str) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let guid = free_guid_with_extra(loaded, self.allocator.as_ref(), &[]);
        let used: Vec<u32> = guid.parse().into_iter().collect();
        let description = free_guid_with_extra(loaded, self.allocator.as_ref(), &used);
        self.form.set_text("$INAME", name);
        self.show_guid(&guid);
        self.form.set_text("$IGUID_D", &description);
        if let Some(building) = self.building.as_mut() {
            building.own_texts.push(description);
        }
        set_rows_mode(&self.form, InsertMode::Before, self.lang);
    }

    fn toggle_model_viewer(&mut self) {
        if let Some(mut viewer) = self.model_viewer.take() {
            viewer.close();
            self.form.set_image(
                "$BTMODELVIEW",
                &self.resources,
                model_viewer_button_image(false),
            );
            return;
        }
        let guid = self.form.text("$IMODELGUID");
        let mut options =
            ModelViewerOptions::for_model_guid(self.lang, guid.trim()).with_parent(self.form.hwnd);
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
            Err(error) => self.warn(&format!("Could not open the model viewer: {error}")),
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
                if apply_about_outcome(&self.resources, &outcome, |notice| {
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

    /// `LOADOBJECT` (72105)
    fn load_search_result_guid(&mut self, guid: &str) {
        let workspace = self.quick_workspace();
        match load_object(
            self.loaded.as_mut(),
            &self.resources,
            &workspace,
            guid,
            EditorKind::Public,
        ) {
            LoadTarget::Here(index) => drop(self.load_record(index)),
            LoadTarget::Editor(kind) => self.request_editor(kind),
            LoadTarget::Nowhere => {}
        }
    }

    fn icon_path(&self, icon: &str) -> Option<String> {
        crate::iteminfo_ui::resolve_icon_path(&self.resources, icon)
            .map(|file| file.to_string_lossy().into_owned())
    }

    /// `$CURRENTICON`: the chosen picture or the one of the loaded object.
    fn current_icon_path(&self) -> Option<String> {
        self.current_icon.clone().or_else(|| {
            let icon = self.building.as_ref()?.icon.trim();
            if icon.is_empty() {
                return None;
            }
            self.icon_path(icon)
                .or_else(|| Some(icon.replace('/', "\\")))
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

    /// `DEFSAVE` (72056)
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        let kind = crate::quicksave::QuickSaveKind::Public;
        if let Err(error) = save_form_quick_compat(&self.form, &workspace, kind, icon) {
            eprintln!("warning: DEFSAVE: {error}");
        }
    }

    /// `DEFLOAD` (72073)
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let kind = crate::quicksave::QuickSaveKind::Public;
        let Some(report) = restore_quick(&self.form, &workspace, kind) else {
            return;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.current_icon = Some(icon);
        }
        self.trigger = crate::trigger_panel::read(&self.form);
        self.resolver = RESOLVERS
            .into_iter()
            .find(|(var, _)| self.form.is_checked(var))
            .map(|(_, resolver)| resolver);
        let guid = self.guid();
        self.show_guid(&guid);
        self.draw_pictures();
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.check_resolver();
        self.with_panel(|panel, host| panel.restored(host));
    }

    /// Close this window and open the same editor again.
    fn reopen(&mut self) {
        self.save_quick_state();
        self.next_editor = Some(EditorKind::Public);
        self.quit = true;
    }

    /// Switch to another editor (the outer `run` loop creates its form).
    fn request_editor(&mut self, editor: EditorKind) {
        // `CHECKGLOBALSWITCH` 52058 / `CHECKDEFBUTTONS` 72204–72240: DEFSAVE
        // before switching editors.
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

    /// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2,
    /// 0, $PARENT)` → `LOADOBJECT($RES)`.
    fn import_object(&mut self) {
        let outcome = pick_import_object_seam(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            1,
        );
        match outcome {
            Ok(Some(text)) => {
                if let Some(guid) = parse_import_guid(&text) {
                    self.load_search_result_guid(&guid);
                }
            }
            Ok(None) => {}
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Import object (IMPORTOBJECT) failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `$BTRELOAD` (72197): forget the quick files and load the object again.
    fn reload_current(&mut self) {
        clear_quick_sandbox(&self.resources);
        let record = self
            .source_guid()
            .and_then(|guid| self.loaded.as_ref()?.find_object(&guid));
        if let Some(record) = record {
            self.load_record(record);
        }
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    fn switch_language(&mut self) {
        let chosen =
            crate::language_ui::choose_language(self.form.hwnd, self.lang, &self.resources);
        if let Some(lang) = chosen {
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }

    // Saving -------------------------------------------------------------------

    /// `SAVEPUBLIC` (60688)
    fn export(&mut self) {
        if self.building.is_none() {
            return;
        }
        let _wait = WaitCursor::new();
        status(&translate(self.lang, "Saving..."), 0);
        let built = self.build_export().and_then(|bundle| {
            let request = self.create_mod_request(&bundle)?;
            Ok((bundle, request))
        });
        let (bundle, request) = match built {
            Ok(built) => built,
            Err(error) => {
                status("", 0);
                self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
                if self.opts.auto_save.is_none() {
                    self.warn(&format!("Export failed: {error}"));
                }
                return;
            }
        };
        self.last_create_request = Some(request.clone());
        if let Some(path) = self.opts.auto_save.clone() {
            status("", 0);
            self.export_status = Some(match fs::write(&path, &bundle.output) {
                Ok(()) => format!(
                    "export_ok: true\nexport_path: {}\nexport_notes: {:?}\n",
                    path.display(),
                    bundle.notes
                ),
                Err(error) => format!("export_ok: false\nexport_error: {error}\n"),
            });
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
        // 61074
        save_tools::save_triggers(&app_root, &model.guid, &bundle.trigger);
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &mut self.texts,
            &result,
            &SavedMod {
                kind: EditorKind::Public,
                guid: &model.guid,
                name: &model.name,
                description_guid: &model.description_guid,
                description: &bundle.description,
            },
        );
        // 61071, 61082: the preview shows the menu of the first row
        if self.form.listview_count("$LBUILDMENULIST") > 0 {
            self.form.listview_select("$LBUILDMENULIST", 0);
        }
        self.with_panel(|panel, host| panel.reload(host));
    }

    /// 60698: a changed description gets a text GUID of its own, so the text
    /// of the source object stays as it is.
    fn description_for_export(&mut self) -> String {
        let text = self.form.text("$IDESC");
        let current = self.form.text("$IGUID_D").trim().to_owned();
        let guid = self.guid();
        if let (Some(loaded), Some(building)) = (self.loaded.as_ref(), self.building.as_mut())
            && text != building.loaded_description
            && !building.own_texts.contains(&current)
        {
            let used: Vec<u32> = guid.parse().into_iter().collect();
            let new = free_guid_with_extra(loaded, self.allocator.as_ref(), &used);
            self.form.set_text("$IGUID_D", &new);
            building.own_texts.push(new);
        }
        text
    }

    fn build_export(&mut self) -> Result<ExportBundle, String> {
        let description = self.description_for_export();
        let mut model = self.read_form().ok_or("no building loaded")?;
        let building = self.building.as_ref().ok_or("no building loaded")?;
        if self.icon_file().is_some() {
            model.icon = product_icon_filename(&model.name);
        }
        let mut document =
            Document::parse(&building.asset_xml).map_err(|error| error.to_string())?;
        let asset = document.root_element().ok_or("empty asset")?;
        let model_file = crate::app::model_path_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            &self.form.text("$IMODELGUID"),
        );
        model
            .save(&mut document, asset, model_file.as_deref())
            .map_err(|error| error.to_string())?;
        let asset_xml = serialize_asset_xml(&document, asset).map_err(|error| error.to_string())?;

        let author = modtool_author(&self.resources);
        let mut notes = Vec::new();
        let (mut output, lint, collector) = save_tools::append_export_triggers(
            &modops_wrapper(&author, &model.guid, &asset_xml, &[]),
            &ExportTriggers {
                guid: &model.guid,
                extra_guids: &[model.description_guid.as_str()],
                state: &self.trigger,
                chain_guid: None,
                reset: true,
            },
            &self.texts,
            self.loaded.as_ref(),
            &self.resources,
        )?;
        notes.extend(lint);

        let pools: Vec<PoolListRow> = (0..self.form.listview_count("$LTARGETLIST"))
            .map(|row| PoolListRow {
                name: self.form.listview_cell("$LTARGETLIST", row, 0),
                guid: self.form.listview_cell("$LTARGETLIST", row, 1),
            })
            .collect();
        let mut more = output_pool_lists(&pools, &model.guid).unwrap_or_default();
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        let menu = output_build_menu(
            &crate::building_export::build_menu_list(&menu_panel::rows(&self.form)),
            &model.guid,
            None,
            0,
            &BuildMenuLayout::new(&app_root, app_root.join("mods")),
        )
        .map_err(|error| format!("build menu: {error}"))?;
        more.push_str(&menu.xml);
        for request in model.companion_modops() {
            more.push_str(&request.to_xml());
            more.push('\n');
        }
        let end = output
            .rfind("</ModOps>")
            .ok_or("the exported document has no <ModOps>")?;
        output.insert_str(end, &more);

        // SAVEMODTOOLDATA (61057)
        let modtool = ModToolData {
            menu_string: Some(menu.menu_string).filter(|menu| !menu.is_empty()),
            effect_lists: pools.into_iter().map(|pool| pool.guid).collect(),
            regions: Some(model.regions.to_region_string()),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&self.trigger))
        };
        apply_export_modtool_block(
            &mut output,
            LegacyEditor::Public,
            &modtool,
            &author,
            &mut notes,
        );
        notes.extend(crate::packaging::validate_export_modops(&output)?);
        Ok(ExportBundle {
            model,
            description,
            output,
            modtool,
            author,
            collector,
            trigger: self.trigger.clone(),
            notes,
        })
    }

    fn icon_file(&self) -> Option<PathBuf> {
        self.current_icon_path()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
    }

    fn create_mod_request(
        &self,
        bundle: &ExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root =
            crate::app::export_app_root(&self.resources, self.export_root_override.as_deref());
        crate::app::ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let name = if model.name.trim().is_empty() {
            &model.guid
        } else {
            &model.name
        };
        let mut export = ExportRequest::new(
            crate::app::export_layout(&app_root, &bundle.author),
            LegacyEditor::Public,
            name.clone(),
            model.guid.clone(),
        )
        .with_description(bundle.description.clone(), model.description_guid.clone())
        .with_region(model.regions.to_region_string())
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool.clone();
        export.icon_source = self.icon_file();
        let mut request = crate::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        crate::app::attach_export_model(
            &mut request,
            &self.resources,
            &app_root,
            model.terrain != TerrainType::Terrain,
        );
        Ok(request)
    }

    /// The request of the save window without opening it.
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let bundle = self.build_export()?;
        let request = self.create_mod_request(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    // Report of `--dump-report` -------------------------------------------------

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

    // Used by the tests ----------------------------------------------------------

    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    pub fn test_model(&self) -> Option<PublicModel> {
        self.read_form()
    }

    pub fn test_report(&self) -> String {
        self.build_report()
    }

    pub fn test_bind_guid(&mut self, guid: &str) -> bool {
        self.loaded
            .as_ref()
            .and_then(|loaded| loaded.find_object(guid))
            .is_some_and(|record| self.load_record(record))
    }

    /// Choose an entry of a list or type a text.
    pub fn test_click(&mut self, var: &'static str) {
        if !self.with_panel(|panel, host| panel.command(var, 0, host)) {
            self.handle_command(var, 0);
        }
    }

    pub fn test_right_click(&mut self, var: &str) {
        if let Some(target) = self.form.hwnd_by_var(var) {
            self.right_click(target as isize);
        }
    }

    pub fn test_yard_menu(&mut self, var: &str) {
        self.yard_command(var);
    }

    pub fn test_clone(&mut self, name: &str) {
        self.new_object(name);
    }

    /// Save only the ModOps file.
    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        let previous = self.opts.auto_save.replace(path.to_path_buf());
        self.export();
        self.opts.auto_save = previous;
        self.export_status.clone()
    }

    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.help_panel.as_ref()
    }

    pub fn test_finder_catalog(&self) -> FinderCatalog {
        self.tools().finder_catalog()
    }

    pub fn test_load_finder_result(&mut self, guid: &str) {
        self.load_search_result_guid(guid);
    }

    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    pub fn test_model_viewer(&self) -> Option<&ModelViewer> {
        self.model_viewer.as_ref()
    }

    pub fn test_set_import_result(&mut self, outcome: Option<&str>) {
        self.picker_seam.import = Some(Ok(outcome.map(str::to_owned)));
    }

    pub fn test_capture_peek(&mut self) {
        self.picker_seam.peek_capture = Some(Vec::new());
    }

    pub fn test_peek_rows(&self) -> Option<Vec<String>> {
        self.picker_seam.peek_capture.clone()
    }

    pub fn test_set_quick_root(&mut self, root: &Path) {
        self.quick_root_override = Some(root.to_path_buf());
    }

    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    pub fn test_quick_save(&mut self) {
        self.save_quick_state();
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    pub fn test_last_create_request(&self) -> Option<&crate::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }

    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    pub fn test_set_current_icon(&mut self, path: &str) {
        self.current_icon = Some(path.to_owned());
    }
}

/// Number of the cell `$SHIPYARD[n]`.
fn yard_cell(var: &str) -> Option<usize> {
    var.strip_prefix("$SHIPYARD[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// AutoIt `Int()`
fn number(text: &str) -> i64 {
    modtool_features::editors_objects::autoit_int(text)
}

/// `ShellExecuteW("open", target)` for help pages and the online build-menu
/// help URL.
fn shell_open(target: &str) {
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_ship_mods_are_added_to_the_shipyard() {
        let game = tempfile::tempdir().unwrap();
        let make = |name: &str, kind: &str, ship: &str| {
            let folder = game.path().join("mods").join(name);
            let file = folder.join("data/config/export/main/asset/assets.xml");
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(
                folder.join("modtool.tag"),
                format!("[ModTool]\r\n{kind}\r\n"),
            )
            .unwrap();
            fs::write(
                file,
                format!(
                    "<ModOps><ModOp Type=\"addNextSibling\" GUID=\"1010520\" Path=\"/Values/Shipyard/AssemblyOptions/Item[Vehicle='100438']\"><Item><Vehicle>{ship}</Vehicle></Item></ModOp></ModOps>"
                ),
            )
            .unwrap();
        };
        make("ship", "Vehicle", "1400000001");
        make("-off", "Vehicle", "1400000002");
        make("item", "Item", "1400000003");
        let asset = "<Asset><Template>Shipyard</Template><Values><Standard><GUID>1010520</GUID></Standard><Shipyard><AssemblyOptions><Item><Vehicle>100438</Vehicle></Item><Item><Vehicle>100439</Vehicle></Item></AssemblyOptions></Shipyard></Values></Asset>";
        let xml = add_installed_ships(asset, "1010520", game.path()).unwrap();
        let document = Document::parse(&xml).unwrap();
        let model = PublicModel::load(&document, document.root_element().unwrap());
        assert_eq!(model.ships, ["100438", "1400000001", "100439"]);
    }
}
